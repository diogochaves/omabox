//! `omabox aur build NAME` (#558, findings 900-902): an AUR package built inside a box, never on the
//! host, and offered to `up --pkg aur/NAME`. The host side only fetches and reads: the AUR's git
//! repository (into the user's cache, $HOMES/.pkg/aur/git/NAME), its `.SRCINFO` (read as data: the
//! PKGBUILD is never sourced or run here), and the sources `.SRCINFO` lists (https and http files,
//! git+https repositories, from hosts named by name). The build is makepkg as the box's user in a
//! plain box with no network (`--net isolated`), its build dependencies laid over the box's /usr by
//! `--pkg`; makepkg checks the recipe's checksums. What it makes is copied out of the box's HOME
//! into $HOMES/.pkg/aur/built/NAME with a record: built by omabox from the AUR at commit C, unsigned.
//! `--pkg` takes it only as `aur/NAME`, never in place of a repository package (SECURITY.md S11).

use crate::cat;
use crate::shell;

/// The AUR's git server: one repository per package base.
pub const AUR: &str = "https://aur.archlinux.org";
/// The record's first line: what wrote it, and its form.
const RECORD_HEAD: &[u8] = b"omabox-aur 1";
/// The tree prefix of an AUR build in the package cache's roots (`~` is in no package name).
pub const TREE_PREFIX: &str = "aur~";

/// $HOMES/.pkg/aur: the AUR half of the package cache.
pub fn root() -> Vec<u8> {
    cat!(crate::pkg::cache(), "/aur")
}

/// Where NAME's recipe is cloned, built, and kept once built.
pub fn git_dir(name: &[u8]) -> Vec<u8> {
    cat!(root(), "/git/", name)
}
pub fn build_dir(name: &[u8]) -> Vec<u8> {
    cat!(root(), "/build/", name)
}
pub fn built_dir(name: &[u8]) -> Vec<u8> {
    cat!(root(), "/built/", name)
}

/// An AUR package base's name: what the AUR takes (letters, digits, `@._+-`, not starting with `-`
/// or `.`), at most 100 bytes.
pub fn name_ok(n: &[u8]) -> bool {
    !n.is_empty() && n.len() <= 100 && !n.contains(&b'/') && crate::pkg::name_ok(n)
}

/// A commit as `--reviewed` takes it: the 40 hex digits `aur build` printed.
pub fn commit_ok(c: &[u8]) -> bool {
    c.len() == 40
        && c.iter()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// What `.SRCINFO` says of a recipe, for this machine's architecture.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SrcInfo {
    pub pkgbase: Vec<u8>,
    /// `[epoch:]pkgver-pkgrel`, as the package's .PKGINFO will say it.
    pub version: Vec<u8>,
    pub arch: Vec<Vec<u8>>,
    pub pkgnames: Vec<Vec<u8>>,
    /// The base's and every package's depends, then makedepends and checkdepends (each once).
    pub depends: Vec<Vec<u8>>,
    pub makedepends: Vec<Vec<u8>>,
    pub checkdepends: Vec<Vec<u8>>,
    /// `source` and `source_ARCH`, as written.
    pub sources: Vec<Vec<u8>>,
    pub validpgpkeys: Vec<Vec<u8>>,
}

impl SrcInfo {
    /// Every dependency the build needs present: depends, makedepends, checkdepends, each once.
    pub fn build_needs(&self) -> Vec<Vec<u8>> {
        let mut v: Vec<Vec<u8>> = Vec::new();
        for d in self
            .depends
            .iter()
            .chain(&self.makedepends)
            .chain(&self.checkdepends)
        {
            if !v.contains(d) {
                v.push(d.clone());
            }
        }
        v
    }
}

/// `.SRCINFO`'s text read for ARCH (`x86_64`): Err says what is wrong with it. Never the PKGBUILD:
/// `.SRCINFO` is the AUR's own data file, written by `makepkg --printsrcinfo` when it was pushed.
pub fn parse_srcinfo(text: &[u8], arch: &[u8]) -> Result<SrcInfo, Vec<u8>> {
    let mut s = SrcInfo::default();
    let (mut ver, mut rel, mut epoch) = (Vec::new(), Vec::new(), Vec::new());
    let mut in_base = false;
    let push = |v: &mut Vec<Vec<u8>>, x: &[u8]| {
        if !x.is_empty() && !v.iter().any(|y| y == x) {
            v.push(x.to_vec());
        }
    };
    for l in text.split(|&c| c == b'\n') {
        let l = l.trim_ascii();
        if l.is_empty() || l.starts_with(b"#") {
            continue;
        }
        let Some(eq) = l.iter().position(|&c| c == b'=') else {
            return Err(cat!(".SRCINFO has a line omabox cannot read: ", l));
        };
        let key = l[..eq].trim_ascii();
        let val = l[eq + 1..].trim_ascii();
        if val.iter().any(|&c| c < 0x20) {
            return Err(cat!(".SRCINFO has a control character in ", key));
        }
        // (an arch-specific key counts for this machine's arch only)
        let base_key = match key.iter().position(|&c| c == b'_') {
            Some(i) if &key[i + 1..] == arch => &key[..i],
            Some(i)
                if matches!(
                    &key[..i],
                    b"depends" | b"makedepends" | b"checkdepends" | b"source"
                ) =>
            {
                continue;
            }
            _ => key,
        };
        match base_key {
            b"pkgbase" => {
                if !s.pkgbase.is_empty() {
                    return Err(b".SRCINFO names two package bases".to_vec());
                }
                s.pkgbase = val.to_vec();
                in_base = true;
            }
            b"pkgname" => {
                if !crate::pkg::name_ok(val) || val.contains(&b'/') {
                    return Err(cat!(".SRCINFO names a package omabox cannot take: ", val));
                }
                push(&mut s.pkgnames, val);
                in_base = false;
            }
            b"pkgver" if in_base => ver = val.to_vec(),
            b"pkgrel" if in_base => rel = val.to_vec(),
            b"epoch" if in_base => epoch = val.to_vec(),
            b"arch" if in_base => push(&mut s.arch, val),
            b"depends" => push(&mut s.depends, val),
            b"makedepends" => push(&mut s.makedepends, val),
            b"checkdepends" => push(&mut s.checkdepends, val),
            b"source" if in_base => s.sources.push(val.to_vec()),
            b"validpgpkeys" => push(&mut s.validpgpkeys, val),
            _ => {}
        }
    }
    if s.pkgbase.is_empty() || ver.is_empty() || rel.is_empty() || s.pkgnames.is_empty() {
        return Err(
            b".SRCINFO lacks its pkgbase, pkgver, pkgrel or a pkgname (not a recipe omabox can read)"
                .to_vec(),
        );
    }
    let ok_ver = |v: &[u8]| {
        v.iter()
            .all(|&c| c.is_ascii_alphanumeric() || b"._+~".contains(&c))
    };
    if !ok_ver(&ver) || !ok_ver(&rel) || !epoch.iter().all(u8::is_ascii_digit) {
        return Err(cat!(
            ".SRCINFO has a version omabox cannot take: ",
            epoch,
            if epoch.is_empty() { "" } else { ":" },
            ver,
            "-",
            rel
        ));
    }
    s.version = if epoch.is_empty() || epoch == b"0" {
        cat!(ver, "-", rel)
    } else {
        cat!(epoch, ":", ver, "-", rel)
    };
    if !s.arch.iter().any(|a| a == b"any" || a == arch) {
        return Err(cat!(
            s.pkgbase,
            " is built for ",
            s.arch.join(&b", "[..]),
            ", not this machine's ",
            arch
        ));
    }
    Ok(s)
}

/// A dependency's package name: `foo>=1.2` is foo.
pub fn dep_name(d: &[u8]) -> &[u8] {
    let i = d
        .iter()
        .position(|&c| b"<>=".contains(&c))
        .unwrap_or(d.len());
    &d[..i]
}

/// One source of a recipe as omabox gets it for the box.
#[derive(Clone, Debug, PartialEq)]
pub enum Src {
    /// A file in the recipe's own repository (nothing fetched).
    Local(Vec<u8>),
    /// A file fetched with curl to NAME.
    File { name: Vec<u8>, url: Vec<u8> },
    /// A git repository cloned as makepkg does (`git clone --mirror`) to NAME; PIN its fragment
    /// (`commit=...`, `tag=...`), empty when the recipe builds whatever the repository has then.
    Git {
        name: Vec<u8>,
        url: Vec<u8>,
        pin: Vec<u8>,
    },
}

impl Src {
    /// The line the review shows for it.
    pub fn said(&self) -> Vec<u8> {
        match self {
            Src::Local(n) => cat!(n, " (in the recipe)"),
            Src::File { name, url } => cat!(url, " (as ", name, ")"),
            Src::Git { name, url, pin } if pin.is_empty() => cat!(
                "git ",
                url,
                " (as ",
                name,
                "; no commit or tag: the code built is whatever it has then, which the PKGBUILD does not pin)"
            ),
            Src::Git { name, url, pin } => cat!("git ", url, " at ", pin, " (as ", name, ")"),
        }
    }
}

/// The host of URL (after `scheme://`, before the path), refused when it is not a name on the
/// internet: an address (the host's own services, the LAN), a single-label or local name, a port of
/// its own or a login in it.
pub fn host_ok(url: &[u8]) -> Result<(), Vec<u8>> {
    let rest = url
        .windows(3)
        .position(|w| w == b"://")
        .map_or(url, |i| &url[i + 3..]);
    let end = rest
        .iter()
        .position(|&c| b"/?#".contains(&c))
        .unwrap_or(rest.len());
    let host = &rest[..end];
    let refuse = |why: &str| Err(cat!("a source from ", host, ": ", why, " (", url, ")"));
    if host.contains(&b'@') {
        return refuse("a login in its URL is not fetched");
    }
    let name = match host.iter().rposition(|&c| c == b':') {
        Some(i) if host[i + 1..].iter().all(u8::is_ascii_digit) && !host.starts_with(b"[") => {
            &host[..i]
        }
        _ => host,
    };
    let lower = name.to_ascii_lowercase();
    let is_addr = name.starts_with(b"[")
        || (!name.is_empty() && name.iter().all(|&c| c.is_ascii_digit() || c == b'.'));
    if name.is_empty()
        || is_addr
        || !name.contains(&b'.')
        || lower.ends_with(b".localhost")
        || lower.ends_with(b".local")
        || lower.ends_with(b".internal")
        || !name
            .iter()
            .all(|&c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
    {
        return refuse(
            "omabox fetches sources only from hosts named on the internet, never an address, a local or single-label name",
        );
    }
    Ok(())
}

/// A file name makepkg would look for in the build folder: one part, not hidden.
fn file_name_ok(n: &[u8]) -> bool {
    !n.is_empty() && !n.contains(&b'/') && !n.starts_with(b".") && !n.iter().any(|&c| c < 0x20)
}

/// One `source` entry read as makepkg reads it (libmakepkg's get_filename, get_url, get_protocol),
/// refused when it is not one omabox fetches: https and http files, git+https repositories.
pub fn plan_source(entry: &[u8]) -> Result<Src, Vec<u8>> {
    let (named, url) = match entry.windows(2).position(|w| w == b"::") {
        Some(i) => (Some(&entry[..i]), &entry[i + 2..]),
        None => (None, entry),
    };
    let Some(sep) = url.windows(3).position(|w| w == b"://") else {
        // (a file of the recipe's own: makepkg finds it in the folder, nothing is fetched)
        if !file_name_ok(entry) {
            return Err(cat!("a source omabox cannot take: ", entry));
        }
        return Ok(Src::Local(entry.to_vec()));
    };
    let proto = &url[..sep];
    let last = |s: &[u8]| s.rsplit(|&c| c == b'/').next().unwrap_or(s).to_vec();
    match proto {
        b"https" | b"http" => {
            let name = last(named.unwrap_or(url));
            if !file_name_ok(&name) {
                return Err(cat!("a source whose file name omabox cannot take: ", entry));
            }
            host_ok(url)?;
            Ok(Src::File {
                name,
                url: url.to_vec(),
            })
        }
        b"git+https" => {
            let pin = url
                .iter()
                .position(|&c| c == b'#')
                .map(|i| {
                    let f = &url[i + 1..];
                    f[..f.iter().position(|&c| c == b'?').unwrap_or(f.len())].to_vec()
                })
                .filter(|f| f.starts_with(b"commit=") || f.starts_with(b"tag="))
                .unwrap_or_default();
            let mut u = &url[4..];
            for c in *b"#?" {
                if let Some(i) = u.iter().position(|&x| x == c) {
                    u = &u[..i];
                }
            }
            let mut name = last(named.unwrap_or(url));
            for c in *b"#?" {
                if let Some(i) = name.iter().position(|&x| x == c) {
                    name.truncate(i);
                }
            }
            if let Some(n) = name.strip_suffix(b".git") {
                name = n.to_vec();
            }
            if !file_name_ok(&name) {
                return Err(cat!(
                    "a source whose folder name omabox cannot take: ",
                    entry
                ));
            }
            host_ok(u)?;
            Ok(Src::Git {
                name,
                url: u.to_vec(),
                pin,
            })
        }
        _ => Err(cat!(
            "a source omabox does not fetch (https and http files, git+https repositories only): ",
            entry
        )),
    }
}

/// A recipe's sources planned, each once by its name; Err: the first one refused.
pub fn plan_sources(s: &SrcInfo) -> Result<Vec<Src>, Vec<u8>> {
    let mut v: Vec<Src> = Vec::new();
    let key = |x: &Src| match x {
        Src::Local(n) | Src::File { name: n, .. } | Src::Git { name: n, .. } => n.clone(),
    };
    for e in &s.sources {
        let p = plan_source(e)?;
        if let Some(have) = v.iter().find(|x| key(x) == key(&p)) {
            if *have != p {
                return Err(cat!("two sources under one name: ", key(&p)));
            }
            continue;
        }
        v.push(p);
    }
    Ok(v)
}

/// `git` with nothing of the user's: no global or system config (no credential helper, no
/// insteadOf), no prompt, no hooks, https only.
pub fn git() -> std::process::Command {
    let mut c = crate::sig::command("git");
    c.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "/bin/false")
        .env("SSH_ASKPASS", "/bin/false")
        .env("LC_ALL", "C")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .args([
            "-c",
            "protocol.allow=never",
            "-c",
            "protocol.https.allow=always",
            "-c",
            "credential.helper=",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.symlinks=false",
            "-c",
            "core.fsmonitor=false",
        ])
        .stdin(std::process::Stdio::null());
    c
}

/// `git ARGS` in DIR: its stdout, or Err with its stderr's last line.
pub fn git_out(dir: &[u8], args: &[&[u8]]) -> Result<Vec<u8>, Vec<u8>> {
    let mut c = git();
    c.arg("-C").arg(shell::path(dir));
    c.args(args.iter().map(|a| shell::path(a).as_os_str().to_owned()));
    c.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let r = crate::sig::run_child(c, false, |ch| {
        let mut out = Vec::new();
        let mut err = Vec::new();
        if let Some(mut o) = ch.stdout.take() {
            let _ = std::io::Read::read_to_end(&mut o, &mut out);
        }
        if let Some(mut e) = ch.stderr.take() {
            let _ = std::io::Read::read_to_end(&mut e, &mut err);
        }
        (out, err)
    });
    match r {
        Ok(((out, _), (0, _))) => Ok(out),
        Ok(((_, err), _)) => Err(String::from_utf8_lossy(&err)
            .lines()
            .rfind(|l| !l.trim().is_empty())
            .unwrap_or("git failed")
            .as_bytes()
            .to_vec()),
        Err(e) => Err(cat!("cannot run git: ", e.to_string())),
    }
}

/// The recipe's files at COMMIT refused when one is a link or a submodule (the host reads and copies
/// them: a link could lead out of the recipe).
pub fn tree_ok(ls_tree: &[u8]) -> Result<(), Vec<u8>> {
    for l in ls_tree.split(|&c| c == b'\n').filter(|l| !l.is_empty()) {
        let mode = l.split(|&c| c == b' ').next().unwrap_or_default();
        let path = l
            .iter()
            .position(|&c| c == b'\t')
            .map_or(&b""[..], |i| &l[i + 1..]);
        if mode == b"120000" {
            return Err(cat!(
                "the recipe has a link, ",
                path,
                " (refused: the host copies its files)"
            ));
        }
        if mode == b"160000" {
            return Err(cat!("the recipe has a submodule, ", path));
        }
    }
    Ok(())
}

/// `pacman -T DEPS` as the user (it reads the local database only): the dependencies the host lacks.
pub fn host_lacks(deps: &[Vec<u8>]) -> Result<Vec<Vec<u8>>, Vec<u8>> {
    if deps.is_empty() {
        return Ok(Vec::new());
    }
    let mut c = crate::sig::command("pacman");
    c.arg("-T")
        .arg("--")
        .args(deps.iter().map(|d| shell::path(d).as_os_str().to_owned()))
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    match crate::sig::run_output(c) {
        Ok((0 | 127, out)) => Ok(out
            .split(|&c| c == b'\n')
            .filter(|l| !l.is_empty())
            .map(<[u8]>::to_vec)
            .collect()),
        Ok((rc, _)) => Err(cat!("pacman -T failed (status ", rc.to_string(), ")")),
        Err(e) => Err(cat!("cannot run pacman: ", e.to_string())),
    }
}

/// Of NAMES, the ones in none of pacman's repositories (AUR packages, or typos): `pacman -Sp`'s
/// "target not found" lines, as the user.
pub fn in_no_repo(names: &[Vec<u8>]) -> Result<Vec<Vec<u8>>, Vec<u8>> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let mut c = crate::sig::command("pacman");
    c.args(["-Sp", "--noconfirm", "--print-format", "%n", "--"])
        .args(names.iter().map(|n| shell::path(n).as_os_str().to_owned()))
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null());
    match crate::sig::run_stderr(c) {
        Ok((0, _)) => Ok(Vec::new()),
        Ok((_, err)) => {
            let v: Vec<Vec<u8>> = err
                .split(|&c| c == b'\n')
                .filter_map(|l| l.strip_prefix(b"error: target not found: ".as_slice()))
                .map(|n| n.trim_ascii().to_vec())
                .collect();
            if v.is_empty() {
                Err(crate::pkg::pacman_refusal(&err))
            } else {
                Ok(v)
            }
        }
        Err(e) => Err(cat!("cannot run pacman: ", e.to_string())),
    }
}

/// What omabox built and keeps: the record beside the package file in built/NAME.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Built {
    pub name: Vec<u8>,
    pub pkgbase: Vec<u8>,
    pub version: Vec<u8>,
    pub commit: Vec<u8>,
    pub file: Vec<u8>,
    pub sha256: Vec<u8>,
    pub built: Vec<u8>,
    pub provides: Vec<Vec<u8>>,
    pub depends: Vec<Vec<u8>>,
}

impl Built {
    /// The record's text: what built it, from where, at which commit, and that it is unsigned.
    pub fn text(&self) -> Vec<u8> {
        let mut t = cat!(
            RECORD_HEAD,
            "\nname ",
            self.name,
            "\npkgbase ",
            self.pkgbase,
            "\nversion ",
            self.version,
            "\nfrom ",
            AUR,
            "/",
            self.pkgbase,
            ".git\ncommit ",
            self.commit,
            "\nfile ",
            self.file,
            "\nsha256 ",
            self.sha256,
            "\nbuilt ",
            self.built,
            "\nsigned no (built by omabox in a box with no network, from the recipe at that commit)\n"
        );
        for p in &self.provides {
            t.extend_from_slice(&cat!("provides ", p, "\n"));
        }
        for d in &self.depends {
            t.extend_from_slice(&cat!("depend ", d, "\n"));
        }
        t
    }

    /// A record's text read back; None when it is not one omabox wrote (or a part is missing).
    pub fn parse(t: &[u8]) -> Option<Built> {
        let mut lines = t.split(|&c| c == b'\n');
        if lines.next()? != RECORD_HEAD {
            return None;
        }
        let mut b = Built::default();
        for l in lines {
            let (k, v) = match l.iter().position(|&c| c == b' ') {
                Some(i) => (&l[..i], l[i + 1..].to_vec()),
                None => continue,
            };
            match k {
                b"name" => b.name = v,
                b"pkgbase" => b.pkgbase = v,
                b"version" => b.version = v,
                b"commit" => b.commit = v,
                b"file" => b.file = v,
                b"sha256" => b.sha256 = v,
                b"built" => b.built = v,
                b"provides" => b.provides.push(v),
                b"depend" => b.depends.push(v),
                _ => {}
            }
        }
        let ok = crate::pkg::name_ok(&b.name)
            && !b.name.contains(&b'/')
            && commit_ok(&b.commit)
            && file_name_ok(&b.file)
            && b.file.starts_with(&cat!(b.name, "-"))
            && b.file.windows(9).any(|w| w == b".pkg.tar.")
            && b.sha256.len() == 64
            && !b.version.is_empty();
        ok.then_some(b)
    }

    /// Whether it provides dependency D (by its name, or a `provides` of the same name).
    pub fn provides_dep(&self, d: &[u8]) -> bool {
        let n = dep_name(d);
        n == self.name.as_slice() || self.provides.iter().any(|p| dep_name(p) == n)
    }
}

/// The record of NAME's build, read: None when omabox has built none.
pub fn built(name: &[u8]) -> Option<Built> {
    let t = std::fs::read(shell::path(&cat!(built_dir(name), "/record"))).ok()?;
    Built::parse(&t).filter(|b| b.name == name)
}

/// Every build omabox keeps, by name.
pub fn all_built() -> Vec<Built> {
    let d = cat!(root(), "/built");
    let mut v: Vec<Built> = shell::glob(&shell::path(&d), false)
        .iter()
        .filter_map(|n| built(n))
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

/// A .PKGINFO's values for KEY, in order.
pub fn pkginfo_values(info: &[u8], key: &[u8]) -> Vec<Vec<u8>> {
    info.split(|&c| c == b'\n')
        .filter_map(|l| {
            let i = l.iter().position(|&c| c == b'=')?;
            (l[..i].trim_ascii() == key).then(|| l[i + 1..].trim_ascii().to_vec())
        })
        .filter(|v| !v.is_empty())
        .collect()
}

/// What the review shows of a recipe at a commit.
pub struct Review<'a> {
    pub s: &'a SrcInfo,
    /// The clone, its PKGBUILD read there.
    pub dir: &'a [u8],
    pub commit: &'a [u8],
    pub date: &'a [u8],
    /// The recipe's files at the commit.
    pub files: &'a [Vec<u8>],
    pub srcs: &'a [Src],
    /// What --pkg lays over the build box's /usr: repository names, then omabox's AUR builds.
    pub from_repos: &'a [Vec<u8>],
    pub from_aur: &'a [Vec<u8>],
}

/// The review's text: what will be built, from where, with what, and how.
pub fn review_text(r: &Review) -> Vec<Vec<u8>> {
    let Review {
        s,
        dir,
        commit,
        date,
        files,
        srcs,
        from_repos,
        from_aur,
    } = *r;
    let mut v = vec![
        cat!(
            "aur: ",
            s.pkgbase,
            " ",
            s.version,
            ", the AUR's commit ",
            commit,
            if date.is_empty() {
                Vec::new()
            } else {
                cat!(" (", date, ")")
            }
        ),
        cat!(
            "  its recipe: ",
            dir,
            "/PKGBUILD",
            if files.len() > 1 {
                cat!(
                    ", with ",
                    files
                        .iter()
                        .filter(|f| f.as_slice() != b"PKGBUILD")
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(&b", "[..])
                )
            } else {
                Vec::new()
            }
        ),
    ];
    if s.pkgnames.len() > 1 || s.pkgnames[0] != s.pkgbase {
        v.push(cat!("  it makes: ", s.pkgnames.join(&b", "[..])));
    }
    v.push(cat!(
        "  its sources, fetched by omabox (not by the recipe): ",
        if srcs.is_empty() {
            b"none".to_vec()
        } else {
            srcs.iter()
                .map(Src::said)
                .collect::<Vec<_>>()
                .join(&b"; "[..])
        }
    ));
    v.push(cat!(
        "  laid over the build box's /usr from the repositories (--pkg): ",
        if from_repos.is_empty() {
            b"nothing (the host has what it needs)".to_vec()
        } else {
            from_repos.join(&b", "[..])
        }
    ));
    if !from_aur.is_empty() {
        v.push(cat!(
            "  and omabox's own AUR builds: ",
            from_aur.join(&b", "[..])
        ));
    }
    v.push(
        b"  the build: makepkg as the box's user in a plain box with no network (--net isolated), never on your host, never root; checksums checked by makepkg"
            .to_vec(),
    );
    v
}

/// The review gate: a build only with the go for the very commit shown (REVIEWED, the commit the
/// caller read; COMMIT, the one shown and to be built; LATEST, the AUR's newest). Ok: the notes to
/// say before building; Err: the lines that say why nothing is built and how to give the go.
pub fn gate(
    reviewed: Option<&[u8]>,
    commit: &[u8],
    latest: &[u8],
    s: &SrcInfo,
) -> Result<Vec<Vec<u8>>, Vec<Vec<u8>>> {
    let first = s.pkgnames.first().map_or(&s.pkgbase, |n| n);
    match reviewed {
        Some(r) if r == commit && commit_ok(r) => Ok(if commit == latest {
            Vec::new()
        } else {
            vec![cat!(
                "note: aur build: the AUR has a newer commit, ",
                latest,
                ": building ",
                commit,
                ", the one you read"
            )]
        }),
        _ => Err(vec![
            cat!(
                "reading its PKGBUILD (and every file beside it) is yours or your agent's: the box contains what it does, but it runs what it says, and what it makes goes into the boxes you start with --pkg aur/",
                first
            ),
            cat!(
                "not built. Once read: omabox aur build ",
                s.pkgbase,
                " --reviewed ",
                commit
            ),
        ]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PFETCH: &[u8] = b"pkgbase = pfetch
\tpkgdesc = A pretty system information tool written in POSIX sh.
\tpkgver = 1.11.0
\tpkgrel = 1
\turl = https://github.com/Un1q32/pfetch
\tarch = any
\tlicense = MIT
\tprovides = pfetch
\tconflicts = pfetch-git
\tsource = pfetch-1.11.0.tar.gz::https://github.com/Un1q32/pfetch/archive/1.11.0.tar.gz
\tsha256sums = 5098c9d359a4b33bea27c8740b7ceeef0f3ba83daf4d2a6de9ffdb3f6ab8a3d9

pkgname = pfetch
";

    #[test]
    fn srcinfo_read() {
        let s = parse_srcinfo(PFETCH, b"x86_64").unwrap();
        assert_eq!(s.pkgbase, b"pfetch");
        assert_eq!(s.version, b"1.11.0-1");
        assert_eq!(s.pkgnames, vec![b"pfetch".to_vec()]);
        assert!(s.build_needs().is_empty());
        assert_eq!(s.sources.len(), 1);
        // a split package, arch-specific keys, an epoch, per-package depends
        let split = b"pkgbase = foo\n\tpkgver = 2.0\n\tpkgrel = 3\n\tepoch = 1\n\tarch = x86_64\n\tarch = aarch64\n\
\tmakedepends = meson\n\tmakedepends = cmake>=3.20\n\tdepends = glib2\n\tdepends_aarch64 = arm-only\n\
\tdepends_x86_64 = x86-only\n\tcheckdepends = python-pytest\n\tsource = a.patch\n\tsource_aarch64 = https://e.example/arm.tar.gz\n\
\tsource_x86_64 = https://e.example/x86.tar.gz\n\tvalidpgpkeys = ABCDEF\n\n\
pkgname = libfoo\n\tdepends = libbar\n\npkgname = foo-tools\n\tdepends = glib2\n";
        let s = parse_srcinfo(split, b"x86_64").unwrap();
        assert_eq!(s.version, b"1:2.0-3");
        assert_eq!(s.pkgnames, vec![b"libfoo".to_vec(), b"foo-tools".to_vec()]);
        assert_eq!(
            s.depends,
            vec![b"glib2".to_vec(), b"x86-only".to_vec(), b"libbar".to_vec()]
        );
        assert_eq!(
            s.build_needs(),
            vec![
                b"glib2".to_vec(),
                b"x86-only".to_vec(),
                b"libbar".to_vec(),
                b"meson".to_vec(),
                b"cmake>=3.20".to_vec(),
                b"python-pytest".to_vec()
            ]
        );
        assert_eq!(
            s.sources,
            vec![
                b"a.patch".to_vec(),
                b"https://e.example/x86.tar.gz".to_vec()
            ]
        );
        assert_eq!(s.validpgpkeys, vec![b"ABCDEF".to_vec()]);
        assert!(
            parse_srcinfo(split, b"riscv64")
                .unwrap_err()
                .ends_with(b"not this machine's riscv64")
        );
        for bad in [
            &b""[..],
            b"pkgbase = x\n\tpkgver = 1\n",
            b"pkgbase = x\n\tpkgver = 1\n\tpkgrel = 1\n\tarch = any\n",
            b"pkgbase = x\n\tpkgver = 1;rm\n\tpkgrel = 1\n\tarch = any\npkgname = x\n",
            b"pkgbase = x\n\tpkgver = 1\n\tpkgrel = 1\n\tarch = any\npkgname = ../x\n",
            b"pkgbase = x\nno equals here\n",
            b"pkgbase = x\npkgbase = y\n",
        ] {
            assert!(
                parse_srcinfo(bad, b"x86_64").is_err(),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
        assert_eq!(dep_name(b"cmake>=3.20"), b"cmake");
        assert_eq!(dep_name(b"libfoo.so=1-64"), b"libfoo.so");
    }

    #[test]
    fn sources_planned() {
        let s = parse_srcinfo(PFETCH, b"x86_64").unwrap();
        assert_eq!(
            plan_sources(&s).unwrap(),
            vec![Src::File {
                name: b"pfetch-1.11.0.tar.gz".to_vec(),
                url: b"https://github.com/Un1q32/pfetch/archive/1.11.0.tar.gz".to_vec()
            }]
        );
        assert_eq!(
            plan_source(b"qt6-m3shapes-git::git+https://github.com/soramanew/m3shapes.git")
                .unwrap(),
            Src::Git {
                name: b"qt6-m3shapes-git".to_vec(),
                url: b"https://github.com/soramanew/m3shapes.git".to_vec(),
                pin: Vec::new()
            }
        );
        assert_eq!(
            plan_source(b"git+https://github.com/x/repo.git#tag=v1?signed").unwrap(),
            Src::Git {
                name: b"repo".to_vec(),
                url: b"https://github.com/x/repo.git".to_vec(),
                pin: b"tag=v1".to_vec()
            }
        );
        assert_eq!(
            plan_source(b"https://github.com/googlefonts/rubik/raw/e33/fonts/variable/Rubik%5Bwght%5D.ttf").unwrap(),
            Src::File {
                name: b"Rubik%5Bwght%5D.ttf".to_vec(),
                url: b"https://github.com/googlefonts/rubik/raw/e33/fonts/variable/Rubik%5Bwght%5D.ttf".to_vec()
            }
        );
        assert!(
            plan_source(b"qt6-m3shapes-git::git+https://github.com/soramanew/m3shapes.git")
                .unwrap()
                .said()
                .ends_with(b"which the PKGBUILD does not pin)")
        );
        assert_eq!(
            plan_source(b"fix.patch").unwrap(),
            Src::Local(b"fix.patch".to_vec())
        );
        for bad in [
            &b"ftp://e.example/x.tar.gz"[..],
            b"file:///etc/passwd",
            b"git+ssh://git@github.com/x/y.git",
            b"git+file:///home/u/secret",
            b"git://e.example/x.git",
            b"svn+https://e.example/x",
            b"https://127.0.0.1:8080/api",
            b"https://[::1]/x",
            b"http://localhost/x",
            b"http://router/x",
            b"https://box.local/x",
            b"https://user:pw@e.example/x",
            b"https://e.example/",
            b"../x.patch",
            b".hidden",
        ] {
            assert!(
                plan_source(bad).is_err(),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
        assert!(host_ok(b"https://codeload.github.com:443/x").is_ok());
        // two sources under one name, differing
        let mut s2 = s.clone();
        s2.sources
            .push(b"pfetch-1.11.0.tar.gz::https://e.example/other.tar.gz".to_vec());
        assert!(plan_sources(&s2).is_err());
        s2.sources.pop();
        s2.sources.push(s.sources[0].clone());
        assert_eq!(plan_sources(&s2).unwrap().len(), 1);
    }

    #[test]
    fn recipe_tree() {
        assert!(
            tree_ok(b"100644 blob ab\tPKGBUILD\n100644 blob cd\t.SRCINFO\n100755 blob ef\tx.sh\n")
                .is_ok()
        );
        assert!(
            tree_ok(b"120000 blob ab\tPKGBUILD\n")
                .unwrap_err()
                .starts_with(b"the recipe has a link")
        );
        assert!(tree_ok(b"160000 commit ab\tsub\n").is_err());
    }

    #[test]
    fn names_and_commits() {
        assert!(name_ok(b"pfetch") && name_ok(b"qt6-m3shapes-git") && name_ok(b"libc++"));
        assert!(!name_ok(b"a/b") && !name_ok(b"-x") && !name_ok(b"") && !name_ok(b"x y"));
        assert!(commit_ok(b"635e8660af39484a65f39ebf49eb8b859887baf9"));
        assert!(!commit_ok(b"635e866") && !commit_ok(b"635E8660AF39484A65F39EBF49EB8B859887BAF9"));
        assert!(!commit_ok(b"zz5e8660af39484a65f39ebf49eb8b859887baf9"));
    }

    /// The record: what built it, the commit, unsigned; read back as written; anything else refused.
    #[test]
    fn record_marks_the_build() {
        let b = Built {
            name: b"pfetch".to_vec(),
            pkgbase: b"pfetch".to_vec(),
            version: b"1.11.0-1".to_vec(),
            commit: b"635e8660af39484a65f39ebf49eb8b859887baf9".to_vec(),
            file: b"pfetch-1.11.0-1-any.pkg.tar.zst".to_vec(),
            sha256: [b'a'; 64].to_vec(),
            built: b"2026-12-08 13:00".to_vec(),
            provides: vec![b"pfetch-bin=1".to_vec()],
            depends: vec![b"sh".to_vec()],
        };
        let t = b.text();
        let s = String::from_utf8_lossy(&t);
        assert!(s.starts_with("omabox-aur 1\n"));
        assert!(s.contains("\nfrom https://aur.archlinux.org/pfetch.git\n"));
        assert!(s.contains("\ncommit 635e8660af39484a65f39ebf49eb8b859887baf9\n"));
        assert!(s.contains("\nsigned no "));
        assert_eq!(Built::parse(&t), Some(b.clone()));
        assert!(b.provides_dep(b"pfetch>=1") && b.provides_dep(b"pfetch-bin"));
        assert!(!b.provides_dep(b"neofetch"));
        // not omabox's, or a part missing or wrong: no record
        assert_eq!(Built::parse(&t[4..]), None);
        let no_commit = String::from_utf8_lossy(&t).replace("commit 635e", "commit zz5e");
        assert_eq!(Built::parse(no_commit.as_bytes()), None);
        let other_file = String::from_utf8_lossy(&t).replace("file pfetch-", "file other-");
        assert_eq!(Built::parse(other_file.as_bytes()), None);
        let climbing = String::from_utf8_lossy(&t).replace("file pfetch-1", "file ../pfetch-1");
        assert_eq!(Built::parse(climbing.as_bytes()), None);
    }

    /// No go, or a go for another commit: nothing is built, and the line says how to give it.
    #[test]
    fn gate_wants_the_go() {
        let s = parse_srcinfo(PFETCH, b"x86_64").unwrap();
        let c = b"635e8660af39484a65f39ebf49eb8b859887baf9";
        let other = b"1111111111111111111111111111111111111111";
        let no = gate(None, c, c, &s).unwrap_err();
        let text = String::from_utf8_lossy(&no.join(&b"\n"[..])).to_string();
        assert!(text.contains("is yours or your agent's"), "{text}");
        assert!(
            text.ends_with("not built. Once read: omabox aur build pfetch --reviewed 635e8660af39484a65f39ebf49eb8b859887baf9"),
            "{text}"
        );
        assert!(
            gate(Some(other), c, c, &s).is_err(),
            "a go for another commit"
        );
        assert!(
            gate(Some(b"635e866"), b"635e866", c, &s).is_err(),
            "a short commit"
        );
        assert_eq!(gate(Some(c), c, c, &s).unwrap(), Vec::<Vec<u8>>::new());
        // (the go for an older commit: that one is built, the newer one said)
        let n = gate(Some(c), c, other, &s).unwrap();
        assert!(n[0].ends_with(b", the one you read"));
    }

    #[test]
    fn pkginfo_lists() {
        let info = b"pkgname = pfetch\npkgver = 1.11.0-1\ndepend = sh\ndepend = coreutils>=9\nprovides = pfetch\n";
        assert_eq!(
            pkginfo_values(info, b"depend"),
            vec![b"sh".to_vec(), b"coreutils>=9".to_vec()]
        );
        assert_eq!(pkginfo_values(info, b"provides"), vec![b"pfetch".to_vec()]);
        assert!(pkginfo_values(info, b"conflict").is_empty());
    }

    #[test]
    fn review_says_what_and_whose() {
        let s = parse_srcinfo(PFETCH, b"x86_64").unwrap();
        let srcs = plan_sources(&s).unwrap();
        let t = review_text(&Review {
            s: &s,
            dir: b"/c/aur/git/pfetch",
            commit: b"635e8660af39484a65f39ebf49eb8b859887baf9",
            date: b"2026-06-10",
            files: &[b"PKGBUILD".to_vec(), b".SRCINFO".to_vec()],
            srcs: &srcs,
            from_repos: &[],
            from_aur: &[],
        });
        let all = String::from_utf8_lossy(&t.join(&b"\n"[..])).to_string();
        assert!(all.contains("aur: pfetch 1.11.0-1, the AUR's commit 635e8660af39484a65f39ebf49eb8b859887baf9 (2026-06-10)"), "{all}");
        assert!(
            all.contains("its recipe: /c/aur/git/pfetch/PKGBUILD, with .SRCINFO"),
            "{all}"
        );
        assert!(
            all.contains(
                "https://github.com/Un1q32/pfetch/archive/1.11.0.tar.gz (as pfetch-1.11.0.tar.gz)"
            ),
            "{all}"
        );
        assert!(all.contains("no network (--net isolated)"), "{all}");
    }
}
