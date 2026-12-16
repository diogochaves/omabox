//! A bell on a box's logs (#545): what wakes a polled wait early. A wait asks the box again when a
//! log it watches changes (the events log tools/events writes a line to per Hyprland event, the
//! notifications log, a `run -d` job's log), and at the latest after its ceiling. The bell only wakes:
//! the answer still comes from a fresh probe, so a missed or early ring costs at most the ceiling. A
//! bell that watches nothing (no such file yet, inotify refused) sleeps the plain interval instead.
//!
//! Only change events are watched, on the host's path of each log (log_host_path: a RAM HOME's
//! through its holder's root), the last component not followed: nothing is read through the watch.

use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::time::Duration;

/// What rings it: a write, a close after writing, a truncation's size change, the file moved or
/// removed (a log begun anew by rename).
const MASK: u32 = libc::IN_MODIFY
    | libc::IN_CLOSE_WRITE
    | libc::IN_ATTRIB
    | libc::IN_MOVE_SELF
    | libc::IN_DELETE_SELF
    | libc::IN_DONT_FOLLOW;

pub struct Bell {
    fd: Option<OwnedFd>,
    paths: Vec<std::ffi::CString>,
}

impl Bell {
    /// A bell on the host paths PATHS (empty ones skipped); armed when at least one is watched.
    pub fn on(paths: &[Vec<u8>]) -> Bell {
        let paths: Vec<std::ffi::CString> = paths
            .iter()
            .filter(|p| !p.is_empty())
            .filter_map(|p| std::ffi::CString::new(p.clone()).ok())
            .collect();
        let mut b = Bell { fd: None, paths };
        if b.paths.is_empty() {
            return b;
        }
        // SAFETY: a new inotify fd, owned by the OwnedFd below at once.
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return b;
        }
        // SAFETY: fd is ours, just made, and not owned elsewhere.
        b.fd = Some(unsafe { OwnedFd::from_raw_fd(fd) });
        if !b.watch() {
            b.fd = None;
        }
        b
    }

    /// Whether it watches anything: a wait with an armed bell may ask less often.
    pub fn armed(&self) -> bool {
        self.fd.is_some()
    }

    /// (Re)adds a watch on each path (one already watched keeps its own); whether any is watched.
    fn watch(&self) -> bool {
        let Some(fd) = &self.fd else { return false };
        let mut any = false;
        for p in &self.paths {
            // SAFETY: an inotify fd of ours and a NUL-terminated path.
            if unsafe { libc::inotify_add_watch(fd.as_raw_fd(), p.as_ptr(), MASK) } >= 0 {
                any = true;
            }
        }
        any
    }

    /// Up to D, until a watched log changes: whether one did. Unarmed, D's plain sleep (false).
    pub fn wait(&mut self, d: Duration) -> bool {
        let Some(fd) = &self.fd else {
            crate::sig::sleep(d);
            return false;
        };
        if !crate::sig::readable_within(fd.as_fd(), d) {
            return false;
        }
        // Drained, so the next wait blocks again; a watch the kernel dropped (the file moved or
        // removed) is added again on the path, for the file there now.
        let mut buf = [0u8; 4096];
        let mut dropped = false;
        loop {
            // SAFETY: a read into buf of ours from a non-blocking inotify fd of ours.
            let n = unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
            let Ok(n) = usize::try_from(n) else { break };
            if n == 0 {
                break;
            }
            let head = std::mem::size_of::<libc::inotify_event>();
            let mut at = 0;
            while at + head <= n {
                // SAFETY: a whole inotify_event header inside the bytes read, read unaligned.
                let ev: libc::inotify_event =
                    unsafe { std::ptr::read_unaligned(buf[at..].as_ptr().cast()) };
                if ev.mask & libc::IN_IGNORED != 0 {
                    dropped = true;
                }
                at += head + ev.len as usize;
            }
        }
        if dropped {
            self.watch();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A folder of the test NAME's own (tests run at once in one process).
    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("omabox-bell-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn bytes(p: &std::path::Path) -> Vec<u8> {
        use std::os::unix::ffi::OsStrExt;
        p.as_os_str().as_bytes().to_vec()
    }

    /// #545: a line written rings it at once; quiet, it waits its whole ceiling.
    #[test]
    fn rings_on_a_write() {
        let d = dir("write");
        let f = d.join("events.log");
        std::fs::write(&f, "").unwrap();
        let mut b = Bell::on(&[bytes(&f)]);
        assert!(b.armed());
        let t = std::time::Instant::now();
        assert!(!b.wait(Duration::from_millis(60)));
        assert!(t.elapsed() >= Duration::from_millis(60));
        let mut w = std::fs::OpenOptions::new().append(true).open(&f).unwrap();
        w.write_all(b"0001.500 openwindow>>x\n").unwrap();
        let t = std::time::Instant::now();
        assert!(b.wait(Duration::from_secs(5)));
        assert!(t.elapsed() < Duration::from_secs(1));
        // (drained: quiet again)
        assert!(!b.wait(Duration::from_millis(30)));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A log begun anew by rename: the watch follows the path to the new file.
    #[test]
    fn follows_a_log_begun_anew() {
        let d = dir("anew");
        let f = d.join("a.log");
        std::fs::write(&f, "old\n").unwrap();
        let mut b = Bell::on(&[bytes(&f)]);
        let n = d.join("a.log.new");
        std::fs::write(&n, "").unwrap();
        std::fs::rename(&n, &f).unwrap();
        // (the old file's removal rings it, and its watch is added again on the new file)
        assert!(b.wait(Duration::from_secs(5)));
        while b.wait(Duration::from_millis(30)) {}
        std::fs::write(&f, "new\n").unwrap();
        assert!(b.wait(Duration::from_secs(5)));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// No file, nothing watched: unarmed, a plain sleep.
    #[test]
    fn unarmed_without_a_file() {
        let d = dir("none");
        let mut b = Bell::on(&[bytes(&d.join("none.log")), Vec::new()]);
        assert!(!b.armed());
        let t = std::time::Instant::now();
        assert!(!b.wait(Duration::from_millis(40)));
        assert!(t.elapsed() >= Duration::from_millis(40));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
