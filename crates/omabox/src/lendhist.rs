//! A lend's clipboard history (#591, finding 925): a box with Omarchy's shell keeps what is copied in
//! it in `~/.local/state/omarchy/clipboard-history.json` (its images in `clipboard-images/` beside
//! it), and its shell holds the list in memory, the file's only writer: no IPC, and it rewrites the
//! whole file at every copy, so a file trimmed under it is written over at the next one. So: when the
//! lend starts, a copy of the file goes into the box dir (the box cannot see it); on the return, a
//! history that has an entry the copy had not (by the plugin's own key, ClipboardHistory.js entryKey)
//! is trimmed to the copy's entries, the box's shell stopped first and started again after (its
//! watcher captures the selection at its start, so the selection is cleared again before), and every
//! image no kept entry names is deleted. A history that only lost or reordered entries is left as it
//! is, the shell too (most lends).
//!
//! The HOME is the box's to write: the folders are opened from the HOME's fd with no link followed
//! (boxes::box_home_dir), the file and the images by name in them, O_NOFOLLOW; a link at the file or
//! at the images folder is refused, never followed, and the call that takes the box back fails
//! closed. Unreadable or unparseable now (or at the start): fail closed too, everything not known to
//! be from before the lend dropped.

use crate::cat;
use crate::exit::Ctx;
use serde_json::Value;
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;

/// The history's folder under the box's HOME, and its file and images folder in it.
const DIR: &str = ".local/state/omarchy";
const FILE: &str = "clipboard-history.json";
const IMAGES: &str = "clipboard-images";
/// The temporary file the trimmed history is written to, then renamed over FILE.
const TMP: &str = ".clipboard-history.json.omabox";

/// In the box dir: the history's copy at the lend's start, and the mark of a shell this return
/// stopped and has not started again yet (a failed return's next try starts it).
pub const COPY: &str = "lend-history";
const STOPPED: &str = "lend-shell-stopped";

/// The most of a history read (the plugin keeps 500 entries; a bigger file is unread: fail closed).
const CAP: u64 = 32 << 20;

/// A history as read: none there, its bytes, or there and not readable (a link, too big, no file).
#[derive(Debug, PartialEq, Eq)]
pub enum Hist {
    Absent,
    Bytes(Vec<u8>),
    Unread,
}

/// The plugin's entryKey of one entry (normalizeEntry's types): None for one it drops.
fn key(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        return (!s.trim().is_empty()).then(|| format!("text:{s}"));
    }
    let o = v.as_object()?;
    let ty = o
        .get("type")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .or_else(|| o.get("kind").and_then(Value::as_str))?;
    match ty {
        "text" => {
            let t = o.get("text")?.as_str()?;
            (!t.trim().is_empty()).then(|| format!("text:{t}"))
        }
        "image" => {
            let p = o.get("path")?.as_str()?;
            (!p.is_empty()).then(|| format!("image:{p}"))
        }
        _ => None,
    }
}

/// The entries of a history file: None unless it is a JSON array.
fn entries(b: &[u8]) -> Option<Vec<Value>> {
    match serde_json::from_slice::<Value>(b).ok()? {
        Value::Array(a) => Some(a),
        _ => None,
    }
}

/// The file name in the images folder that an image entry names (`.../clipboard-images/NAME`).
fn image_name(v: &Value) -> Option<String> {
    let p = v.get("path")?.as_str()?;
    let (dir, name) = p.rsplit_once('/')?;
    (dir.ends_with("/clipboard-images") && !name.is_empty() && !name.starts_with('.'))
        .then(|| name.to_string())
}

/// What the return does with the history SNAP was at the start and NOW is: None, nothing (none
/// there now, the same bytes, or no entry the start's had not); else the entries to keep, NOW's
/// whose key the start's had (unparseable now: the start's own; the start's unknown: none).
pub fn plan(snap: &Hist, now: &Hist) -> Option<Vec<Value>> {
    let before = match snap {
        Hist::Bytes(b) => entries(b),
        _ => None,
    };
    let before = before.unwrap_or_default();
    let keys: HashSet<String> = before.iter().filter_map(key).collect();
    match now {
        Hist::Absent => None,
        Hist::Bytes(b) if matches!(snap, Hist::Bytes(s) if s == b) => None,
        Hist::Bytes(b) => match entries(b) {
            Some(e) => {
                if e.iter().all(|v| key(v).is_none_or(|k| keys.contains(&k))) {
                    return None;
                }
                Some(
                    e.into_iter()
                        .filter(|v| key(v).is_some_and(|k| keys.contains(&k)))
                        .collect(),
                )
            }
            None => Some(before),
        },
        Hist::Unread => Some(before),
    }
}

/// The history file as the plugin writes it (JSON.stringify(list, null, 2) and a newline).
fn render(keep: &[Value]) -> Vec<u8> {
    let mut v = serde_json::to_vec_pretty(&Value::Array(keep.to_vec())).unwrap_or_default();
    v.push(b'\n');
    v
}

fn cstr(name: &str) -> std::ffi::CString {
    std::ffi::CString::new(name).unwrap_or_default()
}

/// NAME in folder DIR opened by its fd: openat with FLAGS (O_NOFOLLOW always, O_CLOEXEC) and MODE.
fn open_at(
    dir: &File,
    name: &str,
    flags: libc::c_int,
    mode: libc::mode_t,
) -> std::io::Result<File> {
    let c = cstr(name);
    // SAFETY: openat on an fd of ours and a NUL-terminated name; a new fd of ours, or -1.
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            c.as_ptr(),
            flags | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            libc::c_uint::from(mode),
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: just opened, ours alone.
    Ok(File::from(unsafe { OwnedFd::from_raw_fd(fd) }))
}

fn why(what: &str, e: &std::io::Error) -> Vec<u8> {
    match e.raw_os_error() {
        Some(libc::ELOOP) => return cat!(what, " is a link (not followed)"),
        // (O_DIRECTORY|O_NOFOLLOW on a link)
        Some(libc::ENOTDIR) => return cat!(what, " is a link or no folder (not followed)"),
        _ => {}
    }
    cat!(what, ": ", e.to_string())
}

/// The history in folder DIR now: none, its bytes, or unread (too big); Err for a link or anything
/// but a regular file there (refused).
pub fn read_in(dir: &File) -> Result<Hist, Vec<u8>> {
    let f = match open_at(
        dir,
        FILE,
        libc::O_RDONLY | libc::O_NONBLOCK | libc::O_NOCTTY,
        0,
    ) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Hist::Absent),
        Err(e) => return Err(why("its clipboard history", &e)),
    };
    if !f.metadata().is_ok_and(|m| m.is_file()) {
        return Err(b"its clipboard history is not a file".to_vec());
    }
    let mut v = Vec::new();
    if f.take(CAP + 1).read_to_end(&mut v).is_err() || v.len() as u64 > CAP {
        return Ok(Hist::Unread);
    }
    Ok(Hist::Bytes(v))
}

/// The history's folder in box dir D's HOME: Ok(None) when it is not there.
fn open_dir(d: &[u8]) -> Result<Option<File>, Vec<u8>> {
    match crate::boxes::box_home_dir(d, DIR) {
        Ok(f) => Ok(Some(f)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(why(&format!("its HOME's {DIR}"), &e)),
    }
}

/// At the lend's start (lend::begin): the history copied into the box dir, and what the record says
/// of it: "none" (no history), "kept" (copied), "unread" (there, not readable, or not copied).
pub fn snapshot(d: &[u8]) -> &'static str {
    let now = match open_dir(d) {
        Ok(None) => Hist::Absent,
        Ok(Some(dir)) => read_in(&dir).unwrap_or(Hist::Unread),
        Err(_) => Hist::Unread,
    };
    if !crate::homeram::held() {
        return "unread";
    }
    match now {
        Hist::Absent => "none",
        Hist::Unread => "unread",
        Hist::Bytes(b) => {
            let w = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(crate::boxes::at(d, COPY))
                .and_then(|mut f| f.write_all(&b));
            if w.is_ok() { "kept" } else { "unread" }
        }
    }
}

/// The history at the start, as the record (lent.history) and the copy say.
fn snap_of(d: &[u8], rec: &str) -> Hist {
    match rec {
        "none" => Hist::Absent,
        "kept" => crate::boxes::open_box_file(&crate::boxes::at(d, COPY))
            .and_then(|f| {
                let mut v = Vec::new();
                f.take(CAP + 1).read_to_end(&mut v).ok()?;
                (v.len() as u64 <= CAP).then_some(v)
            })
            .map_or(Hist::Unread, Hist::Bytes),
        _ => Hist::Unread,
    }
}

/// In folder DIR: the history rewritten to KEEP (a new 0600 file renamed over it, never written
/// through a link), then every file of the images folder no kept entry names deleted (under the
/// plugin's .lock when it can be had in 2 s). Err, why, on the first failure; a link at the images
/// folder is refused.
pub fn trim_in(dir: &File, keep: &[Value]) -> Result<(), Vec<u8>> {
    let images = match open_at(dir, IMAGES, libc::O_RDONLY | libc::O_DIRECTORY, 0) {
        Ok(f) => Some(f),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(why("its clipboard images folder", &e)),
    };
    let c_tmp = cstr(TMP);
    let mut tmp = match open_at(
        dir,
        TMP,
        libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
        0o600,
    ) {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            // SAFETY: unlinkat on an fd of ours and a NUL-terminated name (a link is unlinked itself).
            unsafe { libc::unlinkat(dir.as_raw_fd(), c_tmp.as_ptr(), 0) };
            open_at(
                dir,
                TMP,
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
                0o600,
            )
        }
        r => r,
    }
    .map_err(|e| why("a new clipboard history", &e))?;
    // SAFETY: fchmod on an fd of ours (the umask may have taken bits; 0600 whatever it is).
    unsafe { libc::fchmod(tmp.as_raw_fd(), 0o600) };
    let c_file = cstr(FILE);
    let wrote = tmp.write_all(&render(keep)).and_then(|()| tmp.sync_all());
    // SAFETY: renameat within the folder of ours, NUL-terminated names; a link at FILE is replaced.
    if wrote.is_err()
        || unsafe {
            libc::renameat(
                dir.as_raw_fd(),
                c_tmp.as_ptr(),
                dir.as_raw_fd(),
                c_file.as_ptr(),
            )
        } != 0
    {
        let e = wrote.err().unwrap_or_else(std::io::Error::last_os_error);
        // SAFETY: as above.
        unsafe { libc::unlinkat(dir.as_raw_fd(), c_tmp.as_ptr(), 0) };
        return Err(why("its clipboard history could not be rewritten", &e));
    }
    let Some(images) = images else {
        return Ok(());
    };
    let kept: HashSet<String> = keep.iter().filter_map(image_name).collect();
    let lock = open_at(&images, ".lock", libc::O_RDWR | libc::O_CREAT, 0o600).ok();
    if let Some(l) = &lock {
        let deadline = crate::settle::mono_ms().saturating_add(2000);
        // SAFETY: flock on a descriptor of ours.
        while unsafe { libc::flock(l.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0
            && crate::settle::mono_ms() < deadline
        {
            crate::sig::sleep(std::time::Duration::from_millis(50));
        }
    }
    let list = std::fs::read_dir(format!("/proc/self/fd/{}", images.as_raw_fd()))
        .map_err(|e| why("its clipboard images folder", &e))?;
    for ent in list {
        let ent = ent.map_err(|e| why("its clipboard images folder", &e))?;
        let Some(name) = ent.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name.starts_with('.') || kept.contains(&name) {
            continue;
        }
        let c = cstr(&name);
        // SAFETY: fstatat into a zeroed stat of ours, the link itself (not followed).
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe {
            libc::fstatat(
                images.as_raw_fd(),
                c.as_ptr(),
                &mut st,
                libc::AT_SYMLINK_NOFOLLOW,
            )
        } != 0
            || st.st_mode & libc::S_IFMT == libc::S_IFDIR
        {
            continue;
        }
        // SAFETY: unlinkat on an fd of ours: the name itself goes, a link never followed.
        if unsafe { libc::unlinkat(images.as_raw_fd(), c.as_ptr(), 0) } != 0 {
            return Err(why(
                "an image of its clipboard history could not be deleted",
                &std::io::Error::last_os_error(),
            ));
        }
    }
    Ok(())
}

/// The return's part for the history (lend::take_back, after the selection is cleared): nothing
/// when it gained no entry during the lend; else the box's shell stopped (if one runs), the selection
/// cleared again (CLEAR), the history trimmed, and the shell started again. Ok(true) when it was;
/// Err, why, on the first failure (the caller fails closed; its next try goes on from there: a shell
/// this one stopped is started again then).
pub fn on_return(
    ctx: &Ctx,
    rec: &str,
    clear: &dyn Fn() -> Result<(), Vec<u8>>,
) -> Result<bool, Vec<u8>> {
    let d = &ctx.d;
    let stopped = crate::boxes::at(d, STOPPED);
    let dir = open_dir(d)?;
    let now = match &dir {
        Some(f) => read_in(f)?,
        None => Hist::Absent,
    };
    let keep = plan(&snap_of(d, rec), &now);
    let mut restart = stopped.exists();
    if let (Some(keep), Some(dir)) = (keep, &dir) {
        if crate::shellnote::shell_live_pid(ctx).is_some() {
            std::fs::write(&stopped, b"")
                .map_err(|e| why("the box dir's lend-shell-stopped", &e))?;
            crate::cmd::restart_shell::stop(ctx)
                .map_err(|w| cat!("its shell could not be stopped: ", w))?;
            restart = true;
        }
        clear()?;
        trim_in(dir, &keep)?;
    }
    if !crate::homeram::held() {
        return Err(b"its RAM HOME's holder went".to_vec());
    }
    if restart {
        let mut c = ctx.clone();
        crate::cmd::restart_shell::start(&mut c)
            .map_err(|_| b"its shell did not start again".to_vec())?;
        let _ = std::fs::remove_file(&stopped);
    }
    Ok(restart)
}

/// The lend's files in box dir D gone (taken back, or abandoned).
pub fn forget(d: &[u8]) {
    let _ = std::fs::remove_file(crate::boxes::at(d, COPY));
    let _ = std::fs::remove_file(crate::boxes::at(d, STOPPED));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("omabox-lendhist-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("clipboard-images")).unwrap();
        d
    }

    fn bytes(v: &Value) -> Hist {
        Hist::Bytes(serde_json::to_vec_pretty(v).unwrap())
    }

    // t_unit_lend (#591): what the return keeps: nothing to do when no entry came during the lend
    // (none there, the same bytes, entries gone or reordered); else the start's entries, by the
    // plugin's key; unparseable now or unknown at the start: fail closed.
    #[test]
    fn plans() {
        let a = json!({"type": "text", "text": "before"});
        let img = json!({"type": "image", "path": "/home/u/.local/state/omarchy/clipboard-images/aa.png", "mime": "image/png", "inode": "7"});
        let secret = json!({"type": "text", "text": "hunter2"});
        let shot = json!({"type": "image", "path": "/home/u/.local/state/omarchy/clipboard-images/bb.png"});
        let start = bytes(&json!([a, img]));
        assert_eq!(plan(&start, &Hist::Absent), None, "none now: nothing");
        assert_eq!(plan(&start, &bytes(&json!([a, img]))), None, "unchanged");
        assert_eq!(
            plan(&start, &bytes(&json!([img, a]))),
            None,
            "reordered: nothing new"
        );
        assert_eq!(
            plan(&start, &bytes(&json!([a]))),
            None,
            "an entry removed: nothing new"
        );
        assert_eq!(
            plan(&start, &bytes(&json!([secret, shot, img, a]))),
            Some(vec![img.clone(), a.clone()]),
            "two new: only the start's kept, in today's order"
        );
        assert_eq!(
            plan(&Hist::Absent, &bytes(&json!([secret]))),
            Some(vec![]),
            "no history at the start: none kept"
        );
        assert_eq!(
            plan(&start, &bytes(&json!(["hunter2", a]))),
            Some(vec![a.clone()]),
            "a bare string is a text entry"
        );
        assert_eq!(
            plan(
                &start,
                &Hist::Bytes(b"[{\"type\":\"text\",\"text\":\"hunt".to_vec())
            ),
            Some(vec![a.clone(), img.clone()]),
            "unparseable now: the start's entries"
        );
        assert_eq!(
            plan(&start, &Hist::Unread),
            Some(vec![a.clone(), img.clone()]),
            "unread now: the start's entries"
        );
        assert_eq!(
            plan(&Hist::Unread, &bytes(&json!([a]))),
            Some(vec![]),
            "the start unknown: nothing kept"
        );
        assert_eq!(
            plan(&Hist::Bytes(b"{}".to_vec()), &bytes(&json!([a]))),
            Some(vec![]),
            "the start unparseable: nothing kept"
        );
    }

    // t_unit_lend (#591): the trim itself: the history rewritten (0600) to the kept entries, the
    // images only removed entries named deleted, a link in the images folder unlinked, not followed.
    #[test]
    fn trims() {
        let d = dir("trim");
        let im = d.join("clipboard-images");
        let outside = d.join("outside");
        std::fs::write(&outside, b"host").unwrap();
        std::fs::write(im.join("aa.png"), b"a").unwrap();
        std::fs::write(im.join("bb.png"), b"secret").unwrap();
        std::fs::write(im.join(".lock"), b"").unwrap();
        std::os::unix::fs::symlink(&outside, im.join("cc.png")).unwrap();
        let a = json!({"type": "text", "text": "before"});
        let img = json!({"type": "image", "path": "/home/u/.local/state/omarchy/clipboard-images/aa.png"});
        let now = json!([{"type": "text", "text": "hunter2"},
            {"type": "image", "path": "/home/u/.local/state/omarchy/clipboard-images/bb.png"}, img, a]);
        std::fs::write(d.join(FILE), serde_json::to_vec(&now).unwrap()).unwrap();
        let f = File::open(&d).unwrap();
        let keep = plan(&bytes(&json!([a, img])), &read_in(&f).unwrap()).unwrap();
        trim_in(&f, &keep).unwrap();
        let got: Value = serde_json::from_slice(&std::fs::read(d.join(FILE)).unwrap()).unwrap();
        assert_eq!(got, json!([img, a]), "only the start's entries");
        let text = std::fs::read_to_string(d.join(FILE)).unwrap();
        assert!(
            text.ends_with("]\n") && text.contains("\n  {"),
            "as the plugin writes it: {text}"
        );
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(d.join(FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert!(im.join("aa.png").exists(), "a kept entry's image stays");
        assert!(!im.join("bb.png").exists(), "a removed entry's image goes");
        assert!(im.join(".lock").exists(), "the plugin's own files stay");
        assert!(
            std::fs::symlink_metadata(im.join("cc.png")).is_err(),
            "a link there is unlinked..."
        );
        assert_eq!(
            std::fs::read(&outside).unwrap(),
            b"host",
            "...never followed"
        );
        assert!(!d.join(TMP).exists(), "no temporary file left");
        let _ = std::fs::remove_dir_all(&d);
    }

    // t_unit_lend (#591): the box writes its HOME: a link at the history file or at the images
    // folder is refused (the return fails closed), a FIFO there too, and nothing is written through
    // either.
    #[test]
    fn links_refused() {
        let d = dir("links");
        let outside = d.join("outside.json");
        std::fs::write(&outside, b"[\"host\"]").unwrap();
        std::os::unix::fs::symlink(&outside, d.join(FILE)).unwrap();
        let f = File::open(&d).unwrap();
        let e = read_in(&f).unwrap_err();
        assert!(
            String::from_utf8_lossy(&e).contains("is a link"),
            "{}",
            String::from_utf8_lossy(&e)
        );
        std::fs::remove_file(d.join(FILE)).unwrap();
        assert_eq!(read_in(&f).unwrap(), Hist::Absent, "none there");
        let c = cstr(d.join(FILE).to_str().unwrap());
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        assert!(read_in(&f).is_err(), "a FIFO: refused, not waited on");
        std::fs::remove_file(d.join(FILE)).unwrap();
        let out_dir = d.join("elsewhere");
        std::fs::create_dir(&out_dir).unwrap();
        std::fs::write(out_dir.join("x.png"), b"host").unwrap();
        std::fs::remove_dir_all(d.join(IMAGES)).unwrap();
        std::os::unix::fs::symlink(&out_dir, d.join(IMAGES)).unwrap();
        let e = trim_in(&f, &[]).unwrap_err();
        assert!(
            String::from_utf8_lossy(&e).contains("images folder is a link"),
            "{}",
            String::from_utf8_lossy(&e)
        );
        assert!(out_dir.join("x.png").exists(), "nothing deleted through it");
        assert!(!d.join(FILE).exists(), "nor the history written");
        assert_eq!(std::fs::read(&outside).unwrap(), b"[\"host\"]");
        let _ = std::fs::remove_dir_all(&d);
    }
}
