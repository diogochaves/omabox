//! A box's teardown and the HOME sweep (#530 design-5, moved out of ready.rs as they were):
//! owner_alive, kill_box, kill_reapers and the reaper's record, rm_box, home_taken, rm_tree and
//! sweep_homes (with the old records folder's move and what sweeps left half done). As bin/omabox's
//! kill_box, kill_reapers, rm_box and sweep_homes.

use crate::boxes::{BoxPid, BoxSys, RealBox};
use crate::cat;
use crate::exit::{Ctx, muted, say};
use crate::pidfd::Pidfd;
use crate::shell::{self, strip_nl};
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::time::{Duration, Instant};

fn os(v: &[u8]) -> &OsStr {
    OsStr::from_bytes(v)
}

/// owner_alive PID START: the `omabox run` that owns a throwaway box still runs: its pid, started
/// when it was then, and not a zombie (a pid reused after a SIGKILLed run is not it). No START: the
/// pid alone.
pub fn owner_alive(pid: &[u8], start: &[u8]) -> bool {
    if !signal_ok(pid, 0) {
        return false;
    }
    if start.is_empty() {
        return true;
    }
    let (Some(state), Some(st)) = (
        crate::procfs::proc_stat(pid, 0),
        crate::procfs::proc_start(pid),
    ) else {
        return false;
    };
    state != b"Z" && st == start
}

/// `kill -SIG PID`: whether it was sent (a pid only; anything else is no process).
pub(crate) fn signal_ok(pid: &[u8], sig: libc::c_int) -> bool {
    let Some(p) = shell::dec(pid)
        .and_then(|n| i32::try_from(n).ok())
        .filter(|&n| n > 0)
    else {
        return false;
    };
    // SAFETY: kill with a positive pid and a signal number; nothing of ours is touched.
    unsafe { libc::kill(p, sig) == 0 }
}

/// kill_box: SIGKILL the box's PID 1 (the kernel then kills everything in its pid namespace;
/// SIGTERM is ignored, finding 6) and pasta's; wait for them, at most 10 s. The dir stays. Whether
/// PID 1 is gone (bash's status). Each process is signalled through a pidfd opened as it was found
/// to be the box's (#377): one that went in between, its pid reused, gets nothing.
pub fn kill_box(ctx: &Ctx) -> bool {
    kill_box_with(&RealBox, ctx)
}

pub fn kill_box_with<S: BoxSys + ?Sized>(sys: &S, ctx: &Ctx) -> bool {
    let pid = match sys.box_pid(&ctx.d) {
        BoxPid::Pid(p) => p,
        BoxPid::None | BoxPid::Unknown => Vec::new(),
    };
    // (still the box's PID 1 once pinned: box_pid again)
    let one = Pidfd::pin(
        &pid,
        || matches!(sys.box_pid(&ctx.d), BoxPid::Pid(p) if p == pid),
    );
    if let Some(one) = &one {
        // A launcher stopped along with its command can't reap it, and PID 1 can't exit until it does:
        // each process that entered the box from outside (enter.rs's, bash's nsenter) is continued.
        // (found while PID 1 is there to compare namespaces with)
        let entered = crate::procfs::entered(&pid);
        one.signal(libc::SIGKILL);
        continue_entered(&entered);
    }
    // A box whose pid was never found: pasta's own pid namespace holds it, end that instead.
    let pasta = sys
        .box_pasta(&ctx.d)
        .and_then(|p| Pidfd::pin(&p, || sys.box_pasta(&ctx.d).as_ref() == Some(&p)));
    if let Some(pasta) = pasta {
        // (its child pinned while pasta is there to be its parent)
        let child = crate::procfs::children(pasta.pid()).first().and_then(|c| {
            Pidfd::pin(c, || {
                crate::procfs::proc_ppid(c).as_deref() == Some(pasta.pid())
            })
        });
        pasta.signal(libc::SIGKILL);
        if let Some(c) = child {
            c.signal(libc::SIGKILL);
        }
    }
    let end = Instant::now() + Duration::from_secs(10);
    while one.as_ref().is_some_and(Pidfd::alive) {
        if Instant::now() >= end {
            let wchan = std::fs::read(shell::path(&cat!("/proc/", pid, "/wchan")))
                .map(|v| strip_nl(&v))
                .unwrap_or_default();
            say(cat!(
                "box '",
                ctx.name,
                "': PID 1 (",
                pid,
                ") still exiting after 10 s (",
                wchan,
                ")"
            ));
            return false;
        }
        crate::sig::sleep(Duration::from_millis(50));
    }
    true
}

/// SIGCONT to each process entered() found, through its pidfd.
fn continue_entered(entered: &[Pidfd]) {
    for p in entered {
        p.signal(libc::SIGCONT);
    }
}

/// kill_reapers: the selected box's reaper (`$ROOT/bin/omabox _reap NAME ...`, the binary's since the
/// switch; bash's `bash $ROOT/bin/omabox _reap NAME ...` before it, or the port's
/// `$ROOT/build/omabox _reap NAME ...` that bash's hand-off exec'd), unless that is us: nothing
/// may be left running for a box that is gone (#115, finding 178). pgrep -f's match of its command
/// line (its words joined by spaces), looked for in /proc here. First the reaper the box dir records
/// (record_reaper, #383), whichever omabox started it (a package's, a checkout's, another
/// worktree's), while it is the process that wrote the record (its start time) and still a reaper of
/// NAME. Each through a pidfd opened as it was checked.
pub fn kill_reapers(ctx: &Ctx) {
    let me = std::process::id().to_string().into_bytes();
    let root = crate::paths::root();
    let cmdline = |p: &[u8]| std::fs::read(shell::path(&cat!("/proc/", p, "/cmdline"))).ok();
    let mut pins: Vec<Pidfd> = Vec::new();
    if let Some((p, start)) = recorded_reaper(&ctx.d)
        && p != me
    {
        pins.extend(Pidfd::pin(&p, || {
            crate::procfs::proc_start(&p).is_some_and(|s| s == start)
                && cmdline(&p).is_some_and(|cl| reaper_of(&cl, &ctx.name))
        }));
    }
    for p in reaper_pids(&root, &ctx.name) {
        if p != me && !pins.iter().any(|x| x.pid() == p) {
            pins.extend(Pidfd::pin(&p, || {
                cmdline(&p).is_some_and(|cl| reaper_line(&cl, &root, &ctx.name))
            }));
        }
    }
    for p in pins {
        p.signal(libc::SIGTERM);
    }
}

/// The box dir's record of its reaper: `reaper.pid`, its pid and start time (/proc's ticks).
const REAPER_PID: &str = "reaper.pid";

/// record_reaper: the reaper running this writes its pid and start time into its box dir (written
/// whole, then renamed into place), for kill_reapers (#383). Whether it did.
pub fn record_reaper(ctx: &Ctx) -> bool {
    let me = std::process::id().to_string().into_bytes();
    let Some(start) = crate::procfs::proc_start(&me).filter(|s| shell::is_num(s)) else {
        return false;
    };
    let tmp = ctx.at(&format!("{REAPER_PID}.{}", std::process::id()));
    let ok = std::fs::write(&tmp, cat!(me, " ", start, "\n")).is_ok()
        && std::fs::rename(&tmp, ctx.at(REAPER_PID)).is_ok();
    if !ok {
        let _ = std::fs::remove_file(&tmp);
    }
    ok
}

/// The pid and start time record_reaper wrote in box dir D, if it holds two numbers.
fn recorded_reaper(d: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let t = std::fs::read(shell::path(&cat!(d, "/", REAPER_PID))).ok()?;
    match <[Vec<u8>; 2]>::try_from(shell::words(&t)) {
        Ok([p, s]) if shell::is_num(&p) && shell::is_num(&s) => Some((p, s)),
        _ => None,
    }
}

/// Whether the reaper the box dir records is alive: the process that wrote the record, still a
/// reaper of this box.
pub fn reaper_recorded(ctx: &Ctx) -> bool {
    recorded_reaper(&ctx.d).is_some_and(|(p, start)| {
        crate::procfs::proc_start(&p).is_some_and(|s| s == start)
            && std::fs::read(shell::path(&cat!("/proc/", p, "/cmdline")))
                .is_ok_and(|cl| reaper_of(&cl, &ctx.name))
    })
}

/// Whether some process is the reaper of box NAME made at CREATED, whichever omabox it runs.
pub fn reaper_running(name: &[u8], created: &[u8]) -> bool {
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return false;
    };
    rd.flatten()
        .filter(|e| shell::is_num(e.file_name().as_encoded_bytes()))
        .filter_map(|e| std::fs::read(e.path().join("cmdline")).ok())
        .any(|cl| {
            reaper_of(&cl, name)
                && cl
                    .strip_suffix(b"\0")
                    .unwrap_or(&cl)
                    .split(|&c| c == 0)
                    .next_back()
                    == Some(created)
        })
}

/// Whether CMDLINE (NUL-ended words) is a reaper of box NAME, whichever omabox it runs: `((/usr/bin/)?bash
/// )?/.../omabox _reap NAME CREATED...` (reaper_line's forms, with any ROOT).
fn reaper_of(cmdline: &[u8], name: &[u8]) -> bool {
    let words: Vec<&[u8]> = cmdline
        .strip_suffix(b"\0")
        .unwrap_or(cmdline)
        .split(|&c| c == 0)
        .collect();
    let w = match words.first() {
        Some(&b"bash" | &b"/usr/bin/bash") => &words[1..],
        _ => &words[..],
    };
    w.len() >= 4
        && w[0].starts_with(b"/")
        && w[0].ends_with(b"/omabox")
        && w[1] == b"_reap"
        && w[2] == name
}

/// The pids of box NAME's reapers (reaper_line), lowest first.
pub fn reaper_pids(root: &[u8], name: &[u8]) -> Vec<Vec<u8>> {
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let n = e.file_name().into_encoded_bytes();
        if !shell::is_num(&n) {
            continue;
        }
        let Ok(cl) = std::fs::read(e.path().join("cmdline")) else {
            continue;
        };
        if reaper_line(&cl, root, name) {
            out.push(n);
        }
    }
    out.sort_by_key(|p| shell::dec(p).unwrap_or(0));
    out
}

/// Whether CMDLINE (NUL-ended words) is box NAME's reaper: `((/usr/bin/)?bash )?ROOT/bin/omabox _reap
/// NAME ` at its start (the binary's since the switch, #324 wave 6-flip; bash's before it), or the
/// port's, `ROOT/build(/bin)?/omabox _reap NAME ` (bash's hand-off exec'd it; in build's bin/ before
/// wave 6-front).
fn reaper_line(cmdline: &[u8], root: &[u8], name: &[u8]) -> bool {
    let words = cmdline.strip_suffix(b"\0").unwrap_or(cmdline);
    let line: Vec<u8> = words
        .iter()
        .map(|&c| if c == 0 { b' ' } else { c })
        .collect();
    let tail = cat!(root, "/bin/omabox _reap ", name, " ");
    [b"".as_slice(), b"bash ", b"/usr/bin/bash "]
        .iter()
        .any(|pre| line.starts_with(&cat!(pre, tail)))
        || line
            .strip_prefix(cat!(root, "/build").as_slice())
            .map(|l| l.strip_prefix(b"/bin").unwrap_or(l))
            .is_some_and(|l| l.starts_with(&cat!("/omabox _reap ", name, " ")))
}

/// rm_box: the box dir and its HOME; only a dir under BOXES, and the HOME only when it is this box's
/// or no box's (home_taken: never a box's of another runtime dir, finding 584).
pub fn rm_box(ctx: &Ctx) {
    if !crate::paths::below(&ctx.d, &ctx.boxes) {
        return;
    }
    let homes = crate::paths::homes();
    let home = cat!(homes, "/", ctx.name);
    let mut paths = vec![ctx.d.clone()];
    if let Ok(why) = home_whose(ctx) {
        if crate::homeuse::there(&home) {
            crate::homeuse::note_removed(
                &homes,
                &ctx.name,
                &cat!("with its box dir ", ctx.d, " (rm_box): ", why),
            );
        }
        paths.push(home);
    }
    rm_tree(&cat!("box '", ctx.name, "'"), &paths);
    // (its RAM HOME, #520: the holder killed, which frees the memory, and its folder in /dev/shm)
    crate::homeram::rm_if_free(&ctx.name, &ctx.d);
}

/// home_taken: why this box's name may not have its HOME (HOMES/NAME), when it is another box's: its
/// record names another box dir, which is there (that box is up, or being made, in another runtime
/// dir), or it is in use (a box of an older omabox, which wrote no record, runs on it). None when it
/// is this box's (its record names this box dir; an older omabox's, this box dir's `home` leads to
/// it), or no box's.
pub fn home_taken(ctx: &Ctx) -> Option<Vec<u8>> {
    home_whose(ctx).err()
}

/// home_whose: Ok(why this box's name may have its HOME, as the removal log says it) or
/// Err(home_taken's why not).
fn home_whose(ctx: &Ctx) -> Result<&'static [u8], Vec<u8>> {
    // (an older omabox's folder of videos under this name: moved out first, kept if it cannot be)
    if ctx.name == OLD_RECORDS.as_bytes() {
        let homes = crate::paths::homes();
        move_old_records(&homes);
        if old_records(&homes).is_some() {
            return Err(cat!(
                "holds videos an older omabox's `record stop` wrote there, not all movable to ",
                crate::paths::records()
            ));
        }
    }
    let h = cat!(crate::paths::homes(), "/", ctx.name);
    let p = shell::path(&h);
    if !p.is_dir() || p.is_symlink() {
        return Ok(b"no HOME dir there");
    }
    let rec = crate::homeuse::record(&h);
    match &rec {
        Some(r) if *r == ctx.d => return Ok(b"its record names this box dir"),
        Some(r) if crate::homeuse::there(r) => {
            let at = r
                .strip_suffix(cat!("/", ctx.name).as_slice())
                .unwrap_or(r)
                .to_vec();
            return Err(cat!("is a box's in ", at));
        }
        Some(_) => {}
        None => {
            let link = std::fs::read_link(ctx.at("home")).ok();
            if link.is_some_and(|l| shell::bytes(&l) == cat!(h, "/home").as_slice()) {
                return Ok(b"no record (an older omabox's), and this box dir's home leads to it");
            }
        }
    }
    if crate::homeuse::Users::scan().uses(&h) {
        return Err(b"is in use (a box this runtime dir does not have runs on it: an older omabox's, or one of another runtime dir)".to_vec());
    }
    Ok(if rec.is_some() {
        b"its record names a box dir that is not there, and nothing uses it"
    } else {
        b"no record (an older omabox's), and nothing uses it"
    })
}

/// rm_tree WHAT PATH...: rm -rf, after making each dir writable again (a user manager's mode-000
/// runtime dirs; an app's read-only folder in HOME, #264). A link is never followed out of the tree:
/// chmod -R follows none it meets inside one, and a PATH that is a link is left out of the chmod
/// (rm removes the link). Not chmod's -P, which coreutils has only since 9.5: an older chmod refused
/// it and made nothing writable (finding 524). Says what is left, rm's first line. Whether all went.
pub fn rm_tree(what: &[u8], paths: &[Vec<u8>]) -> bool {
    rm_tree_with("chmod", what, paths)
}

/// rm_tree with CHMOD as its chmod (a test's stand-in for an older one).
fn rm_tree_with(chmod: &str, what: &[u8], paths: &[Vec<u8>]) -> bool {
    let args = |p: &Vec<u8>| -> OsString { os(p).to_os_string() };
    let trees: Vec<&Vec<u8>> = paths
        .iter()
        .filter(|p| !shell::path(p).is_symlink())
        .collect();
    if !trees.is_empty() {
        let mut c = crate::sig::command(chmod);
        c.args(["-R", "u+rwX", "--"])
            .args(trees.into_iter().map(args))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let _ = crate::sig::run_status(c);
    }
    let mut c = crate::sig::command("rm");
    c.args(["-rf", "--"])
        .args(paths.iter().map(args))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    let r = crate::sig::run_child(c, false, |ch| {
        let mut e = Vec::new();
        if let Some(mut s) = ch.stderr.take() {
            let _ = std::io::Read::read_to_end(&mut s, &mut e);
        }
        e
    });
    let (rc, err) = match r {
        Ok((err, (rc, _))) => (rc, err),
        Err(e) => (127, cat!("rm: ", crate::exec::exec_failed(b"rm", &e).0)),
    };
    if rc == 0 {
        return true;
    }
    let first = err.split(|&c| c == b'\n').next().unwrap_or_default();
    say(cat!("could not remove all of ", what, ": ", first));
    false
}

/// sweep_homes: HOMEs whose box is gone (the runtime dir is cleared at logout or reboot, ~/.cache is
/// not). Gone where it was made: the box dir its record names is not there (an `up` with another
/// runtime dir sees none of this one's boxes, finding 584), and no process uses the HOME (no box has
/// it mounted, nothing has it open). A HOME with no record (an older omabox's) goes only when its box
/// is not in this runtime dir and nothing uses it either. The box dir is made before the HOME, which
/// appears with its record (homeuse::make_home), so a box being set up is never judged gone; one
/// made again between the judgement and the removal is kept (sweep_one, #433). In byte order (bash's
/// glob: the locale's collation, finding 446).
pub fn sweep_homes(ctx: &Ctx) {
    sweep_homes_with(ctx, &|_| {});
}

/// sweep_homes with BETWEEN called with a HOME's name once it is judged gone, before anything is
/// done about it (a test's stand-in for what other processes do meanwhile).
fn sweep_homes_with(ctx: &Ctx, between: &dyn Fn(&[u8])) {
    let homes = crate::paths::homes();
    sweep_leftovers(&homes);
    crate::homeram::sweep();
    move_old_records(&homes);
    let mut users: Option<crate::homeuse::Users> = None;
    for n in shell::glob(&shell::path(&homes), true) {
        if n == OLD_RECORDS.as_bytes() && old_records(&homes).is_some() {
            continue;
        }
        let h = cat!(homes, "/", n);
        let p = shell::path(&h);
        if !p.is_dir() || p.is_symlink() {
            continue;
        }
        let rec = crate::homeuse::record(&h);
        let made_in = rec
            .clone()
            .unwrap_or_else(|| shell::bytes(&ctx.in_boxes(&n)).to_vec());
        if crate::homeuse::there(&made_in) {
            continue;
        }
        let judged = Instant::now();
        if users
            .get_or_insert_with(crate::homeuse::Users::scan)
            .uses(&h)
        {
            continue;
        }
        between(&n);
        sweep_one(&homes, &n, rec.as_deref(), &made_in, judged);
    }
}

/// sweep_one HOMES NAME REC MADE_IN JUDGED: HOMES/NAME, judged gone (its record REC, or none, and
/// its box dir MADE_IN not there, at JUDGED), removed unless a box of its name has been made
/// meanwhile (#433). Between the judgement and the removal (the /proc scan, chmod and rm spawned:
/// 75 ms and more under load) a `down` of the name can finish and an `up` make its box again: rm
/// then took the new box's HOME while that up seeded it. So the name's lock is taken where its box
/// would be made (MADE_IN's runtime dir, whose `up` and `down` hold it while they make or remove a
/// box: one held is left alone), the record and the box dir are looked at again under it, and the
/// HOME moved aside in one rename (HOMES/.swept-PID-NAME) before the lock goes; rm takes it from
/// there. A runtime dir that is not there has no up to wait for: no lock then. A rename refused
/// (HOMES not writable): removed in place, under the lock.
fn sweep_one(homes: &[u8], n: &[u8], rec: Option<&[u8]>, made_in: &[u8], judged: Instant) {
    let h = cat!(homes, "/", n);
    let (at, base) = match made_in.iter().rposition(|&c| c == b'/') {
        Some(i) => (&made_in[..i], &made_in[i + 1..]),
        None => (&b""[..], made_in),
    };
    let lk = cat!(at, "/.lock-", base);
    let lock = if !at.is_empty() && shell::path(at).is_dir() {
        match crate::boxes::lock_file(&shell::path(&lk), Duration::ZERO) {
            Some(l) => Some(l),
            None => return,
        }
    } else {
        None
    };
    let p = shell::path(&h);
    let still = p.is_dir()
        && !p.is_symlink()
        && crate::homeuse::record(&h).as_deref() == rec
        && !crate::homeuse::there(made_in);
    let what = cat!("the HOME of box '", n, "', which is gone");
    let mut trash = None;
    if still {
        crate::homeuse::note_removed(
            homes,
            n,
            &cat!(
                "sweep_homes: ",
                if rec.is_some() {
                    "its record names "
                } else {
                    "no record; no "
                },
                made_in,
                ", not there ",
                judged.elapsed().as_millis().to_string(),
                " ms ago (again under its name's lock), and nothing uses it"
            ),
        );
        let t = cat!(
            homes,
            "/",
            crate::homeuse::SWEPT,
            std::process::id().to_string(),
            "-",
            n
        );
        if std::fs::rename(&p, shell::path(&t)).is_ok() {
            trash = Some(t);
        } else {
            rm_tree(&what, std::slice::from_ref(&h));
        }
    }
    // (a lock file made for no box goes, as down's: removed while held)
    if lock.is_some() && !crate::homeuse::there(made_in) {
        let _ = std::fs::remove_file(shell::path(&lk));
    }
    drop(lock);
    if let Some(t) = trash {
        rm_tree(&what, &[t]);
    }
}

/// Where `record stop` put a jailed agent's recording stopped outside the jail before #433: HOMES/
/// records, among the box HOMEs (finding 684). Its videos now go to paths::records().
const OLD_RECORDS: &str = "records";

/// old_records HOMES: HOMES/records when it is that folder of videos, not a box's HOME: a dir (not a
/// link) with no record and no `home` in it (every box HOME has its `home`, an older omabox's too).
fn old_records(homes: &[u8]) -> Option<Vec<u8>> {
    let h = cat!(homes, "/", OLD_RECORDS);
    let p = shell::path(&h);
    (p.is_dir()
        && !p.is_symlink()
        && crate::homeuse::record(&h).is_none()
        && std::fs::symlink_metadata(shell::path(&cat!(h, "/home"))).is_err())
    .then_some(h)
}

/// move_old_records HOMES: the videos (and their marks, captions and sheets) an omabox before #433
/// left in HOMES/records moved to paths::records(), once, so that no sweep or rm_box ever takes the
/// folder for a gone box's HOME, and a box may be named `records`. Plain files only, never over a
/// file of the same name there (a hard link then the old name removed; on another filesystem a copy
/// under a hidden name linked into place). What cannot be moved stays, and so does the folder
/// (sweep_homes and rm_box leave it); emptied, it goes. A move that moved any says so, one line
/// (whichever runs it: up's sweep, or an up or down of a box named `records`), its recordings
/// counted by their videos; nothing moved, nothing said.
// The move from the old records folder: drop after 1.5.0 (#433, finding 684).
fn move_old_records(homes: &[u8]) {
    let Some(old) = old_records(homes) else {
        return;
    };
    let Ok(rd) = std::fs::read_dir(shell::path(&old)) else {
        return;
    };
    let to = crate::paths::records();
    let mut made = false;
    let (mut videos, mut files) = (0usize, 0usize);
    for e in rd.flatten() {
        if !e.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        if !made {
            made = crate::shots::mkdir_p(&to);
            if !made {
                return;
            }
        }
        let f = e.file_name().as_bytes().to_vec();
        if move_no_replace(&cat!(old, "/", f), &to, &f) {
            files += 1;
            videos += usize::from(f.ends_with(b".mp4"));
        }
    }
    let _ = std::fs::remove_dir(shell::path(&old));
    if files > 0 {
        let (n, what) = if videos > 0 {
            (videos, "recording")
        } else {
            (files, "file")
        };
        say(cat!(
            "moved ",
            n.to_string(),
            " ",
            what,
            if n == 1 { "" } else { "s" },
            " to ",
            crate::whose::tilde(&to),
            " (they were in ",
            crate::whose::tilde(&old),
            ", where a sweep would delete them)"
        ));
    }
}

/// move_no_replace FROM DIR NAME: FROM moved to DIR/NAME unless a file is there already. Whether it went.
fn move_no_replace(from: &[u8], dir: &[u8], name: &[u8]) -> bool {
    let dst = cat!(dir, "/", name);
    let (src, dstp) = (shell::path(from), shell::path(&dst));
    match std::fs::hard_link(&src, &dstp) {
        Ok(()) => return std::fs::remove_file(&src).is_ok(),
        Err(e) if e.raw_os_error() != Some(libc::EXDEV) => return false,
        Err(_) => {}
    }
    let tmp = cat!(dir, "/.moving-", std::process::id().to_string(), "-", name);
    let tmpp = shell::path(&tmp);
    let ok = std::fs::copy(&src, &tmpp).is_ok() && std::fs::hard_link(&tmpp, &dstp).is_ok();
    let _ = std::fs::remove_file(&tmpp);
    ok && std::fs::remove_file(&src).is_ok()
}

/// What sweeps left half done (a sweep's HOME moved aside, an up's HOME being made, each named
/// for its process: `.swept-PID-NAME`, `.new-PID-NAME`) whose process is gone: removed.
fn sweep_leftovers(homes: &[u8]) {
    let Ok(rd) = std::fs::read_dir(shell::path(homes)) else {
        return;
    };
    for e in rd.flatten() {
        let f = e.file_name().as_bytes().to_vec();
        let Some(rest) = [crate::homeuse::SWEPT, crate::homeuse::MAKING]
            .iter()
            .find_map(|pre| f.strip_prefix(pre.as_bytes()))
        else {
            continue;
        };
        let pid = rest.split(|&c| c == b'-').next().unwrap_or_default();
        if pid.is_empty()
            || !pid.iter().all(u8::is_ascii_digit)
            || shell::path(&cat!("/proc/", pid)).exists()
        {
            continue;
        }
        let _ = muted(|| {
            rm_tree(
                &cat!("a box HOME left half made or removed (", f, ")"),
                &[cat!(homes, "/", f)],
            )
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uctx(tag: &str) -> Ctx {
        let b = std::env::temp_dir().join(format!("omabox-ready-{tag}-{}", std::process::id()));
        let b = shell::bytes(&b).to_vec();
        let mut c = Ctx::new(b"up", b.clone());
        c.parsed();
        c.name = b"u".to_vec();
        c.d = cat!(b, "/uo");
        c
    }

    /// A process's state letter (R, S, T, Z...), "" when it is gone.
    fn state(pid: u32) -> String {
        crate::procfs::proc_stat(pid.to_string().as_bytes(), 0)
            .map(|s| String::from_utf8_lossy(&s).into_owned())
            .unwrap_or_default()
    }

    fn until(what: &str, f: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !f() {
            assert!(Instant::now() < end, "waited 5 s for {what}");
            crate::sig::sleep(Duration::from_millis(20));
        }
    }

    /// t_unit_kill_box (#377): the SIGCONT kill_box sends the processes that entered the box goes
    /// to them, never to a process that took one's pid after the list was read (a stopped job of
    /// the user's stays stopped). The test runs itself again in a pid namespace of its own
    /// (`unshare -Urpf`), where it sets ns_last_pid to make the pid be reused.
    /// (#[ignore]: it starts and kills processes; test/run.sh's unit tier runs it.)
    #[test]
    #[ignore = "starts processes: run by test/run.sh (cargo test -- --ignored)"]
    fn kill_box_continues_no_reused_pid() {
        use std::process::{Command, Stdio};
        const NAME: &str = "teardown::tests::kill_box_continues_no_reused_pid";
        if std::env::var_os("OMABOX_TEST_OWN_PIDNS").is_none() {
            let o = Command::new("unshare")
                .args(["-Urpf", "--mount-proc"])
                .arg(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", NAME, "--nocapture"])
                .args(["--test-threads", "1"])
                .env("OMABOX_TEST_OWN_PIDNS", "1")
                .stdin(Stdio::null())
                .output()
                .unwrap();
            let out = cat!(o.stdout, o.stderr);
            let out = String::from_utf8_lossy(&out);
            assert!(
                o.status.success() && out.contains("1 passed"),
                "in a pid namespace of its own: {out}"
            );
            return;
        }
        let sleep = || {
            Command::new("sleep")
                .arg("300")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        };
        // The box: a PID 1 in a pid namespace of its own, in this user namespace.
        let mut unshare = Command::new("unshare")
            .args(["-pf", "sleep", "300"])
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let kids = || crate::procfs::children(unshare.id().to_string().as_bytes());
        until("the box's PID 1", || !kids().is_empty());
        let one = kids().remove(0);
        // A process that entered it (a pid namespace other than the box's).
        let mut e = sleep();
        let ep = e.id();
        let entered = crate::procfs::entered(&one);
        assert!(
            entered.iter().any(|p| p.pid() == ep.to_string().as_bytes()),
            "entered() finds the process that entered the box"
        );
        // It ends, and a stopped job of the user's takes its pid.
        e.kill().unwrap();
        e.wait().unwrap();
        std::fs::write("/proc/sys/kernel/ns_last_pid", (ep - 1).to_string()).unwrap();
        let mut job = sleep();
        assert_eq!(job.id(), ep, "the job took the entered process's pid");
        // SAFETY: a signal to our own child.
        unsafe { libc::kill(job.id() as i32, libc::SIGSTOP) };
        until("the job stopped", || state(job.id()) == "T");
        continue_entered(&entered);
        crate::sig::sleep(Duration::from_millis(200));
        let st = state(job.id());
        let _ = job.kill();
        let _ = job.wait();
        let _ = unshare.kill();
        let _ = unshare.wait();
        assert_eq!(st, "T", "the job that took the pid stays stopped");
    }

    /// t_unit_kill_reapers (#383): down ends the reaper its box dir records (pid and start time),
    /// one started from another ROOT included (a package's vs a checkout's), and never a process
    /// the record names that is not this box's reaper or not started then.
    /// (#[ignore]: it starts and kills processes; test/run.sh's unit tier runs it.)
    #[test]
    #[ignore = "starts processes: run by test/run.sh (cargo test -- --ignored)"]
    fn kill_reapers_by_their_record() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::{Command, Stdio};
        let ctx = uctx("kr");
        let _ = std::fs::remove_dir_all(shell::path(&ctx.boxes));
        let other = cat!(ctx.boxes, "/other/bin");
        std::fs::create_dir_all(shell::path(&other)).unwrap();
        std::fs::create_dir_all(shell::path(&ctx.d)).unwrap();
        // A reaper of another ROOT's omabox: its words `/usr/bin/bash OTHER/bin/omabox _reap NAME
        // CREATED`, as bash's reapers' were (it reads a pipe it is never sent anything on).
        let script = cat!(other, "/omabox");
        std::fs::write(shell::path(&script), "#!/usr/bin/bash\nread -r _\n").unwrap();
        std::fs::set_permissions(shell::path(&script), PermissionsExt::from_mode(0o755)).unwrap();
        let name = String::from_utf8(ctx.name.clone()).unwrap();
        let reaper = |n: &str| {
            Command::new(shell::path(&script))
                .args(["_reap", n, "2026-10-31T00:00:00"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        };
        let mut mine = reaper(&name);
        let mut theirs = reaper(&format!("{name}0"));
        let start = |p: u32| {
            until("its start time", || {
                crate::procfs::read(p.to_string().as_bytes(), "cmdline")
                    .is_some_and(|c| crate::exit::contains(&c, b"_reap"))
            });
            String::from_utf8(crate::procfs::proc_start(p.to_string().as_bytes()).unwrap()).unwrap()
        };
        let record = |p: u32, s: &str| {
            std::fs::write(ctx.at("reaper.pid"), format!("{p} {s}\n")).unwrap();
        };
        let gone = |c: &mut std::process::Child| {
            let end = Instant::now() + Duration::from_secs(3);
            loop {
                if matches!(c.try_wait(), Ok(Some(_))) {
                    return true;
                }
                if Instant::now() >= end {
                    return false;
                }
                crate::sig::sleep(Duration::from_millis(20));
            }
        };
        let (ms, ts) = (start(mine.id()), start(theirs.id()));
        record(theirs.id(), &ts);
        kill_reapers(&ctx);
        assert!(!gone(&mut theirs), "a recorded reaper of another box: left");
        record(mine.id(), "1");
        kill_reapers(&ctx);
        assert!(!gone(&mut mine), "a recorded pid not started then: left");
        record(mine.id(), &ms);
        kill_reapers(&ctx);
        let ended = gone(&mut mine);
        let _ = mine.kill();
        let _ = theirs.kill();
        let _ = mine.wait();
        let _ = theirs.wait();
        let _ = std::fs::remove_dir_all(shell::path(&ctx.boxes));
        assert!(ended, "the box's recorded reaper, another ROOT's: ended");
    }

    /// t_unit_rm_tree (#264): rm_box takes the box dir and its HOME, read-only dirs and all;
    /// sweep_homes a gone box's HOME too, never through a link; a removal that still fails is
    /// said, with rm's first complaint.
    #[test]
    fn rm_tree_as_bash() {
        let r = std::env::temp_dir().join(format!("omabox-rmt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        let r = r.to_str().unwrap().to_string();
        let mode = |p: &str, m: u32| {
            std::fs::set_permissions(p, std::os::unix::fs::PermissionsExt::from_mode(m)).unwrap();
        };
        let mk = |b: &str| {
            let (run, home) = (
                format!("{r}/run/omabox/{b}/run/x"),
                format!("{r}/cache/omabox/{b}/home/locked/dest"),
            );
            std::fs::create_dir_all(&run).unwrap();
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(format!("{home}/f"), "").unwrap();
            mode(&home, 0o555);
            mode(&format!("{r}/cache/omabox/{b}/home/locked"), 0o555);
            mode(&run, 0o000);
        };
        mk("b1");
        mk("b2");
        mode(&format!("{r}/run/omabox/b2/run/x"), 0o755);
        std::fs::remove_dir_all(format!("{r}/run/omabox/b2")).unwrap(); // b2: a box that is gone, its HOME left
        std::fs::create_dir_all(format!("{r}/outside/keep")).unwrap();
        mode(&format!("{r}/outside/keep"), 0o555);
        std::os::unix::fs::symlink(format!("{r}/outside"), format!("{r}/cache/omabox/b3")).unwrap();
        // (b5: a box whose HOME is a link, given to rm_tree itself)
        std::fs::create_dir_all(format!("{r}/run/omabox/b5")).unwrap();
        std::os::unix::fs::symlink(format!("{r}/outside"), format!("{r}/cache/omabox/b5")).unwrap();
        let mut ctx = Ctx::new(b"down", format!("{r}/run/omabox").into_bytes());
        ctx.name = b"b1".to_vec();
        ctx.d = format!("{r}/run/omabox/b1").into_bytes();
        let mut ctx5 = Ctx::new(b"down", format!("{r}/run/omabox").into_bytes());
        ctx5.name = b"b5".to_vec();
        ctx5.d = format!("{r}/run/omabox/b5").into_bytes();
        let env = [("XDG_CACHE_HOME", Some(format!("{r}/cache")))];
        let env: Vec<(&str, Option<&str>)> = env.iter().map(|(k, v)| (*k, v.as_deref())).collect();
        let ((), said) = crate::exit::heard(|| {
            shell::with_env(&env, || {
                rm_box(&ctx);
                rm_box(&ctx5);
                sweep_homes(&ctx);
            })
        });
        let left: Vec<bool> = [
            "run/omabox/b1",
            "cache/omabox/b1",
            "cache/omabox/b2",
            "run/omabox/b5",
        ]
        .iter()
        .map(|p| std::path::Path::new(&format!("{r}/{p}")).exists())
        .collect();
        assert_eq!(
            (said.as_str(), left),
            ("", vec![false, false, false, false]),
            "rm_box: the box dir and its HOME go, read-only dirs and all; sweep_homes: a gone box's too"
        );
        assert!(
            std::fs::symlink_metadata(format!("{r}/cache/omabox/b5")).is_err(),
            "...a HOME that is a link: the link goes"
        );
        let keep = std::fs::metadata(format!("{r}/outside/keep")).unwrap();
        assert!(
            keep.permissions().readonly(),
            "...a link in the cache is not followed (what it points to keeps its modes)"
        );
        // Finding 584: a HOME whose record names a box dir of another runtime dir that is there (b7) is
        // that box's: kept by sweep_homes and by this runtime dir's rm_box of the same name, which up
        // refuses; one whose record names a gone box dir (b8) goes, though this runtime dir has a box
        // dir of its name; the box's own (b9: its record names it) goes with it.
        for (b, made_in) in [("b7", "run2"), ("b8", "gone"), ("b9", "run")] {
            std::fs::create_dir_all(format!("{r}/cache/omabox/{b}/home")).unwrap();
            let d = format!("{r}/{made_in}/omabox/{b}").into_bytes();
            assert!(crate::homeuse::write_record(
                format!("{r}/cache/omabox/{b}").as_bytes(),
                &d
            ));
        }
        std::fs::create_dir_all(format!("{r}/run2/omabox/b7")).unwrap();
        std::fs::create_dir_all(format!("{r}/run/omabox/b8")).unwrap();
        std::fs::create_dir_all(format!("{r}/run/omabox/b9")).unwrap();
        let at = |b: &str| {
            let mut c = Ctx::new(b"up", format!("{r}/run/omabox").into_bytes());
            c.name = b.as_bytes().to_vec();
            c.d = format!("{r}/run/omabox/{b}").into_bytes();
            c
        };
        let (c7, c9) = (at("b7"), at("b9"));
        let taken = shell::with_env(&env, || {
            sweep_homes(&ctx);
            let t = home_taken(&c7);
            rm_box(&c7);
            rm_box(&c9);
            t
        });
        let there = |p: &str| std::path::Path::new(&format!("{r}/{p}")).exists();
        assert_eq!(
            (
                there("cache/omabox/b7/home"),
                there("cache/omabox/b8"),
                there("cache/omabox/b9")
            ),
            (true, false, false),
            "a HOME of a box in another runtime dir is kept; one whose box is gone where it was made goes"
        );
        assert_eq!(
            taken,
            Some(format!("is a box's in {r}/run2/omabox").into_bytes()),
            "...and up's name there is refused, saying where that box is"
        );
        // (a chmod as coreutils' before 9.5, Ubuntu 24.04's, which refuses -P: finding 524)
        std::fs::create_dir_all(format!("{r}/old")).unwrap();
        std::fs::write(
            format!("{r}/old/chmod"),
            "#!/bin/sh\nfor a; do [ \"$a\" != -P ] || { echo \"chmod: invalid option -- 'P'\" >&2; exit 1; }; done\nexec chmod \"$@\"\n",
        )
        .unwrap();
        mode(&format!("{r}/old/chmod"), 0o755);
        mk("b6");
        let gone = crate::exit::heard(|| {
            rm_tree_with(
                &format!("{r}/old/chmod"),
                b"box 'b6'",
                &[
                    format!("{r}/run/omabox/b6").into_bytes(),
                    format!("{r}/cache/omabox/b6").into_bytes(),
                ],
            )
        });
        assert_eq!(
            (
                gone,
                std::path::Path::new(&format!("{r}/cache/omabox/b6")).exists()
            ),
            ((true, String::new()), false),
            "...with a chmod that has no -P too"
        );
        // (rm's own complaint: HOMEs' folder not writable, so the HOME itself cannot go; not as root)
        if crate::procfs::euid() != 0 {
            mk("b4");
            mode(&format!("{r}/run/omabox/b4/run/x"), 0o755);
            std::fs::remove_dir_all(format!("{r}/run/omabox/b4")).unwrap();
            mode(&format!("{r}/cache/omabox"), 0o555);
            let ((), said) = crate::exit::heard(|| shell::with_env(&env, || sweep_homes(&ctx)));
            // (omabox's words, then rm's first complaint, which names the HOME: rm's own words are
            // in the machine's language, so only its name and the path are checked)
            let head = "omabox: could not remove all of the HOME of box 'b4', which is gone: rm: ";
            assert!(
                said.starts_with(head)
                    && said.contains(&format!("'{r}/cache/omabox/b4'"))
                    && said.ends_with('\n')
                    && said.lines().count() == 1,
                "...a removal that still fails: said, with rm's first complaint: {said}"
            );
            mode(&format!("{r}/cache/omabox"), 0o755);
        }
        let _ = std::process::Command::new("chmod")
            .args(["-R", "u+rwX", &r])
            .status();
        std::fs::remove_dir_all(&r).unwrap();
    }

    /// #433: a HOME sweep_homes judged gone, made again for a new box of its name before the sweep
    /// got to it (a `down` then an `up` of the name, while another process's up sweeps): kept, as
    /// the new box made it. Its up holds the name's lock (sa), or has made it and let go (sb); a
    /// HOME whose box is gone and that nothing is making goes (sc), logged with why; one whose
    /// name's lock is held (sd: a `down` still removing it) is left to that down. What a sweep or
    /// an up left half done, its process gone, goes; a live process's stays.
    #[test]
    fn sweep_keeps_a_home_made_again() {
        let r = std::env::temp_dir().join(format!("omabox-swa-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        let r = r.to_str().unwrap().to_string();
        let boxes = format!("{r}/run/omabox");
        std::fs::create_dir_all(&boxes).unwrap();
        // (each a gone box's HOME, its record naming its box dir in this runtime dir)
        let gone_home = |b: &str| {
            std::fs::create_dir_all(format!("{r}/cache/omabox/{b}/home")).unwrap();
            assert!(crate::homeuse::write_record(
                format!("{r}/cache/omabox/{b}").as_bytes(),
                format!("{boxes}/{b}").as_bytes()
            ));
        };
        for b in ["sa", "sb", "sc", "sd"] {
            gone_home(b);
        }
        let dead = {
            let mut c = std::process::Command::new("true").spawn().unwrap();
            let pid = c.id();
            c.wait().unwrap();
            pid
        };
        for f in [
            format!(".swept-{dead}-old"),
            format!(".new-{dead}-old"),
            format!(".swept-{}-mine", std::process::id()),
        ] {
            std::fs::create_dir_all(format!("{r}/cache/omabox/{f}/home/x")).unwrap();
        }
        let down_lock = crate::boxes::lock_file(
            std::path::Path::new(&format!("{boxes}/.lock-sd")),
            Duration::ZERO,
        )
        .unwrap();
        let mut ctx = Ctx::new(b"up", boxes.clone().into_bytes());
        ctx.name = b"other".to_vec();
        ctx.d = format!("{boxes}/other").into_bytes();
        let held = std::cell::RefCell::new(Vec::new());
        // An up of the name: under its lock, the old HOME removed, the box dir, then the HOME
        // with its record, seeded. sa's up still holds the lock; sb's has let it go.
        let up_again = |n: &[u8]| {
            let b = std::str::from_utf8(n).unwrap().to_string();
            if b == "sc" || b == "sd" {
                return;
            }
            let lk = crate::boxes::lock_file(
                std::path::Path::new(&format!("{boxes}/.lock-{b}")),
                Duration::ZERO,
            )
            .unwrap();
            std::fs::remove_dir_all(format!("{r}/cache/omabox/{b}")).unwrap();
            std::fs::create_dir_all(format!("{boxes}/{b}/run")).unwrap();
            gone_home(&b);
            std::fs::write(format!("{r}/cache/omabox/{b}/home/seeded"), "").unwrap();
            if b == "sa" {
                held.borrow_mut().push(lk);
            }
        };
        let env = [("XDG_CACHE_HOME", Some(format!("{r}/cache")))];
        let env: Vec<(&str, Option<&str>)> = env.iter().map(|(k, v)| (*k, v.as_deref())).collect();
        let ((), said) = crate::exit::heard(|| {
            shell::with_env(&env, || sweep_homes_with(&ctx, &up_again));
        });
        let there = |p: &str| std::path::Path::new(&format!("{r}/{p}")).exists();
        assert_eq!(
            (
                said.as_str(),
                there("cache/omabox/sa/home/seeded"),
                there("cache/omabox/sb/home/seeded"),
                there("cache/omabox/sc"),
                there("cache/omabox/sd/home"),
            ),
            ("", true, true, false, true),
            "a HOME made again for a new box of its name meanwhile is kept (its up holding the lock, or done); a gone box's goes; one whose down holds the lock is left to it"
        );
        let log = std::fs::read_to_string(format!("{r}/cache/omabox/.removed.log")).unwrap();
        assert!(
            log.lines().count() == 1
                && log.contains(": box 'sc''s HOME removed: sweep_homes: its record names ")
                && log.contains(&format!(" pid {} (", std::process::id())),
            "...the one removed is logged, with its remover's pid and why: {log}"
        );
        let mut left: Vec<String> = std::fs::read_dir(format!("{r}/cache/omabox"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                ".removed.log".to_string(),
                format!(".swept-{}-mine", std::process::id()),
                "sa".to_string(),
                "sb".to_string(),
                "sd".to_string()
            ],
            "...what a gone process left half done goes, this one's own stays, and the swept HOME's aside name with it"
        );
        assert!(
            !there("run/omabox/.lock-sc"),
            "...the lock file made for no box goes"
        );
        drop(held);
        drop(down_lock);
        let _ = std::fs::remove_dir_all(&r);
    }

    /// #433, finding 684: the videos an older omabox's `record stop` left in HOMES/records (no
    /// record, no `home`: no box's HOME) are never swept as a gone box's HOME; they move to the
    /// records folder in the data dir, never over a file there, the folder kept while it holds any.
    /// A box named `records` is refused that folder, never removing it, until it is emptied. Each
    /// move that moved any says so once, its recordings counted (videos, not their side files), its
    /// paths with ~; one that moved nothing says nothing.
    #[test]
    fn sweep_keeps_old_records() {
        let r = std::env::temp_dir().join(format!("omabox-sor-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        let r = r.to_str().unwrap().to_string();
        let boxes = format!("{r}/run/omabox");
        let (old, new) = (
            format!("{r}/cache/omabox/records"),
            format!("{r}/data/omabox/records"),
        );
        std::fs::create_dir_all(&boxes).unwrap();
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        for (f, v) in [
            ("omabox-b-1.mp4", "V1"),
            ("omabox-b-1.marks.tsv", "M1"),
            ("omabox-b-2.mp4", "V2"),
            ("omabox-b-3.mp4", "V3"),
        ] {
            std::fs::write(format!("{old}/{f}"), v).unwrap();
        }
        std::fs::write(format!("{new}/omabox-b-2.mp4"), "THERE").unwrap();
        // (gb: a gone box's HOME, swept as before)
        std::fs::create_dir_all(format!("{r}/cache/omabox/gb/home")).unwrap();
        assert!(crate::homeuse::write_record(
            format!("{r}/cache/omabox/gb").as_bytes(),
            format!("{boxes}/gb").as_bytes()
        ));
        let mut ctx = Ctx::new(b"up", boxes.clone().into_bytes());
        ctx.name = b"other".to_vec();
        ctx.d = format!("{boxes}/other").into_bytes();
        let mut rec = Ctx::new(b"up", boxes.clone().into_bytes());
        rec.name = b"records".to_vec();
        rec.d = format!("{boxes}/records").into_bytes();
        let env = [
            ("XDG_CACHE_HOME", Some(format!("{r}/cache"))),
            ("XDG_DATA_HOME", Some(format!("{r}/data"))),
            ("HOME", Some(r.clone())),
        ];
        let moved = |n: &str| {
            format!(
                "omabox: moved {n} to ~/data/omabox/records (they were in ~/cache/omabox/records, where a sweep would delete them)\n"
            )
        };
        let env: Vec<(&str, Option<&str>)> = env.iter().map(|(k, v)| (*k, v.as_deref())).collect();
        let read = |p: &str| std::fs::read_to_string(format!("{r}/{p}")).ok();
        let ((), said) = crate::exit::heard(|| shell::with_env(&env, || sweep_homes(&ctx)));
        assert_eq!(
            (
                said.as_str(),
                read("cache/omabox/records/omabox-b-2.mp4"),
                read("data/omabox/records/omabox-b-1.mp4"),
                read("data/omabox/records/omabox-b-1.marks.tsv"),
                read("data/omabox/records/omabox-b-2.mp4"),
                std::path::Path::new(&format!("{r}/cache/omabox/gb")).exists(),
            ),
            (
                moved("2 recordings").as_str(),
                Some("V2".into()),
                Some("V1".into()),
                Some("M1".into()),
                Some("THERE".into()),
                false
            ),
            "the old records folder is not swept: its videos moved to the data dir's (said once, 2 recordings), one whose name is taken there kept where it was; a gone box's HOME still goes"
        );
        let ((taken, ()), said) =
            crate::exit::heard(|| shell::with_env(&env, || (home_taken(&rec), rm_box(&rec))));
        assert!(
            taken.is_some_and(|w| crate::exit::contains(&w, b"older omabox's `record stop`"))
                && read("cache/omabox/records/omabox-b-2.mp4").as_deref() == Some("V2")
                && said.is_empty(),
            "...a box named records is refused it, and its rm_box leaves it (nothing moved: nothing said): {said:?}"
        );
        std::fs::remove_file(format!("{new}/omabox-b-2.mp4")).unwrap();
        let ((), said) = crate::exit::heard(|| shell::with_env(&env, || sweep_homes(&ctx)));
        assert_eq!(
            (
                said.as_str(),
                read("data/omabox/records/omabox-b-2.mp4"),
                std::path::Path::new(&old).exists(),
                shell::with_env(&env, || home_taken(&rec)),
            ),
            (
                moved("1 recording").as_str(),
                Some("V2".into()),
                false,
                None
            ),
            "...moved once its name is free (said, 1 recording), the emptied folder gone, the name free for a box"
        );
        let ((), said) = crate::exit::heard(|| shell::with_env(&env, || sweep_homes(&ctx)));
        assert_eq!(said, "", "...and a sweep with nothing to move says nothing");
        let _ = std::fs::remove_dir_all(&r);
    }

    /// move_no_replace across filesystems (/dev/shm's tmpfs to the temp dir; a link where both are
    /// one): the file moved whole, nothing left under a hidden name, never over a file there.
    #[test]
    fn move_no_replace_across() {
        let shm = std::path::Path::new("/dev/shm");
        let src_dir = if shm.is_dir() {
            shm.join(format!("omabox-mnr-{}", std::process::id()))
        } else {
            std::env::temp_dir().join(format!("omabox-mnr-src-{}", std::process::id()))
        };
        let dst = std::env::temp_dir().join(format!("omabox-mnr-{}", std::process::id()));
        for d in [&src_dir, &dst] {
            let _ = std::fs::remove_dir_all(d);
            std::fs::create_dir_all(d).unwrap();
        }
        let b = |p: &std::path::Path| shell::bytes(p).to_vec();
        std::fs::write(src_dir.join("a.mp4"), "A").unwrap();
        std::fs::write(src_dir.join("b.mp4"), "B").unwrap();
        std::fs::write(dst.join("b.mp4"), "THERE").unwrap();
        let moved = (
            move_no_replace(&b(&src_dir.join("a.mp4")), &b(&dst), b"a.mp4"),
            move_no_replace(&b(&src_dir.join("b.mp4")), &b(&dst), b"b.mp4"),
        );
        let mut left: Vec<String> = std::fs::read_dir(&dst)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        let read = |p: std::path::PathBuf| std::fs::read_to_string(p).ok();
        assert_eq!(
            (
                moved,
                left,
                read(dst.join("a.mp4")),
                read(src_dir.join("a.mp4")),
                read(dst.join("b.mp4")),
                read(src_dir.join("b.mp4")),
            ),
            (
                (true, false),
                vec!["a.mp4".to_string(), "b.mp4".to_string()],
                Some("A".into()),
                None,
                Some("THERE".into()),
                Some("B".into())
            ),
            "moved whole, its old name gone; one whose name is taken kept where it was"
        );
        let _ = std::fs::remove_dir_all(&src_dir);
        let _ = std::fs::remove_dir_all(&dst);
    }

    #[test]
    fn reapers_by_their_command_line() {
        let (r, n): (&[u8], &[u8]) = (b"/r", b"b1");
        assert!(reaper_line(
            b"bash\0/r/bin/omabox\0_reap\0b1\x00123\x00",
            r,
            n
        ));
        assert!(reaper_line(
            b"/usr/bin/bash\0/r/bin/omabox\0_reap\0b1\x00123\x00",
            r,
            n
        ));
        // (the binary's own, since the switch: no bash before it)
        assert!(reaper_line(b"/r/bin/omabox\0_reap\0b1\x00123\x00", r, n));
        assert!(!reaper_line(b"/r/bin/omabox\0_reap\0b10\x00123\x00", r, n));
        assert!(!reaper_line(b"/x/r/bin/omabox\0_reap\0b1\x00123\x00", r, n));
        assert!(!reaper_line(
            b"bash\0/r/bin/omabox\0_reap\0b10\x00123\x00",
            r,
            n
        ));
        assert!(!reaper_line(
            b"sh\0/r/bin/omabox\0_reap\0b1\x00123\x00",
            r,
            n
        ));
        // (the name the last word: no space after it in pgrep's line)
        assert!(!reaper_line(b"bash\0/r/bin/omabox\0_reap\0b1\0", r, n));
        // (the Rust half's, which bash's hand-off exec'd)
        for sub in [&b""[..], b"/bin"] {
            let b = cat!("/r/build", sub);
            assert!(reaper_line(&cat!(b, "/omabox\0_reap\0b1\x00123\x00"), r, n));
            assert!(!reaper_line(
                &cat!(b, "/omabox\0_reap\0b10\x00123\x00"),
                r,
                n
            ));
        }
        assert!(!reaper_line(b"/x/build/omabox\0_reap\0b1\x00123\x00", r, n));
        assert!(!reaper_line(
            b"/r/build/lib/omabox\0_reap\0b1\x00123\x00",
            r,
            n
        ));
    }

    /// #383: a recorded reaper is checked by its words with any ROOT; the record is two numbers.
    #[test]
    fn reapers_by_their_record_words() {
        let n: &[u8] = b"b1";
        for pre in [&b""[..], b"bash\0", b"/usr/bin/bash\0"] {
            for exe in ["/r/bin/omabox", "/usr/bin/omabox", "/x/build/omabox"] {
                let cl = cat!(pre, exe, "\0_reap\0b1\x00123\x00");
                assert!(reaper_of(&cl, n), "{cl:?}");
                assert!(!reaper_of(&cat!(pre, exe, "\0_reap\0b10\x00123\x00"), n));
                assert!(
                    !reaper_of(&cat!(pre, exe, "\0_reap\0b1\0"), n),
                    "no CREATED"
                );
                assert!(!reaper_of(&cat!(pre, exe, "\0up\0b1\x00123\x00"), n));
            }
        }
        assert!(
            !reaper_of(b"omabox\0_reap\0b1\x00123\x00", n),
            "a path only"
        );
        assert!(!reaper_of(b"/r/bin/omaboxx\0_reap\0b1\x00123\x00", n));
        assert!(!reaper_of(b"sh\0/r/bin/omabox\0_reap\0b1\x00123\x00", n));
        assert!(!reaper_of(b"", n));
        let ctx = uctx("rr");
        std::fs::create_dir_all(shell::path(&ctx.d)).unwrap();
        assert!(record_reaper(&ctx), "record_reaper writes the record");
        let me = std::process::id().to_string().into_bytes();
        let start = crate::procfs::proc_start(&me).unwrap();
        assert_eq!(
            recorded_reaper(&ctx.d),
            Some((me, start)),
            "...its pid, its start"
        );
        // (#607: this process is no reaper, whatever its record says; nor is one of the name's made
        // at another time this box's)
        assert!(
            !reaper_recorded(&ctx),
            "recorded, but not a reaper: none alive"
        );
        assert!(!reaper_running(&ctx.name, b"123"), "none in /proc");
        for bad in ["", "1", "1 2 3", "x 2", "1 -2"] {
            std::fs::write(ctx.at(REAPER_PID), bad).unwrap();
            assert_eq!(recorded_reaper(&ctx.d), None, "{bad:?}: no record");
        }
        let _ = std::fs::remove_dir_all(shell::path(&ctx.boxes));
    }
}
