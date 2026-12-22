//! `up --pkg NAME...` (#557, findings 894-896): repository packages laid over the box's `/usr`,
//! never installed. Arch only: pacman resolves NAME and the dependencies the host lacks (`pacman -Sp`,
//! as the user: it reads the sync databases and needs no root), each package and its `.sig` are taken
//! from pacman's own cache when it has both, else fetched, into the user's cache ($HOMES/.pkg), and
//! every signature is checked against pacman's keyring as pacman checks it (a good signature by a key
//! that keyring trusts fully) before anything is unpacked. Each package is then unpacked once per
//! file (its tree named by the file's hash, never replaced; pkgprune.rs removes those no box uses) with bsdtar (no .PKGINFO, .INSTALL, .MTREE; a scriptlet is never run, only said), and the
//! box mounts its `usr` as a layer of an overlay over the host's `/usr`, its `etc` as a layer of the
//! box's `/etc` overlay and each `opt/NAME` read-only at `/opt/NAME` (SECURITY.md S11). The host's
//! files are never written; nothing is run as root.

use crate::cat;
use crate::shell;
use serde_json::{Map, Value};

/// pacman's keyring, as pacman reads it (pacman.conf's GPGDir default).
pub const KEYRING: &str = "/etc/pacman.d/gnupg";
/// pacman's package cache, read only: a package and its `.sig` found there are copied, not fetched.
const PACMAN_CACHE: &str = "/var/cache/pacman/pkg";
const SYNC_DIR: &str = "/var/lib/pacman/sync";
/// The archive's own files, never unpacked: metadata, and the install scriptlet (never run).
const META: [&str; 5] = [".PKGINFO", ".INSTALL", ".MTREE", ".BUILDINFO", ".CHANGELOG"];
/// What an unpacked tree's stamp is called: this, then the tree's name, beside the tree and never in
/// it, where a package can put a link of any name (finding 932; a dot name is no tree's).
pub const STAMP_PREFIX: &str = ".stamp~";
/// What a lock of the cache's is called: this, then the name it is for (a dot name, as the stamps').
pub const LOCK_PREFIX: &str = ".lock~";
/// A folder still being made: this, then its maker's own_suffix (a dot name, no tree's).
pub const TMP_PREFIX: &str = ".tmp-";
/// How much of its file's sha256 a tree's name has, in hex digits: the stamp has it all, and what it
/// says decides (finding 944). Not 20, an older omabox's `cache~HASH`.
pub const HASH_LEN: usize = 16;
/// The overlay's lower layers go to the kernel as one mount option, at most a page: well under it.
const OVERLAY_MAX: usize = 3500;

/// One package pacman listed: what it is, where it comes from, and whether it was asked for (a
/// dependency the host lacks otherwise).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Target {
    pub name: Vec<u8>,
    pub version: Vec<u8>,
    pub repo: Vec<u8>,
    pub url: Vec<u8>,
    pub asked: bool,
    /// The name asked for, when pacman chose this package for it through `provides` (`--pkg
    /// pfetch` gives pfetch-rs), else empty.
    pub provides_for: Vec<u8>,
}

impl Target {
    /// The package file's name, the URL's last part.
    pub fn file(&self) -> &[u8] {
        self.url.rsplit(|&c| c == b'/').next().unwrap_or_default()
    }

    /// Whether it is omabox's own build of an AUR recipe (#558: unsigned, taken as aur/NAME only).
    pub fn is_aur(&self) -> bool {
        self.repo == b"aur"
    }

    /// The tree's name for its file of sha256 SUM: NAME~HASH, an AUR build's under `aur~`. By the
    /// hash, so another build of the same version has another tree (#577); not with the version too: the
    /// overlay's layers share one mount option (OVERLAY_MAX).
    pub fn tree(&self, sum: &[u8]) -> Vec<u8> {
        cat!(
            if self.is_aur() {
                crate::aur::TREE_PREFIX
            } else {
                ""
            },
            bare(&self.name),
            "~",
            &sum[..sum.len().min(HASH_LEN)]
        )
    }
}

/// A package laid into a box: its tree in the cache and what of it the box gets.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Laid {
    pub t: Target,
    /// The unpacked tree ($HOMES/.pkg/root/NAME~HASH).
    pub root: Vec<u8>,
    /// It has a `usr` (a layer of /usr), an `etc` (a layer of /etc).
    pub usr: bool,
    pub etc: bool,
    /// The folders under its `opt`, each mounted at /opt/NAME.
    pub opt: Vec<Vec<u8>>,
    /// What of it the box does not get (`var`, a file right under `opt`...).
    pub left_out: Vec<Vec<u8>>,
    /// It has an install scriptlet (never run).
    pub scriptlet: bool,
    /// Who signed it, as the keyring names the key; an AUR build's: omabox's build, unsigned.
    pub signer: Vec<u8>,
    /// An AUR build's commit (#558), else empty.
    pub aur_commit: Vec<u8>,
    /// The sha256 of the file it was unpacked from.
    pub sum: Vec<u8>,
}

/// $HOMES/.pkg: the user's package cache (a dot name: never taken for a gone box's HOME).
pub fn cache() -> Vec<u8> {
    cat!(crate::paths::homes(), "/.pkg")
}

/// $HOMES/.pkg/root: the unpacked trees, the only folders the box's layers come from.
pub fn roots() -> Vec<u8> {
    cat!(cache(), "/root")
}

/// The package files `up --pkg` downloaded, and their signatures.
pub fn files() -> Vec<u8> {
    cat!(cache(), "/files")
}

/// A package name as pacman takes one, optionally `REPO/NAME`.
pub fn name_ok(n: &[u8]) -> bool {
    let part = |p: &[u8]| {
        !p.is_empty()
            && !p.starts_with(b"-")
            && !p.starts_with(b".")
            && p.iter()
                .all(|&c| c.is_ascii_alphanumeric() || b"@._+-".contains(&c))
    };
    match n.iter().position(|&c| c == b'/') {
        Some(i) => part(&n[..i]) && part(&n[i + 1..]),
        None => part(n),
    }
}

/// `--pkg LIST` (comma-separated, repeatable) into HAVE, each name once; Err: what is wrong.
pub fn names_spec(list: &[u8], have: &mut Vec<Vec<u8>>) -> Result<(), Vec<u8>> {
    let words: Vec<&[u8]> = list
        .split(|&c| c == b',')
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return Err(
            b"up: --pkg takes package names, comma-separated (--pkg waybar,matugen)".to_vec(),
        );
    }
    for w in words {
        if !name_ok(w) {
            return Err(cat!(
                "up: --pkg takes repository package names (NAME or REPO/NAME) or omabox's AUR builds (aur/NAME), got '",
                w,
                "'"
            ));
        }
        if !have.iter().any(|h| h == w) {
            have.push(w.to_vec());
        }
    }
    Ok(())
}

/// Why --pkg cannot work here, or None: Arch only (pacman and its keyring).
pub fn not_here() -> Option<&'static str> {
    let pacman = std::path::Path::new("/usr/bin/pacman").is_file();
    let keyring = std::path::Path::new(&format!("{KEYRING}/pubring.gpg")).is_file();
    if pacman && keyring {
        return None;
    }
    Some(
        "up: --pkg is Arch only for now: it takes packages from pacman's repositories and checks them with pacman's keyring, and this machine has no pacman (or no keyring in /etc/pacman.d/gnupg)",
    )
}

/// The name a word asks for (REPO/NAME's NAME).
fn bare(n: &[u8]) -> &[u8] {
    n.rsplit(|&c| c == b'/').next().unwrap_or(n)
}

/// `pacman -Sp --print-format '%n %v %r %l'`'s lines into targets, in pacman's order (each after
/// what it needs); ASKED marks the ones named. Err: a line not in that form, or a URL omabox does not
/// fetch from.
pub fn parse_targets(out: &[u8], asked: &[Vec<u8>]) -> Result<Vec<Target>, Vec<u8>> {
    let mut v = Vec::new();
    for l in out.split(|&c| c == b'\n').filter(|l| !l.is_empty()) {
        let f: Vec<&[u8]> = l.split(|&c| c == b' ').collect();
        let [name, version, repo, url] = f.as_slice() else {
            return Err(cat!("pacman listed a line omabox cannot read: ", l));
        };
        if !name_ok(name) || version.is_empty() || repo.is_empty() {
            return Err(cat!("pacman listed a line omabox cannot read: ", l));
        }
        let scheme_ok = [b"https://".as_slice(), b"http://", b"file://"]
            .iter()
            .any(|s| url.starts_with(s));
        let t = Target {
            name: name.to_vec(),
            version: version.to_vec(),
            repo: repo.to_vec(),
            url: url.to_vec(),
            asked: asked.iter().any(|a| bare(a) == *name),
            ..Target::default()
        };
        let f = t.file();
        if !scheme_ok || !f.contains_str(b".pkg.tar") || f.starts_with(b".") {
            return Err(cat!(
                "pacman's server for ",
                name,
                " is not a package URL omabox fetches (https, http or file): ",
                url
            ));
        }
        if !v.iter().any(|x: &Target| x.name == t.name) {
            v.push(t);
        }
    }
    if v.is_empty() {
        return Err(b"pacman listed no package".to_vec());
    }
    Ok(v)
}

trait ContainsStr {
    fn contains_str(&self, s: &[u8]) -> bool;
}
impl ContainsStr for [u8] {
    fn contains_str(&self, s: &[u8]) -> bool {
        self.windows(s.len()).any(|w| w == s)
    }
}

/// What pacman said on stderr, as a refusal: a name in no repository, no sync databases.
pub fn pacman_refusal(err: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(err);
    let missing: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("error: target not found: "))
        .collect();
    if !missing.is_empty() {
        return cat!(
            "up: --pkg: ",
            missing.join(", "),
            if missing.len() == 1 { " is" } else { " are" },
            " in none of pacman's repositories (an AUR package, or a typo? build an AUR one in a box first: omabox aur build NAME, then --pkg aur/NAME)"
        );
    }
    if text.contains("database file for") {
        return b"up: --pkg: pacman has no sync databases yet (update the system first: sudo pacman -Syu; omabox never runs it)".to_vec();
    }
    let last = text.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("");
    cat!("up: --pkg: pacman could not resolve the packages: ", last)
}

/// When the sync databases were last refreshed, as a date, or empty.
fn sync_age() -> Vec<u8> {
    let newest = shell::glob_ext(SYNC_DIR.as_bytes(), b".db")
        .iter()
        .filter_map(|p| std::fs::metadata(shell::path(p)).ok()?.modified().ok())
        .max();
    let Some(t) = newest else {
        return Vec::new();
    };
    let s = t
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut c = crate::sig::command("date");
    c.arg("-d").arg(format!("@{s}")).arg("+%Y-%m-%d %H:%M");
    c.stdin(std::process::Stdio::null());
    crate::sig::run_output(c)
        .ok()
        .filter(|(rc, _)| *rc == 0)
        .map(|(_, o)| o.trim_ascii().to_vec())
        .unwrap_or_default()
}

/// pacman's targets for NAMES: the named ones and what they need that the host lacks. ASKED: the
/// names the user gave (the rest are dependencies of an AUR build's).
pub fn resolve(names: &[Vec<u8>], asked: &[Vec<u8>]) -> Result<Vec<Target>, Vec<u8>> {
    let mut c = crate::sig::command("pacman");
    c.args(["-Sp", "--noconfirm", "--print-format", "%n %v %r %l", "--"])
        .args(names.iter().map(|n| shell::path(n).as_os_str().to_owned()))
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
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
    let ((out, err), rc) = match r {
        Ok((oe, (rc, _))) => (oe, rc),
        Err(e) => return Err(cat!("up: --pkg: cannot run pacman: ", e.to_string())),
    };
    if rc != 0 {
        return Err(pacman_refusal(&err));
    }
    let mut v = parse_targets(&out, asked).map_err(|e| cat!("up: --pkg: ", e))?;
    // A name asked for that no package listed has: pacman chose one that provides it (finding 906).
    for a in asked {
        if v.iter().any(|t| t.name == bare(a)) {
            continue;
        }
        if let Some(chosen) = chosen_for(a) {
            mark_provided(&mut v, bare(a), &chosen);
        }
    }
    Ok(v)
}

/// The package pacman takes for NAME on its own (`-Sddp`: no dependency listed), or None.
fn chosen_for(name: &[u8]) -> Option<Vec<u8>> {
    let mut c = crate::sig::command("pacman");
    c.args(["-Sddp", "--noconfirm", "--print-format", "%n", "--"])
        .arg(shell::path(name))
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let (rc, out) = crate::sig::run_output(c).ok()?;
    let line = out.split(|&c| c == b'\n').find(|l| !l.is_empty())?;
    (rc == 0).then(|| line.to_vec())
}

/// TARGETS' package CHOSEN marked as asked for, as NAME (which it provides).
pub fn mark_provided(targets: &mut [Target], name: &[u8], chosen: &[u8]) {
    if let Some(t) = targets.iter_mut().find(|t| t.name == chosen) {
        t.asked = true;
        if t.provides_for.is_empty() {
            t.provides_for = name.to_vec();
        }
    }
}

/// gpg's `--status-fd` lines for one `--verify`, and its status, as pacman would judge them: every
/// signature good, by a key in the keyring, trusted fully or ultimately (pacman's default SigLevel,
/// TrustedOnly). Ok: who signed it; Err: why not.
pub fn status_verdict(status: &[u8], rc: i32) -> Result<Vec<u8>, Vec<u8>> {
    #[derive(Default)]
    struct One {
        good: Option<Vec<u8>>,
        valid: bool,
        trusted: bool,
        bad: Option<Vec<u8>>,
        key: Vec<u8>,
    }
    let mut sigs: Vec<One> = Vec::new();
    for l in status.split(|&c| c == b'\n') {
        let Some(l) = l.strip_prefix(b"[GNUPG:] ".as_slice()) else {
            continue;
        };
        let mut w = l.splitn(3, |&c| c == b' ');
        let kw = w.next().unwrap_or_default();
        let a1 = w.next().unwrap_or_default().to_vec();
        let rest = w.next().unwrap_or_default().to_vec();
        if kw == b"NEWSIG" {
            sigs.push(One::default());
            continue;
        }
        if sigs.is_empty() {
            sigs.push(One::default());
        }
        let s = sigs.last_mut().unwrap_or_else(|| unreachable!());
        let bad = |why: &str| Some(cat!(why, " (key ", a1, ")"));
        match kw {
            b"GOODSIG" => {
                s.good = Some(rest);
                s.key = a1;
            }
            b"VALIDSIG" => s.valid = true,
            b"TRUST_FULLY" | b"TRUST_ULTIMATE" => s.trusted = true,
            b"BADSIG" => s.bad = bad("a bad signature: the file is not what was signed"),
            b"EXPSIG" => s.bad = bad("an expired signature"),
            b"EXPKEYSIG" => s.bad = bad("signed by an expired key"),
            b"REVKEYSIG" => s.bad = bad("signed by a revoked key"),
            b"NO_PUBKEY" => s.bad = bad("signed by a key not in pacman's keyring"),
            b"ERRSIG" if s.bad.is_none() => s.bad = bad("a signature gpg could not check"),
            b"NODATA" => s.bad = Some(b"no signature in the .sig file".to_vec()),
            _ => {}
        }
    }
    if sigs.is_empty() {
        return Err(b"no signature in the .sig file".to_vec());
    }
    for s in &sigs {
        if let Some(b) = &s.bad {
            return Err(b.clone());
        }
        if s.good.is_none() || !s.valid {
            return Err(b"no good signature".to_vec());
        }
        if !s.trusted {
            return Err(cat!(
                "signed by key ",
                s.key,
                ", which pacman's keyring does not trust (pacman would refuse it too)"
            ));
        }
    }
    if rc != 0 {
        return Err(cat!("gpg refused it (status ", rc.to_string(), ")"));
    }
    Ok(sigs[0].good.clone().unwrap_or_default())
}

/// A package file held open from before it is checked until it is unpacked (finding 935): what is
/// checked, listed and unpacked are the same bytes, whatever another `up` puts under its name
/// meanwhile. The bytes held never change either: omabox puts there only a file that was a Part, which
/// nothing but its own curl, by then ended, could write (or its own copy of an AUR build).
#[derive(Debug)]
pub struct Held {
    path: Vec<u8>,
    f: std::fs::File,
}

impl Held {
    /// PATH opened: a regular file, no link, else an error.
    pub fn open(path: &[u8]) -> Result<Held, Vec<u8>> {
        use std::os::unix::fs::OpenOptionsExt;
        let no = |w: String| cat!("cannot read ", path, ": ", w);
        let f = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(shell::path(path))
            .map_err(|e| no(e.to_string()))?;
        if !f.metadata().is_ok_and(|m| m.is_file()) {
            return Err(no("not a file".into()));
        }
        Ok(Held {
            path: path.to_vec(),
            f,
        })
    }

    /// It as a child's stdin, from its start (one child at a time: they share the offset).
    fn stdin(&self) -> std::io::Result<std::process::Stdio> {
        use std::io::Seek;
        (&self.f).rewind()?;
        Ok(self.f.try_clone()?.into())
    }

    /// Its sha256, or empty.
    fn sha256(&self) -> Vec<u8> {
        self.stdin().map(sha256_of).unwrap_or_default()
    }
}

/// FILE's detached signature SIG checked against the keyring in HOMEDIR (pacman's: KEYRING), read
/// only: no lock, no trustdb update, no agent, no key fetched. Ok: who signed it.
pub fn verify(file: &Held, sig: &[u8], homedir: &[u8]) -> Result<Vec<u8>, Vec<u8>> {
    let stdin = file
        .stdin()
        .map_err(|e| cat!("cannot read it: ", e.to_string()))?;
    let mut c = crate::sig::command("gpg");
    c.arg("--homedir")
        .arg(shell::path(homedir))
        .args([
            "--batch",
            "--no-tty",
            "--no-autostart",
            "--lock-never",
            "--no-auto-check-trustdb",
            "--no-permission-warning",
            "--no-auto-key-retrieve",
            "--status-fd",
            "1",
            "--verify",
            "--",
        ])
        .arg(shell::path(sig))
        .arg("-")
        .env("LC_ALL", "C")
        .stdin(stdin)
        .stderr(std::process::Stdio::null());
    match crate::sig::run_output(c) {
        Ok((rc, out)) => status_verdict(&out, rc),
        Err(e) => Err(cat!("cannot run gpg: ", e.to_string())),
    }
}

/// The archive's .PKGINFO says it is T (its name and version): a validly signed file of another
/// package, or an older one served under T's name, is refused.
pub fn pkginfo_check(info: &[u8], t: &Target) -> Result<(), Vec<u8>> {
    let key = |k: &[u8]| -> Option<Vec<u8>> {
        info.split(|&c| c == b'\n').find_map(|l| {
            let (a, b) = l.split_at(l.iter().position(|&c| c == b'=')?);
            (a.trim_ascii() == k).then(|| b[1..].trim_ascii().to_vec())
        })
    };
    let (n, v) = (key(b"pkgname"), key(b"pkgver"));
    if n.as_deref() == Some(t.name.as_slice()) && v.as_deref() == Some(t.version.as_slice()) {
        return Ok(());
    }
    Err(cat!(
        "its .PKGINFO says ",
        n.unwrap_or_default(),
        " ",
        v.unwrap_or_default(),
        ", not ",
        t.name,
        " ",
        t.version
    ))
}

/// The cache's folder D made (as the user's), and refused when it is not the user's own (S11: the
/// cache is the user's, never root's).
pub fn own_dir(d: &[u8]) -> Result<(), Vec<u8>> {
    use std::os::unix::fs::MetadataExt;
    let p = shell::path(d);
    let _ = std::fs::create_dir_all(&p);
    let m =
        std::fs::symlink_metadata(&p).map_err(|e| cat!("cannot make ", d, ": ", e.to_string()))?;
    if !m.is_dir() || m.uid() != crate::procfs::uid() {
        return Err(cat!(
            "up: --pkg: ",
            d,
            " is not a folder of yours (the package cache is the user's, never root's): remove it"
        ));
    }
    Ok(())
}

/// PID.NANOS: what this process adds to a name of its own that nobody had before it (a pid alone comes
/// round again).
pub fn own_suffix() -> Vec<u8> {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{}", std::process::id(), t.as_nanos()).into_bytes()
}

/// A file on its way to OUT, made new by this process under a name of its own (`OUT.PID.NANOS.part`)
/// and renamed OUT once whole; removed when dropped before. What fills it gets the file, never a name
/// two could share: the curl of an `up` that was killed goes on, and may open what it writes late, but
/// only its own (finding 935).
pub struct Part {
    path: Vec<u8>,
    f: std::fs::File,
    kept: bool,
}

impl Part {
    pub fn new(out: &[u8]) -> std::io::Result<Part> {
        let path = cat!(out, ".", own_suffix(), ".part");
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(shell::path(&path))?;
        Ok(Part {
            path,
            f,
            kept: false,
        })
    }

    /// curl C made to write into it: held as its stdin, which `-o` opens through /proc (that very
    /// file, unlinked or not). Not its stdout: curl cannot start that over when it tries again, and
    /// the bytes of both tries would stay.
    pub fn curl_into(&self, c: &mut std::process::Command) -> std::io::Result<()> {
        c.arg("-o")
            .arg("/proc/self/fd/0")
            .stdin(self.f.try_clone()?);
        Ok(())
    }

    /// Whole: at OUT.
    pub fn keep(mut self, out: &[u8]) -> std::io::Result<()> {
        std::fs::rename(shell::path(&self.path), shell::path(out))?;
        self.kept = true;
        Ok(())
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if !self.kept {
            let _ = std::fs::remove_file(shell::path(&self.path));
        }
    }
}

/// The parts killed ups left in FILES removed, under FILE's lock: every one of FILE's (and its
/// signature's), and another's once a day old (its own fetch may be on).
fn clear_parts(files: &[u8], file: &[u8]) {
    let day = std::time::Duration::from_secs(24 * 3600);
    for e in std::fs::read_dir(shell::path(files))
        .into_iter()
        .flatten()
        .flatten()
    {
        let n = e.file_name().as_encoded_bytes().to_vec();
        let old = || {
            let t = e.metadata().and_then(|m| m.modified()).ok();
            t.and_then(|t| t.elapsed().ok()).is_some_and(|a| a > day)
        };
        if n.ends_with(b".part") && (n.starts_with(&cat!(file, ".")) || old()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// `curl` URL to OUT, whole or not at all (Part). Err: its words, or "404" for a file the mirror does
/// not have.
fn download(url: &[u8], out: &[u8]) -> Result<(), Vec<u8>> {
    let no = |e: std::io::Error| cat!("cannot write ", out, ": ", e.to_string());
    let part = Part::new(out).map_err(no)?;
    let mut c = crate::sig::command("curl");
    c.args([
        "-fsSL",
        "--proto",
        "=https,http,file",
        "--connect-timeout",
        "15",
        "--retry",
        "2",
        "-w",
        "%{http_code}",
    ]);
    part.curl_into(&mut c).map_err(no)?;
    c.arg("--")
        .arg(shell::path(url))
        .stderr(std::process::Stdio::null());
    match crate::sig::run_output(c) {
        Ok((0, _)) => part.keep(out).map_err(no),
        Ok((_, code)) => Err(if code == b"404" {
            b"404".to_vec()
        } else if url.starts_with(b"file://") {
            b"no such file".to_vec()
        } else if code.is_empty() || code == b"000" {
            b"no answer (no network?)".to_vec()
        } else {
            cat!("HTTP ", code)
        }),
        Err(e) => Err(cat!("cannot run curl: ", e.to_string())),
    }
}

/// The file a file:// URL names.
fn file_of(url: &[u8]) -> Option<&[u8]> {
    url.strip_prefix(b"file://".as_slice())
}

/// T's URL at its repository's server. pacman lists a package its own cache has as that file; asked
/// with an empty folder of FILES for its cache, it lists the server's. None: another version there,
/// or no answer.
fn server_url(t: &Target, files: &[u8]) -> Option<Vec<u8>> {
    let none = cat!(files, "/.none");
    own_dir(&none).ok()?;
    let mut c = crate::sig::command("pacman");
    c.args(["-Sddp", "--noconfirm", "--cachedir"])
        .arg(shell::path(&none))
        .args(["--print-format", "%n %v %r %l", "--"])
        .arg(shell::path(&cat!(t.repo, "/", bare(&t.name))))
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let (rc, out) = crate::sig::run_output(c).ok()?;
    let v = parse_targets(&out, &[]).ok()?;
    let s = v.into_iter().find(|s| s.name == t.name)?;
    (rc == 0 && s.version == t.version && s.file() == t.file()).then_some(s.url)
}

/// T's file and signature in FILES: already there, copied from pacman's cache (both there), or
/// fetched from pacman's server (also when pacman's cache has the file without its signature, as an
/// install image leaves it: #612), by one up at a time; the file held open. Nothing here is trusted yet: verify comes next.
pub fn fetch(
    t: &Target,
    files: &[u8],
    fetched: &mut Vec<Vec<u8>>,
) -> Result<(Held, Vec<u8>), Vec<u8>> {
    let held = |f: &[u8]| Held::open(f).map_err(|e| cat!("up: --pkg: ", e));
    let _lock =
        lock(files, t.file(), &cat!("fetching ", t.file())).map_err(|e| cat!("up: --pkg: ", e))?;
    clear_parts(files, t.file());
    let f = cat!(files, "/", t.file());
    let s = cat!(f, ".sig");
    if shell::path(&f).is_file() && shell::path(&s).is_file() {
        // (its time is when an up last asked for it: pkgprune's)
        touch(&f);
        return Ok((held(&f)?, s));
    }
    let pc = cat!(PACMAN_CACHE, "/", t.file());
    let pcs = cat!(pc, ".sig");
    if shell::path(&pc).is_file() && shell::path(&pcs).is_file() {
        let copy = |a: &[u8], b: &[u8]| {
            let part = Part::new(b)?;
            std::io::copy(&mut std::fs::File::open(shell::path(a))?, &mut &part.f)?;
            part.keep(b)
        };
        if copy(&pcs, &s).is_ok() && copy(&pc, &f).is_ok() {
            return Ok((held(&f)?, s));
        }
    }
    let mut url = t.url.clone();
    let mut unsigned = "";
    if file_of(&url).is_some_and(|p| !shell::path(&cat!(p, ".sig")).is_file()) {
        unsigned = " (pacman's cache has the package without its signature)";
        if let Some(u) = server_url(t, files) {
            url = u;
        }
    }
    let fail = |what: &str, why: Vec<u8>| {
        let stale = if why == b"404" {
            let age = sync_age();
            cat!(
                ": the mirror no longer has it, so your sync databases",
                if age.is_empty() {
                    Vec::new()
                } else {
                    cat!(" (refreshed ", age, ")")
                },
                " are older than the mirror (update the system: sudo pacman -Syu; omabox never runs it)"
            )
        } else {
            cat!(": ", why)
        };
        cat!(
            "up: --pkg: cannot fetch ",
            what,
            " of ",
            t.name,
            " ",
            t.version,
            " from ",
            url,
            stale,
            unsigned
        )
    };
    fetched.push(t.name.clone());
    download(&cat!(url, ".sig"), &s).map_err(|w| fail("the signature", w))?;
    if let Err(w) = download(&url, &f) {
        let _ = std::fs::remove_file(shell::path(&s));
        return Err(fail("the package", w));
    }
    Ok((held(&f)?, s))
}

/// `sha256sum FILE`'s hash.
pub fn sha256(f: &[u8]) -> Vec<u8> {
    std::fs::File::open(shell::path(f))
        .map(|f| sha256_of(f.into()))
        .unwrap_or_default()
}

/// `sha256sum < STDIN`'s hash, or empty.
fn sha256_of(stdin: std::process::Stdio) -> Vec<u8> {
    let mut c = crate::sig::command("sha256sum");
    c.stdin(stdin);
    crate::sig::run_output(c)
        .ok()
        .filter(|(rc, _)| *rc == 0)
        .and_then(|(_, o)| o.split(|&c| c == b' ').next().map(<[u8]>::to_vec))
        .unwrap_or_default()
}

/// The most bsdtar may say, a list or a .PKGINFO: over twice the list of the largest packages, and
/// what a hostile one has omabox hold in memory.
const SAID_MAX: u64 = 64 << 20;

/// `bsdtar ARGS`: its stdout, SAID_MAX at most, or Err with its stderr's last line. Both are read at
/// once: an archive can have it say more on either than a pipe holds (finding 935).
pub fn bsdtar(args: &[&[u8]]) -> Result<Vec<u8>, Vec<u8>> {
    bsdtar_in(args, std::process::Stdio::null())
}

/// bsdtar with the archive F as its stdin (`-` in ARGS).
fn bsdtar_on(args: &[&[u8]], f: &Held) -> Result<Vec<u8>, Vec<u8>> {
    let stdin = f
        .stdin()
        .map_err(|e| cat!("cannot read it: ", e.to_string()))?;
    bsdtar_in(args, stdin)
}

fn bsdtar_in(args: &[&[u8]], stdin: std::process::Stdio) -> Result<Vec<u8>, Vec<u8>> {
    let mut c = crate::sig::command("bsdtar");
    c.args(args.iter().map(|a| shell::path(a).as_os_str().to_owned()))
        .stdin(stdin);
    match both_said(c) {
        Ok(Said { out: None, .. }) => Err(cat!("its list or .PKGINFO is over ", said_max())),
        Ok(Said {
            rc: 0,
            out: Some(out),
            ..
        }) => Ok(out),
        Ok(s) => Err(last_line(&s.err, "bsdtar failed")),
        Err(e) => Err(cat!("cannot run bsdtar: ", e.to_string())),
    }
}

/// SAID_MAX, for a refusal's words.
pub fn said_max() -> String {
    format!("{} MiB", SAID_MAX >> 20)
}

/// What a child said: its status, its stdout (None: over SAID_MAX, the child killed) and the end of
/// its stderr.
pub struct Said {
    pub rc: i32,
    pub out: Option<Vec<u8>>,
    pub err: Vec<u8>,
}

/// C run, its stdout and stderr read at once and neither held whole past its cap: what they say can
/// be a hostile package's, recipe's or server's (finding 935).
pub fn both_said(mut c: std::process::Command) -> std::io::Result<Said> {
    c.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    crate::sig::run_child(c, false, |ch| {
        use std::io::Read;
        let (o, e) = (ch.stdout.take(), ch.stderr.take());
        std::thread::scope(|sc| {
            let err = sc.spawn(|| e.map(last_said).unwrap_or_default());
            let mut out = Vec::new();
            if let Some(o) = o {
                let _ = o.take(SAID_MAX + 1).read_to_end(&mut out);
            }
            let over = out.len() as u64 > SAID_MAX;
            if over {
                let _ = ch.kill();
            }
            ((!over).then_some(out), err.join().unwrap_or_default())
        })
    })
    .map(|((out, err), (rc, _))| Said { rc, out, err })
}

/// ERR's last line that says anything, or NONE.
pub fn last_line(err: &[u8], none: &str) -> Vec<u8> {
    String::from_utf8_lossy(err)
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .unwrap_or(none)
        .as_bytes()
        .to_vec()
}

/// E read to its end, its last 4 to 8 KiB kept.
pub fn last_said(mut e: impl std::io::Read) -> Vec<u8> {
    const KEEP: usize = 4096;
    let (mut v, mut b) = (Vec::new(), [0u8; KEEP]);
    loop {
        let n = match e.read(&mut b) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        if v.len() > KEEP {
            v.drain(..v.len() - KEEP);
        }
        v.extend_from_slice(&b[..n]);
    }
    v
}

/// An archive's member names, refused when one leaves its tree (absolute, or a `..` part).
pub fn members_ok(list: &[u8]) -> Result<(), Vec<u8>> {
    for m in list.split(|&c| c == b'\n').filter(|m| !m.is_empty()) {
        let m = m.strip_prefix(b"./".as_slice()).unwrap_or(m);
        if m.starts_with(b"/") || m.split(|&c| c == b'/').any(|p| p == b"..") {
            return Err(cat!("a member outside its tree: ", m));
        }
    }
    Ok(())
}

/// `rm -rf D`, made writable first (a package's read-only folders).
pub fn rm_tree(d: &[u8]) {
    let p = shell::path(d);
    if std::fs::symlink_metadata(&p).is_err() {
        return;
    }
    let mut c = crate::sig::command("chmod");
    c.args(["-R", "u+rwX", "--"])
        .arg(&p)
        .stdin(std::process::Stdio::null());
    let _ = crate::sig::run_status(c);
    let _ = std::fs::remove_dir_all(&p);
}

/// Where the stamp of ROOTS' tree TREE is: beside it. Nothing of omabox's is written or read by name
/// inside a tree, which holds what its package chose.
pub fn stamp_path(roots: &[u8], tree: &[u8]) -> Vec<u8> {
    cat!(roots, "/", STAMP_PREFIX, tree)
}

/// The lock on NAME in the cache's folder DIR (`.lock~NAME`, flock), waited for as long as another
/// `up` holds it (said once, after a second: that one is DOING), and let go when the file is dropped or its holder ends: one at a time fetches a
/// file, or looks at, replaces and vouches for a tree (finding 935).
pub fn lock(dir: &[u8], name: &[u8], doing: &[u8]) -> Result<std::fs::File, Vec<u8>> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    let p = cat!(dir, "/", LOCK_PREFIX, name);
    let no = |e: std::io::Error| cat!("cannot lock ", p, ": ", e.to_string());
    let f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(shell::path(&p))
        .map_err(no)?;
    let since = std::time::Instant::now();
    let mut said = false;
    // SAFETY: flock on a descriptor this function owns.
    while unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let e = std::io::Error::last_os_error();
        if !matches!(e.raw_os_error(), Some(libc::EWOULDBLOCK | libc::EINTR)) {
            return Err(no(e));
        }
        if !said && since.elapsed() >= std::time::Duration::from_secs(1) {
            said = true;
            crate::exit::say(cat!(
                "note: --pkg: another omabox is ",
                doing,
                ": waiting for it"
            ));
        }
        crate::sig::sleep(std::time::Duration::from_millis(50));
    }
    Ok(f)
}

/// Which folder D is (its device and inode; a link is none), so that a stamp vouches only for the one
/// it was written for, not for another put under the same name since (an older omabox's, a copy).
fn folder_id(d: &[u8]) -> Option<Vec<u8>> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(shell::path(d)).ok()?;
    m.is_dir()
        .then(|| format!("{}:{}", m.dev(), m.ino()).into_bytes())
}

/// BASE's Nth name in the cache's root: itself, then BASE.1...
pub fn numbered(base: &[u8], n: u32) -> Vec<u8> {
    if n == 0 {
        base.to_vec()
    } else {
        cat!(base, ".", n.to_string())
    }
}

/// FROM renamed TO, never over anything there (a rename replaces an empty folder).
pub fn rename_new(from: &[u8], to: &[u8]) -> std::io::Result<()> {
    let c = |p: &[u8]| std::ffi::CString::new(p).map_err(std::io::Error::other);
    let (a, b) = (c(from)?, c(to)?);
    // SAFETY: two NUL-terminated paths.
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// The stamp of ROOTS' tree NAME, when it vouches for the folder there now.
pub fn stamp_of(roots: &[u8], name: &[u8]) -> Option<Vec<u8>> {
    let st = std::fs::read(shell::path(&stamp_path(roots, name))).ok()?;
    let id = folder_id(&cat!(roots, "/", name))?;
    (stamp_line(&st, b"folder")? == id).then_some(st)
}

/// Stamp ST's value for K.
pub fn stamp_line(st: &[u8], k: &[u8]) -> Option<Vec<u8>> {
    st.split(|&c| c == b'\n')
        .find_map(|l| l.strip_prefix(&cat!(k, " ")[..]).map(<[u8]>::to_vec))
}

/// F's time set to now: when the tree it is the stamp of was last used, for pkgprune.
pub fn touch(f: &[u8]) {
    if let Ok(f) = std::fs::File::options().append(true).open(shell::path(f)) {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
}

/// FILE (verified as T's) unpacked into ROOTS/NAME~HASH, once per file: a tree whose stamp names this
/// file's hash and that very folder is kept. A tree is never replaced, since a box may have it mounted
/// (#577): one there that no stamp vouches for is passed over, for NAME~HASH.1. The stamp is written
/// before its tree is put at its name, both under the tree's lock, so another `up` of the same package
/// waits, then finds this one's tree. Never its metadata nor its scriptlet (said, never run).
pub fn unpack(t: &Target, file: &Held, roots: &[u8], signer: &[u8]) -> Result<Laid, Vec<u8>> {
    let why = |w: Vec<u8>| cat!("up: --pkg: cannot unpack ", t.file(), ": ", w);
    let sum = file.sha256();
    if sum.len() < HASH_LEN {
        return Err(why(b"cannot hash it (sha256sum)".to_vec()));
    }
    let base = t.tree(&sum);
    let _lock =
        lock(roots, &base, &cat!("unpacking ", t.file())).map_err(|e| cat!("up: --pkg: ", e))?;
    let laid = |name: &[u8], scriptlet: bool| {
        let mut l = layout(t, &cat!(roots, "/", name), scriptlet, signer);
        l.sum.clone_from(&sum);
        l
    };
    // (the version too: an older file served as T has its tree by its hash, unpacked when it was the
    // newest, and is refused below as it would be with none)
    let vouches = |st: &[u8]| {
        let is = |k: &[u8], v: &[u8]| stamp_line(st, k).as_deref() == Some(v);
        is(b"sha256", &sum) && is(b"name", &t.name) && is(b"version", &t.version)
    };
    let mut free = None;
    for n in 0..100 {
        let name = numbered(&base, n);
        if let Some(st) = stamp_of(roots, &name)
            && vouches(&st)
        {
            touch(&stamp_path(roots, &name));
            return Ok(laid(
                &name,
                stamp_line(&st, b"scriptlet").as_deref() == Some(b"yes"),
            ));
        }
        if std::fs::symlink_metadata(shell::path(&cat!(roots, "/", name))).is_err() {
            free = Some(name);
            break;
        }
    }
    let name = free.ok_or_else(|| why(cat!("no free name for its tree in ", roots)))?;
    let list = bsdtar_on(&[b"-tf", b"-"], file).map_err(why)?;
    members_ok(&list).map_err(why)?;
    let scriptlet = list
        .split(|&c| c == b'\n')
        .any(|m| m == b".INSTALL" || m == b"./.INSTALL");
    let info = bsdtar_on(&[b"-xOf", b"-", b".PKGINFO"], file).map_err(why)?;
    pkginfo_check(&info, t).map_err(why)?;
    let tmp = cat!(roots, "/", TMP_PREFIX, own_suffix(), "-", name);
    std::fs::create_dir_all(shell::path(&tmp)).map_err(|e| why(e.to_string().into_bytes()))?;
    let mut a: Vec<&[u8]> = vec![b"-xf", b"-", b"-C", &tmp, b"--no-same-owner"];
    for m in META {
        a.push(b"--exclude");
        a.push(m.as_bytes());
    }
    if let Err(e) = bsdtar_on(&a, file) {
        rm_tree(&tmp);
        return Err(why(e));
    }
    let rec = cat!(
        "sha256 ",
        sum,
        "\nfolder ",
        // (this tree's whatever is put at its name later: a rename keeps the inode)
        folder_id(&tmp).unwrap_or_default(),
        "\nname ",
        t.name,
        "\nversion ",
        t.version,
        "\nsigner ",
        signer,
        "\nscriptlet ",
        if scriptlet { "yes" } else { "no" },
        "\n"
    );
    let stamp = stamp_path(roots, &name);
    let part = cat!(tmp, ".stamp");
    let put = std::fs::write(shell::path(&part), rec)
        .and_then(|()| std::fs::rename(shell::path(&part), shell::path(&stamp)))
        .and_then(|()| rename_new(&tmp, &cat!(roots, "/", name)));
    if let Err(e) = put {
        let _ = std::fs::remove_file(shell::path(&part));
        let _ = std::fs::remove_file(shell::path(&stamp));
        rm_tree(&tmp);
        return Err(why(e.to_string().into_bytes()));
    }
    Ok(laid(&name, scriptlet))
}

/// What of the tree at ROOT the box gets: usr, etc, each folder of opt (but omabox's own); the rest
/// is said as left out.
pub fn layout(t: &Target, root: &[u8], scriptlet: bool, signer: &[u8]) -> Laid {
    let dir = |p: &[u8]| std::fs::symlink_metadata(shell::path(p)).is_ok_and(|m| m.is_dir());
    let mut l = Laid {
        t: t.clone(),
        root: root.to_vec(),
        scriptlet,
        signer: signer.to_vec(),
        ..Laid::default()
    };
    for n in shell::glob(&shell::path(root), false) {
        let p = cat!(root, "/", n);
        match n.as_slice() {
            b"usr" if dir(&p) => l.usr = true,
            b"etc" if dir(&p) => l.etc = true,
            b"opt" if dir(&p) => {
                for o in shell::glob(&shell::path(&p), false) {
                    if o != b"omabox" && dir(&cat!(p, "/", o)) {
                        l.opt.push(o);
                    } else {
                        l.left_out.push(cat!("/opt/", o));
                    }
                }
            }
            _ => l.left_out.push(cat!("/", n)),
        }
    }
    l
}

/// The whole of `--pkg NAMES`: resolved, fetched, every signature checked against KEYRING, then
/// unpacked. Nothing is unpacked unless every package's signature is good. An `aur/NAME` (#558) is
/// omabox's own build of that AUR recipe, taken only under that name: its file must be the one the
/// build recorded (its sha256), and what it needs that the host lacks comes from the repositories
/// (or another named aur/ build), never from the AUR by itself. With it, the hold that keeps pkgprune
/// from every tree until the box has them mounted.
pub fn lay(names: &[Vec<u8>]) -> Result<(Vec<Laid>, crate::pkgprune::Hold), Vec<u8>> {
    if crate::procfs::uid() == 0 {
        return Err(
            b"up: --pkg is refused as root: its cache is the user's, never root's".to_vec(),
        );
    }
    let cache = cache();
    let files = files();
    let roots = roots();
    for d in [&cache, &files, &roots] {
        own_dir(d)?;
    }
    let hold = crate::pkgprune::hold(&roots).map_err(|e| cat!("up: --pkg: ", e))?;
    let (aur_names, repo_names): (Vec<Vec<u8>>, Vec<Vec<u8>>) =
        names.iter().cloned().partition(|n| n.starts_with(b"aur/"));
    let aur = aur_builds(&aur_names, &repo_names)?;
    let mut all = repo_names.clone();
    for n in aur_needs(&aur)? {
        if !all.contains(&n) {
            all.push(n);
        }
    }
    let targets = if all.is_empty() {
        Vec::new()
    } else {
        resolve(&all, &repo_names)?
    };
    let mut fetched = Vec::new();
    let mut checked = Vec::new();
    for t in &targets {
        let (f, s) = fetch(t, &files, &mut fetched)?;
        match verify(&f, &s, KEYRING.as_bytes()) {
            Ok(who) => checked.push((t, f, who)),
            Err(why) => {
                // (never kept: the next up fetches it again)
                let _ = std::fs::remove_file(shell::path(&f.path));
                let _ = std::fs::remove_file(shell::path(&s));
                return Err(cat!(
                    "up: --pkg: refusing ",
                    t.name,
                    " ",
                    t.version,
                    ": ",
                    why,
                    "; nothing was unpacked"
                ));
            }
        }
    }
    let mut laid = Vec::new();
    for (t, f, who) in checked {
        laid.push(unpack(t, &f, &roots, &who)?);
    }
    for (t, f, b) in &aur {
        let signer = cat!(
            "omabox's build from the AUR at ",
            &b.commit[..12],
            ", unsigned"
        );
        let mut l = unpack(t, f, &roots, &signer)?;
        l.aur_commit.clone_from(&b.commit);
        laid.push(l);
    }
    Ok((laid, hold))
}

/// An aur/NAME's target, its file in the cache (held open) and its record.
type AurBuild = (Target, Held, crate::aur::Built);

/// The aur/NAME words' builds: each one omabox recorded, its file the one recorded (a regular file
/// whose sha256 the record names). Refused: none built, a file changed, a name also asked from a
/// repository.
fn aur_builds(aur_names: &[Vec<u8>], repo_names: &[Vec<u8>]) -> Result<Vec<AurBuild>, Vec<u8>> {
    let mut v = Vec::new();
    for n in aur_names {
        let name = &n[4..];
        let Some(b) = crate::aur::built(name) else {
            return Err(cat!(
                "up: --pkg: aur/",
                name,
                ": omabox has built no ",
                name,
                " (omabox aur build ",
                name,
                ": its recipe shown, read, then built in a box)"
            ));
        };
        if repo_names.iter().any(|r| bare(r) == b.name.as_slice()) {
            return Err(cat!(
                "up: --pkg: ",
                name,
                " asked both from a repository and as aur/",
                name,
                ": one of them"
            ));
        }
        let file = cat!(crate::aur::built_dir(name), "/", b.file);
        let held = Held::open(&file).ok();
        let regular = held.is_some();
        let Some(held) = held.filter(|h| h.sha256() == b.sha256) else {
            return Err(cat!(
                "up: --pkg: aur/",
                name,
                ": its package file is not the one omabox built (",
                file,
                if regular {
                    " differs from its record's sha256"
                } else {
                    " is gone or not a file"
                },
                "): build it again (omabox aur build ",
                name,
                ")"
            ));
        };
        let t = Target {
            name: b.name.clone(),
            version: b.version.clone(),
            repo: b"aur".to_vec(),
            url: cat!("file://", file),
            asked: true,
            ..Target::default()
        };
        v.push((t, held, b));
    }
    Ok(v)
}

/// What the AUR builds need that the host lacks and no other named build provides, by name: taken
/// from the repositories. Refused, naming them, when a repository has none of one (an AUR package of
/// its own: build it and name it too).
fn aur_needs(aur: &[AurBuild]) -> Result<Vec<Vec<u8>>, Vec<u8>> {
    let deps: Vec<Vec<u8>> = aur.iter().flat_map(|(_, _, b)| b.depends.clone()).collect();
    let lacks = crate::aur::host_lacks(&deps).map_err(|e| cat!("up: --pkg: ", e))?;
    let mut need: Vec<Vec<u8>> = Vec::new();
    for d in lacks {
        if aur.iter().any(|(_, _, b)| b.provides_dep(&d)) {
            continue;
        }
        let n = crate::aur::dep_name(&d).to_vec();
        if !need.contains(&n) {
            need.push(n);
        }
    }
    let none = crate::aur::in_no_repo(&need).map_err(|e| cat!("up: --pkg: ", e))?;
    if !none.is_empty() {
        let who: Vec<Vec<u8>> = aur.iter().map(|(t, _, _)| cat!("aur/", t.name)).collect();
        return Err(cat!(
            "up: --pkg: ",
            who.join(&b", "[..]),
            " needs ",
            none.join(&b", "[..]),
            ", in none of pacman's repositories: build each (omabox aur build NAME) and add --pkg aur/NAME"
        ));
    }
    Ok(need)
}

/// The lower layers of an overlay too long for one mount option: refused, with the count.
pub fn overlay_too_long(layers: &[Vec<u8>]) -> bool {
    layers.iter().map(|l| l.len() + 1).sum::<usize>() > OVERLAY_MAX
}

/// up's one line about them: `packages over the box's /usr: waybar 0.16.0-3 (extra), with 11 the host
/// lacks: ...; signatures good (pacman's keyring)`; an AUR build (#558) said as omabox's, unsigned.
pub fn up_line(laid: &[Laid]) -> Vec<u8> {
    let word = |l: &Laid| {
        if !l.t.provides_for.is_empty() {
            return cat!(
                l.t.provides_for,
                ": ",
                l.t.name,
                " ",
                l.t.version,
                " (provides it)"
            );
        }
        cat!(
            if l.t.is_aur() { "aur/" } else { "" },
            l.t.name,
            " ",
            l.t.version
        )
    };
    let asked: Vec<Vec<u8>> = laid.iter().filter(|l| l.t.asked).map(word).collect();
    let deps: Vec<Vec<u8>> = laid.iter().filter(|l| !l.t.asked).map(word).collect();
    let mut s = cat!("packages over the box's /usr: ", asked.join(&b", "[..]));
    if !deps.is_empty() {
        s = cat!(
            s,
            if asked.is_empty() { "" } else { ", " },
            "with ",
            deps.len().to_string(),
            " the host lacks (",
            deps.join(&b", "[..]),
            ")"
        );
    }
    let aur: Vec<Vec<u8>> = laid
        .iter()
        .filter(|l| l.t.is_aur())
        .map(|l| {
            cat!(
                "aur/",
                l.t.name,
                " at ",
                &l.aur_commit[..l.aur_commit.len().min(12)]
            )
        })
        .collect();
    if aur.is_empty() {
        return cat!(
            s,
            "; every signature good in pacman's keyring, nothing installed"
        );
    }
    cat!(
        s,
        "; ",
        aur.join(&b", "[..]),
        ": omabox's own build from the AUR, unsigned",
        if laid.iter().any(|l| !l.t.is_aur()) {
            "; every other signature good in pacman's keyring"
        } else {
            ""
        },
        "; nothing installed"
    )
}

/// The notes beside up_line: a scriptlet not run, what was left out.
pub fn notes(laid: &[Laid]) -> Vec<Vec<u8>> {
    let mut v = Vec::new();
    let sc: Vec<&[u8]> = laid
        .iter()
        .filter(|l| l.scriptlet)
        .map(|l| l.t.name.as_slice())
        .collect();
    if !sc.is_empty() {
        v.push(cat!(
            "note: --pkg: ",
            sc.join(&b", "[..]),
            if sc.len() == 1 { " has" } else { " have" },
            " an install scriptlet, not run (what it would do as root, users, groups, services, is not in the box)"
        ));
    }
    for l in laid.iter().filter(|l| !l.left_out.is_empty()) {
        v.push(cat!(
            "note: --pkg: ",
            l.t.name,
            "'s ",
            l.left_out.join(&b", "[..]),
            " not in the box (only its /usr, /etc and /opt are laid in)"
        ));
    }
    v
}

/// box.json's `pkgs`: each package laid in, with its version and repository, whether it was asked
/// for, who signed it and whether it has a scriptlet (not run); an AUR build's repo `aur`, `signed`
/// false and its `aur_commit` (#558).
pub fn json(laid: &[Laid]) -> Value {
    let s = crate::json::bytes;
    Value::Array(
        laid.iter()
            .map(|l| {
                let mut m = Map::new();
                m.insert("name".into(), s(&l.t.name));
                m.insert("version".into(), s(&l.t.version));
                m.insert("repo".into(), s(&l.t.repo));
                m.insert("asked".into(), Value::Bool(l.t.asked));
                if !l.t.provides_for.is_empty() {
                    m.insert("provides_for".into(), s(&l.t.provides_for));
                }
                m.insert("signer".into(), s(&l.signer));
                m.insert("scriptlet".into(), Value::Bool(l.scriptlet));
                m.insert("signed".into(), Value::Bool(!l.t.is_aur()));
                if !l.aur_commit.is_empty() {
                    m.insert("aur_commit".into(), s(&l.aur_commit));
                }
                Value::Object(m)
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/pkg");
    const T_FILE: &str = "omabox-t-1-1-any.pkg.tar.zst";

    fn fixture() -> Target {
        Target {
            name: b"omabox-t".to_vec(),
            version: b"1-1".to_vec(),
            repo: b"test".to_vec(),
            url: cat!("file://", FIX, "/", T_FILE),
            asked: true,
            provides_for: Vec::new(),
        }
    }

    fn held(f: &[u8]) -> Held {
        Held::open(f).unwrap_or_else(|e| panic!("{}", String::from_utf8_lossy(&e)))
    }

    /// A scratch dir under the test's temp dir, empty.
    fn scratch(tag: &str) -> Vec<u8> {
        let d = std::env::temp_dir().join(format!("omabox-pkg-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        shell::bytes(&d).to_vec()
    }

    /// A keyring like pacman's: the fixture's signer trusted, the other key in it but untrusted
    /// (WITH_UNTRUSTED), or not in it at all. None when gpg is not here.
    fn keyring(tag: &str, with_untrusted: bool) -> Option<Vec<u8>> {
        if !crate::exec::executable_on_path(b"gpg") {
            return None;
        }
        let h = cat!(scratch(tag), "/gnupg");
        std::fs::create_dir_all(shell::path(&h)).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(shell::path(&h), std::fs::Permissions::from_mode(0o700)).unwrap();
        // (a pubring.gpg and a common.conf: gpg keeps its old keyring, no keyboxd started)
        std::fs::write(shell::path(&cat!(h, "/common.conf")), b"").unwrap();
        std::fs::write(shell::path(&cat!(h, "/pubring.gpg")), b"").unwrap();
        let g = |args: &[&str]| {
            let st = std::process::Command::new("gpg")
                .arg("--homedir")
                .arg(shell::path(&h))
                .args(["--batch", "--quiet", "--no-autostart"])
                .args(args)
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(st.success(), "gpg {args:?}");
        };
        g(&["--import", &format!("{FIX}/trusted.asc")]);
        if with_untrusted {
            g(&["--import", &format!("{FIX}/untrusted.asc")]);
        }
        g(&["--import-ownertrust", &format!("{FIX}/ownertrust.txt")]);
        g(&["--check-trustdb"]);
        Some(h)
    }

    #[test]
    fn names() {
        let mut have = Vec::new();
        names_spec(b"waybar,matugen", &mut have).unwrap();
        names_spec(b"extra/libfoo++,waybar", &mut have).unwrap();
        assert_eq!(
            have,
            vec![
                b"waybar".to_vec(),
                b"matugen".to_vec(),
                b"extra/libfoo++".to_vec()
            ]
        );
        for bad in [
            &b""[..],
            b",",
            b"-Syu",
            b"a b",
            b"../x",
            b"a/b/c",
            b".x",
            b"x;rm",
        ] {
            assert!(names_spec(bad, &mut Vec::new()).is_err(), "{bad:?}");
        }
        assert!(name_ok(b"lib32-glibc") && name_ok(b"gtk-layer-shell") && name_ok(b"python@3"));
    }

    #[test]
    fn targets_parsed() {
        let out = b"libsigc++ 2.12.2-1 extra https://m.example/extra/os/x86_64/libsigc++-2.12.2-1-x86_64.pkg.tar.zst\n\
waybar 0.16.0-3 extra https://m.example/extra/os/x86_64/waybar-0.16.0-3-x86_64.pkg.tar.zst\n\
local 1-1 mine file:///srv/repo/local-1-1-any.pkg.tar.xz\n";
        let v = parse_targets(out, &[b"extra/waybar".to_vec()]).unwrap();
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].name, b"libsigc++");
        assert!(!v[0].asked && v[1].asked && !v[2].asked);
        assert_eq!(v[1].file(), b"waybar-0.16.0-3-x86_64.pkg.tar.zst");
        assert_eq!(v[2].file(), b"local-1-1-any.pkg.tar.xz");
        for bad in [
            &b"waybar 0.16.0-3 extra\n"[..],
            b"waybar 0.16.0-3 extra ftp://m/waybar-0.16.0-3-x86_64.pkg.tar.zst\n",
            b"waybar 0.16.0-3 extra https://m/waybar.tar.gz\n",
            b"waybar 0.16.0-3 extra https://m/.pkg.tar.zst\n",
            b"-x 1 extra https://m/x-1-any.pkg.tar.zst\n",
            b"",
        ] {
            assert!(
                parse_targets(bad, &[]).is_err(),
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    #[test]
    fn pacman_said() {
        let r = pacman_refusal(b"error: target not found: caelestia-shell\n");
        assert!(r.ends_with(b"caelestia-shell is in none of pacman's repositories (an AUR package, or a typo? build an AUR one in a box first: omabox aur build NAME, then --pkg aur/NAME)"), "{}", String::from_utf8_lossy(&r));
        let r = pacman_refusal(b"warning: database file for 'core' does not exist (use '-Sy')\n");
        assert!(r.contains_str(b"no sync databases"));
        assert!(r.contains_str(b"omabox never runs it"));
    }

    #[test]
    fn verdicts() {
        let good = b"[GNUPG:] NEWSIG\n[GNUPG:] GOODSIG 9B7A287D9A2EC608 David Runge <dvzrv@archlinux.org>\n[GNUPG:] VALIDSIG 62CC 2026-08-09 0 4 0 22 10 00 991F\n[GNUPG:] TRUST_FULLY 0 pgp\n";
        assert_eq!(
            status_verdict(good, 0).unwrap(),
            b"David Runge <dvzrv@archlinux.org>"
        );
        assert!(status_verdict(good, 1).is_err(), "gpg's status counts too");
        let untrusted = b"[GNUPG:] NEWSIG\n[GNUPG:] GOODSIG AB x\n[GNUPG:] VALIDSIG AB\n[GNUPG:] TRUST_UNDEFINED 0 pgp\n";
        assert!(
            status_verdict(untrusted, 0)
                .unwrap_err()
                .contains_str(b"does not trust")
        );
        let marginal = b"[GNUPG:] NEWSIG\n[GNUPG:] GOODSIG AB x\n[GNUPG:] VALIDSIG AB\n[GNUPG:] TRUST_MARGINAL 0 pgp\n";
        assert!(status_verdict(marginal, 0).is_err());
        let bad = b"[GNUPG:] NEWSIG\n[GNUPG:] BADSIG AB x\n";
        assert!(
            status_verdict(bad, 1)
                .unwrap_err()
                .contains_str(b"bad signature")
        );
        let nokey =
            b"[GNUPG:] NEWSIG\n[GNUPG:] ERRSIG AB 22 10 00 1 9 FPR\n[GNUPG:] NO_PUBKEY AB\n";
        assert!(
            status_verdict(nokey, 2)
                .unwrap_err()
                .contains_str(b"not in pacman's keyring")
        );
        let revoked = b"[GNUPG:] NEWSIG\n[GNUPG:] REVKEYSIG AB x\n[GNUPG:] VALIDSIG AB\n[GNUPG:] TRUST_FULLY 0 pgp\n";
        assert!(
            status_verdict(revoked, 0)
                .unwrap_err()
                .contains_str(b"revoked")
        );
        // two signatures: both must hold
        let two = [&good[..], &untrusted[..]].concat();
        assert!(status_verdict(&two, 0).is_err());
        assert!(status_verdict(b"", 2).is_err());
        assert!(status_verdict(b"[GNUPG:] NODATA 1\n", 2).is_err());
    }

    #[test]
    fn pkginfo() {
        let t = fixture();
        assert!(pkginfo_check(b"pkgname = omabox-t\npkgver = 1-1\n", &t).is_ok());
        assert!(
            pkginfo_check(b"pkgname = omabox-t\npkgver = 0-1\n", &t).is_err(),
            "an older one under its name"
        );
        assert!(pkginfo_check(b"pkgname = other\npkgver = 1-1\n", &t).is_err());
        assert!(pkginfo_check(b"", &t).is_err());
    }

    #[test]
    fn members() {
        assert!(members_ok(b".PKGINFO\nusr/\nusr/bin/x\n./etc/x\n").is_ok());
        assert!(members_ok(b"usr/../../x\n").is_err());
        assert!(members_ok(b"/etc/passwd\n").is_err());
    }

    /// The fixture's real signature, checked with gpg: good by the trusted key; refused tampered,
    /// by a key the keyring does not trust, or by one it lacks.
    #[test]
    fn signatures_with_gpg() {
        let Some(h) = keyring("sig", true) else {
            return;
        };
        let f = cat!(FIX, "/", T_FILE);
        let who = verify(&held(&f), &cat!(f, ".sig"), &h).unwrap();
        assert_eq!(who, b"omabox test signer <signer@omabox.invalid>");
        assert!(
            verify(&held(&f), &cat!(FIX, "/untrusted.sig"), &h)
                .unwrap_err()
                .contains_str(b"does not trust")
        );
        let d = scratch("sigt");
        let bad = cat!(d, "/", T_FILE);
        let mut bytes = std::fs::read(shell::path(&f)).unwrap();
        bytes.push(b'x');
        std::fs::write(shell::path(&bad), bytes).unwrap();
        assert!(
            verify(&held(&bad), &cat!(f, ".sig"), &h)
                .unwrap_err()
                .contains_str(b"bad signature")
        );
        let h2 = keyring("sig2", false).unwrap();
        assert!(
            verify(&held(&f), &cat!(FIX, "/untrusted.sig"), &h2)
                .unwrap_err()
                .contains_str(b"not in pacman's keyring")
        );
        // (a signature file that is no signature)
        let junk = cat!(d, "/junk.sig");
        std::fs::write(shell::path(&junk), b"not a signature").unwrap();
        assert!(verify(&held(&f), &junk, &h).is_err());
    }

    /// The verified fixture unpacked: its usr, etc and opt kept, its metadata and scriptlet not,
    /// /var said as left out; a second unpack reuses the tree; one no stamp vouches for is left as it is.
    #[test]
    fn unpacked() {
        if !crate::exec::executable_on_path(b"bsdtar") {
            return;
        }
        let roots = scratch("unpack");
        let t = fixture();
        let f = cat!(FIX, "/", T_FILE);
        let l = unpack(&t, &held(&f), &roots, b"signer").unwrap();
        let base = t.tree(&sha256(&f));
        assert_eq!(
            base,
            cat!("omabox-t~", &sha256(&f)[..16]),
            "named by the file's hash"
        );
        assert_eq!(l.root, cat!(roots, "/", base));
        assert!(l.usr && l.etc && l.scriptlet);
        assert_eq!(l.opt, vec![b"omabox-t".to_vec()]);
        assert_eq!(l.left_out, vec![b"/var".to_vec()]);
        let r = shell::path(&l.root).to_path_buf();
        assert!(r.join("usr/bin/omabox-t").is_file());
        for m in META {
            assert!(!r.join(m).exists(), "{m} unpacked");
        }
        let n: Vec<_> = std::fs::read_dir(shell::path(&roots))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(
            n.len(),
            3,
            "the tree, its stamp and its lock, no temp tree left"
        );
        // (kept: a file made in it stays)
        std::fs::write(r.join("kept"), b"").unwrap();
        let again = unpack(&t, &held(&f), &roots, b"signer").unwrap();
        assert!(again.scriptlet && r.join("kept").exists());
        // (a stamp that names another file: that tree is passed over, never changed: a box may have it)
        let stamp = shell::path(&stamp_path(&roots, &base)).to_path_buf();
        let was = std::fs::read(&stamp).unwrap();
        std::fs::write(&stamp, b"sha256 0\n").unwrap();
        let l = unpack(&t, &held(&f), &roots, b"signer").unwrap();
        assert_eq!(l.root, cat!(roots, "/", base, ".1"));
        assert!(r.join("kept").exists() && !shell::path(&cat!(l.root, "/kept")).exists());
        rm_tree(&l.root);
        std::fs::remove_file(shell::path(&stamp_path(&roots, &cat!(base, ".1")))).unwrap();
        // (another folder put in the tree's place: its stamp is not for that one)
        std::fs::write(&stamp, was).unwrap();
        std::fs::rename(&r, r.with_extension("was")).unwrap();
        std::fs::create_dir(&r).unwrap();
        let l = unpack(&t, &held(&f), &roots, b"signer").unwrap();
        assert_eq!(l.root, cat!(roots, "/", base, ".1"));
        assert!(shell::path(&cat!(l.root, "/usr/bin/omabox-t")).is_file());
        rm_tree(shell::bytes(&r.with_extension("was")));
        let count = || {
            std::fs::read_dir(shell::path(&roots))
                .unwrap()
                .flatten()
                .count()
        };
        let before = count();
        // (a file whose .PKGINFO is another package's: refused, nothing left)
        let mut other = t.clone();
        other.version = b"2-1".to_vec();
        other.url = cat!("file:///x/omabox-t-2-1-any.pkg.tar.zst");
        assert!(
            unpack(&other, &held(&f), &roots, b"")
                .unwrap_err()
                .contains_str(b".PKGINFO says omabox-t 1-1")
        );
        // (though that very file, under its own version, has a tree here)
        assert_eq!(count(), before, "nothing of the refused one");
    }

    /// A package of this test's own: SRC's files packed as omabox-t 1-1. None without bsdtar.
    fn packed(d: &[u8], src: &std::path::Path) -> Option<Vec<u8>> {
        if !crate::exec::executable_on_path(b"bsdtar") {
            return None;
        }
        std::fs::create_dir_all(src.join("usr/bin")).unwrap();
        std::fs::write(src.join("usr/bin/omabox-t"), b"x").unwrap();
        std::fs::write(src.join(".PKGINFO"), "pkgname = omabox-t\npkgver = 1-1\n").unwrap();
        let f = cat!(d, "/omabox-t-1-1-any.pkg.tar.gz");
        bsdtar(&[b"-czf", &f, b"-C", shell::bytes(src), b"."]).unwrap();
        Some(f)
    }

    /// A package with links named as omabox's stamp, in it and as it is called beside it (finding
    /// 932): the file they point to is never written, and what a tree says of itself never trusted.
    #[test]
    fn stamp_never_in_the_tree() {
        let d = scratch("stamp");
        let victim = shell::path(&cat!(d, "/victim")).to_path_buf();
        std::fs::write(&victim, b"keep me").unwrap();
        let src = shell::path(&cat!(d, "/src")).to_path_buf();
        std::fs::create_dir(&src).unwrap();
        let t = fixture();
        for n in [".omabox-pkg".to_string(), format!("{STAMP_PREFIX}omabox-t")] {
            std::os::unix::fs::symlink(&victim, src.join(n)).unwrap();
        }
        let Some(f) = packed(&d, &src) else {
            return;
        };
        let roots = cat!(d, "/root");
        std::fs::create_dir(shell::path(&roots)).unwrap();
        let l = unpack(&t, &held(&f), &roots, b"signer").unwrap();
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep me");
        assert!(l.usr && l.sum == sha256(&f));
        let r = shell::path(&l.root).to_path_buf();
        assert!(
            r.join(".omabox-pkg").is_symlink(),
            "the package's, as it is"
        );
        // (an older omabox's tree: a stamp inside it naming this file, none beside it)
        std::fs::remove_file(shell::path(&stamp_path(&roots, &t.tree(&l.sum)))).unwrap();
        std::fs::remove_file(r.join(".omabox-pkg")).unwrap();
        std::fs::write(
            r.join(".omabox-pkg"),
            cat!("sha256 ", sha256(&f), "\nscriptlet no\n"),
        )
        .unwrap();
        std::fs::write(r.join("usr/bin/omabox-t"), b"another").unwrap();
        let l = unpack(&t, &held(&f), &roots, b"signer").unwrap();
        let got = std::fs::read(shell::path(&cat!(l.root, "/usr/bin/omabox-t"))).unwrap();
        assert_eq!(got, b"x");
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep me");
        rm_tree(&d);
    }

    /// Runs this test binary's test NAME again as N processes at once, WHAT their part (in
    /// OMABOX_T_PART), with stand-ins of the tools in TOOLS (name, and what it does first) before
    /// PATH's: each says its name and arguments in D/log, then runs the real one.
    fn at_once(d: &[u8], name: &str, what: &[&str], tools: &[(&str, &str)]) -> Vec<bool> {
        let bin = shell::path(&cat!(d, "/bin")).to_path_buf();
        std::fs::create_dir_all(&bin).unwrap();
        for (t, first) in tools {
            let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
                .map(|p| p.join(t))
                .find(|p| p.is_file())
                .unwrap();
            let f = bin.join(t);
            let text = format!(
                "#!/bin/sh\necho \"{t} $*\" >> '{}'\n{first}\nexec {} \"$@\"\n",
                shell::path(&cat!(d, "/log")).display(),
                real.display()
            );
            std::fs::write(&f, text).unwrap();
            std::fs::set_permissions(&f, std::os::unix::fs::PermissionsExt::from_mode(0o755))
                .unwrap();
        }
        let path = std::env::join_paths(
            std::iter::once(bin).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        let run: Vec<_> = what
            .iter()
            .map(|w| {
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", &format!("pkg::tests::{name}")])
                    .stdout(std::process::Stdio::null())
                    .env("PATH", &path)
                    .env("OMABOX_T_DIR", shell::path(d))
                    .env("OMABOX_T_PART", w)
                    .spawn()
                    .unwrap()
            })
            .collect();
        run.into_iter()
            .map(|mut c| c.wait().unwrap().success())
            .collect()
    }

    /// at_once's own process: D and its part.
    fn part() -> Option<(Vec<u8>, String)> {
        let d = std::env::var_os("OMABOX_T_DIR")?;
        Some((
            shell::bytes(std::path::Path::new(&d)).to_vec(),
            std::env::var("OMABOX_T_PART").ok()?,
        ))
    }

    /// Two ups unpacking one package at the same time (finding 935; bsdtar made slow): one unpacks,
    /// the other waits and takes its tree. Another build of the same version has a tree of its own, the
    /// first's as it was (#577), and what each stamp says is what its tree holds.
    #[test]
    fn one_unpacks_at_a_time() {
        if let Some((d, w)) = part() {
            let f = cat!(d, "/", w, "/omabox-t-1-1-any.pkg.tar.gz");
            let l = unpack(&fixture(), &held(&f), &cat!(d, "/root"), b"signer").unwrap();
            assert!(l.usr);
            return;
        }
        let d = scratch("atonce");
        std::fs::create_dir(shell::path(&cat!(d, "/root"))).unwrap();
        let src = shell::path(&cat!(d, "/src")).to_path_buf();
        for b in ["a", "b"] {
            let to = cat!(d, "/", b);
            std::fs::create_dir(shell::path(&to)).unwrap();
            std::fs::create_dir_all(&src).unwrap();
            std::fs::write(src.join("which"), b).unwrap();
            if packed(&to, &src).is_none() {
                return;
            }
        }
        let count = |d: &[u8]| {
            let log = std::fs::read(shell::path(&cat!(d, "/log"))).unwrap();
            let _ = std::fs::remove_file(shell::path(&cat!(d, "/log")));
            log.split(|&c| c == b'\n')
                .filter(|l| l.starts_with(b"bsdtar -xf "))
                .count()
        };
        let slow = [("bsdtar", "sleep .3")];
        let name = "one_unpacks_at_a_time";
        assert_eq!(at_once(&d, name, &["a", "a", "a"], &slow), [true; 3]);
        assert_eq!(count(&d), 1, "one of the three unpacked it");
        assert_eq!(at_once(&d, name, &["a", "b", "a", "b"], &slow), [true; 4]);
        assert_eq!(count(&d), 1, "b's once, a's kept");
        for w in ["a", "b"] {
            let sum = sha256(&cat!(d, "/", w, "/omabox-t-1-1-any.pkg.tar.gz"));
            let (roots, name) = (cat!(d, "/root"), fixture().tree(&sum));
            let which = std::fs::read(shell::path(&cat!(roots, "/", name, "/which"))).unwrap();
            assert_eq!(which, w.as_bytes());
            let st = stamp_of(&roots, &name).unwrap();
            assert_eq!(stamp_line(&st, b"sha256").unwrap(), sum);
        }
        rm_tree(&d);
    }

    /// Another file under the package's name once its signature is checked (another up's fetch, from a
    /// mirror that serves two; finding 935): what is unpacked and hashed is still the one checked.
    #[test]
    fn unpacks_what_was_checked() {
        let (Some(h), true) = (
            keyring("held", false),
            crate::exec::executable_on_path(b"bsdtar"),
        ) else {
            return;
        };
        let d = scratch("heldf");
        let f = cat!(d, "/", T_FILE);
        std::fs::copy(shell::path(&cat!(FIX, "/", T_FILE)), shell::path(&f)).unwrap();
        let file = held(&f);
        let good = file.sha256();
        verify(&file, &cat!(FIX, "/", T_FILE, ".sig"), &h).unwrap();
        let src = shell::path(&cat!(d, "/src")).to_path_buf();
        let bad = packed(&d, &src).unwrap();
        std::fs::rename(shell::path(&bad), shell::path(&f)).unwrap();
        let roots = cat!(d, "/root");
        std::fs::create_dir(shell::path(&roots)).unwrap();
        let l = unpack(&fixture(), &file, &roots, b"signer").unwrap();
        assert_eq!(l.sum, good);
        let got = std::fs::read(shell::path(&cat!(l.root, "/usr/bin/omabox-t"))).unwrap();
        assert_ne!(got, b"x", "the file put there after the check");
        // (a link, or no file: not opened)
        std::os::unix::fs::symlink(shell::path(&f), shell::path(&cat!(d, "/link"))).unwrap();
        assert!(Held::open(&cat!(d, "/link")).is_err() && Held::open(&d).is_err());
        rm_tree(&d);
    }

    /// Two ups fetching one package at the same time (curl made slow): one fetches, the other waits
    /// and takes its file.
    #[test]
    fn one_fetches_at_a_time() {
        if let Some((d, _)) = part() {
            let mut got = Vec::new();
            let (f, s) = fetch(&fixture(), &cat!(d, "/files"), &mut got).unwrap();
            assert_eq!(f.sha256(), sha256(&cat!(FIX, "/", T_FILE)));
            assert!(shell::path(&s).is_file());
            return;
        }
        if !crate::exec::executable_on_path(b"curl") {
            return;
        }
        let d = scratch("fetch");
        std::fs::create_dir(shell::path(&cat!(d, "/files"))).unwrap();
        let name = "one_fetches_at_a_time";
        let ok = at_once(&d, name, &["a", "b", "c"], &[("curl", "sleep .3")]);
        assert_eq!(ok, [true; 3]);
        let log = std::fs::read(shell::path(&cat!(d, "/log"))).unwrap();
        let n = log.split(|&c| c == b'\n').filter(|l| !l.is_empty()).count();
        assert_eq!(n, 2, "the signature and the package, once each");
        rm_tree(&d);
    }

    /// A package pacman's cache has without its signature (#612; a stand-in pacman): both are fetched
    /// from the server pacman names for an empty cache; none there, said as it is.
    #[test]
    fn unsigned_in_pacmans_cache() {
        if let Some((d, w)) = part() {
            let mut t = fixture();
            t.url = cat!("file://", d, "/cached/", T_FILE);
            let r = fetch(&t, &cat!(d, "/files-", w), &mut Vec::new());
            if w == "there" {
                let (f, s) = r.unwrap();
                assert_eq!(f.sha256(), sha256(&cat!(FIX, "/", T_FILE)));
                assert!(shell::path(&s).is_file());
            } else {
                let e = String::from_utf8(r.unwrap_err()).unwrap();
                assert!(e.contains("cannot fetch the signature of omabox-t 1-1 from file:///"));
                assert!(e.ends_with(
                    ": no such file (pacman's cache has the package without its signature)"
                ));
            }
            return;
        }
        if !["curl", "pacman"]
            .iter()
            .all(|t| crate::exec::executable_on_path(t.as_bytes()))
        {
            return;
        }
        let d = scratch("nosig");
        for s in ["cached", "files-there", "files-none"] {
            std::fs::create_dir(shell::path(&cat!(d, "/", s))).unwrap();
        }
        std::fs::write(shell::path(&cat!(d, "/cached/", T_FILE)), b"another").unwrap();
        for (w, at) in [("there", FIX), ("none", "/nonexistent")] {
            let says = format!("echo 'omabox-t 1-1 test file://{at}/{T_FILE}'; exit 0");
            let ok = at_once(&d, "unsigned_in_pacmans_cache", &[w], &[("pacman", &says)]);
            assert_eq!(ok, [true], "{w}");
        }
        let log = std::fs::read(shell::path(&cat!(d, "/log"))).unwrap();
        assert!(log.contains_str(b"--cachedir ") && log.contains_str(b" test/omabox-t\n"));
        rm_tree(&d);
    }

    /// This test binary's test NAME again as a process, its part W, at D (part()).
    fn as_part(d: &[u8], name: &str, w: &str) -> std::process::Command {
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        c.args(["--exact", "--nocapture", &format!("pkg::tests::{name}")])
            .stdout(std::process::Stdio::null())
            .env("OMABOX_T_DIR", shell::path(d))
            .env("OMABOX_T_PART", w);
        for v in ["http_proxy", "all_proxy", "ALL_PROXY"] {
            c.env_remove(v);
        }
        c
    }

    /// WHAT true within 20 s.
    fn within(what: &str, mut f: impl FnMut() -> bool) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !f() {
            assert!(std::time::Instant::now() < end, "never: {what}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// The curl of an up that was killed (finding 935): asked first and answered last, it opens the
    /// file it writes only once the next up fetches the same package, and goes on after that one has
    /// checked the signature. What was checked stays as it was, and the killed up's part goes.
    #[test]
    fn late_orphan_writes_nothing_checked() {
        use std::io::{Read, Write};
        let get = |d: &[u8]| -> Vec<u8> {
            let port = std::fs::read(shell::path(&cat!(d, "/port"))).unwrap();
            let mut t = fixture();
            t.url = cat!("http://127.0.0.1:", port, "/", T_FILE);
            let r = fetch(&t, &cat!(d, "/files"), &mut Vec::new());
            let (f, s) = r.unwrap_or_else(|e| panic!("{}", String::from_utf8_lossy(&e)));
            verify(
                &f,
                &s,
                &std::fs::read(shell::path(&cat!(d, "/keys"))).unwrap(),
            )
            .unwrap();
            let sum = f.sha256();
            std::fs::write(shell::path(&cat!(d, "/checked")), b"").unwrap();
            let late = shell::path(&cat!(d, "/late")).to_path_buf();
            within("the orphan's end", || late.exists());
            assert_eq!(f.sha256(), sum, "the file checked was written to since");
            sum
        };
        if let Some((d, _)) = part() {
            assert_eq!(get(&d), sha256(&cat!(FIX, "/", T_FILE)));
            return;
        }
        let (Some(h), true) = (
            keyring("latek", false),
            crate::exec::executable_on_path(b"curl"),
        ) else {
            return;
        };
        let d = scratch("late");
        let at = |n: &str| shell::path(&cat!(d, "/", n)).to_path_buf();
        std::fs::create_dir(at("files")).unwrap();
        std::fs::write(at("keys"), &h).unwrap();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        std::fs::write(at("port"), l.local_addr().unwrap().port().to_string()).unwrap();
        // (the next request: its connection and whether it is for the signature)
        let ask = || {
            let mut got = None;
            within("the next request", || {
                got = l.accept().ok();
                got.is_some()
            });
            let (mut s, _) = got.unwrap();
            s.set_read_timeout(Some(std::time::Duration::from_secs(20)))
                .unwrap();
            let (mut q, mut b) = (Vec::new(), [0u8; 1024]);
            while !q.contains_str(b"\r\n\r\n") {
                let n = s.read(&mut b).unwrap();
                assert!(n > 0);
                q.extend_from_slice(&b[..n]);
            }
            let sig = q.contains_str(b".sig HTTP");
            (s, sig)
        };
        let head = |s: &mut std::net::TcpStream, n: usize| {
            let h = format!("HTTP/1.1 200 OK\r\nContent-Length: {n}\r\nConnection: close\r\n\r\n");
            s.write_all(h.as_bytes()).unwrap();
        };
        let whole = |mut s: std::net::TcpStream, f: &str| {
            let b = std::fs::read(shell::path(&cat!(FIX, "/", f))).unwrap();
            head(&mut s, b.len());
            s.write_all(&b).unwrap();
        };
        let sig = format!("{T_FILE}.sig");
        let evil = [b'x'; 4096];
        let name = "late_orphan_writes_nothing_checked";
        let mut a = as_part(&d, name, "killed").spawn().unwrap();
        let (s, is_sig) = ask();
        assert!(is_sig);
        whole(s, &sig);
        let (mut orphan, is_sig) = ask();
        assert!(!is_sig);
        head(&mut orphan, evil.len());
        a.kill().unwrap();
        a.wait().unwrap();
        let mut b = as_part(&d, name, "next").spawn().unwrap();
        // (the signature the killed one got is fetched again: a pair counts only whole)
        let (s, is_sig) = ask();
        assert!(is_sig);
        whole(s, &sig);
        let (s, is_sig) = ask();
        assert!(!is_sig);
        // (now the orphan has its first byte, so opens its file; the next up's is there already)
        orphan.write_all(&evil[..1]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        whole(s, T_FILE);
        within("the signature checked", || {
            at("checked").exists() || b.try_wait().unwrap_or(None).is_some()
        });
        orphan.write_all(&evil[1..]).unwrap();
        // (curl closes the connection once it has written the file)
        let _ = orphan.read(&mut [0u8; 1]);
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::fs::write(at("late"), b"").unwrap();
        assert!(b.wait().unwrap().success());
        let left: Vec<_> = std::fs::read_dir(at("files"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .filter(|n| n.as_encoded_bytes().ends_with(b".part"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        rm_tree(&d);
    }

    /// Parts left by killed ups go at the next fetch: the package's own (an older omabox's name too),
    /// another's only once a day old.
    #[test]
    fn parts_cleared() {
        let d = scratch("parts");
        let p = |n: &str| shell::path(&cat!(d, "/", n)).to_path_buf();
        for n in [
            "a.zst",
            "a.zst.part",
            "a.zst.sig.1.2.part",
            "b.part",
            "c.part",
        ] {
            std::fs::write(p(n), b"").unwrap();
        }
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(25 * 3600);
        let c = std::fs::File::options().write(true).open(p("c.part"));
        c.unwrap().set_modified(old).unwrap();
        clear_parts(&d, b"a.zst");
        let mut left = shell::glob(&shell::path(&d), false);
        left.sort();
        assert_eq!(left, [b"a.zst".to_vec(), b"b.part".to_vec()]);
        rm_tree(&d);
    }

    /// A lock another omabox holds: what it is waited for is said, once, and not for a short wait.
    #[test]
    fn says_what_it_waits_for() {
        if let Some((d, _)) = part() {
            lock(&d, b"x", b"fetching x").unwrap();
            return;
        }
        let d = scratch("waits");
        for (held_ms, n) in [(300, 0), (2500, 1)] {
            let l = lock(&d, b"x", b"").unwrap();
            let c = as_part(&d, "says_what_it_waits_for", "waits")
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(held_ms));
            drop(l);
            let o = c.wait_with_output().unwrap();
            let e = String::from_utf8_lossy(&o.stderr).into_owned();
            let line = "note: --pkg: another omabox is fetching x: waiting for it\n";
            assert!(o.status.success());
            assert_eq!(e.matches(line).count(), n, "{e}");
        }
        rm_tree(&d);
    }

    /// A tar of N hard links to nothing: bsdtar complains of each on stderr, more than a pipe holds.
    fn complaints(n: usize) -> Vec<u8> {
        let mut tar = Vec::new();
        for i in 0..n {
            let mut h = [0u8; 512];
            let name = format!("usr/link-{i}");
            h[..name.len()].copy_from_slice(name.as_bytes());
            h[100..108].copy_from_slice(b"0000644\0");
            h[108..116].copy_from_slice(b"0000000\0");
            h[116..124].copy_from_slice(b"0000000\0");
            h[124..136].copy_from_slice(b"00000000000\0");
            h[136..148].copy_from_slice(b"00000000000\0");
            h[148..156].copy_from_slice(b"        ");
            h[156] = b'1';
            let to = format!("usr/none-{i}");
            h[157..157 + to.len()].copy_from_slice(to.as_bytes());
            h[257..265].copy_from_slice(b"ustar\x0000");
            let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
            h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
            tar.extend_from_slice(&h);
        }
        tar.extend_from_slice(&[0u8; 1024]);
        tar
    }

    /// What bsdtar says of a hostile package (finding 935): more on stderr than a pipe holds hangs
    /// nothing, and a .PKGINFO of any size is not taken whole.
    #[test]
    fn bsdtar_drained_and_capped() {
        if !crate::exec::executable_on_path(b"bsdtar") {
            return;
        }
        let d = scratch("said");
        let tar = cat!(d, "/links.tar");
        std::fs::write(shell::path(&tar), complaints(4000)).unwrap();
        let to = cat!(d, "/to");
        std::fs::create_dir(shell::path(&to)).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(bsdtar(&[b"-xf", &tar, b"-C", &to])));
        let r = rx.recv_timeout(std::time::Duration::from_secs(30));
        let e = r.expect("bsdtar hangs on its stderr").unwrap_err();
        assert!(e.len() < 500, "its last line alone");
        // (a sparse file: 64 MiB of zeros and more, small once packed)
        let src = shell::path(&cat!(d, "/src")).to_path_buf();
        std::fs::create_dir(&src).unwrap();
        let info = std::fs::File::create(src.join(".PKGINFO")).unwrap();
        info.set_len(SAID_MAX + 1).unwrap();
        let big = cat!(d, "/big.tar.gz");
        bsdtar(&[b"-czf", &big, b"-C", shell::bytes(&src), b".PKGINFO"]).unwrap();
        let r = bsdtar(&[b"-xOf", &big, b".PKGINFO"]).map(|o| o.len());
        let e = r.unwrap_err();
        assert!(e.contains_str(b"over 64 MiB"));
        info.set_len(SAID_MAX).unwrap();
        bsdtar(&[b"-czf", &big, b"-C", shell::bytes(&src), b".PKGINFO"]).unwrap();
        assert!(bsdtar(&[b"-xOf", &big, b".PKGINFO"]).is_ok());
        rm_tree(&d);
    }

    #[test]
    fn said() {
        let mk = |n: &str, asked: bool| Laid {
            t: Target {
                name: n.as_bytes().to_vec(),
                version: b"1-1".to_vec(),
                asked,
                ..Target::default()
            },
            ..Laid::default()
        };
        let mut v = vec![mk("libx", false), mk("waybar", true)];
        assert_eq!(
            String::from_utf8_lossy(&up_line(&v)),
            "packages over the box's /usr: waybar 1-1, with 1 the host lacks (libx 1-1); every signature good in pacman's keyring, nothing installed"
        );
        v[0].scriptlet = true;
        v[1].left_out = vec![b"/var".to_vec()];
        let n = notes(&v);
        assert_eq!(n.len(), 2);
        assert!(n[0].starts_with(b"note: --pkg: libx has an install scriptlet, not run"));
        assert!(n[1].starts_with(b"note: --pkg: waybar's /var not in the box"));
        let j = json(&v);
        assert_eq!(j[1]["name"], "waybar");
        assert_eq!(j[1]["asked"], true);
        assert_eq!(j[0]["scriptlet"], true);
        assert_eq!(j[0]["signed"], true);
    }

    /// A name pacman resolved through provides (finding 906): said as what was asked for, not as a
    /// package the host lacks.
    #[test]
    fn provided_said_as_asked() {
        let out = b"pfetch-rs 2.11.1-1 extra https://m/extra/os/x86_64/pfetch-rs-2.11.1-1-x86_64.pkg.tar.zst\n";
        let mut v = parse_targets(out, &[b"pfetch".to_vec()]).unwrap();
        assert!(!v[0].asked, "pacman's line alone names another package");
        mark_provided(&mut v, b"pfetch", b"pfetch-rs");
        mark_provided(&mut v, b"nope", b"not-listed");
        assert!(v[0].asked);
        assert_eq!(v[0].provides_for, b"pfetch");
        let laid = vec![Laid {
            t: v[0].clone(),
            ..Laid::default()
        }];
        assert_eq!(
            String::from_utf8_lossy(&up_line(&laid)),
            "packages over the box's /usr: pfetch: pfetch-rs 2.11.1-1 (provides it); every signature good in pacman's keyring, nothing installed"
        );
        assert_eq!(json(&laid)[0]["provides_for"], "pfetch");
        assert_eq!(json(&laid)[0]["asked"], true);
    }

    /// An AUR build (#558): said as omabox's, unsigned, with its commit; its tree under aur~; only
    /// an aur/NAME word names one.
    #[test]
    fn aur_marked() {
        let c = b"635e8660af39484a65f39ebf49eb8b859887baf9";
        let a = Laid {
            t: Target {
                name: b"pfetch".to_vec(),
                version: b"1.11.0-1".to_vec(),
                repo: b"aur".to_vec(),
                url: b"file:///c/aur/built/pfetch/pfetch-1.11.0-1-any.pkg.tar.zst".to_vec(),
                asked: true,
                provides_for: Vec::new(),
            },
            aur_commit: c.to_vec(),
            ..Laid::default()
        };
        assert!(a.t.is_aur());
        assert_eq!(
            a.t.tree(b"0123456789abcdef0123"),
            b"aur~pfetch~0123456789abcdef"
        );
        assert_eq!(
            String::from_utf8_lossy(&up_line(std::slice::from_ref(&a))),
            "packages over the box's /usr: aur/pfetch 1.11.0-1; aur/pfetch at 635e8660af39: omabox's own build from the AUR, unsigned; nothing installed"
        );
        let r = Laid {
            t: Target {
                name: b"figlet".to_vec(),
                version: b"2.2.5-6".to_vec(),
                repo: b"extra".to_vec(),
                url: b"https://m/figlet-2.2.5-6-x86_64.pkg.tar.zst".to_vec(),
                asked: true,
                provides_for: Vec::new(),
            },
            ..Laid::default()
        };
        assert_eq!(
            r.t.tree(b"0123456789abcdef0123"),
            b"figlet~0123456789abcdef"
        );
        assert!(up_line(&[r, a.clone()]).ends_with(
            b"omabox's own build from the AUR, unsigned; every other signature good in pacman's keyring; nothing installed"
        ));
        let j = json(&[a]);
        assert_eq!(j[0]["repo"], "aur");
        assert_eq!(j[0]["signed"], false);
        assert_eq!(
            j[0]["aur_commit"],
            "635e8660af39484a65f39ebf49eb8b859887baf9"
        );
        let mut have = Vec::new();
        names_spec(b"aur/pfetch,figlet", &mut have).unwrap();
        assert_eq!(have, vec![b"aur/pfetch".to_vec(), b"figlet".to_vec()]);
    }

    /// aur/NAME with no build of omabox's: refused, saying how to make one (nothing resolved).
    #[test]
    fn aur_unbuilt_refused() {
        let e = aur_builds(&[b"aur/omabox-t-no-such".to_vec()], &[]).unwrap_err();
        assert!(
            String::from_utf8_lossy(&e).contains(
                "omabox has built no omabox-t-no-such (omabox aur build omabox-t-no-such"
            ),
            "{}",
            String::from_utf8_lossy(&e)
        );
    }
}
