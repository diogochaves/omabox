//! `up --pkg`'s caches (#575, findings 904-905): what pacman's hooks build after an install (the
//! icon theme's cache, GLib's compiled schemas, GIO's and GTK's module caches, gdk-pixbuf's loaders,
//! the desktop files' MIME cache, the MIME database), built for the box when the laid-in packages
//! bring files a hook acts on. Never on the host's /usr: each tool runs as the user in a throwaway
//! bwrap with no network, the host's /usr and the packages' trees as the read-only lower layers of
//! an overlay and a folder of the cache as its upper, so what it writes lands there; its regular
//! files are copied into one tree of the cache (`root/cache~HASH`, never changed once there: #577), keyed by the package set and the
//! host's state that feeds the caches (each output and input folder's time and size, each tool's),
//! and laid on top of the box's /usr overlay. A host update changes the key, so the next up builds
//! it again. A tool missing on the host (and in the packages) is skipped, and said.

use crate::cat;
use crate::pkg::Laid;
use crate::shell;

/// The format of the key (a change rebuilds every cache).
pub const VERSION: &str = "omabox-pkg-caches 1";
/// A cache tree's name in the cache's root: `~` is in no package name, as aur~'s.
pub const TREE_PREFIX: &str = "cache~";
/// The record a cache tree holds: its key, then what was built. In the tree, unlike a package's
/// (finding 932): omabox makes this one, and all it copies in goes under its `usr`.
pub const STAMP: &str = ".omabox-pkg";

/// The most one tool's cache may be, in bytes (the largest icon themes' are some 100 MB).
const CACHE_CAP: u64 = 1 << 30;

/// One cache to build: what it is (said), the tool (and another that does the same), its words in
/// the box, an environment word, and the host paths whose state keys it (its output, its inputs).
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub what: Vec<u8>,
    pub tool: &'static str,
    pub alt: Option<&'static str>,
    pub args: Vec<Vec<u8>>,
    pub env: Option<(&'static str, &'static str)>,
    pub host: Vec<Vec<u8>>,
}

/// What a box got: the tree laid on top of its /usr, and what was built, skipped (no tool) or failed.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Caches {
    pub root: Vec<u8>,
    pub built: Vec<Vec<u8>>,
    pub skipped: Vec<Vec<u8>>,
    pub failed: Vec<Vec<u8>>,
    /// Packages that bring fonts: no cache built (fontconfig's is /var/cache's), said.
    pub fonts: Vec<Vec<u8>>,
    /// Taken from the cache, not built now.
    pub reused: bool,
}

fn parts(p: &[u8]) -> Vec<&[u8]> {
    p.split(|&c| c == b'/').collect()
}

/// The jobs PATHS call for (each a file of a package's tree, relative to its `usr`), as pacman's
/// hooks' triggers read: in a fixed order, each once. HAS_INDEX: an icon theme of that name has an
/// index.theme in the box's /usr (Arch's script builds no cache for a theme without one).
pub fn jobs(paths: &[Vec<u8>], has_index: &dyn Fn(&[u8]) -> bool) -> Vec<Job> {
    let mut themes: Vec<Vec<u8>> = Vec::new();
    let mut gtk4: Vec<Vec<u8>> = Vec::new();
    let (mut schemas, mut gio, mut pixbuf, mut desktop, mut mime, mut gtk3) =
        (false, false, false, false, false, false);
    for p in paths {
        let v = parts(p);
        let ok_name = |n: &[u8]| !n.is_empty() && !n.starts_with(b".");
        match v.as_slice() {
            [b"share", b"icons", t, _, ..] if ok_name(t) => themes.push(t.to_vec()),
            [b"share", b"glib-2.0", b"schemas", f] => {
                schemas |= f.ends_with(b".xml") || f.ends_with(b".override");
            }
            [b"lib", b"gio", b"modules", f] => gio |= f.ends_with(b".so"),
            [b"lib", b"gdk-pixbuf-2.0", b"2.10.0", b"loaders", f] => pixbuf |= f.ends_with(b".so"),
            [b"share", b"applications", f] => desktop |= f.ends_with(b".desktop"),
            [b"share", b"mime", b"packages", f] => mime |= f.ends_with(b".xml"),
            [b"lib", b"gtk-3.0", b"3.0.0", b"immodules", f] => gtk3 |= f.ends_with(b".so"),
            [b"lib", b"gtk-4.0", b"4.0.0", d, _, ..] if ok_name(d) => gtk4.push(d.to_vec()),
            _ => {}
        }
    }
    themes.sort();
    themes.dedup();
    gtk4.sort();
    gtk4.dedup();
    let w = |s: &[u8]| s.to_vec();
    let mut v = Vec::new();
    for t in themes.into_iter().filter(|t| has_index(t)) {
        let dir = cat!("/usr/share/icons/", t);
        v.push(Job {
            what: cat!(t, "'s icon cache"),
            tool: "gtk-update-icon-cache",
            alt: Some("gtk4-update-icon-cache"),
            args: vec![w(b"-q"), w(b"-f"), dir.clone()],
            env: None,
            host: vec![cat!(dir, "/icon-theme.cache"), dir],
        });
    }
    let simple = |what: &str, tool: &'static str, args: &[&[u8]], out: &str, dir: &str| Job {
        what: what.as_bytes().to_vec(),
        tool,
        alt: None,
        args: args.iter().map(|a| a.to_vec()).collect(),
        env: None,
        host: vec![out.as_bytes().to_vec(), dir.as_bytes().to_vec()],
    };
    if schemas {
        v.push(simple(
            "the GSettings schemas",
            "glib-compile-schemas",
            &[b"/usr/share/glib-2.0/schemas"],
            "/usr/share/glib-2.0/schemas/gschemas.compiled",
            "/usr/share/glib-2.0/schemas",
        ));
    }
    if gio {
        v.push(simple(
            "GIO's module cache",
            "gio-querymodules",
            &[b"/usr/lib/gio/modules"],
            "/usr/lib/gio/modules/giomodule.cache",
            "/usr/lib/gio/modules",
        ));
    }
    if pixbuf {
        v.push(simple(
            "gdk-pixbuf's loader cache",
            "gdk-pixbuf-query-loaders",
            &[b"--update-cache"],
            "/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache",
            "/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders",
        ));
    }
    if gtk3 {
        v.push(simple(
            "GTK 3's input method cache",
            "gtk-query-immodules-3.0",
            &[b"--update-cache"],
            "/usr/lib/gtk-3.0/3.0.0/immodules.cache",
            "/usr/lib/gtk-3.0/3.0.0/immodules",
        ));
    }
    for d in gtk4 {
        let dir = cat!("/usr/lib/gtk-4.0/4.0.0/", d);
        v.push(Job {
            what: cat!("GTK 4's ", d, " module cache"),
            tool: "gio-querymodules",
            alt: None,
            args: vec![dir.clone()],
            env: None,
            host: vec![cat!(dir, "/giomodule.cache"), dir],
        });
    }
    if desktop {
        v.push(simple(
            "the desktop files' MIME cache",
            "update-desktop-database",
            &[b"--quiet", b"/usr/share/applications"],
            "/usr/share/applications/mimeinfo.cache",
            "/usr/share/applications",
        ));
    }
    if mime {
        let mut j = simple(
            "the MIME database",
            "update-mime-database",
            &[b"/usr/share/mime"],
            "/usr/share/mime/mime.cache",
            "/usr/share/mime/packages",
        );
        j.env = Some(("PKGSYSTEM_ENABLE_FSYNC", "0"));
        v.push(j);
    }
    v
}

/// Whether PATHS bring fonts (fontconfig's hook: usr/share/fonts/*).
pub fn has_fonts(paths: &[Vec<u8>]) -> bool {
    paths.iter().any(|p| p.starts_with(b"share/fonts/"))
}

/// Every entry but folders under D (files and links), relative to D, sorted: each folder opened from
/// its parent's fd, never through a link, homesnap::MAX_DEPTH deep.
pub fn files_under(d: &[u8]) -> Vec<Vec<u8>> {
    use crate::homesnap::{MAX_DEPTH, lstat_at, names, open_at};
    use std::os::fd::{AsRawFd, OwnedFd};
    const DIR: libc::c_int =
        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK;
    fn walk(dir: &OwnedFd, rel: &[u8], depth: usize, out: &mut Vec<Vec<u8>>) {
        for n in names(dir, usize::MAX).unwrap_or_default() {
            let Ok(c) = std::ffi::CString::new(n.as_slice()) else {
                continue;
            };
            let r = if rel.is_empty() { n } else { cat!(rel, "/", n) };
            match lstat_at(dir.as_raw_fd(), &c) {
                Some(st) if st.st_mode & libc::S_IFMT == libc::S_IFDIR => {
                    if depth < MAX_DEPTH
                        && let Some(sub) = open_at(dir.as_raw_fd(), &c, DIR)
                    {
                        walk(&sub, &r, depth + 1, out);
                    }
                }
                Some(_) => out.push(r),
                None => {}
            }
        }
    }
    let mut v = Vec::new();
    let top = std::ffi::CString::new(d).ok();
    if let Some(top) = top.and_then(|c| open_at(libc::AT_FDCWD, &c, DIR)) {
        walk(&top, b"", 0, &mut v);
    }
    v.sort();
    v
}

/// A path's state for the key: `PATH MTIME_NS SIZE`, or `PATH none`.
fn state(p: &[u8]) -> Vec<u8> {
    use std::os::unix::fs::MetadataExt;
    match std::fs::metadata(shell::path(p)) {
        Ok(m) => cat!(
            p,
            " ",
            (m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128).to_string(),
            " ",
            m.size().to_string()
        ),
        Err(_) => cat!(p, " none"),
    }
}

/// The tool for J in the box's /usr (a package's over the host's), as its path in the box, or None.
fn tool_in(j: &Job, layers: &[Vec<u8>]) -> Option<&'static str> {
    std::iter::once(j.tool).chain(j.alt).find(|t| {
        std::path::Path::new(&format!("/usr/bin/{t}")).is_file()
            || layers
                .iter()
                .any(|l| shell::path(&cat!(l, "/bin/", t)).is_file())
    })
}

/// The key's text: the format, each package tree with its file's hash, each job with its tool and
/// the host's state that feeds it.
pub fn key_text(laid: &[(Vec<u8>, Vec<u8>)], jobs: &[(Job, Option<&'static str>)]) -> Vec<u8> {
    let mut k = cat!(VERSION, "\n");
    for (tree, sum) in laid {
        k = cat!(k, "pkg ", tree, " ", sum, "\n");
    }
    for (j, t) in jobs {
        k = cat!(k, "job ", j.what, " | ", j.args.join(&b" "[..]), "\n");
        match t {
            Some(t) => k = cat!(k, "tool ", state(&cat!("/usr/bin/", *t)), "\n"),
            None => k = cat!(k, "tool none ", j.tool, "\n"),
        }
        for h in &j.host {
            k = cat!(k, "host ", state(h), "\n");
        }
    }
    k
}

/// bwrap's words for one job: the host's /usr and LAYERS (each package's usr) read-only under an
/// overlay whose upper is UP (WORK its work dir), the host's /etc read-only, nothing else of the
/// host's (no runtime dir, no seat, no network, no HOME), then the tool, its pid 1: bwrap then ends
/// only once the kernel has killed all the tool left running, so nothing writes in UP any more
/// (finding 935; with bwrap's own pid 1 it ends at the tool's exit, before the rest is dead).
pub fn bwrap_args(layers: &[Vec<u8>], up: &[u8], work: &[u8], tool: &str, j: &Job) -> Vec<Vec<u8>> {
    let w = |s: &str| s.as_bytes().to_vec();
    let mut a: Vec<Vec<u8>> = [
        "--unshare-all",
        "--as-pid-1",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
        "--setenv",
        "PATH",
        "/usr/bin",
        "--setenv",
        "LC_ALL",
        "C.UTF-8",
        "--setenv",
        "HOME",
        "/tmp",
    ]
    .iter()
    .map(|s| w(s))
    .collect();
    if let Some((k, v)) = j.env {
        a.extend([w("--setenv"), w(k), w(v)]);
    }
    a.extend([w("--overlay-src"), w("/usr")]);
    for l in layers {
        a.extend([w("--overlay-src"), l.clone()]);
    }
    a.extend([w("--overlay"), up.to_vec(), work.to_vec(), w("/usr")]);
    a.extend([w("--ro-bind"), w("/etc"), w("/etc")]);
    for (target, link) in crate::bwrap::root_links(b"") {
        a.extend([w("--symlink"), target, w(link)]);
    }
    a.extend(
        ["--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--"]
            .iter()
            .map(|s| w(s)),
    );
    a.push(cat!("/usr/bin/", tool));
    a.extend(j.args.iter().cloned());
    a
}

/// Run one job: Ok, or Err with the last line it said.
fn run_job(layers: &[Vec<u8>], up: &[u8], work: &[u8], tool: &str, j: &Job) -> Result<(), Vec<u8>> {
    let mut c = crate::sig::command("bwrap");
    c.args(
        bwrap_args(layers, up, work, tool, j)
            .iter()
            .map(|a| shell::path(a).as_os_str().to_owned()),
    )
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::piped());
    let r = crate::sig::run_child(c, false, |ch| {
        // (the tool may be a package's: it can say any amount)
        ch.stderr
            .take()
            .map(crate::pkg::last_said)
            .unwrap_or_default()
    });
    match r {
        Ok((_, (0, _))) => Ok(()),
        Ok((err, (rc, _))) => Err(String::from_utf8_lossy(&err)
            .lines()
            .rfind(|l| !l.trim().is_empty())
            .map(|l| l.trim().as_bytes().to_vec())
            .unwrap_or_else(|| cat!("exit ", rc.to_string()))),
        Err(e) => Err(cat!("cannot run bwrap: ", e.to_string())),
    }
}

/// Copy the regular files under FROM, which a package's own tool filled, into TO, folders made as
/// needed (no link, no whiteout, none of overlayfs's own attributes nor the tool's modes), CAP
/// bytes at most: each through boxes::copy_beneath, so a link swapped in is never followed.
fn copy_files(from: &[u8], to: &[u8], cap: u64) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let base = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(shell::path(from))?;
    let mut left = cap;
    for rel in files_under(from) {
        // (a whiteout or a link: skipped unopened; copy_beneath judges what it opens for itself)
        let m = std::fs::symlink_metadata(shell::path(&cat!(from, "/", rel)));
        if !m.is_ok_and(|m| m.is_file()) {
            continue;
        }
        let dest = shell::path(&cat!(to, "/", rel)).to_path_buf();
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // (one an earlier job wrote too: the later one's)
        let _ = std::fs::remove_file(&dest);
        left -= crate::boxes::copy_beneath(&base, &rel, &dest, left)?.unwrap_or(0);
    }
    Ok(())
}

fn record(c: &Caches) -> Vec<u8> {
    let mut s = Vec::new();
    for (k, v) in [
        ("built", &c.built),
        ("skipped", &c.skipped),
        ("failed", &c.failed),
    ] {
        for x in v {
            s = cat!(s, k, " ", x, "\n");
        }
    }
    s
}

fn read_record(s: &[u8], c: &mut Caches) {
    for l in s.split(|&c| c == b'\n') {
        if let Some(x) = l.strip_prefix(b"built ") {
            c.built.push(x.to_vec());
        } else if let Some(x) = l.strip_prefix(b"skipped ") {
            c.skipped.push(x.to_vec());
        } else if let Some(x) = l.strip_prefix(b"failed ") {
            c.failed.push(x.to_vec());
        }
    }
}

/// The caches LAID call for, built for the box under ROOTS (or taken from there when built with the
/// same key), or None when no package brings a file a hook acts on. Never refuses an up: what could
/// not be built is said.
pub fn build(laid: &[Laid], roots: &[u8]) -> Option<Caches> {
    let with_usr: Vec<&Laid> = laid.iter().filter(|l| l.usr).collect();
    let layers: Vec<Vec<u8>> = with_usr.iter().map(|l| cat!(l.root, "/usr")).collect();
    let mut paths: Vec<Vec<u8>> = Vec::new();
    let mut fonts = Vec::new();
    for (l, u) in with_usr.iter().zip(&layers) {
        let f = files_under(u);
        if has_fonts(&f) {
            fonts.push(l.t.name.clone());
        }
        paths.extend(f);
    }
    let has_index = |t: &[u8]| {
        let rel = cat!("/share/icons/", t, "/index.theme");
        shell::path(&cat!("/usr", rel)).is_file()
            || layers.iter().any(|l| shell::path(&cat!(l, rel)).is_file())
    };
    let jobs: Vec<(Job, Option<&'static str>)> = jobs(&paths, &has_index)
        .into_iter()
        .map(|j| {
            let t = tool_in(&j, &layers);
            (j, t)
        })
        .collect();
    if jobs.is_empty() {
        return (!fonts.is_empty()).then(|| Caches {
            fonts,
            ..Caches::default()
        });
    }
    let trees: Vec<(Vec<u8>, Vec<u8>)> = with_usr
        .iter()
        .map(|l| (l.t.tree(&l.sum), l.sum.clone()))
        .collect();
    let key = key_text(&trees, &jobs);
    let mut c = Caches {
        fonts,
        ..Caches::default()
    };
    let tmp = cat!(
        roots,
        "/",
        crate::pkg::TMP_PREFIX,
        crate::pkg::own_suffix(),
        "-caches"
    );
    let fail_all = |c: &mut Caches, why: &str| {
        c.failed = jobs.iter().map(|(j, _)| cat!(j.what, ": ", why)).collect();
    };
    if std::fs::create_dir_all(shell::path(&tmp)).is_err()
        || std::fs::write(shell::path(&cat!(tmp, "/key")), &key).is_err()
    {
        fail_all(&mut c, "cannot write omabox's cache");
        crate::pkg::rm_tree(&tmp);
        return Some(c);
    }
    let hash = crate::pkg::sha256(&cat!(tmp, "/key"));
    if hash.len() < crate::pkg::HASH_LEN {
        fail_all(&mut c, "cannot hash its key (sha256sum)");
        crate::pkg::rm_tree(&tmp);
        return Some(c);
    }
    let base = cat!(TREE_PREFIX, &hash[..crate::pkg::HASH_LEN]);
    // (another up building the same waits here, then takes this one's: finding 935)
    let _lock = match crate::pkg::lock(roots, &base, b"building these packages' caches") {
        Ok(l) => l,
        Err(e) => {
            fail_all(&mut c, &String::from_utf8_lossy(&e));
            crate::pkg::rm_tree(&tmp);
            return Some(c);
        }
    };
    let head = cat!(key, "--\n");
    let (have, free) = kept(roots, &base, &head);
    if let Some((root, was)) = &have {
        c.root.clone_from(root);
        c.built.clone_from(&was.built);
        crate::pkg::touch(&cat!(root, "/", STAMP));
    }
    // (what an earlier up could not build is tried again, alone: it may have been killed for lack of
    // memory, #612; what it did build is copied from that tree, which some box may have mounted)
    let to_build: Vec<usize> = (0..jobs.len())
        .filter(|&n| !c.built.contains(&jobs[n].0.what))
        .collect();
    let out = cat!(tmp, "/out");
    let mut new = Vec::new();
    for n in to_build {
        let (j, t) = &jobs[n];
        let Some(t) = t else {
            c.skipped
                .push(cat!(j.what, ": no ", j.tool, " on the host"));
            continue;
        };
        let up = cat!(tmp, "/up", n.to_string());
        let work = cat!(tmp, "/work", n.to_string());
        let dirs = std::fs::create_dir_all(shell::path(&up))
            .and_then(|_| std::fs::create_dir_all(shell::path(&work)));
        let r = match dirs {
            Err(e) => Err(e.to_string().into_bytes()),
            Ok(()) => run_job(&layers, &up, &work, t, j).and_then(|_| {
                copy_files(&up, &cat!(out, "/usr"), CACHE_CAP).map_err(|e| {
                    // (none of it, not a part: a box has the host's then)
                    for f in files_under(&up) {
                        let _ = std::fs::remove_file(shell::path(&cat!(out, "/usr/", f)));
                    }
                    e.to_string().into_bytes()
                })
            }),
        };
        match r {
            Ok(()) => new.push(j.what.clone()),
            Err(e) => c.failed.push(cat!(j.what, ": ", t, " failed: ", e)),
        }
    }
    if new.is_empty() && have.is_some() {
        c.reused = true;
        crate::pkg::rm_tree(&tmp);
        return Some(c);
    }
    let mut all = c.clone();
    all.built.extend(new.iter().cloned());
    let dest = cat!(roots, "/", free);
    let usr = cat!(out, "/usr");
    let made = std::fs::create_dir_all(shell::path(&usr))
        .and_then(|()| match &have {
            Some((root, _)) => copy_files(&cat!(root, "/usr"), &usr, CACHE_CAP * jobs.len() as u64),
            None => Ok(()),
        })
        .and_then(|()| {
            std::fs::write(
                shell::path(&cat!(out, "/", STAMP)),
                cat!(head, record(&all)),
            )
        })
        .and_then(|()| crate::pkg::rename_new(&out, &dest));
    crate::pkg::rm_tree(&tmp);
    if let Err(e) = made {
        // (an earlier up's tree is still what the box gets)
        let why = cat!(": cannot write omabox's cache: ", e.to_string());
        c.failed.extend(new.iter().map(|w| cat!(w, why)));
        return Some(c);
    }
    all.root = dest;
    Some(all)
}

/// ROOTS' trees of BASE (itself, BASE.1...: each one a retry that built more than the one before): the
/// last whose record starts with HEAD (the whole key), with what it says; and the first name past them
/// all, free.
fn kept(roots: &[u8], base: &[u8], head: &[u8]) -> (Option<(Vec<u8>, Caches)>, Vec<u8>) {
    let mut last = None;
    let mut next = 0;
    for n in shell::glob(&shell::path(roots), false) {
        let Some(i) = crate::pkgprune::number_of(&n, base) else {
            continue;
        };
        next = next.max(i.saturating_add(1));
        let root = cat!(roots, "/", n);
        let have = std::fs::read(shell::path(&cat!(root, "/", STAMP))).unwrap_or_default();
        if have.starts_with(head)
            && shell::path(&cat!(root, "/usr")).is_dir()
            && last.as_ref().is_none_or(|(l, _, _)| *l < i)
        {
            let mut c = Caches::default();
            read_record(&have[head.len()..], &mut c);
            last = Some((i, root, c));
        }
    }
    (
        last.map(|(_, root, c)| (root, c)),
        crate::pkg::numbered(base, next),
    )
}

/// The tree's layer of the box's /usr, when it has one.
pub fn layer(c: &Caches) -> Option<Vec<u8>> {
    (!c.root.is_empty() && !c.built.is_empty()).then(|| cat!(c.root, "/usr"))
}

/// up's lines about them: what was built (or taken from the cache), what was not and why, fonts.
pub fn lines(c: &Caches) -> Vec<Vec<u8>> {
    let mut v = Vec::new();
    if !c.built.is_empty() {
        v.push(cat!(
            "caches for the packages, built for the box as pacman's hooks would (the host's /usr untouched",
            if c.reused { ", from omabox's cache" } else { "" },
            "): ",
            c.built.join(&b", "[..])
        ));
    }
    for s in &c.skipped {
        v.push(cat!(
            "note: --pkg: not built: ",
            s,
            " (the box has the host's)"
        ));
    }
    for f in &c.failed {
        v.push(cat!(
            "note: --pkg: not built: ",
            f,
            " (the box has the host's)"
        ));
    }
    if !c.fonts.is_empty() {
        v.push(cat!(
            "note: --pkg: ",
            c.fonts.join(&b", "[..]),
            " bring",
            if c.fonts.len() == 1 { "s" } else { "" },
            " fonts: no fontconfig cache built for them (its system cache is /var/cache's); fontconfig in the box reads their folders itself"
        ));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[&str]) -> Vec<Vec<u8>> {
        v.iter().map(|s| s.as_bytes().to_vec()).collect()
    }

    fn whats(j: &[Job]) -> Vec<String> {
        j.iter()
            .map(|j| String::from_utf8_lossy(&j.what).into_owned())
            .collect()
    }

    #[test]
    fn triggers() {
        let all = p(&[
            "bin/noctalia",
            "share/icons/hicolor/scalable/apps/noctalia.svg",
            "share/icons/hicolor/48x48/apps/noctalia.png",
            "share/icons/NoIndex/a/b.svg",
            "share/icons/loose.svg",
            "share/glib-2.0/schemas/org.x.gschema.xml",
            "lib/gio/modules/libx.so",
            "lib/gdk-pixbuf-2.0/2.10.0/loaders/libpixbufloader-x.so",
            "share/applications/x.desktop",
            "share/mime/packages/x.xml",
            "lib/gtk-3.0/3.0.0/immodules/im-x.so",
            "lib/gtk-4.0/4.0.0/media/libx.so",
            "share/fonts/TTF/x.ttf",
        ]);
        let j = jobs(&all, &|t| t == b"hicolor");
        assert_eq!(
            whats(&j),
            [
                "hicolor's icon cache",
                "the GSettings schemas",
                "GIO's module cache",
                "gdk-pixbuf's loader cache",
                "GTK 3's input method cache",
                "GTK 4's media module cache",
                "the desktop files' MIME cache",
                "the MIME database",
            ]
        );
        assert_eq!(
            j[0].args,
            p(&["-q", "-f", "/usr/share/icons/hicolor"]),
            "Arch's flags, forced"
        );
        assert_eq!(j[7].env, Some(("PKGSYSTEM_ENABLE_FSYNC", "0")));
        assert!(has_fonts(&all));
        // (what no hook acts on: none; a file beside the folders, a schema elsewhere, a README)
        let none = p(&[
            "bin/figlet",
            "share/figlet/small.flf",
            "share/glib-2.0/schemas/sub/x.gschema.xml",
            "share/applications/README",
            "lib/gio/modules/x.txt",
            "share/icons/.hidden/a/b.svg",
        ]);
        assert!(jobs(&none, &|_| true).is_empty());
        assert!(!has_fonts(&none));
        // (a theme's files listed twice: one job)
        let twice = p(&["share/icons/hicolor/a/x.svg", "share/icons/hicolor/b/y.svg"]);
        assert_eq!(jobs(&twice, &|_| true).len(), 1);
    }

    #[test]
    fn keyed() {
        let j = jobs(&p(&["share/glib-2.0/schemas/a.gschema.xml"]), &|_| true);
        let with = |t| vec![(j[0].clone(), t)];
        let a = key_text(
            &[(b"x-1".to_vec(), b"aa".to_vec())],
            &with(Some("glib-compile-schemas")),
        );
        let s = String::from_utf8_lossy(&a);
        assert!(s.starts_with("omabox-pkg-caches 1\npkg x-1 aa\njob the GSettings schemas"));
        assert!(s.contains("host /usr/share/glib-2.0/schemas/gschemas.compiled "));
        assert!(s.contains("tool /usr/bin/glib-compile-schemas "));
        // (another package file, or no tool: another key)
        let b = key_text(
            &[(b"x-1".to_vec(), b"bb".to_vec())],
            &with(Some("glib-compile-schemas")),
        );
        let c = key_text(&[(b"x-1".to_vec(), b"aa".to_vec())], &with(None));
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert!(String::from_utf8_lossy(&c).contains("tool none glib-compile-schemas"));
    }

    #[test]
    fn sandboxed() {
        let j = &jobs(&p(&["share/mime/packages/x.xml"]), &|_| true)[0];
        let a = bwrap_args(
            &[b"/c/.pkg/root/x-1/usr".to_vec()],
            b"/c/.pkg/root/.tmp-1-caches/up0",
            b"/c/.pkg/root/.tmp-1-caches/work0",
            "update-mime-database",
            j,
        );
        let s: Vec<String> = a
            .iter()
            .map(|x| String::from_utf8_lossy(x).into_owned())
            .collect();
        let at = |w: &str| s.iter().position(|x| x == w).unwrap();
        assert_eq!(
            s[0], "--unshare-all",
            "no network, no IPC, a user namespace"
        );
        assert!(s.contains(&"--clearenv".to_string()));
        // (the host's /usr at the bottom, the package over it, the cache's folder the upper)
        let o = at("--overlay");
        assert_eq!(
            s[o - 4..o + 4],
            [
                "--overlay-src",
                "/usr",
                "--overlay-src",
                "/c/.pkg/root/x-1/usr",
                "--overlay",
                "/c/.pkg/root/.tmp-1-caches/up0",
                "/c/.pkg/root/.tmp-1-caches/work0",
                "/usr"
            ]
        );
        assert_eq!(
            s[at("--ro-bind") + 1..at("--ro-bind") + 3],
            ["/etc", "/etc"]
        );
        assert_eq!(
            s[at("--") + 1..],
            ["/usr/bin/update-mime-database", "/usr/share/mime"]
        );
        // (nothing of the seat, the runtime dir, the system bus, the user's HOME)
        for x in &s {
            assert!(
                crate::bwrap::seat_path(x.as_bytes(), b"/run/user/1000").is_none()
                    && !x.starts_with("/run")
                    && !x.starts_with("/home"),
                "{x}"
            );
        }
        assert_eq!(s.iter().filter(|x| *x == "--ro-bind").count(), 1);
        assert!(!s.iter().any(|x| x == "--bind" || x == "--dev-bind"));
    }

    #[test]
    fn said() {
        let mut c = Caches {
            root: b"/c/.pkg/root/cache~x".to_vec(),
            built: p(&["hicolor's icon cache", "the desktop files' MIME cache"]),
            ..Caches::default()
        };
        assert_eq!(
            lines(&c),
            p(&[
                "caches for the packages, built for the box as pacman's hooks would (the host's /usr untouched): hicolor's icon cache, the desktop files' MIME cache"
            ])
        );
        assert_eq!(layer(&c), Some(b"/c/.pkg/root/cache~x/usr".to_vec()));
        c.reused = true;
        c.skipped = p(&["the MIME database: no update-mime-database on the host"]);
        c.fonts = p(&["ttf-x"]);
        let l = lines(&c);
        assert!(String::from_utf8_lossy(&l[0]).contains("untouched, from omabox's cache): "));
        assert_eq!(
            l[1],
            b"note: --pkg: not built: the MIME database: no update-mime-database on the host (the box has the host's)"
        );
        assert!(String::from_utf8_lossy(&l[2]).starts_with("note: --pkg: ttf-x brings fonts"));
        // (nothing built: no layer)
        c.built.clear();
        assert_eq!(layer(&c), None);
        // (the record read back as written)
        let mut back = Caches::default();
        read_record(&record(&c), &mut back);
        assert_eq!(back.skipped, c.skipped);
    }

    /// What a package's tool goes on swapping for a link (finding 935): a file, and the folder of
    /// one, exchanged with links out of the tree while they are walked and copied, never followed.
    #[test]
    fn no_swapped_link_followed() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let d = std::env::temp_dir().join(format!("omabox-pkgswap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (up, host) = (d.join("up"), d.join("host"));
        std::fs::create_dir_all(&up).unwrap();
        std::fs::create_dir_all(&host).unwrap();
        std::fs::write(host.join("f"), b"SECRET").unwrap();
        let mut pairs = Vec::new();
        for i in 0..100 {
            let (f, l) = (up.join(format!("f{i}")), up.join(format!("f{i}.l")));
            std::fs::write(&f, b"plain").unwrap();
            std::os::unix::fs::symlink(host.join("f"), &l).unwrap();
            pairs.push((f, l));
            let (s, l) = (up.join(format!("s{i}")), up.join(format!("s{i}.l")));
            std::fs::create_dir(&s).unwrap();
            std::fs::write(s.join("f"), b"plain").unwrap();
            std::os::unix::fs::symlink(&host, &l).unwrap();
            pairs.push((s, l));
        }
        let c = |p: &std::path::Path| std::ffi::CString::new(shell::bytes(p)).unwrap();
        let pairs: Vec<_> = pairs.iter().map(|(a, b)| (c(a), c(b))).collect();
        let stop = AtomicBool::new(false);
        let (mut copied, mut leaked) = (0, 0);
        std::thread::scope(|sc| {
            sc.spawn(|| {
                while !stop.load(Ordering::SeqCst) {
                    for (a, b) in &pairs {
                        // SAFETY: two NUL-terminated paths; the names in this test's folder swapped.
                        unsafe {
                            libc::renameat2(
                                libc::AT_FDCWD,
                                a.as_ptr(),
                                libc::AT_FDCWD,
                                b.as_ptr(),
                                libc::RENAME_EXCHANGE,
                            );
                        }
                    }
                }
            });
            for n in 0..30 {
                let to = shell::bytes(&d.join(format!("to{n}"))).to_vec();
                let _ = copy_files(shell::bytes(&up), &to, CACHE_CAP);
                for f in files_under(&to) {
                    copied += 1;
                    let t = std::fs::read(shell::path(&cat!(to, "/", f))).unwrap();
                    leaked += usize::from(t != b"plain");
                }
            }
            stop.store(true, Ordering::SeqCst);
        });
        let _ = std::fs::remove_dir_all(&d);
        assert!(copied > 0);
        assert_eq!(leaked, 0, "of {copied} copied, held the host's text");
    }

    /// A tool that says any amount on its stderr (finding 935): its end alone is kept.
    #[test]
    fn tool_said_capped() {
        if !std::path::Path::new("/usr/bin/bwrap").is_file() {
            eprintln!("skipped: no bwrap here");
            return;
        }
        let d = std::env::temp_dir().join(format!("omabox-pkgsaid-{}", std::process::id()));
        for s in ["pkg/usr", "up", "work"] {
            std::fs::create_dir_all(d.join(s)).unwrap();
        }
        let mut j = jobs(&p(&["share/mime/packages/x.xml"]), &|_| true).remove(0);
        j.args = p(&["-c", "head -c 50000000 /dev/zero | tr '\\0' x >&2; exit 3"]);
        let b = |s: &str| shell::bytes(&d.join(s)).to_vec();
        let e = run_job(&[b("pkg/usr")], &b("up"), &b("work"), "sh", &j).unwrap_err();
        crate::pkg::rm_tree(shell::bytes(&d));
        if e.starts_with(b"bwrap: ") {
            eprintln!("skipped: bwrap cannot make an overlay here");
            return;
        }
        assert!(e.ends_with(b"xxx") && e.len() <= 8192, "{} bytes", e.len());
    }

    /// Once a tool has ended, nothing it left running is alive (finding 935): its background
    /// processes, their stdio closed, are gone when run_job returns.
    #[test]
    fn tool_left_nothing_running() {
        if !std::path::Path::new("/usr/bin/bwrap").is_file() {
            eprintln!("skipped: no bwrap here");
            return;
        }
        let d = std::env::temp_dir().join(format!("omabox-pkgleft-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for s in ["pkg/usr/bin", "up", "work"] {
            std::fs::create_dir_all(d.join(s)).unwrap();
        }
        // (the script's own name is its processes' in /proc/PID/comm, and each holds 200 MB, which
        // the kernel takes some 10 ms to give back: long enough to be seen on its way out)
        let mark = format!("omt{}", std::process::id());
        let tool = d.join("pkg/usr/bin").join(&mark);
        std::fs::write(
            &tool,
            "#!/bin/bash\nfor i in 1 2 3 4; do (printf -v x %0200000000d 0; : > /usr/r$i; kill -STOP $BASHPID) <&- >&- 2>&- & done\n\
             until [ -e /usr/r1 ] && [ -e /usr/r2 ] && [ -e /usr/r3 ] && [ -e /usr/r4 ]; do sleep .05; done\n",
        )
        .unwrap();
        std::fs::set_permissions(&tool, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let mut j = jobs(&p(&["share/mime/packages/x.xml"]), &|_| true).remove(0);
        j.args.clear();
        let b = |s: &str| shell::bytes(&d.join(s)).to_vec();
        let r = run_job(&[b("pkg/usr")], &b("up"), &b("work"), &mark, &j);
        let alive = std::fs::read_dir("/proc")
            .unwrap()
            .flatten()
            .filter(|e| {
                std::fs::read(e.path().join("comm"))
                    .is_ok_and(|c| c.trim_ascii() == mark.as_bytes())
            })
            .count();
        let ran = d.join("up/r4").is_file();
        crate::pkg::rm_tree(shell::bytes(&d));
        if let Err(e) = &r
            && !ran
        {
            eprintln!(
                "skipped: bwrap cannot make an overlay here: {}",
                String::from_utf8_lossy(e)
            );
            return;
        }
        assert_eq!(alive, 0, "processes of the tool's still running");
    }

    /// A tool that failed once (#612; the package's own, failing while a file of it says so): tried
    /// again at the next up, alone, into a tree of its own; the first, which a box may have mounted, as
    /// it was. Still failing: said again, no tree more.
    #[test]
    fn failed_tried_again() {
        if !std::path::Path::new("/usr/bin/bwrap").is_file() {
            eprintln!("skipped: no bwrap here");
            return;
        }
        let d = std::env::temp_dir().join(format!("omabox-pkgretry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let usr = d.join("t612/usr");
        for s in ["bin", "share/glib-2.0/schemas", "share/applications"] {
            std::fs::create_dir_all(usr.join(s)).unwrap();
        }
        std::fs::write(usr.join("share/glib-2.0/schemas/x.gschema.xml"), b"").unwrap();
        std::fs::write(usr.join("share/applications/x.desktop"), b"").unwrap();
        for (t, text) in [
            (
                "glib-compile-schemas",
                "#!/bin/sh\n[ ! -e /usr/share/killed ] || { echo part > /usr/share/part; echo Killed >&2; exit 137; }\necho schemas > /usr/share/s\n",
            ),
            (
                "update-desktop-database",
                "#!/bin/sh\ndate +%s.%N > /usr/share/d\n",
            ),
        ] {
            let f = usr.join("bin").join(t);
            std::fs::write(&f, text).unwrap();
            std::fs::set_permissions(&f, std::os::unix::fs::PermissionsExt::from_mode(0o755))
                .unwrap();
        }
        std::fs::write(usr.join("share/killed"), b"").unwrap();
        let roots = shell::bytes(&d).to_vec();
        let l = [Laid {
            root: cat!(roots, "/t612"),
            usr: true,
            sum: b"abc".to_vec(),
            ..Laid::default()
        }];
        let up = || build(&l, &roots).unwrap();
        let c = up();
        if c.failed.iter().any(|f| f.windows(5).any(|w| w == b"bwrap")) {
            eprintln!("skipped: bwrap cannot make an overlay here: {:?}", c.failed);
            crate::pkg::rm_tree(&roots);
            return;
        }
        assert_eq!(c.built, p(&["the desktop files' MIME cache"]), "{c:?}");
        assert_eq!(c.failed.len(), 1);
        let still = up();
        assert!(still.reused && still.root == c.root && still.failed == c.failed);
        std::fs::remove_file(usr.join("share/killed")).unwrap();
        let now = up();
        assert!(now.failed.is_empty() && !now.reused, "{now:?}");
        assert_eq!(now.built.len(), 2);
        assert_eq!(now.root, cat!(c.root, ".1"));
        let of = |c: &Caches| files_under(&cat!(c.root, "/usr"));
        assert_eq!(of(&c), p(&["share/d"]), "the first as it was");
        assert_eq!(of(&now), p(&["share/d", "share/s"]));
        let d1 = |c: &Caches| std::fs::read(shell::path(&cat!(c.root, "/usr/share/d"))).unwrap();
        assert_eq!(
            d1(&c),
            d1(&now),
            "what was built is copied, not built again"
        );
        let again = up();
        assert!(again.reused && again.root == now.root && again.built.len() == 2);
        crate::pkg::rm_tree(&roots);
    }

    /// The real thing, when the host has bwrap and glib-compile-schemas: a schema in a stand-in
    /// package tree compiled into a cache tree of its own, the host's /usr untouched; the same set
    /// taken from the cache the second time.
    #[test]
    fn built_for_real() {
        let ok = |p: &str| std::path::Path::new(p).is_file();
        if !ok("/usr/bin/bwrap") || !ok("/usr/bin/glib-compile-schemas") {
            eprintln!("skipped: no bwrap or glib-compile-schemas here");
            return;
        }
        let base = std::env::temp_dir().join(format!("omabox-pkgcache-{}", std::process::id()));
        let roots = shell::bytes(&base).to_vec();
        let tree = cat!(roots, "/t575-1-1-any");
        let sd = cat!(tree, "/usr/share/glib-2.0/schemas");
        std::fs::create_dir_all(shell::path(&sd)).unwrap();
        std::fs::write(
            shell::path(&cat!(sd, "/org.omabox.t575.gschema.xml")),
            r#"<schemalist><schema id="org.omabox.t575" path="/org/omabox/t575/"><key name="owl" type="b"><default>true</default></key></schema></schemalist>"#,
        )
        .unwrap();
        let l = Laid {
            t: crate::pkg::Target {
                name: b"t575".to_vec(),
                version: b"1-1".to_vec(),
                url: b"file:///x/t575-1-1-any.pkg.tar.zst".to_vec(),
                ..Default::default()
            },
            root: tree.clone(),
            usr: true,
            sum: b"abc".to_vec(),
            ..Laid::default()
        };
        let host_before = std::fs::metadata("/usr/share/glib-2.0/schemas/gschemas.compiled")
            .ok()
            .and_then(|m| m.modified().ok());
        let c = build(std::slice::from_ref(&l), &roots).unwrap();
        if c.failed.iter().any(|f| f.windows(5).any(|w| w == b"bwrap")) {
            eprintln!("skipped: bwrap cannot make an overlay here: {:?}", c.failed);
            crate::pkg::rm_tree(&roots);
            return;
        }
        assert_eq!(c.built, p(&["the GSettings schemas"]), "{c:?}");
        assert!(!c.reused);
        let compiled = cat!(c.root, "/usr/share/glib-2.0/schemas/gschemas.compiled");
        let data = std::fs::read(shell::path(&compiled)).unwrap();
        assert!(data.windows(15).any(|w| w == b"org.omabox.t575"));
        // (only regular files and folders in the tree: no whiteout, no work dir)
        for f in files_under(&c.root) {
            let m = std::fs::symlink_metadata(shell::path(&cat!(c.root, "/", f))).unwrap();
            assert!(m.is_file(), "{}", String::from_utf8_lossy(&f));
        }
        assert_eq!(
            std::fs::metadata("/usr/share/glib-2.0/schemas/gschemas.compiled")
                .ok()
                .and_then(|m| m.modified().ok()),
            host_before,
            "the host's untouched"
        );
        let again = build(std::slice::from_ref(&l), &roots).unwrap();
        assert!(again.reused);
        assert_eq!(again.root, c.root);
        assert_eq!(again.built, c.built);
        let left: Vec<_> = std::fs::read_dir(&base)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(".tmp-"))
            .collect();
        assert!(left.is_empty(), "no temporary folder left");
        crate::pkg::rm_tree(&roots);
    }
}
