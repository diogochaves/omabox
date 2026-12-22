//! Whether a newer omabox is out (#605), for `omabox doctor`, asked only once the user turned it on
//! (`omabox config update-check on`): omabox contacts nothing they did not ask it to. Off, doctor
//! says where the releases are, since a package installed by hand is in no repository and no system
//! update ever brings the next one. On: one HEAD request to the releases page of omabox's repository on GitHub, which answers with
//! where the latest release is: no API (its limit is per address), nothing sent but the request
//! (curl's own config unread, a User-Agent that says `omabox` and no version). Asked at most once a
//! day (an hour after one that failed), the answer kept in the state dir; no network, no curl or an
//! answer that is not a release's address is no answer, and nothing is said.

use crate::cat;
use crate::shell;
use std::process::Stdio;

pub const PAGE: &str = "https://github.com/diogochaves/omabox/releases";
const DAY: u64 = 86400;
const HOUR: u64 = 3600;

/// X.Y.Z in digits, short: the only answer taken (it is printed, and becomes a file's name in a fix).
fn version(v: &[u8]) -> Option<String> {
    let v = std::str::from_utf8(v).ok()?;
    let parts: Vec<&str> = v.split('.').collect();
    (parts.len() == 3
        && parts
            .iter()
            .all(|p| (1..=5).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_digit())))
    .then(|| v.to_string())
}

/// The version in the address GitHub's `releases/latest` leads to.
fn of_redirect(to: &[u8]) -> Option<String> {
    version(to.strip_prefix(format!("{PAGE}/tag/v").as_bytes())?)
}

/// GitHub asked, 3 s at most.
fn ask() -> Option<String> {
    let mut c = crate::sig::command("curl");
    c.args([
        "-qsI",
        "--proto",
        "=https",
        "--connect-timeout",
        "2",
        "--max-time",
        "3",
        "-A",
        "omabox",
        "-o",
        "/dev/null",
        "-w",
        "%{redirect_url}",
        "--",
    ])
    .arg(format!("{PAGE}/latest"))
    .stdin(Stdio::null())
    .stderr(Stdio::null());
    match crate::sig::run_output(c) {
        Ok((0, o)) => of_redirect(&o),
        _ => None,
    }
}

/// What is kept: `NEXT VERSION`, when to ask again (seconds since the epoch) and the last answer
/// (none yet: `-`).
fn parse(text: &[u8]) -> (u64, Option<String>) {
    let mut w = text
        .split(u8::is_ascii_whitespace)
        .filter(|w| !w.is_empty());
    let next = w
        .next()
        .and_then(|n| std::str::from_utf8(n).ok()?.parse().ok())
        .unwrap_or(0);
    (next, w.next().and_then(version))
}

/// The latest release at NOW: the kept answer until it is time to ask again, then ASK's. One that
/// fails leaves the kept one standing: a release that was out still is. A time further off than a
/// day (a clock set back) is not waited for.
fn latest_at(file: &[u8], now: u64, ask: impl FnOnce() -> Option<String>) -> Option<String> {
    let (next, kept) = parse(&std::fs::read(shell::path(file)).unwrap_or_default());
    if now < next && next <= now + DAY {
        return kept;
    }
    let got = ask();
    let next = now + if got.is_some() { DAY } else { HOUR };
    let v = got.or(kept);
    keep(file, &format!("{next} {}\n", v.as_deref().unwrap_or("-")));
    v
}

/// Written whole or not at all; a state dir that cannot be written only means asking again.
fn keep(file: &[u8], text: &str) {
    if let Some(d) = shell::path(file).parent() {
        let _ = std::fs::create_dir_all(d);
    }
    // (not shell::mktemp_in, which says why it could not: here that is nobody's news)
    let tmp = cat!(file, ".", std::process::id().to_string());
    if std::fs::write(shell::path(&tmp), text).is_err()
        || std::fs::rename(shell::path(&tmp), shell::path(file)).is_err()
    {
        let _ = std::fs::remove_file(shell::path(&tmp));
    }
}

/// Whether the user turned the check on.
pub fn on() -> bool {
    crate::conf::get(b"update-check") == b"on"
}

/// The latest release of omabox; None when it is not known, or the check is not on.
pub fn latest() -> Option<String> {
    if !on() {
        return None;
    }
    let state = shell::env("XDG_STATE_HOME")
        .filter(|v| v.starts_with(b"/"))
        .or_else(|| {
            shell::env("HOME")
                .filter(|h| h.starts_with(b"/"))
                .map(|h| cat!(h, "/.local/state"))
        })?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    latest_at(&cat!(state, "/omabox/latest-release"), now, ask)
}

/// How this omabox was installed, which is how it is updated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// A git checkout.
    Checkout,
    /// A git worktree of one.
    Worktree,
    /// A release's tarball unpacked, install.sh run in it.
    Tarball,
    /// A package a pacman repository here carries.
    Repo,
    /// A package of pacman's that no repository carries: the release's, or one built from a recipe.
    Package,
    /// Under /usr, and not pacman's.
    System,
}

/// ROOT's, asking pacman (read only) for one under /usr.
pub fn how(root: &[u8]) -> How {
    let pacman = |args: &[&str]| -> Option<Vec<u8>> {
        let mut c = crate::sig::command("pacman");
        c.args(args)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        match crate::sig::run_output(c) {
            Ok((0, o)) => Some(shell::subst(&o)),
            _ => None,
        }
    };
    if root.starts_with(b"/usr/") {
        let file = String::from_utf8_lossy(&cat!(root, "/VERSION")).into_owned();
        return match pacman(&["-Qqo", &file]) {
            None => How::System,
            Some(p) => match pacman(&["-Si", "--", &String::from_utf8_lossy(&p)]) {
                Some(_) => How::Repo,
                None => How::Package,
            },
        };
    }
    let git = shell::path(&cat!(root, "/.git"));
    if git.is_file() {
        How::Worktree
    } else if git.exists() {
        How::Checkout
    } else {
        How::Tarball
    }
}

/// The lines that bring version V to an omabox at ROOT installed as HOW.
pub fn update_lines(how: How, v: &str, root: &str, omarchy: bool) -> Vec<String> {
    let page = format!("{PAGE}/tag/v{v}");
    let own = |s: String| vec![s];
    match how {
        How::Checkout => own(format!("cd {root} && git pull && ./install.sh")),
        How::Worktree => own(
            "this omabox is a git worktree's: git pull && ./install.sh in its main checkout".into(),
        ),
        How::Tarball => own(format!(
            "download omabox-{v}.tar.gz from {page}, unpack it in a folder you keep and run its ./install.sh"
        )),
        How::Repo => own(format!(
            "{}, once your repository has {v}",
            if omarchy {
                "omarchy update"
            } else {
                "sudo pacman -Syu"
            }
        )),
        How::Package => {
            let f = format!("omabox-{v}-1-x86_64.pkg.tar.zst");
            let get = format!("{PAGE}/download/v{v}");
            vec![
                format!("in an empty folder: curl -fLO {get}/{f} -O {get}/SHA256SUMS"),
                format!("sha256sum -c --ignore-missing SHA256SUMS && sudo pacman -U ./{f}"),
            ]
        }
        How::System => own(format!(
            "your distribution's package manager, once it has {v} ({page})"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_releases_address_is_an_answer() {
        let r = |s: &str| of_redirect(s.as_bytes());
        assert_eq!(
            r("https://github.com/diogochaves/omabox/releases/tag/v1.17.0").as_deref(),
            Some("1.17.0")
        );
        for bad in [
            "",
            "https://github.com/diogochaves/omabox/releases",
            "https://github.com/diogochaves/omabox/releases/tag/1.17.0",
            "https://github.com/diogochaves/omabox/releases/tag/v1.17",
            "https://github.com/diogochaves/omabox/releases/tag/v1.17.0-rc1",
            "https://github.com/diogochaves/omabox/releases/tag/v1.17.0\u{1b}[2J",
            "https://github.com/diogochaves/omabox/releases/tag/v1.17.000000",
            "https://github.com/login?to=/tag/v1.17.0",
            "http://portal.example/releases/tag/v1.17.0",
        ] {
            assert_eq!(r(bad), None, "{bad}");
        }
    }

    #[test]
    fn asked_once_a_day_and_an_hour_after_a_failure() {
        let d = std::env::temp_dir().join(format!("omabox-newer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let f = shell::bytes(&d.join("omabox/latest-release")).to_vec();
        let asked = std::cell::Cell::new(0);
        let at = |now: u64, a: Option<&str>| {
            latest_at(&f, now, || {
                asked.set(asked.get() + 1);
                a.map(str::to_string)
            })
        };
        let t = 1_800_000_000;
        // no network and nothing kept: no answer, asked again only an hour later
        assert_eq!(at(t, None), None);
        assert_eq!(at(t + HOUR - 1, Some("1.0.0")), None);
        assert_eq!(asked.get(), 1);
        assert_eq!(at(t + HOUR, Some("1.17.0")).as_deref(), Some("1.17.0"));
        // kept for a day
        let t = t + HOUR;
        assert_eq!(at(t + DAY - 1, Some("9.9.9")).as_deref(), Some("1.17.0"));
        assert_eq!(asked.get(), 2);
        // then a failure leaves the kept one
        assert_eq!(at(t + DAY, None).as_deref(), Some("1.17.0"));
        assert_eq!(asked.get(), 3);
        // a clock set back does not stop the question for years; nor does a file of anything else
        assert_eq!(at(t - 9 * DAY, Some("1.18.0")).as_deref(), Some("1.18.0"));
        std::fs::write(shell::path(&f), "99999999999999999999 \u{1b}[2J").unwrap();
        assert_eq!(at(t, None), None);
        assert_eq!(asked.get(), 5);
        // no folder it can write: the answer all the same
        assert_eq!(
            latest_at(b"/proc/omabox/x", t, || Some("1.2.3".into())).as_deref(),
            Some("1.2.3")
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn how_it_is_updated() {
        let d = std::env::temp_dir().join(format!("omabox-how-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let root = shell::bytes(&d).to_vec();
        assert_eq!(how(&root), How::Tarball);
        std::fs::write(d.join(".git"), "gitdir: /x\n").unwrap();
        assert_eq!(how(&root), How::Worktree);
        std::fs::remove_file(d.join(".git")).unwrap();
        std::fs::create_dir(d.join(".git")).unwrap();
        assert_eq!(how(&root), How::Checkout);
        std::fs::remove_dir_all(&d).unwrap();

        let l = |h, o| update_lines(h, "1.17.0", "/src/omabox", o).join("\n");
        assert_eq!(
            l(How::Checkout, true),
            "cd /src/omabox && git pull && ./install.sh"
        );
        assert_eq!(
            l(How::Repo, true),
            "omarchy update, once your repository has 1.17.0"
        );
        assert_eq!(
            l(How::Repo, false),
            "sudo pacman -Syu, once your repository has 1.17.0"
        );
        assert_eq!(
            l(How::Package, true),
            "in an empty folder: curl -fLO https://github.com/diogochaves/omabox/releases/download/v1.17.0/omabox-1.17.0-1-x86_64.pkg.tar.zst -O https://github.com/diogochaves/omabox/releases/download/v1.17.0/SHA256SUMS\nsha256sum -c --ignore-missing SHA256SUMS && sudo pacman -U ./omabox-1.17.0-1-x86_64.pkg.tar.zst"
        );
    }
}
