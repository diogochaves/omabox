//! What every shot leaves and reads (finding 81): $D/shots.tsv (what each shot is of, for `--in`),
//! the last whole frame of each thing shot for --changed ($D/changed, finding 243), where an image
//! goes (shot_path, a jailed caller's fd: fd_file), the shot-fit setting (#188), a region cut to the
//! screen or window (#240), and what ImageMagick says two frames differ in.

use crate::cat;
use crate::exit::{Ctx, Res, say};
use crate::jail::in_jail;
use crate::num::{awk_num, awk_str, fixed};
use crate::paths::dir_of;
use crate::screen::stamp;
use crate::shell::{self, strip_nl};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::process::Stdio;

/// `mkdir -p -- DIR`: its own words on stderr when it cannot.
pub fn mkdir_p(dir: &[u8]) -> bool {
    let mut c = crate::sig::command("mkdir");
    c.arg("-p")
        .arg("--")
        .arg(std::ffi::OsStr::from_bytes(dir))
        .stdin(Stdio::null());
    crate::sig::run_status(c).is_ok_and(|rc| rc == 0)
}

/// `readlink -f -- V`, empty when it fails (`[ "$X" = "$(readlink -f -- "$V")" ]`).
pub fn real(v: &[u8]) -> Vec<u8> {
    crate::repo::readlink_f(v).unwrap_or_default()
}

/// `X=$(readlink -f -- "$V")`: the path, or the command ended, 1, saying why (bash's set -e ended
/// it there unsaid: finding 442).
pub fn real_or_end(ctx: &crate::exit::Ctx, v: &[u8]) -> Res<Vec<u8>> {
    crate::repo::readlink_f(v).ok_or_else(|| {
        ctx.die(cat!(
            ctx.label(),
            "cannot resolve ",
            v,
            " (a folder on its way is missing or cannot be looked into, or a link loops)"
        ))
    })
}

/// `mv -f -- SRC DST` as coreutils' mv: into DST when it is a directory (a link to one too), else
/// over it; mv's own words on stderr when it cannot (it is run for that).
pub fn mv_f(src: &[u8], dst: &[u8]) -> bool {
    let d = shell::path(dst);
    let to = if d.is_dir() {
        cat!(dst, "/", shell::basename(src))
    } else {
        dst.to_vec()
    };
    if std::fs::rename(shell::path(src), shell::path(&to)).is_ok() {
        return true;
    }
    let mut c = crate::sig::command("mv");
    c.args(["-f", "--"])
        .arg(std::ffi::OsStr::from_bytes(src))
        .arg(std::ffi::OsStr::from_bytes(dst))
        .stdin(Stdio::null());
    crate::sig::run_status(c).is_ok_and(|rc| rc == 0)
}

/// "cannot write PATH: WHY": a file omabox could not write, in its words (bash's were its redirection
/// line's, "PATH: WHY" after its script and line: finding 441).
pub fn cant_write(p: &[u8], e: &std::io::Error) -> Vec<u8> {
    cat!("cannot write ", p, ": ", why(e))
}

/// strerror's words for an error, as bash says them after a redirection that failed.
pub fn why(e: &std::io::Error) -> String {
    let code = e.raw_os_error().unwrap_or(libc::EIO);
    // SAFETY: strerror's string for a valid errno, read at once.
    unsafe {
        std::ffi::CStr::from_ptr(libc::strerror(code))
            .to_string_lossy()
            .into_owned()
    }
}

/// The first bytes of every PNG.
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// What omabox writes over at a path its caller named (#338, finding 621): nothing there, or a
/// regular file, never a link, that is empty or holds a PNG (an image of its own, a `mktemp`'s
/// file). The refusal's words for anything else: a text file of the user's is never overwritten
/// by a pre-approved shot.
pub fn overwrite_refusal(p: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let path = shell::path(p);
    if let Some(m) = link_refusal(p) {
        return Some(m);
    }
    // (a path that cannot be looked at cannot be written either: its own words come where it is)
    let Ok(m) = std::fs::symlink_metadata(&path) else {
        return None;
    };
    if m.len() == 0 {
        return None;
    }
    let mut head = [0u8; 8];
    let png = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && &head == PNG_MAGIC;
    (!png).then(|| {
        cat!(
            p,
            " is there and is not a PNG: omabox writes over no file but an image (name a new path, or remove it first)"
        )
    })
}

/// What omabox replaces at a path its caller named when the file is not an image (a recording, its
/// marks and captions: finding 749): nothing there, or a regular file, never a link or anything
/// else. A regular file is replaced by a rename in its folder (OutFile), never written into, so a
/// hard link to another file leaves that file as it was.
pub fn link_refusal(p: &[u8]) -> Option<Vec<u8>> {
    let m = std::fs::symlink_metadata(shell::path(p)).ok()?;
    if m.file_type().is_symlink() {
        return Some(cat!(
            p,
            " is a link: omabox writes through none (name the file itself, or a new path)"
        ));
    }
    (!m.is_file()).then(|| cat!(p, " is there and is not a file (name a new path)"))
}

/// A PNG named to magick: `png:PATH`, so no `coder:` prefix in PATH (`msl:`, `ephemeral:`,
/// `text:`) and no `@` list means anything to it (#338's review).
pub fn png_arg(p: &[u8]) -> Vec<u8> {
    cat!("png:", p)
}

/// TEXT as magick's -label draws it as it is: magick reads `%w`, `\\n`, `&lt;` and, at its start,
/// `@FILE` (that file's text) in a label, so what makes them is escaped (#672).
pub fn magick_label(text: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(text.len());
    for &c in text {
        match c {
            b'%' => o.push(b'%'),
            b'\\' | b'&' | b'@' => o.push(b'\\'),
            _ => {}
        }
        o.push(c);
    }
    o
}

/// A PNG's name as a label under its picture on a sheet (label_text).
pub fn name_label(p: &[u8]) -> Vec<u8> {
    label_text(&shell::basename(p))
}

/// NAME (a PNG's, or its path) as a label under its picture: without `.png`, one line, a long one's
/// middle left out (a picture is 480 px wide, and a wider label runs into the next one's).
pub fn label_text(name: &[u8]) -> Vec<u8> {
    /// What fits, a capital or a character past ASCII counted as two.
    const FITS: usize = 54;
    let n = name.len().saturating_sub(4);
    let stem = match name.get(n..) {
        Some(e) if n > 0 && e.eq_ignore_ascii_case(b".png") => &name[..n],
        _ => name,
    };
    let text = String::from_utf8_lossy(stem);
    let text: Vec<char> = text
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    let w = |c: &char| 1 + usize::from(c.is_uppercase() || !c.is_ascii());
    if text.iter().map(w).sum::<usize>() <= FITS {
        return text.iter().collect::<String>().into_bytes();
    }
    let half = |it: &mut dyn Iterator<Item = &char>| {
        let mut sum = 0;
        it.take_while(|c| {
            sum += w(c);
            sum <= (FITS - 3) / 2
        })
        .count()
    };
    let (a, b) = (half(&mut text.iter()), half(&mut text.iter().rev()));
    let s: String = text[..a]
        .iter()
        .chain(&['.', '.', '.'])
        .chain(&text[text.len() - b..])
        .collect();
    s.into_bytes()
}

/// A file a caller named, open for reading as the regular file it is: never through a link at its
/// name, never a FIFO or a device (None for those, or for nothing there). Hand it to a tool as its
/// stdin (`png:-`), so no `coder:` prefix in the name means anything to it.
pub fn open_regular(p: &[u8]) -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(shell::path(p))
        .ok()?;
    f.metadata().ok().filter(|m| m.is_file())?;
    // (through a RAM HOME holder's root: still the holder checked once it is open, #520)
    if !crate::homeram::held() {
        return None;
    }
    Some(f)
}

/// A file omabox writes at a path its caller named: made or truncated, never through a link there.
pub fn create_nofollow(p: &[u8]) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(shell::path(p))
}

/// The folder a caller's file is written into, held open (#338's review): the file made, renamed
/// and removed only by its name in that folder's fd, so a folder on its way swapped for a link after
/// the checks (a box HOME is the box's to change) cannot send the write anywhere else.
#[derive(Clone)]
pub struct OutDir(std::sync::Arc<std::os::fd::OwnedFd>);

fn c_name(name: &[u8]) -> std::io::Result<std::ffi::CString> {
    if name.is_empty() || name.contains(&b'/') || name == b"." || name == b".." {
        return Err(std::io::Error::from_raw_os_error(libc::EINVAL));
    }
    std::ffi::CString::new(name).map_err(|_| std::io::Error::from_raw_os_error(libc::EINVAL))
}

fn rc(r: libc::c_int) -> std::io::Result<libc::c_int> {
    if r < 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(r)
    }
}

/// DIR's start when it is under a RAM HOME's holder's root (#520): (`/proc/N/root`, the rest), the
/// holder checked (homeram::holder_root_dir).
fn ram_root(dir: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    let rest = dir.strip_prefix(b"/proc/")?;
    let i = rest.iter().position(|&c| c == b'/')?;
    let after = rest[i..].strip_prefix(b"/root")?;
    if !(after.is_empty() || after.starts_with(b"/")) {
        return None;
    }
    let r = cat!("/proc/", &rest[..i], "/root");
    crate::homeram::holder_root_dir(&r).map(|_| (r, after))
}

impl OutDir {
    /// DIR (absolute, resolved) opened a folder at a time from `/`, none of them a link.
    pub fn open(dir: &[u8]) -> std::io::Result<OutDir> {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        if !dir.starts_with(b"/") {
            return Err(std::io::Error::from_raw_os_error(libc::EINVAL));
        }
        let fl = libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // A RAM HOME's holder's root (`/proc/N/root`, #520): that magic link alone followed, the
        // holder checked before and after it is opened (alive between: never a reused pid's).
        let (start, rest): (std::ffi::CString, &[u8]) = match ram_root(dir) {
            Some((r, rest)) => (
                std::ffi::CString::new(r)
                    .map_err(|_| std::io::Error::from_raw_os_error(libc::EINVAL))?,
                rest,
            ),
            None => (c"/".to_owned(), dir),
        };
        let first = if start.as_bytes() == b"/" {
            fl
        } else {
            fl & !libc::O_NOFOLLOW
        };
        // SAFETY: a C string of ours; open only adds a descriptor of ours.
        let fd = rc(unsafe { libc::open(start.as_ptr(), first) })?;
        // SAFETY: fd was just opened and is ours alone.
        let mut at = unsafe { OwnedFd::from_raw_fd(fd) };
        if start.as_bytes() != b"/" && ram_root(dir).is_none() {
            return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
        }
        for comp in rest
            .split(|&c| c == b'/')
            .filter(|c| !c.is_empty() && *c != b".")
        {
            let c = c_name(comp)?;
            // SAFETY: at is open, c a valid C string; openat only adds a descriptor of ours.
            let fd = rc(unsafe { libc::openat(at.as_raw_fd(), c.as_ptr(), fl) })?;
            // SAFETY: as above.
            at = unsafe { OwnedFd::from_raw_fd(fd) };
        }
        Ok(OutDir(std::sync::Arc::new(at)))
    }

    fn fd(&self) -> libc::c_int {
        use std::os::fd::AsRawFd;
        self.0.as_raw_fd()
    }

    /// NAME in the folder made new for writing (O_EXCL): never anything already there, a link or
    /// a FIFO planted after a check included.
    pub fn create_new(&self, name: &[u8]) -> std::io::Result<std::fs::File> {
        use std::os::fd::FromRawFd;
        let c = c_name(name)?;
        let fl = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // SAFETY: the folder's fd is open, c a valid C string; openat only adds a descriptor.
        let fd = rc(unsafe { libc::openat(self.fd(), c.as_ptr(), fl, 0o666 as libc::c_uint) })?;
        // SAFETY: fd was just opened and is ours alone.
        Ok(unsafe { std::fs::File::from_raw_fd(fd) })
    }

    /// NAME in the folder open for reading as the regular file it is: never through a link, never
    /// a FIFO or a device (None for those, or for nothing there).
    pub fn open_regular(&self, name: &[u8]) -> Option<std::fs::File> {
        use std::os::fd::FromRawFd;
        let c = c_name(name).ok()?;
        let fl =
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC;
        // SAFETY: the folder's fd is open, c a valid C string; openat only adds a descriptor.
        let fd = rc(unsafe { libc::openat(self.fd(), c.as_ptr(), fl) }).ok()?;
        // SAFETY: fd was just opened and is ours alone.
        let f = unsafe { std::fs::File::from_raw_fd(fd) };
        f.metadata().ok().filter(|m| m.is_file())?;
        Some(f)
    }

    /// NAME in the folder made or truncated for writing, never through a link there.
    pub fn create(&self, name: &[u8]) -> std::io::Result<std::fs::File> {
        use std::os::fd::FromRawFd;
        let c = c_name(name)?;
        let fl =
            libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // SAFETY: the folder's fd is open, c a valid C string; openat only adds a descriptor.
        let fd = rc(unsafe { libc::openat(self.fd(), c.as_ptr(), fl, 0o666 as libc::c_uint) })?;
        // SAFETY: fd was just opened and is ours alone.
        Ok(unsafe { std::fs::File::from_raw_fd(fd) })
    }

    /// FROM renamed TO, both in the folder.
    pub fn rename(&self, from: &[u8], to: &[u8]) -> std::io::Result<()> {
        let (f, t) = (c_name(from)?, c_name(to)?);
        // SAFETY: the folder's fd is open, both valid C strings.
        rc(unsafe { libc::renameat(self.fd(), f.as_ptr(), self.fd(), t.as_ptr()) }).map(|_| ())
    }

    /// NAME made a folder in this one (there already: fine) and held, never through a link.
    pub fn mkdir_open(&self, name: &[u8]) -> std::io::Result<OutDir> {
        use std::os::fd::{FromRawFd, OwnedFd};
        let c = c_name(name)?;
        // SAFETY: the folder's fd is open, c a valid C string.
        let r = unsafe { libc::mkdirat(self.fd(), c.as_ptr(), 0o777) };
        if r != 0 {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() != Some(libc::EEXIST) {
                return Err(e);
            }
        }
        let fl = libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // SAFETY: as above; openat only adds a descriptor of ours.
        let fd = rc(unsafe { libc::openat(self.fd(), c.as_ptr(), fl) })?;
        // SAFETY: fd was just opened and is ours alone.
        Ok(OutDir(std::sync::Arc::new(unsafe {
            OwnedFd::from_raw_fd(fd)
        })))
    }

    /// NAME in the folder removed.
    pub fn remove(&self, name: &[u8]) -> std::io::Result<()> {
        let c = c_name(name)?;
        // SAFETY: the folder's fd is open, c a valid C string.
        rc(unsafe { libc::unlinkat(self.fd(), c.as_ptr(), 0) }).map(|_| ())
    }

    /// overwrite_refusal of NAME in the folder (SHOWN: its path, as the refusal says it).
    pub fn refusal(&self, name: &[u8], shown: &[u8]) -> Option<Vec<u8>> {
        self.refusal_as(name, shown, true)
    }

    /// link_refusal of NAME in the folder, or with PNG overwrite_refusal's.
    pub fn refusal_as(&self, name: &[u8], shown: &[u8], png: bool) -> Option<Vec<u8>> {
        use std::os::fd::FromRawFd;
        let Ok(c) = c_name(name) else {
            return Some(cat!(shown, " is no file name (name a new path)"));
        };
        // SAFETY: an all-zero stat is a valid out buffer for fstatat.
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: the folder's fd is open, c a valid C string, st ours to write.
        if unsafe { libc::fstatat(self.fd(), c.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } != 0
        {
            return None;
        }
        match st.st_mode & libc::S_IFMT {
            libc::S_IFLNK => {
                return Some(cat!(
                    shown,
                    " is a link: omabox writes through none (name the file itself, or a new path)"
                ));
            }
            libc::S_IFREG => {}
            _ => return Some(cat!(shown, " is there and is not a file (name a new path)")),
        }
        if !png || st.st_size == 0 {
            return None;
        }
        let fl = libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;
        // SAFETY: as above; openat only adds a descriptor of ours.
        let fd = unsafe { libc::openat(self.fd(), c.as_ptr(), fl) };
        let mut head = [0u8; 8];
        let png = fd >= 0 && {
            use std::io::Read;
            // SAFETY: fd was just opened and is ours alone.
            let mut f = unsafe { std::fs::File::from_raw_fd(fd) };
            f.read_exact(&mut head).is_ok() && &head == PNG_MAGIC
        };
        (!png).then(|| {
            cat!(
                shown,
                " is there and is not a PNG: omabox writes over no file but an image (name a new path, or remove it first)"
            )
        })
    }
}

/// Whether folder P (resolved) is one a box writes: a box HOME (`HOMES/NAME/home`) or a box's
/// runtime dir (`$XDG_RUNTIME_DIR/omabox/NAME/run`), or anything under them. A link in there is the
/// box's to plant, so a caller's path is never resolved through one (S7).
pub fn box_writable(p: &[u8]) -> bool {
    let runtime = shell::env_or_empty("XDG_RUNTIME_DIR");
    let mut roots = vec![(real(&crate::paths::homes()), &b"home"[..])];
    if !runtime.is_empty() {
        roots.push((real(&cat!(runtime, "/omabox")), &b"run"[..]));
    }
    roots
        .iter()
        .any(|(root, sub)| !root.is_empty() && under_box_part(p, root, sub))
        || crate::homeram::in_ram_home(p)
}

/// Whether P is ROOT/NAME/SUB or under it.
pub fn under_box_part(p: &[u8], root: &[u8], sub: &[u8]) -> bool {
    let Some(rest) = p.strip_prefix(root).and_then(|r| r.strip_prefix(b"/")) else {
        return false;
    };
    let mut parts = rest.split(|&c| c == b'/');
    parts.next().is_some_and(|n| !n.is_empty()) && parts.next() == Some(sub)
}

/// DIR resolved a folder at a time from `/` (or the cwd), as `readlink -f` resolves it, but a link
/// met in a folder GUARDED names (box_writable) refused, never followed: the folders that are there
/// (resolved, with no link in it) and the names after them that are not (each a plain name).
#[allow(clippy::type_complexity)]
pub fn walk_folder(
    dir: &[u8],
    guarded: &dyn Fn(&[u8]) -> bool,
) -> Result<(Vec<u8>, Vec<Vec<u8>>), Vec<u8>> {
    if dir.is_empty() {
        return Err(b"cannot resolve an empty path".to_vec());
    }
    let mut cur: Vec<u8> = if dir[0] == b'/' {
        b"/".to_vec()
    } else {
        std::env::current_dir()
            .map(|d| shell::bytes(&d).to_vec())
            .map_err(|e| cat!("cannot resolve ", dir, ": ", why(&e)))?
    };
    let mut todo: std::collections::VecDeque<Vec<u8>> = dir
        .split(|&c| c == b'/')
        .filter(|c| !c.is_empty() && *c != b".")
        .map(<[u8]>::to_vec)
        .collect();
    let mut missing: Vec<Vec<u8>> = Vec::new();
    let mut hops = 0;
    let join = |a: &[u8], b: &[u8]| {
        if a == b"/" {
            cat!("/", b)
        } else {
            cat!(a, "/", b)
        }
    };
    // (how much of CUR `..` never takes: `/`, or a RAM HOME's holder's root, #520)
    let mut floor = 1;
    while let Some(c) = todo.pop_front() {
        if c == b".." {
            if missing.pop().is_none() && cur.len() > floor {
                let i = cur.iter().rposition(|&b| b == b'/').unwrap_or(0);
                cur.truncate(i.max(floor));
            }
            continue;
        }
        if !missing.is_empty() {
            missing.push(c);
            continue;
        }
        // A RAM HOME's holder's root (`/proc/N/root`, the holder checked): walked under as the
        // kernel does (its namespace is the host's but for DIR), not read as a link to `/`.
        if todo.len() >= 2
            && let Some(j) = crate::homeram::jump(&cur, &c, &todo[0], &todo[1])
        {
            todo.pop_front();
            todo.pop_front();
            cur = j;
            floor = cur.len();
            continue;
        }
        let next = join(&cur, &c);
        let st = match std::fs::symlink_metadata(shell::path(&next)) {
            Ok(st) => st,
            Err(e) if e.raw_os_error() == Some(libc::ENOENT) => {
                missing.push(c);
                continue;
            }
            Err(e) => return Err(cat!("cannot resolve ", next, ": ", why(&e))),
        };
        if st.file_type().is_symlink() {
            if guarded(&cur) {
                return Err(cat!(
                    next,
                    " is a link in a box's folder: omabox follows none there (name a folder of the box's own, or one outside it)"
                ));
            }
            hops += 1;
            if hops > 40 {
                return Err(cat!("cannot resolve ", dir, ": too many links"));
            }
            let t = std::fs::read_link(shell::path(&next))
                .map_err(|e| cat!("cannot resolve ", next, ": ", why(&e)))?;
            let t = shell::bytes(&t).to_vec();
            if t.first() == Some(&b'/') {
                cur = b"/".to_vec();
                floor = 1;
            }
            for p in t
                .split(|&b| b == b'/')
                .filter(|p| !p.is_empty() && *p != b".")
                .rev()
            {
                todo.push_front(p.to_vec());
            }
            continue;
        }
        if !st.is_dir() {
            return Err(cat!("cannot write in ", next, ": it is no folder"));
        }
        cur = next;
    }
    if !crate::homeram::held() {
        return Err(cat!(
            "cannot resolve ",
            dir,
            ": a RAM HOME's holder ended meanwhile"
        ));
    }
    Ok((cur, missing))
}

/// DIR's folder held (OutDir), as walk_folder resolves it (a link in a box's folder refused), the
/// folders still missing made (MAKE) one at a time in the folder before, none through a link: its
/// path as held, and the hold.
pub fn hold_folder(
    dir: &[u8],
    make: bool,
    guarded: &dyn Fn(&[u8]) -> bool,
) -> Result<(Vec<u8>, OutDir), Vec<u8>> {
    let (mut path, missing) = walk_folder(dir, guarded)?;
    if !missing.is_empty() && !make {
        return Err(cat!(
            "cannot read in ",
            dir,
            ": ",
            why(&std::io::Error::from_raw_os_error(libc::ENOENT))
        ));
    }
    let mut held =
        OutDir::open(&path).map_err(|e| cat!("cannot write in ", path, ": ", why(&e)))?;
    for m in missing {
        path = if path == b"/" {
            cat!("/", m)
        } else {
            cat!(path, "/", m)
        };
        held = held
            .mkdir_open(&m)
            .map_err(|e| cat!("cannot make the directory ", dir, ": ", why(&e)))?;
    }
    Ok((path, held))
}

/// shot_path OUT: OUT's directory made, then OUT (resolved) written once and removed as OUT.part, so
/// a path that cannot be written stops here, saying why (issue #63). OUT resolved, its FILE and the
/// folder they are in, held (OutDir: where the shot is then made and renamed). OUT and OUT.part are
/// written over only as overwrite_refusal lets them be (#338).
pub fn shot_path(ctx: &Ctx, out: &[u8]) -> Res<(Vec<u8>, Vec<u8>, OutDir)> {
    if let Some(m) = overwrite_refusal(out) {
        return Err(ctx.die(cat!("shot: ", m)));
    }
    let (folder, held) =
        hold_folder(&dir_of(out), true, &box_writable).map_err(|m| ctx.die(cat!("shot: ", m)))?;
    let out = if folder == b"/" {
        cat!("/", shell::basename(out))
    } else {
        cat!(folder, "/", shell::basename(out))
    };
    let file = cat!(out, ".part");
    let (ob, fb) = (shell::basename(&out), shell::basename(&file));
    if let Some(m) = held.refusal(&ob, &out).or_else(|| held.refusal(&fb, &file)) {
        return Err(ctx.die(cat!("shot: ", m)));
    }
    if let Err(e) = held.create(&fb) {
        return Err(ctx.die(cat!("shot: cannot write ", out, ": ", why(&e))));
    }
    let _ = held.remove(&fb);
    Ok((out, file, held))
}

/// A file omabox puts at a path its caller named, in the folder it is in held (finding 749: a
/// recording, its marks, captions and contact sheet; look's contact sheet): made new as NAME.part
/// (O_EXCL, so nothing planted there is written through), filled, and renamed NAME in that folder,
/// never through a link at NAME or on its way. PNG: written over only as overwrite_refusal lets it
/// be, else only as link_refusal does.
#[derive(Clone)]
pub struct OutFile {
    pub dir: OutDir,
    /// Its folder (resolved, as held) and its name there.
    pub folder: Vec<u8>,
    pub name: Vec<u8>,
    png: bool,
}

impl OutFile {
    /// OUT as the caller named it: refused if it is a link (or as PNG says), its folder made, OUT
    /// resolved, the folder held, NAME and NAME.part checked again in it, and NAME.part made once
    /// and removed (a path that cannot be written stops here). Err: the words for why.
    pub fn at(out: &[u8], png: bool) -> Result<OutFile, Vec<u8>> {
        OutFile::at_in(out, png, &box_writable)
    }

    /// `at`, a folder link refused wherever GUARDED says the box writes (box_writable; a test's own).
    pub fn at_in(
        out: &[u8],
        png: bool,
        guarded: &dyn Fn(&[u8]) -> bool,
    ) -> Result<OutFile, Vec<u8>> {
        let named = if png {
            overwrite_refusal(out)
        } else {
            link_refusal(out)
        };
        if let Some(m) = named {
            return Err(m);
        }
        let (folder, held) = hold_folder(&dir_of(out), true, guarded)?;
        let f = OutFile {
            dir: held,
            folder,
            name: shell::basename(out),
            png,
        };
        f.check()?;
        let part = f.part_name();
        f.clear_part()?;
        f.dir
            .create_new(&part)
            .map_err(|e| cant_write(&f.path(), &e))?;
        let _ = f.dir.remove(&part);
        Ok(f)
    }

    /// PATH as `at` resolved it before (record start's, for record stop): its folder held with no
    /// link on its way (a folder a box swapped for a link since is refused, never followed), NAME
    /// and NAME.part checked.
    pub fn resolved(path: &[u8], png: bool) -> Result<OutFile, Vec<u8>> {
        let f = OutFile::in_dir(&dir_of(path), &shell::basename(path), png)?;
        f.check()?;
        Ok(f)
    }

    /// The folder DIR (absolute, resolved) held, with NAME in it.
    pub fn in_dir(dir: &[u8], name: &[u8], png: bool) -> Result<OutFile, Vec<u8>> {
        let held = OutDir::open(dir).map_err(|e| cant_write(&cat!(dir, "/", name), &e))?;
        Ok(OutFile {
            dir: held,
            folder: dir.to_vec(),
            name: name.to_vec(),
            png,
        })
    }

    /// Another NAME in the same folder held.
    pub fn beside(&self, name: &[u8], png: bool) -> OutFile {
        OutFile {
            dir: self.dir.clone(),
            folder: self.folder.clone(),
            name: name.to_vec(),
            png,
        }
    }

    /// Its path, as said (the folder as it was held).
    pub fn path(&self) -> Vec<u8> {
        if self.folder == b"/" {
            cat!("/", self.name)
        } else {
            cat!(self.folder, "/", self.name)
        }
    }

    pub fn part_name(&self) -> Vec<u8> {
        cat!(self.name, ".part")
    }

    /// NAME and NAME.part as the rules let them be written over; Err: the refusal.
    pub fn check(&self) -> Result<(), Vec<u8>> {
        let (path, part) = (self.path(), self.part_name());
        match self
            .dir
            .refusal_as(&self.name, &path, self.png)
            .or_else(|| self.dir.refusal_as(&part, &cat!(path, ".part"), self.png))
        {
            Some(m) => Err(m),
            None => Ok(()),
        }
    }

    /// A NAME.part left by an earlier run, gone (a regular file only: check says so first).
    fn clear_part(&self) -> Result<(), Vec<u8>> {
        let part = self.part_name();
        if let Some(m) = self
            .dir
            .refusal_as(&part, &cat!(self.path(), ".part"), self.png)
        {
            return Err(m);
        }
        let _ = self.dir.remove(&part);
        Ok(())
    }

    /// NAME.part made new for writing (never anything already there).
    pub fn create_part(&self) -> Result<std::fs::File, Vec<u8>> {
        self.clear_part()?;
        self.dir
            .create_new(&self.part_name())
            .map_err(|e| cant_write(&cat!(self.path(), ".part"), &e))
    }

    /// NAME.part removed.
    pub fn remove_part(&self) {
        let _ = self.dir.remove(&self.part_name());
    }

    /// NAME.part renamed NAME, NAME checked once more just before (a link planted at it since is
    /// refused, not replaced); NAME.part gone when it cannot be.
    pub fn commit(&self) -> Result<(), Vec<u8>> {
        let r = match self.dir.refusal_as(&self.name, &self.path(), self.png) {
            Some(m) => Err(m),
            None => self
                .dir
                .rename(&self.part_name(), &self.name)
                .map_err(|e| cant_write(&self.path(), &e)),
        };
        if r.is_err() {
            self.remove_part();
        }
        r
    }

    /// FROM's bytes put at NAME: NAME.part made, filled, renamed.
    pub fn put(&self, from: &mut dyn std::io::Read) -> Result<(), Vec<u8>> {
        self.check()?;
        let mut f = self.create_part()?;
        if let Err(e) = std::io::copy(from, &mut f).and_then(|_| f.flush()) {
            self.remove_part();
            return Err(cant_write(&self.path(), &e));
        }
        drop(f);
        self.commit()
    }

    /// NAME removed (an earlier take's file): only a regular file, never what a link leads to.
    pub fn remove(&self) {
        if self.dir.refusal_as(&self.name, b"", false).is_none() {
            let _ = self.dir.remove(&self.name);
        }
    }
}

/// stat -f's names of the filesystems fd_file takes (ext4 says ext2/ext3). No network filesystem: a
/// hard mount whose server is gone blocks a read for ever.
const FD_FS: &str = "ext2/ext3 btrfs xfs tmpfs f2fs zfs overlayfs bcachefs ramfs jfs reiserfs nilfs2 exfat vfat msdos ntfs ntfs3";

/// fd_file N r|w WHAT: fd N (3-9), a jailed caller's file its omabox opened and passed, checked
/// without opening anything: a regular file, open for reading or for writing as WHAT uses it, on a
/// filesystem of files on a disk or in memory (FD_FS).
pub fn fd_file(ctx: &Ctx, n: &[u8], write: bool, what: &str) -> Res<()> {
    if !shell::re_match("^[3-9]$", n) {
        return Err(ctx.die(cat!(what, ": an fd is 3 to 9, got ", n)));
    }
    let dev = cat!("/dev/fd/", n);
    // (`[ -f ]` as bash's test has it: a mode of no type, an eventfd's, is a regular file too)
    let f_ok = std::fs::metadata(shell::path(&dev)).is_ok_and(|m| {
        use std::os::unix::fs::MetadataExt;
        m.is_file() || m.mode() & libc::S_IFMT == 0
    });
    if !f_ok {
        return Err(ctx.die(cat!(what, ": fd ", n, " is not a file")));
    }
    let info = std::fs::read(shell::path(&cat!("/proc/self/fdinfo/", n))).unwrap_or_default();
    let fl = info
        .split(|&c| c == b'\n')
        .find(|l| l.starts_with(b"flags:"))
        .map(|l| shell::words(l).get(1).cloned().unwrap_or_default())
        .unwrap_or_default();
    if !shell::re_match("^[0-7]{1,11}$", &fl) {
        return Err(ctx.die(cat!(what, ": fd ", n, " cannot be looked at")));
    }
    let f = i64::from_str_radix(&String::from_utf8_lossy(&fl), 8).unwrap_or(0);
    if f & 0o10_000_000 != 0 {
        return Err(ctx.die(cat!(
            what,
            ": fd ",
            n,
            " is O_PATH, not open for reading or writing"
        )));
    }
    match (write, f & 3) {
        (false, 0 | 2) | (true, 1 | 2) => {}
        (false, _) => return Err(ctx.die(cat!(what, ": fd ", n, " is not open for reading"))),
        (true, _) => return Err(ctx.die(cat!(what, ": fd ", n, " is not open for writing"))),
    }
    let mut c = crate::sig::command("stat");
    c.args(["-f", "-c", "%T"])
        .arg(std::ffi::OsStr::from_bytes(&dev))
        .stderr(Stdio::null());
    // (`t=$(stat ...)`)
    let t = crate::sig::run_output(c)
        .ok()
        .filter(|(rc, _)| *rc == 0)
        .map(|(_, out)| strip_nl(&out));
    let Some(t) = t else {
        return Err(ctx.die(cat!(what, ": fd ", n, ": cannot tell its filesystem")));
    };
    if !FD_FS.split(' ').any(|k| k.as_bytes() == t.as_slice()) {
        return Err(ctx.die(cat!(
            what,
            ": fd ",
            n,
            " is not a file on a disk or in memory (its filesystem: ",
            t,
            ")"
        )));
    }
    Ok(())
}

/// conf_check shot-fit V: its normal form (off, or a longest side), or None.
pub fn fit_check(v: &[u8]) -> Option<Vec<u8>> {
    match v {
        b"off" | b"0" => Some(b"off".to_vec()),
        _ => shell::re_match("^[1-9][0-9]{1,4}$", v).then(|| v.to_vec()),
    }
}

/// conf_get shot-fit: the config's last `shot-fit = V` (blanks around taken off), off when none; one
/// that does not check out is said and ignored.
fn fit_conf() -> Vec<u8> {
    crate::conf::conf_get("shot-fit", fit_check, b"off")
}

/// shot_fit_default (#188): the --fit a shot takes when it is given none: $OMABOX_SHOT_FIT (a jailed
/// caller's, sent by its omabox), else the shot-fit setting; empty when off. A bad $OMABOX_SHOT_FIT
/// is said and refused (Err), not ignored.
pub fn shot_fit_default() -> Result<Vec<u8>, ()> {
    let e = if in_jail() {
        shell::env_or_empty("OMABOX_RELAY_SHOT_FIT")
    } else {
        shell::env_or_empty("OMABOX_SHOT_FIT")
    };
    let v = if e.is_empty() {
        fit_conf()
    } else {
        match fit_check(&e) {
            Some(v) => v,
            None => {
                say(cat!(
                    "shot: OMABOX_SHOT_FIT is off, 0 or the longest side in pixels (10-99999), got ",
                    e
                ));
                return Err(());
            }
        }
    };
    Ok(if v == b"off" { Vec::new() } else { v })
}

/// two_files CMD SO_FAR NEW: a second file named where a command takes one: refused since 1.0
/// (#287), where the last was taken.
pub fn two_files(ctx: &Ctx, cmd: &str, so_far: &[u8], new: &[u8]) -> Res<()> {
    if so_far.is_empty() {
        return Ok(());
    }
    Err(ctx.usage_die(cat!(
        cmd,
        ": two files, ",
        so_far,
        " and ",
        new,
        ": name one (refused since 1.0, where the last was taken)"
    )))
}

/// geom_clip X Y W H LW LH (#240): the region's part inside 0,0 LWxLH, and what was cut (by edge,
/// ", " between); None when nothing of it is inside.
pub fn geom_clip(r: [i64; 4], lw: i64, lh: i64) -> Option<([i64; 4], Vec<u8>)> {
    let [mut x, mut y, w, h] = r;
    let (mut x1, mut y1) = (x.saturating_add(w), y.saturating_add(h));
    let mut cut: Vec<String> = Vec::new();
    if x < 0 {
        cut.push(format!("{} px past the left edge", x.saturating_neg()));
        x = 0;
    }
    if y < 0 {
        cut.push(format!("{} px past the top edge", y.saturating_neg()));
        y = 0;
    }
    if x1 > lw {
        cut.push(format!("{} px past the right edge", x1.saturating_sub(lw)));
        x1 = lw;
    }
    if y1 > lh {
        cut.push(format!("{} px past the bottom edge", y1.saturating_sub(lh)));
        y1 = lh;
    }
    if !(x1 > x && y1 > y) {
        return None;
    }
    Some((
        [x, y, x1.saturating_sub(x), y1.saturating_sub(y)],
        cut.join(", ").into_bytes(),
    ))
}

/// png_size FILE: its width and height, from its header; why not said when it cannot read the file,
/// or the file ends before its 16th byte (in omabox's words: bash's were od's, finding 441).
/// tag_scale FILE SCALE: the shot's comment says its scale, image pixels per layout pixel (`omabox
/// scale=1.5`, #267): a crop of it keeps it, and find --image reads it. Nothing when FILE cannot be
/// read or written, or is not a PNG.
pub fn tag_scale(f: &[u8], scale: f64) {
    if !(scale.is_finite() && scale > 0.0) {
        return;
    }
    let s = format!("{scale:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let p = shell::path(f);
    let Ok(b) = std::fs::read(&p) else { return };
    if let Some(t) = crate::imgfind::png_with_comment(&b, format!("omabox scale={s}").as_bytes()) {
        let _ = std::fs::write(p, t);
    }
}

/// png_crop FILE X Y W H: FILE cut to that part of it, in place, by ImageMagick (#423: a region
/// grabbed from a whole pixel): read as the regular file it is and written again with no link at its
/// name, magick between on its stdin and stdout; no date chunks, so the same pixels still give the
/// same bytes (#191). Whether it was.
pub fn png_crop(f: &[u8], [x, y, w, h]: [i64; 4]) -> bool {
    let Some(src) = open_regular(f) else {
        return false;
    };
    #[expect(
        clippy::disallowed_methods,
        reason = "before the ratchet; may run off main, where sig's foreground lock would queue it (#530)"
    )]
    let r = crate::sig::command("magick")
        .arg("png:-")
        .args(["-crop", &format!("{w}x{h}+{x}+{y}"), "+repage"])
        .args(["-define", "png:compression-level=1"])
        .args(["-define", "png:exclude-chunks=date,time", "png:-"])
        .stdin(Stdio::from(src))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    match r {
        Ok(o) if o.status.success() && !o.stdout.is_empty() => create_nofollow(f)
            .and_then(|mut t| t.write_all(&o.stdout))
            .is_ok(),
        _ => false,
    }
}

pub fn png_size(f: &[u8]) -> Option<(i64, i64)> {
    let data = match std::fs::read(shell::path(f)) {
        Ok(d) => d,
        Err(e) => {
            say_raw(&cat!("omabox: cannot read ", f, ": ", why(&e), "\n"));
            return None;
        }
    };
    if data.len() < 16 {
        say_raw(&cat!("omabox: ", f, " is too short for a PNG\n"));
        return None;
    }
    let b = data.get(16..24)?;
    let n = |o: usize| {
        (i64::from(b[o]) << 24)
            | (i64::from(b[o + 1]) << 16)
            | (i64::from(b[o + 2]) << 8)
            | i64::from(b[o + 3])
    };
    Some((n(0), n(4)))
}

/// `wc -l < FILE`.
fn lines_in(p: &std::path::Path) -> usize {
    std::fs::read(p)
        .map(|d| d.iter().filter(|&&c| c == b'\n').count())
        .unwrap_or(0)
}

/// `tail -n N FILE > FILE.new && mv FILE.new FILE`.
fn keep_last(p: &std::path::Path, new: &std::path::Path, n: usize) {
    let Ok(d) = std::fs::read(p) else { return };
    let mut starts = vec![0];
    for (i, &c) in d.iter().enumerate() {
        if c == b'\n' && i + 1 < d.len() {
            starts.push(i + 1);
        }
    }
    let from = if d.is_empty() {
        0
    } else {
        starts[starts.len().saturating_sub(n)]
    };
    if std::fs::write(new, &d[from..]).is_ok() {
        let _ = mv_f(shell::bytes(new), shell::bytes(p));
    }
}

/// `printf ... >> FILE` (or `>`): a write that fails ends the command, 1, as under set -e, said.
fn write_rec(p: &std::path::Path, data: &[u8], append: bool) -> Res<()> {
    let r = std::fs::OpenOptions::new()
        .append(append)
        .write(true)
        .truncate(!append)
        .create(true)
        .open(p)
        .and_then(|mut f| f.write_all(data));
    if let Err(e) = r {
        let _ =
            std::io::stderr().write_all(&cat!("omabox: ", cant_write(shell::bytes(p), &e), "\n"));
        return Err(crate::exit::Exit(1));
    }
    Ok(())
}

/// shot_record PATH MODE WHERE GEOMETRY [FILE]: what a shot is of, for `--in`: path, its size and
/// mtime, the box's mode, `window ADDRESS` or `screen X,Y`, what it covers and the image's size.
/// FILE: another name for it (a jailed caller's /dev/fd/N). The last 200 kept past 500.
pub fn shot_record(
    ctx: &Ctx,
    path: &[u8],
    mode: &[u8],
    where_: &[u8],
    geo: &[u8],
    file: &[u8],
) -> Res<()> {
    if path.iter().any(|&c| c == b'\t' || c == b'\n') {
        say("shot: a path with a tab or newline: no --in for this one");
        return Ok(());
    }
    let f = ctx.at("shots.tsv");
    let st = stamp(if file.is_empty() { path } else { file });
    write_rec(
        &f,
        &cat!(path, "\t", st, "\t", mode, "\t", where_, "\t", geo, "\n"),
        true,
    )?;
    if lines_in(&f) > 500 {
        keep_last(&f, &ctx.at("shots.tsv.new"), 200);
    }
    Ok(())
}

/// shot_ref_save FILE KEY WIN SHOT MODE GEOMETRY POINTER: the last whole frame of each thing shot
/// ($D/changed/KEY.png, KEY.tsv: the shot, the mode, "LWxLH IWxIH", the pointer then, when in ms, and
/// which window, WIN's id field), for a later --changed; the 8 latest kept.
pub fn shot_ref_save(ctx: &Ctx, file: &[u8], key: &[u8], win: &[u8], v: [&[u8]; 4]) -> Res<()> {
    let [shot, mode, geo, ptr] = v;
    let dir = cat!(ctx.d, "/changed");
    if !mkdir_p(&dir) {
        return Ok(());
    }
    let tmp = shell::path(&cat!(dir, "/.", key, ".png"));
    let png = shell::path(&cat!(dir, "/", key, ".png"));
    if std::fs::copy(shell::path(file), &tmp).is_err()
        || !mv_f(shell::bytes(&tmp), shell::bytes(&png))
    {
        let _ = std::fs::remove_file(&tmp);
        return Ok(());
    }
    let tsv = shell::path(&cat!(dir, "/", key, ".tsv"));
    let line = cat!(
        shot,
        "\t",
        mode,
        "\t",
        geo,
        "\t",
        ptr,
        "\t",
        crate::settle::now_ms().to_string(),
        crate::shotcmp::ident_field(win),
        "\n"
    );
    write_rec(&tsv, &line, false)?;
    // The pointer of a screen shot by its path too, for a later --since it.
    if ptr != b"-" {
        let p = shell::path(&cat!(dir, "/pointers.tsv"));
        write_rec(&p, &cat!(shot, "\t", ptr, "\n"), true)?;
        if lines_in(&p) > 200 {
            keep_last(&p, &shell::path(&cat!(dir, "/pointers.new")), 100);
        }
    }
    // (find's %T@ newest first, sort -rn: ties by the line, backwards)
    // (mtime, find's line, the name)
    type Png = ((i64, i64), Vec<u8>, Vec<u8>);
    let mut pngs: Vec<Png> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(shell::path(&dir)) {
        for e in rd.flatten() {
            let n = e.file_name().as_bytes().to_vec();
            if n.first() == Some(&b'.') || !n.ends_with(b".png") {
                continue;
            }
            let Ok(m) = std::fs::symlink_metadata(e.path()) else {
                continue;
            };
            use std::os::unix::fs::MetadataExt;
            let t = (m.mtime(), m.mtime_nsec());
            let line = cat!(format!("{}.{:09}0 ", t.0, t.1), n);
            pngs.push((t, line, n));
        }
    }
    pngs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, _, n) in pngs.iter().skip(8) {
        let base = &n[..n.len() - 4];
        let _ = std::fs::remove_file(shell::path(&cat!(dir, "/", n)));
        let _ = std::fs::remove_file(shell::path(&cat!(dir, "/", base, ".tsv")));
    }
    Ok(())
}

/// A caret: a change 4 px thin and 40 long at most (in layout pixels); tools/still's THIN and
/// CARET_LONG are the same. shot --changed and wait --since/--like leave one alone out.
pub fn caret_shaped(w: i64, h: i64) -> bool {
    (w <= 4 && h <= 40) || (h <= 4 && w <= 40)
}

/// A region X,Y,W,H in layout pixels as the image's, outwards ("X,Y,W,H"), for a mask; None when the
/// layout has no size.
pub fn to_image_px(r: [i64; 4], lw: i64, lh: i64, iw: i64, ih: i64) -> Option<Vec<u8>> {
    let [x, y, w, h] = r;
    let d = |a: i64, b: i64| {
        if b == 0 {
            None
        } else {
            Some(a.saturating_div(b))
        }
    };
    let a = d(x.saturating_mul(iw), lw)?;
    let b = d(y.saturating_mul(ih), lh)?;
    let c = d(
        w.saturating_mul(iw).saturating_add(lw).saturating_sub(1),
        lw,
    )?;
    let e = d(
        h.saturating_mul(ih).saturating_add(lh).saturating_sub(1),
        lh,
    )?;
    Some(format!("{a},{b},{c},{e}").into_bytes())
}

/// `-draw "rectangle X0,Y0 X1,Y1"` for each MASK (X,Y,W,H in image pixels: `IFS=, read`).
fn mask_draws(masks: &[Vec<u8>]) -> Option<Vec<Vec<u8>>> {
    let mut d = Vec::new();
    for m in masks {
        let f = shell::read_ifs(m, 4, b",");
        let (x, y) = (&f[0], &f[1]);
        let w = shell::dec(&f[2])?;
        let h = shell::dec(&f[3])?;
        let (xi, yi) = (shell::dec(x)?, shell::dec(y)?);
        d.push(b"-draw".to_vec());
        d.push(cat!(
            "rectangle ",
            x,
            ",",
            y,
            " ",
            xi.saturating_add(w).saturating_sub(1).to_string(),
            ",",
            yi.saturating_add(h).saturating_sub(1).to_string()
        ));
    }
    Some(d)
}

/// `magick A B -fill black MASKS... REST... 2>/dev/null`'s output; None when it failed.
fn magick_diff(a: &[u8], b: &[u8], masks: &[Vec<u8>], rest: &[&str]) -> Option<Vec<u8>> {
    let draws = mask_draws(masks)?;
    let mut c = crate::sig::command("magick");
    c.arg(std::ffi::OsStr::from_bytes(&png_arg(a)))
        .arg(std::ffi::OsStr::from_bytes(&png_arg(b)))
        .args(["-fill", "black"])
        .args(draws.iter().map(|d| std::ffi::OsStr::from_bytes(d)))
        .args(rest)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    #[expect(
        clippy::disallowed_methods,
        reason = "before the ratchet; may run off main, where sig's foreground lock would queue it (#530)"
    )]
    let o = c.output().ok()?;
    o.status.success().then_some(o.stdout)
}

/// diff_box A B [MASK]...: the box around the pixels that differ between two images of one size,
/// [X, Y, W, H] in image pixels; Some(None) when none do. A black border before the trim: %@ trims
/// the corners' colour, and a corner may have changed too (finding 243).
pub fn diff_box(a: &[u8], b: &[u8], masks: &[Vec<u8>]) -> Option<Option<[i64; 4]>> {
    let out = magick_diff(
        a,
        b,
        masks,
        &[
            "-compose",
            "difference",
            "-composite",
            "-alpha",
            "off",
            "-grayscale",
            "Brightness",
            "-threshold",
            "0",
            "-bordercolor",
            "black",
            "-border",
            "1",
            "-format",
            "%@",
            "info:",
        ],
    )?;
    let g = shell::subst(&out);
    let re = shell::Re::new(r"^([0-9]+)x([0-9]+)\+(-?[0-9]+)\+(-?[0-9]+)$")?;
    let m: Vec<i64> = (1..=4)
        .map(|i| re.group(&g, i).and_then(|v| shell::dec(&v)))
        .collect::<Option<Vec<i64>>>()?;
    if m[0] == 0 || m[1] == 0 {
        return Some(None);
    }
    Some(Some([m[2] - 1, m[3] - 1, m[0], m[1]]))
}

/// diff_parts A B [MASK]...: the separate places two images differ (32 px or more apart), [X, Y, W,
/// H] each in image pixels, to the nearest 8 px outwards (awk's numbers, as words).
pub fn diff_parts(a: &[u8], b: &[u8], masks: &[Vec<u8>]) -> Vec<[Vec<u8>; 4]> {
    let Some(out) = magick_diff(
        a,
        b,
        masks,
        &[
            "-compose",
            "difference",
            "-composite",
            "-alpha",
            "off",
            "-grayscale",
            "Brightness",
            "-threshold",
            "0",
            "-scale",
            "12.5%",
            "-threshold",
            "0",
            "-bordercolor",
            "black",
            "-border",
            "2",
            "-morphology",
            "Dilate",
            "Square:2",
            "-define",
            "connected-components:verbose=true",
            "-connected-components",
            "8",
            "null:",
        ],
    ) else {
        return Vec::new();
    };
    let mut parts = Vec::new();
    for (k, l) in out.split(|&c| c == b'\n').enumerate() {
        let f = shell::words(l);
        if k == 0 || f.last().map(Vec::as_slice) != Some(b"gray(255)") {
            continue;
        }
        let g: Vec<&[u8]> = f
            .get(1)
            .map(|v| v.split(|&c| c == b'x' || c == b'+').collect())
            .unwrap_or_default();
        let gv = |i: usize| awk_num(g.get(i).copied().unwrap_or_default());
        let (x, y) = (gv(2), gv(3));
        let (mut w, mut h) = (gv(0) - 4.0, gv(1) - 4.0);
        if w < 1.0 {
            w = 1.0;
        }
        if h < 1.0 {
            h = 1.0;
        }
        let s = |v: f64| awk_str(v * 8.0).into_bytes();
        parts.push([s(x), s(y), s(w), s(h)]);
    }
    parts
}

/// `awk -v a=A -v b=B 'BEGIN { s = sprintf("%.2f", a / b); sub(/\.?0+$/, "", s); print s }'`: A/B
/// to 2 decimals, its trailing zeros off; gawk's fatal words for B 0 (nothing printed).
pub fn ratio(a: i64, b: i64) -> Vec<u8> {
    if b == 0 {
        say_raw(b"awk: cmd. line:1: fatal: division by zero attempted\n");
        return Vec::new();
    }
    let s = fixed(a as f64 / b as f64, 2);
    let t = s.trim_end_matches('0');
    let t = if t.len() == s.len() {
        t
    } else {
        t.strip_suffix('.').unwrap_or(t)
    };
    t.as_bytes().to_vec()
}

/// Bytes on stderr as they are.
pub fn say_raw(v: &[u8]) {
    let _ = std::io::stderr().write_all(v);
}

/// zero_note MONITORS WAYLAND_SCREEN [OTHER] (#213, finding 286): what to say of the outputs listed
/// 0x0 in a box drawing on NVIDIA (WAYLAND_SCREEN true); empty otherwise. OTHER, the first render
/// node on another driver ("renderD128 amdgpu"), looked up when None.
pub fn zero_note(mons: &[u8], wayland_screen: bool, other: Option<&[u8]>) -> Vec<u8> {
    if !wayland_screen {
        return Vec::new();
    }
    let r = crate::jq::jq(
        &["-r", crate::jqprog::ZERO_NOTE_JQ],
        Some(mons),
        crate::jq::Err::Null,
    );
    let z = if r.ok() { r.text() } else { Vec::new() };
    if z.is_empty() {
        return Vec::new();
    }
    let other = match other {
        Some(o) => o.to_vec(),
        None => other_gpu(b"nvidia"),
    };
    let mut m = cat!(
        z,
        " listed 0x0: this box draws on NVIDIA, where a headless output (hyprctl output create headless) gets no mode (omabox log --grep REJECTED). omabox monitor add makes one that works; "
    );
    if other.is_empty() {
        m.extend(b"for a program that makes its own, a machine with a GPU other than NVIDIA's (this one has none)");
    } else {
        let (n, d) = match other.iter().position(|&c| c == b' ') {
            Some(i) => (other[..i].to_vec(), other[i + 1..].to_vec()),
            None => (other.clone(), other.clone()),
        };
        m.extend(cat!(
            "for a program that makes its own, a box on another GPU: OMABOX_RENDER_NODE=/dev/dri/",
            n,
            " omabox up --new (",
            n,
            " is ",
            d,
            ")"
        ));
    }
    m
}

/// other_gpu DRIVER: the first usable render node (readable and writable) on another driver, as
/// "renderD128 amdgpu"; empty for none.
pub fn other_gpu(driver: &[u8]) -> Vec<u8> {
    let mut nodes: Vec<Vec<u8>> = std::fs::read_dir("/dev/dri")
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().as_bytes().to_vec())
                .filter(|n| n.starts_with(b"renderD"))
                .collect()
        })
        .unwrap_or_default();
    nodes.sort();
    for n in nodes {
        let p = std::ffi::CString::new(cat!("/dev/dri/", n)).unwrap_or_default();
        // SAFETY: a valid C string; access only reads.
        if unsafe { libc::access(p.as_ptr(), libc::R_OK | libc::W_OK) } != 0 {
            continue;
        }
        let d = crate::repo::readlink_f(&cat!("/sys/class/drm/", n, "/device/driver"))
            .map(|p| shell::basename(&p))
            .unwrap_or_default();
        if d != driver {
            return cat!(n, " ", d);
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #672: a label's text is no code to magick (`@FILE`, `%w`, `\n`, `&lt;`), and a name's fits.
    #[test]
    fn labels_are_the_names() {
        assert_eq!(magick_label(b"@a %w\\n &lt;"), b"\\@a %%w\\\\n \\&lt;");
        assert_eq!(name_label(b"/x/home dark.png"), b"home dark");
        assert_eq!(name_label(b"a.PNG"), b"a");
        assert_eq!(name_label(b".png"), b".png");
        assert_eq!(name_label(b"a\nb\xff.jpg"), "a?b\u{fffd}.jpg".as_bytes());
        let long = cat!("start-", vec![b'x'; 60], "-end.png");
        assert_eq!(
            name_label(&long),
            cat!("start-", vec![b'x'; 19], "...", vec![b'x'; 21], "-end")
        );
        assert_eq!(
            name_label(&[b'W'; 40]),
            cat!(vec![b'W'; 12], "...", vec![b'W'; 12])
        );
    }

    /// #338's review: a folder on the way to a shot's -o swapped for a link after shot_path's checks
    /// (a box HOME is the box's) does not send the write: the file is made and renamed in the folder
    /// held. By name (the old way, kept here as the control) it lands where the link points.
    #[test]
    fn out_dir_holds_the_folder() {
        let t = std::env::temp_dir().join(format!("omabox-outdir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let (a, b, moved) = (t.join("a"), t.join("b"), t.join("a-moved"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let held = OutDir::open(shell::bytes(&a)).unwrap();
        // The swap: a moved away, a link to b in its place.
        std::fs::rename(&a, &moved).unwrap();
        std::os::unix::fs::symlink(&b, &a).unwrap();
        // By name: through the link, into b.
        let by_name = cat!(shell::bytes(&a), "/old.png");
        let part = cat!(by_name, ".part");
        create_nofollow(&part)
            .unwrap()
            .write_all(PNG_MAGIC)
            .unwrap();
        assert!(mv_f(&part, &by_name));
        assert!(
            b.join("old.png").exists(),
            "the control: by name it follows the link"
        );
        // Held: into the folder that was checked.
        held.create(b"x.png.part")
            .unwrap()
            .write_all(PNG_MAGIC)
            .unwrap();
        held.rename(b"x.png.part", b"x.png").unwrap();
        assert!(moved.join("x.png").exists() && !b.join("x.png").exists());
        held.remove(b"x.png").unwrap();
        assert!(!moved.join("x.png").exists());
        // No link on the way, at any folder; no name with a slash.
        assert!(
            OutDir::open(shell::bytes(&a)).is_err(),
            "a link as the folder"
        );
        assert!(OutDir::open(shell::bytes(&a.join("."))).is_err());
        assert!(OutDir::open(b"relative").is_err());
        assert!(held.create(b"../b/y.png").is_err() && !b.join("y.png").exists());
        // The overwrite rules, through the folder.
        std::fs::write(moved.join("text"), "keep").unwrap();
        std::fs::write(moved.join("img.png"), PNG_MAGIC).unwrap();
        std::fs::write(moved.join("empty"), "").unwrap();
        std::os::unix::fs::symlink(moved.join("img.png"), moved.join("ln")).unwrap();
        assert!(held.refusal(b"text", b"T").unwrap().ends_with(b"not a PNG: omabox writes over no file but an image (name a new path, or remove it first)"));
        assert!(
            held.refusal(b"ln", b"L")
                .unwrap()
                .starts_with(b"L is a link")
        );
        assert_eq!(held.refusal(b"img.png", b"I"), None);
        assert_eq!(held.refusal(b"empty", b"E"), None);
        assert_eq!(held.refusal(b"none", b"N"), None);
        assert!(
            held.create(b"ln").is_err(),
            "never through a link at the name"
        );
        let _ = std::fs::remove_dir_all(&t);
    }

    /// Finding 749: a recording's files (and a contact sheet) put at a caller's path through its
    /// folder held, never through a link at the name or NAME.part, never into a FIFO there, a link
    /// planted after the checks refused at the rename, a regular file replaced (its inode, a hard
    /// link's other name, left as it was), a folder swapped for a link not followed.
    #[test]
    fn out_file_writes_through_no_link() {
        use std::os::unix::fs::symlink;
        let t = std::env::temp_dir().join(format!("omabox-outfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let (home, host) = (t.join("home"), t.join("host"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&host).unwrap();
        let secret = host.join("bashrc");
        std::fs::write(&secret, "keep").unwrap();
        let p = |n: &str| shell::bytes(&home.join(n)).to_vec();
        let intact = || std::fs::read_to_string(&secret).unwrap() == "keep";
        // A link at the name, at NAME.part: refused, as named and in the folder.
        symlink(&secret, home.join("a.mp4")).unwrap();
        let e = OutFile::at(&p("a.mp4"), false).err().unwrap();
        assert!(e.ends_with(
            b" is a link: omabox writes through none (name the file itself, or a new path)"
        ));
        symlink(&secret, home.join("b.mp4.part")).unwrap();
        assert!(OutFile::at(&p("b.mp4"), false).is_err());
        assert!(
            OutFile::at(&p("b.png"), true).is_ok(),
            "another name is fine"
        );
        // A FIFO at NAME.part: refused, not opened (no hang).
        let fifo = std::ffi::CString::new(p("c.mp4.part")).unwrap();
        // SAFETY: a valid C string.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        assert!(OutFile::at(&p("c.mp4"), false).is_err());
        // Made, then a link planted at the name and at NAME.part before the write: the part made
        // new is refused (O_EXCL), the rename refused.
        let f = OutFile::at(&p("d.mp4"), false).unwrap();
        symlink(&secret, home.join("d.mp4.part")).unwrap();
        assert!(f.create_part().is_err());
        std::fs::remove_file(home.join("d.mp4.part")).unwrap();
        let mut part = f.create_part().unwrap();
        part.write_all(b"video").unwrap();
        symlink(&secret, home.join("d.mp4")).unwrap();
        assert!(f.commit().is_err());
        assert!(!home.join("d.mp4.part").exists(), "the part gone");
        assert!(intact());
        // A regular file at the name (a hard link to another file): replaced by the rename, the
        // other name's bytes as they were.
        let other = host.join("other");
        std::fs::write(&other, "other").unwrap();
        std::fs::hard_link(&other, home.join("e.mp4")).unwrap();
        let f = OutFile::at(&p("e.mp4"), false).unwrap();
        f.put(&mut b"video".as_slice()).unwrap();
        assert_eq!(std::fs::read(home.join("e.mp4")).unwrap(), b"video");
        assert_eq!(std::fs::read(&other).unwrap(), b"other");
        // A PNG's: a text file at the name refused, an image replaced.
        std::fs::write(home.join("s.png"), "text").unwrap();
        assert!(OutFile::at(&p("s.png"), true).is_err());
        std::fs::write(home.join("s.png"), PNG_MAGIC).unwrap();
        assert!(OutFile::at(&p("s.png"), true).is_ok());
        // The folder swapped for a link after `at`: the write lands in the folder held.
        let sub = home.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let f = OutFile::at(&p("sub/v.mp4"), false).unwrap();
        std::fs::rename(&sub, home.join("sub-moved")).unwrap();
        symlink(&host, &sub).unwrap();
        f.put(&mut b"video".as_slice()).unwrap();
        assert!(home.join("sub-moved/v.mp4").exists() && !host.join("v.mp4").exists());
        // ...and taken again by its resolved path (record stop's), refused, not followed.
        assert!(OutFile::resolved(&p("sub/v.mp4"), false).is_err());
        assert!(OutFile::resolved(&p("e.mp4"), false).is_ok());
        // An earlier take's file removed, a link at its name left (never what it leads to).
        symlink(&secret, home.join("old.vtt")).unwrap();
        OutFile::in_dir(shell::bytes(&home), b"old.vtt", false)
            .unwrap()
            .remove();
        assert!(intact());
        let _ = std::fs::remove_dir_all(&t);
    }

    /// Finding 755: a folder link a box planted in its HOME is refused on an output's way (never
    /// followed into a host folder, nothing made there), a link outside a box's folders followed as
    /// before, missing folders made through no link, and a box's folders known by their place.
    #[test]
    fn out_file_follows_no_box_folder_link() {
        use std::os::unix::fs::symlink;
        let t = std::env::temp_dir().join(format!("omabox-outlink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let (homes, host) = (t.join("homes"), t.join("host"));
        let home = homes.join("b/home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&host).unwrap();
        std::fs::write(host.join("take.mp4"), "keep").unwrap();
        let root = shell::bytes(&homes).to_vec();
        let guarded = move |p: &[u8]| under_box_part(p, &root, b"home");
        let p = |r: &str| shell::bytes(&t.join(r)).to_vec();
        // The box made `out` a link to a host folder: refused, the host file as it was.
        symlink(&host, home.join("out")).unwrap();
        let e = OutFile::at_in(&p("homes/b/home/out/take.mp4"), false, &guarded)
            .err()
            .unwrap();
        assert!(crate::exit::contains(&e, b"is a link in a box's folder"));
        assert!(OutFile::at_in(&p("homes/b/home/out/new/v.mp4"), false, &guarded).is_err());
        assert!(!host.join("new").exists(), "no host folder made through it");
        assert_eq!(std::fs::read(host.join("take.mp4")).unwrap(), b"keep");
        // ...and a link that leads into it from outside, to the same link: refused too.
        symlink(home.join("out"), t.join("via")).unwrap();
        assert!(OutFile::at_in(&p("via/take.mp4"), false, &guarded).is_err());
        // Outside a box's folders, a link is followed as before; missing folders made.
        symlink(&host, t.join("mine")).unwrap();
        let f = OutFile::at_in(&p("mine/a/b/v.mp4"), false, &guarded).unwrap();
        assert_eq!(f.path(), p("host/a/b/v.mp4"));
        f.put(&mut b"video".as_slice()).unwrap();
        assert_eq!(std::fs::read(host.join("a/b/v.mp4")).unwrap(), b"video");
        // In a box HOME, its own folders are fine; `..` taken in place.
        let f = OutFile::at_in(&p("homes/b/home/x/../y/v.mp4"), false, &guarded).unwrap();
        assert_eq!(f.path(), p("homes/b/home/y/v.mp4"));
        // Held to read: nothing made, a missing folder refused.
        assert!(hold_folder(&p("homes/b/home/none"), false, &guarded).is_err());
        assert!(!home.join("none").exists());
        // The places: HOMES/NAME/home and under it, not HOMES/NAME or HOMES.
        assert!(under_box_part(b"/h/b/home", b"/h", b"home"));
        assert!(under_box_part(b"/h/b/home/x", b"/h", b"home"));
        assert!(!under_box_part(b"/h/b", b"/h", b"home"));
        assert!(!under_box_part(b"/h", b"/h", b"home"));
        assert!(!under_box_part(b"/hx/b/home", b"/h", b"home"));
        assert!(under_box_part(
            b"/r/omabox/b/run/hypr",
            b"/r/omabox",
            b"run"
        ));
        let _ = std::fs::remove_dir_all(&t);
    }

    /// #338's review: a PNG named to magick takes no coder from its name.
    #[test]
    fn png_arg_names_the_coder() {
        assert_eq!(png_arg(b"msl:/x"), b"png:msl:/x");
        assert_eq!(png_arg(b"/a/b.png"), b"png:/a/b.png");
    }

    #[test]
    fn as_awk() {
        assert_eq!(ratio(1920, 960), b"2");
        assert_eq!(ratio(1920, 1280), b"1.5");
        assert_eq!(ratio(1000, 100), b"10");
        assert_eq!(ratio(1, 3), b"0.33");
        assert_eq!(ratio(1, 1000), b"0");
    }

    #[test]
    fn regions_cut() {
        assert_eq!(
            geom_clip([0, 0, 10, 10], 100, 100),
            Some(([0, 0, 10, 10], Vec::new()))
        );
        assert_eq!(
            geom_clip([-5, 95, 10, 10], 100, 100),
            Some((
                [0, 95, 5, 5],
                b"5 px past the left edge, 5 px past the bottom edge".to_vec()
            ))
        );
        assert_eq!(geom_clip([100, 0, 10, 10], 100, 100), None);
    }
}
