//! The desk shells omabox knows (#321): a desk box runs the user's own shell (DMS, Noctalia,
//! Caelestia, Waybar, a Quickshell config) in its slot, found by a profile each in
//! share/desk-shells/<name>. A profile is `key value` lines (`#` starts a comment line):
//!
//! - `start CMD`: what starts it when nothing in the user's config does (a systemd unit's shell,
//!   when its unit's ExecStart cannot be read or run as written: sdunit, #571);
//!   it is a `match` too. Once.
//! - `match CMD`: the words a command that starts it begins with, once env, exec, setsid and the
//!   like are taken off (step 4's normaliser). `{name}` stands for one word (a Quickshell config's).
//! - `unit NAME`: its systemd user unit, linked under the session targets' .wants/. Once.
//! - `config PATH`, `state PATH`, `cache PATH`: HOME-relative folders a desk box copies (step 2).
//! - `layer NS`: the layer namespace that shows it is up: once the slot's shell drew a layer, up
//!   waits 3 s at most for one of these, then names the ones it drew (ready's profile_layer, #559).
//! - `idle FILE KEY VALUE`: how its own idle timeouts are turned off in the copied FILE (step 5):
//!   JSON, or TOML when FILE's name ends in .toml.
//! - `lock FILE KEY VALUE`: how its own lock screen is turned off, as `idle` (#553: a lock whose PAM
//!   cannot unlock in a box); FILE is made when the copy has its folder but not it (a settings file
//!   it reads last).
//! - `qt yes`: it is a Quickshell (Qt Quick) program, or starts one, by the words of its start and
//!   match lines: the shell slot (share/shell.sh) preloads omabox's text reader into a command with
//!   one of those programs, as into `qs` and `quickshell` (#569, finding 892). Once.
//! - `checked TEXT`: the versions of it the profile was checked on (`5.6.0`, `4.7.8 to 4.7.8`), or
//!   `unverified`; said when a desk box takes it, so a shell that changed under its name is noticed
//!   (#553, F13). Once.
//! - `images FILE [KEY...]`: where it keeps the wallpaper it shows, so a desk box copies that
//!   picture in (finding 710): FILE (HOME-relative, one the copy brought) is JSON and each dotted
//!   KEY's value (a string, or the strings in it) names a picture or a folder of them; no KEY, FILE's
//!   first line is the path. FILE is TOML when its name ends in .toml. Nothing else a copied file names comes in.
//!
//! Step 0 has the profiles and their parser; steps 2 (what to copy), 4 (the slot) and 5 (idle) use
//! them; a plain box's `--shell` that one knows (recognize) gets its folders and edits too (#559).
//! OMABOX_DESK_SHELL_DIR, test-only and never a jailed caller's, reads another folder, which `up`
//! mounts over the box's own share/desk-shells (its slot, autostart and shell.sh read the same).

use crate::cat;
use crate::cmd::up::Up;
use crate::exit::{Ctx, Res};
use crate::jail::in_jail;
use crate::shell;

/// One desk shell, as its profile says it (the module's comment has the keys).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: Vec<u8>,
    pub start: Vec<u8>,
    pub matches: Vec<Vec<u8>>,
    pub unit: Vec<u8>,
    pub config: Vec<Vec<u8>>,
    pub state: Vec<Vec<u8>>,
    pub cache: Vec<Vec<u8>>,
    pub layer: Vec<Vec<u8>>,
    pub idle: Vec<Vec<u8>>,
    pub lock: Vec<Vec<u8>>,
    pub images: Vec<Vec<u8>>,
    pub checked: Vec<u8>,
    pub qt: bool,
}

/// A profile's name: a file name of lowercase letters, digits and `-`, not starting with `-`.
fn name_ok(n: &[u8]) -> bool {
    !n.is_empty()
        && n[0] != b'-'
        && n.iter()
            .all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// A HOME-relative folder: not absolute, no empty, `.` or `..` part.
fn rel_ok(p: &[u8]) -> bool {
    !p.is_empty()
        && p[0] != b'/'
        && p.split(|&c| c == b'/')
            .all(|w| !w.is_empty() && w != b"." && w != b"..")
}

/// parse NAME TEXT: the profile NAME's file read, or why not ("line N: ...").
pub fn parse(name: &[u8], text: &[u8]) -> Result<Profile, String> {
    let lossy = |v: &[u8]| String::from_utf8_lossy(v).into_owned();
    if !name_ok(name) {
        return Err(format!("not a profile's name: {}", lossy(name)));
    }
    let mut p = Profile {
        name: name.to_vec(),
        ..Profile::default()
    };
    for (i, raw) in text.split(|&c| c == b'\n').enumerate() {
        let line = raw.trim_ascii();
        if line.is_empty() || line[0] == b'#' {
            continue;
        }
        let n = i + 1;
        let (key, val) = match line.iter().position(|c| c.is_ascii_whitespace()) {
            Some(k) => (&line[..k], line[k..].trim_ascii()),
            None => (line, &b""[..]),
        };
        if val.is_empty() {
            return Err(format!("line {n}: {} has no value", lossy(key)));
        }
        let v = val.to_vec();
        let once = |slot: &mut Vec<u8>| {
            if slot.is_empty() {
                *slot = v.clone();
                Ok(())
            } else {
                Err(format!("line {n}: a second {}", lossy(key)))
            }
        };
        match key {
            b"start" => once(&mut p.start)?,
            b"unit" => once(&mut p.unit)?,
            b"checked" => once(&mut p.checked)?,
            b"qt" => {
                if val != b"yes" {
                    return Err(format!(
                        "line {n}: qt is yes or not there, got {}",
                        lossy(val)
                    ));
                }
                if p.qt {
                    return Err(format!("line {n}: a second qt"));
                }
                p.qt = true;
            }
            b"match" => p.matches.push(v),
            b"layer" => p.layer.push(v),
            b"idle" => p.idle.push(v),
            b"lock" => p.lock.push(v),
            b"images" => {
                let file = val
                    .split(|c| c.is_ascii_whitespace())
                    .next()
                    .unwrap_or_default();
                if !rel_ok(file) {
                    return Err(format!(
                        "line {n}: images must name a file in HOME, got {}",
                        lossy(file)
                    ));
                }
                p.images.push(v);
            }
            b"config" | b"state" | b"cache" => {
                if !rel_ok(val) {
                    return Err(format!(
                        "line {n}: {} must be a folder in HOME, got {}",
                        lossy(key),
                        lossy(val)
                    ));
                }
                match key {
                    b"config" => p.config.push(v),
                    b"state" => p.state.push(v),
                    _ => p.cache.push(v),
                }
            }
            _ => return Err(format!("line {n}: no key {}", lossy(key))),
        }
    }
    if p.start.is_empty() && p.matches.is_empty() && p.unit.is_empty() {
        return Err("no start, match or unit: nothing finds it".into());
    }
    Ok(p)
}

/// dir: the profiles' folder, share/desk-shells; OMABOX_DESK_SHELL_DIR, the suite's, never a jailed
/// caller's.
pub fn dir() -> Vec<u8> {
    match shell::env("OMABOX_DESK_SHELL_DIR") {
        Some(d) if !d.is_empty() && !in_jail() => d,
        _ => cat!(crate::paths::root(), "/share/desk-shells"),
    }
}

/// all DIR: every profile in DIR, by name; a file that is not one is an error (it ships with
/// omabox, so a broken one is omabox's bug, never skipped unseen).
pub fn all(dir: &[u8]) -> Result<Vec<Profile>, String> {
    let lossy = |v: &[u8]| String::from_utf8_lossy(v).into_owned();
    let rd = std::fs::read_dir(shell::path(dir)).map_err(|e| format!("{}: {e}", lossy(dir)))?;
    let mut names: Vec<Vec<u8>> = rd
        .filter_map(|e| e.ok())
        .map(|e| shell::bytes(std::path::Path::new(&e.file_name())).to_vec())
        .filter(|n| !n.starts_with(b"."))
        .collect();
    names.sort();
    names
        .iter()
        .map(|n| {
            let f = cat!(dir, "/", n);
            let text = std::fs::read(shell::path(&f)).map_err(|e| format!("{}: {e}", lossy(&f)))?;
            parse(n, &text).map_err(|e| format!("{}: {e}", lossy(&f)))
        })
        .collect()
}

/// parts CMD: the shell command CMD split into its parts (on `&&`, `||`, `;`, `|`, `&`, newlines and
/// parentheses), each its words with quotes taken off as sh takes them. share/cmdline.lua's
/// M.parts, the box's reader (its autostart policy's and its shell slot's): the two read a command
/// the same way, as test/desk/cmdline-cases.tsv says (finding 874).
pub fn parts(s: &[u8]) -> Vec<Vec<Vec<u8>>> {
    let (mut parts, mut words, mut w, mut have) = (Vec::new(), Vec::new(), Vec::new(), false);
    let n = s.len();
    let mut i = 0;
    let word = |words: &mut Vec<Vec<u8>>, w: &mut Vec<u8>, have: &mut bool| {
        if *have {
            words.push(std::mem::take(w));
        }
        w.clear();
        *have = false;
    };
    while i < n {
        let c = s[i];
        match c {
            b'\'' => {
                let j = s[i + 1..]
                    .iter()
                    .position(|&d| d == b'\'')
                    .map_or(n, |k| i + 1 + k);
                w.extend_from_slice(&s[i + 1..j]);
                have = true;
                i = j + 1;
            }
            b'"' => {
                i += 1;
                while i < n && s[i] != b'"' {
                    if s[i] == b'\\' && i + 1 < n && matches!(s[i + 1], b'\\' | b'"' | b'$' | b'`')
                    {
                        i += 1;
                    }
                    w.push(s[i]);
                    i += 1;
                }
                have = true;
                i += 1;
            }
            b'\\' => {
                if i + 1 < n && s[i + 1] != b'\n' {
                    w.push(s[i + 1]);
                    have = true;
                }
                i += 2;
            }
            b';' | b'|' | b'&' | b'\n' | b'(' | b')' => {
                word(&mut words, &mut w, &mut have);
                if !words.is_empty() {
                    parts.push(std::mem::take(&mut words));
                }
                i += 1;
            }
            _ if c.is_ascii_whitespace() => {
                word(&mut words, &mut w, &mut have);
                i += 1;
            }
            _ => {
                w.push(c);
                have = true;
                i += 1;
            }
        }
    }
    word(&mut words, &mut w, &mut have);
    if !words.is_empty() {
        parts.push(words);
    }
    parts
}

fn base(w: &[u8]) -> &[u8] {
    w.rsplit(|&c| c == b'/').next().unwrap_or(w)
}

/// `A=B`: a variable's assignment, as sh reads one before a command.
fn assign(w: &[u8]) -> bool {
    match w.iter().position(|&c| c == b'=') {
        Some(k) if k > 0 => {
            (w[0].is_ascii_alphabetic() || w[0] == b'_')
                && w[..k]
                    .iter()
                    .all(|c| c.is_ascii_alphanumeric() || *c == b'_')
        }
        _ => false,
    }
}

/// The wrappers' options that take the next word as their value (share/cmdline.lua's M.VALUED,
/// the same lists: valued_as_cmdline_lua): `systemd-run --user -u bar waybar` runs waybar.
const VALUED_LAUNCHER: &[&[u8]] = &[b"-s", b"-t", b"-a", b"-u", b"-d", b"-p", b"-S"];
const VALUED_ENV: &[&[u8]] = &[b"-u", b"--unset", b"-C", b"--chdir"];
const VALUED_SYSTEMD_RUN: &[&[u8]] = &[
    b"-p",
    b"-u",
    b"-E",
    b"-H",
    b"-M",
    b"-C",
    b"--unit",
    b"--property",
    b"--setenv",
    b"--slice",
    b"--description",
    b"--uid",
    b"--gid",
    b"--nice",
    b"--working-directory",
    b"--host",
    b"--machine",
    b"--service-type",
    b"--capsule",
];

/// strip WORDS: what a part runs once what only starts it is taken off: `A=B` words, exec, env (its
/// options, -u NAME, A=B), setsid and nohup, `uwsm app` / uwsm-app / app2unit and systemd-run (to
/// their --, else past their options); `sh -c` / `bash -c` 'SCRIPT' (other options before the -c
/// too, as `bash -l -c`) is SCRIPT's parts, each stripped. share/cmdline.lua's M.strip.
pub fn strip(words: &[Vec<u8>]) -> Vec<Vec<Vec<u8>>> {
    let mut i = 0;
    // (a launcher's options (DASHDASH): up to its `--` when the words have one, as `uwsm app -s b --
    // CMD`. Else options up to the first word that is none, or past a `--`; one of VALUED takes its
    // value along; with ASSIGN, A=B words among them too, as env's.)
    let opts = |i: &mut usize, valued: &[&[u8]], assigns: bool, dashdash: bool| {
        if dashdash && let Some(k) = words[*i..].iter().position(|w| w == b"--") {
            *i += k + 1;
            return;
        }
        while let Some(o) = words
            .get(*i)
            .filter(|w| w.first() == Some(&b'-') || (assigns && assign(w)))
        {
            *i += 1;
            if o == b"--" {
                return;
            }
            if valued.contains(&o.as_slice()) && *i < words.len() {
                *i += 1;
            }
        }
    };
    while let Some(w) = words.get(i) {
        let b = base(w);
        if assign(w) || b == b"exec" || b == b"nohup" {
            i += 1;
        } else if b == b"setsid" {
            i += 1;
            opts(&mut i, &[], false, false);
        } else if b == b"env" {
            i += 1;
            opts(&mut i, VALUED_ENV, true, false);
        } else if b == b"uwsm" && words.get(i + 1).is_some_and(|w| w == b"app") {
            i += 2;
            opts(&mut i, VALUED_LAUNCHER, false, true);
        } else if b == b"uwsm-app" || b == b"app2unit" {
            i += 1;
            opts(&mut i, VALUED_LAUNCHER, false, true);
        } else if b == b"systemd-run" {
            i += 1;
            opts(&mut i, VALUED_SYSTEMD_RUN, false, true);
        } else if matches!(b, b"sh" | b"bash" | b"dash" | b"zsh") {
            let mut script = None;
            for (j, f) in words.iter().enumerate().skip(i + 1) {
                if f.len() > 1
                    && f[0] == b'-'
                    && f[1..].iter().all(|c| c.is_ascii_alphabetic())
                    && f.contains(&b'c')
                {
                    script = words.get(j + 1);
                    break;
                }
                if f.first() != Some(&b'-') {
                    break;
                }
            }
            let Some(script) = script else { break };
            return parts(script).iter().flat_map(|p| strip(p)).collect();
        } else {
            break;
        }
    }
    let rest = words.get(i..).unwrap_or_default();
    if rest.is_empty() {
        Vec::new()
    } else {
        vec![rest.to_vec()]
    }
}

/// A `{...}` word of a pattern: any one word.
fn wild(w: &[u8]) -> bool {
    w.len() >= 2 && w[0] == b'{' && w[w.len() - 1] == b'}'
}

/// The patterns of P (its start, then its matches) as words, each with whether it has a `{...}`.
fn patterns(p: &Profile) -> Vec<(Vec<&[u8]>, bool)> {
    (!p.start.is_empty())
        .then_some(&p.start)
        .into_iter()
        .chain(&p.matches)
        .map(|pat| {
            let pw: Vec<&[u8]> = pat
                .split(|c| c.is_ascii_whitespace())
                .filter(|w| !w.is_empty())
                .collect();
            let w = pw.iter().any(|x| wild(x));
            (pw, w)
        })
        .collect()
}

/// Whether ARGV begins with PAT (its program by its name, then its words in order): Some(the word
/// the first `{...}` stands for, if any).
fn fits(argv: &[Vec<u8>], pat: &[&[u8]]) -> Option<Option<Vec<u8>>> {
    let ok = argv.len() >= pat.len()
        && !pat.is_empty()
        && base(&argv[0]) == pat[0]
        && pat[1..]
            .iter()
            .zip(&argv[1..])
            .all(|(p, a)| wild(p) || p == a);
    ok.then(|| {
        pat.iter()
            .zip(argv)
            .skip(1)
            .find(|(p, _)| wild(p))
            .map(|(_, a)| a.clone())
    })
}

/// profile_for CMD PROFILES: the profile whose `start` or a `match` a part of CMD begins with, once
/// stripped (its program by its name, then its words in order, a `{...}` word any one word); a
/// pattern with no `{...}` before any with one, so a named Quickshell config's own profile wins
/// over the generic one. desk-shell.lua's M.profile_for, which takes what the box runs.
pub fn profile_for<'a>(cmd: &[u8], profiles: &'a [Profile]) -> Option<&'a Profile> {
    let runs: Vec<Vec<Vec<u8>>> = parts(cmd).iter().flat_map(|p| strip(p)).collect();
    for want_wild in [false, true] {
        for p in profiles {
            for (pw, w) in patterns(p) {
                if w == want_wild && runs.iter().any(|argv| fits(argv, &pw).is_some()) {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// hits CMD PROFILES: each shell CMD starts, a part at a time (read and stripped as profile_for
/// reads them), as its profile's index in PROFILES, the word its pattern's `{...}` stands for (a
/// Quickshell config's name) and the part's program (its first word, as written: what the box must
/// find, finding 701); for each part, a pattern with no `{...}` first. What a desk box's copy
/// (deskcopy) finds in the config the slot then takes from it.
pub fn hits(cmd: &[u8], profiles: &[Profile]) -> Vec<(usize, Option<Vec<u8>>, Vec<u8>)> {
    let mut out = Vec::new();
    for argv in parts(cmd).iter().flat_map(|p| strip(p)) {
        'one: for want_wild in [false, true] {
            for (i, p) in profiles.iter().enumerate() {
                for (pw, w) in patterns(p) {
                    if w != want_wild {
                        continue;
                    }
                    if let Some(name) = fits(&argv, &pw) {
                        out.push((i, name, argv[0].clone()));
                        break 'one;
                    }
                }
            }
        }
    }
    out
}

/// CMD with each `$NAME` and `${NAME}` that VAR knows put in its place (#627: `qs -c $qsConfig`), for
/// finding the shell in it; what runs is CMD as written. A value of letters, digits, `.`, `_` and `-`
/// alone: it names a config, and is read as one word. desk-shell.lua's M.expand, the box's.
pub fn expand(cmd: &[u8], var: &dyn Fn(&[u8]) -> Option<Vec<u8>>) -> Vec<u8> {
    let word = |c: &u8| c.is_ascii_alphanumeric() || *c == b'_';
    let mut out = Vec::with_capacity(cmd.len());
    let mut i = 0;
    while i < cmd.len() {
        let rest = &cmd[i..];
        let brace = rest.starts_with(b"${");
        let from = if brace { 2 } else { 1 };
        let n = rest.iter().skip(from).take_while(|c| word(c)).count();
        let end = from + n + usize::from(brace);
        let whole = rest[0] == b'$' && n > 0 && (!brace || rest.get(from + n) == Some(&b'}'));
        let val = whole
            .then(|| var(&rest[from..from + n]))
            .flatten()
            .filter(|v| !v.is_empty() && v.iter().all(|c| word(c) || matches!(c, b'.' | b'-')));
        match val {
            Some(v) => {
                out.extend(v);
                i += end;
            }
            None => {
                out.push(rest[0]);
                i += 1;
            }
        }
    }
    out
}

/// recognize CMD PROFILES: the profile of the shell `--shell CMD` runs (#559): the one a part of CMD
/// starts (profile_for's reading, with the word its `{...}` stands for), else the one whose program
/// (its `start`'s or a `match`'s first word) is a word of CMD, as share/shell.sh tells a Quickshell
/// program for the text reader (#569: quotes and operators dropped, the folder too), when no other
/// profile has that program (`qs` is several's: never told by the word alone). None: no profile's,
/// and the box does nothing a profile says.
pub fn recognize<'a>(
    cmd: &[u8],
    profiles: &'a [Profile],
) -> Option<(&'a Profile, Option<Vec<u8>>)> {
    if let Some((i, name, _)) = hits(cmd, profiles).into_iter().next() {
        return Some((&profiles[i], name));
    }
    let progs = |p: &Profile| -> Vec<Vec<u8>> {
        let mut v: Vec<Vec<u8>> = std::iter::once(&p.start)
            .chain(&p.matches)
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.split(|c| c.is_ascii_whitespace()).find(|w| !w.is_empty()))
            .map(|w| base(w).to_vec())
            .collect();
        v.dedup();
        v
    };
    let all: Vec<Vec<Vec<u8>>> = profiles.iter().map(progs).collect();
    let words: Vec<Vec<u8>> = cmd
        .iter()
        .map(|&c| if b"\"'();|&".contains(&c) { b' ' } else { c })
        .collect::<Vec<u8>>()
        .split(|c| c.is_ascii_whitespace())
        .filter(|w| !w.is_empty())
        .map(|w| base(w).to_vec())
        .collect();
    for w in &words {
        let owners: Vec<usize> = (0..profiles.len())
            .filter(|&i| all[i].contains(w))
            .collect();
        if let [one] = owners.as_slice() {
            return Some((&profiles[*one], None));
        }
    }
    None
}

/// program START: the program a profile's `start` runs (its first word once stripped, as the slot
/// runs it), empty for none.
pub fn program(start: &[u8]) -> Vec<u8> {
    parts(start)
        .iter()
        .flat_map(|p| strip(p))
        .next()
        .and_then(|argv| argv.into_iter().next())
        .unwrap_or_default()
}

/// plain_profile U: the profile of a plain box's `--shell CMD` (#559: recognize's), with the word
/// its `{...}` stands for; None for any other box, or a shell no profile knows.
pub fn plain_profile(u: &Up) -> Option<(Profile, Option<Vec<u8>>)> {
    if u.desktop != crate::upspec::Desktop::Plain || u.shell_cmd.is_empty() || !u.shell {
        return None;
    }
    let ps = all(&dir()).ok()?;
    recognize(&u.shell_cmd, &ps).map(|(p, n)| (p.clone(), n))
}

/// A plain box's shell once it is ready (#559): `its shell: CMD (PROFILE profile, checked on ...)`
/// when a profile knows it, as a desk box says its own; nothing for another shell.
pub fn after_ready_plain(ctx: &Ctx, u: &Up) {
    if let Some((p, _)) = plain_profile(u) {
        crate::exit::say(cat!(
            "box '",
            ctx.name,
            "': its shell: ",
            crate::term::plain_cap(&u.shell_cmd, 200),
            " (",
            said_name(&p),
            ")"
        ));
    }
}

/// slot_profile: the profile of what box CTX's shell slot runs: a plain box's --shell (recognize's),
/// a desk box's command as its slot wrote it, or the guess up made (box.json shell_guess). None: no
/// slot, or a shell no profile knows.
pub fn slot_profile(ctx: &Ctx) -> Option<Profile> {
    let m = crate::boxmeta::BoxMeta::load(&ctx.d);
    let ps = all(&dir()).ok()?;
    if !m.shell_cmd.is_empty() {
        return recognize(&m.shell_cmd, &ps).map(|(p, _)| p.clone());
    }
    let raw = crate::boxes::run_read(&ctx.d, crate::shellnote::DESK_SHELL_CMD)?;
    by_variable(&raw, &m.shell_guess, &ps)
        .or_else(|| recognize(&raw, &ps).map(|(p, _)| p))
        .cloned()
        .or_else(|| ps.iter().find(|p| p.name == m.shell_guess).cloned())
}

/// The profile GUESS of a command with a variable in it (`qs -c $qsConfig`, #627): its words alone fit
/// only the general one, and the copy read the variable.
fn by_variable<'a>(raw: &[u8], guess: &[u8], ps: &'a [Profile]) -> Option<&'a Profile> {
    raw.contains(&b'$')
        .then(|| ps.iter().find(|p| p.name == guess))
        .flatten()
}

/// How `up` names profile P: `NAME profile, checked on TEXT` (or `NAME profile, unverified...`).
pub fn said_name(p: &Profile) -> Vec<u8> {
    match p.checked.as_slice() {
        b"" => p.name.clone(),
        c if c.starts_with(b"unverified") => cat!(p.name, " profile, ", c),
        c => cat!(p.name, " profile, checked on ", c),
    }
}

/// A desk box's shell, once the box is ready (#321 step 4, finding 703): what its slot runs, said
/// (the profile it is, by omabox's own reading of the command the box wrote). A config that never
/// said what it started (no desk-shell.lua ran: ready took it for no shell), or whose shell is not
/// installed (finding 701: said here when the copy did not say it), leaves the box with none:
/// box.json's shell false, so every command takes it for one with none, as a plain box without
/// --shell. `up --shell CMD` and --no-shell: nothing to do; nor on Omarchy's base, whose
/// shell is Omarchy's (finding 702).
pub fn after_ready(ctx: &Ctx, u: &Up) -> Res<()> {
    use crate::shellnote::{DESK_SHELL_CMD, DeskSlot, desk_slot, slot_cmd};
    if !u.shell || !u.shell_cmd.is_empty() || !u.plain_like() {
        return Ok(());
    }
    if crate::boxes::run_read(&ctx.d, DESK_SHELL_CMD).is_none() {
        let _ = crate::mon::jq_box_json(ctx, crate::jq::Args::new(&[".shell = false"]));
        if desk_slot(ctx) == DeskSlot::Missing && u.desk_copy.missing().is_empty() {
            crate::exit::say(cat!(
                "box '",
                ctx.name,
                "': no shell: the one your config starts is not installed (see ",
                ctx.d,
                "/home/autostart.log)"
            ));
        }
        return Ok(());
    }
    let cmd = slot_cmd(ctx);
    let raw = crate::boxes::run_read(&ctx.d, DESK_SHELL_CMD).unwrap_or_default();
    let slot = desk_slot(ctx);
    let ps = all(&dir()).unwrap_or_default();
    // (a guess is its profile's, by name: a unit's ExecStart may run its shell by another name,
    // #571)
    let guessed = (slot == DeskSlot::Guess)
        .then_some(u.desk_copy.guess.as_ref())
        .flatten()
        .and_then(|g| ps.iter().find(|p| &p.name == g));
    let copied = u.desk_copy.guess.as_deref().unwrap_or_default();
    let name = guessed
        .or_else(|| by_variable(&raw, copied, &ps))
        .or_else(|| profile_for(&raw, &ps))
        .map(said_name);
    let unit = guessed
        .filter(|_| u.desk_copy.from.as_deref() == Some(b"unit"))
        .map(|p| p.unit.clone());
    let from = match (slot, unit) {
        (DeskSlot::Guess, Some(unit)) if u.desk_copy.cmd.is_some() => cat!(
            "found by its linked systemd unit ",
            unit,
            ", run as its ExecStart runs it"
        ),
        (DeskSlot::Guess, Some(unit)) => cat!(
            "found by its linked systemd unit ",
            unit,
            ", run by its profile's start"
        ),
        (DeskSlot::Guess, None) => b"guessed: your config starts none omabox knows".to_vec(),
        _ => b"from your config".to_vec(),
    };
    crate::exit::say(cat!(
        "box '",
        ctx.name,
        "': its shell: ",
        cmd,
        " (",
        name.map(|n| cat!(n, ", ")).unwrap_or_default(),
        from,
        ")"
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(v: &[&str]) -> Vec<Vec<u8>> {
        v.iter().map(|s| s.as_bytes().to_vec()).collect()
    }

    #[test]
    fn parses_every_key() {
        let p = parse(
            b"x",
            b"# a comment\n\nstart  x run -d \nmatch qs -c x\nmatch quickshell -c x\nunit x.service\n\
              config .config/x\nstate .local/state/x\ncache .cache/x\nlayer x:bar\n\
              idle .config/x/a.json general.idle.timeouts []\n\
              lock .local/state/x/s.toml lockscreen.enabled false\nchecked 1.2 to 1.3\nqt yes\n\
              images .local/state/x/s.json wallpaper a.b\nimages .local/state/x/path.txt\n",
        )
        .unwrap();
        assert_eq!(p.name, b"x");
        assert_eq!(p.start, b"x run -d");
        assert_eq!(p.matches, w(&["qs -c x", "quickshell -c x"]));
        assert_eq!(p.unit, b"x.service");
        assert_eq!(p.config, w(&[".config/x"]));
        assert_eq!(p.state, w(&[".local/state/x"]));
        assert_eq!(p.cache, w(&[".cache/x"]));
        assert_eq!(p.layer, w(&["x:bar"]));
        assert_eq!(p.idle, w(&[".config/x/a.json general.idle.timeouts []"]));
        assert_eq!(
            p.lock,
            w(&[".local/state/x/s.toml lockscreen.enabled false"])
        );
        assert_eq!(p.checked, b"1.2 to 1.3");
        assert!(p.qt);
        assert_eq!(
            p.images,
            w(&[
                ".local/state/x/s.json wallpaper a.b",
                ".local/state/x/path.txt"
            ])
        );
    }

    #[test]
    fn refuses_what_is_not_a_profile() {
        let e = |name: &[u8], t: &str| parse(name, t.as_bytes()).unwrap_err();
        assert_eq!(e(b"x", "start a\nstart b\n"), "line 2: a second start");
        assert_eq!(e(b"x", "unit a\nunit b\n"), "line 2: a second unit");
        assert_eq!(
            e(b"x", "start a\nchecked 1\nchecked 2\n"),
            "line 3: a second checked"
        );
        assert_eq!(e(b"x", "start a\nshell b\n"), "line 2: no key shell");
        assert_eq!(
            e(b"x", "start a\nqt no\n"),
            "line 2: qt is yes or not there, got no"
        );
        assert_eq!(e(b"x", "start a\nqt yes\nqt yes\n"), "line 3: a second qt");
        assert_eq!(e(b"x", "start a\nlayer\n"), "line 2: layer has no value");
        assert_eq!(
            e(b"x", "config .config/x\n"),
            "no start, match or unit: nothing finds it"
        );
        for bad in [
            "/etc/x",
            "../x",
            ".config/../x",
            ".config//x",
            "./x",
            ".config/x/",
        ] {
            assert_eq!(
                e(b"x", &format!("start a\nconfig {bad}\n")),
                format!("line 2: config must be a folder in HOME, got {bad}")
            );
            assert_eq!(
                e(b"x", &format!("start a\nimages {bad} k\n")),
                format!("line 2: images must name a file in HOME, got {bad}")
            );
        }
        for bad in [&b""[..], b"-x", b"X", b"a/b", b"a b", b"a.b"] {
            assert!(parse(bad, b"start a\n").is_err(), "{bad:?}");
        }
    }

    /// #627: a variable in a command, for finding the shell in it.
    #[test]
    fn variables_put_in_place() {
        let var = |n: &[u8]| match n {
            b"qsConfig" => Some(b"ii".to_vec()),
            b"BAD" => Some(b"a b/../c".to_vec()),
            b"EMPTY" => Some(Vec::new()),
            _ => None,
        };
        for (c, want) in [
            ("qs -c $qsConfig", "qs -c ii"),
            ("qs -c ${qsConfig} ipc", "qs -c ii ipc"),
            ("qs -c $qsConfigs", "qs -c $qsConfigs"),
            ("qs -c ${qsConfig", "qs -c ${qsConfig"),
            ("x $BAD $EMPTY $ $$ ${} end$", "x $BAD $EMPTY $ $$ ${} end$"),
        ] {
            assert_eq!(
                String::from_utf8_lossy(&expand(c.as_bytes(), &var)),
                want,
                "{c}"
            );
        }
    }

    /// The shipped profiles all parse, and each is found by something.
    #[test]
    fn shipped_profiles() {
        let d = concat!(env!("CARGO_MANIFEST_DIR"), "/../../share/desk-shells");
        let all = all(d.as_bytes()).unwrap();
        let names: Vec<&[u8]> = all.iter().map(|p| p.name.as_slice()).collect();
        assert_eq!(
            names,
            [
                &b"caelestia"[..],
                b"dms",
                b"illogical-impulse",
                b"noctalia",
                b"noctalia-v4",
                b"quickshell",
                b"quickshell-path",
                b"waybar"
            ]
        );
        // (#569: the shell slot preloads the text reader into these, Quickshell programs; never
        // into a native one)
        let qt: Vec<&[u8]> = all
            .iter()
            .filter(|p| p.qt)
            .map(|p| p.name.as_slice())
            .collect();
        assert_eq!(
            qt,
            [
                &b"caelestia"[..],
                b"dms",
                b"illogical-impulse",
                b"noctalia-v4",
                b"quickshell",
                b"quickshell-path"
            ]
        );
        let dms = &all[1];
        assert_eq!(dms.start, b"dms run");
        assert_eq!(dms.unit, b"dms.service");
        // (Dux Shell 2.1.2's folders first, 1.x's after; its lock's three settings, #510, finding 891)
        assert_eq!(dms.config, w(&[".config/dms", ".config/DankMaterialShell"]));
        assert_eq!(
            dms.state,
            w(&[".local/state/dms", ".local/state/DankMaterialShell"])
        );
        assert_eq!(dms.layer, w(&["dms:bar"]));
        assert_eq!(dms.checked, b"2.1.2 (dux-shell; dms-shell 1.6.3 before it)");
        for k in [
            "lockAtStartup",
            "lockBeforeSuspend",
            "loginctlLockIntegration",
        ] {
            assert!(
                dms.lock
                    .contains(&format!(".config/dms/settings.json {k} false").into_bytes()),
                "{k}"
            );
        }
        assert!(
            dms.idle
                .contains(&b".config/dms/settings.json acLockTimeout 0".to_vec())
        );
        assert!(
            all.iter().all(|p| !p.checked.is_empty()),
            "every shipped profile says what it was checked on (#553)"
        );
        let n5 = &all[3];
        assert_eq!(n5.start, b"noctalia");
        assert_eq!(n5.unit, b"noctalia.service");
        assert_eq!(n5.checked, b"5.6.0, 5.8.0");
        assert_eq!(
            n5.lock,
            w(&[".local/state/noctalia/settings.toml lockscreen.enabled false"])
        );
        assert_eq!(all[4].start, b"qs -c noctalia-shell");
        let qs = &all[5];
        assert_eq!(qs.matches, w(&["qs -c {name}", "quickshell -c {name}"]));
        assert_eq!(qs.config, w(&[".config/quickshell/{name}"]));
        // (#556: Arch's waybar.service, checked on 0.16.0; its namespace is `waybar` until a bar's
        // config gives it a "name")
        let wb = &all[7];
        assert_eq!(wb.start, b"waybar");
        assert_eq!(wb.unit, b"waybar.service");
        assert_eq!(wb.config, w(&[".config/waybar"]));
        assert_eq!(wb.layer, w(&["waybar"]));
        assert_eq!(wb.checked, b"0.16.0");
    }

    /// #559: the profile of a plain box's --shell CMD: a part that starts it (as profile_for reads
    /// it), else a word naming a program only one profile has.
    #[test]
    fn recognizes_a_shell() {
        let d = concat!(env!("CARGO_MANIFEST_DIR"), "/../../share/desk-shells");
        let ps = all(d.as_bytes()).unwrap();
        let r = |c: &str| {
            recognize(c.as_bytes(), &ps).map(|(p, n)| {
                let p = String::from_utf8_lossy(&p.name).into_owned();
                match n {
                    Some(n) => format!("{p}({})", String::from_utf8_lossy(&n)),
                    None => p,
                }
            })
        };
        assert_eq!(r("dms run").as_deref(), Some("dms"));
        assert_eq!(r("/opt/dux/usr/bin/dms run").as_deref(), Some("dms"));
        assert_eq!(
            r("env A=1 qs -p /x/bar").as_deref(),
            Some("quickshell-path(/x/bar)")
        );
        assert_eq!(r("qs -c caelestia").as_deref(), Some("caelestia"));
        assert_eq!(r("qs -c mybar").as_deref(), Some("quickshell(mybar)"));
        assert_eq!(r("noctalia --daemon").as_deref(), Some("noctalia"));
        assert_eq!(r("'/opt/n/usr/bin/noctalia'").as_deref(), Some("noctalia"));
        // (by a word: a launcher omabox does not see through, the program one profile's)
        assert_eq!(r("dbus-run-session waybar -c x").as_deref(), Some("waybar"));
        assert_eq!(
            r("dbus-run-session \"caelestia\" shell").as_deref(),
            Some("caelestia")
        );
        // (a shell run from a folder, docs/trying-a-shell.md: by its script's name, not its folder's)
        assert_eq!(r("/x/caelestia").as_deref(), Some("caelestia"));
        assert_eq!(r("/x/caelestia/start.sh"), None);
        assert_eq!(
            r("qs -p /x/caelestia").as_deref(),
            Some("quickshell-path(/x/caelestia)")
        );
        // (`qs` is several profiles' program: never by the word alone; nor a word that is none's)
        assert_eq!(r("dbus-run-session qs -c bar"), None);
        assert_eq!(r("qs"), None);
        assert_eq!(r("t-bar --wait"), None);
        assert_eq!(r("mywaybar"), None);
        assert_eq!(r(""), None);
    }

    /// The one table of cases (finding 874), test/desk/cmdline-cases.tsv: CMD, RUNS, SLOT, POLICY a
    /// line, split on tabs, `#` and empty lines skipped.
    fn cases() -> Vec<[String; 4]> {
        let f = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../test/desk/cmdline-cases.tsv"
        );
        std::fs::read_to_string(f)
            .unwrap()
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                assert_eq!(f.len(), 4, "{l:?}");
                [f[0], f[1], f[2], f[3]].map(str::to_owned)
            })
            .collect()
    }

    /// #321 step 4: what a command a config starts runs, once what only starts it is off, and which
    /// profile it is; as share/cmdline.lua and desk-shell.lua read it (test/desk/unit.lua and
    /// t_unit_desk_shell_lua ask them the same table).
    #[test]
    fn profile_match() {
        let d = concat!(env!("CARGO_MANIFEST_DIR"), "/../../share/desk-shells");
        let ps = all(d.as_bytes()).unwrap();
        let cases = cases();
        assert!(cases.len() >= 110, "{} cases", cases.len());
        for [cmd, want_runs, want_slot, _] in &cases {
            let runs: Vec<String> = parts(cmd.as_bytes())
                .iter()
                .flat_map(|p| strip(p))
                .map(|argv| {
                    let w: Vec<String> = argv
                        .iter()
                        .map(|w| String::from_utf8_lossy(w).into_owned())
                        .collect();
                    w.join(" ")
                })
                .collect();
            let runs = if runs.is_empty() {
                "-".to_owned()
            } else {
                runs.join(" | ")
            };
            assert_eq!(&runs, want_runs, "runs {cmd:?}");
            let slot = profile_for(cmd.as_bytes(), &ps).map_or_else(
                || "-".to_owned(),
                |p| String::from_utf8_lossy(&p.name).into_owned(),
            );
            assert_eq!(&slot, want_slot, "slot {cmd:?}");
        }
        // The words as sh takes them.
        let words = |c: &str| -> Vec<Vec<String>> {
            parts(c.as_bytes())
                .iter()
                .map(|p| {
                    p.iter()
                        .map(|w| String::from_utf8_lossy(w).into_owned())
                        .collect()
                })
                .collect()
        };
        assert_eq!(
            words(r#"a 'b c'"d\"e" f\ g && h|i;j"#),
            vec![
                vec!["a", r#"b cd"e"#, "f g"],
                vec!["h"],
                vec!["i"],
                vec!["j"]
            ]
        );
        assert_eq!(words("hypr\\\nidle\nx"), vec![vec!["hypridle"], vec!["x"]]);
    }

    /// VALUED_*: share/cmdline.lua's M.VALUED, the same lists (its file holds them a list a key,
    /// `NAME = {` then its options on the lines up to `},`).
    #[test]
    fn valued_as_cmdline_lua() {
        let f = concat!(env!("CARGO_MANIFEST_DIR"), "/../../share/cmdline.lua");
        let src = std::fs::read_to_string(f).unwrap();
        let list = |key: &str| -> Vec<String> {
            let head = format!("\n  {key} = {{\n");
            let body = &src[src.find(&head).expect(key) + head.len()..];
            let body = &body[..body.find("\n  },").expect(key)];
            let mut l: Vec<String> = body
                .split("[\"")
                .skip(1)
                .map(|x| x[..x.find("\"]").unwrap()].to_owned())
                .collect();
            l.sort();
            l
        };
        let rs = |v: &[&[u8]]| -> Vec<String> {
            let mut l: Vec<String> = v
                .iter()
                .map(|o| String::from_utf8_lossy(o).into_owned())
                .collect();
            l.sort();
            l
        };
        assert_eq!(list("launcher"), rs(VALUED_LAUNCHER));
        assert_eq!(list("env"), rs(VALUED_ENV));
        assert_eq!(list("[\"systemd-run\"]"), rs(VALUED_SYSTEMD_RUN));
    }
}
