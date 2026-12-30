//! `run -d` jobs, as far as need_box says their early ends (job_note).

use crate::boxes::{BoxPid, at, box_pid, run_read};
use crate::cat;
use crate::exit::{Ctx, say};
use crate::json;
use crate::procfs;
use crate::shell::{self, Re, re_group};
use serde_json::Value;
use std::io::Write;

/// A `run -d` job that ended within its first JOB_EARLY_MS, said by the box's next command, once
/// (#286, finding 399): run -d's own watch (0.3 s) misses a server that dies a second later. Each
/// job's waiter (share/run-job.sh) writes its status as it ends to omabox.run-NS.exit in the box's
/// runtime dir ($D/run here), NS its start (its log is run-NS.log). $D/jobs-noted (host-only) names
/// those dealt with: said here, said by run -d itself, stopped by --replace, ended with status 0 (a
/// one-shot finished; no death), or later than that. A box an older omabox started has no such
/// file: what is there by then is taken as dealt with. Said whatever -q.
const JOB_EARLY_MS: i64 = 30000;
/// A job killed while an `omabox run` ran in the box, or this long after its end, was stopped by
/// the agent itself (#300, finding 406).
const JOB_RUN_GRACE_MS: i64 = 2000;

pub fn job_noted(ctx: &Ctx, names: &[Vec<u8>]) {
    if names.is_empty() || !shell::path(&ctx.d).is_dir() {
        return;
    }
    let lines: Vec<u8> = names.iter().flat_map(|n| cat!(n, "\n")).collect();
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(ctx.at("jobs-noted"))
    {
        let _ = f.write_all(&lines);
    }
}

/// The lines `while IFS= read -r line` reads: a last one without its newline is not one.
pub fn read_lines(v: &[u8]) -> Vec<&[u8]> {
    let mut l: Vec<&[u8]> = v.split(|&c| c == b'\n').collect();
    l.pop();
    l
}

pub fn now_us() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// `stat -c %.3Y`, as ms: the mtime, truncated to the ms.
fn mtime_ms(p: &std::path::Path) -> Option<i64> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(p).ok()?;
    (m.mtime() >= 0).then(|| m.mtime() * 1000 + m.mtime_nsec() / 1_000_000)
}

pub fn job_note(ctx: &Ctx) {
    job_note_with(ctx, |f| !job_live(ctx, &[f.to_path_buf()]).is_empty());
}

/// job_note, a record's job running as LIVE says (job_live).
fn job_note_with(ctx: &Ctx, live: impl Fn(&std::path::Path) -> bool) {
    let run = ctx.at("run");
    let ends: Vec<Vec<u8>> = shell::glob(&run, false)
        .into_iter()
        .filter(|n| n.starts_with(b"omabox.run-") && n.ends_with(b".exit"))
        .collect();
    if ends.is_empty() {
        return;
    }
    let noted = std::fs::read(ctx.at("jobs-noted"));
    let old = !ctx.at("jobs-noted").is_file();
    let seen: Vec<&[u8]> = match (&noted, old) {
        (Ok(v), false) => read_lines(v),
        _ => Vec::new(),
    };
    let fresh: Vec<Vec<u8>> = ends
        .into_iter()
        .filter(|n| !seen.contains(&n.as_slice()))
        .collect();
    if fresh.is_empty() {
        return;
    }
    if old {
        job_noted(ctx, &fresh);
        return;
    }
    let now = now_us();
    let newest = shell::glob(&ctx.at("home"), false)
        .into_iter()
        .rev()
        .find(|l| shell::re_match(r"^run-[0-9]+\.log$", l));
    let re_exit = Re::new(r"^omabox\.run-([0-9]{1,19})\.exit$");
    let mut next_said = false;
    for n in fresh {
        let Some(ns) = re_exit.as_ref().and_then(|r| r.group(&n, 1)) else {
            job_noted(ctx, &[n]);
            continue;
        };
        // Its end: the status file's time (a link or anything but a file is not the waiter's).
        let f = at(&ctx.d, &format!("run/{}", String::from_utf8_lossy(&n)));
        let end = if f.is_symlink() || !f.is_file() {
            None
        } else {
            mtime_ms(&f)
        };
        let Some(end) = end else {
            job_noted(ctx, &[n]);
            continue;
        };
        let ms = end.saturating_sub(shell::dec(&ns).unwrap_or(0) / 1_000_000);
        if !(0..=JOB_EARLY_MS).contains(&ms) {
            job_noted(ctx, &[n]);
            continue;
        }
        let name = String::from_utf8_lossy(&n).into_owned();
        let mut st = run_read(&ctx.d, &name).unwrap_or_default();
        st.truncate(64);
        let st = shell::strip_nl(&st);
        let st = if shell::is_num(&st) { st } else { Vec::new() };
        // Made, not yet written (the waiter's `echo $? >`): the next command reads it; one still
        // empty 2 s on was not kept.
        if st.is_empty() && now / 1000 - end < 2000 {
            continue;
        }
        job_noted(ctx, std::slice::from_ref(&n));
        if st == b"0" {
            continue;
        }
        // Stopped by the agent itself (#300, finding 406): killed while an `omabox run` ran in the
        // box (`omabox run -- pkill APP`), or just after. An exit or a crash is still said, but not
        // during a run that kills (#329: foot traps SIGTERM and exits 230, its own code).
        match job_run_stopped(ctx, end) {
            Some(true) => continue,
            Some(false) if matches!(st.as_slice(), b"130" | b"137" | b"143") => continue,
            _ => {}
        }
        // What it was: its record ($D/jobs, the host's), kept until now (finding 405). Found by its
        // log's name, each record a line read on its own. A leader that exited leaving its session
        // running (a launcher) is no end.
        let mut words = Vec::new();
        let mut pid = Vec::new();
        if let Some(rec) = record_by_log(ctx, &cat!("/run-", ns, ".log")) {
            let (file, rest) = split_tab(&rec);
            let (p, w) = split_tab(rest);
            if live(&shell::path(file)) {
                continue;
            }
            pid = p.to_vec();
            words = w.to_vec();
            let text = String::from_utf8_lossy(&words).into_owned();
            if text.chars().count() > 60 {
                words = format!("{}…", text.chars().take(59).collect::<String>()).into_bytes();
            }
        }
        let log = cat!("run-", ns, ".log");
        let wher = if newest.as_deref() == Some(log.as_slice()) {
            cat!("omabox log -b ", ctx.name, " run")
        } else {
            cat!("log: ", ctx.d, "/home/", log)
        };
        let words = if words.is_empty() {
            b"(its words were not kept)".to_vec()
        } else {
            words
        };
        let in_words = if pid.is_empty() {
            Vec::new()
        } else {
            cat!(" (pid ", pid, ")")
        };
        say(cat!(
            "warning: run -d job ",
            words,
            in_words,
            " ",
            job_how(&st),
            format!(" after {}.{}s", ms / 1000, ms % 1000 / 100),
            ", since the last command (",
            if wher.starts_with(b"log: ") {
                Vec::new()
            } else {
                b"log: ".to_vec()
            },
            wher,
            ")"
        ));
        // (how to get the next one's: once, however many crashed)
        match crash_route(ctx, &st, &pid) {
            Some((true, l)) => say(l),
            Some((false, l)) if !next_said => {
                next_said = true;
                say(l);
            }
            _ => {}
        }
        say_proto_error(ctx, &log);
    }
}

/// The signals `omabox gdb --watch` stops at (cmd/gdb.rs), as a job's exit status has them.
fn crash_sig(st: &[u8]) -> Option<&'static str> {
    match st {
        b"132" => Some("SIGILL"),
        b"134" => Some("SIGABRT"),
        b"135" => Some("SIGBUS"),
        b"136" => Some("SIGFPE"),
        b"139" => Some("SIGSEGV"),
        _ => None,
    }
}

/// Where the backtrace of a job that crashed is, said after its end (#666): PID (in the box) ended with
/// status ST. (true, the gdb log) when a `gdb --watch` of it caught the signal; else (false, how to
/// have the next one's): PID is dead by now, so it is run again. None for any other end.
fn crash_route(ctx: &Ctx, st: &[u8], pid: &[u8]) -> Option<(bool, Vec<u8>)> {
    let sig = crash_sig(st)?;
    let caught = shell::is_num(pid)
        && crate::boxes::box_home_file(&ctx.d, "gdb.log")
            .is_some_and(|f| gdb_caught(&crate::boxes::tail_file(f, 1_048_576), pid, sig));
    let log = cat!("omabox log -b ", ctx.name, " gdb --crash");
    Some(if caught {
        (true, cat!("its backtrace: ", log))
    } else {
        (
            false,
            cat!(
                "a backtrace of the next crash: run it again, omabox gdb -b ",
                ctx.name,
                " --pid PID --watch (the new pid) before it crashes, then ",
                log
            ),
        )
    })
}

/// What gdb --watch's header ends with when the process it watches is of a `run -d` job: a wrapper
/// script's crash is its app's, watched by a pid that is not the job's.
pub fn gdb_of_job(ctx: &Ctx, pid: &[u8]) -> Vec<u8> {
    job_named(&jobs_now(ctx), pid).map_or_else(Vec::new, |j| cat!(", of run -d job ", j.pid))
}

/// Whether the gdb log TEXT has a watch of job PID (of it, or of a process of its: gdb_of_job) and,
/// after it, SIG received. Watches share the log, so another's header may stand between the two: only
/// a new watch of the job starts over.
fn gdb_caught(text: &[u8], pid: &[u8], sig: &str) -> bool {
    let of = cat!(" (pid ", pid, " in the box), ");
    let its = cat!(", of run -d job ", pid);
    let got = Re::new(&format!(
        r"^(Thread [0-9]+ .*|Program) received signal {sig},"
    ));
    let (mut watched, mut caught) = (false, false);
    for l in text.split(|&c| c == b'\n') {
        if l.starts_with(b"== omabox gdb --watch ") {
            if crate::exit::contains(l, &of) || l.ends_with(&its) {
                (watched, caught) = (true, false);
            }
        } else if watched && got.as_ref().is_some_and(|r| r.is_match(l)) {
            caught = true;
        }
    }
    caught
}

/// The line libwayland-client writes (wl_log, to stderr) when the compositor sends the error it
/// closes a client's connection for, `INTERFACE#ID: error CODE: MESSAGE` (`INTERFACE@ID` in older
/// libwayland; `[destroyed object]` for an object the client had let go): the last in TEXT, from
/// where it starts in its line (a toolkit may put its own words in front), its control characters
/// spaces, cut to 300 characters (#335).
pub fn proto_line(text: &[u8]) -> Option<Vec<u8>> {
    let re = Re::new(r"([A-Za-z_][A-Za-z0-9_]*[@#][0-9]+|\[destroyed object\]): error -?[0-9]+: ")?;
    text.split(|&c| c == b'\n').rev().find_map(|l| {
        let (a, _) = re.captures(l, false)?.first().copied()??;
        Some(tidy(&l[a..]))
    })
}

/// A line as said: its control characters spaces, cut to 300 characters.
fn tidy(l: &[u8]) -> Vec<u8> {
    let l: Vec<u8> = l
        .iter()
        .map(|&c| if c < 0x20 || c == 0x7f { b' ' } else { c })
        .collect();
    shell::cut_line(l.trim_ascii_end(), 300).to_vec()
}

/// How a log says its app's Wayland connection ended, as said after the job's end: libwayland's
/// protocol error (proto_line) first, which names the object; else the last line a toolkit
/// writes in its own words (a GTK or Qt app routes libwayland's lines to its own log, so they never
/// reach stderr: seen here). A protocol error only where the line says so; a lost connection and
/// another failure as what they are.
pub fn wl_end(text: &[u8]) -> Option<Vec<u8>> {
    if let Some(l) = proto_line(text) {
        return Some(cat!(PROTO_SAID, l));
    }
    toolkit_end(text)
}

const PROTO_SAID: &str = "its Wayland connection was closed for a protocol error: ";

/// wl_end's toolkit lines, the last in TEXT, from where it starts in its line. GTK (3 and 4):
/// "Error ERRNO (STRERROR) dispatching to Wayland display." (71 is EPROTO, in every locale) and
/// "Lost connection to Wayland compositor."; Qt 6: "The Wayland connection experienced a fatal
/// error[ during blocking read event]: STRERROR" (a protocol error only as "Protocol error":
/// strerror's words follow the app's locale) and "The Wayland connection broke. Did the Wayland
/// compositor die?".
fn toolkit_end(text: &[u8]) -> Option<Vec<u8>> {
    let gtk = Re::new(r"Error (-?[0-9]+) \([^)]*\) dispatching to Wayland display")?;
    let qt = Re::new(r"The Wayland connection experienced a fatal error[^:]*: (.*)$")?;
    let lost = Re::new(r"Lost connection to Wayland compositor|The Wayland connection broke")?;
    let failed = "its Wayland connection failed: ";
    text.split(|&c| c == b'\n').rev().find_map(|l| {
        let at = |m: Vec<Option<(usize, usize)>>| m.first().copied().flatten().map(|(a, _)| a);
        if let Some(m) = gtk.captures(l, false) {
            let proto = gtk.group(l, 1).as_deref() == Some(b"71");
            let words = if proto { PROTO_SAID } else { failed };
            return Some(cat!(words, tidy(&l[at(m)?..])));
        }
        if let Some(m) = qt.captures(l, false) {
            let why = qt.group(l, 1).unwrap_or_default();
            let proto = why.trim_ascii() == b"Protocol error";
            let words = if proto { PROTO_SAID } else { failed };
            return Some(cat!(words, tidy(&l[at(m)?..])));
        }
        let m = lost.captures(l, false)?;
        Some(cat!(
            "its Wayland connection was lost: ",
            tidy(&l[at(m)?..])
        ))
    })
}

/// How the log LOG (a name in the box HOME, run-NS.log) says its Wayland connection ended, as
/// wl_end finds it in its last 64 KiB. The box writes its HOME: read only as a regular file inside
/// it, not through a link, never waiting on a FIFO (S7).
pub fn proto_error(ctx: &Ctx, log: &[u8]) -> Option<Vec<u8>> {
    let f = crate::boxes::box_home_file(&ctx.d, &String::from_utf8_lossy(log))?;
    wl_end(&crate::boxes::tail_file(f, 65536))
}

/// proto_error said, when LOG holds one.
fn say_proto_error(ctx: &Ctx, log: &[u8]) {
    if let Some(m) = proto_error(ctx, log) {
        say(m);
    }
}

/// `${rec%%$'\t'*}` and `${rec#*$'\t'}`.
pub fn split_tab(v: &[u8]) -> (&[u8], &[u8]) {
    match v.iter().position(|&c| c == b'\t') {
        Some(i) => (&v[..i], &v[i + 1..]),
        None => (v, v),
    }
}

/// The first record in $D/jobs (a JSON object a line) whose log ends with LOG, as
/// "FILE<TAB>PID<TAB>ARGV" (jq's `\(.pid)`, `.argv | join(" ")`), up to its first newline.
fn record_by_log(ctx: &Ctx, log: &[u8]) -> Option<Vec<u8>> {
    let dir = ctx.at("jobs");
    let files = shell::glob(&dir, false);
    if files.is_empty() {
        return None;
    }
    for name in files {
        let file = cat!(ctx.d, "/jobs/", name);
        let Ok(text) = std::fs::read(shell::path(&file)) else {
            continue;
        };
        let mut lines: Vec<&[u8]> = text.split(|&c| c == b'\n').collect();
        if lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        for line in lines {
            let (vals, ok) = json::values(line);
            let [v] = vals.as_slice() else { continue };
            if !ok {
                continue;
            }
            let Value::Object(m) = v else { continue };
            let Some(Value::String(l)) = m.get("log") else {
                continue;
            };
            if !l.as_bytes().ends_with(log) {
                continue;
            }
            let pid = match m.get("pid") {
                Some(Value::String(s)) => s.clone(),
                Some(x) => json::compact(x),
                None => "null".to_string(),
            };
            let Some(argv) = join_argv(m.get("argv")) else {
                continue;
            };
            let rec = cat!(file, "\t", pid, "\t", argv);
            let first = rec.split(|&c| c == b'\n').next().unwrap_or_default();
            return Some(first.to_vec());
        }
    }
    None
}

/// `.argv | join(" ")`, None where jq fails.
fn join_argv(v: Option<&Value>) -> Option<String> {
    let Value::Array(a) = v? else { return None };
    let parts: Option<Vec<String>> = a
        .iter()
        .map(|x| match x {
            Value::String(s) => Some(s.clone()),
            Value::Null => Some(String::new()),
            Value::Number(_) | Value::Bool(_) => Some(json::compact(x)),
            _ => None,
        })
        .collect();
    Some(parts?.join(" "))
}

/// How a job ended, in words, from its exit status.
pub fn job_how(st: &[u8]) -> String {
    let s = String::from_utf8_lossy(st);
    if st.is_empty() {
        return "exited (its exit status was not kept)".to_string();
    }
    if let Some(n) = shell::test_int(st).filter(|&n| n > 128) {
        if let Some(sig) = procfs::signame((n - 128).to_string().as_bytes()) {
            return format!("was killed by SIG{sig} ({s})");
        }
    }
    format!("exited with status {s}")
}

/// Whether a job that ended at END (ms) did so while an `omabox run` ran in the box, or within
/// JOB_RUN_GRACE_MS of one's end: Some(whether one of them was a run that kills), None when none
/// was. $D/runs (host-only) holds o.PID.START while one runs and c.START.END once it ended; ok. and
/// ck. for a run that kills (#329: kill_cmd).
fn job_run_stopped(ctx: &Ctx, end: i64) -> Option<bool> {
    let num = |v: &[u8]| shell::test_int(v);
    let mut any = None;
    for f in shell::glob(&ctx.at("runs"), false) {
        let c = |i| re_group(r"^c(k?)\.([0-9]+)\.([0-9]+)$", &f, i);
        let o = |i| re_group(r"^o(k?)\.([0-9]+)\.([0-9]+)$", &f, i);
        let hit = if let (Some(k), Some(a), Some(b)) = (c(1), c(2), c(3)) {
            (num(&a).is_some_and(|a| a <= end)
                && num(&b).is_some_and(|b| end <= b + JOB_RUN_GRACE_MS))
            .then_some(!k.is_empty())
        } else if let (Some(k), Some(p), Some(s)) = (o(1), o(2), o(3)) {
            (num(&s).is_some_and(|s| s <= end) && shell::path(&cat!("/proc/", p)).is_dir())
                .then_some(!k.is_empty())
        } else {
            None
        };
        if let Some(k) = hit {
            any = Some(any.unwrap_or(false) || k);
        }
    }
    any
}

/// Whether a command (a word of it, or of a `sh -c` script in it) runs kill, pkill or killall: a
/// job that ends during it was stopped by the agent, whatever its status (#329).
pub fn kill_cmd(cmd: &[Vec<u8>]) -> bool {
    cmd.iter().flat_map(|w| shell::words(w)).any(|t| {
        let b = t.rsplit(|&c| c == b'/').next().unwrap_or_default();
        matches!(b, b"kill" | b"pkill" | b"killall")
    })
}

/// The box's processes, as host pids: everything in its pid namespace.
pub fn box_pids(ctx: &Ctx) -> Vec<Vec<u8>> {
    box_pids_try(ctx).unwrap_or_default()
}

/// box_pids, None where bash's fails (the box's pid namespace cannot be read).
pub fn box_pids_try(ctx: &Ctx) -> Option<Vec<Vec<u8>>> {
    let pid = match box_pid(&ctx.d) {
        BoxPid::Pid(p) => p,
        _ => Vec::new(),
    };
    let ns = procfs::pidns(&pid)?;
    Some(
        shell::glob(std::path::Path::new("/proc"), false)
            .into_iter()
            .filter(|p| p.iter().all(u8::is_ascii_digit))
            .filter(|p| procfs::pidns(p).is_some_and(|n| n == ns))
            .collect(),
    )
}

/// The pid namespace of the box's PID 1, None when it cannot be read.
pub fn box_ns(ctx: &Ctx) -> Option<Vec<u8>> {
    match box_pid(&ctx.d) {
        BoxPid::Pid(p) => procfs::pidns(&p),
        _ => None,
    }
}

/// Host pid PID pinned by a pidfd while it is a process of the box whose pid namespace is NS
/// (box_ns), or of one below it (#620): a signal through it never reaches a process of the user's that
/// took the pid of one of the box's that ended since it was listed (#377).
pub fn pin_in_box(ns: &[u8], pid: &[u8]) -> Option<crate::pidfd::Pidfd> {
    crate::pidfd::Pidfd::pin(pid, || procfs::pidns_within(pid, ns))
}

/// Every process of the box pinned (pin_in_box), those in pid namespaces below the box's too: what a
/// save pauses. None when the box's namespace cannot be read.
pub fn box_pins_try(ctx: &Ctx) -> Option<Vec<crate::pidfd::Pidfd>> {
    let ns = box_ns(ctx)?;
    Some(
        shell::glob(std::path::Path::new("/proc"), false)
            .into_iter()
            .filter(|p| p.iter().all(u8::is_ascii_digit) && procfs::pidns_within(p, &ns))
            .filter_map(|p| pin_in_box(&ns, &p))
            .collect(),
    )
}

/// Each live process of the box: "HOST_PID BOX_PID BOX_SID START".
pub fn box_procs(ctx: &Ctx) -> Vec<[Vec<u8>; 4]> {
    let mut out = Vec::new();
    for p in box_pids(ctx) {
        let Ok(s) = std::fs::read(shell::path(&cat!("/proc/", p, "/status"))) else {
            continue;
        };
        let state = s
            .split(|&c| c == b'\n')
            .filter(|l| l.starts_with(b"State:"))
            .filter_map(|l| shell::words(l).into_iter().nth(1))
            .next_back()
            .unwrap_or_default();
        let ids = cat!(
            state,
            " ",
            procfs::status_last(&s, "NSpid"),
            " ",
            procfs::status_last(&s, "NSsid")
        );
        let re = r"^[A-Za-z] ([0-9]+) ([0-9]+)$";
        let (Some(bp), Some(sid)) = (re_group(re, &ids, 1), re_group(re, &ids, 2)) else {
            continue;
        };
        if state == b"Z" {
            continue;
        }
        out.push([
            p.clone(),
            bp,
            sid,
            procfs::proc_start(&p).unwrap_or_default(),
        ]);
    }
    out
}

/// awk's `==`: as numbers when both look like numbers, else as strings.
fn awk_eq(a: &[u8], b: &[u8]) -> bool {
    let num = |v: &[u8]| {
        std::str::from_utf8(v)
            .ok()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|s| s.parse::<f64>().ok())
    };
    match (num(a), num(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

/// Of box_procs', job PID's, as (HOST_PID, BOX_PID): its session's, and its leader by its pid before
/// it has made that session (finding 405). START is its leader's start time, - when the leader had
/// exited before the job was recorded: a leader that started at another time (or at all, for -) has
/// the pid after the job ended, and the job has none.
pub fn job_procs(procs: &[[Vec<u8>; 4]], pid: &[u8], start: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut out = Vec::new();
    for [host, bp, sid, st] in procs {
        if awk_eq(sid, pid) || awk_eq(bp, pid) {
            if awk_eq(bp, pid) && !awk_eq(st, start) {
                return Vec::new();
            }
            out.push((host.clone(), bp.clone()));
        }
    }
    out
}

/// job_failed PID (#297, finding 404): run -d --wait's job has died, killed or with a status other
/// than 0 (its waiter's status file, read here in $D/run), nothing of its session left. A 0 is no
/// death: a one-shot changes the screen and ends with 0.
pub fn job_failed(ctx: &Ctx, pid: &[u8]) -> bool {
    job_over(ctx, pid).is_some_and(|st| st != b"0")
}

/// A `run -d` job PID's exit status once it has ended and left nothing running; None while it (or
/// a process it started) still runs, or when that is not known.
pub fn job_over(ctx: &Ctx, pid: &[u8]) -> Option<Vec<u8>> {
    if !shell::is_num(pid) {
        return None;
    }
    let f = ctx.at("jobs").join(shell::path(pid));
    if !f.is_file() {
        return None;
    }
    let (log, ok) = crate::json::field(&f, "log");
    if !ok {
        return None;
    }
    let base = log.rsplit(|&c| c == b'/').next().unwrap_or(&log).to_vec();
    let ns = shell::re_group(r"^run-([0-9]{1,19})\.log$", &base, 1)?;
    let st = run_read(
        &ctx.d,
        &format!("omabox.run-{}.exit", String::from_utf8_lossy(&ns)),
    )
    .map(|v| shell::subst(&v[..v.len().min(64)]))
    .unwrap_or_default();
    if !shell::is_num(&st) {
        return None;
    }
    job_live(ctx, std::slice::from_ref(&f))
        .is_empty()
        .then_some(st)
}

/// The processes of the jobs recorded in FILES. A record whose job has ended is removed once its end
/// has been dealt with (job_said): until then job_note needs it to name what ended (finding 405).
pub fn job_live(ctx: &Ctx, files: &[std::path::PathBuf]) -> Vec<(Vec<u8>, Vec<u8>)> {
    job_live_with(ctx, files, &box_procs(ctx))
}

/// job_live, the box's processes PROCS (box_procs).
fn job_live_with(
    ctx: &Ctx,
    files: &[std::path::PathBuf],
    procs: &[[Vec<u8>; 4]],
) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut out = Vec::new();
    for f in files {
        let fields = std::fs::read(f).ok().and_then(|t| record_fields(&t));
        let Some([pid, start, log]) = fields else {
            let _ = std::fs::remove_file(f);
            continue;
        };
        let p = job_procs(procs, &pid, &start);
        if !p.is_empty() {
            out.extend(p);
        } else if job_said(ctx, &log) {
            retire(ctx, f);
        }
    }
    out
}

/// `{ read -r pid; read -r start; read -r log; } < <(jq -r '.pid, .start, .log' FILE)`.
fn record_fields(text: &[u8]) -> Option<[Vec<u8>; 3]> {
    let (vals, _) = json::values(text);
    let mut lines = Vec::new();
    for v in &vals {
        let Value::Object(m) = v else {
            if v.is_null() {
                lines.extend(["null"; 3].map(String::from));
                continue;
            }
            break;
        };
        for k in ["pid", "start", "log"] {
            lines.push(json::raw(m.get(k).unwrap_or(&Value::Null)));
        }
    }
    let all: Vec<u8> = lines.iter().flat_map(|l| cat!(l, "\n")).collect();
    let mut it = all.split(|&c| c == b'\n');
    let mut take = || it.next().map(ifs_trim);
    let (a, b, c) = (take()?, take()?, take()?);
    // The third read needs its line's newline: jq always ends with one; one missing is no line.
    (all.iter().filter(|&&c| c == b'\n').count() >= 3).then_some([a, b, c])
}

/// What `read` keeps of a line: IFS's blanks at either end gone.
fn ifs_trim(v: &[u8]) -> Vec<u8> {
    let blank = |c: &u8| matches!(c, b' ' | b'\t' | b'\n');
    let a = v.iter().position(|c| !blank(c)).unwrap_or(v.len());
    let b = v.iter().rposition(|c| !blank(c)).map_or(a, |i| i + 1);
    v[a..b].to_vec()
}

/// Whether the end of the job whose log is LOG has been dealt with ($D/jobs-noted): said, or not to
/// be said. A box an older omabox started (no jobs-noted) and a log not named as run -d names them:
/// yes.
pub fn job_said(ctx: &Ctx, log: &[u8]) -> bool {
    let noted = ctx.at("jobs-noted");
    let base = log.rsplit(|&c| c == b'/').next().unwrap_or(log);
    let Some(ns) = re_group(r"^run-([0-9]{1,19})\.log$", base, 1) else {
        return true;
    };
    if !noted.is_file() {
        return true;
    }
    let want = cat!("omabox.run-", ns, ".exit");
    std::fs::read(noted).is_ok_and(|t| t.split(|&c| c == b'\n').any(|l| l == want.as_slice()))
}

// --- run -d's own: recording a job, --replace, its first moments, run's marks --------------------------

/// job_exe ARGV0: a job's program, for --replace to name a job of it run with other arguments (#255):
/// a path resolved lexically against this directory; a bare name as it is.
pub fn job_exe(a0: &[u8]) -> Vec<u8> {
    if a0.contains(&b'/') {
        crate::repo::realpath_ms(a0).unwrap_or_else(|| a0.to_vec())
    } else {
        a0.to_vec()
    }
}

/// job_record PID LOG ARGV...: after a launch, the record of job PID (in the box), with the start
/// time of the process with that pid (- when it is gone already: finding 405).
pub fn job_record(ctx: &Ctx, pid: &[u8], log: &[u8], argv: &[Vec<u8>]) {
    job_record_with(ctx, pid, log, argv, box_procs(ctx));
}

/// job_record, the box's processes PROCS (box_procs).
fn job_record_with(ctx: &Ctx, pid: &[u8], log: &[u8], argv: &[Vec<u8>], procs: Vec<[Vec<u8>; 4]>) {
    let mut start = Vec::new();
    for [_, bp, _, st] in procs {
        if awk_eq(&bp, pid) {
            start = st;
        }
    }
    let start = if start.is_empty() {
        b"-".to_vec()
    } else {
        start
    };
    let dir = ctx.at("jobs");
    let _ = std::fs::create_dir_all(&dir);
    let mut m = serde_json::Map::new();
    m.insert("pid".into(), crate::json::bytes(pid));
    m.insert("start".into(), crate::json::bytes(&start));
    m.insert("log".into(), crate::json::bytes(log));
    m.insert(
        "exe".into(),
        crate::json::bytes(&job_exe(argv.first().map_or(&b""[..], |a| a))),
    );
    m.insert(
        "argv".into(),
        Value::Array(argv.iter().map(|a| crate::json::bytes(a)).collect()),
    );
    if let Some(p) = program(argv) {
        m.insert("program".into(), crate::json::bytes(&p));
    }
    let text = cat!(json::compact(&Value::Object(m)), "\n");
    let _ = std::fs::write(
        dir.join(std::ffi::OsStr::new(
            &String::from_utf8_lossy(pid).into_owned(),
        )),
        text,
    );
}

/// A record file's one JSON value, as jq reads it (None for anything but one value).
fn record(f: &std::path::Path) -> Option<Value> {
    let text = std::fs::read(f).ok()?;
    let (vals, ok) = json::values(&text);
    match (vals.as_slice(), ok) {
        ([v], true) => Some(v.clone()),
        _ => None,
    }
}

/// `"\(.x)"`: a string as it is, anything else as jq writes it.
fn interp(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(x) => json::compact(x),
        None => "null".into(),
    }
}

/// The record files in $D/jobs, in glob order (`[ -f ]`: regular files, links followed).
fn job_files(ctx: &Ctx) -> Vec<std::path::PathBuf> {
    let dir = ctx.at("jobs");
    shell::glob(&dir, false)
        .into_iter()
        .map(|n| dir.join(shell::path(&n)))
        .filter(|f| f.is_file())
        .collect()
}

/// job_others ARGV...: the live `run -d` jobs of ARGV's program, by pid: each pid, and the job as
/// "ARGV0 (pid PID, ARGS)".
fn job_others(ctx: &Ctx, argv: &[Vec<u8>]) -> Vec<(String, String)> {
    let argv = core_words(argv);
    let a0 = argv.first().cloned().unwrap_or_default();
    job_others_with(ctx, argv, &job_exe(&a0), |f| {
        !job_live(ctx, std::slice::from_ref(&f.to_path_buf())).is_empty()
    })
}

/// job_others, ARGV's program EXE (job_exe), a record's job running as LIVE says (job_live).
fn job_others_with(
    ctx: &Ctx,
    argv: &[Vec<u8>],
    exe: &[u8],
    live: impl Fn(&std::path::Path) -> bool,
) -> Vec<(String, String)> {
    let a0 = argv.first().cloned().unwrap_or_default();
    let exe = String::from_utf8_lossy(exe).into_owned();
    let a0 = String::from_utf8_lossy(&a0).into_owned();
    let mut out: Vec<(Vec<u8>, String, String)> = Vec::new();
    for f in job_files(ctx) {
        let Some(v) = record(&f) else { continue };
        // (a job under `env NAME=VALUE`: its program is the one after them, #536)
        let (core, wrapped) = match v.get("argv") {
            Some(Value::Array(a)) => {
                let c = core_values(a);
                (Some(Value::Array(c.to_vec())), c.len() != a.len())
            }
            other => (other.cloned(), false),
        };
        let first = core
            .as_ref()
            .and_then(|a| a.get(0))
            .cloned()
            .unwrap_or(Value::Null);
        let mine = match v.get("exe") {
            Some(e) if !wrapped && !matches!(e, Value::Null | Value::Bool(false)) => {
                *e == Value::String(exe.clone())
            }
            _ => first == Value::String(a0.clone()) || first == Value::String(exe.clone()),
        };
        if !mine || !live(&f) {
            continue;
        }
        let args = match core.as_ref() {
            Some(Value::Array(a)) if a.len() > 1 => {
                let parts: Option<Vec<String>> = a[1..]
                    .iter()
                    .map(|x| match x {
                        Value::String(s) => Some(s.clone()),
                        Value::Null => Some(String::new()),
                        Value::Number(_) | Value::Bool(_) => Some(json::compact(x)),
                        _ => None,
                    })
                    .collect();
                let Some(p) = parts else { continue };
                p.join(" ")
            }
            Some(Value::Array(_)) => "no arguments".into(),
            _ => continue,
        };
        let line = format!(
            "{} (pid {}, {args})",
            interp(Some(&first)),
            interp(v.get("pid"))
        );
        let raw = json::raw(v.get("pid").unwrap_or(&Value::Null));
        out.push((cat!(raw, "\t", line), raw, line));
    }
    // `sort -n | cut -f2-`: by the pid's number, then the whole line.
    let num = |l: &[u8]| -> u128 {
        let d: Vec<u8> = l.iter().copied().take_while(u8::is_ascii_digit).collect();
        String::from_utf8_lossy(&d).parse().unwrap_or(0)
    };
    out.sort_by(|a, b| num(&a.0).cmp(&num(&b.0)).then_with(|| a.0.cmp(&b.0)));
    out.into_iter().map(|(_, p, l)| (p, l)).collect()
}

fn now_ms() -> i64 {
    now_us() / 1000
}

/// The command under a leading `env [NAME=VALUE...]` (#536): `env QSG_INFO=1 qml F` is `qml F`'s job
/// for --replace and its hint, as `run --env` would have kept it. The words as they are otherwise, or
/// when nothing follows the assignments.
fn env_core<T>(argv: &[T], word: impl Fn(&T) -> Option<&[u8]>) -> &[T] {
    let is_env = argv
        .first()
        .and_then(&word)
        .is_some_and(|w| w == b"env" || w.ends_with(b"/env"));
    if !is_env {
        return argv;
    }
    let assign = |w: &[u8]| {
        w.iter().position(|&c| c == b'=').is_some_and(|i| {
            i > 0
                && !w[0].is_ascii_digit()
                && w[..i]
                    .iter()
                    .all(|c| c.is_ascii_alphanumeric() || *c == b'_')
        })
    };
    let n = 1 + argv[1..]
        .iter()
        .take_while(|a| word(a).is_some_and(assign))
        .count();
    // (env's own options, `-u NAME`, `-i`: not read; the words as they are)
    match argv.get(n).and_then(&word) {
        Some(w) if !w.starts_with(b"-") => &argv[n..],
        _ => argv,
    }
}

fn core_words(argv: &[Vec<u8>]) -> &[Vec<u8>] {
    env_core(argv, |a| Some(a.as_slice()))
}

fn core_values(argv: &[Value]) -> &[Value] {
    env_core(argv, |v| v.as_str().map(str::as_bytes))
}

/// run -d --replace (issue #29): stop the jobs `run -d` started in this box with these same words,
/// and wait until they and their windows are gone (job_stop). Refuses, before anything is started,
/// when one cannot be stopped or a window of it stays.
pub fn job_replace(ctx: &Ctx, quiet: bool, argv: &[Vec<u8>]) -> crate::exit::Res<()> {
    let want: Vec<Value> = core_words(argv)
        .iter()
        .map(|a| crate::json::bytes(a))
        .collect();
    let recs: Vec<std::path::PathBuf> = job_files(ctx)
        .into_iter()
        .filter(|f| {
            record(f).is_some_and(|v| match v.get("argv") {
                Some(Value::Array(a)) => core_values(a) == want.as_slice(),
                _ => false,
            })
        })
        .collect();
    let live = !recs.is_empty() && !job_live(ctx, &recs).is_empty();
    if !live {
        // A job of the same program with other arguments still runs (#255): named, said under -q
        // too, with what stops it (#299): the new job starts beside it.
        let others = job_others(ctx, argv);
        if !others.is_empty() {
            let pids: Vec<String> = others.iter().map(|(p, _)| p.clone()).collect();
            let (verb, them) = if others.len() == 1 {
                ("still runs", "it")
            } else {
                ("still run", "them")
            };
            let lines: Vec<String> = others.into_iter().map(|(_, l)| l).collect();
            say(cat!(
                "--replace: no earlier job with these arguments, none stopped; ",
                lines.join(", "),
                " ",
                verb,
                ", and the new job starts beside ",
                them,
                " (omabox -b ",
                ctx.name,
                " stop ",
                pids.join(" "),
                " stops ",
                them,
                ")"
            ));
        } else if !quiet {
            say(cat!(
                "--replace: no earlier job of this command in box '",
                ctx.name,
                "'"
            ));
        }
        return Ok(());
    }
    match job_stop(ctx, &recs)? {
        Stop::Done {
            windows,
            killed,
            ms,
        } => {
            if !quiet {
                let s = if windows == 1 { "" } else { "s" };
                let k = if killed {
                    "; it ignored SIGTERM for 5 s: killed"
                } else {
                    ""
                };
                say(format!(
                    "--replace: stopped the earlier job ({windows} window{s}) in {:.2}s{k}",
                    ms as f64 / 1000.0
                ));
            }
            Ok(())
        }
        Stop::Stuck(ids) => Err(ctx.die(cat!(
            "--replace: the earlier job still runs after SIGKILL (pids in the box: ",
            ids.join(&b' '),
            "); nothing started"
        ))),
        Stop::Window(still) => Err(ctx.die(cat!(
            "--replace: the earlier job ended, but its window ",
            still.join(&b' '),
            " is still there; nothing started"
        ))),
    }
}

/// ARGV's program for `look app` (#665): its first word, or an interpreter's script (`python3 a.py`
/// and `python3 b.py` are two programs), as resolved from this directory. None: an interpreter given
/// its code (`sh -c x`) or what starts another program (runs_another), whose program only its whole
/// command names.
fn program(argv: &[Vec<u8>]) -> Option<Vec<u8>> {
    let (w, script) = program_word(argv)?;
    if !script && runs_another(&shell::basename(w)) {
        return None;
    }
    Some(if script {
        crate::repo::realpath_ms(w).unwrap_or_else(|| w.clone())
    } else {
        job_exe(w)
    })
}

/// Whether NAME runs the program its arguments name (`timeout 600 foot`, `flatpak run ID`, `cargo run`,
/// `qml F`): by its own name, two apps started through it would be one program. One not listed here is
/// taken for a program itself.
fn runs_another(name: &[u8]) -> bool {
    const THEM: &[&str] = &[
        // a command, given limits, a session, a sandbox, a debugger
        "timeout",
        "nice",
        "ionice",
        "chrt",
        "taskset",
        "prlimit",
        "nohup",
        "setsid",
        "stdbuf",
        "time",
        "script",
        "xargs",
        "systemd-run",
        "systemd-inhibit",
        "dbus-run-session",
        "dbus-launch",
        "uwsm",
        "app2unit",
        "strace",
        "ltrace",
        "gdb",
        "lldb",
        "rr",
        "valgrind",
        "heaptrack",
        "perf",
        "bwrap",
        "unshare",
        "firejail",
        "ai-jail",
        "mangohud",
        "gamemoderun",
        "gamescope",
        "prime-run",
        "xvfb-run",
        "apitrace",
        "renderdoccmd",
        "sudo",
        "doas",
        "pkexec",
        // an app, by its id or file
        "gio",
        "omarchy",
        "flatpak",
        "snap",
        "distrobox",
        "distrobox-enter",
        "toolbox",
        "podman",
        "docker",
        "wine",
        "wine64",
        "qml",
        "qml6",
        "qmlscene",
        "qs",
        "quickshell",
        "love",
        // a project's app, or a tool that builds and runs it
        "cargo",
        "go",
        "npm",
        "npx",
        "pnpm",
        "yarn",
        "bun",
        "bunx",
        "deno",
        "uv",
        "uvx",
        "pipx",
        "poetry",
        "pdm",
        "hatch",
        "dotnet",
        "flutter",
        "gradle",
        "gradlew",
        "mvn",
        "make",
        "ninja",
        "meson",
        "cmake",
        "just",
        "mise",
        "nix",
        "nix-shell",
        "direnv",
    ];
    is_launcher(&[name.to_vec()]) || THEM.iter().any(|t| t.as_bytes() == name)
}

/// The mark, in the record of the job whose log is LOG, that a look started it (#665): the next look
/// of its program stops it. A job without it is `run -d`'s, which no look stops.
pub fn look_mark(ctx: &Ctx, log: &[u8]) {
    for f in job_files(ctx) {
        let Some(Value::Object(mut m)) = record(&f) else {
            continue;
        };
        if m.get("log") != Some(&crate::json::bytes(log)) {
            continue;
        }
        m.insert("look".into(), Value::Bool(true));
        // (written beside the records and moved over: one half written would be dropped as no record.
        // By the record's own name: another look at once in this box writes another's)
        let own = f.file_name().unwrap_or_default().to_string_lossy();
        let new = ctx.at(&format!("jobs-look-{own}.new"));
        let text = cat!(json::compact(&Value::Object(m)), "\n");
        if std::fs::write(&new, text).is_ok() {
            let _ = std::fs::rename(&new, &f);
        }
        return;
    }
}

/// The jobs of ARGV's program (the same whole command, for one `program` does not name) that run as
/// LIVE says: those a look started and any of the same whole command (as `run -d --replace` takes
/// them), then `run -d`'s others. Last, for such a one, the looks' jobs through the
/// same launcher or interpreter with other words: maybe its program, maybe another.
fn look_jobs(
    ctx: &Ctx,
    argv: &[Vec<u8>],
    live: impl Fn(&std::path::Path) -> bool,
) -> (Vec<Job>, Vec<Job>, Vec<Job>) {
    let words: Vec<Value> = core_words(argv)
        .iter()
        .map(|a| crate::json::bytes(a))
        .collect();
    let prog = program(argv).map(|p| crate::json::bytes(&p));
    let first = |w: Option<&[u8]>| w.map(shell::basename);
    let by = first(core_words(argv).first().map(Vec::as_slice));
    let (mut looks, mut runs, mut maybe) = (Vec::new(), Vec::new(), Vec::new());
    for f in job_files(ctx) {
        let Some(v) = record(&f) else { continue };
        let look = v.get("look") == Some(&Value::Bool(true));
        let had = v
            .get("argv")
            .and_then(Value::as_array)
            .map_or(&[][..], |a| core_values(a));
        let same = had == words.as_slice();
        let to = match (&prog, v.get("program")) {
            (Some(p), Some(q)) if p == q => Some(look || same),
            (Some(_), Some(_)) => None,
            _ if same => Some(true),
            (None, None)
                if look && first(had.first().and_then(Value::as_str).map(str::as_bytes)) == by =>
            {
                if live(&f) {
                    maybe.extend(job_of(&f));
                }
                None
            }
            _ => None,
        };
        let Some(look) = to.filter(|_| live(&f)) else {
            continue;
        };
        if look { &mut looks } else { &mut runs }.extend(job_of(&f));
    }
    (looks, runs, maybe)
}

/// Before `look app` starts ARGV in a box that was up (#665): the jobs of its program that earlier
/// looks left are stopped, whatever their arguments, one of `run -d`'s with the same ones too, and
/// their windows gone (job_stop). What to say
/// of it: each one stopped, and each that stays (`run -d`'s, or one that may be another program). Refuses, before
/// anything is started, when one cannot be stopped or a window of it stays.
pub fn look_replace(ctx: &Ctx, argv: &[Vec<u8>]) -> crate::exit::Res<Vec<Vec<u8>>> {
    let (looks, runs, maybe) = look_jobs(ctx, argv, |f| {
        !job_live(ctx, std::slice::from_ref(&f.to_path_buf())).is_empty()
    });
    // (one line each, whatever the words hold)
    let named = |j: &Job| {
        let w = j.words().replace(char::is_control, " ");
        cat!(w, " (pid ", j.pid, ")")
    };
    let mut said = Vec::new();
    if !looks.is_empty() {
        let recs: Vec<std::path::PathBuf> = looks.iter().map(|j| j.file.clone()).collect();
        // (read before they are stopped)
        let by_look: Vec<bool> = recs
            .iter()
            .map(|f| record(f).is_some_and(|v| v.get("look") == Some(&Value::Bool(true))))
            .collect();
        let all = || looks.iter().map(named).collect::<Vec<_>>().join(&b", "[..]);
        match job_stop(ctx, &recs)? {
            Stop::Done { .. } => {
                said.extend(looks.iter().zip(&by_look).map(|(j, look)| {
                    let why = if *look {
                        ", left running by an earlier look"
                    } else {
                        ", started by run -d with the same arguments"
                    };
                    cat!("stopped ", named(j), why)
                }));
            }
            Stop::Stuck(_) => {
                return Err(ctx.die(cat!(
                    "look: ",
                    all(),
                    ", which ran already, still runs after SIGKILL; nothing started"
                )));
            }
            Stop::Window(still) => {
                return Err(ctx.die(cat!(
                    "look: ",
                    all(),
                    ", which ran already, ended, but its window ",
                    still.join(&b' '),
                    " is still there; nothing started"
                )));
            }
        }
    }
    said.extend(runs.iter().map(|j| {
        cat!(
            named(j),
            " runs beside it, started by run -d: omabox stop -b ",
            ctx.name,
            " ",
            j.pid,
            " stops it"
        )
    }));
    said.extend(maybe.iter().map(|j| {
        cat!(
            named(j),
            ", left by an earlier look, runs beside it: only its whole command says what program it is; omabox stop -b ",
            ctx.name,
            " ",
            j.pid,
            " stops it"
        )
    }));
    Ok(said)
}

/// What job_stop did.
pub enum Stop {
    /// Stopped, its WINDOWS gone (KILLED: it ignored SIGTERM for 5 s), in MS.
    Done {
        windows: usize,
        killed: bool,
        ms: i64,
    },
    /// Still running after SIGKILL: these pids in the box.
    Stuck(Vec<Vec<u8>>),
    /// Ended, but these windows of it still there after 3 s.
    Window(Vec<Vec<u8>>),
}

/// SIG to each of PROCS (host pid, box pid), processes of the box as SNAP (box_procs) listed them,
/// each pinned by a pidfd (#299, #377: pidfd::Pidfd::pin) while the process at that pid is the one
/// listed: in the box's pid namespace (pin_in_box's check), with that pid in it and that start time,
/// read once the pidfd is open. A pid reused since the listing fails the check, and the pidfd of a
/// process that has gone signals nothing: never a bare host pid number to kill(2).
fn signal_procs(ctx: &Ctx, procs: &[(Vec<u8>, Vec<u8>)], snap: &[[Vec<u8>; 4]], sig: i32) {
    let Some(ns) = box_ns(ctx) else { return };
    for (h, b) in procs {
        let Some(start) = snap.iter().find(|r| r[0] == *h).map(|r| r[3].clone()) else {
            continue;
        };
        // (read after the pidfd is open: had the pid been taken by another process before it was,
        // /proc shows that one, or a later one, never the listed one)
        let listed = || {
            let status =
                std::fs::read(shell::path(&cat!("/proc/", h, "/status"))).unwrap_or_default();
            procfs::pidns(h).as_ref() == Some(&ns)
                && procfs::status_last(&status, "NSpid") == *b
                && procfs::proc_start(h).as_ref() == Some(&start)
        };
        if let Some(p) = crate::pidfd::Pidfd::pin(h, listed) {
            p.signal(sig);
        }
    }
}

/// Stop the jobs recorded in RECS and wait until they and their windows are gone: SIGTERM to each
/// job's processes (its session, what it forked included), SIGKILL to what is left after 5 s, then up
/// to 3 s for their windows. Their ends are noted first: stopped on purpose, not an early end for the
/// next command to say (job_note).
pub fn job_stop(ctx: &Ctx, recs: &[std::path::PathBuf]) -> crate::exit::Res<Stop> {
    let mut stop = Vec::new();
    for f in recs {
        let Some(log) =
            record(f).and_then(|v| v.get("log").and_then(Value::as_str).map(String::from))
        else {
            continue;
        };
        if let Some(ns) = re_group(r"/run-([0-9]+)\.log$", log.as_bytes(), 1) {
            stop.push(cat!("omabox.run-", ns, ".exit"));
        }
    }
    job_noted(ctx, &stop);
    let mut snap = box_procs(ctx);
    let mut procs = job_live_with(ctx, recs, &snap);
    // Its windows, to see them go (Hyprland's pids are the box's).
    let bpids: Vec<Value> = procs
        .iter()
        .filter_map(|(_, b)| serde_json::from_slice::<Value>(b).ok())
        .collect();
    let windows = |cj: &[u8]| -> Vec<Vec<u8>> {
        let (vals, _) = json::values(cj);
        let mut out = Vec::new();
        for v in vals {
            let Value::Array(a) = v else { continue };
            for c in a {
                if c.get("pid").is_some_and(|p| bpids.contains(p)) {
                    out.push(json::raw(c.get("address").unwrap_or(&Value::Null)).into_bytes());
                }
            }
        }
        out
    };
    let cj = crate::hypr::hypr_json(ctx, &["clients"])?;
    let wins = windows(&cj);
    let t0 = crate::settle::mono_ms();
    let (mut end, mut killed) = (t0 + 5000, false);
    signal_procs(ctx, &procs, &snap, libc::SIGTERM);
    loop {
        crate::sig::sleep(std::time::Duration::from_millis(100));
        snap = box_procs(ctx);
        procs = job_live_with(ctx, recs, &snap);
        if procs.is_empty() {
            break;
        }
        if crate::settle::mono_ms() < end {
            continue;
        }
        if killed {
            return Ok(Stop::Stuck(procs.into_iter().map(|(_, b)| b).collect()));
        }
        killed = true;
        end = crate::settle::mono_ms() + 3000;
        signal_procs(ctx, &procs, &snap, libc::SIGKILL);
    }
    // A client's windows go when it does; a window still there after 3 s is not a stopped job's.
    let mut n = 0;
    if !wins.is_empty() {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let cj = crate::hypr::hypr_json(ctx, &["clients"])?;
            let (vals, _) = json::values(&cj);
            let mut still: Vec<Vec<u8>> = Vec::new();
            for v in vals {
                let Value::Array(a) = v else { continue };
                for c in a {
                    let addr = json::raw(c.get("address").unwrap_or(&Value::Null)).into_bytes();
                    if wins.contains(&addr) {
                        still.extend(shell::words(&addr));
                    }
                }
            }
            if still.is_empty() {
                break;
            }
            if std::time::Instant::now() >= until {
                return Ok(Stop::Window(still));
            }
            crate::sig::sleep(std::time::Duration::from_millis(100));
        }
        n = wins.iter().filter(|w| !w.is_empty()).count();
    }
    Ok(Stop::Done {
        windows: n,
        killed,
        ms: crate::settle::mono_ms() - t0,
    })
}

// --- jobs, stop, wait job / wait log (#299, finding 587) ------------------------------------------

/// A `run -d` job, as `jobs`, `stop` and `wait job|log` know it: its record and its processes now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    /// Its record file ($D/jobs/PID, or $D/jobs-done/PID once it ended and was dealt with).
    pub file: std::path::PathBuf,
    /// Its command's pid in the box (the session's: what forked from it is in that session).
    pub pid: Vec<u8>,
    /// That process's start time (`-`: gone before it was recorded).
    pub start: Vec<u8>,
    /// Its log, as the host has it.
    pub log: Vec<u8>,
    /// Its words, as run -d was given them.
    pub argv: Vec<String>,
    /// Its start, ns since 1970 (its log's name).
    pub ns: Option<u128>,
    /// Its processes still running, (host pid, box pid).
    pub procs: Vec<(Vec<u8>, Vec<u8>)>,
}

impl Job {
    /// Its words joined, cut to 60 characters (job_note's).
    pub fn words(&self) -> String {
        let w = self.argv.join(" ");
        if w.chars().count() > 60 {
            format!("{}…", w.chars().take(59).collect::<String>())
        } else {
            w
        }
    }

    /// Its status file's name in the box's runtime dir (share/run-job.sh writes it as it ends).
    fn exit_name(&self) -> Option<String> {
        let base = self.log.rsplit(|&c| c == b'/').next().unwrap_or(&self.log);
        let ns = re_group(r"^run-([0-9]{1,19})\.log$", base, 1)?;
        Some(format!("omabox.run-{}.exit", String::from_utf8_lossy(&ns)))
    }

    /// Its log, as box D has it (HOME/run-NS.log, its HOME box_home's), for a read inside the box.
    pub fn box_log(&self, d: &[u8]) -> Option<Vec<u8>> {
        let base = self.log.rsplit(|&c| c == b'/').next().unwrap_or(&self.log);
        shell::re_match(r"^run-[0-9]{1,19}\.log$", base)
            .then(|| cat!(crate::boxes::box_home(d), "/", base))
    }
}

/// A record's job, its processes not read (None for a record that is not one).
fn job_of(f: &std::path::Path) -> Option<Job> {
    let v = record(f)?;
    let pid = json::raw(v.get("pid")?).into_bytes();
    if !shell::is_num(&pid) {
        return None;
    }
    let start = json::raw(v.get("start").unwrap_or(&Value::Null)).into_bytes();
    let log = v.get("log")?.as_str()?.as_bytes().to_vec();
    let Value::Array(a) = v.get("argv")? else {
        return None;
    };
    let argv = a.iter().map(|x| interp(Some(x))).collect();
    let base = log.rsplit(|&c| c == b'/').next().unwrap_or(&log).to_vec();
    let ns = re_group(r"^run-([0-9]{1,19})\.log$", &base, 1)
        .and_then(|n| String::from_utf8_lossy(&n).parse().ok());
    Some(Job {
        file: f.to_path_buf(),
        pid,
        start,
        log,
        argv,
        ns,
        procs: Vec::new(),
    })
}

/// The record files of jobs that ended and were dealt with ($D/jobs-done): `wait job` still finds
/// one that ended before it asked.
fn done_files(ctx: &Ctx) -> Vec<std::path::PathBuf> {
    let dir = ctx.at("jobs-done");
    shell::glob(&dir, false)
        .into_iter()
        .map(|n| dir.join(shell::path(&n)))
        .filter(|f| f.is_file() && !f.is_symlink())
        .collect()
}

/// The box's `run -d` jobs still running, oldest first (#299).
pub fn jobs_now(ctx: &Ctx) -> Vec<Job> {
    let snap = box_procs(ctx);
    let mut out: Vec<Job> = Vec::new();
    for f in job_files(ctx) {
        let Some(mut j) = job_of(&f) else { continue };
        let procs = job_live_with(ctx, std::slice::from_ref(&f), &snap);
        if procs.is_empty() {
            continue;
        }
        j.procs = procs;
        out.push(j);
    }
    out.sort_by(|a, b| a.ns.cmp(&b.ns).then_with(|| a.pid.cmp(&b.pid)));
    out
}

/// Of JOBS, the one PID names: its command's pid, or the pid in the box of any process of its
/// session (what `windows` shows for an app the job forked).
pub fn job_named<'a>(jobs: &'a [Job], pid: &[u8]) -> Option<&'a Job> {
    jobs.iter().find(|j| awk_eq(&j.pid, pid)).or_else(|| {
        jobs.iter()
            .find(|j| j.procs.iter().any(|(_, b)| awk_eq(b, pid)))
    })
}

/// The job PID names, running or not: a running one first (job_named), else the record of an ended
/// one ($D/jobs/PID, then $D/jobs-done/PID). None: no `run -d` job of that pid is known.
pub fn job_find(ctx: &Ctx, pid: &[u8]) -> Option<Job> {
    if !shell::is_num(pid) {
        return None;
    }
    let now = jobs_now(ctx);
    if let Some(j) = job_named(&now, pid) {
        return Some(j.clone());
    }
    let p = shell::path(pid);
    [ctx.at("jobs").join(&p), ctx.at("jobs-done").join(&p)]
        .iter()
        .filter(|f| f.is_file() && !f.is_symlink())
        .find_map(|f| job_of(f))
}

/// The latest `run -d` job (its log the newest: the one `log run` reads), running or not.
pub fn job_latest(ctx: &Ctx) -> Option<Job> {
    job_files(ctx)
        .into_iter()
        .chain(done_files(ctx))
        .filter_map(|f| job_of(&f))
        .max_by(|a, b| a.ns.cmp(&b.ns))
}

/// The box's `run -d` jobs, running or ended (their records, each pid once), oldest first.
pub fn jobs_known(ctx: &Ctx) -> Vec<Job> {
    let mut out: Vec<Job> = Vec::new();
    for j in job_files(ctx)
        .into_iter()
        .chain(done_files(ctx))
        .filter_map(|f| job_of(&f))
    {
        if !out.iter().any(|k| k.pid == j.pid) {
            out.push(j);
        }
    }
    out.sort_by(|a, b| a.ns.cmp(&b.ns).then_with(|| a.pid.cmp(&b.pid)));
    out
}

/// JOB as `wait job|log [JOB]` and `log run [JOB]` take it (#429, finding 679): a job's pid as `jobs`
/// prints it, or any pid of its session (job_find), running or ended; none: the latest job. Err: what
/// to say, with the jobs there are (the newest 10), so the next try can name one.
pub fn job_resolve(ctx: &Ctx, pid: &[u8]) -> Result<Job, Vec<u8>> {
    let found = if pid.is_empty() {
        job_latest(ctx)
    } else {
        job_find(ctx, pid)
    };
    if let Some(j) = found {
        return Ok(j);
    }
    let known = jobs_known(ctx);
    if known.is_empty() {
        return Err(cat!("box '", ctx.name, "' has no run -d job yet"));
    }
    let running: Vec<Vec<u8>> = jobs_now(ctx).into_iter().map(|j| j.pid).collect();
    let shown: Vec<Vec<u8>> = known
        .iter()
        .rev()
        .take(10)
        .rev()
        .map(|j| {
            let ended = if running.contains(&j.pid) {
                ""
            } else {
                ", ended"
            };
            cat!(j.pid, " (", j.words(), ended, ")")
        })
        .collect();
    let more = if known.len() > shown.len() {
        format!(", and {} older", known.len() - shown.len())
    } else {
        String::new()
    };
    Err(cat!(
        "box '",
        ctx.name,
        "' has no run -d job of pid ",
        pid,
        "; its jobs: ",
        shown.join(&b", "[..]),
        more
    ))
}

/// JOB's processes running now (job_procs on the box's processes).
pub fn job_procs_now(ctx: &Ctx, job: &Job) -> Vec<(Vec<u8>, Vec<u8>)> {
    job_procs(&box_procs(ctx), &job.pid, &job.start)
}

/// JOB's command's exit status, once share/run-job.sh has written it (digits only).
pub fn job_status(ctx: &Ctx, job: &Job) -> Option<Vec<u8>> {
    let mut st = run_read(&ctx.d, &job.exit_name()?)?;
    st.truncate(64);
    let st = shell::strip_nl(&st);
    shell::is_num(&st).then_some(st)
}

/// A record whose job ended and was dealt with: kept in $D/jobs-done for `wait job` (#299), out of
/// $D/jobs, which lists the jobs that may still run. Removed when it cannot be moved.
fn retire(ctx: &Ctx, f: &std::path::Path) {
    let dir = ctx.at("jobs-done");
    let moved = std::fs::create_dir_all(&dir).is_ok()
        && f.file_name()
            .is_some_and(|n| std::fs::rename(f, dir.join(n)).is_ok());
    if !moved {
        let _ = std::fs::remove_file(f);
    }
}

/// A duration in whole seconds as `jobs` shows an age: 45s, 3m12s, 2h05m.
pub fn age_text(s: u64) -> String {
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m{:02}s", s / 60, s % 60),
        _ => format!("{}h{:02}m", s / 3600, s % 3600 / 60),
    }
}

/// job_ended WHEN QUIET PID LOG EXIT_FILE ARGV... (#215, #286): whether job PID had ended, nothing of
/// its session left running; if so it is said, with its exit status (run-job.sh's EXIT_FILE, read in
/// the box) and its log's last lines, and its JOB_RC returned: the status (`start`, a plain run -d's
/// first moments: 0 too, a 0 under QUIET not said; WAIT, run -d --wait's answer that did not settle:
/// a 0 is 124, said, as its screen is not the command's), 1 when it was not kept.
#[allow(clippy::too_many_arguments)]
pub fn job_ended(
    ctx: &Ctx,
    wait: bool,
    quiet: bool,
    jpid: &[u8],
    log: &[u8],
    ex: &[u8],
    argv: &[Vec<u8>],
) -> crate::exit::Res<Option<i32>> {
    use crate::exec::{ErrTo, Out, on_box};
    if !shell::is_num(jpid) {
        return Ok(None);
    }
    let rec = ctx.at("jobs").join(shell::path(jpid));
    if rec.is_file() && !job_live(ctx, std::slice::from_ref(&rec)).is_empty() {
        return Ok(None);
    }
    // The waiter writes the status once the job's process is reaped: a moment after it is gone.
    let mut st = Vec::new();
    for i in 1..=10 {
        let argv = vec![
            b"timeout".to_vec(),
            b"2".to_vec(),
            b"cat".to_vec(),
            b"--".to_vec(),
            ex.to_vec(),
        ];
        let r = on_box(ctx, &argv, false, Out::Capture(Some(64)), ErrTo::Null);
        st = shell::subst(&r.out);
        if shell::is_num(&st) {
            break;
        }
        st.clear();
        if i != 10 {
            crate::sig::sleep(std::time::Duration::from_millis(100));
        }
    }
    let base = ex.rsplit(|&c| c == b'/').next().unwrap_or(ex).to_vec();
    job_noted(ctx, &[base]);
    if rec.is_file() {
        retire(ctx, &rec);
    }
    let what = job_how(&st);
    let rc = if st.is_empty() {
        1
    } else if st == b"0" && wait {
        124
    } else {
        shell::test_int(&st).map_or(1, |n| (n & 0xff) as i32)
    };
    if !wait && st == b"0" && quiet {
        return Ok(Some(rc));
    }
    let mut miss = Vec::new();
    for a in argv {
        if a.starts_with(b"/") && shell::path(a).exists() {
            let t = vec![b"test".to_vec(), b"-e".to_vec(), a.clone()];
            if on_box(ctx, &t, false, Out::Inherit, ErrTo::Inherit)
                .or_exit()?
                .rc
                != 0
            {
                miss.push(a.clone());
            }
        }
    }
    let t = vec![
        b"timeout".to_vec(),
        b"2".to_vec(),
        b"tail".to_vec(),
        b"-n".to_vec(),
        b"5".to_vec(),
        b"--".to_vec(),
        cat!(crate::boxes::box_home(&ctx.d), "/", log),
    ];
    let r = on_box(ctx, &t, false, Out::Capture(Some(65536)), ErrTo::Null);
    let mut tail = Vec::new();
    if !r.out.is_empty() {
        let body = r.out.strip_suffix(b"\n").unwrap_or(&r.out);
        for l in body.split(|&c| c == b'\n') {
            tail.extend_from_slice(&cat!("  ", shell::cut_line(l, 300), "\n"));
        }
    }
    let tail = shell::subst(&tail);
    if wait {
        let zero: &[u8] = if st == b"0" {
            b": what the screen shows is not its (124 is about the screen)"
        } else {
            b""
        };
        say(cat!(
            "the command ",
            what,
            " before the screen settled, and left nothing running",
            zero
        ));
        if let Some((_, l)) = crash_route(ctx, &st, jpid) {
            say(l);
        }
    } else {
        // (a launcher's status 0 is its hand-off: nothing of its own left is how it works, #533)
        let left: &[u8] = if st == b"0" && is_launcher(argv) {
            b"', handing it on (log: "
        } else {
            b"', and left nothing running (log: "
        };
        say(cat!(
            "the command ",
            what,
            " at once in box '",
            ctx.name,
            left,
            ctx.d,
            "/home/",
            log,
            ")"
        ));
    }
    say_proto_error(ctx, log);
    if !miss.is_empty() {
        // (a shot is on the host already: cp it there, #478)
        let shot = miss
            .iter()
            .find(|p| crate::repo::is_shot_path(ctx, p))
            .map(|p| {
                cat!(
                    "; ",
                    p,
                    " is a shot, on the host: cp ",
                    shell::quote_q(p),
                    " DEST there, no box needed"
                )
            })
            .unwrap_or_default();
        say(cat!(
            "its arguments name host paths box '",
            ctx.name,
            "' does not have: ",
            miss.join(&b' '),
            " (a box sees the repo and what --ro-bind mounts, not /tmp or the rest of HOME)",
            shot
        ));
    }
    if tail.is_empty() {
        say("its log is empty");
    } else {
        say(cat!("its log ends (omabox log -b ", ctx.name, " run):"));
        let _ = std::io::stderr().write_all(&cat!(tail, "\n"));
    }
    if st == b"0"
        && let Some(open) = open_on_host(ctx, argv)
    {
        say(cat!(
            open,
            " on your desktop, with a port open on the host's 127.0.0.1, which this box reaches: it may have handed over to that copy and ended, and opened there what it was given; a box that cannot reach it: omabox up --new --net isolated"
        ));
        return Ok(Some(rc));
    }
    // What to run instead, last, where the model reads (#471).
    let run = cat!("omabox run -d -b ", shell::quote_q(&ctx.name), " --");
    let file = |f: &str| std::path::Path::new(f).is_file();
    for l in exit_hint(&ctx.name, &run, &st, argv, &r.out, &on_machine, &file) {
        say(l);
    }
    Ok(Some(rc))
}

/// The program of ARGV, which ended with 0 at once in the box, when it also runs on the host, outside any
/// box, and listens on a TCP port there (#635; `NAME also runs`, or `a program named NAME runs` when only
/// its name tells): how a single-instance app in a box finds the desktop's copy and hands over to it. One
/// that listens on nothing (another `sleep`, a shell) cannot be reached and is not said. Only the user's
/// own processes are read, none of it said, and not for a jailed caller, whom the host's processes are
/// not for.
fn open_on_host(ctx: &Ctx, argv: &[Vec<u8>]) -> Option<Vec<u8>> {
    let net = crate::boxmeta::BoxMeta::load(&ctx.d).net;
    if crate::jail::in_jail() || !matches!(net.as_slice(), b"connected" | b"host") {
        return None;
    }
    let (given, script) = program_word(argv)?;
    let given = if script || given.contains(&b'/') {
        given.clone()
    } else {
        crate::exec::caller_path(true)
            .split(|&c| c == b':')
            .map(|d| cat!(d, "/", given))
            .find(|f| shell::path(f).is_file())?
    };
    let file = crate::repo::readlink_e(&given).filter(|f| shell::path(f).is_file())?;
    let name = shell::basename(&file);
    // (a launcher script starts a binary of its name somewhere else; a binary is that file alone)
    let mut head = [0; 2];
    let script = std::fs::File::open(shell::path(&file))
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head))
        .is_ok()
        && &head == b"#!";
    let (me, ns) = (procfs::uid(), procfs::pidns(b"self"));
    let (mut same, mut named) = (Vec::new(), Vec::new());
    for p in shell::glob(std::path::Path::new("/proc"), false) {
        if !p.iter().all(u8::is_ascii_digit)
            || procfs::owner(&p) != Some(me)
            || ns.is_none()
            || procfs::pidns(&p) != ns
        {
            continue;
        }
        let exe = proc_link(&p, "exe");
        // (a program updated since it started)
        let exe = exe.strip_suffix(b" (deleted)").unwrap_or(&exe);
        if exe == file || proc_script(&p).as_ref() == Some(&file) {
            same.push(p);
        } else if script && shell::basename(exe) == name {
            named.push(p);
        }
    }
    if listens(&same) {
        Some(cat!(word(&name), " also runs"))
    } else if listens(&named) {
        Some(cat!("a program named ", word(&name), " runs"))
    } else {
        None
    }
}

/// Whether one of the host's processes PIDS listens on a TCP port.
fn listens(pids: &[Vec<u8>]) -> bool {
    let mut socks = std::collections::HashMap::new();
    crate::cmd::ports::sock_owners(pids, &mut socks);
    !socks.is_empty()
        && crate::cmd::ports::tcp_listeners(b"/proc/self/net")
            .iter()
            .any(|[_, _, _, ino]| socks.contains_key(ino))
}

/// The word of ARGV that names its program: the first, or an interpreter's script (true). None for an
/// interpreter given its code (`sh -c x`, `python3 -m x`: a file after that is what it reads) or no file.
fn program_word(argv: &[Vec<u8>]) -> Option<(&Vec<u8>, bool)> {
    let a0 = argv.first()?;
    let name = shell::basename(a0);
    if name == b"env" {
        // (its own options are not read: None, by the word they are)
        let i = argv[1..].iter().position(|a| !a.contains(&b'='))? + 1;
        return program_word(&argv[i..]).filter(|(w, _)| !w.starts_with(b"-"));
    }
    // (the letters that give each its code; java's long options start with one dash)
    let code: &[u8] = if shell::re_match(r"^python[0-9.]*$", &name) {
        b"cm"
    } else if shell::re_match(r"^(node|ruby|perl|lua[0-9.]*)$", &name) {
        b"ep"
    } else if shell::re_match(r"^((ba|da|z|fi|k)?sh|electron[0-9]*|gjs)$", &name) {
        b"c"
    } else if name == b"java" {
        b""
    } else {
        return Some((a0, false));
    };
    for a in &argv[1..] {
        if !a.starts_with(b"-") {
            return Some((a, true));
        }
        let long = a.starts_with(b"--");
        if long && matches!(a.as_slice(), b"--eval" | b"--print" | b"--command")
            || !long && a.iter().any(|c| code.contains(c))
        {
            return None;
        }
    }
    None
}

/// /proc/PID/WHAT's target, empty when it cannot be read.
fn proc_link(pid: &[u8], what: &str) -> Vec<u8> {
    std::fs::read_link(shell::path(&cat!("/proc/", pid, "/", what)))
        .map(|p| shell::bytes(&p).to_vec())
        .unwrap_or_default()
}

/// The script host process PID's interpreter runs, its links followed (None: its program is no script).
fn proc_script(pid: &[u8]) -> Option<Vec<u8>> {
    let words = procfs::read(pid, "cmdline")?;
    let words: Vec<Vec<u8>> = words.split(|&c| c == 0).map(<[u8]>::to_vec).collect();
    let (w, true) = program_word(&words)? else {
        return None;
    };
    let at = if w.starts_with(b"/") {
        w.clone()
    } else {
        cat!(proc_link(pid, "cwd"), "/", w)
    };
    crate::repo::readlink_e(&at)
}

/// The lines a Vulkan app leaves when it could make no surface to show (#643): Godot's, wgpu's two, and
/// a toolkit's on wgpu that then draws on the CPU (#655).
const NO_SURFACE: &str = r"Couldn't get Vulkan surface present modes|RequestAdapterError\(NotFound|No GPU adapter found that can configure|can't present to this window";

/// vkcube's last line before it crashes: no failure by itself, so a sign only with no window.
const VKCUBE_LAST: &str = "^Selected GPU [0-9]+: NVIDIA";

/// Why no window came, when NVIDIA's Vulkan is why (#643): the box is on an NVIDIA GPU without
/// /dev/nvidia-modeset (#580), so that Vulkan cannot show one, and a `run -d` job with no window or
/// layer uses it (its driver's SPIR-V compiler is mapped: the loader alone says nothing, GTK 4 links
/// it, and GTK 4 has the compiler too with its window up, finding 958: not by that for one of its
/// apps, which may have closed its window) or has a line of NO_SURFACE's in its log. PID: the job asked about; None: any that
/// runs, or the latest.
pub fn vulkan_note(ctx: &Ctx, pid: Option<&[u8]>) -> Option<Vec<u8>> {
    if !vulkan_shows_none(ctx) {
        return None;
    }
    let jobs: Vec<Job> = match pid {
        Some(p) => job_find(ctx, p).into_iter().collect(),
        None => {
            let now = jobs_now(ctx);
            let last = job_latest(ctx).filter(|l| now.iter().all(|j| j.log != l.log));
            now.into_iter().chain(last).collect()
        }
    };
    let line = Re::new(&format!("{NO_SURFACE}|{VKCUBE_LAST}"))?;
    let suspects: Vec<Job> = jobs
        .into_iter()
        .filter(|j| {
            j.procs.iter().any(|(host, _)| {
                procfs::read(host, "maps").is_some_and(|m| {
                    crate::exit::contains(&m, b"/libnvidia-glvkspirv.so")
                        && !crate::exit::contains(&m, b"/libgtk-4.so")
                })
            }) || log_has(ctx, j, &line)
        })
        .collect();
    if suspects.is_empty() {
        return None;
    }
    let shown = shown_now(ctx)?;
    if suspects.iter().all(|j| is_shown(&shown, j)) {
        return None;
    }
    Some(cat!(
        "note: the app uses Vulkan, which cannot show a window on this box's NVIDIA GPU while an NVIDIA card has a screen connected; ",
        other_gpu("a box on another GPU can: ")
    ))
}

/// The running `run -d` jobs with a window or layer that may be drawing on the CPU, when NVIDIA's
/// Vulkan is why (#655): the same box as vulkan_note's, and a line of NO_SURFACE's in the job's log. By
/// the log alone: GTK 4 has the driver's compiler mapped with its window drawn on the GPU (finding 958).
/// What to say of each, without a `note: `. PID: the job asked about; None: all, each named.
pub fn cpu_notes(ctx: &Ctx, pid: Option<&[u8]>) -> Vec<Vec<u8>> {
    let Some(line) = Re::new(NO_SURFACE).filter(|_| vulkan_shows_none(ctx)) else {
        return Vec::new();
    };
    let mut jobs = match pid {
        Some(p) => job_find(ctx, p).into_iter().collect(),
        None => jobs_now(ctx),
    };
    jobs.retain(|j| log_has(ctx, j, &line));
    if jobs.is_empty() {
        return Vec::new();
    }
    let Some(shown) = shown_now(ctx) else {
        return Vec::new();
    };
    jobs.iter()
        .filter(|j| is_shown(&shown, j))
        .map(|j| {
            let who = match (pid, j.argv.first()) {
                (Some(_), _) => b"the app".to_vec(),
                (None, Some(a)) => cat!("job ", j.pid, " (", word(&shell::basename(a.as_bytes())), ")"),
                (None, None) => cat!("job ", j.pid),
            };
            cat!(
                who,
                " may be drawing on the CPU, its frame times not the GPU's: its log says Vulkan could not show its window (on this box's NVIDIA GPU it cannot while an NVIDIA card has a screen connected); ",
                other_gpu("for GPU rendering: ")
            )
        })
        .collect()
}

/// Whether NVIDIA's Vulkan can show no window in this box: it is on an NVIDIA GPU without
/// /dev/nvidia-modeset (#580).
fn vulkan_shows_none(ctx: &Ctx) -> bool {
    if crate::boxmeta::BoxMeta::load(&ctx.d).render.driver != b"nvidia" {
        return false;
    }
    let BoxPid::Pid(root) = box_pid(&ctx.d) else {
        return false;
    };
    !shell::path(&cat!("/proc/", root, "/root/dev/nvidia-modeset")).exists()
}

/// Whether a line of job J's log matches LINE.
fn log_has(ctx: &Ctx, j: &Job, line: &Re) -> bool {
    let file = String::from_utf8_lossy(&shell::basename(&j.log)).into_owned();
    crate::boxes::box_home_read(&ctx.d, &file, crate::boxes::READ_CAP)
        .is_some_and(|t| t.split(|&c| c == b'\n').any(|l| line.is_match(l)))
}

/// The box's windows and layers, as hyprctl gives them (None: not both).
fn shown_now(ctx: &Ctx) -> Option<Vec<Value>> {
    ["clients", "layers"]
        .iter()
        .map(|q| serde_json::from_slice(&crate::hypr::hypr_json(ctx, &[q]).ok()?).ok())
        .collect()
}

/// Whether a process of job J has a window or layer in SHOWN (shown_now's).
fn is_shown(shown: &[Value], j: &Job) -> bool {
    j.procs
        .iter()
        .any(|(_, p)| shown.iter().any(|v| has_pid(v, p)))
}

/// What to do about a GPU whose Vulkan shows nothing: LEAD and the box on another GPU, if there is one.
fn other_gpu(lead: &str) -> Vec<u8> {
    let other = crate::render::render_nodes()
        .into_iter()
        .find(|n| !n.is_nvidia() && !crate::render::software_only_in(n.as_bytes(), b"/"));
    match other {
        Some(n) => cat!(
            lead,
            "OMABOX_RENDER_NODE=",
            n.as_bytes(),
            " omabox up --new"
        ),
        None => b"there is no other GPU here: start the app with its OpenGL renderer".to_vec(),
    }
}

/// Whether an object in V (hyprctl's clients or layers) has PID as its `pid`.
fn has_pid(v: &Value, pid: &[u8]) -> bool {
    match v {
        Value::Array(a) => a.iter().any(|v| has_pid(v, pid)),
        Value::Object(m) => {
            m.get("pid")
                .is_some_and(|p| p.to_string().as_bytes() == pid)
                || m.values().any(|v| has_pid(v, pid))
        }
        _ => false,
    }
}

/// The terminals a box may have: the ones a program names, and those looked for when one is not there.
const TERMINALS: [&str; 14] = [
    "alacritty",
    "kitty",
    "ghostty",
    "foot",
    "wezterm",
    "konsole",
    "gnome-terminal",
    "xterm",
    "terminator",
    "urxvt",
    "kgx",
    "ptyxis",
    "st",
    "xdg-terminal-exec",
];

/// What a box can run of NAME: this machine's program (a box runs its /usr).
fn on_machine(name: &str) -> bool {
    ["/usr/bin/", "/usr/local/bin/"]
        .iter()
        .any(|d| std::path::Path::new(&format!("{d}{name}")).is_file())
}

/// A word of a command for an agent to run again: as it is when the shell takes it so, else in
/// single quotes.
pub fn word(a: &[u8]) -> Vec<u8> {
    let plain = !a.is_empty()
        && a.iter()
            .all(|b| b.is_ascii_alphanumeric() || b"_./:=@%+,-".contains(b));
    if plain {
        a.to_vec()
    } else {
        shell::quote_at(a)
    }
}

/// The interpreter for a script FILE by its extension, if it has one of the usual.
fn interpreter(file: &str) -> Option<&'static str> {
    let ext = file.rsplit_once('.')?.1;
    Some(match ext {
        "py" => "python3",
        "sh" | "bash" => "bash",
        "js" | "mjs" => "node",
        "rb" => "ruby",
        "pl" => "perl",
        "lua" => "lua",
        _ => return None,
    })
}

/// A launcher (#533): hands a link or file to the app for it and ends, at once when that app is
/// running already (it takes it over its own socket), so its quick status 0 is no failure and `-d`
/// was right (without one an app it starts would be waited on).
pub fn is_launcher(argv: &[Vec<u8>]) -> bool {
    let Some(a0) = argv.first() else {
        return false;
    };
    let base = a0.rsplit(|&c| c == b'/').next().unwrap_or(a0);
    match base {
        b"xdg-open" | b"gtk-launch" | b"kioclient" | b"kioclient5" | b"kioclient6"
        | b"kde-open" | b"kde-open5" | b"exo-open" | b"handlr" | b"mimeo" | b"uwsm-app" => true,
        b"gio" => argv.get(1).is_some_and(|a| a == b"open" || a == b"launch"),
        _ => false,
    }
}

/// The next command after a job of ARGV ended at once with status ST in box NAME, its log ending
/// TAIL (#471: each such exit the benchmark's runs hit named none). RUN is the command that starts
/// one (`omabox run -d -b NAME --`); HAS whether this machine has a program (a box runs its /usr);
/// FILE whether a file is in this directory. hyprctl, which answers and ends, needs no -d; a status 0
/// is a command that ended by itself; 126 Permission denied a script that is not executable; 127 No
/// such file a script named without ./, or a terminal that is not installed.
pub fn exit_hint(
    name: &[u8],
    run: &[u8],
    st: &[u8],
    argv: &[Vec<u8>],
    tail: &[u8],
    has: &dyn Fn(&str) -> bool,
    file: &dyn Fn(&str) -> bool,
) -> Vec<Vec<u8>> {
    let Some(a0) = argv.first() else {
        return Vec::new();
    };
    let prog = String::from_utf8_lossy(a0).into_owned();
    let base = prog.rsplit('/').next().unwrap_or(&prog).to_string();
    let q = shell::quote_q(name);
    let rest: Vec<u8> = argv[1..].iter().flat_map(|a| cat!(" ", word(a))).collect();
    let mut v = Vec::new();
    if base == "hyprctl" {
        v.push(cat!(
            "hyprctl answers and ends, so it needs no run -d: omabox hyprctl -b ",
            q,
            rest,
            " prints the answer"
        ));
        v.extend(crate::cmd::hyprctl::run_hint(name, argv));
        return v;
    }
    let has_t = |w: &[u8]| crate::exit::contains(tail, w);
    match st {
        b"0" if is_launcher(argv) => v.push(cat!(
            base,
            " hands its link or file to the app for it and ends; an app already running takes it, so a window or dialog of that app may be what it opened (omabox windows -b ",
            q,
            ")"
        )),
        b"0" => v.push(cat!(
            "it ended by itself: a command that ends needs no -d, omabox run -b ",
            q,
            " -- ",
            word(a0),
            rest,
            " waits for it and prints its output (-d is for an app that stays open)"
        )),
        b"126" if has_t(b"Permission denied") => {
            let how = match interpreter(&base) {
                Some(i) => cat!(run, " ", i, " ", word(a0), rest),
                None => cat!("chmod +x ", word(a0), ", then the same again"),
            };
            v.push(cat!(prog, " is not executable: ", how));
        }
        b"127" if has_t(b"No such file or directory") => {
            if TERMINALS.contains(&base.as_str()) && !prog.contains('/') {
                let there: Vec<&str> = TERMINALS
                    .iter()
                    .copied()
                    .filter(|t| *t != base && has(t))
                    .collect();
                v.push(match there.first() {
                    Some(t) => cat!(
                        prog,
                        " is not installed (a box runs this machine's programs); the terminals there are: ",
                        there.join(", "),
                        ": ",
                        run,
                        " ",
                        *t
                    ),
                    None => cat!(
                        prog,
                        " is not installed, and no other terminal is (a box runs this machine's programs)"
                    ),
                });
            } else if !prog.contains('/') && (file(&prog) || interpreter(&base).is_some()) {
                let how = match interpreter(&base) {
                    Some(i) => cat!(run, " ", i, " ", word(a0), rest),
                    None => cat!(run, " ./", word(a0), rest),
                };
                v.push(cat!(
                    prog,
                    " is not a command on the box's PATH: a file in this folder is ./",
                    prog,
                    "; ",
                    how
                ));
            }
        }
        _ => {}
    }
    v
}

/// While an `omabox run` runs in the box, $D/runs/o.PID.START; once it ended, c.START.END (#300);
/// ok. and ck. for one that KILLs (#329).
pub fn run_mark_begin(ctx: &Ctx, kill: bool) -> Option<(i64, bool)> {
    let mark = now_ms();
    let dir = ctx.at("runs");
    std::fs::create_dir_all(&dir).ok()?;
    let k = if kill { "k" } else { "" };
    std::fs::write(dir.join(format!("o{k}.{}.{mark}", std::process::id())), b"").ok()?;
    Some((mark, kill))
}

/// Its end; dropped: a run that ended 10 s before this one began, and one whose omabox is gone. An
/// ended run within JOB_RUN_GRACE_MS of this one is merged with it into one c.START.END (#392): what
/// job_run_stopped answers is the same, and back-to-back runs keep one file, not one each (a run
/// read them all: 630 in 3 s made each run 2x slower). Each file is removed only after one covering
/// it is there, so runs ending at once lose none.
pub fn run_mark_end(ctx: &Ctx, mark: Option<(i64, bool)>) {
    let Some((mark, kill)) = mark else { return };
    let k = if kill { "k" } else { "" };
    let dir = ctx.at("runs");
    let mut ended = Vec::new();
    for f in shell::glob(&dir, false) {
        let c = |i| re_group(r"^c(k?)\.([0-9]+)\.([0-9]+)$", &f, i);
        let ends = |i| c(i).and_then(|v| shell::test_int(&v));
        let gone = if let (Some(kind), Some(x), Some(y)) = (c(1), ends(2), ends(3)) {
            let old = y < mark - 10000;
            // (merged with its own kind only: a kill's window stays its own)
            if !old && kind == k.as_bytes() {
                ended.push((x, y, f.clone()));
            }
            old
        } else if let Some(p) = re_group(r"^ok?\.([0-9]+)\.[0-9]+$", &f, 1) {
            !shell::path(&cat!("/proc/", p)).is_dir()
        } else {
            false
        };
        if gone {
            let _ = std::fs::remove_file(dir.join(shell::path(&f)));
        }
    }
    // (until none is left that meets it: one that meets it only once it grew is merged too)
    let (mut a, mut b) = (mark, now_ms());
    let mut merged = Vec::new();
    while let Some(i) = ended
        .iter()
        .position(|&(x, y, _)| x <= b + JOB_RUN_GRACE_MS && a <= y + JOB_RUN_GRACE_MS)
    {
        let (x, y, f) = ended.swap_remove(i);
        (a, b) = (a.min(x), b.max(y));
        merged.push(f);
    }
    let name = format!("c{k}.{a}.{b}");
    let _ = std::fs::rename(
        dir.join(format!("o{k}.{}.{mark}", std::process::id())),
        dir.join(&name),
    );
    for f in merged.iter().filter(|f| f.as_slice() != name.as_bytes()) {
        let _ = std::fs::remove_file(dir.join(shell::path(f)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #655: the lines of a failed Vulkan surface; vkcube's choice of a GPU is no failure by itself.
    #[test]
    fn a_vulkan_surface_that_failed() {
        let re = Re::new(NO_SURFACE).unwrap();
        for l in [
            "app: the window stays on the CPU renderer for now (try 1 of 3): the GPU adapter can't present to this window",
            "Error: RequestAdapterError(NotFound { active_backends: VULKAN | GL })",
            "ERROR: Couldn't get Vulkan surface present modes (VkResult error -13).",
        ] {
            assert!(re.is_match(l.as_bytes()), "{l}");
        }
        assert!(!re.is_match(b"Selected GPU 0: NVIDIA GeForce, type: DiscreteGpu"));
        assert!(
            Re::new(VKCUBE_LAST)
                .unwrap()
                .is_match(b"Selected GPU 0: NVIDIA GeForce")
        );
    }

    #[test]
    fn env_prefix_is_looked_through() {
        // (#536: the command under `env NAME=VALUE...`, for --replace and its hint)
        let w = |v: &[&str]| v.iter().map(|x| x.as_bytes().to_vec()).collect::<Vec<_>>();
        assert_eq!(
            core_words(&w(&["env", "QSG_INFO=1", "qml", "F"])),
            w(&["qml", "F"]).as_slice()
        );
        assert_eq!(
            core_words(&w(&["/usr/bin/env", "A=1", "B_2=x=y", "app"])),
            w(&["app"]).as_slice()
        );
        assert_eq!(core_words(&w(&["qml", "F"])), w(&["qml", "F"]).as_slice());
        // (env's own options: the words as they are; a bad name ends the assignments; nothing
        // after them: the words)
        assert_eq!(
            core_words(&w(&["env", "-u", "X", "app"])),
            w(&["env", "-u", "X", "app"]).as_slice()
        );
        assert_eq!(
            core_words(&w(&["env", "1A=x", "app"])),
            w(&["1A=x", "app"]).as_slice()
        );
        assert_eq!(
            core_words(&w(&["env", "A=1"])),
            w(&["env", "A=1"]).as_slice()
        );
        let v: Vec<Value> = ["env", "Q=1", "qml", "F"]
            .iter()
            .map(|x| Value::String((*x).into()))
            .collect();
        assert_eq!(core_values(&v), &v[2..]);
    }

    /// #471: a run -d that ended at once names what to run instead.
    #[test]
    fn an_exit_at_once_names_the_next_command() {
        let w = |v: &[&str]| -> Vec<Vec<u8>> { v.iter().map(|s| s.as_bytes().to_vec()).collect() };
        let foot_only = |t: &str| t == "foot";
        let here = |f: &str| f == "hello";
        let h = |st: &str, argv: &[&str], tail: &str| -> Vec<String> {
            exit_hint(
                b"b1",
                b"omabox run -d -b b1 --",
                st.as_bytes(),
                &w(argv),
                tail.as_bytes(),
                &foot_only,
                &here,
            )
            .into_iter()
            .map(|l| String::from_utf8(l).unwrap())
            .collect()
        };
        // #533: a launcher's quick 0 is its hand-off to a running app: no "needs no -d"
        for l in [
            &["xdg-open", "x:y"][..],
            &["gio", "open", "f"],
            &["/usr/bin/gtk-launch", "app"],
        ] {
            let got = h("0", l, "");
            assert_eq!(got.len(), 1, "{got:?}");
            assert!(
                got[0].contains("an app already running takes it")
                    && !got[0].contains("needs no -d"),
                "{got:?}"
            );
        }
        assert!(h("0", &["gio", "info", "f"], "")[0].contains("needs no -d"));
        let denied = "setsid: failed to execute ./hello.py: Permission denied\n";
        assert_eq!(
            h("126", &["./hello.py"], denied),
            ["./hello.py is not executable: omabox run -d -b b1 -- python3 ./hello.py"]
        );
        assert_eq!(
            h(
                "126",
                &["/x/tool", "-v"],
                "setsid: failed to execute /x/tool: Permission denied"
            ),
            ["/x/tool is not executable: chmod +x /x/tool, then the same again"]
        );
        let missing = |p: &str| format!("setsid: failed to execute {p}: No such file or directory");
        assert_eq!(
            h("127", &["hello.py"], &missing("hello.py")),
            [
                "hello.py is not a command on the box's PATH: a file in this folder is ./hello.py; omabox run -d -b b1 -- python3 hello.py"
            ]
        );
        assert_eq!(
            h("127", &["hello"], &missing("hello")),
            [
                "hello is not a command on the box's PATH: a file in this folder is ./hello; omabox run -d -b b1 -- ./hello"
            ]
        );
        assert_eq!(
            h("127", &["alacritty", "-e", "sh"], &missing("alacritty")),
            [
                "alacritty is not installed (a box runs this machine's programs); the terminals there are: foot: omabox run -d -b b1 -- foot"
            ]
        );
        // A program that is not there and no file of the name: nothing to add to the log's line.
        assert!(h("127", &["nosuch"], &missing("nosuch")).is_empty());
        assert_eq!(
            h("0", &["notify-send", "a b"], ""),
            [
                "it ended by itself: a command that ends needs no -d, omabox run -b b1 -- notify-send 'a b' waits for it and prints its output (-d is for an app that stays open)"
            ]
        );
        let k = h(
            "0",
            &["hyprctl", "keyword", "gaps_outer", "40"],
            "unknown request",
        );
        assert_eq!(
            k[0],
            "hyprctl answers and ends, so it needs no run -d: omabox hyprctl -b b1 keyword gaps_outer 40 prints the answer"
        );
        assert!(k[1].starts_with("hyprctl: keyword gaps_outer 40 set nothing: a box's Hyprland runs a Lua config, which has no keyword request. Instead: omabox lua -b b1 'hl.config({ gaps_outer = 40 })'"), "{k:?}");
        assert_eq!(h("1", &["hyprctl", "-v"], "usage").len(), 1);
    }

    /// #377: a pid is pinned as the box's only while it is in the box's pid namespace.
    #[test]
    fn pinned_only_in_the_box() {
        let me = std::process::id().to_string().into_bytes();
        let ns = procfs::pidns(&me).unwrap();
        assert!(
            pin_in_box(&ns, &me).is_some(),
            "a process in that namespace"
        );
        assert!(
            pin_in_box(b"pid:[1]", &me).is_none(),
            "...not one in another"
        );
        assert!(pin_in_box(&ns, b"").is_none(), "...nor no pid");
    }

    fn line(a: &str) -> [Vec<u8>; 4] {
        let w: Vec<Vec<u8>> = a.split(' ').map(|s| s.as_bytes().to_vec()).collect();
        [w[0].clone(), w[1].clone(), w[2].clone(), w[3].clone()]
    }

    // As t_unit_cli's job_procs checks.
    #[test]
    fn job_procs_as_bash() {
        let ps = vec![
            line("100 7 7 500"),
            line("101 8 7 510"),
            line("102 9 9 520"),
        ];
        let hp = |v: Vec<(Vec<u8>, Vec<u8>)>| {
            v.into_iter()
                .map(|(a, b)| {
                    format!(
                        "{} {}",
                        String::from_utf8_lossy(&a),
                        String::from_utf8_lossy(&b)
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(hp(job_procs(&ps, b"7", b"500")), vec!["100 7", "101 8"]);
        assert!(job_procs(&ps, b"7", b"499").is_empty());
        assert_eq!(
            hp(job_procs(&[line("101 8 7 510")], b"7", b"-")),
            vec!["101 8"]
        );
        assert!(job_procs(&ps, b"7", b"-").is_empty());
        assert_eq!(
            hp(job_procs(&[line("103 7 6 500")], b"7", b"500")),
            vec!["103 7"]
        );
        assert!(job_procs(&[line("103 7 6 499")], b"7", b"500").is_empty());
    }

    #[test]
    fn how_it_ended() {
        assert_eq!(job_how(b""), "exited (its exit status was not kept)");
        assert_eq!(job_how(b"4"), "exited with status 4");
        assert_eq!(job_how(b"143"), "was killed by SIGTERM (143)");
        assert_eq!(job_how(b"160"), "was killed by SIG (160)");
        assert_eq!(job_how(b"300"), "was killed by SIGRTMIN+10 (300)");
    }

    #[test]
    fn records() {
        assert_eq!(
            record_fields(br#"{"pid":"12","start":"5","log":"/home/sbx/run-1.log"}"#),
            Some([
                b"12".to_vec(),
                b"5".to_vec(),
                b"/home/sbx/run-1.log".to_vec()
            ])
        );
        assert_eq!(record_fields(b"x"), None);
        assert_eq!(
            join_argv(Some(&serde_json::json!(["a", 1, null, true]))),
            Some("a 1  true".into())
        );
        assert_eq!(join_argv(Some(&serde_json::json!(["a", []]))), None);
    }

    // t_unit_replace_others (#255): run -d --replace names the live jobs of the same program with
    // other arguments; job_exe the program as resolved, job_live a record's "live" field.
    #[test]
    fn job_others_as_bash() {
        let d = std::env::temp_dir().join(format!("omabox-ro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("r/jobs")).unwrap();
        let app = format!("{}/build/app", d.display());
        let rec = |pid: &str, live: &str, exe: &str, argv: &[&str]| {
            let mut v = serde_json::json!({"pid": pid, "start": "1", "log": "l", "live": live, "argv": argv});
            if exe != "-" {
                v["exe"] = serde_json::Value::String(exe.into());
            }
            std::fs::write(d.join("r/jobs").join(pid), v.to_string()).unwrap();
        };
        rec("115", "live", &app, &["./build/app", "--demo", "details"]);
        rec("120", "dead", &app, &["./build/app", "--demo", "old"]);
        rec("130", "live", "qml", &["qml", "other.qml"]);
        rec("140", "live", "-", &["./build/app"]);
        let mut ctx = Ctx::new(b"run", Vec::new());
        ctx.d = shell::bytes(&d.join("r")).to_vec();
        let live = |f: &std::path::Path| {
            std::fs::read_to_string(f).is_ok_and(|t| t.contains(r#""live":"live""#))
        };
        let others = |exe: &str, argv: &[&str]| {
            let a: Vec<Vec<u8>> = argv.iter().map(|w| w.as_bytes().to_vec()).collect();
            job_others_with(&ctx, &a, exe.as_bytes(), live)
                .into_iter()
                .map(|(_, l)| l)
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(
            others(&app, &["./build/app", "--demo", "table"]),
            "./build/app (pid 115, --demo details)\n./build/app (pid 140, no arguments)",
            "--replace with other arguments: the live job of the program named, the ended one not"
        );
        assert_eq!(
            others(&app, &["./app", "--x"]),
            "./build/app (pid 115, --demo details)",
            "...the same program by another path to it (a record without its path: by the same words only)"
        );
        assert_eq!(
            others("qml", &["qml", "main.qml"]),
            "qml (pid 130, other.qml)",
            "...a bare name by its name"
        );
        assert_eq!(
            others(
                &format!("{}/build/other", d.display()),
                &["./build/other", "--demo", "details"]
            ),
            "",
            "...another program: none"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A file's mtime set to MS since the epoch (`touch -d @S.mmm`).
    fn set_mtime(p: &std::path::Path, ms: i64) {
        let c = std::ffi::CString::new(p.as_os_str().as_encoded_bytes()).unwrap();
        let t = libc::timespec {
            tv_sec: ms.div_euclid(1000),
            tv_nsec: ms.rem_euclid(1000) * 1_000_000,
        };
        // SAFETY: a NUL-ended path of ours and two timespecs.
        let r = unsafe { libc::utimensat(libc::AT_FDCWD, c.as_ptr(), [t, t].as_ptr(), 0) };
        assert_eq!(r, 0);
    }

    // t_unit_job_note (#286, finding 399; #298, finding 405; #300, finding 406): a `run -d` job that
    // ended within its first 30 s, said once by the box's next command; a box dir of its own, status
    // files dated as the waiter's would be, records as run -d writes them, a job live while its
    // record says "live". Then the run marks, job_live and job_record on the box's processes given.
    #[test]
    fn job_note_as_bash() {
        let d = std::env::temp_dir().join(format!("omabox-jn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for x in ["run", "home", "jobs"] {
            std::fs::create_dir_all(d.join(x)).unwrap();
        }
        std::fs::write(d.join("jobs-noted"), "").unwrap();
        let ds = d.display().to_string();
        let mut ctx = Ctx::new(b"shot", Vec::new());
        ctx.name = b"u".to_vec();
        ctx.d = ds.as_bytes().to_vec();
        let now = now_us() / 1_000_000;
        let n = std::cell::Cell::new(0u32);
        // jn_job NS_OFFSET_S END_AFTER_MS STATUS [PID LIVE ARGV...]: a job started NS_OFFSET_S
        // seconds ago that ended END_AFTER_MS after its start, with its log and, given a PID, its
        // record.
        let jn_job = |off: i64, ms: i64, st: &str, rec: Option<(&str, &str, &[&str])>| {
            let t0 = now - off;
            n.set(n.get() + 1);
            let ns = format!("{t0}{:09}", n.get());
            std::fs::write(d.join(format!("home/run-{ns}.log")), "").unwrap();
            let f = d.join(format!("run/omabox.run-{ns}.exit"));
            std::fs::write(&f, format!("{st}\n")).unwrap();
            set_mtime(&f, t0 * 1000 + ms);
            if let Some((pid, live, argv)) = rec {
                let v = serde_json::json!({"pid": pid, "start": "1", "log": format!("{ds}/home/run-{ns}.log"),
                    "live": live, "exe": "x", "argv": argv});
                std::fs::write(d.join("jobs").join(pid), format!("{v}\n")).unwrap();
            }
            ns
        };
        let note = || {
            let live = |f: &std::path::Path| {
                std::fs::read_to_string(f).is_ok_and(|t| t.contains(r#""live":"live""#))
            };
            crate::exit::heard(|| job_note_with(&ctx, live)).1
        };
        let append = |f: &str, t: &str| {
            let mut h = std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(d.join(f))
                .unwrap();
            std::io::Write::write_all(&mut h, t.as_bytes()).unwrap();
        };
        assert_eq!(note(), "", "no job ended: nothing");
        let ns = jn_job(60, 400, "1", Some(("100", "dead", &["false"])));
        jn_job(
            50,
            30500,
            "1",
            Some(("101", "dead", &["./server", "--port", "1"])),
        );
        jn_job(40, 1500, "0", Some(("102", "dead", &["xdg-open", "URL"])));
        assert_eq!(
            note(),
            format!(
                "omabox: warning: run -d job false (pid 100) exited with status 1 after 0.4s, since the last command (log: {ds}/home/run-{ns}.log)\n"
            ),
            "one that ran past 30 s, one that exited 0 (a one-shot), and one a minute old that ran 0.4 s: only that one said"
        );
        assert_eq!(note(), "", "...once");
        jn_job(
            10,
            2100,
            "3",
            Some(("115", "dead", &["sh", "-c", "sleep 1; exit 3"])),
        );
        assert_eq!(
            note(),
            "omabox: warning: run -d job sh -c sleep 1; exit 3 (pid 115) exited with status 3 after 2.1s, since the last command (log: omabox log -b u run)\n",
            "a job that ended 2.1 s in, its log the newest: its words, pid, status, and log -b NAME run"
        );
        assert_eq!(note(), "", "...said once");
        let ns = jn_job(5, 1000, "143", Some(("116", "dead", &["./app"])));
        jn_job(5, 1200, "143", None);
        std::fs::write(d.join(format!("home/run-9{ns}.log")), "").unwrap();
        let out = note();
        assert_eq!(
            out.lines().count(),
            2,
            "killed, and one whose record went: both said: {out}"
        );
        assert!(
            out.lines().any(|l| l == format!("omabox: warning: run -d job ./app (pid 116) was killed by SIGTERM (143) after 1.0s, since the last command (log: {ds}/home/run-{ns}.log)")),
            "...by its signal, its log by path when not the newest: {out}"
        );
        assert!(
            out.contains(
                "run -d job (its words were not kept) was killed by SIGTERM (143) after 1.2s"
            ),
            "...one with no record: {out}"
        );
        let ns = jn_job(3, 500, "1", Some(("117", "dead", &["./x"])));
        append("jobs-noted", &format!("omabox.run-{ns}.exit\n"));
        assert_eq!(
            note(),
            "",
            "one noted already (--replace stopped it, run -d said it): not said"
        );
        jn_job(
            3,
            100,
            "1",
            Some(("118", "live", &["sh", "-c", "server & exit 1"])),
        );
        assert_eq!(note(), "", "a launcher whose session still runs: no end");
        let ns = jn_job(3, 100, "", Some(("122", "dead", &["./w"])));
        let wf = d.join(format!("run/omabox.run-{ns}.exit"));
        set_mtime(&wf, now_us() / 1000);
        assert_eq!(
            note(),
            "",
            "a status file not written yet: left for the next command"
        );
        std::fs::write(&wf, "4\n").unwrap();
        assert!(
            note().contains("job ./w (pid 122) exited with status 4"),
            "...which says it"
        );
        let long = "a".repeat(80);
        jn_job(3, 100, "2", Some(("119", "dead", &[long.as_str()])));
        assert!(
            note().contains(&format!("job {}… (pid 119)", "a".repeat(59))),
            "long words cut to 60"
        );
        std::os::unix::fs::symlink(
            "/etc/passwd",
            d.join(format!("run/omabox.run-1{}.exit", "0".repeat(18))),
        )
        .unwrap();
        assert_eq!(note(), "", "a link at a status file's name: not read");
        std::fs::remove_file(d.join("jobs-noted")).unwrap();
        jn_job(3, 100, "1", Some(("120", "dead", &["./y"])));
        assert_eq!(
            note(),
            "",
            "a box from an older omabox (no jobs-noted): what is there taken as dealt with"
        );
        assert!(
            !std::fs::read(d.join("jobs-noted"))
                .unwrap_or_default()
                .is_empty(),
            "...and noted"
        );
        jn_job(2, 100, "1", Some(("121", "dead", &["./z"])));
        assert!(
            note().contains("job ./z (pid 121) exited with status 1"),
            "...a job ending after that is said"
        );
        // #298, finding 405: a record found by its log's name (another caller's D spelled
        // otherwise), and one half written beside it (read each on its own).
        jn_job(3, 100, "6", Some(("123", "dead", &["./v"])));
        let r = std::fs::read_to_string(d.join("jobs/123")).unwrap();
        std::fs::write(d.join("jobs/123"), r.replace("/home/", "//home/")).unwrap();
        std::fs::write(d.join("jobs/0"), "{\"pid\":").unwrap();
        assert!(
            note().contains("job ./v (pid 123) exited with status 6"),
            "a record by its log's name, a half-written one beside it: its words"
        );
        std::fs::remove_file(d.join("jobs/0")).unwrap();
        // #300, finding 406: a job killed while an `omabox run` ran in the box ($D/runs:
        // c.START.END, ms; o.PID.START while one runs), or up to 2 s after, was stopped by the agent:
        // not said. An exit, a kill 3 s after, one during a run whose omabox is gone: said.
        let t0 = (now - 20) * 1000;
        std::fs::create_dir_all(d.join("runs")).unwrap();
        std::fs::write(d.join(format!("runs/c.{}.{}", t0 - 500, t0 + 900)), "").unwrap();
        jn_job(20, 800, "143", Some(("124", "dead", &["./k1"])));
        jn_job(20, 2700, "137", Some(("125", "dead", &["./k2"])));
        jn_job(20, 300, "130", Some(("126", "dead", &["./k3"])));
        jn_job(20, 800, "1", Some(("127", "dead", &["./e1"])));
        jn_job(20, 4000, "143", Some(("128", "dead", &["./k4"])));
        let out = note();
        let mut said: Vec<String> = out
            .lines()
            .filter_map(|l| {
                let w = l.strip_prefix("omabox: warning: run -d job ")?;
                let (job, rest) = w.split_once(" (pid ")?;
                let how = rest.split_once(") ")?.1.split(" after ").next()?;
                Some(format!("{job} {how}"))
            })
            .collect();
        said.sort();
        assert_eq!(
            said.join("|"),
            "./e1 exited with status 1|./k4 was killed by SIGTERM (143)",
            "killed during an omabox run or 2 s after: not said; an exit then, and a kill 3 s after: said"
        );
        // (one still running: this test's own process)
        let me = std::process::id();
        std::fs::write(d.join(format!("runs/o.{me}.{}", t0 + 9000)), "").unwrap();
        std::fs::write(d.join(format!("runs/o.999999999.{}", t0 + 9000)), "").unwrap();
        jn_job(20, 9500, "143", Some(("129", "dead", &["./k5"])));
        assert_eq!(note(), "", "...during one still running: not said");
        std::fs::remove_file(d.join(format!("runs/o.{me}.{}", t0 + 9000))).unwrap();
        jn_job(20, 9600, "143", Some(("130", "dead", &["./k6"])));
        assert!(
            note().contains("job ./k6 (pid 130) was killed by SIGTERM"),
            "...one whose omabox is gone without its end: said"
        );
        // run_mark_begin/end: the run's mark open, then closed with its end; one ended long before
        // and one whose omabox is gone dropped.
        std::fs::remove_dir_all(d.join("runs")).unwrap();
        std::fs::create_dir_all(d.join("runs")).unwrap();
        std::fs::write(d.join("runs/c.1000.2000"), "").unwrap();
        std::fs::write(d.join("runs/o.999999999.1000"), "").unwrap();
        let ls = || -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(d.join("runs"))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        };
        let mark = run_mark_begin(&ctx, false);
        let open = ls()
            .iter()
            .filter(|f| shell::re_match(&format!("^o\\.{me}\\.[0-9]{{13}}$"), f.as_bytes()))
            .count();
        run_mark_end(&ctx, mark);
        let after = ls();
        assert_eq!(open, 1, "run marks: open while it runs");
        assert!(
            after.len() == 1 && shell::re_match(r"^c\.[0-9]{13}\.[0-9]{13}$", after[0].as_bytes()),
            "...then closed; an old one and a dead one's dropped: {after:?}"
        );
        // #392: runs back to back (an ended one within 2 s of the next's start) keep one mark, from
        // the first's start to the last's end; one apart from them by more is kept as it is.
        std::fs::remove_dir_all(d.join("runs")).unwrap();
        std::fs::create_dir_all(d.join("runs")).unwrap();
        let t = now_ms();
        std::fs::write(d.join(format!("runs/c.{}.{}", t - 9000, t - 8000)), "").unwrap();
        std::fs::write(d.join(format!("runs/c.{}.{}", t - 3000, t - 2500)), "").unwrap();
        std::fs::write(d.join(format!("runs/c.{}.{}", t - 2400, t - 1500)), "").unwrap();
        for _ in 0..50 {
            let m = run_mark_begin(&ctx, false);
            run_mark_end(&ctx, m);
        }
        let after = ls();
        assert_eq!(
            after.len(),
            2,
            "back to back: one mark, the one apart kept: {after:?}"
        );
        assert!(
            after.contains(&format!("c.{}.{}", t - 9000, t - 8000)),
            "{after:?}"
        );
        let joined = after
            .iter()
            .find(|f| f.starts_with(&format!("c.{}.", t - 3000)));
        let end = joined.and_then(|f| f.rsplit('.').next()?.parse::<i64>().ok());
        assert!(
            end.is_some_and(|e| e >= t),
            "...from the first's start to the last's end: {after:?}"
        );
        // (what job_run_stopped answers: a job that ended in the 0.1 s between two of them, or in
        // the gap the merge closed, was stopped during runs either way)
        let st = |e| job_run_stopped(&ctx, e);
        assert_eq!(
            [st(t - 1800), st(t - 2450), st(t - 5000), st(t - 8500)],
            [Some(false), Some(false), None, Some(false)]
        );
        // #329: a run that kills keeps a mark of its own kind, not merged with a plain one beside it;
        // a job ending in its window was stopped whatever its status (foot exits 230 on SIGTERM).
        let m = run_mark_begin(&ctx, true);
        run_mark_end(&ctx, m);
        let after = ls();
        assert_eq!(
            after.iter().filter(|f| f.starts_with("ck.")).count(),
            1,
            "a kill's own mark: {after:?}"
        );
        assert_eq!(
            st(now_ms()),
            Some(true),
            "...a job ending now: stopped by it"
        );
        assert!(kill_cmd(&[
            b"pkill".to_vec(),
            b"-f".to_vec(),
            b"app-id x".to_vec()
        ]));
        assert!(kill_cmd(&[
            b"sh".to_vec(),
            b"-c".to_vec(),
            b"/usr/bin/killall foot; true".to_vec()
        ]));
        assert!(!kill_cmd(&[
            b"foot".to_vec(),
            b"--app-id".to_vec(),
            b"skill".to_vec()
        ]));
        // The record kept until the end is dealt with: job_live (the box's processes as BOX_PID SID
        // START, host pids from 901) lists a live job, keeps an ended one's record until job_note
        // has noted its end, then drops it.
        let ps = |rows: &[&str]| -> Vec<[Vec<u8>; 4]> {
            rows.iter()
                .enumerate()
                .map(|(i, r)| line(&format!("{} {r}", 901 + i)))
                .collect()
        };
        std::fs::write(d.join("jobs/50"), format!("{{\"pid\":\"50\",\"start\":\"777\",\"log\":\"{ds}/home/run-1000.log\",\"argv\":[\"a\"]}}\n")).unwrap();
        std::fs::write(d.join("jobs/51"), format!("{{\"pid\":\"51\",\"start\":\"778\",\"log\":\"{ds}/home/run-1001.log\",\"argv\":[\"b\"]}}\n")).unwrap();
        assert_eq!(
            job_live_with(
                &ctx,
                &[d.join("jobs/50"), d.join("jobs/51")],
                &ps(&["50 50 777"])
            ),
            vec![(b"901".to_vec(), b"50".to_vec())],
            "job_live: a live job listed, an ended one not"
        );
        assert!(
            d.join("jobs/51").is_file(),
            "...the ended one's record kept: its end not noted yet"
        );
        append("jobs-noted", "omabox.run-1001.exit\n");
        job_live_with(&ctx, &[d.join("jobs/51")], &ps(&["50 50 777"]));
        assert!(!d.join("jobs/51").exists(), "...dropped once it is");
        // job_record: a job gone before it is recorded still is (start -), and one caught before
        // its setsid (its pid in run-job.sh's session) by its own start time.
        job_record_with(
            &ctx,
            b"52",
            format!("{ds}/home/run-1002.log").as_bytes(),
            &[b"./gone".to_vec()],
            Vec::new(),
        );
        let rec = |pid: &str| -> serde_json::Value {
            serde_json::from_slice(&std::fs::read(d.join("jobs").join(pid)).unwrap()).unwrap()
        };
        let r = rec("52");
        assert_eq!(
            (
                r["pid"].as_str(),
                r["start"].as_str(),
                r["argv"][0].as_str()
            ),
            (Some("52"), Some("-"), Some("./gone")),
            "job_record: a job gone already is recorded, start -"
        );
        job_record_with(
            &ctx,
            b"53",
            format!("{ds}/home/run-1003.log").as_bytes(),
            &[b"./early".to_vec()],
            ps(&["53 49 555"]),
        );
        assert_eq!(
            rec("53")["start"].as_str(),
            Some("555"),
            "...one before its setsid: its start"
        );
        assert_eq!(
            job_live_with(&ctx, &[d.join("jobs/53")], &ps(&["53 49 555"])),
            vec![(b"901".to_vec(), b"53".to_vec())],
            "...and live"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    // #299, finding 587: what `jobs`, `stop` and `wait job|log` read of a job's record; a record
    // whose job ended and was dealt with kept in jobs-done for `wait job`; a job named by any pid of
    // its session; the latest by its log's name; ages as `jobs` shows them.
    #[test]
    fn jobs_lookups() {
        let d = std::env::temp_dir().join(format!("omabox-jl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for x in ["jobs", "run", "home"] {
            std::fs::create_dir_all(d.join(x)).unwrap();
        }
        // (a box of this omabox: ends not noted yet are kept in jobs/)
        std::fs::write(d.join("jobs-noted"), "").unwrap();
        let ds = d.display().to_string();
        let mut ctx = Ctx::new(b"jobs", Vec::new());
        ctx.d = ds.as_bytes().to_vec();
        let rec = |dir: &str, pid: &str, ns: &str, argv: &[&str]| {
            let v = serde_json::json!({"pid": pid, "start": "9", "log": format!("{ds}/home/run-{ns}.log"),
                "exe": argv[0], "argv": argv});
            std::fs::create_dir_all(d.join(dir)).unwrap();
            std::fs::write(d.join(dir).join(pid), format!("{v}\n")).unwrap();
        };
        rec("jobs", "40", "1000", &["./server", "--port", "8081"]);
        rec("jobs-done", "41", "3000", &["make"]);
        rec("jobs", "42", "2000", &["sh", "-c", "foot & exit"]);
        let j = job_of(&d.join("jobs/40")).unwrap();
        assert_eq!(
            (
                j.pid.as_slice(),
                j.ns,
                j.words().as_str(),
                j.box_log(d.as_os_str().as_encoded_bytes()),
                j.exit_name()
            ),
            (
                &b"40"[..],
                Some(1000),
                "./server --port 8081",
                Some(b"/home/sbx/run-1000.log".to_vec()),
                Some("omabox.run-1000.exit".to_string())
            ),
            "a record read: pid, start, words, its log in the box, its status file"
        );
        std::fs::write(d.join("jobs/43"), "{\"pid\":").unwrap();
        assert!(job_of(&d.join("jobs/43")).is_none(), "half a record: none");
        assert_eq!(
            job_latest(&ctx).map(|j| j.pid),
            Some(b"41".to_vec()),
            "the latest by its log, an ended one's too"
        );
        std::fs::write(d.join("run/omabox.run-3000.exit"), "2\n").unwrap();
        let done = job_latest(&ctx).unwrap();
        assert_eq!(job_status(&ctx, &done), Some(b"2".to_vec()), "its status");
        std::fs::write(d.join("run/omabox.run-1000.exit"), "x\n").unwrap();
        assert_eq!(job_status(&ctx, &j), None, "...digits only");
        // (job_find of a pid with no live process here: the record of jobs/, then jobs-done/)
        assert_eq!(
            [b"40", b"41", b"44"].map(|p| job_find(&ctx, p).map(|j| j.file)),
            [Some(d.join("jobs/40")), Some(d.join("jobs-done/41")), None]
        );
        assert!(job_find(&ctx, b"4x").is_none());
        let mut a = job_of(&d.join("jobs/40")).unwrap();
        a.procs = vec![(b"900".to_vec(), b"40".to_vec())];
        let mut b = job_of(&d.join("jobs/42")).unwrap();
        b.procs = vec![(b"901".to_vec(), b"57".to_vec())];
        let both = [a, b];
        let named = |p: &[u8]| job_named(&both, p).map(|j| j.pid.clone());
        assert_eq!(
            [named(b"40"), named(b"57"), named(b"42"), named(b"900")],
            [
                Some(b"40".to_vec()),
                Some(b"42".to_vec()),
                Some(b"42".to_vec()),
                None
            ],
            "by its command's pid, any of its session's in the box; never a host pid"
        );
        // retire: out of jobs/ into jobs-done/, which job_find still reads.
        retire(&ctx, &d.join("jobs/42"));
        assert!(!d.join("jobs/42").exists() && d.join("jobs-done/42").is_file());
        assert_eq!(
            job_find(&ctx, b"42").map(|j| j.file),
            Some(d.join("jobs-done/42"))
        );
        assert_eq!(
            [0, 59, 60, 192, 3599, 3600, 7500].map(age_text),
            ["0s", "59s", "1m00s", "3m12s", "59m59s", "1h00m", "2h05m"]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    // t_unit_proto_error (#335, finding 589): libwayland-client's line for the error the compositor
    // closed the connection with, the last one of a log, found wherever a toolkit put it in a line.
    #[test]
    fn proto_line_found() {
        let t = b"starting\nxdg_wm_base@3: error 2: wrong configure serial: 7\nqt: bye\n";
        assert_eq!(
            proto_line(t).as_deref(),
            Some(&b"xdg_wm_base@3: error 2: wrong configure serial: 7"[..]),
            "the line, not what follows it"
        );
        assert_eq!(
            proto_line(b"[12:00] wl_registry#2: error 0: invalid global wl_compositor (99)")
                .as_deref(),
            Some(&b"wl_registry#2: error 0: invalid global wl_compositor (99)"[..]),
            "a prefix in front of it left out"
        );
        assert_eq!(
            proto_line(b"[destroyed object]: error 1: gone\n").as_deref(),
            Some(&b"[destroyed object]: error 1: gone"[..]),
            "an error on an object the client had destroyed"
        );
        assert_eq!(
            proto_line(b"a@1: error 1: first\nb@2: error 2: second\r\x1b[0m\n").as_deref(),
            Some(&b"b@2: error 2: second  [0m"[..]),
            "the last of two, its control characters spaces"
        );
        for no in [
            &b"Error 71 (Protocol error) dispatching to Wayland display\n"[..],
            b"user@host: error 2 was fine\n",
            b"me@example.com: error: x\n",
            b"",
        ] {
            assert_eq!(proto_line(no), None, "{}", String::from_utf8_lossy(no));
        }
        let long = format!("x@1: error 1: {}\n", "é".repeat(400));
        assert_eq!(
            proto_line(long.as_bytes()).map(|l| String::from_utf8_lossy(&l).chars().count()),
            Some(300),
            "cut to 300 characters"
        );
    }

    // wl_end: libwayland's line first; else GTK's and Qt's own, a protocol error only where the line
    // says so (as GTK 4.24 and Qt 6.12 wrote them in a box: a bad bind, a connection shut down, Qt
    // in pt_BR).
    #[test]
    fn wl_end_words() {
        let w = |t: &str| wl_end(t.as_bytes()).map(|v| String::from_utf8_lossy(&v).into_owned());
        let p = "its Wayland connection was closed for a protocol error: ";
        assert_eq!(
            w(
                "Gdk-Message: 02:57:17.648: Error 71 (Protocol error) dispatching to Wayland display.\n"
            ),
            Some(format!(
                "{p}Error 71 (Protocol error) dispatching to Wayland display."
            )),
            "GTK, EPROTO: a protocol error, its prefix left out"
        );
        assert_eq!(
            w("Gdk-Message: 1.0: Error 71 (Erro de protocolo) dispatching to Wayland display.\n"),
            Some(format!(
                "{p}Error 71 (Erro de protocolo) dispatching to Wayland display."
            )),
            "...by its number, whatever the locale"
        );
        assert_eq!(
            w("Gdk-Message: 1.0: Error 104 (Connection reset by peer) dispatching to Wayland display.\n"),
            Some("its Wayland connection failed: Error 104 (Connection reset by peer) dispatching to Wayland display.".into()),
            "GTK, another errno: failed, not a protocol error"
        );
        assert_eq!(
            w("Gdk-Message: 02:57:37.874: Lost connection to Wayland compositor.\n"),
            Some("its Wayland connection was lost: Lost connection to Wayland compositor.".into()),
            "GTK, the connection gone: lost"
        );
        assert_eq!(
            w("The Wayland connection experienced a fatal error: Protocol error\n"),
            Some(format!(
                "{p}The Wayland connection experienced a fatal error: Protocol error"
            )),
            "Qt, EPROTO: a protocol error"
        );
        assert_eq!(
            w(
                "The Wayland connection experienced a fatal error during blocking read event: Protocol error\n"
            ),
            Some(format!(
                "{p}The Wayland connection experienced a fatal error during blocking read event: Protocol error"
            )),
            "...in its blocking read too"
        );
        assert_eq!(
            w("The Wayland connection experienced a fatal error: Erro de protocolo\n"),
            Some("its Wayland connection failed: The Wayland connection experienced a fatal error: Erro de protocolo".into()),
            "Qt in another locale, or another errno: failed, not said to be a protocol error"
        );
        assert_eq!(
            w("The Wayland connection broke. Did the Wayland compositor die?\n"),
            Some("its Wayland connection was lost: The Wayland connection broke. Did the Wayland compositor die?".into()),
            "Qt, the connection gone: lost"
        );
        assert_eq!(
            w(
                "xdg_surface#12: error 3: x\nThe Wayland connection experienced a fatal error: Protocol error\n"
            ),
            Some(format!("{p}xdg_surface#12: error 3: x")),
            "libwayland's line first: it names the object"
        );
        assert_eq!(
            w(
                "Lost connection to Wayland compositor.\nError 71 (Protocol error) dispatching to Wayland display.\n"
            ),
            Some(format!(
                "{p}Error 71 (Protocol error) dispatching to Wayland display."
            )),
            "of the toolkit's, the last"
        );
        assert_eq!(w("segfault\nexit 1\n"), None, "none: nothing");
    }

    /// #635: the word that names a command's program, for the desktop's copy of it.
    #[test]
    fn the_word_of_a_program() {
        let of = |s: &str| {
            let v: Vec<Vec<u8>> = s.split(' ').map(|w| w.as_bytes().to_vec()).collect();
            program_word(&v).map(|(w, script)| (String::from_utf8_lossy(w).into_owned(), script))
        };
        for (cmd, want) in [
            ("/p/app x", Some(("/p/app", false))),
            ("env A=1 app x", Some(("app", false))),
            ("env A=1 python3 app.py", Some(("app.py", true))),
            ("env -i app", None),
            ("python3 -u app.py x", Some(("app.py", true))),
            ("python3 -c pass app.py", None),
            ("python3 -um app app.py", None),
            ("sh -lc x app.sh", None),
            ("bash -e app.sh", Some(("app.sh", true))),
            ("node --eval x app.js", None),
            ("node --inspect app.js", Some(("app.js", true))),
            ("java -Dx.cache=1 -jar app.jar", Some(("app.jar", true))),
            ("sh", None),
        ] {
            assert_eq!(of(cmd), want.map(|(w, s)| (w.to_string(), s)), "{cmd}");
        }
    }

    /// #665: which jobs a look stops: a look's of the same program, whatever its arguments; one
    /// `run -d` started is only named.
    #[test]
    fn the_jobs_a_look_stops() {
        let d = std::env::temp_dir().join(format!("omabox-lj-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("jobs")).unwrap();
        let mut ctx = Ctx::new(b"look", Vec::new());
        ctx.d = shell::bytes(&d).to_vec();
        let words =
            |s: &str| -> Vec<Vec<u8>> { s.split(' ').map(|w| w.as_bytes().to_vec()).collect() };
        for (pid, look, cmd) in [
            ("11", true, "foot -T one"),
            ("12", false, "foot -T two"),
            ("13", true, "env A=1 foot -T three"),
            ("14", true, "python3 a.py x"),
            ("15", true, "sh -c foot"),
            ("16", true, "foot -T ended"),
            ("17", true, "timeout 600 foot -T five"),
            ("18", true, "flatpak run org.a.A"),
            ("19", false, "/usr/bin/timeout 9 foot"),
        ] {
            let log = cat!(ctx.d, "/home/run-10", pid, ".log");
            job_record_with(&ctx, pid.as_bytes(), &log, &words(cmd), Vec::new());
            if look {
                look_mark(&ctx, &log);
            }
        }
        let of = |cmd: &str| {
            let (a, b, c) = look_jobs(&ctx, &words(cmd), |f| !f.ends_with("16"));
            let pids = |v: Vec<Job>| {
                let p: Vec<_> = v
                    .iter()
                    .map(|j| String::from_utf8_lossy(&j.pid).into_owned())
                    .collect();
                p.join(" ")
            };
            (pids(a), pids(b), pids(c))
        };
        // (the third: a look's through the same launcher or `sh -c`, which may be another program's)
        for (cmd, looks, runs, maybe) in [
            ("foot -T four", "11 13", "12", ""),
            ("foot -T two", "11 12 13", "", ""),
            ("kitty -T one", "", "", ""),
            ("python3 ./a.py y", "14", "", ""),
            ("python3 b.py x", "", "", ""),
            ("sh -c foot", "15", "", ""),
            ("sh -c kitty", "", "", "15"),
            ("timeout 600 foot -T five", "17", "", ""),
            ("env A=1 timeout 600 foot -T five", "17", "", ""),
            ("timeout 600 kitty", "", "", "17"),
            ("flatpak run org.a.B", "", "", "18"),
            ("flatpak run org.a.A", "18", "", ""),
            ("/usr/bin/timeout 9 foot", "19", "", "17"),
        ] {
            assert_eq!(
                of(cmd),
                (looks.to_string(), runs.to_string(), maybe.to_string()),
                "{cmd}"
            );
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// #665: looks at once in one box each mark their own job's record, never write over another's.
    #[test]
    fn looks_at_once_mark_their_own() {
        let d = std::env::temp_dir().join(format!("omabox-lm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("jobs")).unwrap();
        let ds = shell::bytes(&d).to_vec();
        let pids = ["11", "12", "13", "14"];
        let ctx = || {
            let mut c = Ctx::new(b"look", Vec::new());
            c.d.clone_from(&ds);
            c
        };
        for p in pids {
            let log = cat!(ds, "/home/run-10", p, ".log");
            job_record_with(&ctx(), p.as_bytes(), &log, &[b"foot".to_vec()], Vec::new());
        }
        std::thread::scope(|s| {
            for p in pids {
                let (c, log) = (ctx(), cat!(ds, "/home/run-10", p, ".log"));
                s.spawn(move || {
                    for _ in 0..300 {
                        look_mark(&c, &log);
                    }
                });
            }
        });
        for p in pids {
            let v = record(&d.join("jobs").join(p)).unwrap_or_default();
            assert_eq!(v["pid"], serde_json::json!(p), "{v}");
            assert_eq!(v["look"], Value::Bool(true), "{v}");
        }
        assert_eq!(
            std::fs::read_dir(&d).unwrap().count(),
            1,
            "nothing left beside jobs/"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    // job_note and a log that holds that line: said after the job's warning; a log that is a link
    // to a host file is not read (the box writes its HOME).
    #[test]
    fn job_note_says_proto_error() {
        let d = std::env::temp_dir().join(format!("omabox-jpe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for x in ["run", "home", "jobs"] {
            std::fs::create_dir_all(d.join(x)).unwrap();
        }
        std::fs::write(d.join("jobs-noted"), "").unwrap();
        let ds = d.display().to_string();
        let mut ctx = Ctx::new(b"shot", Vec::new());
        ctx.name = b"u".to_vec();
        ctx.d = ds.as_bytes().to_vec();
        let now = now_us() / 1_000_000;
        let job = |k: u32, log: &str| {
            let t0 = now - 5;
            let ns = format!("{t0}{k:09}");
            let lf = d.join(format!("home/run-{ns}.log"));
            if let Some(target) = log.strip_prefix("->") {
                std::os::unix::fs::symlink(target, &lf).unwrap();
            } else {
                std::fs::write(&lf, log).unwrap();
            }
            let f = d.join(format!("run/omabox.run-{ns}.exit"));
            std::fs::write(&f, "1\n").unwrap();
            set_mtime(&f, t0 * 1000 + 700);
            let v = serde_json::json!({"pid": k.to_string(), "start": "1",
                "log": format!("{ds}/home/run-{ns}.log"), "exe": "x", "argv": ["./app"]});
            std::fs::write(d.join("jobs").join(k.to_string()), format!("{v}\n")).unwrap();
        };
        let note = || crate::exit::heard(|| job_note_with(&ctx, |_| false)).1;
        job(
            1,
            "hello\nwl_registry#2: error 0: invalid global wl_compositor (4294967295)\nbye\n",
        );
        assert_eq!(
            note(),
            "omabox: warning: run -d job ./app (pid 1) exited with status 1 after 0.7s, since the last command (log: omabox log -b u run)\n\
             omabox: its Wayland connection was closed for a protocol error: wl_registry#2: error 0: invalid global wl_compositor (4294967295)\n",
            "the job's end, then the protocol error its log holds"
        );
        let host = d.join("host-file");
        std::fs::write(&host, "x@1: error 1: a host file\n").unwrap();
        job(2, &format!("->{}", host.display()));
        let out = note();
        assert!(
            out.contains("job ./app (pid 2) exited with status 1") && !out.contains("protocol"),
            "a log that is a link: its end said, the file it leads to not read: {out}"
        );
        job(3, "plain failure\n");
        let out = note();
        assert!(
            out.contains("(pid 3)") && !out.contains("protocol"),
            "no such line: only the end: {out}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    // #666: a job that crashed: how to have the next one's backtrace, once a command, or where its own
    // is when a gdb --watch of it caught the signal; nothing of the kind for another end.
    #[test]
    fn job_note_leads_to_a_backtrace() {
        let d = std::env::temp_dir().join(format!("omabox-jcr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for x in ["run", "home", "jobs"] {
            std::fs::create_dir_all(d.join(x)).unwrap();
        }
        std::fs::write(d.join("jobs-noted"), "").unwrap();
        let ds = d.display().to_string();
        let mut ctx = Ctx::new(b"shot", Vec::new());
        ctx.name = b"u".to_vec();
        ctx.d = ds.as_bytes().to_vec();
        let now = now_us() / 1_000_000;
        let job = |k: u32, st: &str| {
            let t0 = now - 5;
            let ns = format!("{t0}{k:09}");
            std::fs::write(d.join(format!("home/run-{ns}.log")), "").unwrap();
            let f = d.join(format!("run/omabox.run-{ns}.exit"));
            std::fs::write(&f, format!("{st}\n")).unwrap();
            set_mtime(&f, t0 * 1000 + 2200);
            let v = serde_json::json!({"pid": k.to_string(), "start": "1",
                "log": format!("{ds}/home/run-{ns}.log"), "exe": "x", "argv": ["./app"]});
            std::fs::write(d.join("jobs").join(k.to_string()), format!("{v}\n")).unwrap();
        };
        let note = || crate::exit::heard(|| job_note_with(&ctx, |_| false)).1;
        let next = "omabox: a backtrace of the next crash: run it again, omabox gdb -b u --pid PID --watch (the new pid) before it crashes, then omabox log -b u gdb --crash\n";
        let its = "omabox: its backtrace: omabox log -b u gdb --crash\n";
        job(7, "139");
        assert_eq!(
            note(),
            format!(
                "omabox: warning: run -d job ./app (pid 7) was killed by SIGSEGV (139) after 2.2s, since the last command (log: omabox log -b u run)\n{next}"
            )
        );
        for (k, st) in [(8, "132"), (9, "134"), (10, "135"), (11, "136")] {
            job(k, st);
        }
        let out = note();
        assert_eq!(out.matches("was killed by SIG").count(), 4, "{out}");
        assert_eq!(
            out.matches(next).count(),
            1,
            "four crashes: said once: {out}"
        );
        for (k, st) in [(12, "1"), (13, "137"), (14, "143")] {
            job(k, st);
            let out = note();
            assert!(
                out.contains(&format!("(pid {k})")) && !out.contains("backtrace"),
                "no crash ({st}): {out}"
            );
        }
        // Two watches in one log: the crash of the first comes after the header of the second.
        let watched = "\n== omabox gdb --watch app (pid 15 in the box), T1\n\n== omabox gdb --watch app (pid 16 in the box), T2\n\nThread 1 \"app\" received signal SIGSEGV, Segmentation fault.\n";
        std::fs::write(d.join("home/gdb.log"), watched).unwrap();
        job(15, "139");
        let out = note();
        assert!(out.ends_with(its) && !out.contains(next), "watched: {out}");
        job(5, "139");
        let out = note();
        assert!(out.ends_with(next), "pid 5 is not pid 15: {out}");
        job(16, "134");
        let out = note();
        assert!(out.ends_with(next), "watched, no such signal in it: {out}");
        // A watch of the app under a wrapper script, whose pid is the job's: gdb.rs names the job.
        let under = "\n== omabox gdb --watch app (pid 19 in the box), T3, of run -d job 18\n\nProgram received signal SIGSEGV, Segmentation fault.\n";
        std::fs::write(d.join("home/gdb.log"), under).unwrap();
        job(18, "139");
        let out = note();
        assert!(
            out.ends_with(its) && !out.contains(next),
            "its app watched: {out}"
        );
        job(1, "139");
        let out = note();
        assert!(out.ends_with(next), "job 1 is not job 18: {out}");
        let host = d.join("host-file");
        std::fs::write(&host, watched).unwrap();
        std::fs::remove_file(d.join("home/gdb.log")).unwrap();
        std::os::unix::fs::symlink(&host, d.join("home/gdb.log")).unwrap();
        job(17, "139");
        std::fs::write(&host, watched.replace("16", "17")).unwrap();
        let out = note();
        assert!(
            out.ends_with(next),
            "a link out of the box is not read: {out}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    // #321: a run -d job's log in the box is under the box's own HOME.
    #[test]
    fn job_box_log_desk() {
        let d = std::env::temp_dir().join(format!("omabox-jbd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("jobs")).unwrap();
        std::fs::write(
            d.join("box.json"),
            r#"{"desktop":"desk","home":"/home/someone"}"#,
        )
        .unwrap();
        let v = serde_json::json!({"pid": "40", "start": "9", "log": "/x/home/run-1000.log",
            "exe": "make", "argv": ["make"]});
        std::fs::write(d.join("jobs/40"), format!("{v}\n")).unwrap();
        let j = job_of(&d.join("jobs/40")).unwrap();
        assert_eq!(
            j.box_log(d.as_os_str().as_encoded_bytes()),
            Some(b"/home/someone/run-1000.log".to_vec())
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
