//! The caller's repo and paths, as `run` looks at them before its command: which repo it is in
//! (repo_top), what a box may not mount (refuse_src, finding 63), and the notes `run` says about a
//! word of its command the box will not have: one reached through a link out of the repo (#235), one
//! relative to a dir the box runs it outside of (#251).

use crate::boxes::{BoxPid, SBX_HOME, box_home, box_pid};
use crate::cat;
use crate::exit::{Ctx, say};
use crate::jail::in_jail;
use crate::json;
use crate::shell::{self, strip_nl};
use serde_json::Value;
use std::collections::HashSet;
use std::process::Stdio;

/// `realpath -ms -- P`: absolute (from the physical cwd), `.` and `..` and repeated slashes taken out
/// as text, no link followed.
pub fn realpath_ms(p: &[u8]) -> Option<Vec<u8>> {
    let mut full = if p.first() == Some(&b'/') {
        p.to_vec()
    } else {
        let cwd = std::env::current_dir().ok()?;
        cat!(shell::bytes(&cwd), "/", p)
    };
    if full.is_empty() {
        full = b"/".to_vec();
    }
    let mut parts: Vec<&[u8]> = Vec::new();
    for c in full.split(|&c| c == b'/') {
        match c {
            b"" | b"." => {}
            b".." => {
                parts.pop();
            }
            _ => parts.push(c),
        }
    }
    Some(cat!("/", parts.join(&b'/')))
}

/// `readlink -e -- P`: every link followed, all of it there. A path into a RAM HOME (#520), which
/// realpath cannot follow (its link leads through its holder's `/proc/N/root`), as readlink_f walks
/// it under that root, the holder checked.
pub fn readlink_e(p: &[u8]) -> Option<Vec<u8>> {
    match std::fs::canonicalize(shell::path(p)) {
        Ok(r) => Some(shell::bytes(&r).to_vec()),
        Err(_) => readlink_f(p).filter(|r| shell::path(r).exists()),
    }
}

/// `readlink -f -- P`, as GNU's (gnulib's canonicalize, all but the last part there): each link
/// followed, a dangling last one too (to where it points); a last part that is missing is taken
/// when it is missing and nothing but slashes follows it, any other failure (a parent that cannot
/// be looked into, a file with more after it, a link loop) is None. A RAM HOME's holder's root
/// (`/proc/N/root`, checked: homeram::jump, #520) is walked under, not read (`..` stays in it), and
/// the result is the host's own path wherever that is the same (homeram::host_form).
pub fn readlink_f(p: &[u8]) -> Option<Vec<u8>> {
    use std::os::unix::fs::MetadataExt;
    if p.is_empty() {
        return None;
    }
    let mut r: Vec<u8> = if p[0] == b'/' {
        b"/".to_vec()
    } else {
        pwd_physical()?
    };
    let mut floor = 1;
    let mut rest = p.to_vec();
    let mut pos = 0;
    let mut seen: HashSet<(u64, u64, Vec<u8>)> = HashSet::new();
    loop {
        while pos < rest.len() && rest[pos] == b'/' {
            pos += 1;
        }
        if pos >= rest.len() {
            break;
        }
        let start = pos;
        while pos < rest.len() && rest[pos] != b'/' {
            pos += 1;
        }
        let comp = rest[start..pos].to_vec();
        let after = &rest[pos..];
        let more = after.iter().any(|&c| c != b'/');
        if comp == b"." {
            continue;
        }
        let pop = |r: &mut Vec<u8>| {
            if r.len() > floor {
                let i = r.iter().rposition(|&c| c == b'/').unwrap_or(0);
                r.truncate(i.max(floor));
            }
        };
        if comp == b".." {
            pop(&mut r);
            continue;
        }
        // (a RAM HOME's holder's root: walked under, #520)
        if r == b"/" && comp == b"proc" {
            let parts: Vec<&[u8]> = after
                .split(|&c| c == b'/')
                .filter(|x| !x.is_empty())
                .take(2)
                .collect();
            if parts.len() == 2
                && let Some(j) = crate::homeram::jump(&r, &comp, parts[0], parts[1])
            {
                r = j;
                floor = r.len();
                // (past `/N/root` in AFTER, however many slashes)
                let mut seen_parts = 0;
                while pos < rest.len() && seen_parts < 2 {
                    while pos < rest.len() && rest[pos] == b'/' {
                        pos += 1;
                    }
                    while pos < rest.len() && rest[pos] != b'/' {
                        pos += 1;
                    }
                    seen_parts += 1;
                }
                continue;
            }
        }
        if r.last() != Some(&b'/') {
            r.push(b'/');
        }
        r.extend_from_slice(&comp);
        let st = match std::fs::symlink_metadata(shell::path(&r)) {
            Ok(st) => st,
            Err(e) => {
                if more || e.raw_os_error() != Some(libc::ENOENT) {
                    return None;
                }
                continue;
            }
        };
        if st.file_type().is_symlink() {
            // (a loop: the same link with the same rest, again)
            if !seen.insert((st.dev(), st.ino(), after.to_vec())) {
                return None;
            }
            let target = std::fs::read_link(shell::path(&r)).ok()?;
            let target = shell::bytes(&target).to_vec();
            rest = cat!(target, after);
            pos = 0;
            if target.first() == Some(&b'/') {
                r = b"/".to_vec();
                floor = 1;
            } else {
                pop(&mut r);
            }
            continue;
        }
        if !st.is_dir() && !after.is_empty() {
            return None;
        }
    }
    // (a holder walked under: still the one checked, or nothing it resolved counts)
    if !crate::homeram::held() {
        return None;
    }
    Some(crate::homeram::host_form(r))
}

/// `pwd -P`.
fn pwd_physical() -> Option<Vec<u8>> {
    std::env::current_dir()
        .ok()
        .map(|d| shell::bytes(&d).to_vec())
}

/// `git rev-parse --show-toplevel` in the current folder: the work tree's top, None outside one.
pub fn toplevel() -> Option<Vec<u8>> {
    #[expect(
        clippy::disallowed_methods,
        reason = "before the ratchet; may run off main, where sig's foreground lock would queue it (#530)"
    )]
    let o = crate::sig::command("git")
        .args(["rev-parse", "--show-toplevel"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    o.status.success().then(|| strip_nl(&o.stdout))
}

/// The repo the caller is in: git's top (outside a jail), or the jail's folder its cwd is in that a
/// box may mount, with what the jail hides in it covered (#210).
pub fn repo_top() -> Option<Vec<u8>> {
    if !in_jail() {
        return toplevel();
    }
    let r = jail_cwd_root()?;
    std::path::Path::new(&r)
        .join(".git")
        .exists()
        .then(|| r.into_bytes())
}

/// The jail's folder a box may mount that a jailed caller's cwd is in, the deepest.
fn jail_cwd_root() -> Option<String> {
    let cwd = crate::jail::get_raw("cwd");
    if cwd.is_empty() {
        return None;
    }
    let (vals, _) = json::values(&shell::env_or_empty("OMABOX_JAIL"));
    let pol = vals.first()?;
    let cwd = String::from_utf8_lossy(&cwd).into_owned();
    let mut best: Option<String> = None;
    for root in pol.get("roots")?.as_array()? {
        let Some(r) = root.get("path").and_then(Value::as_str) else {
            continue;
        };
        if !coverable(pol, root) || !crate::paths::at_or_under(cwd.as_bytes(), r.as_bytes()) {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|b| r.chars().count() >= b.chars().count())
        {
            best = Some(r.to_string());
        }
    }
    best
}

/// norepo_note HOW (#394): a jailed caller in a jail's folder with no .git gets no project in its
/// box (`up`, or `run`'s throwaway: HOW), and nothing else would say so. Outside a jail a box never
/// takes the folder it happens to start in (finding 63): nothing said.
pub fn norepo_note(how: &str) -> Option<Vec<u8>> {
    if !in_jail() || repo_top().is_some() {
        return None;
    }
    let r = no_cntrl(jail_cwd_root()?.as_bytes());
    let fix = match refuse_src(&r) {
        Some(why) => cat!("a box may not mount it (", why, ")"),
        None => cat!(
            how,
            " --ro-bind ",
            r,
            " (or --overlay, to write in the box) mounts it"
        ),
    };
    Some(cat!(
        "note: ",
        r,
        " is not a git repo, so this box does not have it (a box takes a jail's folder only when it has a .git): ",
        fix
    ))
}

/// JAIL_COVERABLE: a jail's folder a box may mount with what the jail hides in it covered again: not
/// one of the hidden paths itself, and one with nothing hidden or whose hidden paths the policy lists.
pub(crate) fn coverable(pol: &Value, root: &Value) -> bool {
    let path = root.get("path");
    let masks = pol.get("masks").and_then(Value::as_array);
    let hidden = masks.is_some_and(|m| m.iter().any(|x| Some(x) == path));
    let masked = root
        .get("masked")
        .is_some_and(|m| !matches!(m, Value::Null | Value::Bool(false)));
    !hidden && (!masked || pol.get("masks").is_some())
}

/// jail_root P: P resolved, when it is one of the jail's folders, whole (nothing of the jail's own
/// mounted inside).
pub fn jail_root(p: &[u8]) -> Option<Vec<u8>> {
    let r = readlink_e(p)?;
    let (vals, _) = json::values(&shell::env_or_empty("OMABOX_JAIL"));
    let rs = String::from_utf8_lossy(&r).into_owned();
    let ok = vals
        .first()
        .and_then(|pol| pol.get("roots")?.as_array())
        .is_some_and(|roots| {
            roots.iter().any(|x| {
                x.get("path").and_then(Value::as_str) == Some(rs.as_str())
                    && x.get("masked")
                        .is_none_or(|m| matches!(m, Value::Null | Value::Bool(false)))
            })
        });
    ok.then_some(r)
}

fn home() -> Vec<u8> {
    shell::env_or_empty("HOME")
}

/// `${VAR:-DEFAULT}`.
fn env_or(name: &str, default: Vec<u8>) -> Vec<u8> {
    shell::env(name)
        .filter(|v| !v.is_empty())
        .unwrap_or(default)
}

/// `"$DIR"/PREFIX*` unquoted in a for list: its matches in glob order, the word itself for none.
fn glob_prefix(dir: &str, prefix: &str) -> Vec<Vec<u8>> {
    let m: Vec<Vec<u8>> = shell::glob(std::path::Path::new(dir), false)
        .into_iter()
        .filter(|n| n.starts_with(prefix.as_bytes()))
        .map(|n| cat!(dir, "/", n))
        .collect();
    if m.is_empty() {
        vec![format!("{dir}/{prefix}*").into_bytes()]
    } else {
        m
    }
}

/// Whether P is on a drive udisks mounted for us (#587): the drive's folder or anything in it,
/// `/run/media/NAME/DRIVE[/...]`, NAME the passwd entry's for our uid (getpwuid, never $USER). Each
/// part after NAME a plain name (no `.`, `..` or empty part: P is read as written, so a
/// `/run/media/u/d/../../../user/1000` is not on one). /run/media and /run/media/NAME are not.
pub fn on_user_drive(p: &[u8]) -> bool {
    crate::procfs::user_name(crate::procfs::uid()).is_some_and(|n| on_drive_of(p, n.as_bytes()))
}

/// on_user_drive for the user named NAME.
pub fn on_drive_of(p: &[u8], name: &[u8]) -> bool {
    let plain = |x: &[u8]| !x.is_empty() && x != b"." && x != b".." && !x.contains(&b'/');
    if !plain(name) {
        return false;
    }
    let Some(rest) = p
        .strip_prefix(b"/run/media/".as_slice())
        .and_then(|r| r.strip_prefix(name))
        .and_then(|r| r.strip_prefix(b"/".as_slice()))
    else {
        return false;
    };
    // (one trailing slash, as refuse_path and refuse_dest add)
    let rest = rest.strip_suffix(b"/").unwrap_or(rest);
    !rest.is_empty() && rest.split(|&c| c == b'/').all(plain)
}

/// refuse_path ABSPATH [look]: why a box may not mount ABSPATH (taken as it is), or None.
pub fn refuse_path(p: &[u8], look: bool) -> Option<Vec<u8>> {
    let slash = |x: &[u8]| cat!(x.strip_suffix(b"/").unwrap_or(x), "/");
    let s = slash(p);
    let h = home();
    let oc = cat!(h, "/.config/omarchy");
    let o = readlink_f(&oc).unwrap_or_else(|| oc.clone());
    for x in [h.clone(), oc.clone(), o.clone(), b"/tmp".to_vec()] {
        let x = slash(&x);
        if x.starts_with(&s) {
            return Some(cat!("it contains ", x));
        }
    }
    for x in [&oc, &o] {
        let x = slash(x);
        let Some(rest) = s.strip_prefix(x.as_slice()) else {
            continue;
        };
        if rest.starts_with(b"plugins/") || rest.starts_with(b"themes/") {
            continue;
        }
        if look && (rest.starts_with(b"branding/") || rest.starts_with(b"extensions/")) {
            continue;
        }
        return Some(cat!(
            "it is inside ",
            x,
            " (api-keys.env, your hooks): only plugins/ and themes/ may go into a box"
        ));
    }
    let data = env_or("XDG_DATA_HOME", cat!(h, "/.local/share"));
    let cache = env_or("XDG_CACHE_HOME", cat!(h, "/.cache"));
    let uid = crate::procfs::uid();
    let mut list: Vec<Vec<u8>> = [
        "/.ssh",
        "/.gnupg",
        "/.local/share/keyrings",
        "/.password-store",
        "/.aws",
        "/.kube",
        "/.docker",
        "/.netrc",
        "/.config/gh",
        "/.config/gcloud",
        "/.azure",
        "/.config/op",
        "/.git-credentials",
        "/.config/git/credentials",
        // Package registries, cloud and vault CLIs, encrypted-secret tools (finding 748).
        "/.npmrc",
        "/.pypirc",
        "/.cargo/credentials",
        "/.cargo/credentials.toml",
        "/.config/rclone",
        "/.vault-token",
        "/.config/sops",
        "/.config/age",
        "/.terraform.d",
        "/.config/glab-cli",
        "/.config/hub",
        "/.config/doctl",
        "/.oci",
        "/.local/share/gnome-keyring",
        "/.config/Bitwarden",
        "/.config/Signal",
        "/.thunderbird",
    ]
    .iter()
    .map(|x| cat!(h, x))
    .collect();
    list.push(cat!(data, "/omabox"));
    list.push(cat!(cache, "/omabox"));
    // Omarchy's state that is the user's own (4.6): the clipboard history and its pictures, the
    // GitHub dashboard, the AI usage and agents' accounts, the notifications. Not the folder whole:
    // the current theme and the toggles there are the look seed_home copies.
    let state = env_or("XDG_STATE_HOME", cat!(h, "/.local/state"));
    for base in [cat!(h, "/.local/state/omarchy"), cat!(state, "/omarchy")] {
        for x in [
            "clipboard-history.json",
            "clipboard-images",
            "github",
            "ai-usage",
            "agents",
            "agent-accounts",
            "agent-local",
            "notifications",
        ] {
            list.push(cat!(base, "/", x));
        }
    }
    list.extend(["/.claude", "/.claude.json"].iter().map(|x| cat!(h, x)));
    list.push(shell::env_or_empty("CLAUDE_CONFIG_DIR"));
    list.push(cat!(h, "/.codex"));
    list.push(shell::env_or_empty("CODEX_HOME"));
    list.extend(
        [
            "/.config/opencode",
            "/.local/share/opencode",
            "/.pi",
            "/.hermes",
            "/.gemini",
            "/.config/github-copilot",
            "/.cursor",
            "/.config/Cursor",
            "/.mozilla",
            "/.config/BraveSoftware",
            "/.pki",
            // Agents' and editors' stores, a messenger's session, a wallet, the shells' histories
            // (finding 800).
            "/.copilot",
            "/.config/cursor",
            "/.config/VSCodium",
            "/.config/.wrangler",
            "/.wrangler",
            "/.local/share/TelegramDesktop",
            "/.local/share/kwalletd",
            "/.local/share/pki",
            "/.bash_history",
            "/.zsh_history",
            "/.local/share/fish/fish_history",
        ]
        .iter()
        .map(|x| cat!(h, x)),
    );
    // Stores moved by their variables, as the agents' above (finding 800): GnuPG's, pass's and
    // Docker's folders, cargo's credentials, kubectl's and AWS's files.
    for v in ["GNUPGHOME", "PASSWORD_STORE_DIR", "DOCKER_CONFIG"] {
        list.push(shell::env_or_empty(v));
    }
    let cargo = shell::env_or_empty("CARGO_HOME");
    if !cargo.is_empty() {
        list.push(cat!(cargo, "/credentials"));
        list.push(cat!(cargo, "/credentials.toml"));
    }
    for k in shell::env_or_empty("KUBECONFIG").split(|&c| c == b':') {
        list.push(k.to_vec());
    }
    for v in ["AWS_SHARED_CREDENTIALS_FILE", "AWS_CONFIG_FILE"] {
        list.push(shell::env_or_empty(v));
    }
    list.push(env_or(
        "XDG_RUNTIME_DIR",
        format!("/run/user/{uid}").into_bytes(),
    ));
    for x in [
        "/run",
        "/dev",
        "/proc",
        "/sys",
        "/tmp/.X11-unix",
        "/tmp/.ICE-unix",
    ] {
        list.push(x.as_bytes().to_vec());
    }
    for pre in ["tmux-", "ssh-", "gpg-"] {
        list.extend(glob_prefix("/tmp", pre));
    }
    // A drive udisks mounted for us is the one place under /run a box may mount (#587); the rest of
    // the list (a runtime dir set there) still holds.
    let drive = on_user_drive(&s);
    for x in list {
        // (a glob that matched nothing; an agent's config dir variable that is not set)
        if x.contains(&b'*') || x.is_empty() {
            continue;
        }
        let x = slash(&x);
        if drive && x == b"/run/" {
            continue;
        }
        if s.starts_with(&x) {
            // (#538: one asked for RAM is shown where RAM can be had)
            let shm = s.starts_with(b"/dev/shm/") || s == b"/dev/shm/";
            return Some(cat!(
                "it is inside ",
                x,
                " (secrets or live sockets)",
                if shm {
                    "; a folder in /tmp is in RAM too (a tmpfs on most systems) and can be bound"
                } else {
                    ""
                }
            ));
        }
        if x.starts_with(&s) {
            return Some(cat!("it contains ", x, " (secrets or live sockets)"));
        }
    }
    // By the start of their name, a whole family each (finding 800): browsers' profiles beside the
    // stable one (-beta, -unstable, -dev, -for-testing, -headless), the editors of the Code family
    // ("Code - OSS", "Code - Insiders"), Shopify CLI's stores, Grok's.
    for (dir, pre) in [
        ("/.config", "google-chrome"),
        ("/.config", "chromium"),
        ("/.config", "microsoft-edge"),
        ("/.config", "vivaldi"),
        ("/.config", "opera"),
        ("/.config", "Code"),
        ("/.config", "shopify-cli-"),
        ("/.config", "Grok"),
        ("", ".grok"),
    ] {
        let d = slash(&cat!(h, dir));
        if d.starts_with(&s) {
            return Some(cat!("it contains ", d, pre, "* (secrets)"));
        }
        if let Some(rest) = s.strip_prefix(d.as_slice())
            && rest.starts_with(pre.as_bytes())
        {
            let name = rest.split(|&c| c == b'/').next().unwrap_or(rest);
            return Some(cat!("it is inside ", d, name, "/ (secrets)"));
        }
    }
    None
}

/// refuse_src P: why a box may not mount P, or None: P resolved, and as written.
pub fn refuse_src(p: &[u8]) -> Option<Vec<u8>> {
    refuse_src_as(p, false)
}

/// refuse_src P look: seed_home's own copies of the user's look (branding/, extensions/) allowed too.
pub fn refuse_src_look(p: &[u8]) -> Option<Vec<u8>> {
    refuse_src_as(p, true)
}

fn refuse_src_as(p: &[u8], look: bool) -> Option<Vec<u8>> {
    let r = readlink_f(p).unwrap_or_else(|| p.to_vec());
    let l = realpath_ms(p).unwrap_or_else(|| r.clone());
    refuse_path(&r, look).or_else(|| if l != r { refuse_path(&l, look) } else { None })
}

/// `${V//[[:cntrl:]]/?}`.
fn no_cntrl(v: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let n = if v[i] < 0x80 {
            1
        } else {
            utf8_char_len(&v[i..])
        };
        let ch = std::str::from_utf8(&v[i..i + n])
            .ok()
            .and_then(|s| s.chars().next());
        if ch.is_some_and(char::is_control) {
            out.push(b'?');
        } else {
            out.extend_from_slice(&v[i..i + n]);
        }
        i += n;
    }
    out
}

fn utf8_char_len(v: &[u8]) -> usize {
    (2..=4.min(v.len()))
        .find(|&n| std::str::from_utf8(&v[..n]).is_ok())
        .unwrap_or(1)
}

/// repo_link_out TOP PATH (#235): PATH (under TOP, there on the host) reached through a link in TOP
/// that leads out of it: (that link, where it leads, where PATH is then).
pub fn repo_link_out(top: &[u8], p: &[u8]) -> Option<[Vec<u8>; 3]> {
    let under = |x: &[u8]| crate::paths::below(x, top);
    if !under(p) || !shell::path(p).exists() {
        return None;
    }
    let mut p = p.to_vec();
    let w = cat!("/", p, "/");
    if crate::exit::contains(&w, b"/../") || crate::exit::contains(&w, b"/./") {
        p = realpath_ms(&p)?;
        if !under(&p) {
            return None;
        }
    }
    // TOP's trailing slashes are TOP (`/r//` is `/r`): walk the rest `under` gives, from TOP without them.
    let mut rest: &[u8] = crate::paths::under(&p, top)?;
    let mut cur = top[..top.iter().rposition(|&c| c != b'/').map_or(0, |i| i + 1)].to_vec();
    while !rest.is_empty() {
        let (c, r) = match rest.iter().position(|&c| c == b'/') {
            Some(i) => (&rest[..i], &rest[i + 1..]),
            None => (rest, &b""[..]),
        };
        rest = r;
        if c.is_empty() {
            continue;
        }
        cur = cat!(cur, "/", c);
        if !shell::path(&cur).is_symlink() {
            continue;
        }
        // (a link that cannot be resolved counts as leading out: never taken for one inside, #520)
        let r = readlink_e(&cur).unwrap_or_else(|| b"(a path that cannot be resolved)".to_vec());
        if crate::paths::at_or_under(&r, top) {
            continue;
        }
        let rp = readlink_e(&p).unwrap_or_else(|| b"(a path that cannot be resolved)".to_vec());
        let all = cat!(cur, r, rp);
        if all.contains(&b'\t') || all.contains(&b'\n') {
            return None;
        }
        return Some([cur, r, rp]);
    }
    None
}

/// link_dangles PID LINK RESOLVED: the box has LINK (the repo is mounted) but not where it leads.
fn link_dangles(pid: &[u8], link: &[u8], resolved: &[u8]) -> bool {
    shell::path(&cat!("/proc/", pid, "/root", link)).is_symlink()
        && !shell::path(&cat!("/proc/", pid, "/root", resolved)).exists()
}

/// link_mountable TARGET: why no mount is offered for a link's target, or None when one may be.
pub fn link_mountable(t: &[u8]) -> Option<Vec<u8>> {
    let t = cat!(t.strip_suffix(b"/").unwrap_or(t), "/");
    let h = home();
    let c = env_or("XDG_CACHE_HOME", cat!(h, "/.cache"));
    let c = cat!(c.strip_suffix(b"/").unwrap_or(&c), "/");
    if t.starts_with(&c) && t.len() > c.len() {
        return None;
    }
    let hr = readlink_f(&h).unwrap_or_else(|| h.clone());
    for x in [&h, &hr] {
        let x = cat!(x.strip_suffix(b"/").unwrap_or(x), "/");
        let Some(rest) = t.strip_prefix(x.as_slice()) else {
            continue;
        };
        if crate::exit::contains(&cat!("/", rest), b"/.") {
            return Some(
                b"it is in a hidden folder of your HOME, where settings and keys live".to_vec(),
            );
        }
    }
    for v in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"] {
        let x = shell::env_or_empty(v);
        if x.is_empty() {
            continue;
        }
        if t.starts_with(&cat!(x.strip_suffix(b"/").unwrap_or(&x), "/")) {
            return Some(cat!("it is in ", x, ", where settings and keys live"));
        }
    }
    None
}

/// link_note WHAT LINK TARGET HOW: LINK -> TARGET outside the box, and the mount that gives it, or
/// why a box may not have it.
pub fn link_note(what: &[u8], link: &[u8], target: &[u8], how: &str) {
    let (w, l, t) = (no_cntrl(what), no_cntrl(link), no_cntrl(target));
    let head = cat!(
        "note: ",
        w,
        l,
        " -> ",
        t,
        ": outside the box, where the link dangles; "
    );
    if let Some(why) = refuse_src(target) {
        say(cat!(head, "a box may not mount it (", why, ")"));
    } else if let Some(why) = link_mountable(target) {
        say(cat!(head, "no mount is offered for it (", why, ")"));
    } else {
        say(cat!(head, how, " --ro-bind ", t, " mounts it"));
    }
}

/// The box's PID 1, when its root can be read (`[ -d /proc/PID/root/usr ]`).
fn box_root_pid(ctx: &Ctx) -> Option<Vec<u8>> {
    match box_pid(&ctx.d) {
        BoxPid::Pid(p) if shell::path(&cat!("/proc/", p, "/root/usr")).is_dir() => Some(p),
        _ => None,
    }
}

/// up_link_notes HOW (#235): each link at the top of the repo `up` mounted that leads out of it to
/// what the box does not have, said with the mount that gives it (HOW: `up`, or `run` for a
/// throwaway's); 5 at most. The top only. Not for a jailed caller.
pub fn up_link_notes(ctx: &Ctx, how: &str) {
    if in_jail() {
        return;
    }
    let Some(top) = repo_top().filter(|t| refuse_src(t).is_none()) else {
        return;
    };
    let Some(pid) = box_root_pid(ctx) else { return };
    let (mut n, mut more) = (0, 0);
    // (`"$top"/* "$top"/.[!.]* "$top"/..?*`: byte order, each group)
    let mut names: Vec<Vec<u8>> = std::fs::read_dir(shell::path(&top))
        .map(|rd| {
            rd.flatten()
                .map(|e| std::os::unix::ffi::OsStringExt::into_vec(e.file_name()))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    let (dot, plain): (Vec<_>, Vec<_>) = names.into_iter().partition(|e| e.starts_with(b"."));
    let (two, one): (Vec<_>, Vec<_>) = dot.into_iter().partition(|e| e.starts_with(b".."));
    for e in plain.into_iter().chain(one).chain(two) {
        let e = cat!(top, "/", e);
        if !shell::path(&e).is_symlink() {
            continue;
        }
        let Some([c, r, rp]) = repo_link_out(&top, &e) else {
            continue;
        };
        if !link_dangles(&pid, &c, &rp) {
            continue;
        }
        if n >= 5 {
            more += 1;
            continue;
        }
        n += 1;
        link_note(b"", &c, &r, how);
    }
    if more > 0 {
        say(cat!(
            "note: and ",
            more.to_string(),
            " more links at the top of the repo that lead out of the box"
        ));
    }
}

/// run_link_notes HOW TOP-SAID WORD... (#235): each word of the command that is a path in the repo
/// reached through a link out of it to what the box does not have, said before the command runs.
/// TOP_SAID: links at the top of the repo left out (a throwaway's `up` said them).
pub fn run_link_notes(ctx: &Ctx, how: &str, top_said: bool, words: &[Vec<u8>]) {
    if in_jail() {
        return;
    }
    let Some(here) = pwd_physical() else { return };
    let mut said: HashSet<Vec<u8>> = HashSet::new();
    let mut top_pid: Option<(Vec<u8>, Vec<u8>)> = None;
    for w in words {
        if w.is_empty() || w.starts_with(b"-") {
            continue;
        }
        let p = if w.starts_with(b"/") {
            w.clone()
        } else {
            cat!(here, "/", w)
        };
        if !shell::path(&p).exists() {
            continue;
        }
        if top_pid.is_none() {
            let Some(top) = repo_top() else { return };
            let Some(pid) = box_root_pid(ctx) else { return };
            top_pid = Some((top, pid));
        }
        let Some((top, pid)) = &top_pid else { return };
        let Some([c, r, rp]) = repo_link_out(top, &p) else {
            continue;
        };
        if said.contains(&c) {
            continue;
        }
        let parent = &c[..c.iter().rposition(|&x| x == b'/').unwrap_or(0)];
        if top_said && parent == top.as_slice() {
            continue;
        }
        if !link_dangles(pid, &c, &rp) {
            continue;
        }
        said.insert(c.clone());
        link_note(&cat!(w, " leads through "), &c, &r, how);
    }
}

/// cwd_path_word DIR BOXHOME WORD... (#251): the first word of a command, or of a script in one,
/// that is a relative path there in DIR, and not one BOXHOME has too; 64 looked at at most. Only a
/// word that reads as a path counts (#325: a subcommand that shares a folder's name, `omarchy-shell
/// stash modules` beside a `stash` folder, was taken for one): one with a `/`, `.` or `..`, the
/// command itself, a script's command (its first word, or one after `&&`, `||`, `;`, `|`, `then`,
/// `do`, `else`), or `cd`'s folder.
pub fn cwd_path_word(dir: &[u8], home: &[u8], words: &[Vec<u8>]) -> Option<Vec<u8>> {
    let mut n = 0;
    let mut prev = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let toks = shell::words(w);
        let script = i > 0 && toks.len() > 1;
        for (j, t) in toks.into_iter().enumerate() {
            n += 1;
            if n > 64 {
                return None;
            }
            let lead = (i == 0 && j == 0)
                || (script
                    && (j == 0
                        || prev.ends_with(b";")
                        || matches!(
                            prev.as_slice(),
                            b"&&" | b"||" | b"|" | b"then" | b"do" | b"else"
                        )));
            let pathy = lead || prev == b"cd" || t.contains(&b'/') || t == b"." || t == b"..";
            prev.clone_from(&t);
            if !pathy || t.starts_with(b"-") || t.starts_with(b"/") || t.starts_with(b"~") {
                continue;
            }
            if !shell::path(&cat!(dir, "/", t)).exists() {
                continue;
            }
            if !crate::exit::contains(&cat!("/", t, "/"), b"/../")
                && shell::path(&cat!(home, "/", t)).exists()
            {
                continue;
            }
            return Some(t);
        }
    }
    None
}

/// run_cwd_note HOW WORD... (#251): when a word of the command is a path in the caller's dir and
/// the box runs it in its HOME, not there, says so (with the mount that brings the dir in). Whether
/// it did.
pub fn run_cwd_note(ctx: &Ctx, how: &str, words: &[Vec<u8>]) -> bool {
    if in_jail() {
        return false;
    }
    let pwd = shell::pwd();
    let Some(w) = cwd_path_word(&pwd, &cat!(ctx.d, "/home"), words) else {
        return false;
    };
    let BoxPid::Pid(pid) = box_pid(&ctx.d) else {
        return false;
    };
    let home = box_home(&ctx.d);
    if crate::exec::box_cwd(&ctx.d, &pid, &pwd) != home {
        return false;
    }
    let norepo = how == "run" && repo_top().is_none();
    say(cwd_note_in(&ctx.name, how, &w, &pwd, norepo, &home));
    true
}

/// other_repo_note (#686): `run` took the agent's one box without its name given, from a repo that box
/// has not: the command (`make`) runs in the box HOME, where it finds none of this repo. Said once a
/// box and repo.
pub fn other_repo_note(ctx: &Ctx) {
    let (Some(top), BoxPid::Pid(pid)) = (repo_top(), box_pid(&ctx.d)) else {
        return;
    };
    let home = box_home(&ctx.d);
    if crate::exec::box_cwd(&ctx.d, &pid, &shell::pwd()) != home {
        return;
    }
    let noted_f = ctx.at("noted-repos");
    let mut noted = std::fs::read(&noted_f).unwrap_or_default();
    if noted.split(|&c| c == b'\n').any(|l| l == top) {
        return;
    }
    say(cat!(
        "note: this repo, ",
        no_cntrl(&top),
        ", is not in box '",
        ctx.name,
        "': the command runs in the box HOME (",
        no_cntrl(&home),
        "), with none of its files; omabox up here starts a box that has it, which commands here then use"
    ));
    noted.extend(cat!(top, "\n"));
    let _ = crate::boxes::state_write(&noted_f, &noted);
}

/// mount_gone_notes (#391): a folder bound into the box at up (box.json's mounts) that is no longer
/// the one bound, deleted and made again on the host or removed, is said once a box and folder. The
/// box keeps the one it bound (empty, when it was deleted), and every command there succeeds.
pub fn mount_gone_notes(ctx: &Ctx) {
    use std::os::unix::fs::MetadataExt;
    let ms = crate::boxmeta::BoxMeta::load(&ctx.d).mounts;
    if ms.is_empty() {
        return;
    }
    let noted_f = ctx.at("noted-mounts");
    let noted = std::fs::read(&noted_f).unwrap_or_default();
    let mut add = Vec::new();
    for m in &ms {
        let (Some(src), Some(dev), Some(ino)) = (&m.src, m.dev, m.ino) else {
            continue;
        };
        let now = std::fs::metadata(shell::path(src))
            .ok()
            .map(|n| (n.dev(), n.ino()));
        if now == Some((dev, ino)) || noted.split(|&c| c == b'\n').any(|l| l == src) {
            continue;
        }
        let how = if now.is_none() {
            "removed"
        } else {
            "deleted and made again"
        };
        let dest = m.dest.as_ref().unwrap_or(src);
        say(cat!(
            "note: ",
            no_cntrl(src),
            ", bound into box '",
            ctx.name,
            "' at up, was ",
            how,
            " on the host since: the box still has the folder it bound at ",
            no_cntrl(dest),
            ", empty if it was deleted (down, then up again binds the new one; a folder kept, its files remade inside it, needs neither)"
        ));
        add.extend_from_slice(&cat!(src, "\n"));
    }
    if !add.is_empty() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&noted_f)
        {
            let _ = f.write_all(&add);
        }
    }
}

/// host_path_words WORD... (#301): the absolute paths a command names, each once, in order: a word
/// that is one, the value of a `KEY=VAL` word (or `--opt=VAL`) split on `:`, and the same in a script
/// word (`sh -c '...'`), its quotes taken off; 64 words looked at at most. A routine search list's
/// (KEY search_list's, a `:` in its value) entries are not: a dir it lacks is normal, and a guarded
/// agent's `env PATH=…` had every run name its host dirs. One path as its value still is, and so is
/// each of LD_LIBRARY_PATH's and the like's, where a build dir is the point.
pub fn host_path_words(words: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut paths: Vec<Vec<u8>> = Vec::new();
    let mut n = 0;
    for (i, w) in words.iter().enumerate() {
        let toks = shell::words(w);
        let toks = if i > 0 && toks.len() > 1 {
            toks
        } else {
            vec![w.clone()]
        };
        for t in toks {
            n += 1;
            if n > 64 {
                return paths;
            }
            let mut t = t.trim_ascii();
            while let [b'"' | b'\'' | b'(' | b'`', r @ ..] = t {
                t = r;
            }
            while let [r @ .., b'"' | b'\'' | b')' | b';' | b'`'] = t {
                t = r;
            }
            let vals: Vec<&[u8]> = if t.starts_with(b"/") {
                vec![t]
            } else if let Some(e) = t.iter().position(|&c| c == b'=') {
                let (k, v) = (&t[..e], &t[e + 1..]);
                if search_list(k) && v.contains(&b':') {
                    Vec::new()
                } else {
                    v.split(|&c| c == b':').collect()
                }
            } else {
                Vec::new()
            };
            for v in vals {
                if v.len() > 1 && v.starts_with(b"/") && !paths.iter().any(|p| p == v) {
                    paths.push(v.to_vec());
                }
            }
        }
    }
    paths
}

/// search_list KEY: a search list a shell or the guard passes routinely, PATH or one ending in _DIRS
/// (XDG_DATA_DIRS, XDG_CONFIG_DIRS). Not LD_LIBRARY_PATH, PKG_CONFIG_PATH, PYTHONPATH…: a host
/// build dir in one of those is what #301 says.
fn search_list(k: &[u8]) -> bool {
    k == b"PATH"
        || (k.ends_with(b"_DIRS") && k.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'_'))
}

/// What a host path is in box NAME, said by run before its command (#301; HOW: the mount's command,
/// `down, then up` or `run` for a throwaway). P: the path; D: the box's folder; MAPS: (host folder,
/// the box's path for it, what it is) for what the box has elsewhere; IN_BOX: the box has P at its
/// own path (the same file, for a path under a desk box's HOME); ON_HOST: the host has it. None:
/// the box sees P as the host does, or neither has it. The box's HOME is box_home D's: a desk box's
/// is at your HOME's path (#321), its own, so a path there the box does not have as yours is said
/// to be the box HOME's, not yours.
#[allow(clippy::too_many_arguments)]
pub fn host_path_text(
    name: &[u8],
    how: &str,
    p: &[u8],
    d: &[u8],
    uid: u32,
    maps: &[(Vec<u8>, Vec<u8>, Vec<u8>)],
    in_box: &dyn Fn(&[u8]) -> bool,
    on_host: &dyn Fn(&[u8]) -> bool,
) -> Option<Vec<u8>> {
    let rest = |dir: &[u8]| -> Option<Vec<u8>> {
        let dir = dir.strip_suffix(b"/").unwrap_or(dir);
        if p == dir {
            return Some(Vec::new());
        }
        p.strip_prefix(dir)
            .filter(|r| r.starts_with(b"/"))
            .map(<[u8]>::to_vec)
    };
    let (pp, n) = (no_cntrl(p), no_cntrl(name));
    let home = box_home(d);
    let own: [(&[u8], Vec<u8>, &str, &str); 2] = [
        (b"/home", home.clone(), "HOME", "--home"),
        (
            b"/run",
            format!("/run/user/{uid}").into_bytes(),
            "runtime dir",
            "--run",
        ),
    ];
    for (sub, at, what, flag) in own {
        if let Some(r) = rest(&cat!(d, sub)) {
            return Some(cat!(
                "note: ",
                pp,
                " is box '",
                n,
                "''s ",
                what,
                " as the host has it (omabox path ",
                flag,
                "): in the box it is ",
                at,
                no_cntrl(&r)
            ));
        }
    }
    if rest(d).is_some() {
        return Some(cat!(
            "note: ",
            pp,
            " is in box '",
            n,
            "''s folder on the host, which the box does not see"
        ));
    }
    // (the box has a /proc of its own, which the host cannot read as the box does: /proc/self is the
    // reader's, a pid is another process's; /proc/self/fd/0 is the command's stdin there too)
    if p == b"/proc" || p.starts_with(b"/proc/") || in_box(p) {
        return None;
    }
    // (the deepest folder it is in that the box has elsewhere: a plugin's, a DIR:DEST bind)
    let best = maps
        .iter()
        .filter_map(|(src, dest, what)| rest(src).map(|r| (src, dest, what, r)))
        .max_by_key(|(src, ..)| src.len());
    if let Some((src, dest, what, r)) = best {
        return Some(cat!(
            "note: ",
            pp,
            " is in ",
            no_cntrl(src),
            ", ",
            what,
            ", which box '",
            n,
            "' has at ",
            no_cntrl(dest),
            ": in the box it is ",
            no_cntrl(dest),
            no_cntrl(&r)
        ));
    }
    if !on_host(p) {
        return None;
    }
    let dir = if shell::path(p).is_dir() {
        p.to_vec()
    } else {
        p[..p.iter().rposition(|&c| c == b'/').unwrap_or(0).max(1)].to_vec()
    };
    // (#480: a folder no box may mount gets no fix, not even a copy: copying the system bus or a
    // secret into the box HOME is what the refusal is there to stop)
    let in_home = home != SBX_HOME.as_bytes() && rest(&home).is_some();
    // (#582: the one device a box has only sometimes, #580; "no box may have it" is not so)
    if p == b"/dev/nvidia-modeset" {
        return Some(cat!(
            "note: ",
            pp,
            " is not in box '",
            n,
            "': a box on an NVIDIA GPU gets it only when it starts with no screen connected to any NVIDIA card"
        ));
    }
    if let Some(why) = refuse_src(&dir) {
        let bus = if p == b"/run/dbus" || p.starts_with(b"/run/dbus/") {
            "; a box has a session bus of its own (up --polkit gives it a polkit agent)"
        } else {
            ""
        };
        return Some(if in_home {
            cat!(
                "note: ",
                pp,
                " is in your HOME, which box '",
                n,
                "' does not have, and no box may have it: ",
                why,
                bus
            )
        } else {
            cat!(
                "note: ",
                pp,
                " is not in box '",
                n,
                "', and no box may have it: ",
                why,
                bus
            )
        });
    }
    // (#531: a link on the way, which leads where the box has nothing of the host's: the link named,
    // which --ro-bind mounts at both its paths)
    let mount = match first_link(p) {
        Some((l, t)) => cat!(
            how,
            " --ro-bind ",
            no_cntrl(&l),
            " mounts it (",
            no_cntrl(&l),
            " is a link to ",
            no_cntrl(&t),
            " on the host: it goes in at both paths)"
        ),
        None => cat!(how, " --ro-bind ", no_cntrl(&dir), " mounts it"),
    };
    // (a desk box's HOME is at your HOME's path: there the path is the box's, #321)
    if in_home {
        let fix = if how == "run" {
            mount
        } else {
            cat!("copy it there, or ", mount)
        };
        return Some(cat!(
            "note: ",
            pp,
            " is in your HOME, which box '",
            n,
            "' does not have: in the box that path is the box HOME's, not yours (on the host: omabox path --home): ",
            fix
        ));
    }
    let fix = if how == "run" {
        mount
    } else {
        cat!(
            "copy it into the box HOME (omabox path --home; ",
            no_cntrl(&home),
            " in the box), or ",
            mount
        )
    };
    Some(cat!(
        "note: ",
        pp,
        " is not in box '",
        n,
        "' (a box sees the repo and what --ro-bind mounts, not /tmp or the rest of HOME): ",
        fix
    ))
}

/// What host path P is in box NAME when neither has it (host_path_text's None) and its folder is the
/// host's alone (#687): a log or a shot the command is to write, which fails in the box, or an error
/// that names a file nobody made. DIR_IN_BOX: the box has something at a folder's path (a desk box's
/// own HOME counts: the file is made there, in the box). No mount in the fix: --ro-bind's folder takes
/// no new file. None: P is there, its folder is in the box too, or the host has no such folder.
fn new_path_text(
    name: &[u8],
    p: &[u8],
    home: &[u8],
    dir_in_box: &dyn Fn(&[u8]) -> bool,
    on_host: &dyn Fn(&[u8]) -> bool,
) -> Option<Vec<u8>> {
    if p == b"/proc" || p.starts_with(b"/proc/") || on_host(p) {
        return None;
    }
    let p = p.strip_suffix(b"/").unwrap_or(p);
    let dir = &p[..p.iter().rposition(|&c| c == b'/')?];
    if dir.is_empty() || !on_host(dir) || !shell::path(dir).is_dir() || dir_in_box(dir) {
        return None;
    }
    Some(cat!(
        "note: ",
        no_cntrl(p),
        " is not in box '",
        no_cntrl(name),
        "', nor is its folder ",
        no_cntrl(dir),
        ", which is the host's: a file the command is to write goes in the box HOME (omabox path --home; ",
        no_cntrl(home),
        " in the box)"
    ))
}

/// The first link on absolute path P's way on the host (P itself included), and where it leads
/// (readlink, as written), or None (#531).
fn first_link(p: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut cur = Vec::new();
    for c in p.split(|&c| c == b'/').filter(|c| !c.is_empty()) {
        cur = cat!(cur, "/", c);
        let m = std::fs::symlink_metadata(shell::path(&cur)).ok()?;
        if m.file_type().is_symlink() {
            let t = std::fs::read_link(shell::path(&cur)).ok()?;
            return Some((cur, shell::bytes(&t).to_vec()));
        }
    }
    None
}

/// Whether host path P is one of omabox's shots: box CTX's (its shots.tsv records it) or any box's
/// by the name shot gives one with no -o.
pub fn is_shot_path(ctx: &Ctx, p: &[u8]) -> bool {
    let real = readlink_f(p).unwrap_or_else(|| p.to_vec());
    crate::shotcmp::shot_name_box(&real).is_some()
        || !crate::screen::tsv_last(&ctx.at("shots.tsv"), &real).is_empty()
}

/// What a command naming shot P in box NAME is told (#478): a shot is a file on the host, read or
/// copied there, no box needed.
pub fn shot_on_host_text(name: &[u8], p: &[u8]) -> Vec<u8> {
    let q = shell::quote_q(p);
    cat!(
        "note: ",
        no_cntrl(p),
        " is a shot, which omabox wrote on the host, not in box '",
        no_cntrl(name),
        "': it needs no box; read or copy it there: cp ",
        q,
        " DEST"
    )
}

/// host_path_notes HOW WORD... (#301): each absolute host path the command names (host_path_words)
/// that the box has elsewhere or not at all, a note for each; 3 at most, then how many more. A path
/// the box HOME's host path, a /tmp scratch file, a build dir in LD_LIBRARY_PATH: the command fails in
/// the box, or quietly takes something else, and its error names the file, not why. The caller says
/// them: run before its command, run -d as its last lines (#687). None for a jailed caller.
pub fn host_path_notes(ctx: &Ctx, how: &str, words: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut said = Vec::new();
    if in_jail() {
        return said;
    }
    let paths = host_path_words(words);
    if paths.is_empty() {
        return said;
    }
    let Some(pid) = box_root_pid(ctx) else {
        return said;
    };
    let maps = box_maps(ctx);
    let home = box_home(&ctx.d);
    let desk = home != SBX_HOME.as_bytes();
    let in_box = |p: &[u8]| {
        // A desk box's HOME is at your HOME's path (#321): a path there counts only when the box
        // has the same file (the repo, a --ro-bind), or something where you have nothing; looked
        // up in the box's root, never through the host's.
        if desk && crate::paths::at_or_under(p, &home) {
            return if std::fs::symlink_metadata(shell::path(p)).is_ok() {
                crate::exec::same_in_box(&ctx.d, &pid, p)
            } else {
                crate::exec::has_in_box(&ctx.d, &pid, p)
            };
        }
        std::fs::symlink_metadata(shell::path(&cat!("/proc/", pid, "/root", p))).is_ok()
    };
    let on_host = |p: &[u8]| std::fs::symlink_metadata(shell::path(p)).is_ok();
    let dir_in_box = |p: &[u8]| crate::exec::has_in_box(&ctx.d, &pid, p);
    let uid = crate::procfs::uid();
    let mut more = 0;
    for p in &paths {
        // (a shot, which is on the host already: #478's `run -d -- cat $(shot path) > x.png`)
        let shot = is_shot_path(ctx, p) && on_host(p) && !in_box(p);
        let t = if shot {
            Some(shot_on_host_text(&ctx.name, p))
        } else {
            host_path_text(&ctx.name, how, p, &ctx.d, uid, &maps, &in_box, &on_host)
                .or_else(|| new_path_text(&ctx.name, p, &home, &dir_in_box, &on_host))
        };
        let Some(t) = t else {
            continue;
        };
        if said.len() >= 3 {
            more += 1;
            continue;
        }
        said.push(t);
    }
    if more > 0 {
        said.push(cat!(
            "note: and ",
            more.to_string(),
            " more host paths in the command that box '",
            no_cntrl(&ctx.name),
            "' has elsewhere or not at all"
        ));
    }
    said
}

/// What box.json says the box has at another path than the host's (#301): each plugin mounted (not
/// linked) at its id, each bind of DIR:DEST.
fn box_maps(ctx: &Ctx) -> Vec<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let v = crate::boxmeta::BoxMeta::load(&ctx.d);
    let mut maps = Vec::new();
    for (id, dir) in &v.plugin_dirs {
        if v.plugin_how(id) == Some(b"mounted") {
            maps.push((
                dir.clone(),
                cat!(box_home(&ctx.d), "/.config/omarchy/plugins/", id),
                cat!("plugin ", id, "'s folder"),
            ));
        }
    }
    for m in &v.mounts {
        let (Some(src), Some(dest)) = (&m.src, &m.dest) else {
            continue;
        };
        if src != dest {
            maps.push((src.clone(), dest.clone(), b"bound at up".to_vec()));
        }
    }
    maps
}

/// The note run_cwd_note says (NAME's box; HOW the command; WORD the path word, DIR the caller's
/// dir; NOREPO a throwaway outside any repo), its control characters as ?: a box whose HOME is
/// /home/sbx.
pub fn cwd_note(name: &[u8], how: &str, word: &[u8], dir: &[u8], norepo: bool) -> Vec<u8> {
    cwd_note_in(name, how, word, dir, norepo, SBX_HOME.as_bytes())
}

/// cwd_note for a box whose HOME is HOME (box_home's, #321).
pub fn cwd_note_in(
    name: &[u8],
    how: &str,
    word: &[u8],
    dir: &[u8],
    norepo: bool,
    home: &[u8],
) -> Vec<u8> {
    let (w, d) = (no_cntrl(word), no_cntrl(dir));
    let wher = if norepo {
        b"is in no repo, so not in this throwaway box".to_vec()
    } else {
        cat!("box '", name, "' does not have")
    };
    let fix = match refuse_src(dir) {
        Some(why) => cat!("a box may not mount it (", why, ")"),
        None => cat!(
            how,
            " --overlay ",
            d,
            " (or --ro-bind, read-only) mounts it"
        ),
    };
    cat!(
        "note: ",
        w,
        " is relative to ",
        d,
        ", which ",
        wher,
        ": the command runs in the box HOME (",
        no_cntrl(home),
        "); ",
        fix
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #478: a shot named in a box's command is on the host: cp it there.
    #[test]
    fn dev_shm_refusal_says_where_ram_is() {
        // (#538: /dev/shm is refused like the rest of /dev; its refusal names /tmp, others don't)
        for p in [&b"/dev/shm"[..], b"/dev/shm/x", b"/dev/shm/x/"] {
            let r = String::from_utf8_lossy(&refuse_path(p, false).unwrap()).into_owned();
            assert!(
                r.contains("inside /dev/") && r.contains("a folder in /tmp is in RAM too"),
                "{r}"
            );
        }
        let r = refuse_path(b"/dev/dri", false).unwrap();
        assert!(!String::from_utf8_lossy(&r).contains("/tmp"));
    }

    /// #587: a drive udisks mounted for us (/run/media/NAME/DRIVE, NAME getpwuid's) may go into a
    /// box; /run/media, /run/media/NAME, another user's drives and the rest of /run may not, nor a
    /// path that climbs out of the drive by `..`, `.` or an empty part.
    #[test]
    fn user_drive_alone_under_run() {
        let me = crate::procfs::user_name(crate::procfs::uid()).expect("a passwd entry");
        let m = |x: &str| cat!("/run/media/", me.as_str(), x);
        for ok in [
            "/d",
            "/d/",
            "/d/repo",
            "/d/a/b/",
            "/user",
            "/user/1000",
            "/seatd.sock",
        ] {
            let p = m(ok);
            assert!(on_user_drive(&p), "{}", String::from_utf8_lossy(&p));
            assert_eq!(
                refuse_path(&p, false),
                None,
                "{}",
                String::from_utf8_lossy(&p)
            );
        }
        let mut no: Vec<Vec<u8>> = [
            "/run",
            "/run/",
            "/run/media",
            "/run/media/",
            "/run/user/1000",
            "/run/dbus",
            "/run/seatd.sock",
            "/run/media/someone-else-x/d/repo",
            "/run/mediax/u/d",
        ]
        .iter()
        .map(|x| x.as_bytes().to_vec())
        .collect();
        no.extend(
            [
                "",
                "/",
                "//d",
                "/./d",
                "/../d",
                "/d/../../../user/1000",
                "/d/..",
                "/d/./x",
                "/d//x",
                "x/d",
            ]
            .iter()
            .map(|x| m(x)),
        );
        for p in no {
            assert!(!on_user_drive(&p), "{}", String::from_utf8_lossy(&p));
            assert!(
                refuse_path(&p, false).is_some(),
                "{}",
                String::from_utf8_lossy(&p)
            );
        }
        // A name that is not a plain one is no one's.
        for name in [&b""[..], b".", b"..", b"a/b"] {
            assert!(!on_drive_of(b"/run/media/a/b/c", name));
        }
        assert!(on_drive_of(b"/run/media/u/d", b"u"));
        assert!(!on_drive_of(b"/run/media/u/d", b"v"));
        // Through a link or `..` on the host: refuse_src resolves first.
        let base = std::env::temp_dir().join(format!("omabox-587-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let l = base.join("l");
        let _ = std::fs::remove_file(&l);
        std::os::unix::fs::symlink(format!("/run/user/{}", crate::procfs::uid()), &l).unwrap();
        assert!(refuse_src(shell::bytes(&l)).is_some());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_shot_named_in_a_box_is_on_the_host() {
        assert_eq!(
            String::from_utf8(shot_on_host_text(b"dev", b"/tmp/omabox-dev-101010-001.png"))
                .unwrap(),
            "note: /tmp/omabox-dev-101010-001.png is a shot, which omabox wrote on the host, not in box 'dev': it needs no box; read or copy it there: cp /tmp/omabox-dev-101010-001.png DEST"
        );
        let mut ctx = Ctx::new(b"run", b"/nonexistent-478".to_vec());
        ctx.d = b"/nonexistent-478/dev".to_vec();
        assert!(is_shot_path(
            &ctx,
            b"/nonexistent-478/omabox-dev-101010-001.png"
        ));
        assert!(!is_shot_path(&ctx, b"/nonexistent-478/gaps.png"));
    }

    proptest::proptest! {
        // S3 (#355): every path at or under HOME's secret stores, ~/.config/omarchy outside plugins/
        // and themes/, the runtime dir and the kernel's trees, and every folder holding one of them
        // (HOME itself, /), is refused as a mount, however it is spelled.
        #[test]
        fn secret_paths_are_refused(
            root in proptest::sample::select(vec![
                ".ssh", ".gnupg", ".local/share/keyrings", ".password-store", ".aws", ".kube",
                ".docker", ".config/gh", ".config/omarchy", ".config/omarchy/hooks", ".claude", ".codex",
                ".npmrc", ".pypirc", ".cargo/credentials.toml", ".config/rclone", ".vault-token",
                ".config/sops", ".config/sops/age", ".config/age", ".config/github-copilot", ".cursor",
                ".docker/config.json", ".kube/config", ".netrc", ".terraform.d",
            ]),
            tail in proptest::collection::vec(proptest::sample::select(vec!["a", "b.c", ".", "x y"]), 0..3),
            slash: bool,
        ) {
            let home = shell::env_or_empty("HOME");
            let mut p = cat!(home, "/", root);
            for t in &tail {
                p = cat!(p, "/", t);
            }
            if slash {
                p.push(b'/');
            }
            proptest::prop_assert!(refuse_src(&p).is_some(), "{:?}", String::from_utf8_lossy(&p));
            proptest::prop_assert!(refuse_src(&home).is_some());
            proptest::prop_assert!(refuse_src(b"/").is_some());
            for sys in ["/run", "/dev/input", "/proc/1", "/sys"] {
                proptest::prop_assert!(refuse_src(sys.as_bytes()).is_some(), "{}", sys);
            }
        }
    }

    // Finding 748: credential stores of registries, cloud CLIs and editors' agents are refused;
    // their neighbours are not.
    #[test]
    fn credential_stores_refused() {
        let h = shell::env_or_empty("HOME");
        for x in [
            ".npmrc",
            ".pypirc",
            ".cargo/credentials",
            ".cargo/credentials.toml",
            ".config/rclone/rclone.conf",
            ".vault-token",
            ".config/sops/age/keys.txt",
            ".config/age/keys.txt",
            ".config/github-copilot/apps.json",
            ".cursor",
            ".docker/config.json",
            ".kube/config",
            ".netrc",
            ".local/share/gnome-keyring",
        ] {
            assert!(refuse_path(&cat!(h, "/", x), false).is_some(), "{x}");
        }
        for x in [
            ".cargo/registry",
            ".npmrc-notes",
            ".config/hypr",
            ".config/rclone-ui",
            ".config/walker",
        ] {
            assert_eq!(refuse_path(&cat!(h, "/", x), false), None, "{x}");
        }
    }

    // Finding 800: browsers' profiles beside the stable one, the Code family, agents' and a
    // messenger's stores, a wallet and the shells' histories are refused, by name or by the start of
    // it; stores moved by their variables too. Their neighbours are not.
    #[test]
    fn store_families_and_variables_refused() {
        shell::with_env(
            &[
                ("HOME", Some("/home/u")),
                ("GNUPGHOME", Some("/home/u/.local/share/gnupg")),
                ("PASSWORD_STORE_DIR", Some("/srv/pass")),
                ("CARGO_HOME", Some("/home/u/.local/share/cargo")),
                ("DOCKER_CONFIG", Some("/home/u/.config/docker")),
                ("KUBECONFIG", Some("/home/u/k/a.yaml:/home/u/k/b.yaml")),
                ("AWS_SHARED_CREDENTIALS_FILE", Some("/home/u/cfg/aws-creds")),
                ("AWS_CONFIG_FILE", Some("/home/u/cfg/aws-config")),
            ],
            || {
                for x in [
                    "/home/u/.config/google-chrome-beta",
                    "/home/u/.config/google-chrome-unstable/Default/Cookies",
                    "/home/u/.config/google-chrome-for-testing",
                    "/home/u/.config/chromium-headless",
                    "/home/u/.config/microsoft-edge-dev",
                    "/home/u/.config/opera",
                    "/home/u/.config/vivaldi-snapshot",
                    "/home/u/.config/Code",
                    "/home/u/.config/Code - OSS/User",
                    "/home/u/.config/VSCodium",
                    "/home/u/.config/cursor",
                    "/home/u/.config/shopify-cli-kit-nodejs",
                    "/home/u/.config/.wrangler",
                    "/home/u/.copilot",
                    "/home/u/.grok",
                    "/home/u/.grokbot/x",
                    "/home/u/.config/Grok Bot/Cookies",
                    "/home/u/.local/share/TelegramDesktop",
                    "/home/u/.local/share/kwalletd",
                    "/home/u/.local/share/pki",
                    "/home/u/.bash_history",
                    "/home/u/.zsh_history",
                    "/home/u/.local/share/fish",
                    "/home/u/.local/share/gnupg/private-keys-v1.d",
                    "/srv/pass/mail.gpg",
                    "/srv",
                    "/home/u/.local/share/cargo/credentials.toml",
                    "/home/u/.config/docker/config.json",
                    "/home/u/k/b.yaml",
                    "/home/u/k",
                    "/home/u/cfg/aws-creds",
                    "/home/u/cfg/aws-config",
                    "/home/u/.config",
                ] {
                    assert!(refuse_path(x.as_bytes(), false).is_some(), "{x}");
                }
                for x in [
                    "/home/u/.config/hypr",
                    "/home/u/.config/google",
                    "/home/u/.config/kitty",
                    "/home/u/.local/share/cargo/registry",
                    "/home/u/k2",
                    "/home/u/.bash_profile",
                    "/srv/other",
                ] {
                    assert_eq!(refuse_path(x.as_bytes(), false), None, "{x}");
                }
            },
        );
    }

    // Finding 799: Omarchy's state folder holds the clipboard history, the GitHub dashboard, the AI
    // usage, agents' accounts and the notifications: refused, and so is a folder that holds them;
    // the look beside them (the current theme, the toggles) is not.
    #[test]
    fn omarchy_state_refused() {
        let h = shell::env_or_empty("HOME");
        for x in [
            ".local/state/omarchy/clipboard-history.json",
            ".local/state/omarchy/clipboard-images/a.png",
            ".local/state/omarchy/github",
            ".local/state/omarchy/ai-usage/x.json",
            ".local/state/omarchy/agents",
            ".local/state/omarchy/agent-accounts",
            ".local/state/omarchy/agent-local",
            ".local/state/omarchy/notifications",
            ".local/state/omarchy",
            ".local/state",
        ] {
            assert!(refuse_path(&cat!(h, "/", x), false).is_some(), "{x}");
        }
        for x in [
            ".local/state/omarchy/current/theme",
            ".local/state/omarchy/toggles/hypr",
            ".local/state/omarchy/clipboard-history.json.txt",
        ] {
            assert_eq!(refuse_path(&cat!(h, "/", x), false), None, "{x}");
            assert_eq!(refuse_path(&cat!(h, "/", x), true), None, "{x}");
        }
    }

    #[test]
    fn lexical_paths() {
        assert_eq!(realpath_ms(b"/a/./b/../c//d/"), Some(b"/a/c/d".to_vec()));
        assert_eq!(realpath_ms(b"/.."), Some(b"/".to_vec()));
        assert_eq!(realpath_ms(b"/"), Some(b"/".to_vec()));
    }

    // readlink_f against GNU's own on links, dangling ones, loops, files with more after them.
    #[test]
    fn readlink_f_as_gnu() {
        let d = std::env::temp_dir().join(format!("omabox-rl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("d")).ok();
        std::fs::write(d.join("f"), b"").ok();
        for (l, t) in [
            ("lf", "f"),
            ("dang", "nope"),
            ("abs", "/tmp/omabox-rl-new.png"),
            ("ld", "d"),
            ("loop1", "loop2"),
            ("loop2", "loop1"),
            ("up", "../"),
        ] {
            std::os::unix::fs::symlink(t, d.join(l)).ok();
        }
        let base = shell::bytes(&d).to_vec();
        for p in [
            "f", "f/", "d/", "ld/x", "ld/x/y", "dang", "dang/", "abs", "abs/x", "nope", "nope/x",
            "lf/x", "loop1", ".", "..", "d/../f", "ld/../f", "lf/", "up/f", "d//./f", "ld/",
        ] {
            let full = cat!(base, "/", p);
            let gnu = crate::sig::command("readlink")
                .arg("-f")
                .arg("--")
                .arg(std::ffi::OsStr::new(
                    std::str::from_utf8(&full).unwrap_or_default(),
                ))
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| strip_nl(&o.stdout));
            assert_eq!(readlink_f(&full), gnu, "{p}");
        }
        assert_eq!(readlink_f(b""), None);
        assert_eq!(readlink_f(b"/root/x"), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn controls_shown_as_question_marks() {
        assert_eq!(no_cntrl(b"a\tb\x1bc"), b"a?b?c");
        assert_eq!(no_cntrl("é\u{85}x".as_bytes()), "é?x".as_bytes());
        assert_eq!(no_cntrl(b"\xffz"), b"\xffz");
    }

    #[test]
    fn path_words() {
        let d = std::env::temp_dir();
        let dir = shell::bytes(&d).to_vec();
        assert_eq!(
            cwd_path_word(&dir, b"/nonexistent", &[b"-x .".to_vec()]),
            Some(b".".to_vec())
        );
        assert_eq!(
            cwd_path_word(&dir, b"/nonexistent", &[b"/abs ~x".to_vec()]),
            None
        );
    }

    // #301: the absolute paths a command names: a word, KEY=VAL's parts, a script's words unquoted.
    #[test]
    fn host_path_words_found() {
        let w = |v: &[&str]| -> Vec<Vec<u8>> { v.iter().map(|x| x.as_bytes().to_vec()).collect() };
        assert_eq!(
            host_path_words(&w(&[
                "env",
                "LD_LIBRARY_PATH=/b/lib:/usr/lib",
                "/tmp/x/app",
                "--conf=/c",
                "rel/x",
                "/tmp/x/app",
            ])),
            w(&["/b/lib", "/usr/lib", "/tmp/x/app", "/c"])
        );
        assert_eq!(
            host_path_words(&w(&[
                "sh",
                "-c",
                "grep -q x \"/r/run-1.log\"; test -s '/h/f'"
            ])),
            w(&["/r/run-1.log", "/h/f"])
        );
        // the command itself is one word, spaces and all; "/" alone is no path
        assert_eq!(host_path_words(&w(&["/a b/c", "/"])), w(&["/a b/c"]));
        // PATH's and XDG_*_DIRS's lists are not looked into: a dir they lack is normal; one path as
        // the value still is, and other lists (PKG_CONFIG_PATH, MOUNT) are split as before
        assert_eq!(
            host_path_words(&w(&[
                "env",
                "PATH=/host/only:/usr/bin",
                "XDG_DATA_DIRS=/x/share:/usr/share",
                "XDG_CONFIG_DIRS=/x/etc",
                "PKG_CONFIG_PATH=/p/lib/pkgconfig:/usr/lib/pkgconfig",
                "MOUNT=/m:/n",
                "app",
            ])),
            w(&[
                "/x/etc",
                "/p/lib/pkgconfig",
                "/usr/lib/pkgconfig",
                "/m",
                "/n"
            ])
        );
        assert_eq!(
            host_path_words(&w(&["sh", "-c", "PATH=/h/bin:/usr/bin app '/h/f'"])),
            w(&["/h/f"])
        );
    }

    // #301: what a host path is in the box: its HOME's and runtime dir's host paths mapped, the box
    // folder unseen, a plugin's or DIR:DEST's mapped, one the box lacks with the mount that gives it.
    #[test]
    fn host_path_said() {
        let maps = vec![
            (
                b"/src/plug".to_vec(),
                b"/home/sbx/.config/omarchy/plugins/p.x".to_vec(),
                b"plugin p.x's folder".to_vec(),
            ),
            (
                b"/nas".to_vec(),
                b"/mnt/nas".to_vec(),
                b"bound at up".to_vec(),
            ),
        ];
        let t = |how: &str, p: &str, in_box: bool, on_host: bool| {
            host_path_text(
                b"B",
                how,
                p.as_bytes(),
                b"/r/omabox/B",
                1000,
                &maps,
                &|_| in_box,
                &|_| on_host,
            )
            .map(|v| String::from_utf8_lossy(&v).into_owned())
        };
        assert_eq!(
            t("down, then up", "/r/omabox/B/home/run-1.log", false, true).as_deref(),
            Some(
                "note: /r/omabox/B/home/run-1.log is box 'B''s HOME as the host has it (omabox path --home): in the box it is /home/sbx/run-1.log"
            )
        );
        assert_eq!(
            t("down, then up", "/r/omabox/B/run/app/s.json", false, true).as_deref(),
            Some(
                "note: /r/omabox/B/run/app/s.json is box 'B''s runtime dir as the host has it (omabox path --run): in the box it is /run/user/1000/app/s.json"
            )
        );
        assert_eq!(
            t("down, then up", "/r/omabox/B/home", false, true).as_deref(),
            Some(
                "note: /r/omabox/B/home is box 'B''s HOME as the host has it (omabox path --home): in the box it is /home/sbx"
            )
        );
        assert_eq!(
            t("down, then up", "/r/omabox/B/box.json", false, true).as_deref(),
            Some(
                "note: /r/omabox/B/box.json is in box 'B''s folder on the host, which the box does not see"
            )
        );
        // (/r/omabox/Bx is another box's: not this one's folder)
        assert_eq!(t("down, then up", "/r/omabox/Bx/f", true, true), None);
        assert_eq!(
            t("down, then up", "/src/plug/bin/h.sh", false, true).as_deref(),
            Some(
                "note: /src/plug/bin/h.sh is in /src/plug, plugin p.x's folder, which box 'B' has at /home/sbx/.config/omarchy/plugins/p.x: in the box it is /home/sbx/.config/omarchy/plugins/p.x/bin/h.sh"
            )
        );
        assert_eq!(
            t("down, then up", "/nas/a", false, true).as_deref(),
            Some(
                "note: /nas/a is in /nas, bound at up, which box 'B' has at /mnt/nas: in the box it is /mnt/nas/a"
            )
        );
        // what the box has at the host's path, or neither has: nothing said
        assert_eq!(t("down, then up", "/usr/bin/true", true, true), None);
        assert_eq!(t("down, then up", "/home/sbx/x", false, false), None);
        let missing = "/nonexistent-301/f";
        assert_eq!(
            t("down, then up", missing, false, true).as_deref(),
            Some(
                "note: /nonexistent-301/f is not in box 'B' (a box sees the repo and what --ro-bind mounts, not /tmp or the rest of HOME): copy it into the box HOME (omabox path --home; /home/sbx in the box), or down, then up --ro-bind /nonexistent-301 mounts it"
            )
        );
        assert_eq!(
            t("run", missing, false, true).as_deref(),
            Some(
                "note: /nonexistent-301/f is not in box 'B' (a box sees the repo and what --ro-bind mounts, not /tmp or the rest of HOME): run --ro-bind /nonexistent-301 mounts it"
            )
        );
        // (/proc is the box's own: /proc/self/fd/0, a command reading its stdin, is not noted)
        assert_eq!(t("run", "/proc/self/fd/0", false, true), None);
        assert_eq!(t("run", "/proc", false, true), None);
        // #480: a folder no box may mount gets no fix, not even a copy into the box HOME
        for how in ["run", "down, then up"] {
            assert_eq!(
                t(how, "/dev/dri/card0", false, true).as_deref(),
                Some(
                    "note: /dev/dri/card0 is not in box 'B', and no box may have it: it is inside /dev/ (secrets or live sockets)"
                )
            );
            // #582: nvidia-modeset is a box's when no NVIDIA card has a screen (#580)
            assert_eq!(
                t(how, "/dev/nvidia-modeset", false, true).as_deref(),
                Some(
                    "note: /dev/nvidia-modeset is not in box 'B': a box on an NVIDIA GPU gets it only when it starts with no screen connected to any NVIDIA card"
                )
            );
            // (a clean chroot, where a package's check() runs this, has no /run/dbus: then it is its
            // parent /run that is refused, for the first thing the list has in it)
            let r = t(how, "/run/dbus", false, true).unwrap_or_default();
            let bus = "note: /run/dbus is not in box 'B', and no box may have it: it is inside /run/ (secrets or live sockets)";
            assert!(
                r.starts_with(bus) || !std::path::Path::new("/run/dbus").is_dir(),
                "{r}"
            );
            assert!(
                r.starts_with("note: /run/dbus is not in box 'B', and no box may have it: it ")
                    && r.ends_with(
                        "; a box has a session bus of its own (up --polkit gives it a polkit agent)"
                    ),
                "{r}"
            );
        }
    }

    // #687: a path neither has, in a folder only the host has.
    #[test]
    fn new_path_said() {
        let dir = std::env::temp_dir().join(format!("omabox-npt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ds = dir.display().to_string();
        let on_host = |p: &[u8]| shell::path(p).exists();
        let t = |p: &str, in_box: bool| {
            new_path_text(b"B", p.as_bytes(), b"/home/sbx", &|_| in_box, &on_host)
                .map(|v| String::from_utf8_lossy(&v).into_owned())
        };
        assert_eq!(
            t(&format!("{ds}/new.log"), false),
            Some(format!(
                "note: {ds}/new.log is not in box 'B', nor is its folder {ds}, which is the host's: a file the command is to write goes in the box HOME (omabox path --home; /home/sbx in the box)"
            ))
        );
        assert_eq!(t(&format!("{ds}/new.log"), true), None);
        // (there on the host: host_path_text's; no folder there; the root's; /proc's own)
        assert_eq!(t(&ds, false), None);
        assert_eq!(t(&format!("{ds}/none/new.log"), false), None);
        assert_eq!(t("/new-687.log", false), None);
        assert_eq!(t("/proc/self/new-687", false), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // #321: a desk box's HOME is at your HOME's path: its host folder maps to that path, a path of
    // yours there that the box does not have as yours is said to be the box HOME's, never taken as
    // the same; a plugin's place is in that HOME.
    #[test]
    fn host_path_said_desk() {
        let h = std::env::temp_dir().join(format!("omabox-hpd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&h);
        let d = h.join(".cache/omabox/B");
        std::fs::create_dir_all(&d).unwrap();
        let (hs, ds) = (h.display().to_string(), d.display().to_string());
        let j = serde_json::json!({"desktop": "desk", "home": hs, "plugin_dirs": {"p.x": "/src/plug"},
            "plugin_via": {"p.x": "mounted"}});
        std::fs::write(d.join("box.json"), j.to_string()).unwrap();
        let t = |how: &str, p: &str, in_box: bool, on_host: bool| {
            host_path_text(
                b"B",
                how,
                p.as_bytes(),
                ds.as_bytes(),
                1000,
                &[],
                &|_| in_box,
                &|_| on_host,
            )
            .map(|v| String::from_utf8_lossy(&v).into_owned())
        };
        assert_eq!(
            t(
                "down, then up",
                &format!("{ds}/home/run-1.log"),
                false,
                true
            ),
            Some(format!(
                "note: {ds}/home/run-1.log is box 'B''s HOME as the host has it (omabox path --home): in the box it is {hs}/run-1.log"
            ))
        );
        // (the box's folder is under that HOME on the host: still its folder, not the box HOME)
        assert_eq!(
            t("down, then up", &format!("{ds}/box.json"), true, true),
            Some(format!(
                "note: {ds}/box.json is in box 'B''s folder on the host, which the box does not see"
            ))
        );
        let p = format!("{hs}/notes/a.txt");
        assert_eq!(
            t("down, then up", &p, false, true),
            Some(format!(
                "note: {p} is in your HOME, which box 'B' does not have: in the box that path is the box HOME's, not yours (on the host: omabox path --home): copy it there, or down, then up --ro-bind {hs}/notes mounts it"
            ))
        );
        assert_eq!(
            t("run", &p, false, true),
            Some(format!(
                "note: {p} is in your HOME, which box 'B' does not have: in the box that path is the box HOME's, not yours (on the host: omabox path --home): run --ro-bind {hs}/notes mounts it"
            ))
        );
        // the same file in the box (the repo, a --ro-bind), or the box's own where you have none
        assert_eq!(t("run", &p, true, true), None);
        assert_eq!(t("run", &p, false, false), None);
        // outside that HOME: as any box's, with its HOME's path in the fix
        assert_eq!(
            t("down, then up", "/nonexistent-321/f", false, true),
            Some(format!(
                "note: /nonexistent-321/f is not in box 'B' (a box sees the repo and what --ro-bind mounts, not /tmp or the rest of HOME): copy it into the box HOME (omabox path --home; {hs} in the box), or down, then up --ro-bind /nonexistent-321 mounts it"
            ))
        );
        let mut ctx = Ctx::new(b"run", Vec::new());
        ctx.d = ds.as_bytes().to_vec();
        assert_eq!(
            box_maps(&ctx),
            vec![(
                b"/src/plug".to_vec(),
                format!("{hs}/.config/omarchy/plugins/p.x").into_bytes(),
                b"plugin p.x's folder".to_vec()
            )]
        );
        let n = cwd_note_in(b"B", "run", b"f", b"/x", false, hs.as_bytes());
        assert!(
            String::from_utf8_lossy(&n).contains(&format!("runs in the box HOME ({hs}); ")),
            "{}",
            String::from_utf8_lossy(&n)
        );
        assert_eq!(
            cwd_note(b"B", "run", b"f", b"/x", false),
            cwd_note_in(b"B", "run", b"f", b"/x", false, b"/home/sbx")
        );
        let _ = std::fs::remove_dir_all(&h);
    }
}
