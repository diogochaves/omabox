//! A desk shell's systemd user unit, read for what it runs (#571, finding 897). A desk box has no
//! user manager, so a shell found by its unit link (`systemctl --user enable waybar`) is started by
//! the box's slot: with the unit's own `ExecStart`, its arguments kept (`waybar -c PATH`), not the
//! profile's bare `start`.
//!
//! The unit file is looked for as systemd's user manager looks: the user's config folder, /etc, the
//! user's data folder, /usr/local/lib and /usr/lib (each `systemd/user/NAME`, a link followed), then
//! where the .wants link itself leads; its drop-ins (`NAME.d/*.conf` in the same folders, a name in
//! an earlier folder over the same name in a later one, read in name order) after it. `ExecStart=`
//! with no value empties the list, as in systemd. The command's words are read as systemd reads them
//! (quotes, backslash escapes, a line ending in `\` continued), the prefixes `-`, `:`, `+`, `!` and
//! `!!` dropped (they change nothing in a box), and the specifiers a desk box can answer expanded:
//! `%%`, `%h`, `%u`, `%U`, `%n`, `%N`, `%p`, `%E`, `%S`, `%C`, `%L`, `%T`, `%V` (the folders as the box
//! sees them: its HOME is yours). Anything else (another specifier, `$VAR`, the `@` prefix, a second
//! ExecStart, a control character) is refused, with why: the caller then starts the profile's
//! `start` and says so.

use crate::cat;
use crate::shell;

/// What a unit says it runs.
#[derive(Debug, PartialEq, Eq)]
pub enum Start {
    /// The command, for `sh -c`, each word quoted when it needs it.
    Cmd(Vec<u8>),
    /// No unit file found (a link left dangling: the program's package is not here), or it has no
    /// ExecStart.
    None,
    /// One omabox does not run as written: why.
    Refused(String),
}

/// The folders a user unit is looked for in, in systemd's order (the ones a desk box's user has):
/// CONFIG (the XDG config home), /etc, DATA (the XDG data home), /usr/local/lib, /usr/lib.
/// (The unit tests leave out the system's folders, and a link into them: the host's own units,
/// dms.service say, are not theirs.)
fn dirs(config: &[u8], data: &[u8]) -> Vec<Vec<u8>> {
    let mut d = vec![cat!(config, "/systemd/user")];
    if SYSTEM {
        d.push(b"/etc/systemd/user".to_vec());
    }
    d.push(cat!(data, "/systemd/user"));
    if SYSTEM {
        d.push(b"/usr/local/lib/systemd/user".to_vec());
        d.push(b"/usr/lib/systemd/user".to_vec());
    }
    d
}

const SYSTEM: bool = !cfg!(test);

fn is_file(p: &[u8]) -> bool {
    if !SYSTEM
        && std::fs::canonicalize(shell::path(p))
            .is_ok_and(|t| t.starts_with("/usr") || t.starts_with("/etc"))
    {
        return false;
    }
    std::fs::metadata(shell::path(p)).is_ok_and(|m| m.is_file())
}

/// exec_start NAME LINK CONFIG DATA HOME: what the user unit NAME runs (its .wants link LINK, the
/// last place its file is looked for), CONFIG and DATA the XDG folders it is looked for under and
/// HOME the box's (the specifiers' folders).
pub fn exec_start(name: &[u8], link: &[u8], config: &[u8], data: &[u8], home: &[u8]) -> Start {
    let ds = dirs(config, data);
    let main = ds
        .iter()
        .map(|d| cat!(d, "/", name))
        .chain(std::iter::once(link.to_vec()))
        .find(|f| is_file(f));
    let Some(main) = main else {
        return Start::None;
    };
    // (its drop-ins: by file name, an earlier folder's over a later one's, read in name order)
    let mut drops: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    for d in &ds {
        let dd = cat!(d, "/", name, ".d");
        let Ok(rd) = std::fs::read_dir(shell::path(&dd)) else {
            continue;
        };
        for e in rd.filter_map(|e| e.ok()) {
            let n = shell::bytes(std::path::Path::new(&e.file_name())).to_vec();
            if !n.ends_with(b".conf") || drops.iter().any(|(m, _)| *m == n) {
                continue;
            }
            let f = cat!(dd, "/", n);
            if is_file(&f) {
                drops.push((n, f));
            }
        }
    }
    drops.sort();
    let mut execs: Vec<Vec<u8>> = Vec::new();
    for f in std::iter::once(&main).chain(drops.iter().map(|(_, f)| f)) {
        let Ok(text) = std::fs::read(shell::path(f)) else {
            continue;
        };
        for v in exec_lines(&text) {
            if v.is_empty() {
                execs.clear();
            } else {
                execs.push(v);
            }
        }
    }
    match execs.as_slice() {
        [] => Start::None,
        [one] => command(one, name, home),
        _ => Start::Refused(format!(
            "it has {} ExecStart lines, and a desk box runs one",
            execs.len()
        )),
    }
}

/// The `ExecStart=` values of a unit file's [Service] section, in order (an empty one too: it
/// empties the list), a line ending in `\` joined to the next.
fn exec_lines(text: &[u8]) -> Vec<Vec<u8>> {
    let mut lines: Vec<Vec<u8>> = Vec::new();
    let mut cur: Option<Vec<u8>> = None;
    for raw in text.split(|&c| c == b'\n') {
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        let line = match cur.take() {
            Some(mut c) => {
                // (a comment line inside a continuation is skipped, as systemd does)
                let t = raw.trim_ascii_start();
                if t.starts_with(b"#") || t.starts_with(b";") {
                    cur = Some(c);
                    continue;
                }
                c.push(b' ');
                c.extend_from_slice(raw);
                c
            }
            None => raw.to_vec(),
        };
        if let Some(head) = line.strip_suffix(b"\\") {
            cur = Some(head.to_vec());
            continue;
        }
        lines.push(line);
    }
    lines.extend(cur);
    let mut out = Vec::new();
    let mut service = false;
    for l in &lines {
        let t = l.trim_ascii();
        if t.is_empty() || t[0] == b'#' || t[0] == b';' {
            continue;
        }
        if t[0] == b'[' {
            service = t == b"[Service]";
            continue;
        }
        if !service {
            continue;
        }
        let Some(eq) = t.iter().position(|&c| c == b'=') else {
            continue;
        };
        if t[..eq].trim_ascii() == b"ExecStart" {
            out.push(t[eq + 1..].trim_ascii().to_vec());
        }
    }
    out
}

/// The command an ExecStart value V of unit NAME runs, for sh, or why not.
fn command(v: &[u8], name: &[u8], home: &[u8]) -> Start {
    let lossy = |x: &[u8]| String::from_utf8_lossy(x).into_owned();
    let mut v = v;
    // (its prefixes: `-` (a failure ignored), `:` (no expansion), `+`, `!`, `!!` (privileges): none
    // changes what runs in a box; `@` makes the second word argv[0], which sh cannot)
    let mut expand = true;
    while let Some(&c) = v.first() {
        match c {
            b'-' | b'+' | b'!' => v = &v[1..],
            b':' => {
                expand = false;
                v = &v[1..];
            }
            b'@' => {
                return Start::Refused(
                    "its ExecStart has the @ prefix (argv[0] of its own)".into(),
                );
            }
            _ => break,
        }
    }
    let words = match words(v) {
        Ok(w) => w,
        Err(e) => return Start::Refused(e),
    };
    if words.is_empty() {
        return Start::None;
    }
    if words.iter().any(|w| w == b";") {
        return Start::Refused("its ExecStart runs more than one command (`;`)".into());
    }
    let stem = stem(name);
    let mut out: Vec<Vec<u8>> = Vec::new();
    for w in &words {
        if w.iter().any(|&c| c < 0x20 || c == 0x7f) {
            return Start::Refused("its ExecStart has a control character".into());
        }
        if !expand {
            out.push(w.clone());
            continue;
        }
        if w.contains(&b'$') {
            return Start::Refused(format!(
                "its ExecStart uses an environment variable ({}), which a desk box does not set from the unit",
                lossy(w)
            ));
        }
        let mut e = Vec::new();
        let mut i = 0;
        while i < w.len() {
            if w[i] != b'%' {
                e.push(w[i]);
                i += 1;
                continue;
            }
            let Some(&s) = w.get(i + 1) else {
                return Start::Refused("its ExecStart ends in a lone %".into());
            };
            let r: Vec<u8> = match s {
                b'%' => b"%".to_vec(),
                b'h' => home.to_vec(),
                b'E' => cat!(home, "/.config"),
                b'S' => cat!(home, "/.local/state"),
                b'C' => cat!(home, "/.cache"),
                b'L' => cat!(home, "/.local/state/log"),
                b'T' => b"/tmp".to_vec(),
                b'V' => b"/var/tmp".to_vec(),
                b'n' => name.to_vec(),
                b'N' => stem.to_vec(),
                b'p' => stem
                    .split(|&c| c == b'@')
                    .next()
                    .unwrap_or_default()
                    .to_vec(),
                b'U' => unsafe { libc::getuid() }.to_string().into_bytes(),
                b'u' => match shell::env("USER").filter(|u| !u.is_empty()) {
                    Some(u) => u,
                    None => {
                        return Start::Refused("its ExecStart uses %u and USER is not set".into());
                    }
                },
                _ => {
                    return Start::Refused(format!(
                        "its ExecStart uses %{}, which omabox does not expand",
                        s as char
                    ));
                }
            };
            e.extend(r);
            i += 2;
        }
        out.push(e);
    }
    Start::Cmd(
        out.iter()
            .map(|w| sh_word(w))
            .collect::<Vec<_>>()
            .join(&b' '),
    )
}

/// The unit's name without its type suffix (`waybar.service` → `waybar`).
fn stem(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|&c| c == b'.') {
        Some(k) => &name[..k],
        None => name,
    }
}

/// A word for sh: as it is when it has only safe characters, else in single quotes.
fn sh_word(w: &[u8]) -> Vec<u8> {
    let safe = !w.is_empty()
        && w.iter()
            .all(|&c| c.is_ascii_alphanumeric() || b"%+,-./:=@_".contains(&c));
    if safe {
        return w.to_vec();
    }
    let mut o = b"'".to_vec();
    for &c in w {
        if c == b'\'' {
            o.extend_from_slice(b"'\\''");
        } else {
            o.push(c);
        }
    }
    o.push(b'\'');
    o
}

/// The words of an ExecStart value as systemd splits them: on whitespace, '...' and "..." quoting
/// (a quote opens only at a word's start), backslash escapes (C's, outside and inside quotes).
fn words(v: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let mut out = Vec::new();
    let mut i = 0;
    let n = v.len();
    let esc = |c: u8| -> Option<u8> {
        Some(match c {
            b'a' => 0x07,
            b'b' => 0x08,
            b'f' => 0x0c,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'v' => 0x0b,
            b'\\' | b'"' | b'\'' | b' ' => c,
            b's' => b' ',
            _ => return None,
        })
    };
    while i < n {
        if v[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let mut w = Vec::new();
        if v[i] == b'"' || v[i] == b'\'' {
            let q = v[i];
            i += 1;
            loop {
                let Some(&c) = v.get(i) else {
                    return Err("its ExecStart has an unclosed quote".into());
                };
                i += 1;
                if c == q {
                    break;
                }
                if c == b'\\' {
                    let Some(&d) = v.get(i) else {
                        return Err("its ExecStart ends in a backslash".into());
                    };
                    i += 1;
                    w.push(esc(d).ok_or_else(|| {
                        format!(
                            "its ExecStart has an escape omabox does not read (\\{})",
                            d as char
                        )
                    })?);
                } else {
                    w.push(c);
                }
            }
            if v.get(i).is_some_and(|c| !c.is_ascii_whitespace()) {
                return Err("its ExecStart has a quote followed by more of the word".into());
            }
        } else {
            while let Some(&c) = v.get(i) {
                if c.is_ascii_whitespace() {
                    break;
                }
                i += 1;
                if c == b'\\' {
                    let Some(&d) = v.get(i) else {
                        return Err("its ExecStart ends in a backslash".into());
                    };
                    i += 1;
                    w.push(esc(d).ok_or_else(|| {
                        format!(
                            "its ExecStart has an escape omabox does not read (\\{})",
                            d as char
                        )
                    })?);
                } else {
                    w.push(c);
                }
            }
        }
        out.push(w);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(v: &str) -> Start {
        command(v.as_bytes(), b"waybar.service", b"/home/u")
    }
    fn ok(s: &str) -> Start {
        Start::Cmd(s.as_bytes().to_vec())
    }

    #[test]
    fn reads_exec_start() {
        assert_eq!(cmd("/usr/bin/waybar"), ok("/usr/bin/waybar"));
        assert_eq!(
            cmd("waybar -c %h/.config/waybar/other.jsonc"),
            ok("waybar -c /home/u/.config/waybar/other.jsonc")
        );
        assert_eq!(
            cmd("-/usr/bin/waybar -l debug"),
            ok("/usr/bin/waybar -l debug")
        );
        assert_eq!(
            cmd("waybar -s \"%E/my bar/s.css\""),
            ok("waybar -s '/home/u/.config/my bar/s.css'")
        );
        assert_eq!(
            cmd("x '%%n' %n %N %p"),
            ok("x %n waybar.service waybar waybar")
        );
        assert_eq!(cmd("x it\\'s"), ok("x 'it'\\''s'"));
        assert_eq!(cmd(":x %h $HOME"), ok("x %h '$HOME'"));
        assert_eq!(
            cmd("x %S %C %L %T %V"),
            ok("x /home/u/.local/state /home/u/.cache /home/u/.local/state/log /tmp /var/tmp")
        );
        let refused = |v: &str| matches!(cmd(v), Start::Refused(_));
        for bad in [
            "x %H",
            "x %t/sock",
            "x $FOO",
            "x ${FOO}",
            "@/usr/bin/x y",
            "x ; y",
            "x 'open",
            "x \\n",
            "x %",
        ] {
            assert!(refused(bad), "{bad}");
        }
        assert_eq!(cmd(""), Start::None);
    }

    #[test]
    fn exec_lines_by_section() {
        let t = b"[Unit]\nExecStart=no\n[Service]\n# ExecStart=comment\nExecStart=/a \\\n  -c x\nExecStart=\nExecStart = b\n[Install]\nExecStart=no\n";
        assert_eq!(
            exec_lines(t),
            vec![b"/a    -c x".to_vec(), b"".to_vec(), b"b".to_vec()]
        );
    }

    /// The unit file and its drop-ins, as the user manager reads them: the config folder's file
    /// over /usr's, a drop-in's empty ExecStart= then its own, the .wants link's target last.
    #[test]
    fn unit_and_drop_ins() {
        let d = std::env::temp_dir().join(format!("omabox-sdunit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let cfg = d.join("config");
        let data = d.join("data");
        let elsewhere = d.join("elsewhere");
        std::fs::create_dir_all(cfg.join("systemd/user/waybar.service.d")).unwrap();
        std::fs::create_dir_all(data.join("systemd/user/waybar.service.d")).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        let b = |p: &std::path::Path| shell::bytes(p).to_vec();
        let run = |link: &std::path::Path| {
            exec_start(b"waybar.service", &b(link), &b(&cfg), &b(&data), b"/home/u")
        };
        let link = elsewhere.join("waybar.service");
        assert_eq!(run(&link), Start::None, "no file anywhere: none");
        std::fs::write(&link, "[Service]\nExecStart=/opt/waybar -l info\n").unwrap();
        assert_eq!(
            run(&link),
            ok("/opt/waybar -l info"),
            "the link's target, last"
        );
        std::fs::write(
            cfg.join("systemd/user/waybar.service"),
            "[Service]\nExecStart=/usr/bin/waybar\n",
        )
        .unwrap();
        assert_eq!(
            run(&link),
            ok("/usr/bin/waybar"),
            "the config folder's first"
        );
        std::fs::write(
            data.join("systemd/user/waybar.service.d/10-c.conf"),
            "[Service]\nExecStart=\nExecStart=waybar -c %h/data.jsonc\n",
        )
        .unwrap();
        assert_eq!(
            run(&link),
            ok("waybar -c /home/u/data.jsonc"),
            "a drop-in resets it"
        );
        std::fs::write(
            cfg.join("systemd/user/waybar.service.d/10-c.conf"),
            "[Service]\nExecStart=\nExecStart=waybar -c %h/cfg.jsonc\n",
        )
        .unwrap();
        assert_eq!(
            run(&link),
            ok("waybar -c /home/u/cfg.jsonc"),
            "the same name: the config folder's"
        );
        std::fs::write(
            cfg.join("systemd/user/waybar.service.d/20-more.conf"),
            "[Service]\nExecStart=waybar -s x\n",
        )
        .unwrap();
        assert!(
            matches!(run(&link), Start::Refused(_)),
            "two ExecStart: refused"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
