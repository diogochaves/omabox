//! A box HOME in RAM (#520, finding 794): `up --home-ram SIZE`, opt-in only. A box's HOME is on disk
//! (finding 50); this one is a tmpfs of its own, capped at SIZE, so a run that writes a lot into HOME
//! wears no drive, and one that outgrows SIZE gets ENOSPC in the box, never more of the host's memory.
//!
//! A user cannot mount on the host, and a plain folder in /dev/shm has no cap of its own. So a small
//! holder process (`omabox _homeram DIR SIZE`, detached) makes a user and mount namespace of its own,
//! mounts the capped tmpfs over DIR (`/dev/shm/omabox-UID/NAME`, 0700) there, and waits; the box is
//! started inside that namespace (launch.sh's `_homeram-enter`, through a pidfd), so bwrap binds
//! DIR/home as the box's HOME.
//! The host reaches it through the holder: DIR/home on the host is a link to
//! `/proc/HOLDER/root/DIR/home`, which the kernel follows into the holder's namespace, and the box
//! dir's `home` links to DIR/home as for a disk HOME. So `path --home`, a host script writing into it,
//! and the logs after a crash work while the holder lives: until `down` (or the sweep of a gone box)
//! kills it, which frees the memory, and removes DIR. realpath cannot follow the holder's link (it
//! reads `/proc/N/root` as `/`): omabox's resolvers walk under that root instead (jump, host_form),
//! only for a holder checked by a pidfd and its recorded start time (holder_root_dir).

use crate::cat;
use crate::shell;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::process::ExitCode;

/// The file in DIR (on the host) naming the box dir it was made for, as homeuse's record.
const RECORD: &str = "box-dir";
/// The file in DIR (on the host): the holder's pid and start time.
const HOLDER: &str = "holder";
/// The file in DIR (on the host): SIZE in bytes.
const SIZE: &str = "size";
/// Where a RAM HOME is made, then renamed to its name (`.new-PID-NAME`).
const MAKING: &str = ".new-";

/// /dev/shm/omabox-UID: every RAM HOME of this user, 0700.
pub fn root() -> Vec<u8> {
    format!("/dev/shm/omabox-{}", crate::procfs::uid()).into_bytes()
}

/// DIR of box NAME's RAM HOME.
pub fn dir(name: &[u8]) -> Vec<u8> {
    cat!(root(), "/", name)
}

/// The HOME's path on the host (DIR/home, the link into the holder's namespace).
pub fn home(name: &[u8]) -> Vec<u8> {
    cat!(dir(name), "/home")
}

/// parse_size V: bytes of `N`, `NK`, `NM`, `NG` or `NT` (binary units, as tmpfs takes them; `KiB`,
/// `MB`, any case, are the same), more than 0. None for anything else.
pub fn parse_size(v: &[u8]) -> Option<u64> {
    let s = std::str::from_utf8(v).ok()?.trim();
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    let (n, unit) = s.split_at(digits);
    let n: u64 = n.parse().ok()?;
    let shift = match unit.to_ascii_lowercase().as_str() {
        "" | "b" => 0,
        "k" | "kb" | "kib" => 10,
        "m" | "mb" | "mib" => 20,
        "g" | "gb" | "gib" => 30,
        "t" | "tb" | "tib" => 40,
        _ => return None,
    };
    n.checked_mul(1u64 << shift).filter(|&b| b > 0)
}

/// human BYTES: `512M`, `2G`, `1.5G` (binary units, one decimal past a whole one).
pub fn human(b: u64) -> String {
    let units = [(40, "T"), (30, "G"), (20, "M"), (10, "K")];
    for (sh, u) in units {
        let one = 1u64 << sh;
        if b >= one {
            let tenths = (u128::from(b) * 10 / u128::from(one)) as u64;
            return if tenths % 10 == 0 {
                format!("{}{u}", tenths / 10)
            } else {
                format!("{}.{}{u}", tenths / 10, tenths % 10)
            };
        }
    }
    format!("{b}B")
}

/// MemAvailable of /proc/meminfo (MEMINFO), in bytes: the RAM the kernel says can be taken without
/// swapping. None when it is not there.
pub fn mem_available_in(meminfo: &[u8]) -> Option<u64> {
    meminfo.split(|&c| c == b'\n').find_map(|l| {
        let r = l.strip_prefix(b"MemAvailable:")?;
        let t = std::str::from_utf8(r).ok()?.trim();
        let kb: u64 = t.strip_suffix("kB")?.trim().parse().ok()?;
        kb.checked_mul(1024)
    })
}

pub fn mem_available() -> Option<u64> {
    mem_available_in(&std::fs::read("/proc/meminfo").ok()?)
}

/// The smallest SIZE up takes: a seeded HOME already holds 15-20 MB (an Omarchy box's look, a desk
/// box's copy of your desktop), so less leaves a run next to nothing.
pub const MIN: u64 = 64 << 20;

/// too_small SIZE: why up refuses SIZE (below MIN), or None.
pub fn too_small(size: u64) -> Option<Vec<u8>> {
    (size < MIN).then(|| {
        cat!(
            "up: --home-ram ",
            human(size),
            " is less than ",
            human(MIN),
            ": a seeded HOME already holds 15-20 MB of it (its look, its config), which would leave a run next to nothing"
        )
    })
}

/// The inodes of a SIZE tmpfs: one per 4 KiB of it. Each costs the kernel ~0.6 KiB of its own memory
/// (the inode and its dentry, outside the size cap: 200,000 empty files took ~123 MiB), so its
/// memory stays within ~15% of SIZE; files of 4 KiB and more fill the size first.
pub fn nr_inodes(size: u64) -> u64 {
    (size / 4096).max(1024)
}

/// too_big SIZE: why up refuses SIZE (more than the RAM free now), or None.
pub fn too_big(size: u64) -> Option<Vec<u8>> {
    let Some(avail) = mem_available() else {
        return Some(
            b"up: --home-ram: could not read MemAvailable in /proc/meminfo, the RAM free now"
                .to_vec(),
        );
    };
    (size > avail).then(|| {
        cat!(
            "up: --home-ram ",
            human(size),
            " is more than the RAM free now (",
            human(avail),
            ", MemAvailable in /proc/meminfo): give a smaller SIZE, or leave --home-ram out for a HOME on disk"
        )
    })
}

/// record N: the box dir DIR of box N names, None when it has none.
fn record(n: &[u8]) -> Option<Vec<u8>> {
    if !root_ok() {
        return None;
    }
    let r = std::fs::read(shell::path(&cat!(dir(n), "/", RECORD))).ok()?;
    let r = shell::strip_nl(&r);
    (r.starts_with(b"/") && !r.contains(&b'\n')).then_some(r)
}

/// Whether box NAME has a RAM HOME (its DIR is there).
pub fn is_ram(name: &[u8]) -> bool {
    let p = shell::path(&dir(name));
    root_ok() && p.is_dir() && !p.is_symlink()
}

/// taken NAME D: why box NAME (box dir D) may not have DIR: it is another box's, whose box dir (in
/// another runtime dir) is there. None when it is this box's or no box's.
pub fn taken(name: &[u8], d: &[u8]) -> Option<Vec<u8>> {
    if !is_ram(name) {
        return None;
    }
    let r = record(name)?;
    (r != d && crate::homeuse::there(&r)).then(|| cat!("is a box's in ", r))
}

/// The holder of box NAME's RAM HOME, when it is still the process DIR's holder file names: its pid.
pub fn holder(name: &[u8]) -> Option<Vec<u8>> {
    if !root_ok() {
        return None;
    }
    let t = std::fs::read(shell::path(&cat!(dir(name), "/", HOLDER))).ok()?;
    holder_of(&t, &dir(name), crate::procfs::proc_start, |pid| {
        std::fs::read(shell::path(&cat!("/proc/", pid, "/cmdline"))).ok()
    })
}

/// holder_of RECORD DIR START CMDLINE: the pid RECORD (a holder file: `PID START`) names, when that
/// process is still DIR's holder: START(pid), its start time now, is the recorded one (a pid reused
/// is not it) and CMDLINE(pid), its command line, is `omabox _homeram DIR ...`. Both, never one alone.
fn holder_of(
    rec: &[u8],
    d: &[u8],
    start_of: impl Fn(&[u8]) -> Option<Vec<u8>>,
    cmdline_of: impl Fn(&[u8]) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    let t = shell::strip_nl(rec);
    let mut w = t.split(|&c| c == b' ');
    let (pid, start) = (w.next()?.to_vec(), w.next()?.to_vec());
    if pid.is_empty() || !pid.iter().all(u8::is_ascii_digit) || start.is_empty() {
        return None;
    }
    (start_of(&pid).as_deref() == Some(start.as_slice())
        && cmdline_of(&pid).is_some_and(|c| is_holder_cmd(&c, d)))
    .then_some(pid)
}

/// Whether the command line C (NUL-separated) is `omabox _homeram DIR ...`.
fn is_holder_cmd(c: &[u8], d: &[u8]) -> bool {
    let w: Vec<&[u8]> = c.split(|&b| b == 0).collect();
    w.len() >= 3 && w[1] == b"_homeram" && w[2] == d
}

/// make NAME D SIZE SCOPE: box NAME's RAM HOME (for box dir D, capped at SIZE bytes), its holder
/// started (in a systemd scope of its own when SCOPE: a `--systemd` or interactive box) and DIR/home linked to
/// it. Err: why not.
pub fn make(name: &[u8], d: &[u8], size: u64, scope: bool) -> Result<(), Vec<u8>> {
    let root = root();
    let new = cat!(root, "/", MAKING, std::process::id().to_string(), "-", name);
    let dest = dir(name);
    make_new(&root, &new)?;
    let made = std::fs::write(shell::path(&cat!(new, "/", RECORD)), cat!(d, "\n")).is_ok()
        && std::fs::write(shell::path(&cat!(new, "/", SIZE)), size.to_string()).is_ok()
        && std::fs::rename(shell::path(&new), shell::path(&dest)).is_ok();
    if !made {
        let _ = std::fs::remove_dir_all(shell::path(&new));
        return Err(cat!("could not make ", dest));
    }
    // (the holder records itself, its pid and start time, before it mounts anything: an up killed
    // from here on leaves a holder remove() and the sweep find by that record, #520 review)
    let pid = start_holder(name, &dest, size, scope).inspect_err(|_| remove(name))?;
    let ok = holder(name).as_deref() == Some(pid.as_slice())
        && std::os::unix::fs::symlink(
            shell::path(&cat!("/proc/", pid, "/root", dest, "/home")),
            shell::path(&cat!(dest, "/home")),
        )
        .is_ok();
    if !ok {
        remove(name);
        return Err(cat!("could not link to the holder of ", dest));
    }
    Ok(())
}

/// make_new ROOT NEW: ROOT made when it is not there (0700, only the user may look in: a link to a
/// box's HOME, its record and its holder) and checked the user's folder, then NEW in it. ROOT is
/// never removed once made (finding 822): another up's sweep or a down removing it while it was empty
/// made this fail between the two.
fn make_new(root: &[u8], new: &[u8]) -> Result<(), Vec<u8>> {
    use std::os::unix::fs::MetadataExt;
    let mut b = std::fs::DirBuilder::new();
    b.mode(0o700);
    if let Err(e) = b.create(shell::path(root))
        && e.kind() != std::io::ErrorKind::AlreadyExists
    {
        return Err(cat!("could not make ", root, ": ", e.to_string()));
    }
    let m = std::fs::symlink_metadata(shell::path(root))
        .map_err(|e| cat!("could not read ", root, ": ", e.to_string()))?;
    if !m.is_dir() || m.uid() != crate::procfs::uid() {
        return Err(cat!(root, " is not a folder of yours"));
    }
    let _ = std::fs::set_permissions(shell::path(root), std::fs::Permissions::from_mode(0o700));
    b.create(shell::path(new))
        .map_err(|e| cat!("could not make ", new, ": ", e.to_string()))
}

/// holder_root_dir R: DIR, when R is `/proc/N/root` of the holder of DIR's RAM HOME, checked with a
/// pidfd held on N: DIR's holder record names N with its start time, and N's command line is
/// `_homeram DIR`. A pid reused, or any other process's root: None.
pub fn holder_root_dir(r: &[u8]) -> Option<Vec<u8>> {
    let n = r.strip_prefix(b"/proc/")?.strip_suffix(b"/root")?;
    if n.is_empty() || !n.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let c = std::fs::read(shell::path(&cat!("/proc/", n, "/cmdline"))).ok()?;
    let w: Vec<&[u8]> = c.split(|&b| b == 0).collect();
    if w.len() < 3 || w[1] != b"_homeram" {
        return None;
    }
    let d = w[2].to_vec();
    let name = d
        .strip_prefix(cat!(root(), "/").as_slice())
        .filter(|s| !s.is_empty() && !s.contains(&b'/') && !s.starts_with(b"."))?
        .to_vec();
    let fd = crate::pidfd::Pidfd::pin(n, || holder(&name).as_deref() == Some(n))?;
    if !fd.alive() {
        return None;
    }
    // (kept for the rest of this process: held() then tells that it lived through every use since)
    let mut p = PINNED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !p.iter().any(|q| q.pid() == n) {
        p.push(fd);
    }
    Some(d)
}

/// Every holder this process checked (holder_root_dir), each by a pidfd kept open.
static PINNED: std::sync::Mutex<Vec<crate::pidfd::Pidfd>> = std::sync::Mutex::new(Vec::new());

/// held: every holder this process checked is still alive, so each read or write it made through a
/// `/proc/N/root` path since reached that holder (a pid cannot be reused while its process lives):
/// to be asked after a use (a copy, a walk, a file opened), which is then refused when false.
pub fn held() -> bool {
    PINNED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .all(crate::pidfd::Pidfd::alive)
}

/// root_ok: /dev/shm/omabox-UID is a folder of the user's, 0700, not a link: only then is anything
/// in it read as a RAM HOME's (records, holders), or swept.
fn root_ok() -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(shell::path(&root()))
        .is_ok_and(|m| m.is_dir() && m.uid() == crate::procfs::uid() && m.mode() & 0o077 == 0)
}

/// shown P: P as a person reads it: under a RAM HOME's holder's root (`/proc/N/root/DIR/...`),
/// the host's stable DIR/... form (DIR/home is the link into it); else P.
pub fn shown(p: &[u8]) -> Vec<u8> {
    let Some(rest) = p.strip_prefix(b"/proc/") else {
        return p.to_vec();
    };
    let Some(i) = rest.iter().position(|&c| c == b'/') else {
        return p.to_vec();
    };
    let Some(after) = rest[i..].strip_prefix(b"/root") else {
        return p.to_vec();
    };
    match holder_root_dir(&cat!("/proc/", &rest[..i], "/root")) {
        Some(d) if crate::paths::at_or_under(after, &d) => after.to_vec(),
        _ => p.to_vec(),
    }
}

/// home_root NAME D: box NAME's RAM HOME (box dir D's) as the host reaches it,
/// `/proc/HOLDER/root/DIR/home`, its holder checked (holder_root_dir). None when it has none, or
/// its holder is gone.
pub fn home_root(name: &[u8], d: &[u8]) -> Option<Vec<u8>> {
    if record(name).as_deref() != Some(d) {
        return None;
    }
    let pid = holder(name)?;
    let r = cat!("/proc/", pid, "/root");
    let dd = holder_root_dir(&r)?;
    Some(cat!(r, dd, "/home"))
}

/// in_ram_home P: P (resolved) is a RAM HOME's folder under its holder's root,
/// `/proc/N/root/DIR/home`, or under it (the holder checked): a box writes there (shots'
/// box_writable: a link in it is never followed, S7).
pub fn in_ram_home(p: &[u8]) -> bool {
    let Some(rest) = p.strip_prefix(b"/proc/") else {
        return false;
    };
    let Some(i) = rest.iter().position(|&c| c == b'/') else {
        return false;
    };
    let Some(after) = rest[i..].strip_prefix(b"/root/") else {
        return false;
    };
    let after = cat!("/", after);
    holder_root_dir(&cat!("/proc/", &rest[..i], "/root"))
        .is_some_and(|d| crate::paths::at_or_under(&after, &cat!(d, "/home")))
}

/// host_home NAME D: box NAME's HOME folder on the host, by its own folder (not the box dir's
/// link): HOMES/NAME/home on disk, or a RAM HOME's home_root. None for a RAM HOME whose holder is
/// gone (nothing to follow its link to).
pub fn host_home(name: &[u8], d: &[u8]) -> Option<Vec<u8>> {
    if ram_box(name, d) {
        home_root(name, d)
    } else {
        Some(cat!(crate::paths::homes(), "/", name, "/home"))
    }
}

/// ram_box NAME D: whether box NAME (box dir D) has a RAM HOME (its record names D), its holder
/// there or not.
pub fn ram_box(name: &[u8], d: &[u8]) -> bool {
    is_ram(name) && record(name).as_deref() == Some(d)
}

/// host_form P: P resolved under a holder's root (`/proc/N/root/...`) as the host's own path when
/// it is not in that holder's tmpfs (its mount namespace is the host's but for DIR); else P.
pub fn host_form(p: Vec<u8>) -> Vec<u8> {
    let Some(rest) = p.strip_prefix(b"/proc/") else {
        return p;
    };
    let Some(i) = rest.iter().position(|&c| c == b'/') else {
        return p;
    };
    let Some(after) = rest[i..].strip_prefix(b"/root") else {
        return p;
    };
    if !(after.is_empty() || after.starts_with(b"/")) {
        return p;
    }
    let r = cat!("/proc/", &rest[..i], "/root");
    match holder_root_dir(&r) {
        Some(d) if crate::paths::at_or_under(after, &d) => p,
        Some(_) if after.is_empty() => b"/".to_vec(),
        Some(_) => after.to_vec(),
        None => p,
    }
}

/// jump DONE NEXT...: when DONE is `/` (or empty) and the parts ahead are `proc`, N, `root` for a
/// checked holder (holder_root_dir), the root it leads to: the resolvers walk on under it rather
/// than read the magic link (which reads `/`, the host's root, where DIR's `home` is a link back).
pub fn jump(done: &[u8], a: &[u8], b: &[u8], c: &[u8]) -> Option<Vec<u8>> {
    if !(done.is_empty() || done == b"/") || a != b"proc" || c != b"root" {
        return None;
    }
    let r = cat!("/proc/", b, "/root");
    holder_root_dir(&r).map(|_| r)
}

/// The holder for box NAME's DIR started (`setsid -f omabox _homeram DIR SIZE`): its pid once its
/// tmpfs is mounted, which it says on its stdout (the line ends when it fails). With SCOPE in a
/// transient systemd scope of its own (`omabox-NAME-home-PID`): a `--systemd` box lives in a scope of
/// its own, and an interactive one in the host Hyprland's cgroup (#618), so a holder left in the
/// caller's cgroup died when that ended (a harness's unit stopped) and left a healthy box whose HOME
/// the host could no longer reach (finding 824). Without a user manager to make one, as without SCOPE.
fn start_holder(name: &[u8], d: &[u8], size: u64, scope: bool) -> Result<Vec<u8>, Vec<u8>> {
    if scope && let Some(r) = run_holder(name, d, size, true) {
        return r;
    }
    run_holder(name, d, size, false)
        .unwrap_or_else(|| Err(b"could not start its holder (setsid)".to_vec()))
}

/// start_holder's one try; None when what starts it (systemd-run, setsid) could not.
fn run_holder(name: &[u8], d: &[u8], size: u64, scope: bool) -> Option<Result<Vec<u8>, Vec<u8>>> {
    use std::io::Read;
    let mut c = if scope {
        let mut c = crate::sig::command("systemd-run");
        c.args(["--user", "--scope", "--quiet", "--collect", "--unit"])
            .arg(shell::path(&cat!(
                "omabox-",
                name,
                "-home-",
                std::process::id().to_string()
            )))
            .args(["--", "setsid"]);
        c
    } else {
        crate::sig::command("setsid")
    };
    c.arg("-f")
        .arg(crate::root().join("bin/omabox"))
        .arg("_homeram")
        .arg(shell::path(d))
        .arg(size.to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut ch = c.spawn().ok()?;
    let (mut out, mut err) = (Vec::new(), Vec::new());
    if let Some(mut s) = ch.stdout.take() {
        let _ = s.read_to_end(&mut out);
    }
    if let Some(mut s) = ch.stderr.take() {
        let _ = s.read_to_end(&mut err);
    }
    // (setsid -f forks the holder off and exits 0, whatever becomes of it)
    let started = ch.wait().is_ok_and(|s| s.success());
    let pid = shell::strip_nl(&out);
    if let Some(p) = pid.strip_prefix(b"ok ")
        && !p.is_empty()
        && p.iter().all(u8::is_ascii_digit)
    {
        return Some(Ok(p.to_vec()));
    }
    if !started {
        return None;
    }
    let why = shell::strip_nl(&err);
    Some(Err(cat!(
        "its holder could not mount a tmpfs for it",
        if why.is_empty() { "" } else { ": " },
        why
    )))
}

/// remove NAME: box NAME's RAM HOME gone: its holder killed (the memory freed once no box has the
/// mount) and DIR removed. The root stays, empty or not (make_new).
pub fn remove(name: &[u8]) {
    let d = dir(name);
    // (S6: held by a pidfd opened while it is still the holder DIR records, its start time and
    // command line; a pid reused meanwhile gets nothing)
    if let Some(pid) = holder(name)
        && let Some(fd) = crate::pidfd::Pidfd::pin(&pid, || holder(name).as_deref() == Some(&pid))
        && fd.signal(libc::SIGKILL)
    {
        // (waited for, up to 2 s: its tmpfs is gone when remove returns, once no box has it)
        let _ = fd.wait(std::time::Duration::from_secs(2));
    }
    if shell::path(&d).is_dir() {
        crate::teardown::rm_tree(&cat!("box '", name, "''s RAM HOME"), &[d]);
    }
}

/// rm_if_free NAME D: box NAME's RAM HOME removed when it is box dir D's or no box's (its record
/// names a box dir that is not there): never another runtime dir's box's.
pub fn rm_if_free(name: &[u8], d: &[u8]) {
    if !is_ram(name) {
        return;
    }
    if taken(name, d).is_none() {
        remove(name);
    }
}

/// sweep: RAM HOMEs whose box is gone (the box dir their record names is not there), and ones left
/// half made by a process that is gone. A reboot empties /dev/shm itself.
pub fn sweep() {
    let root = root();
    let Ok(rd) = std::fs::read_dir(shell::path(&root)) else {
        return;
    };
    for e in rd.flatten() {
        let n = e.file_name().as_bytes().to_vec();
        if let Some(rest) = n.strip_prefix(MAKING.as_bytes()) {
            let pid = rest.split(|&c| c == b'-').next().unwrap_or_default();
            if !pid.is_empty()
                && pid.iter().all(u8::is_ascii_digit)
                && !shell::path(&cat!("/proc/", pid)).exists()
            {
                let _ = crate::exit::muted(|| {
                    crate::teardown::rm_tree(
                        &cat!("a RAM HOME left half made (", n, ")"),
                        &[cat!(root, "/", n)],
                    )
                });
            }
            continue;
        }
        if n.starts_with(b".") || !is_ram(&n) {
            continue;
        }
        // (a box dir there with a box.json or bwrap's info.json is a box's, up or listed dead: its
        // own down takes it; one with neither is an up's that died before box.json, or one being
        // made, which sweep_one tells apart by the name's lock)
        if let Some(r) = record(&n)
            && crate::homeuse::there(&r)
            && (crate::homeuse::there(&cat!(r, "/box.json"))
                || crate::homeuse::there(&cat!(r, "/info.json")))
        {
            continue;
        }
        sweep_one(&n);
    }
}

/// lock_place BOXDIR NAME: where box dir BOXDIR's lock is (its runtime dir's `omabox/.lock-NAME`),
/// when BOXDIR is a runtime dir's `.../omabox/NAME` and that folder is the user's, 0700-ish (no
/// write for others), not a link: a record names any path, and no lock is made or removed elsewhere.
fn lock_place(made_in: &[u8], n: &[u8]) -> Option<Vec<u8>> {
    use std::os::unix::fs::MetadataExt;
    let at = made_in.strip_suffix(cat!("/", n).as_slice())?;
    if !at.ends_with(b"/omabox") {
        return None;
    }
    let m = std::fs::symlink_metadata(shell::path(at)).ok()?;
    (m.is_dir() && m.uid() == crate::procfs::uid() && m.mode() & 0o022 == 0)
        .then(|| cat!(at, "/.lock-", n))
}

/// sweep_one NAME: removed under the name's lock where its box would be made (as homes' sweep_one),
/// its record looked at again under it; a lock held (an up or down of the name) leaves it alone. A
/// box dir there with neither box.json nor info.json, its lock free, is an up's that died before
/// box.json (#520 review): removed with its RAM HOME, as up's own undo would have.
fn sweep_one(n: &[u8]) {
    let rec = record(n);
    let made_in = rec.clone().unwrap_or_default();
    let runtime_there = made_in
        .strip_suffix(cat!("/", n).as_slice())
        .is_some_and(|at| shell::path(at).is_dir());
    let lk = lock_place(&made_in, n);
    // (a box dir's runtime dir is there but its lock cannot be placed: not ours to judge)
    if runtime_there && lk.is_none() {
        return;
    }
    let lock = match &lk {
        Some(lk) => match crate::boxes::lock_file(&shell::path(lk), std::time::Duration::ZERO) {
            Some(l) => Some(l),
            None => return,
        },
        None => None,
    };
    let failed_up = |r: &Vec<u8>| {
        crate::homeuse::there(r)
            && !crate::homeuse::there(&cat!(r, "/box.json"))
            && !crate::homeuse::there(&cat!(r, "/info.json"))
    };
    if record(n) == rec {
        match &rec {
            Some(r) if failed_up(r) && lock.is_some() => {
                remove(n);
                crate::teardown::rm_tree(
                    &cat!("box '", n, "''s dir, left by an up that died"),
                    std::slice::from_ref(r),
                );
            }
            Some(r) if crate::homeuse::there(r) => {}
            // (a box still on its tmpfs, its box dir gone: a runtime dir cleared at a logout while
            // its processes live on, or removed by hand; finding 823) kept, as a disk HOME a
            // process uses is: killing the holder frees nothing then, and loses the way to its files
            _ if mounted_elsewhere(n) => {}
            _ => remove(n),
        }
    }
    if let Some(lk) = &lk
        && !crate::homeuse::there(&made_in)
    {
        let _ = std::fs::remove_file(shell::path(lk));
    }
    drop(lock);
}

/// mounted_elsewhere NAME: a process other than the holder of box NAME's RAM HOME has its tmpfs
/// (a box on it): one in the holder's own mount namespace, or one in another whose mounts have the
/// tmpfs's device. False when the holder is gone (no device to know it by; nothing to free by
/// killing it), true when /proc cannot be read.
fn mounted_elsewhere(name: &[u8]) -> bool {
    let Some(pid) = holder(name) else {
        return false;
    };
    let p = |f: &str| shell::path(&cat!("/proc/", pid, "/", f));
    let (Ok(ns), Ok(mi)) = (
        std::fs::read_link(p("ns/mnt")),
        std::fs::read(p("mountinfo")),
    ) else {
        return true;
    };
    let d = dir(name);
    let Some(dev) = tmpfs_dev(&mi, &d) else {
        return true;
    };
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return true;
    };
    let mut seen = std::collections::HashSet::new();
    seen.insert(ns.clone());
    for e in rd.flatten() {
        let n = e.file_name();
        let n = n.as_bytes();
        if n == pid.as_slice() || n.is_empty() || !n.iter().all(u8::is_ascii_digit) {
            continue;
        }
        let Ok(their) = std::fs::read_link(e.path().join("ns/mnt")) else {
            continue;
        };
        if their == ns {
            return true;
        }
        if seen.insert(their)
            && let Ok(m) = std::fs::read(e.path().join("mountinfo"))
            && has_dev(&m, &dev)
        {
            return true;
        }
    }
    false
}

/// tmpfs_dev MOUNTINFO DIR: the device (`MAJ:MIN`) of the `omabox-home` tmpfs mounted at DIR in
/// MOUNTINFO (a holder's), None when there is none.
fn tmpfs_dev(mi: &[u8], d: &[u8]) -> Option<Vec<u8>> {
    mi.split(|&c| c == b'\n').find_map(|l| {
        let w: Vec<&[u8]> = l.split(|&c| c == b' ').collect();
        let sep = w.iter().position(|x| *x == b"-")?;
        (w.len() > sep + 2
            && w.get(4) == Some(&d)
            && w[sep + 1] == b"tmpfs"
            && w[sep + 2] == b"omabox-home")
            .then(|| w[2].to_vec())
    })
}

/// has_dev MOUNTINFO DEV: a mount in MOUNTINFO is of device DEV.
fn has_dev(mi: &[u8], dev: &[u8]) -> bool {
    mi.split(|&c| c == b'\n')
        .any(|l| l.split(|&c| c == b' ').nth(2) == Some(dev))
}

/// usage NAME D: (SIZE, bytes used) of the RAM HOME of box NAME (box dir D: never another runtime
/// dir's box of that name); used None when its tmpfs cannot be reached (the holder gone).
pub fn usage(name: &[u8], d: &[u8]) -> Option<(u64, Option<u64>)> {
    if !is_ram(name) || record(name).as_deref() != Some(d) {
        return None;
    }
    let size: u64 = std::fs::read_to_string(shell::path(&cat!(dir(name), "/", SIZE)))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let used = home_root(name, d).and_then(|h| {
        let p = std::ffi::CString::new(h).ok()?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: a NUL-ended path and a statvfs of ours.
        (unsafe { libc::statvfs(p.as_ptr(), &mut st) } == 0)
            .then(|| (st.f_blocks - st.f_bfree) * st.f_frsize)
    });
    Some((size, used))
}

/// `omabox _homeram DIR SIZE`: the holder. A user and mount namespace of its own (the user's own
/// uid and gid mapped), a tmpfs of SIZE bytes, 0700, nosuid and nodev, over DIR in it, DIR/home made,
/// `ok PID` said on stdout; then it waits until it is killed. Run before any thread is started.
pub fn holder_main(args: &[OsString]) -> ExitCode {
    let fail = |why: &str| {
        eprintln!("{why}");
        ExitCode::from(1)
    };
    let (Some(d), Some(size)) = (args.first(), args.get(1)) else {
        return fail("usage: omabox _homeram DIR SIZE");
    };
    let d = d.as_bytes().to_vec();
    let Some(size) = parse_size(size.as_bytes()) else {
        return fail("_homeram: SIZE is a number of bytes");
    };
    if !d.starts_with(b"/") || !shell::path(&d).is_dir() {
        return fail("_homeram: DIR is a folder's absolute path");
    }
    // Its own record first, on the host's DIR (hidden in its namespace once mounted over): its pid
    // and start time, so whatever happens to the up that started it, it is found and ended.
    let me = std::process::id().to_string();
    let rec = cat!(
        me,
        " ",
        crate::procfs::proc_start(me.as_bytes()).unwrap_or_default(),
        "\n"
    );
    let tmp = cat!(d, "/", HOLDER, ".new");
    if std::fs::write(shell::path(&tmp), rec).is_err()
        || std::fs::rename(shell::path(&tmp), shell::path(&cat!(d, "/", HOLDER))).is_err()
    {
        return fail("_homeram: could not record itself in DIR");
    }
    // SAFETY: plain calls with values of ours, in a process with one thread.
    let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
    if unsafe { libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNS) } != 0 {
        return fail(&format!(
            "_homeram: unshare: {}",
            std::io::Error::last_os_error()
        ));
    }
    let maps = std::fs::write("/proc/self/setgroups", "deny").is_ok()
        && std::fs::write("/proc/self/uid_map", format!("{uid} {uid} 1\n")).is_ok()
        && std::fs::write("/proc/self/gid_map", format!("{gid} {gid} 1\n")).is_ok();
    if !maps {
        return fail("_homeram: could not map the user into its namespace");
    }
    let (Ok(src), Ok(at), Ok(fs), Ok(opts)) = (
        std::ffi::CString::new("omabox-home"),
        std::ffi::CString::new(d.clone()),
        std::ffi::CString::new("tmpfs"),
        std::ffi::CString::new(format!(
            "size={size},nr_inodes={},mode=0700",
            nr_inodes(size)
        )),
    ) else {
        return fail("_homeram: a NUL in DIR");
    };
    // SAFETY: NUL-ended strings of ours.
    let r = unsafe {
        libc::mount(
            src.as_ptr(),
            at.as_ptr(),
            fs.as_ptr(),
            libc::MS_NOSUID | libc::MS_NODEV,
            opts.as_ptr().cast(),
        )
    };
    if r != 0 {
        return fail(&format!(
            "_homeram: mount: {}",
            std::io::Error::last_os_error()
        ));
    }
    let mut b = std::fs::DirBuilder::new();
    b.mode(0o700);
    if let Err(e) = b.create(shell::path(&cat!(d, "/home"))) {
        return fail(&format!("_homeram: mkdir home: {e}"));
    }
    let _ = std::env::set_current_dir("/");
    println!("ok {}", std::process::id());
    // (stdout and stderr closed: the up that reads them is not kept waiting)
    if let Ok(null) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/null")
    {
        use std::os::fd::AsRawFd;
        // SAFETY: dup2 onto the standard fds from a descriptor we own.
        unsafe {
            libc::dup2(null.as_raw_fd(), 1);
            libc::dup2(null.as_raw_fd(), 2);
        }
    }
    loop {
        // SAFETY: pause takes nothing.
        unsafe {
            libc::pause();
        }
    }
}

/// `omabox _homeram-enter NAME -- CMD...`: CMD run in the user and mount namespaces of box NAME's
/// RAM HOME holder (launch.sh's, the box's start). The holder is taken by a pidfd, checked while it
/// is held (its record's start time, its command line), and entered through that same pidfd
/// (setns), so a pid reused between the check and the entry is never entered. Run before any
/// thread is started (setns into a user namespace wants one).
pub fn enter_main(args: &[OsString]) -> ExitCode {
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    let fail = |why: &[u8]| {
        eprintln!("omabox: {}", String::from_utf8_lossy(why));
        ExitCode::from(1)
    };
    let (Some(name), Some(sep)) = (args.first(), args.get(1)) else {
        return fail(b"usage: omabox _homeram-enter NAME -- CMD...");
    };
    let name = name.as_bytes().to_vec();
    if sep != "--" || args.len() < 3 {
        return fail(b"usage: omabox _homeram-enter NAME -- CMD...");
    }
    let Some(pid) = holder(&name) else {
        return fail(&cat!(
            "box '",
            name,
            "''s RAM HOME has no holder (",
            dir(&name),
            ")"
        ));
    };
    let Ok(n) = std::str::from_utf8(&pid)
        .unwrap_or_default()
        .parse::<libc::pid_t>()
    else {
        return fail(b"_homeram-enter: a bad pid");
    };
    // SAFETY: pidfd_open takes a pid and flags; its result is a new fd of ours, or -1.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, n, 0) };
    let Ok(fd) = i32::try_from(fd) else {
        return fail(b"_homeram-enter: pidfd_open failed");
    };
    if fd < 0 {
        return fail(b"_homeram-enter: pidfd_open failed");
    }
    // SAFETY: just opened, ours alone.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    // (checked once the pidfd holds it: still the recorded holder, so the pidfd is that process)
    if holder(&name).as_deref() != Some(pid.as_slice()) {
        return fail(&cat!(
            "box '",
            name,
            "''s RAM HOME holder changed while it was entered"
        ));
    }
    use std::os::fd::AsRawFd;
    // SAFETY: setns on a pidfd we hold, in a process with one thread.
    if unsafe { libc::setns(fd.as_raw_fd(), libc::CLONE_NEWUSER | libc::CLONE_NEWNS) } != 0 {
        return fail(&cat!(
            "_homeram-enter: setns: ",
            std::io::Error::last_os_error().to_string()
        ));
    }
    drop(fd);
    let _ = std::env::set_current_dir("/");
    let e = std::process::Command::new(&args[2]).args(&args[3..]).exec();
    fail(&cat!("_homeram-enter: ", e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(parse_size(b"512M"), Some(512 << 20));
        assert_eq!(parse_size(b"2G"), Some(2 << 30));
        assert_eq!(parse_size(b"2gib"), Some(2 << 30));
        assert_eq!(parse_size(b"4096"), Some(4096));
        assert_eq!(parse_size(b"1T"), Some(1 << 40));
        for bad in [
            "",
            "0",
            "0G",
            "G",
            "1.5G",
            "-1G",
            "2X",
            "1G1",
            "99999999999999999999T",
        ] {
            assert_eq!(parse_size(bad.as_bytes()), None, "{bad}");
        }
        assert_eq!(human(2 << 30), "2G");
        assert_eq!(human(1536 << 20), "1.5G");
        assert_eq!(human(100), "100B");
    }

    /// The holder is the recorded process only while both its start time and its command line are
    /// the holder's (S6, S7): a pid reused by another process, or by another DIR's holder, or a holder
    /// of this DIR started again (another start time), is not it (review 2026-12-04, tests-2).
    #[test]
    fn holder_needs_its_start_and_its_command_line() {
        let d = b"/dev/shm/omabox-1000/b";
        let cmd = |dir: &[u8]| cat!("/usr/bin/omabox\0_homeram\0", dir, "\0", "64M\0");
        let start = |s: &'static [u8]| move |_: &[u8]| Some(s.to_vec());
        let ours = |_: &[u8]| Some(cmd(d));
        assert_eq!(
            holder_of(b"42 777\n", d, start(b"777"), ours),
            Some(b"42".to_vec())
        );
        // (the start time is another: the pid reused, even by a holder of this very DIR)
        assert_eq!(holder_of(b"42 777\n", d, start(b"778"), ours), None);
        assert_eq!(holder_of(b"42 777\n", d, |_: &[u8]| None, ours), None);
        // (the start time is right, the process another: a sleep, another DIR's holder, none)
        let sleep = |_: &[u8]| Some(b"sleep\x00600\x00".to_vec());
        assert_eq!(holder_of(b"42 777", d, start(b"777"), sleep), None);
        let other = |_: &[u8]| Some(cmd(b"/dev/shm/omabox-1000/c"));
        assert_eq!(holder_of(b"42 777", d, start(b"777"), other), None);
        let under = |_: &[u8]| Some(cmd(b"/dev/shm/omabox-1000/b/home"));
        assert_eq!(holder_of(b"42 777", d, start(b"777"), under), None);
        assert_eq!(
            holder_of(b"42 777", d, start(b"777"), |_: &[u8]| None),
            None
        );
        // (a record that is not `PID START`)
        for bad in [&b""[..], b"42", b"42 ", b"x42 777", b" 777", b"-1 777"] {
            assert_eq!(holder_of(bad, d, start(b""), ours), None, "{bad:?}");
        }
    }

    /// A box on a RAM HOME's tmpfs is told by the tmpfs's device in its mounts (finding 823): the
    /// holder's own mount of it at DIR gives the device; another tmpfs, or one at another place, not.
    #[test]
    fn a_ram_homes_device_in_mountinfo() {
        let d = b"/dev/shm/omabox-1000/b";
        let holder = b"40 1 0:39 /@ / rw shared:1 - btrfs /dev/mapper/root rw\n\
            50 40 0:27 / /dev/shm rw shared:2 - tmpfs tmpfs rw\n\
            61 50 0:88 / /dev/shm/omabox-1000/c rw - tmpfs omabox-home rw,size=65536k\n\
            62 50 0:91 / /dev/shm/omabox-1000/b rw,nosuid,nodev - tmpfs omabox-home rw,size=65536k\n";
        assert_eq!(tmpfs_dev(holder, d), Some(b"0:91".to_vec()));
        assert_eq!(tmpfs_dev(holder, b"/dev/shm/omabox-1000/x"), None);
        let not_ours = b"62 50 0:91 / /dev/shm/omabox-1000/b rw - tmpfs none rw\n";
        assert_eq!(tmpfs_dev(not_ours, d), None);
        let a_box = b"70 69 0:39 /@/usr /usr ro - btrfs /dev/mapper/root rw\n\
            75 69 0:91 /home /home/sbx rw,nosuid,nodev - tmpfs omabox-home rw\n";
        assert!(has_dev(a_box, b"0:91"));
        assert!(!has_dev(a_box, b"0:9"));
        assert!(!has_dev(a_box, b"0:88"));
    }

    #[test]
    fn mem_available_from_meminfo() {
        let m = b"MemTotal:       65000000 kB\nMemFree:         4331680 kB\nMemAvailable:   32734860 kB\n";
        assert_eq!(mem_available_in(m), Some(32_734_860 * 1024));
        assert_eq!(mem_available_in(b"MemFree: 1 kB\n"), None);
    }
}
