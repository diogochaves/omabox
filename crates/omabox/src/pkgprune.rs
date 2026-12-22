//! What of `up --pkg`'s cache goes, and what keeps it (#577, finding 944): package trees and caches
//! no box uses, removed at the end of an `up --pkg`, for at most BUDGET. A box's own bwrap says what it
//! has mounted: its words, in /proc, name each tree, whichever omabox started it. An `up` that has
//! chosen its trees and not mounted them yet holds the cache (`hold`), and nothing is taken from it
//! meanwhile. What goes is first renamed aside, under that lock, then deleted without it.

use crate::cat;
use crate::pkg::{HASH_LEN, LOCK_PREFIX, STAMP_PREFIX, TMP_PREFIX};
use crate::shell;
use std::collections::HashSet;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant, SystemTime};

/// The lock every `up --pkg` shares while it picks and mounts its trees, and a prune takes alone.
const USE_LOCK: &str = ".use";
/// A tree on its way out: this, then a name of its maker's own.
const GONE_PREFIX: &str = ".gone~";
/// How long a prune may delete: what is left goes with the next.
const BUDGET: Duration = Duration::from_millis(200);
const DAY: Duration = Duration::from_secs(24 * 3600);
/// A tree not used for this long goes; one of a package with a tree used since, after a day.
const IDLE: Duration = Duration::from_secs(30 * 24 * 3600);
/// `/proc/self/ns/pid` of the host's own pid namespace (the kernel's PROC_PID_INIT_INO).
const HOST_PIDNS: &[u8] = b"pid:[4026531836]";

/// A lock held until this is dropped: `hold`'s, against pruning.
#[derive(Debug)]
pub struct Hold(std::fs::File);

impl Drop for Hold {
    fn drop(&mut self) {
        // (let go also when a child still has the file open)
        // SAFETY: flock on a descriptor this owns.
        unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}

/// ROOTS/NAME, made when missing, flocked as HOW says, or an error at once.
fn try_lock(roots: &[u8], name: &[u8], how: libc::c_int) -> std::io::Result<Hold> {
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(shell::path(&cat!(roots, "/", name)))?;
    // SAFETY: flock on a descriptor this function owns.
    if unsafe { libc::flock(f.as_raw_fd(), how | libc::LOCK_NB) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(Hold(f))
}

/// ROOTS held: no tree of it is pruned until this is dropped. Shared with other ups; a prune that has
/// it is waited for (it only looks and renames under it).
pub fn hold(roots: &[u8]) -> Result<Hold, Vec<u8>> {
    loop {
        match try_lock(roots, USE_LOCK.as_bytes(), libc::LOCK_SH) {
            Ok(h) => return Ok(h),
            Err(e) if matches!(e.raw_os_error(), Some(libc::EWOULDBLOCK | libc::EINTR)) => {
                crate::sig::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                return Err(cat!(
                    "cannot lock ",
                    roots,
                    "/",
                    USE_LOCK,
                    ": ",
                    e.to_string()
                ));
            }
        }
    }
}

/// NAME as BASE's Nth (pkg::numbered): 0 for BASE, N for BASE.N, else None.
pub fn number_of(name: &[u8], base: &[u8]) -> Option<u32> {
    match name.strip_prefix(base)? {
        b"" => Some(0),
        r => {
            let d = r.strip_prefix(b".")?;
            (d.first().is_some_and(|c| (b'1'..=b'9').contains(c))
                && d.iter().all(u8::is_ascii_digit))
            .then(|| std::str::from_utf8(d).ok()?.parse().ok())?
        }
    }
}

/// A tree's name taken apart: `NAME~HASH`, `aur~NAME~HASH` or `cache~HASH`, each maybe numbered. (What
/// it is of, its name without the number), or None: an older omabox's, named by its version.
fn parsed(name: &[u8]) -> Option<(&[u8], &[u8])> {
    let i = name.iter().rposition(|&c| c == b'~')?;
    let base = name.get(..i + 1 + HASH_LEN)?;
    let hex = |c: &u8| c.is_ascii_digit() || (b'a'..=b'f').contains(c);
    (i > 0 && base[i + 1..].iter().all(hex) && number_of(name, base).is_some())
        .then_some((&name[..i], base))
}

const CACHE: &[u8] = b"cache";

/// One tree by its new name, as `doomed` weighs it.
#[derive(Clone, Debug, Default)]
struct Tree {
    name: Vec<u8>,
    /// How long since an up last took it.
    idle: Duration,
    /// Its stamp vouches for it: an up could still take it.
    whole: bool,
    /// A cache's packages, by their trees' names.
    of: Vec<Vec<u8>>,
}

/// The trees of T to remove, none of them USED: those nothing can take any more, those not used for
/// IDLE, and after a day unused those of a package that has one used since, or a cache whose packages'
/// trees are gone.
fn doomed(t: &[Tree], used: &HashSet<Vec<u8>>) -> Vec<Vec<u8>> {
    let free = |x: &Tree| !used.contains(&x.name);
    let of = |x: &Tree| parsed(&x.name).map(|(o, b)| (o.to_vec(), b.to_vec()));
    let old = |x: &Tree| {
        let Some((what, base)) = of(x) else {
            return false;
        };
        let since = t.iter().any(|y| {
            y.whole && y.idle < x.idle && of(y).is_some_and(|(o, _)| o == what) && what != CACHE
        });
        // (a retry's tree has all the one before had, and more: only it is taken)
        let retried = what == CACHE
            && t.iter()
                .any(|y| y.whole && number_of(&y.name, &base) > number_of(&x.name, &base));
        !x.whole || retried || x.idle > IDLE || (since && x.idle > DAY)
    };
    let mut gone: Vec<Vec<u8>> = t
        .iter()
        .filter(|x| free(x) && old(x))
        .map(|x| x.name.clone())
        .collect();
    let left: HashSet<Vec<u8>> = t
        .iter()
        .filter(|x| !gone.contains(&x.name))
        .filter_map(|x| of(x).map(|(_, b)| b))
        .collect();
    for x in t.iter().filter(|x| free(x) && x.idle > DAY) {
        if !gone.contains(&x.name) && x.of.iter().any(|p| !left.contains(p)) {
            gone.push(x.name.clone());
        }
    }
    gone
}

/// The trees CMDLINE (a process's words, each ended by a NUL) names: what follows `/.pkg/root/`.
fn named(cmdline: &[u8], out: &mut HashSet<Vec<u8>>) {
    const AT: &[u8] = b"/.pkg/root/";
    let mut rest = cmdline;
    while let Some(i) = rest.windows(AT.len()).position(|w| w == AT) {
        rest = &rest[i + AT.len()..];
        let end = rest.iter().position(|c| matches!(c, b'/' | 0));
        out.insert(rest[..end.unwrap_or(rest.len())].to_vec());
    }
}

/// CMDLINE is an omabox given --pkg: an older one holds nothing while it picks and mounts its trees.
fn takes_pkgs(cmdline: &[u8]) -> bool {
    let mut w = cmdline.split(|&c| c == 0);
    let prog = w.next().unwrap_or_default();
    prog.rsplit(|&c| c == b'/')
        .next()
        .is_some_and(|p| p.starts_with(b"omabox"))
        && w.any(|a| a.starts_with(b"--pkg"))
}

/// Where a program with ENVIRON (its variables, each ended by a NUL) keeps its cache.
fn cache_of(environ: &[u8]) -> Vec<u8> {
    let var = |k: &[u8]| {
        environ
            .split(|&c| c == 0)
            .find_map(|l| l.strip_prefix(k).filter(|v| !v.is_empty()))
    };
    match var(b"XDG_CACHE_HOME=") {
        Some(d) => d.to_vec(),
        None => cat!(var(b"HOME=").unwrap_or_default(), "/.cache"),
    }
}

/// What the machine's processes say: the trees they name, and whether an omabox other than this one
/// (and what ran it) was given --pkg, with this one's cache. None: one of the user's could not be read, so nothing is known.
fn uses() -> Option<(HashSet<Vec<u8>>, bool)> {
    let mut mine = vec![std::process::id().to_string().into_bytes()];
    while let Some(p) = crate::procfs::proc_ppid(mine.last()?)
        && p != b"0"
        && mine.len() < 64
    {
        mine.push(p);
    }
    let here = cache_of(&std::fs::read("/proc/self/environ").ok()?);
    let shares =
        |pid: &[u8]| crate::procfs::read(pid, "environ").is_none_or(|e| cache_of(&e) == here);
    let (mut used, mut other) = (HashSet::new(), false);
    for e in std::fs::read_dir("/proc").ok()? {
        let e = e.ok()?;
        let pid = e.file_name().as_encoded_bytes().to_vec();
        if !pid.iter().all(u8::is_ascii_digit) {
            continue;
        }
        match std::fs::read(e.path().join("cmdline")) {
            Ok(c) => {
                named(&c, &mut used);
                other |= takes_pkgs(&c) && !mine.contains(&pid) && shares(&pid);
            }
            Err(x) if matches!(x.raw_os_error(), Some(libc::ENOENT | libc::ESRCH)) => {}
            Err(_) if crate::procfs::owner(&pid) != Some(crate::procfs::uid()) => {}
            Err(_) => return None,
        }
    }
    Some((used, other))
}

fn idle(f: &[u8]) -> Duration {
    std::fs::metadata(shell::path(f))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .unwrap_or_default()
}

/// A tree's stamp: beside a package's, in a cache's (omabox makes that one).
fn stamp(roots: &[u8], name: &[u8]) -> Vec<u8> {
    if parsed(name).is_some_and(|(o, _)| o == CACHE) {
        cat!(roots, "/", name, "/", crate::pkgcache::STAMP)
    } else {
        crate::pkg::stamp_path(roots, name)
    }
}

fn tree(roots: &[u8], name: &[u8]) -> Tree {
    let (what, base) = parsed(name).unwrap_or_default();
    let mut t = Tree {
        name: name.to_vec(),
        idle: idle(&stamp(roots, name)),
        ..Tree::default()
    };
    if what == CACHE {
        let st = std::fs::read(shell::path(&stamp(roots, name))).unwrap_or_default();
        t.whole = st.starts_with(crate::pkgcache::VERSION.as_bytes());
        t.of = st
            .split(|&c| c == b'\n')
            .take_while(|l| *l != b"--")
            .filter_map(|l| l.strip_prefix(b"pkg "))
            .filter_map(|l| l.split(|&c| c == b' ').next().map(<[u8]>::to_vec))
            .collect();
    } else {
        t.whole = crate::pkg::stamp_of(roots, name)
            .and_then(|st| crate::pkg::stamp_line(&st, b"sha256"))
            .is_some_and(|s| s.starts_with(&base[base.len() - HASH_LEN..]));
    }
    t
}

/// D (a tree, a file, a link) deleted until END, FREED the bytes given back. Whether all of it is.
fn delete(d: &std::path::Path, end: Instant, freed: &mut u64) -> bool {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    if Instant::now() >= end {
        return false;
    }
    let Ok(m) = std::fs::symlink_metadata(d) else {
        return true;
    };
    if !m.is_dir() {
        let ok = std::fs::remove_file(d).is_ok();
        if ok && m.nlink() == 1 {
            *freed += m.blocks() * 512;
        }
        return ok;
    }
    if m.mode() & 0o700 != 0o700 {
        let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
    }
    let Ok(rd) = std::fs::read_dir(d) else {
        return false;
    };
    for e in rd.flatten() {
        if !delete(&e.path(), end, freed) && Instant::now() >= end {
            return false;
        }
    }
    std::fs::remove_dir(d).is_ok()
}

/// What no box uses any more taken out of ROOTS (nothing when another up holds it, or from inside a pid
/// namespace that cannot see every box), and up's line about it.
pub fn prune(roots: &[u8]) -> Option<Vec<u8>> {
    if crate::procfs::pidns(b"self").as_deref() != Some(HOST_PIDNS) {
        return None;
    }
    let gone = aside(roots, &uses);
    // (what an earlier prune left too)
    let end = Instant::now() + BUDGET;
    let (mut freed, mut all) = (0, true);
    for e in std::fs::read_dir(shell::path(roots)).ok()?.flatten() {
        if e.file_name()
            .as_encoded_bytes()
            .starts_with(GONE_PREFIX.as_bytes())
        {
            all &= delete(&e.path(), end, &mut freed);
        }
    }
    let trees = line(&gone, freed, all);
    let (n, bytes) = old_files(roots, &crate::pkg::files());
    if n == 0 {
        return trees;
    }
    let f = cat!(
        crate::homeram::human(bytes),
        " freed, ",
        n.to_string(),
        if n == 1 {
            " downloaded package no up asked for lately"
        } else {
            " downloaded packages no up asked for lately"
        }
    );
    Some(match trees {
        Some(t) => cat!(t, "; ", f),
        None => cat!("--pkg: omabox's package cache: ", f),
    })
}

/// The package files of FILES to remove, of ALL (each a name and how long since an up asked for it):
/// after IDLE, or after a day once another version of the same package was asked for since.
fn old_downloads(all: &[(Vec<u8>, Duration)]) -> Vec<Vec<u8>> {
    // (NAME-VERSION-RELEASE-ARCH.pkg.tar.zst: a name may have dashes, the rest has none)
    let of = |n: &[u8]| n.rsplitn(4, |&c| c == b'-').nth(3).map(<[u8]>::to_vec);
    all.iter()
        .filter(|(n, idle)| {
            let newer = || {
                all.iter()
                    .any(|(o, i)| o != n && i < idle && of(o).is_some() && of(o) == of(n))
            };
            *idle > IDLE || (*idle > DAY && newer())
        })
        .map(|(n, _)| n.clone())
        .collect()
}

/// Package files no up asked for lately removed from FILES (#621), with their signatures and locks: how
/// many, and their bytes. ROOTS held alone, as every up holds it while it fetches and unpacks, so none is
/// reading or downloading one; an older omabox fetches under the file's own lock, which is taken too.
fn old_files(roots: &[u8], files: &[u8]) -> (usize, u64) {
    let Ok(_alone) = try_lock(roots, USE_LOCK.as_bytes(), libc::LOCK_EX) else {
        return (0, 0);
    };
    let all: Vec<(Vec<u8>, Duration)> = std::fs::read_dir(shell::path(files))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().as_encoded_bytes().to_vec())
        .filter(|n| {
            !n.starts_with(b".")
                && !n.ends_with(b".sig")
                && !n.ends_with(b".part")
                && crate::exit::contains(n, b".pkg.tar")
        })
        .map(|n| {
            let i = idle(&cat!(files, "/", n));
            (n, i)
        })
        .collect();
    let (mut n, mut bytes) = (0, 0);
    for f in old_downloads(&all) {
        let name = cat!(LOCK_PREFIX, f);
        let Ok(_its) = try_lock(files, &name, libc::LOCK_EX) else {
            continue;
        };
        let p = cat!(files, "/", f);
        let size = std::fs::symlink_metadata(shell::path(&p)).map_or(0, |m| m.len());
        if std::fs::remove_file(shell::path(&p)).is_ok() {
            n += 1;
            bytes += size;
            let _ = std::fs::remove_file(shell::path(&cat!(p, ".sig")));
            let _ = std::fs::remove_file(shell::path(&cat!(files, "/", name)));
        }
    }
    (n, bytes)
}

/// Under the lock: each tree no box uses renamed aside, its stamp and lock with it, and the folders
/// killed ups left. Their names.
fn aside(roots: &[u8], uses: &dyn Fn() -> Option<(HashSet<Vec<u8>>, bool)>) -> Vec<Vec<u8>> {
    let Ok(_alone) = try_lock(roots, USE_LOCK.as_bytes(), libc::LOCK_EX) else {
        return Vec::new();
    };
    let names = || -> Vec<Vec<u8>> {
        std::fs::read_dir(shell::path(roots))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().as_encoded_bytes().to_vec())
            .collect()
    };
    let all = names();
    let (new, old): (Vec<_>, Vec<_>) = all
        .iter()
        .filter(|n| !n.starts_with(b"."))
        .cloned()
        .partition(|n| parsed(n).is_some());
    // (an older omabox looks at a tree under its lock: taken before the processes are read, so that one
    // which starts after waits, then finds no tree and unpacks its own)
    let locks: Vec<_> = old
        .iter()
        .map(|n| try_lock(roots, &cat!(LOCK_PREFIX, n), libc::LOCK_EX).ok())
        .collect();
    let Some((used, other)) = uses() else {
        return Vec::new();
    };
    let trees: Vec<Tree> = new.iter().map(|n| tree(roots, n)).collect();
    for t in trees.iter().filter(|t| used.contains(&t.name)) {
        // (its idle time counts from the box's end, near enough)
        if t.idle > DAY / 24 {
            crate::pkg::touch(&stamp(roots, &t.name));
        }
    }
    let mut go = doomed(&trees, &used);
    if !other {
        let free = |(n, l): &(&Vec<u8>, &Option<Hold>)| l.is_some() && !used.contains(*n);
        go.extend(old.iter().zip(&locks).filter(free).map(|(n, _)| n.clone()));
        go.extend(
            all.iter()
                .filter(|n| n.starts_with(TMP_PREFIX.as_bytes()))
                .cloned(),
        );
    }
    let mine = crate::pkg::own_suffix();
    let mut n = 0;
    go.retain(|name| {
        n += 1;
        let to = cat!(roots, "/", GONE_PREFIX, mine, ".", n.to_string());
        let ok = crate::pkg::rename_new(&cat!(roots, "/", name), &to).is_ok();
        if ok && !name.starts_with(b".") {
            let _ = std::fs::remove_file(shell::path(&crate::pkg::stamp_path(roots, name)));
        }
        ok && !name.starts_with(b".")
    });
    // The locks of trees named by their hash go with the last of them: every up that takes one holds
    // ROOTS, so none has it now. (An older omabox's stay: two of them could each hold "the" lock.)
    let left = names();
    for l in &left {
        let of = |p: &str| l.strip_prefix(p.as_bytes()).filter(|b| parsed(b).is_some());
        let alone = match (of(LOCK_PREFIX), of(STAMP_PREFIX)) {
            (Some(b), _) => !left.iter().any(|t| number_of(t, b).is_some()),
            (_, Some(t)) => !left.iter().any(|x| x == t),
            _ => false,
        };
        if alone {
            let _ = std::fs::remove_file(shell::path(&cat!(roots, "/", l)));
        }
    }
    go
}

/// up's line: the trees GONE by name, the bytes FREED, and whether ALL of it is deleted.
fn line(gone: &[Vec<u8>], freed: u64, all: bool) -> Option<Vec<u8>> {
    if gone.is_empty() && freed == 0 {
        return None;
    }
    let mut what: Vec<Vec<u8>> = Vec::new();
    for n in gone {
        let w = match parsed(n) {
            Some((CACHE, _)) => b"caches built for packages".to_vec(),
            Some((o, _)) => o.to_vec(),
            None if n.starts_with(b"cache~") => b"caches built for packages".to_vec(),
            None => n.clone(),
        };
        if !what.contains(&w) {
            what.push(w);
        }
    }
    what.sort();
    let more = what.len().saturating_sub(5);
    what.truncate(5);
    Some(cat!(
        "--pkg: omabox's package cache: ",
        crate::homeram::human(freed),
        " freed, unpacked packages no box uses",
        if what.is_empty() { "" } else { ": " },
        what.join(&b", "[..]),
        if more == 0 {
            String::new()
        } else {
            format!(" and {more} more")
        },
        if all {
            ""
        } else {
            " (the rest of their files goes at the next up --pkg)"
        }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "0123456789abcdef";
    const H2: &str = "fedcba9876543210";

    fn b(s: &str) -> Vec<u8> {
        s.as_bytes().to_vec()
    }

    fn scratch(tag: &str) -> Vec<u8> {
        let d = std::env::temp_dir().join(format!("omabox-prune-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        shell::bytes(&d).to_vec()
    }

    fn has(roots: &[u8], n: &str) -> bool {
        std::fs::symlink_metadata(shell::path(&cat!(roots, "/", n))).is_ok()
    }

    #[test]
    fn names() {
        let p = |s: &str| {
            parsed(s.as_bytes()).map(|(a, b)| {
                (
                    String::from_utf8_lossy(a).into_owned(),
                    String::from_utf8_lossy(b).into_owned(),
                )
            })
        };
        let x = format!("waybar~{H}");
        assert_eq!(p(&x), Some(("waybar".into(), x.clone())));
        assert_eq!(p(&format!("{x}.12")), Some(("waybar".into(), x.clone())));
        assert_eq!(p(&format!("aur~x~{H}")).unwrap().0, "aur~x");
        assert_eq!(p(&format!("cache~{H}.1")).unwrap().0, "cache");
        // (an older omabox's: a file's name, its caches' twenty digits; and what is neither)
        for o in [
            "waybar-0.16.0-3-x86_64".to_string(),
            "aur~x-1:1-1-any".into(),
            format!("cache~{H}abcd"),
            format!("{x}."),
            format!("{x}.0"),
            format!("{x}.1a"),
            format!("~{H}"),
        ] {
            assert_eq!(p(&o), None, "{o}");
        }
    }

    // #621: a package file goes 30 days after the last up that asked for it, or a day after when
    // another version was asked for since; never one held, nor what is no package file.
    #[test]
    fn old_downloads_go() {
        let d = scratch("files");
        let (roots, files) = (cat!(d, "/root"), cat!(d, "/files"));
        for x in [&roots, &files] {
            std::fs::create_dir_all(shell::path(x)).unwrap();
        }
        let mk = |n: &str, days: u64| {
            for n in [n.to_string(), format!("{n}.sig")] {
                let p = shell::path(&cat!(files, "/", n));
                std::fs::write(&p, "12345").unwrap();
                let t = SystemTime::now() - DAY * u32::try_from(days).unwrap();
                let f = std::fs::File::options().append(true).open(&p).unwrap();
                f.set_modified(t).unwrap();
            }
        };
        let v = |s: &str| format!("{s}-x86_64.pkg.tar.zst");
        mk(&v("a-b-1.0-1"), 2); // (a newer one since)
        mk(&v("a-b-1.1-1"), 0);
        mk(&v("a-1.0-1"), 29); // (another package: no newer)
        mk(&v("old-1-1"), 31);
        mk(&v("held-1-1"), 31);
        std::fs::write(shell::path(&cat!(files, "/notes")), "x").unwrap();
        let lock = cat!(LOCK_PREFIX, v("held-1-1"));
        let its = try_lock(&files, &lock, libc::LOCK_EX).unwrap();
        // (an up at work: nothing goes)
        let up = try_lock(&roots, USE_LOCK.as_bytes(), libc::LOCK_SH).unwrap();
        assert_eq!(old_files(&roots, &files), (0, 0));
        drop(up);
        assert_eq!(old_files(&roots, &files), (2, 10));
        for (n, there) in [
            ("a-b-1.0-1", false),
            ("a-b-1.1-1", true),
            ("a-1.0-1", true),
            ("old-1-1", false),
            ("held-1-1", true),
        ] {
            assert_eq!(has(&files, &v(n)), there, "{n}");
            assert_eq!(has(&files, &format!("{}.sig", v(n))), there, "{n}.sig");
        }
        assert!(has(&files, "notes") && !has(&files, &format!("{LOCK_PREFIX}{}", v("old-1-1"))));
        drop(its);
        assert_eq!(old_files(&roots, &files), (1, 5));
        std::fs::remove_dir_all(shell::path(&d)).unwrap();
    }

    #[test]
    fn processes_name_trees() {
        let mut u = HashSet::new();
        named(
            b"bwrap\0--overlay-src\0/h/.cache/omabox/.pkg/root/a~1/usr\0--ro-bind\0/h/.pkg/root/x-1:2-1-any/opt/x\0/opt/x\0/h/.pkg/root/last",
            &mut u,
        );
        assert_eq!(u, HashSet::from([b("a~1"), b("x-1:2-1-any"), b("last")]));
        assert!(takes_pkgs(b"/usr/bin/omabox\0up\0x\0--pkg\0waybar\0"));
        assert!(takes_pkgs(b"omabox\0run\0--pkg=waybar\0"));
        assert!(!takes_pkgs(b"omabox\0ls\0"));
        assert!(!takes_pkgs(b"bash\0-c\0omabox up --pkg x\0"));
        assert_eq!(cache_of(b"A=1\0HOME=/h\0XDG_CACHE_HOME=\0"), b"/h/.cache");
        assert_eq!(cache_of(b"XDG_CACHE_HOME=/c\0HOME=/h\0"), b"/c");
        // (this machine's own: this process is there to be read)
        assert!(uses().is_some());
    }

    #[test]
    fn which_go() {
        let t = |name: &str, days: u64, whole: bool, of: &[&str]| Tree {
            name: b(name),
            idle: DAY * days as u32 + Duration::from_secs(60),
            whole,
            of: of.iter().map(|s| b(s)).collect(),
        };
        let (a, a2, w) = (format!("a~{H}"), format!("a~{H2}"), format!("w~{H}"));
        let (c, c1, c2) = (
            format!("cache~{H}"),
            format!("cache~{H}.1"),
            format!("cache~{H2}"),
        );
        let go = |v: &[Tree], used: &[&str]| {
            let mut g = doomed(v, &used.iter().map(|s| b(s)).collect());
            g.sort();
            g
        };
        // (an older build after a day; the last one after a month; another package's says nothing)
        let v = [
            t(&a, 2, true, &[]),
            t(&a2, 0, true, &[]),
            t(&w, 29, true, &[]),
        ];
        assert_eq!(go(&v, &[]), [b(&a)]);
        assert!(go(&v, &[&a]).is_empty(), "a box has it");
        let v = [t(&a, 0, true, &[]), t(&a2, 0, true, &[])];
        assert!(go(&v, &[]).is_empty(), "both used today");
        assert_eq!(go(&[t(&w, 31, true, &[])], &[]), [b(&w)]);
        // (one no up could take: at once, unless a box has it)
        assert_eq!(go(&[t(&w, 0, false, &[])], &[]), [b(&w)]);
        assert!(go(&[t(&w, 99, false, &[])], &[&w]).is_empty());
        // (a cache: with its packages, or once a retry's has more)
        let v = [
            t(&w, 0, true, &[]),
            t(&c, 2, true, &[&w, &a]),
            t(&c2, 2, true, &[&w]),
        ];
        assert_eq!(go(&v, &[]), [b(&c)]);
        let v = [
            t(&w, 0, true, &[]),
            t(&c, 0, true, &[&w]),
            t(&c1, 0, true, &[&w]),
        ];
        assert_eq!(go(&v, &[]), [b(&c)]);
        assert!(go(&v, &[&c]).is_empty());
    }

    /// The trees an older omabox named, and what killed ups left: gone once no process names them, no
    /// other omabox was given --pkg and none has their lock; what a box has stays. While an up holds the
    /// cache nothing goes.
    #[test]
    fn old_trees_and_the_hold() {
        let r = scratch("old");
        let (used, free) = ("a-1:1-1-any", "aur~b-1-1-any");
        let tmp = ".tmp-1-x";
        let new = format!("n~{H}");
        for d in [used, free, "cache~0123456789abcdef0123", tmp, &new] {
            std::fs::create_dir_all(shell::path(&cat!(r, "/", d, "/usr"))).unwrap();
        }
        for f in [
            format!(".stamp~{free}"),
            format!(".lock~n~{H2}"),
            format!(".stamp~n~{H2}"),
        ] {
            std::fs::write(shell::path(&cat!(r, "/", f)), b"").unwrap();
        }
        let say = |other: bool| move || Some((HashSet::from([b(used)]), other));
        let h = hold(&r).unwrap();
        let h2 = hold(&r).unwrap();
        drop(h);
        assert!(aside(&r, &say(false)).is_empty(), "an up is under way");
        drop(h2);
        assert!(aside(&r, &|| None).is_empty(), "nothing known");
        // (another omabox with --pkg: only what is named by its hash, here one no stamp vouches for)
        assert_eq!(aside(&r, &say(true)), [b(&new)]);
        assert!(!has(&r, &format!(".lock~n~{H2}")) && !has(&r, &format!(".stamp~n~{H2}")));
        let l = try_lock(&r, &cat!(LOCK_PREFIX, free), libc::LOCK_EX).unwrap();
        assert_eq!(aside(&r, &say(false)), [b("cache~0123456789abcdef0123")]);
        assert!(has(&r, free) && !has(&r, tmp));
        drop(l);
        assert_eq!(aside(&r, &say(false)), [b(free)]);
        assert!(has(&r, used) && !has(&r, &format!(".stamp~{free}")));
        crate::pkg::rm_tree(&r);
    }

    /// Deleting: read-only folders too, a link's target never, no longer than it may, said.
    #[test]
    fn deleted_within_its_time() {
        use std::os::unix::fs::PermissionsExt;
        let r = scratch("del");
        let at = |s: &str| shell::path(&cat!(r, "/", s)).to_path_buf();
        std::fs::create_dir_all(at("keep")).unwrap();
        std::fs::write(at("keep/f"), b"keep").unwrap();
        std::fs::create_dir_all(at("t/usr/ro")).unwrap();
        std::fs::write(at("t/usr/ro/f"), vec![7; 100_000]).unwrap();
        std::os::unix::fs::symlink(at("keep"), at("t/usr/l")).unwrap();
        std::fs::set_permissions(at("t/usr/ro"), std::fs::Permissions::from_mode(0o555)).unwrap();
        let mut freed = 0;
        assert!(!delete(&at("t"), Instant::now(), &mut freed) && freed == 0);
        assert!(at("t/usr/ro/f").is_file());
        let end = Instant::now() + Duration::from_secs(20);
        assert!(delete(&at("t"), end, &mut freed) && !at("t").exists());
        assert!(at("keep/f").is_file());
        assert!(freed >= 4096, "{freed}");
        crate::pkg::rm_tree(&r);
        let s = |g: &[&str], f, all| {
            let g: Vec<_> = g.iter().map(|s| b(s)).collect();
            line(&g, f, all).map(|l| String::from_utf8(l).unwrap())
        };
        assert_eq!(s(&[], 0, true), None);
        assert_eq!(
            s(
                &[&format!("w~{H}"), &format!("w~{H2}"), &format!("cache~{H}")],
                3 << 20,
                true
            )
            .unwrap(),
            "--pkg: omabox's package cache: 3M freed, unpacked packages no box uses: caches built for packages, w"
        );
        assert!(s(&["a-1", "b-1", "c-1", "d-1", "e-1", "f-1"], 1, false).unwrap().ends_with(
            "a-1, b-1, c-1, d-1, e-1 and 1 more (the rest of their files goes at the next up --pkg)"
        ));
    }
}
