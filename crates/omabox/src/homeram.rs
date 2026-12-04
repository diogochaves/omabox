//! A box HOME in RAM (#520, finding 794): `up --home-ram SIZE`, opt-in only. A box's HOME is on disk
//! (finding 50); this one is a tmpfs of its own, capped at SIZE, so a run that writes a lot into HOME
//! wears no drive, and one that outgrows SIZE gets ENOSPC in the box, never more of the host's memory.
//!
//! A user cannot mount on the host, and a plain folder in /dev/shm has no cap of its own. So a small
//! holder process (`omabox _homeram DIR SIZE`, detached) makes a user and mount namespace of its own,
//! mounts the capped tmpfs over DIR (`/dev/shm/omabox-UID/NAME`, 0700) there, and waits; the box is
//! started inside that namespace (launch.sh's nsenter), so bwrap binds DIR/home as the box's HOME.
//! The host reaches it through the holder: DIR/home on the host is a link to
//! `/proc/HOLDER/root/DIR/home`, which the kernel follows into the holder's namespace, and the box
//! dir's `home` links to DIR/home as for a disk HOME. So `path --home`, a host script writing into it,
//! and the logs after a crash work while the holder lives: until `down` (or the sweep of a gone box)
//! kills it, which frees the memory, and removes DIR. A path resolved by name on the host (realpath)
//! cannot follow the holder's link: code that must resolve one checks it by its device instead.

use crate::cat;
use crate::shell;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::process::ExitCode;

/// The file in DIR (on the host) naming the box dir it was made for, as homeuse's record.
const RECORD: &str = "box-dir";
/// The file in DIR (on the host): the holder's pid and start time.
const HOLDER: &str = "holder";
/// The file in DIR (on the host): SIZE in bytes.
const SIZE: &str = "size";
/// Where a RAM HOME is made, then renamed to its name (`.new-PID-NAME`).
const MAKING: &str = ".new-";

/// /dev/shm/omabox-UID: every RAM HOME of this user, 0700.
pub fn root() -> Vec<u8> {
    format!("/dev/shm/omabox-{}", crate::procfs::uid()).into_bytes()
}

/// DIR of box NAME's RAM HOME.
pub fn dir(name: &[u8]) -> Vec<u8> {
    cat!(root(), "/", name)
}

/// The HOME's path on the host (DIR/home, the link into the holder's namespace).
pub fn home(name: &[u8]) -> Vec<u8> {
    cat!(dir(name), "/home")
}

/// parse_size V: bytes of `N`, `NK`, `NM`, `NG` or `NT` (binary units, as tmpfs takes them; `KiB`,
/// `MB`, any case, are the same), more than 0. None for anything else.
pub fn parse_size(v: &[u8]) -> Option<u64> {
    let s = std::str::from_utf8(v).ok()?.trim();
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    let (n, unit) = s.split_at(digits);
    let n: u64 = n.parse().ok()?;
    let shift = match unit.to_ascii_lowercase().as_str() {
        "" | "b" => 0,
        "k" | "kb" | "kib" => 10,
        "m" | "mb" | "mib" => 20,
        "g" | "gb" | "gib" => 30,
        "t" | "tb" | "tib" => 40,
        _ => return None,
    };
    n.checked_mul(1u64 << shift).filter(|&b| b > 0)
}

/// human BYTES: `512M`, `2G`, `1.5G` (binary units, one decimal past a whole one).
pub fn human(b: u64) -> String {
    let units = [(40, "T"), (30, "G"), (20, "M"), (10, "K")];
    for (sh, u) in units {
        let one = 1u64 << sh;
        if b >= one {
            let tenths = (u128::from(b) * 10 / u128::from(one)) as u64;
            return if tenths % 10 == 0 {
                format!("{}{u}", tenths / 10)
            } else {
                format!("{}.{}{u}", tenths / 10, tenths % 10)
            };
        }
    }
    format!("{b}B")
}

/// MemAvailable of /proc/meminfo (MEMINFO), in bytes: the RAM the kernel says can be taken without
/// swapping. None when it is not there.
pub fn mem_available_in(meminfo: &[u8]) -> Option<u64> {
    meminfo.split(|&c| c == b'\n').find_map(|l| {
        let r = l.strip_prefix(b"MemAvailable:")?;
        let t = std::str::from_utf8(r).ok()?.trim();
        let kb: u64 = t.strip_suffix("kB")?.trim().parse().ok()?;
        kb.checked_mul(1024)
    })
}

pub fn mem_available() -> Option<u64> {
    mem_available_in(&std::fs::read("/proc/meminfo").ok()?)
}

/// too_big SIZE: why up refuses SIZE (more than the RAM free now), or None.
pub fn too_big(size: u64) -> Option<Vec<u8>> {
    let Some(avail) = mem_available() else {
        return Some(
            b"up: --home-ram: could not read MemAvailable in /proc/meminfo, the RAM free now"
                .to_vec(),
        );
    };
    (size > avail).then(|| {
        cat!(
            "up: --home-ram ",
            human(size),
            " is more than the RAM free now (",
            human(avail),
            ", MemAvailable in /proc/meminfo): give a smaller SIZE, or leave --home-ram out for a HOME on disk"
        )
    })
}

/// record N: the box dir DIR of box N names, None when it has none.
fn record(n: &[u8]) -> Option<Vec<u8>> {
    let r = std::fs::read(shell::path(&cat!(dir(n), "/", RECORD))).ok()?;
    let r = shell::strip_nl(&r);
    (r.starts_with(b"/") && !r.contains(&b'\n')).then_some(r)
}

/// Whether box NAME has a RAM HOME (its DIR is there).
pub fn is_ram(name: &[u8]) -> bool {
    let p = shell::path(&dir(name));
    p.is_dir() && !p.is_symlink()
}

/// taken NAME D: why box NAME (box dir D) may not have DIR: it is another box's, whose box dir (in
/// another runtime dir) is there. None when it is this box's or no box's.
pub fn taken(name: &[u8], d: &[u8]) -> Option<Vec<u8>> {
    if !is_ram(name) {
        return None;
    }
    let r = record(name)?;
    (r != d && crate::homeuse::there(&r)).then(|| cat!("is a box's in ", r))
}

/// The holder of box NAME's RAM HOME, when it is still the process DIR's holder file names: its pid.
pub fn holder(name: &[u8]) -> Option<Vec<u8>> {
    let t = std::fs::read(shell::path(&cat!(dir(name), "/", HOLDER))).ok()?;
    let t = shell::strip_nl(&t);
    let mut w = t.split(|&c| c == b' ');
    let (pid, start) = (w.next()?.to_vec(), w.next()?.to_vec());
    if pid.is_empty() || !pid.iter().all(u8::is_ascii_digit) {
        return None;
    }
    (crate::procfs::proc_start(&pid).as_deref() == Some(start.as_slice())
        && is_holder(&pid, &dir(name)))
    .then_some(pid)
}

/// Whether PID runs `omabox _homeram DIR ...`.
fn is_holder(pid: &[u8], d: &[u8]) -> bool {
    let Ok(c) = std::fs::read(shell::path(&cat!("/proc/", pid, "/cmdline"))) else {
        return false;
    };
    let w: Vec<&[u8]> = c.split(|&b| b == 0).collect();
    w.len() >= 3 && w[1] == b"_homeram" && w[2] == d
}

/// make NAME D SIZE: box NAME's RAM HOME (for box dir D, capped at SIZE bytes), its holder started
/// and DIR/home linked to it. Err: why not.
pub fn make(name: &[u8], d: &[u8], size: u64) -> Result<(), Vec<u8>> {
    let root = root();
    let mut b = std::fs::DirBuilder::new();
    b.mode(0o700);
    if !shell::path(&root).is_dir() {
        b.create(shell::path(&root))
            .map_err(|e| cat!("could not make ", root, ": ", e.to_string()))?;
    }
    // (only the user may look in: a link to a box's HOME, its record and its holder)
    let m = std::fs::symlink_metadata(shell::path(&root))
        .map_err(|e| cat!("could not read ", root, ": ", e.to_string()))?;
    {
        use std::os::unix::fs::MetadataExt;
        if !m.is_dir() || m.uid() != crate::procfs::uid() {
            return Err(cat!(root, " is not a folder of yours"));
        }
    }
    let _ = std::fs::set_permissions(shell::path(&root), std::fs::Permissions::from_mode(0o700));
    let new = cat!(root, "/", MAKING, std::process::id().to_string(), "-", name);
    let dest = dir(name);
    let made = b.create(shell::path(&new)).is_ok()
        && std::fs::write(shell::path(&cat!(new, "/", RECORD)), cat!(d, "\n")).is_ok()
        && std::fs::write(shell::path(&cat!(new, "/", SIZE)), size.to_string()).is_ok()
        && std::fs::rename(shell::path(&new), shell::path(&dest)).is_ok();
    if !made {
        let _ = std::fs::remove_dir_all(shell::path(&new));
        return Err(cat!("could not make ", dest));
    }
    let pid = start_holder(&dest, size).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(shell::path(&dest));
    })?;
    let start = crate::procfs::proc_start(&pid).unwrap_or_default();
    let ok = std::fs::write(
        shell::path(&cat!(dest, "/", HOLDER)),
        cat!(pid, " ", start, "\n"),
    )
    .is_ok()
        && std::os::unix::fs::symlink(
            shell::path(&cat!("/proc/", pid, "/root", dest, "/home")),
            shell::path(&cat!(dest, "/home")),
        )
        .is_ok();
    if !ok {
        remove(name);
        return Err(cat!("could not record the holder of ", dest));
    }
    Ok(())
}

/// The holder for DIR started (`setsid -f omabox _homeram DIR SIZE`): its pid once its tmpfs is
/// mounted, which it says on its stdout (the line ends when it fails).
fn start_holder(d: &[u8], size: u64) -> Result<Vec<u8>, Vec<u8>> {
    use std::io::Read;
    let mut c = crate::sig::command("setsid");
    c.arg("-f")
        .arg(crate::root().join("bin/omabox"))
        .arg("_homeram")
        .arg(shell::path(d))
        .arg(size.to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut ch = c
        .spawn()
        .map_err(|e| cat!("could not start its holder: ", e.to_string()))?;
    let (mut out, mut err) = (Vec::new(), Vec::new());
    if let Some(mut s) = ch.stdout.take() {
        let _ = s.read_to_end(&mut out);
    }
    if let Some(mut s) = ch.stderr.take() {
        let _ = s.read_to_end(&mut err);
    }
    let _ = ch.wait();
    let pid = shell::strip_nl(&out);
    if let Some(p) = pid.strip_prefix(b"ok ")
        && !p.is_empty()
        && p.iter().all(u8::is_ascii_digit)
    {
        return Ok(p.to_vec());
    }
    let why = shell::strip_nl(&err);
    Err(cat!(
        "its holder could not mount a tmpfs for it",
        if why.is_empty() { "" } else { ": " },
        why
    ))
}

/// remove NAME: box NAME's RAM HOME gone: its holder killed (the memory freed once no box has the
/// mount), DIR removed, and the root too when it is left empty.
pub fn remove(name: &[u8]) {
    let d = dir(name);
    // (S6: held by a pidfd opened while it is still the holder DIR records, its start time and
    // command line; a pid reused meanwhile gets nothing)
    if let Some(pid) = holder(name)
        && let Some(fd) = crate::pidfd::Pidfd::pin(&pid, || holder(name).as_deref() == Some(&pid))
        && fd.signal(libc::SIGKILL)
    {
        // (waited for, up to 2 s: its tmpfs is gone when remove returns, once no box has it)
        for _ in 0..200 {
            if !fd.alive() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    if shell::path(&d).is_dir() {
        crate::ready::rm_tree(&cat!("box '", name, "''s RAM HOME"), &[d]);
    }
    let _ = std::fs::remove_dir(shell::path(&root()));
}

/// rm_if_free NAME D: box NAME's RAM HOME removed when it is box dir D's or no box's (its record
/// names a box dir that is not there): never another runtime dir's box's.
pub fn rm_if_free(name: &[u8], d: &[u8]) {
    if !is_ram(name) {
        return;
    }
    if taken(name, d).is_none() {
        remove(name);
    }
}

/// sweep: RAM HOMEs whose box is gone (the box dir their record names is not there), and ones left
/// half made by a process that is gone. A reboot empties /dev/shm itself.
pub fn sweep() {
    let root = root();
    let Ok(rd) = std::fs::read_dir(shell::path(&root)) else {
        return;
    };
    for e in rd.flatten() {
        let n = e.file_name().as_bytes().to_vec();
        if let Some(rest) = n.strip_prefix(MAKING.as_bytes()) {
            let pid = rest.split(|&c| c == b'-').next().unwrap_or_default();
            if !pid.is_empty()
                && pid.iter().all(u8::is_ascii_digit)
                && !shell::path(&cat!("/proc/", pid)).exists()
            {
                let _ = crate::exit::muted(|| {
                    crate::ready::rm_tree(
                        &cat!("a RAM HOME left half made (", n, ")"),
                        &[cat!(root, "/", n)],
                    )
                });
            }
            continue;
        }
        if n.starts_with(b".") || !is_ram(&n) {
            continue;
        }
        match record(&n) {
            Some(r) if crate::homeuse::there(&r) => continue,
            // (no record: being made by an older step? DIR is renamed into place with it: never)
            _ => {}
        }
        sweep_one(&n);
    }
    let _ = std::fs::remove_dir(shell::path(&root));
}

/// sweep_one NAME: removed under the name's lock where its box would be made (as homes' sweep_one),
/// its record looked at again under it; a lock held (an up or down of the name) leaves it alone.
fn sweep_one(n: &[u8]) {
    let rec = record(n);
    let made_in = rec.clone().unwrap_or_default();
    let (at, base) = match made_in.iter().rposition(|&c| c == b'/') {
        Some(i) => (&made_in[..i], &made_in[i + 1..]),
        None => (&b""[..], &made_in[..]),
    };
    let lk = cat!(at, "/.lock-", base);
    let lock = if !at.is_empty() && shell::path(at).is_dir() {
        match crate::boxes::lock_file(&shell::path(&lk), std::time::Duration::ZERO) {
            Some(l) => Some(l),
            None => return,
        }
    } else {
        None
    };
    if record(n) == rec && rec.as_ref().is_none_or(|r| !crate::homeuse::there(r)) {
        remove(n);
    }
    if lock.is_some() && !crate::homeuse::there(&made_in) {
        let _ = std::fs::remove_file(shell::path(&lk));
    }
    drop(lock);
}

/// usage NAME D: (SIZE, bytes used) of the RAM HOME of box NAME (box dir D: never another runtime
/// dir's box of that name); used None when its tmpfs cannot be reached (the holder gone).
pub fn usage(name: &[u8], d: &[u8]) -> Option<(u64, Option<u64>)> {
    if !is_ram(name) || record(name).as_deref() != Some(d) {
        return None;
    }
    let size: u64 = std::fs::read_to_string(shell::path(&cat!(dir(name), "/", SIZE)))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let used = holder(name).and_then(|_| {
        let p = std::ffi::CString::new(home(name)).ok()?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: a NUL-ended path and a statvfs of ours.
        (unsafe { libc::statvfs(p.as_ptr(), &mut st) } == 0)
            .then(|| (st.f_blocks - st.f_bfree) * st.f_frsize)
    });
    Some((size, used))
}

/// on_ram_home P Q: whether P (a path on the host into a RAM HOME, through its link) is a file on
/// the same file system as Q (the HOME): what a realpath check cannot tell (it cannot follow the
/// holder's link), checked by the device instead.
pub fn same_fs(p: &[u8], q: &[u8]) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (
        std::fs::metadata(shell::path(p)),
        std::fs::metadata(shell::path(q)),
    ) {
        (Ok(a), Ok(b)) => a.dev() == b.dev(),
        _ => false,
    }
}

/// `omabox _homeram DIR SIZE`: the holder. A user and mount namespace of its own (the user's own
/// uid and gid mapped), a tmpfs of SIZE bytes, 0700, nosuid and nodev, over DIR in it, DIR/home made,
/// `ok PID` said on stdout; then it waits until it is killed. Run before any thread is started.
pub fn holder_main(args: &[OsString]) -> ExitCode {
    let fail = |why: &str| {
        eprintln!("{why}");
        ExitCode::from(1)
    };
    let (Some(d), Some(size)) = (args.first(), args.get(1)) else {
        return fail("usage: omabox _homeram DIR SIZE");
    };
    let d = d.as_bytes().to_vec();
    let Some(size) = parse_size(size.as_bytes()) else {
        return fail("_homeram: SIZE is a number of bytes");
    };
    if !d.starts_with(b"/") || !shell::path(&d).is_dir() {
        return fail("_homeram: DIR is a folder's absolute path");
    }
    // SAFETY: plain calls with values of ours, in a process with one thread.
    let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
    if unsafe { libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNS) } != 0 {
        return fail(&format!(
            "_homeram: unshare: {}",
            std::io::Error::last_os_error()
        ));
    }
    let maps = std::fs::write("/proc/self/setgroups", "deny").is_ok()
        && std::fs::write("/proc/self/uid_map", format!("{uid} {uid} 1\n")).is_ok()
        && std::fs::write("/proc/self/gid_map", format!("{gid} {gid} 1\n")).is_ok();
    if !maps {
        return fail("_homeram: could not map the user into its namespace");
    }
    let (Ok(src), Ok(at), Ok(fs), Ok(opts)) = (
        std::ffi::CString::new("omabox-home"),
        std::ffi::CString::new(d.clone()),
        std::ffi::CString::new("tmpfs"),
        std::ffi::CString::new(format!("size={size},mode=0700")),
    ) else {
        return fail("_homeram: a NUL in DIR");
    };
    // SAFETY: NUL-ended strings of ours.
    let r = unsafe {
        libc::mount(
            src.as_ptr(),
            at.as_ptr(),
            fs.as_ptr(),
            libc::MS_NOSUID | libc::MS_NODEV,
            opts.as_ptr().cast(),
        )
    };
    if r != 0 {
        return fail(&format!(
            "_homeram: mount: {}",
            std::io::Error::last_os_error()
        ));
    }
    let mut b = std::fs::DirBuilder::new();
    b.mode(0o700);
    if let Err(e) = b.create(shell::path(&cat!(d, "/home"))) {
        return fail(&format!("_homeram: mkdir home: {e}"));
    }
    let _ = std::env::set_current_dir("/");
    println!("ok {}", std::process::id());
    // (stdout and stderr closed: the up that reads them is not kept waiting)
    if let Ok(null) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/null")
    {
        use std::os::fd::AsRawFd;
        // SAFETY: dup2 onto the standard fds from a descriptor we own.
        unsafe {
            libc::dup2(null.as_raw_fd(), 1);
            libc::dup2(null.as_raw_fd(), 2);
        }
    }
    loop {
        // SAFETY: pause takes nothing.
        unsafe {
            libc::pause();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(parse_size(b"512M"), Some(512 << 20));
        assert_eq!(parse_size(b"2G"), Some(2 << 30));
        assert_eq!(parse_size(b"2gib"), Some(2 << 30));
        assert_eq!(parse_size(b"4096"), Some(4096));
        assert_eq!(parse_size(b"1T"), Some(1 << 40));
        for bad in [
            "",
            "0",
            "0G",
            "G",
            "1.5G",
            "-1G",
            "2X",
            "1G1",
            "99999999999999999999T",
        ] {
            assert_eq!(parse_size(bad.as_bytes()), None, "{bad}");
        }
        assert_eq!(human(2 << 30), "2G");
        assert_eq!(human(1536 << 20), "1.5G");
        assert_eq!(human(100), "100B");
    }

    #[test]
    fn mem_available_from_meminfo() {
        let m = b"MemTotal:       65000000 kB\nMemFree:         4331680 kB\nMemAvailable:   32734860 kB\n";
        assert_eq!(mem_available_in(m), Some(32_734_860 * 1024));
        assert_eq!(mem_available_in(b"MemFree: 1 kB\n"), None);
    }
}
