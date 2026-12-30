//! `look app` and `look page`: the program (Chromium on the page) as a job of the box's, its window
//! waited for, keys sent, shot (a page's contact sheet), its output (a page's console) read.

use super::*;

/// After a look app's program ended before its window, as E (`exited with status 126`), its log
/// TAIL: jobs::exit_hint's line for 126 and 127, as the look that runs it.
pub(super) fn look_exit_hint(e: &[u8], cmd: &[Vec<u8>], tail: &[u8]) -> Vec<Vec<u8>> {
    look_exit_hint_as(e, b"omabox look app --", cmd, tail)
}

/// look_exit_hint with RUN the look that runs the command again (`omabox look app --overlay DIR --`).
pub(super) fn look_exit_hint_as(
    e: &[u8],
    run: &[u8],
    cmd: &[Vec<u8>],
    tail: &[u8],
) -> Vec<Vec<u8>> {
    // (wait job's detail: `exited with status N`, maybe more after it)
    let st: &[u8] = if crate::exit::contains(e, b"exited with status 126") {
        b"126"
    } else if crate::exit::contains(e, b"exited with status 127") {
        b"127"
    } else {
        return Vec::new();
    };
    let file = |f: &str| std::path::Path::new(f).is_file();
    let has = |t: &str| {
        ["/usr/bin/", "/usr/local/bin/"]
            .iter()
            .any(|d| std::path::Path::new(&format!("{d}{t}")).is_file())
    };
    crate::jobs::exit_hint(b"", run, st, cmd, tail, &has, &file)
}

/// run's note that the program's path is relative to a folder the box does not have (ERR, its
/// stderr; finding 743): the note up to its fix, and the folder. None without that note.
pub(super) fn run_cwd_said(err: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let l = err.split(|&c| c == b'\n').find(|l| {
        crate::exit::contains(l, b" is relative to ")
            && crate::exit::contains(l, b"runs in the box HOME (")
    })?;
    let l = &l[pos(l, b"note: ")? + 6..];
    let i = pos(l, b" is relative to ")? + 16;
    let dir = l[i..i + pos(&l[i..], b", which ")?].to_vec();
    Some((l[..pos(l, b"); ")? + 1].to_vec(), dir))
}

/// The notes on a program that ended (E, how; TAIL its output), in a box that lacked the folder its
/// path is relative to (CWD, run_cwd_said's; finding 743): the folder mounted, and the 126/127 hint
/// on the look that mounts it, which would fail again in the box HOME otherwise. A look's own box
/// takes `--overlay DIR` on the look; a box that was up (OWN, NAME) is started again with it.
pub(super) fn look_exit_notes(
    e: &[u8],
    cwd: Option<&(Vec<u8>, Vec<u8>)>,
    own: bool,
    name: &[u8],
    cmd: &[Vec<u8>],
    tail: &[u8],
) -> Vec<Vec<u8>> {
    let Some((head, dir)) = cwd else {
        return look_exit_hint(e, cmd, tail);
    };
    let run = if own {
        cat!("omabox look app -b ", name, " --")
    } else {
        cat!("omabox look app --overlay ", dir, " --")
    };
    let hint = look_exit_hint_as(e, &run, cmd, tail);
    let fix = match (own, hint.is_empty()) {
        (true, _) => cat!(
            "down, then up -b ",
            name,
            " --overlay ",
            dir,
            " (or --ro-bind, read-only) mounts it"
        ),
        (false, true) => {
            let words: Vec<Vec<u8>> = cmd.iter().map(|w| crate::jobs::word(w)).collect();
            cat!(run, " ", words.join(&b' '), " mounts it")
        }
        (false, false) => cat!("--overlay ", dir, " on the look mounts it"),
    };
    let mut v = vec![cat!(head, "; ", fix)];
    v.extend(hint);
    v
}

/// What follows the path in each of repo::host_path_notes' notes, the likeliest to be in a path last.
const HOST_SAID: [&[u8]; 6] = [
    b" is not in box '",
    b" is a shot, which omabox wrote on the host, not in box '",
    b" is in your HOME, which box '",
    b" is box '",
    b" is in box '",
    b" is in ",
];

/// Where the path of N, one of run_host_said's, ends.
fn said_path_end(n: &[u8]) -> Option<usize> {
    HOST_SAID.iter().find_map(|m| pos(n, m))
}

/// run's notes that the command names a host path the box does not have, or has elsewhere (ERR, its
/// stderr; #301), as a look's notes (#578): the program's "No such file or directory" is for a file
/// the host has. In a look's own box (OWN false: a throwaway, which nothing can be copied into) the
/// fix is `--ro-bind DIR` on the look. A shot's is a mount too: a look is of a program that opens it,
/// which run's `cp` on the host does not help. The last may be how many more paths there are.
pub(super) fn run_host_said(err: &[u8], own: bool) -> Vec<Vec<u8>> {
    err.split(|&c| c == b'\n')
        .filter_map(|l| {
            if let Some(i) = pos(l, b"note: and ") {
                return crate::exit::contains(l, b" more host paths in the command")
                    .then(|| &l[i + 6..]);
            }
            let l = &l[pos(l, b"note: /")? + 6..];
            said_path_end(l).map(|_| l)
        })
        .map(|l| {
            const UP: &[u8] = b"down, then up --ro-bind ";
            const SHOT: &[u8] = b"it needs no box; read or copy it there: cp ";
            if let Some(i) = pos(l, SHOT) {
                let file = &l[i + SHOT.len()..];
                let file = file.strip_suffix(b" DEST").unwrap_or(file);
                return if own {
                    cat!(&l[..i], UP, file, " mounts it")
                } else {
                    cat!(&l[..i], "--ro-bind ", file, " on the look mounts it")
                };
            }
            let (Some(i), false) = (pos(l, UP), own) else {
                return l.to_vec();
            };
            // (the fix begins after the last "): " before it: "copy it ..., or down, then up ...")
            let at = l[..i]
                .windows(3)
                .rposition(|w| w == b"): ")
                .map_or(i, |s| s + 3);
            let rest = &l[i + UP.len()..];
            let rest = match pos(rest, b" mounts it") {
                Some(m) => cat!(&rest[..m], " on the look mounts it", &rest[m + 10..]),
                None => rest.to_vec(),
            };
            cat!(&l[..at], "--ro-bind ", rest)
        })
        .take(4)
        .collect()
}

/// The path arguments of a program that opened its window that the host has and the box does not, as
/// run said them before it started (ERR, its stderr): the app shows without them, its empty state for
/// a data folder, and nothing else says so (#647). Each a problem, and run's words with the fix a note,
/// as for a program that ended (a problem's line is cut, the fix is at its end). Not a file the program
/// has written there since (its log, a picture); a folder it made is said, as an app makes the data
/// folder it does not find.
fn args_missing(ctx: &Ctx, a: &App, name: &[u8], err: &[u8], l: &mut Look) {
    let written = |p: &[u8]| match crate::boxes::box_pid(&ctx.d) {
        crate::boxes::BoxPid::Pid(pid) => crate::exec::file_in_box(&ctx.d, &pid, p),
        _ => false,
    };
    let mut missing = |path: &[u8], notes: Vec<Vec<u8>>| {
        l.problem(cat!(
            "the box did not have its argument ",
            path,
            " when it started"
        ));
        l.notes.extend(notes);
    };
    let mut more = None;
    for n in run_host_said(err, a.own) {
        let Some(end) = said_path_end(&n) else {
            more = Some(n);
            continue;
        };
        if !written(&n[..end]) {
            missing(&n[..end], vec![n.clone()]);
        }
    }
    if let Some(cwd) = run_cwd_said(err) {
        let word = &cwd.0[..pos(&cwd.0, b" is relative to ").unwrap_or(0)];
        let there = cat!(crate::boxes::box_home(&ctx.d), "/", word);
        // (the program itself was found: a file here that only shares its name)
        if a.cmd[0] != word && !written(&there) {
            missing(
                word,
                look_exit_notes(b"", Some(&cwd), a.own, name, &a.cmd, b""),
            );
        }
    }
    l.notes.extend(more);
}

/// Why the look's program (its box pid; None: it ended before that was read) opened no window, when
/// Vulkan on NVIDIA is why (#643).
fn vulkan_said(ctx: &Ctx, pid: Option<i64>) -> Option<Vec<u8>> {
    let pid = match pid {
        Some(p) => p.to_string().into_bytes(),
        None => crate::jobs::job_latest(ctx)?.pid,
    };
    let n = crate::jobs::vulkan_note(ctx, Some(&pid))?;
    Some(n.strip_prefix(b"note: ").unwrap_or(&n).to_vec())
}

/// Where NEEDLE first is in HAY.
pub(super) fn pos(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The report's `window:` line, `CLASS "TITLE" WxH (LAYOUT)`. A page's window is called chromium,
/// and Chromium gives an --app window a class of its own (`chrome-<the page's path>-Default`) that
/// `--window chromium` does not select (#471): its address is said as the selector.
pub(super) fn report_window_line(
    page: bool,
    class: &str,
    title: &str,
    size: &str,
    layout: &str,
    addr: &str,
) -> Vec<u8> {
    if page {
        format!("chromium \"{title}\" {size} ({layout}; select it with --window {addr})")
            .into_bytes()
    } else {
        format!("{class} \"{title}\" {size} ({layout})").into_bytes()
    }
}

/// The program's window: the job's (its pid), else the first that is not one of BEFORE (the
/// addresses there when it was started: none in a throwaway box, so any); None before one is up.
pub fn window_of(windows: &[u8], pid: Option<i64>, before: &[String]) -> Option<Value> {
    let v: Value = serde_json::from_slice(windows).ok()?;
    let all = v.as_array()?;
    let addr = |w: &Value| w.get("address").and_then(Value::as_str).map(String::from);
    all.iter()
        .find(|w| pid.is_some() && w.get("pid").and_then(Value::as_i64) == pid)
        .or_else(|| {
            all.iter()
                .find(|w| addr(w).is_none_or(|a| !before.contains(&a)))
        })
        .cloned()
}

/// The addresses of `windows --json`'s windows.
pub fn addresses(windows: &[u8]) -> Vec<String> {
    serde_json::from_slice::<Value>(windows)
        .ok()
        .and_then(|v| {
            Some(
                v.as_array()?
                    .iter()
                    .filter_map(|w| w.get("address").and_then(Value::as_str).map(String::from))
                    .collect(),
            )
        })
        .unwrap_or_default()
}

/// The pages earlier looks left open in a box that stays up: each `look page` Chromium job is
/// stopped, so the next one starts a Chromium of its own on the profile (a second one beside it
/// would hand its page to the first and end, its console never read).
pub(super) fn stop_pages(name: &[u8]) {
    let r = ob(&[b"jobs", b"-b", name, b"--json"]);
    let Ok(Value::Array(jobs)) = serde_json::from_slice::<Value>(&r.out) else {
        return;
    };
    for j in jobs {
        let ours = j.get("argv").and_then(Value::as_array).is_some_and(|v| {
            v.iter().any(|w| {
                w.as_str()
                    .is_some_and(|w| w.contains("omabox-look-chromium"))
            })
        });
        if let (true, Some(pid)) = (ours, j.get("pid").and_then(Value::as_i64)) {
            ob(&[b"stop", b"-b", name, pid.to_string().as_bytes()]);
        }
    }
}

/// The job's log LOG, `<box dir>/home/run-NS.log` as `run -d --print-log` names it: a file in the
/// box HOME, which the box writes, so it is read as S7 reads one (box_home_file: by the fd it opened
/// with no link followed and no FIFO waited on, a regular file only, its first READ_CAP bytes), never
/// by its path (finding 747). Empty when it is not such a file.
pub fn job_log(log: &[u8]) -> Vec<u8> {
    let Some(i) = log.windows(6).rposition(|w| w == b"/home/") else {
        return Vec::new();
    };
    let (d, file) = (&log[..i], &log[i + 6..]);
    if file.is_empty() || file.contains(&b'/') {
        return Vec::new();
    }
    crate::boxes::box_home_read(d, &String::from_utf8_lossy(file), crate::boxes::READ_CAP)
        .unwrap_or_default()
}

/// The job whose log is LOG: its pid, while `jobs` lists it.
pub(super) fn job_pid(name: &[u8], log: &[u8]) -> Option<i64> {
    let r = ob(&[b"jobs", b"-b", name, b"--json"]);
    let v: Value = serde_json::from_slice(&r.out).ok()?;
    v.as_array()?
        .iter()
        .find(|j| j.get("log").and_then(Value::as_str).map(str::as_bytes) == Some(log))
        .and_then(|j| j.get("pid").and_then(Value::as_i64))
}

/// How the job PID ended ("exited with status 3"), once it has; None: the box's latest job, the
/// look's own when it ended before its pid was read.
pub(super) fn job_end(name: &[u8], pid: Option<i64>) -> Option<Vec<u8>> {
    let p = pid.map(|p| p.to_string());
    let mut w: Vec<&[u8]> = vec![b"wait", b"-b", name, b"--json", b"--timeout", b"1s", b"job"];
    if let Some(p) = &p {
        w.push(p.as_bytes());
    }
    let r = ob(&w);
    let v: Value = serde_json::from_slice(&r.out).ok()?;
    (v.get("result").and_then(Value::as_str) == Some("satisfied")).then(|| {
        v.get("detail")
            .and_then(Value::as_str)
            .unwrap_or("ended")
            .as_bytes()
            .to_vec()
    })
}

pub(super) fn app(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let mut a = parse(ctx, args, "app")?;
    let me = std::process::id();
    // (a throwaway is taken down however this ends, as a throwaway run's: the box's reaper retries
    // once we are gone)
    let (name, guard) = pick(ctx, &mut a, me)?;
    let r = app_in(ctx, &a, &name, me);
    if let Some(g) = guard {
        g.finish();
    }
    r
}

/// look page FILE|URL: Chromium in the box on it, as an app window (its own profile in the box HOME,
/// its sandbox kept), the page's console read from Chromium's log (--enable-logging=stderr): its
/// uncaught exceptions and messages naming an error are the problems, the rest of Chromium's log
/// (the box's missing system bus and the like) is not shown. A file's folder is bound read-only.
pub(super) fn page(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let mut a = parse(ctx, args, "page")?;
    let what = a.dir.take().unwrap_or_default();
    // A file, however it is written (#491): a path, a file:// URL, either with a #fragment or a
    // ?query the page reads. Its folder is what the box must have, so a URL is no way around that.
    let (url, file) = if Re::new("^https?://").is_some_and(|r| r.is_match(&what)) {
        (what, None)
    } else {
        let Some((f, tail)) = page_file(&what) else {
            return Err(ctx.die(cat!(
                "look page: no such file: ",
                what,
                " (a FILE, or an http:// or file:// URL)"
            )));
        };
        (cat!("file://", percent_encode_path(&f), tail), Some(f))
    };
    let bind = file
        .as_ref()
        .map(|f| f[..f.iter().rposition(|&c| c == b'/').unwrap_or(0)].to_vec());
    a.cmd = vec![
        b"sh".to_vec(),
        b"-c".to_vec(),
        CHROMIUM_SH.as_bytes().to_vec(),
        b"sh".to_vec(),
        url,
    ];
    let me = std::process::id();
    let (name, guard) = pick(ctx, &mut a, me)?;
    // A box that was up has only the folders it was started with: a file outside them is said.
    if let Some(d) = bind.filter(|_| !a.own) {
        a.up.extend([b"--ro-bind".to_vec(), d]);
    }
    if a.own {
        if let Some(f) = &file {
            if !ob(&[b"run", b"-b", &name, b"--", b"test", b"-r", f]).ok {
                return Err(ctx.die(cat!(
                    "look page: box '",
                    name,
                    "' does not have ",
                    f,
                    " (not in a folder it was started with): omabox look page ",
                    f,
                    " --fresh opens it in a box of its own"
                )));
            }
        }
    }
    let r = page_in(ctx, &a, &name, me);
    if let Some(g) = guard {
        g.finish();
    }
    r
}

/// look page's FILE as a file here: its real path and what follows it for the page (a `#fragment`
/// or a `?query`, kept as written). WHAT is a path or a `file://` URL (`file://localhost/` too, its
/// `%XX` read); the whole of it first, a file's name may hold `#` or `?`. None: no such file.
pub(super) fn page_file(what: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let (path, url) = match what.strip_prefix(b"file://") {
        Some(p) => (p.strip_prefix(b"localhost").unwrap_or(p), true),
        None => (what, false),
    };
    if url && !path.starts_with(b"/") {
        return None;
    }
    let cut = path.iter().position(|&c| c == b'#' || c == b'?');
    let mut tries = vec![(path, &b""[..])];
    if let Some(i) = cut {
        tries.push((&path[..i], &path[i..]));
    }
    for (p, tail) in tries {
        let p = if url { percent_decode(p) } else { p.to_vec() };
        let f = crate::repo::readlink_f(&p).unwrap_or_default();
        if !f.is_empty() && shell::path(&f).is_file() {
            return Some((f, tail.to_vec()));
        }
    }
    None
}

/// An http(s) URL's host and port (80 or 443 when it names none), a host of letters, digits, dots
/// and dashes only: what a connection check may be made to. None for anything else.
pub(super) fn http_host_port(url: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let (rest, default) = match url.strip_prefix(b"http://") {
        Some(r) => (r, &b"80"[..]),
        None => (url.strip_prefix(b"https://")?, &b"443"[..]),
    };
    let end = rest
        .iter()
        .position(|&c| matches!(c, b'/' | b'?' | b'#'))
        .unwrap_or(rest.len());
    let auth = &rest[..end];
    let (host, port) = match auth.iter().rposition(|&c| c == b':') {
        Some(i) => (&auth[..i], &auth[i + 1..]),
        None => (auth, default),
    };
    let ok = !host.is_empty()
        && host
            .iter()
            .all(|&c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
        && !host.starts_with(b"-")
        && !port.is_empty()
        && port.len() <= 5
        && port.iter().all(u8::is_ascii_digit);
    ok.then(|| (host.to_vec(), port.to_vec()))
}

/// A file's path as a `file://` URL's path (#526): `%`, `#`, `?`, a space and the control bytes as
/// `%XX`, so Chromium opens that file (a `#` in its name had it load the part before, the shot its
/// "file not found" page); anything else as written.
pub(super) fn percent_encode_path(p: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(p.len());
    for &c in p {
        if c <= b' ' || c == 0x7f || b"%#?".contains(&c) {
            out.extend(format!("%{c:02X}").bytes());
        } else {
            out.push(c);
        }
    }
    out
}

/// A URL path's `%XX` as bytes; anything else as written.
fn percent_decode(p: &[u8]) -> Vec<u8> {
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(p.len());
    let mut i = 0;
    while i < p.len() {
        match (
            p[i],
            p.get(i + 1).copied().and_then(hex),
            p.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(h), Some(l)) => {
                out.push(h * 16 + l);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Chromium on $1 as an app window: the first of chromium, google-chrome-stable, chrome on the box's
/// PATH, its profile in the box HOME, its log (the page's console) on stderr.
pub(super) const CHROMIUM_SH: &str = r#"b=$(command -v chromium || command -v google-chrome-stable || command -v chrome) || { echo "fatal: no Chromium in the box (chromium, google-chrome-stable)" >&2; exit 127; }; exec "$b" --app="$1" --user-data-dir="$HOME/.cache/omabox-look-chromium" --enable-logging=stderr --no-first-run --no-default-browser-check --password-store=basic"#;

/// A page's console in Chromium's log: each `CONSOLE` line as `message (source:line)`.
pub fn console_lines(log: &[u8]) -> Vec<Vec<u8>> {
    let Some(re) = Re::new(r":CONSOLE[:(]([0-9]+)\)?\] (.*), source: ([^ ]*)") else {
        return Vec::new();
    };
    log.split(|&c| c == b'\n')
        .filter_map(|l| {
            let line = re.group(l, 1)?;
            let mut msg = re.group(l, 2)?;
            if msg.len() >= 2 && msg.starts_with(b"\"") && msg.ends_with(b"\"") {
                msg = msg[1..msg.len() - 1].to_vec();
            }
            let src = re.group(l, 3)?;
            let file = src.rsplit(|&c| c == b'/').next().unwrap_or(&src).to_vec();
            Some(cat!(msg, " (", file, ":", line, ")"))
        })
        .collect()
}

/// The console lines that are problems: an uncaught exception, or a message naming an error.
pub fn console_problems(lines: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let Some(re) = Re::new(r"^uncaught |error|failed to load|net::err_") else {
        return Vec::new();
    };
    lines
        .iter()
        .filter(|l| re.is_match(&l.to_ascii_lowercase()))
        .cloned()
        .collect()
}

pub(super) fn app_in(ctx: &Ctx, a: &App, name: &[u8], me: u32) -> Res<()> {
    let mut l = Look::new(a.keep.then_some(name));
    start(ctx, a, name, me, &[], &mut l)?;
    let Some(j) = launch(ctx, a, name, &mut l, || {})? else {
        return l.finish();
    };
    let mut seen = Seen::default();
    if let Some(w) = &j.win {
        let sel = address(w).as_bytes();
        settle(a, name, sel, b"5s");
        seen.shot = one_shot(a, name, sel, b"5s", true, &mut l);
        seen.window = window_end(name, &j, w, false, &mut l);
        args_missing(ctx, a, name, &j.run_err, &mut l);
        if let Some(p) = j.pid {
            let p = p.to_string().into_bytes();
            l.notes.extend(crate::jobs::cpu_notes(ctx, Some(&p)));
        }
    }
    job_report(ctx, a, name, &j, l, seen, |output, l| {
        l.problems.extend(problem_lines(&output));
        output
    })
}

/// A page's look: as an app's, its earlier Chromium stopped first in a box that was up, the keys
/// sent while --shots' shots are taken (a contact sheet), and its console (console_lines) as its
/// output, the console's errors as its problems.
pub(super) fn page_in(ctx: &Ctx, a: &App, name: &[u8], me: u32) -> Res<()> {
    let mut l = Look::new(a.keep.then_some(name));
    start(ctx, a, name, me, &[], &mut l)?;
    // An http(s) page nothing answers at is shot as Chromium's error page, which neither its log nor
    // its window says (#491, finding 761): one connection from the box first, no request sent.
    if let Some((host, port)) = a.cmd.last().and_then(|u| http_host_port(u)) {
        let r = ob(&[
            b"run",
            b"-b",
            name,
            b"--",
            b"timeout",
            b"3",
            b"bash",
            b"-c",
            b"exec 3<>\"/dev/tcp/$1/$2\"",
            b"_",
            &host,
            &port,
        ]);
        if !r.ok {
            l.problem(cat!(
                "nothing answers at ",
                host,
                ":",
                port,
                " from the box (no server there, or the box's network does not reach it: --net, --allow): the page did not load, the shot is the browser's error page"
            ));
        }
    }
    let prep = || {
        if a.own {
            stop_pages(name);
        }
    };
    let Some(j) = launch(ctx, a, name, &mut l, prep)? else {
        return l.finish();
    };
    let mut seen = Seen::default();
    if let Some(w) = &j.win {
        let sel = address(w).as_bytes();
        settle(a, name, sel, b"2s");
        if a.shots > 1 {
            (seen.shot, seen.sheet) = sheet_shots(a, name, sel, &mut l);
        } else {
            seen.shot = one_shot(a, name, sel, b"2s", false, &mut l);
        }
        seen.window = window_end(name, &j, w, true, &mut l);
    }
    job_report(ctx, a, name, &j, l, seen, |output, l| {
        let c = console_lines(&output);
        l.problems.extend(console_problems(&c));
        c.iter().flat_map(|l| cat!(l, "\n")).collect()
    })
}

/// A look's program, a job of the box's: its log (its output), its pid while `jobs` listed it, and
/// its window (None: it ended, or none came within --timeout, which the look's problems say).
pub(super) struct Job {
    log: Vec<u8>,
    pid: Option<i64>,
    win: Option<Value>,
    /// (what `run -d` said on stderr as it started it)
    run_err: Vec<u8>,
}

/// What a look saw of its program's window: its shot, a page's contact sheet, its line.
#[derive(Default)]
pub(super) struct Seen {
    shot: Option<Vec<u8>>,
    sheet: Option<Vec<u8>>,
    window: Vec<u8>,
}

/// The program, a job of the box's (its log is its output), then its window, or its end, or the
/// timeout. In a box that was up: the same program still running from an earlier look is stopped first,
/// whatever its arguments, and said (look_replace; PREP runs before that, after the windows there were
/// read), one `run -d` started never (#665); and its window is the job's, else one that was not there before it (never another program's). None: it ended at once,
/// and L holds its report.
pub(super) fn launch(
    ctx: &Ctx,
    a: &App,
    name: &[u8],
    l: &mut Look,
    prep: impl FnOnce(),
) -> Res<Option<Job>> {
    let before: Vec<String> = if a.own {
        addresses(&ob(&[b"windows", b"-b", name, b"--json"]).out)
    } else {
        Vec::new()
    };
    prep();
    if a.own {
        l.notes.extend(crate::jobs::look_replace(ctx, &a.cmd)?);
    }
    let mut run: Vec<&[u8]> = vec![b"run", b"-b", name, b"-d", b"-q", b"--print-log", b"--"];
    run.extend(a.cmd.iter().map(Vec::as_slice));
    let r = ob(&run);
    // A program named relative to a folder the box lacks: run's note, as the look's (finding 743),
    // in place of a 126/127 hint that would fail again in the box HOME.
    let cwd = run_cwd_said(&r.err);
    if !r.ok {
        // One that ended at once ran: its end and its output are the report.
        if let Some((end, log)) = ended_at_once(&r.err) {
            l.problem(cat!("it ", end, ", before opening a window"));
            let output = job_log(&log);
            l.problems.extend(problem_lines(&output));
            l.notes.extend(look_exit_notes(
                &end,
                cwd.as_ref(),
                a.own,
                name,
                &a.cmd,
                &output,
            ));
            l.notes.extend(run_host_said(&r.err, a.own));
            l.notes.extend(vulkan_said(ctx, None));
            l.head("screenshot", b"none");
            l.output = Some(output);
            return Ok(None);
        }
        let _ = std::io::Write::write_all(&mut std::io::stderr(), &r.err);
        return Err(ctx.die("look: the program could not be started in the box"));
    }
    let log = shell::subst(&r.out);
    crate::jobs::look_mark(ctx, &log);
    let pid = job_pid(name, &log);
    let start = Instant::now();
    let mut win = None;
    // (one that ended before its pid was read, as a script does at once, has ended: its end now,
    // not a wait for a window to the timeout)
    let mut ended = if pid.is_none() {
        job_end(name, None)
    } else {
        None
    };
    while ended.is_none() && start.elapsed() < a.timeout {
        win = window_of(&ob(&[b"windows", b"-b", name, b"--json"]).out, pid, &before);
        if win.is_some() {
            break;
        }
        if pid.is_some() && job_pid(name, &log).is_none() {
            ended = job_end(name, pid);
            break;
        }
        crate::sig::sleep(Duration::from_millis(150));
    }
    if win.is_none() {
        l.problem(match &ended {
            Some(e) => cat!("it ", e, " before opening a window"),
            None => cat!(
                "no window within ",
                format!("{:.0}s", a.timeout.as_secs_f64()),
                " (--timeout for a slower one)"
            ),
        });
        // A script not executable (126) or named without ./ (127): the look that runs it (#471).
        let e = ended.unwrap_or_default();
        let tail = job_log(&log);
        l.notes.extend(look_exit_notes(
            &e,
            cwd.as_ref(),
            a.own,
            name,
            &a.cmd,
            &tail,
        ));
        l.notes.extend(run_host_said(&r.err, a.own));
        l.notes.extend(vulkan_said(ctx, pid));
    }
    let run_err = r.err;
    Ok(Some(Job {
        log,
        pid,
        win,
        run_err,
    }))
}

/// A window's selector: its address (`active` without one).
pub(super) fn address(w: &Value) -> &str {
    w.get("address").and_then(Value::as_str).unwrap_or("active")
}

/// `wait still` on the window SEL, for WAIT at most.
pub(super) fn still_cmd<'a>(name: &'a [u8], sel: &'a [u8], wait: &'a [u8]) -> [&'a [u8]; 8] {
    [
        b"wait",
        b"-b",
        name,
        b"--timeout",
        wait,
        b"still",
        b"--window",
        sel,
    ]
}

/// Before keys: the window's first frames drawn (a shell still starting drops what it is sent).
pub(super) fn settle(a: &App, name: &[u8], sel: &[u8], wait: &[u8]) {
    if !a.keys.is_empty() {
        ob(&still_cmd(name, sel, wait));
    }
}

/// `keys` with the look's keys to the window SEL.
pub(super) fn keys_cmd<'a>(a: &'a App, name: &'a [u8], sel: &'a [u8]) -> Vec<&'a [u8]> {
    let mut keys: Vec<&[u8]> = vec![b"keys", b"-b", name, b"--window", sel, b"--wait"];
    keys.extend(a.keys.iter().map(Vec::as_slice));
    keys
}

/// How the keys went: a failure but their --wait's timeout is a problem, and their warnings.
pub(super) fn keys_done(r: Ran, problems: &mut Vec<Vec<u8>>) {
    if !r.ok && r.code != 124 {
        problems.push(cat!("keys: ", shell::subst(&r.err)));
    }
    warnings(&r.err, problems);
}

/// The keys, --after, the window still (for WAIT; MOVING: one still moving said), then its shot.
pub(super) fn one_shot(
    a: &App,
    name: &[u8],
    sel: &[u8],
    wait: &[u8],
    moving: bool,
    l: &mut Look,
) -> Option<Vec<u8>> {
    if !a.keys.is_empty() {
        keys_done(ob(&keys_cmd(a, name, sel)), &mut l.problems);
    }
    if let Some(d) = &a.after {
        ob(&[b"wait", b"--json", b"for", d]);
    }
    let r = ob(&still_cmd(name, sel, wait));
    if r.code == 124 && moving {
        l.note(b"still changing after 5s: the shot is of a moving window".to_vec());
    }
    let mut sh: Vec<&[u8]> = vec![b"shot", b"-b", name, b"--window", sel];
    if let Some(o) = &a.out {
        sh.extend([b"-o".as_slice(), o]);
    }
    let r = ob(&sh);
    hang_problems(&r.err, &mut l.problems);
    if r.ok {
        last_line(&r.out)
    } else {
        l.problem(cat!("shot: ", shell::subst(&r.err)));
        None
    }
}

/// A contact sheet: the keys (a held one too) sent while --shots' shots are taken over --after (2 s
/// by default), on real time and real frames. The last shot, and the sheet (None: each shot named
/// in the notes, in order).
pub(super) fn sheet_shots(
    a: &App,
    name: &[u8],
    sel: &[u8],
    l: &mut Look,
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let keys = keys_cmd(a, name, sel);
    let span = a
        .after
        .as_deref()
        .and_then(ms_duration)
        .and_then(|v| u64::try_from(v).ok())
        .unwrap_or(2000);
    let step = Duration::from_millis(span / u64::from(a.shots));
    let mut paths: Vec<Vec<u8>> = Vec::new();
    std::thread::scope(|sc| {
        let k = (!a.keys.is_empty()).then(|| sc.spawn(|| ob(&keys)));
        for n in 0..a.shots {
            crate::sig::sleep(step);
            let o = a.out.as_ref().map(|o| suffixed(o, &format!("{}", n + 1)));
            let mut sh: Vec<&[u8]> = vec![b"shot", b"-b", name, b"--window", sel];
            if let Some(o) = &o {
                sh.extend([b"-o".as_slice(), o]);
            }
            if let Some(p) = last_line(&ob(&sh).out) {
                paths.push(p);
            }
        }
        if let Some(Ok(r)) = k.map(|k| k.join()) {
            keys_done(r, &mut l.problems);
        }
    });
    let shot = paths.last().cloned();
    let out_s = a.out.as_ref().map_or_else(
        || cat!(shot.clone().unwrap_or_default(), "-sheet.png"),
        |o| suffixed(o, "sheet"),
    );
    match contact_sheet(&paths, a.shots.min(4), &out_s) {
        Ok(p) => (shot, Some(p)),
        Err(why) => {
            l.note(cat!(
                "no contact sheet (",
                why,
                "): the shots are each named in order"
            ));
            for (n, p) in paths.iter().enumerate() {
                l.note(cat!(format!("shot {}: ", n + 1), p));
            }
            (shot, None)
        }
    }
}

/// The window W's line (a PAGE's names its selector), and the job's end once it opened (a crash
/// after its first frame): a problem.
pub(super) fn window_end(name: &[u8], j: &Job, w: &Value, page: bool, l: &mut Look) -> Vec<u8> {
    let s = |k: &str| w.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let size = w
        .get("size")
        .and_then(Value::as_array)
        .map(|v| format!("{}x{}", v[0], v.get(1).unwrap_or(&Value::Null)))
        .unwrap_or_default();
    let layout = if w.get("floating").and_then(Value::as_bool) == Some(true) {
        "floating"
    } else {
        "tiled"
    };
    let line = report_window_line(page, &s("class"), &s("title"), &size, layout, address(w));
    if j.pid.is_some() && job_pid(name, &j.log).is_none() {
        if let Some(e) = j.pid.and_then(|p| job_end(name, Some(p))) {
            l.problem(cat!("it ", e, " after opening its window"));
        }
    }
    line
}

/// The end of an app's or a page's look: in a box that stays up the program does too (said, with
/// what stops it); its log read (job_log), made the report's output by OUTPUT; what was SEEN; the
/// report.
pub(super) fn job_report(
    ctx: &Ctx,
    a: &App,
    name: &[u8],
    j: &Job,
    mut l: Look,
    seen: Seen,
    output: impl FnOnce(Vec<u8>, &mut Look) -> Vec<u8>,
) -> Res<()> {
    if a.own {
        if let Some(p) = j.pid.filter(|_| job_pid(name, &j.log).is_some()) {
            l.note(cat!(
                "left running in the box: omabox stop -b ",
                name,
                " ",
                p.to_string()
            ));
        }
    }
    let output = output(job_log(&j.log), &mut l);
    l.head("screenshot", seen.shot.as_deref().unwrap_or(b"none"));
    if let Some(sh) = &seen.sheet {
        l.head("sheet", sh);
    }
    if !seen.window.is_empty() {
        l.head("window", &seen.window);
    }
    l.own_box(ctx, a.own, name);
    l.output = Some(output);
    l.finish()
}

/// look --shots N's contact sheet of PATHS (COLS a row, each one's name under it: #672) at OUT
/// (finding 749): each shot read as the
/// regular file it is (no link followed: a shot's -o may be in a box HOME) into a folder of omabox's
/// own, montaged there by magick as PNGs (`png:`, no coder taken from a name), and the sheet put at
/// OUT in its folder held, made and renamed there: never through a link at OUT or OUT.part, never
/// over a file that is not an image. OUT resolved, or the words for why there is none.
pub(super) fn contact_sheet(paths: &[Vec<u8>], cols: u32, out: &[u8]) -> Result<Vec<u8>, Vec<u8>> {
    use crate::shots::{OutFile, magick_label, name_label, open_regular, png_arg};
    let to = OutFile::at(out, true)?;
    let magick = || b"ImageMagick's magick montage".to_vec();
    let Ok((_, tmp)) = shell::mktemp_args(&[b"-d"]) else {
        return Err(magick());
    };
    let r = (|| {
        let mut args: Vec<Vec<u8>> = vec![b"montage".to_vec()];
        let font = crate::grid::font("sans");
        if !font.is_empty() {
            args.extend([b"-font".to_vec(), font]);
        }
        for (n, p) in paths.iter().enumerate() {
            let f = cat!(tmp, "/", (n + 1).to_string(), ".png");
            let mut src = open_regular(p).ok_or_else(|| cat!("cannot read the shot ", p))?;
            std::fs::File::create_new(shell::path(&f))
                .and_then(|mut dst| std::io::copy(&mut src, &mut dst))
                .map_err(|_| magick())?;
            // (before its picture: magick puts a label only on what it reads after it, #672)
            args.extend([
                b"-label".to_vec(),
                magick_label(&name_label(p)),
                png_arg(&f),
            ]);
        }
        let made = cat!(tmp, "/sheet.png");
        args.extend(
            [
                "-tile".to_string(),
                format!("{cols}x"),
                "-geometry".into(),
                "480x+4+4".into(),
                "-pointsize".into(),
                "16".into(),
            ]
            .map(String::into_bytes),
        );
        args.push(png_arg(&made));
        let mut m = std::process::Command::new("magick");
        m.args(args.iter().map(|a| OsStr::from_bytes(a)))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if !m.status().is_ok_and(|st| st.success()) {
            return Err(magick());
        }
        let mut f = open_regular(&made).ok_or_else(magick)?;
        to.put(&mut f)?;
        Ok(to.path())
    })();
    let _ = std::fs::remove_dir_all(shell::path(&tmp));
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::look::tests::w;

    /// #672: each picture's name under it, as it is: nothing in a name is magick's to read (`@FILE`
    /// a file's text, `%w` a width, `&lt;` a character), and no two names draw the same.
    #[test]
    #[ignore = "runs magick: run by test/run.sh (cargo test -- --ignored)"]
    fn contact_sheet_names_each_picture() {
        let t = std::env::temp_dir().join(format!("omabox-lnames-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(&t).unwrap();
        let magick = |a: &[&str]| {
            let o = std::process::Command::new("magick")
                .args(a)
                .output()
                .unwrap();
            assert!(o.status.success(), "magick {a:?}");
            String::from_utf8(o.stdout).unwrap()
        };
        // The sheet of one 480x100 picture of that name: its height, and the row under the picture.
        let row = |name: &str| {
            let f = t.join(name);
            let made = t.join("made.png").display().to_string();
            magick(&["-size", "480x100", "xc:red", &format!("png:{made}")]);
            std::fs::rename(&made, &f).unwrap();
            let out = t.join("sheet.png");
            let (f, out) = (shell::bytes(&f).to_vec(), shell::bytes(&out).to_vec());
            assert_eq!(contact_sheet(&[f], 1, &out), Ok(out.clone()));
            let out = format!("png:{}", String::from_utf8(out).unwrap());
            let r = magick(&[
                &out,
                "-crop",
                "x20+0+106",
                "+repage",
                "-format",
                "%h %k %#",
                "info:",
            ]);
            let mut r = r.split(' ').map(String::from);
            let mut next = || r.next().unwrap_or_default();
            let (h, colours, sum) = (next(), next(), next());
            assert_eq!(h, "20", "{name}: room for a label under it");
            assert!(colours.parse::<u64>().unwrap() > 1, "{name}: a label");
            (magick(&[&out, "-format", "%h", "info:"]), sum)
        };
        // (cargo runs a test in the crate's folder: @Cargo.toml would be that file's text)
        let names = [
            "plain.png",
            "other.png",
            "@Cargo.toml.png",
            "Cargo.toml.png",
            "%w.png",
            "480.png",
            "a\\nb.png",
            "anb.png",
            "&lt;.png",
            "<.png",
        ];
        let rows: Vec<_> = names.iter().map(|n| row(n)).collect();
        for (n, r) in names.iter().zip(&rows) {
            assert_eq!(r.0, rows[0].0, "{n}: one line, as a plain name");
        }
        for (i, r) in rows.iter().enumerate() {
            for (j, q) in rows.iter().enumerate().skip(i + 1) {
                assert_ne!(r.1, q.1, "{} and {} drawn alike", names[i], names[j]);
            }
        }
        let _ = std::fs::remove_dir_all(&t);
    }

    /// Finding 749: look --shots' sheet never written through a link at its name, a shot read
    /// through none (a box's -o), a text file at the name kept; else made, a PNG.
    #[test]
    #[ignore = "runs magick: run by test/run.sh (cargo test -- --ignored)"]
    fn contact_sheet_through_no_link() {
        let t = std::env::temp_dir().join(format!("omabox-lsheet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(&t).unwrap();
        let p = |n: &str| shell::bytes(&t.join(n)).to_vec();
        for n in ["a.png", "b.png"] {
            let ok = std::process::Command::new("magick")
                .args(["-size", "8x8", "xc:red"])
                .arg(format!("png:{}", t.join(n).display()))
                .status()
                .is_ok_and(|s| s.success());
            assert!(ok, "magick made {n}");
        }
        let secret = t.join("secret");
        std::fs::write(&secret, "keep").unwrap();
        let shots = vec![p("a.png"), p("b.png")];
        std::os::unix::fs::symlink(&secret, t.join("s1.png")).unwrap();
        let e = contact_sheet(&shots, 2, &p("s1.png")).unwrap_err();
        assert!(e.ends_with(
            b" is a link: omabox writes through none (name the file itself, or a new path)"
        ));
        std::os::unix::fs::symlink(&secret, t.join("s2.png.part")).unwrap();
        assert!(contact_sheet(&shots, 2, &p("s2.png")).is_err());
        std::fs::write(t.join("s3.png"), "text").unwrap();
        assert!(contact_sheet(&shots, 2, &p("s3.png")).is_err());
        std::os::unix::fs::symlink(&secret, t.join("c.png")).unwrap();
        let e = contact_sheet(&[p("a.png"), p("c.png")], 2, &p("s4.png")).unwrap_err();
        assert!(
            e.starts_with(b"cannot read the shot "),
            "a shot that is a link"
        );
        assert_eq!(std::fs::read_to_string(&secret).unwrap(), "keep");
        assert_eq!(std::fs::read_to_string(t.join("s3.png")).unwrap(), "text");
        assert_eq!(contact_sheet(&shots, 2, &p("s5.png")), Ok(p("s5.png")));
        assert!(crate::shots::png_size(&p("s5.png")).is_some());
        let _ = std::fs::remove_dir_all(&t);
    }

    /// #471: a look app whose program was not executable names the look that runs it.
    #[test]
    fn a_look_at_a_script_not_executable() {
        let cmd = w(&["./hello.py"]);
        let tail = b"setsid: failed to execute ./hello.py: Permission denied\n";
        assert_eq!(
            look_exit_hint(b"exited with status 126", &cmd, tail),
            [b"./hello.py is not executable: omabox look app -- python3 ./hello.py".to_vec()]
        );
        assert!(look_exit_hint(b"exited with status 0", &cmd, tail).is_empty());
        assert!(look_exit_hint(b"exited with status 1", &cmd, tail).is_empty());
        assert_eq!(
            look_exit_hint(b"exited with status 126, x", &cmd, tail).len(),
            1
        );
    }

    /// Finding 743: a look's program named relative to a folder its box does not have: run's note,
    /// with the look that mounts it, and a 126/127 hint on that look, not one that fails again.
    #[test]
    fn a_look_from_a_folder_its_box_lacks() {
        let err = b"omabox: note: hello.py is relative to /p/x, which box 'look-1' does not have: the command runs in the box HOME (/home/sbx); run --overlay /p/x (or --ro-bind, read-only) mounts it\nomabox: run: other\n";
        let cwd = run_cwd_said(err);
        let head = b"hello.py is relative to /p/x, which box 'look-1' does not have: the command runs in the box HOME (/home/sbx)";
        assert_eq!(cwd, Some((head.to_vec(), b"/p/x".to_vec())));
        assert!(run_cwd_said(b"omabox: run: x\n").is_none());
        // #578: a host path the box lacks, as run said it; a throwaway's fix is on the look
        let err = b"omabox: note: /s/app/x.sh is not in box 'look-1' (a box sees the repo and what --ro-bind mounts, not /tmp or the rest of HOME): copy it into the box HOME (omabox path --home; /home/sbx in the box), or down, then up --ro-bind /s/app mounts it\nomabox: the command exited with status 127 at once in box 'look-1'\n";
        assert_eq!(
            run_host_said(err, false),
            [b"/s/app/x.sh is not in box 'look-1' (a box sees the repo and what --ro-bind mounts, not /tmp or the rest of HOME): --ro-bind /s/app on the look mounts it".to_vec()]
        );
        assert_eq!(
            run_host_said(err, true),
            [b"/s/app/x.sh is not in box 'look-1' (a box sees the repo and what --ro-bind mounts, not /tmp or the rest of HOME): copy it into the box HOME (omabox path --home; /home/sbx in the box), or down, then up --ro-bind /s/app mounts it".to_vec()]
        );
        assert!(run_host_said(b"omabox: run: x\n", false).is_empty());
        // #647: the rest of run's wordings, a path with " is in " in its name, and the count of others
        let err = b"omabox: note: /tmp/omabox-b-1.png is a shot, which omabox wrote on the host, not in box 'b': it needs no box; read or copy it there: cp /tmp/omabox-b-1.png DEST\nomabox: note: /run/user/1/omabox/b/home/d is box 'b''s HOME as the host has it (omabox path --home): in the box it is /home/sbx/d\nomabox: note: /s/it is in/x is not in box 'b' (a box sees): y\nomabox: note: and 2 more host paths in the command that box 'b' has elsewhere or not at all\n";
        let said = run_host_said(err, false);
        let shot =
            b"/tmp/omabox-b-1.png is a shot, which omabox wrote on the host, not in box 'b': ";
        assert_eq!(
            said[0],
            cat!(shot, "--ro-bind /tmp/omabox-b-1.png on the look mounts it")
        );
        assert_eq!(
            run_host_said(err, true)[0],
            cat!(
                shot,
                "down, then up --ro-bind /tmp/omabox-b-1.png mounts it"
            )
        );
        let paths: Vec<_> = said
            .iter()
            .map(|n| said_path_end(n).map(|e| &n[..e]))
            .collect();
        assert_eq!(
            paths,
            [
                Some(&b"/tmp/omabox-b-1.png"[..]),
                Some(b"/run/user/1/omabox/b/home/d"),
                Some(b"/s/it is in/x"),
                None
            ]
        );
        assert!(said[3].starts_with(b"and 2 more"));
        let tail = b"setsid: failed to execute hello.py: No such file or directory\n";
        let cmd = w(&["hello.py"]);
        let v = look_exit_notes(
            b"exited with status 127",
            cwd.as_ref(),
            false,
            b"look-1",
            &cmd,
            tail,
        );
        assert_eq!(
            v[0],
            cat!(head, "; --overlay /p/x on the look mounts it"),
            "{v:?}"
        );
        assert_eq!(v.len(), 2, "{v:?}");
        // (the 127 hint names a file in the caller's folder only when there is one: here, none)
        let v = look_exit_notes(
            b"exited with status 2",
            cwd.as_ref(),
            false,
            b"look-1",
            &cmd,
            b"",
        );
        assert_eq!(
            v,
            [cat!(
                head,
                "; omabox look app --overlay /p/x -- hello.py mounts it"
            )]
        );
        // (quoted, to paste)
        let v = look_exit_notes(
            b"",
            cwd.as_ref(),
            false,
            b"look-1",
            &w(&["sh", "-c", "data; echo a"]),
            b"",
        );
        assert!(
            v[0].ends_with(b" -- sh -c 'data; echo a' mounts it"),
            "{v:?}"
        );
        let v = look_exit_notes(
            b"exited with status 2",
            cwd.as_ref(),
            true,
            b"mine",
            &cmd,
            b"",
        );
        assert_eq!(
            v,
            [cat!(
                head,
                "; down, then up -b mine --overlay /p/x (or --ro-bind, read-only) mounts it"
            )]
        );
        assert_eq!(
            look_exit_notes(b"exited with status 2", None, false, b"look-1", &cmd, b""),
            Vec::<Vec<u8>>::new()
        );
    }

    /// #526: a file's path goes into its file:// URL encoded, and comes back the same file.
    #[test]
    fn a_page_path_encoded_in_its_url() {
        assert_eq!(
            percent_encode_path(b"/w/C#/a b?%41.html"),
            b"/w/C%23/a%20b%3F%2541.html"
        );
        assert_eq!(
            percent_encode_path("/w/é.html".as_bytes()),
            "/w/é.html".as_bytes()
        );
        let p = b"/w/x#1?q %.html";
        assert_eq!(percent_decode(&percent_encode_path(p)), p);
    }

    /// #471: a page's window line names a selector that picks it, not the word chromium.
    #[test]
    fn a_page_window_names_its_selector() {
        assert_eq!(
            report_window_line(
                true,
                "chrome-__x_index.html-Default",
                "Rocks",
                "800x600",
                "tiled",
                "0xab"
            ),
            b"chromium \"Rocks\" 800x600 (tiled; select it with --window 0xab)"
        );
        assert_eq!(
            report_window_line(false, "foot", "t", "800x600", "tiled", "0xab"),
            b"foot \"t\" 800x600 (tiled)"
        );
    }

    /// In a box that stays up a program's window is its own (its pid), else one that was not there
    /// when it was started; a throwaway box has none before, so any.
    #[test]
    fn the_window_of_a_look_in_a_box_that_was_up() {
        let w = br#"[{"address":"0xa","pid":7},{"address":"0xb","pid":9}]"#;
        let addr = |v: Option<Value>| v.and_then(|v| v["address"].as_str().map(String::from));
        assert_eq!(addresses(w), ["0xa", "0xb"]);
        assert_eq!(addr(window_of(w, Some(9), &[])).as_deref(), Some("0xb"));
        assert_eq!(addr(window_of(w, Some(1), &[])).as_deref(), Some("0xa"));
        assert_eq!(
            addr(window_of(w, Some(1), &["0xa".into()])).as_deref(),
            Some("0xb")
        );
        assert_eq!(
            addr(window_of(w, None, &["0xa".into(), "0xb".into()])),
            None
        );
    }

    #[test]
    fn a_pages_console() {
        let log = b"[1:2:1119/140516.305313:ERROR:dbus/bus.cc:405] Failed to connect to the bus\n[1:1:1119/140516.4:INFO:CONSOLE:2] \"log line\", source: file:///x/page/index.html (2)\n[1:1:1119/140516.6:INFO:CONSOLE:9] \"Uncaught ReferenceError: player is not defined\", source: file:///x/page/broken.html (9)\n[1:1:1:INFO:CONSOLE(4)] \"an error happened\", source: http://127.0.0.1:8081/app.js (4)\n";
        let c = console_lines(log);
        assert_eq!(
            c,
            [
                b"log line (index.html:2)".to_vec(),
                b"Uncaught ReferenceError: player is not defined (broken.html:9)".to_vec(),
                b"an error happened (app.js:4)".to_vec()
            ]
        );
        assert_eq!(console_problems(&c), c[1..].to_vec());
    }

    /// Finding 747: the job's log is read from the box HOME's fd, never by its path: a link there to
    /// a host file reads nothing, a FIFO does not hang the look, a path not in a box HOME is not read.
    #[test]
    fn a_jobs_log_is_read_as_the_boxs() {
        let d = std::env::temp_dir().join(format!("omabox-joblog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("home")).unwrap();
        std::fs::write(d.join("secret"), "host secret\n").unwrap();
        std::fs::write(d.join("home/run-1.log"), "hello\n").unwrap();
        std::os::unix::fs::symlink(d.join("secret"), d.join("home/run-2.log")).unwrap();
        let c = std::ffi::CString::new(d.join("home/run-3.log").as_os_str().as_encoded_bytes())
            .unwrap();
        // SAFETY: a path of ours, NUL-terminated.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        let log = |n: &str| cat!(shell::bytes(&d), "/home/", n);
        let (l1, l2, l3) = (log("run-1.log"), log("run-2.log"), log("run-3.log"));
        let s = shell::bytes(&d.join("secret")).to_vec();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send((job_log(&l1), job_log(&l2), job_log(&l3), job_log(&s)));
        });
        let r = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the look waited on a FIFO");
        assert_eq!(r.0, b"hello\n");
        assert_eq!(r.1, b"", "a link to a host file");
        assert_eq!(r.2, b"", "a FIFO");
        assert_eq!(r.3, b"", "not a file of a box HOME");
        let _ = std::fs::remove_dir_all(&d);
    }
}
