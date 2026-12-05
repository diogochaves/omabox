//! `omabox log missing` (#453, finding 797): the programs something in a box tried to run and that
//! weren't there. Two sources, both free until asked: the box's bash not-found hook (share/missing.sh,
//! exported to everything the box starts: ~/missing.log, a line a try, with who tried), and the
//! shapes these failures take in the box's logs (a shell's "command not found" from a shell that lost
//! the hook, a shell's "No such file or directory" for a program named by its path, which no hook
//! sees (finding 832), Quickshell's "Process failed to start", Python's FileNotFoundError from subprocess, GLib's
//! "Failed to execute child process", Node's "spawn X ENOENT", Go's "executable file not found").
//! A program that fails silently without a shell between (a C execvp whose error nobody prints, a
//! Python FileNotFoundError caught) is not seen: no unprivileged way catches it at no cost (the
//! spike's seccomp and LD_PRELOAD numbers are in finding 797).

use crate::shell::Re;
use std::collections::BTreeSet;

/// One try at a missing program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Try {
    /// The program as it was asked for (a name, or a path).
    pub program: Vec<u8>,
    /// Who tried: the process that started the shell (the hook), or the kind of program the log
    /// line shows (bash, quickshell, python...).
    pub process: Vec<u8>,
    /// That process's pid in the box, when known.
    pub pid: Option<u32>,
    /// The command line: the shell's (the hook), empty when not known.
    pub command: Vec<u8>,
    /// Where it was seen: `hook`, or the log (`shell`, `apps`, `run 984`...).
    pub from: Vec<u8>,
}

/// What wrote a log line: a shell's line is skipped for a program the hook saw (the hook printed it).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shape {
    Shell,
    /// A shell's miss of a program named by its path (finding 832): bash calls no hook for a name
    /// with a slash, so the log's line is the only trace. A failed redirection prints the same line,
    /// so a path whose name ends as a data file's does (`> /gone/x.log`) is not counted.
    Path,
    Other,
}

/// Whether PATH, from a shell's `PATH: No such file or directory`, may name a program: not a file
/// whose extension says data (a redirection's target, a sourced config), as `out.log`, `x.json`.
fn may_be_program(path: &[u8]) -> bool {
    const DATA: &[&[u8]] = &[
        b"log", b"txt", b"json", b"conf", b"cfg", b"toml", b"yaml", b"yml", b"ini", b"css", b"qml",
        b"png", b"svg", b"jpg", b"jpeg", b"gif", b"webp", b"lock", b"pid", b"sock", b"tmp", b"csv",
        b"md", b"xml", b"html", b"db", b"sqlite", b"state", b"cache", b"out", b"err", b"list",
    ];
    let name = path.rsplit(|&c| c == b'/').next().unwrap_or(path);
    match name.iter().rposition(|&c| c == b'.') {
        Some(i) if i > 0 => !DATA.contains(&name[i + 1..].to_ascii_lowercase().as_slice()),
        _ => true,
    }
}

/// The hook's log (share/missing.sh): epoch, the shell's pid, its parent's pid and name, the
/// program, its arguments, the shell's command line; a malformed line is skipped.
pub fn from_hook(data: &[u8]) -> Vec<Try> {
    data.split(|&c| c == b'\n')
        .filter_map(|l| {
            let f: Vec<&[u8]> = l.split(|&c| c == b'\t').collect();
            if f.len() != 7 || f[4].is_empty() || !f[..3].iter().all(|n| crate::shell::is_num(n)) {
                return None;
            }
            let pid = std::str::from_utf8(f[2]).ok()?.parse().ok()?;
            Some(Try {
                program: f[4].to_vec(),
                process: f[3].to_vec(),
                pid: Some(pid),
                command: f[6].to_vec(),
                from: b"hook".to_vec(),
            })
        })
        .collect()
}

/// The shapes a missing program takes in a log line: (pattern, the program's group, who tried: a
/// group number, or 0 for the fixed name).
fn shapes() -> Vec<(Re, usize, usize, &'static str, Shape)> {
    let p = |re: &str, prog, who, name, shape| (Re::new(re).expect(re), prog, who, name, shape);
    vec![
        // bash, sh (bash), as a script or -c: `NAME: line N: X: command not found`
        p(
            r"(^|[ :])([^ :]+): line [0-9]+: ([^ ]+): command not found$",
            3,
            2,
            "",
            Shape::Shell,
        ),
        // dash, busybox's sh: `sh: 1: X: not found`
        p(
            r"(^|[ :])([^ :]+): [0-9]+: ([^ ]+): not found$",
            3,
            2,
            "",
            Shape::Shell,
        ),
        // an interactive bash: `bash: X: command not found`
        p(
            r"(^|[ :])(bash|sh): ([^ :]+): command not found$",
            3,
            2,
            "",
            Shape::Shell,
        ),
        // bash, sh (bash), a program by its path: `NAME: line N: /X/Y: No such file or directory`,
        // and the interactive form `bash: /X/Y: No such file or directory` (finding 832)
        p(
            r"(^|[ :])([^ :]+): line [0-9]+: ([^ :]*/[^ :]*): No such file or directory$",
            3,
            2,
            "",
            Shape::Path,
        ),
        p(
            r"(^|[ :])(bash|sh): ([^ :]*/[^ :]*): No such file or directory$",
            3,
            2,
            "",
            Shape::Path,
        ),
        p(
            r"zsh: command not found: ([^ ]+)$",
            1,
            0,
            "zsh",
            Shape::Shell,
        ),
        p(
            r"fish: Unknown command: ([^ ]+)$",
            1,
            0,
            "fish",
            Shape::Shell,
        ),
        // Quickshell's Process (QProcess::FailedToStart)
        p(
            r#"Process failed to start, likely because the binary could not be found\. Command: QList\("([^"]+)""#,
            1,
            0,
            "quickshell",
            Shape::Other,
        ),
        // GLib's g_spawn (GTK apps, gio launch), its quotes curly or plain
        p(
            "Failed to execute child process (\"|\u{201c})([^\"\u{201d}]+)(\"|\u{201d}) \\(No such file or directory\\)",
            2,
            0,
            "glib",
            Shape::Other,
        ),
        // Node's child_process
        p(r"Error: spawn ([^ ]+) ENOENT", 1, 0, "node", Shape::Other),
        // Go's os/exec
        p(
            r#"exec: "([^"]+)": executable file not found in \$PATH"#,
            1,
            0,
            "go",
            Shape::Other,
        ),
    ]
}

/// Python's subprocess: `FileNotFoundError: [Errno 2] No such file or directory: 'X'` counts only
/// right after its traceback's `_execute_child` (open() fails with the same words for any file).
fn python(re: &Re, lines: &[&[u8]], i: usize) -> Option<Vec<u8>> {
    let prog = re.group(lines[i], 1)?;
    let near = lines[i.saturating_sub(3)..i]
        .iter()
        .any(|l| l.windows(14).any(|w| w == b"_execute_child"));
    near.then_some(prog)
}

/// The tries log FROM's text shows, each with its shape.
fn scan_shaped(data: &[u8], from: &[u8]) -> Vec<(Try, Shape)> {
    let lines: Vec<&[u8]> = data.split(|&c| c == b'\n').collect();
    let all = shapes();
    let py = Re::new(r"FileNotFoundError: \[Errno 2\] No such file or directory: '([^']+)'$")
        .expect("python's shape");
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let l = l.strip_suffix(b"\r").unwrap_or(l);
        let t = |program: Vec<u8>, process: Vec<u8>| Try {
            program,
            process,
            pid: None,
            command: Vec::new(),
            from: from.to_vec(),
        };
        if let Some(p) = python(&py, &lines, i) {
            out.push((t(p, b"python".to_vec()), Shape::Other));
            continue;
        }
        for (re, prog, who, name, shape) in &all {
            let Some(p) = re.group(l, *prog) else {
                continue;
            };
            if *shape == Shape::Path && !may_be_program(&p) {
                break;
            }
            let w = if *who == 0 {
                name.as_bytes().to_vec()
            } else {
                re.group(l, *who).unwrap_or_default()
            };
            let w = w.rsplit(|&c| c == b'/').next().unwrap_or(&w).to_vec();
            out.push((t(p, w), *shape));
            break;
        }
    }
    out
}

/// The tries log FROM's text shows (the hook's own aside).
#[cfg(test)]
pub fn scan(data: &[u8], from: &[u8]) -> Vec<Try> {
    scan_shaped(data, from)
        .into_iter()
        .map(|(t, _)| t)
        .collect()
}

/// A log to scan: its label (`shell`, `run 984`), the command that writes it when known (a run -d
/// job's), its text.
pub struct Scanned {
    pub from: Vec<u8>,
    pub command: Vec<u8>,
    pub text: Vec<u8>,
}

/// Every try: the hook's, then each log's, a shell's line dropped for a program the hook saw (the
/// same try: the hook prints bash's own message too).
pub fn gather(hook: &[u8], logs: &[Scanned]) -> Vec<Try> {
    let mut all = from_hook(hook);
    let hooked: BTreeSet<Vec<u8>> = all.iter().map(|t| t.program.clone()).collect();
    for l in logs {
        all.extend(
            scan_shaped(&l.text, &l.from)
                .into_iter()
                .filter(|(t, s)| !(*s == Shape::Shell && hooked.contains(&t.program)))
                .map(|(mut t, _)| {
                    t.command.clone_from(&l.command);
                    t
                }),
        );
    }
    all
}

/// One caller of a program, and how many times it tried.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    pub process: Vec<u8>,
    pub pid: Option<u32>,
    pub command: Vec<u8>,
    pub from: Vec<u8>,
    pub count: usize,
}

/// A missing program, its tries counted, its callers the most frequent first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    pub program: Vec<u8>,
    pub count: usize,
    pub callers: Vec<Caller>,
}

/// TRIES grouped by program, the most tried first (then by name).
pub fn group(tries: &[Try]) -> Vec<Missing> {
    let mut out: Vec<Missing> = Vec::new();
    for t in tries {
        let i = match out.iter().position(|m| m.program == t.program) {
            Some(i) => i,
            None => {
                out.push(Missing {
                    program: t.program.clone(),
                    count: 0,
                    callers: Vec::new(),
                });
                out.len() - 1
            }
        };
        let m = &mut out[i];
        m.count += 1;
        match m.callers.iter_mut().find(|c| {
            c.process == t.process && c.pid == t.pid && c.command == t.command && c.from == t.from
        }) {
            Some(c) => c.count += 1,
            None => m.callers.push(Caller {
                process: t.process.clone(),
                pid: t.pid,
                command: t.command.clone(),
                from: t.from.clone(),
                count: 1,
            }),
        }
    }
    for m in &mut out {
        m.callers.sort_by_key(|a| std::cmp::Reverse(a.count));
    }
    out.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.program.cmp(&b.program))
    });
    out
}

/// A caller as text: `quickshell, pid 41: sh -c xmllint ...` or `bash, in the shell log`.
fn who(c: &Caller) -> Vec<u8> {
    let p = crate::term::plain_cap;
    let mut w = p(&c.process, 60);
    if let Some(pid) = c.pid {
        w.extend_from_slice(format!(", pid {pid}").as_bytes());
    }
    if c.from != b"hook" {
        w.extend_from_slice(b", in the ");
        w.extend_from_slice(&p(&c.from, 60));
        w.extend_from_slice(b" log");
    }
    if !c.command.is_empty() {
        w.extend_from_slice(b": ");
        w.extend_from_slice(&p(&c.command, 120));
    }
    w
}

/// MISSING as `log missing` prints it: a line a program, `  12x  xmllint  (who)`; --json: one
/// object a line.
pub fn show(missing: &[Missing], json: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if json {
        let s = |v: &[u8]| String::from_utf8_lossy(v).into_owned();
        for m in missing {
            let callers: Vec<serde_json::Value> = m
                .callers
                .iter()
                .map(|c| {
                    serde_json::json!({
                        "process": s(&c.process),
                        "pid": c.pid,
                        "command": s(&c.command),
                        "from": s(&c.from),
                        "count": c.count,
                    })
                })
                .collect();
            let v =
                serde_json::json!({"program": s(&m.program), "count": m.count, "callers": callers});
            out.extend_from_slice(v.to_string().as_bytes());
            out.push(b'\n');
        }
        return out;
    }
    let names: Vec<Vec<u8>> = missing
        .iter()
        .map(|m| crate::term::plain_cap(&m.program, 60))
        .collect();
    let width = names
        .iter()
        .map(|n| String::from_utf8_lossy(n).chars().count())
        .max()
        .unwrap_or(0)
        .min(24);
    for (m, n) in missing.iter().zip(&names) {
        let pad = width.saturating_sub(String::from_utf8_lossy(n).chars().count());
        let mut l = format!("{:>5}x  ", m.count).into_bytes();
        l.extend_from_slice(n);
        l.extend(std::iter::repeat_n(b' ', pad));
        l.extend_from_slice(b"  (");
        if let Some(c) = m.callers.first() {
            l.extend_from_slice(&who(c));
        }
        if m.callers.len() > 1 {
            l.extend_from_slice(format!("; {} more callers", m.callers.len() - 1).as_bytes());
        }
        l.extend_from_slice(b")\n");
        out.extend_from_slice(&l);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progs(t: &[Try]) -> Vec<(String, String)> {
        t.iter()
            .map(|t| {
                (
                    String::from_utf8_lossy(&t.program).into_owned(),
                    String::from_utf8_lossy(&t.process).into_owned(),
                )
            })
            .collect()
    }

    // The shapes, as the spike's box logged them (finding 797), and lines that only look like them.
    #[test]
    fn scans_the_shapes() {
        let log = "bash: line 1: nosuch_a: command not found\n\
sh: line 1: nosuch_b: command not found\n\
/usr/bin/sh: line 2: nosuch_c: command not found\n\
/home/u/s.sh: line 4: nosuch_d: command not found\n\
bash: nosuch_e: command not found\n\
sh: 1: nosuch_f: not found\n\
fish: Unknown command: nosuch_g\n\
zsh: command not found: nosuch_h\n\
  WARN: Process failed to start, likely because the binary could not be found. Command: QList(\"nosuch_i\", \"--arg\")\n\
Failed to execute child process \u{201c}nosuch_j\u{201d} (No such file or directory)\n\
Error: spawn nosuch_k ENOENT\n\
exec: \"nosuch_l\": executable file not found in $PATH\n\
  File \"/usr/lib/python3.14/subprocess.py\", line 1990, in _execute_child\n\
    raise child_exception_type(errno_num, err_msg, err_filename)\n\
FileNotFoundError: [Errno 2] No such file or directory: 'nosuch_m'\n\
2026-12-04 10:00:00 app[42]: bash: line 3: nosuch_n: command not found\n\
sh: line 1: /home/sbx/.config/foo/nosuch_o.sh: No such file or directory\n\
/home/u/run.sh: line 7: ./nosuch_p: No such file or directory\n\
bash: /opt/x/nosuch_q: No such file or directory\n\
FileNotFoundError: [Errno 2] No such file or directory: 'config.json'\n\
error: the file x: not found\n\
grep: nosuch: No such file or directory\n\
grep: /x/nosuch: No such file or directory\n\
cat: /x/nosuch: No such file or directory\n\
bash: line 1: cd: /x/nosuch: No such file or directory\n\
bash: line 1: nosuch_dir: No such file or directory\n\
bash: line 2: /gone/dir/out.log: No such file or directory\n\
sh: line 1: /gone/state.JSON: No such file or directory\n\
bash: line 1: /x/y: Permission denied\n";
        assert_eq!(
            progs(&scan(log.as_bytes(), b"shell")),
            [
                ("nosuch_a", "bash"),
                ("nosuch_b", "sh"),
                ("nosuch_c", "sh"),
                ("nosuch_d", "s.sh"),
                ("nosuch_e", "bash"),
                ("nosuch_f", "sh"),
                ("nosuch_g", "fish"),
                ("nosuch_h", "zsh"),
                ("nosuch_i", "quickshell"),
                ("nosuch_j", "glib"),
                ("nosuch_k", "node"),
                ("nosuch_l", "go"),
                ("nosuch_m", "python"),
                ("nosuch_n", "bash"),
                ("/home/sbx/.config/foo/nosuch_o.sh", "sh"),
                ("./nosuch_p", "run.sh"),
                ("/opt/x/nosuch_q", "bash"),
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
        );
    }

    #[test]
    fn hook_lines() {
        let h =
            b"1796412944\t10228\t10205\tquickshell\tnosuch_x\t--a\t/usr/bin/sh -c nosuch_x --a\n\
bad line\n\
1796412944\tx\t10205\tq\tp\t\tc\n\
1796412945\t10230\t10205\tquickshell\tnosuch_x\t\tsh -c nosuch_x\n";
        let t = from_hook(h);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].pid, Some(10205));
        assert_eq!(t[0].command, b"/usr/bin/sh -c nosuch_x --a");
        assert_eq!(t[0].from, b"hook");
    }

    // A shell's line the hook wrote itself is not counted twice; a program the hook never saw (a
    // shell whose environment was cleared) is.
    #[test]
    fn gathered_once() {
        let h = b"1\t2\t3\tquickshell\tnosuch_x\t\tsh -c nosuch_x\n";
        let logs = vec![Scanned {
            from: b"shell".to_vec(),
            command: Vec::new(),
            text: b"sh: line 1: nosuch_x: command not found\nsh: line 1: nosuch_y: command not found\n  WARN: Process failed to start, likely because the binary could not be found. Command: QList(\"nosuch_x\")\n".to_vec(),
        }];
        let m = group(&gather(h, &logs));
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].program.as_slice(), m[0].count), (&b"nosuch_x"[..], 2));
        assert_eq!(m[0].callers.len(), 2);
        assert_eq!((m[1].program.as_slice(), m[1].count), (&b"nosuch_y"[..], 1));
        let text = String::from_utf8(show(&m, false)).unwrap();
        assert_eq!(
            text,
            "    2x  nosuch_x  (quickshell, pid 3: sh -c nosuch_x; 1 more callers)\n    1x  nosuch_y  (sh, in the shell log)\n"
        );
        let j: serde_json::Value = serde_json::from_str(
            String::from_utf8(show(&m, true))
                .unwrap()
                .lines()
                .next()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(j["program"], "nosuch_x");
        assert_eq!(j["callers"][0]["pid"], 3);
        assert_eq!(j["callers"][1]["from"], "shell");
    }

    // S7: a box's words reach the terminal plain.
    #[test]
    fn plain_text() {
        let h = b"1\t2\t3\tq\x1b]0;x\x07\tnosuch\x1b[2J\t\tc\n";
        let text = show(&group(&from_hook(h)), false);
        assert!(!text.contains(&0x1b), "{}", String::from_utf8_lossy(&text));
    }
}
