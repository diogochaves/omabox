//! `omabox ask` (#598, finding 931, SECURITY.md S13): one notification on the person's real desktop,
//! named after a box, whose one button lends them that box (`peek --take`, #591). The notification is
//! the only thing that reaches the desktop: nothing opens, takes focus or is raised until the person
//! presses the button, which runs `omabox peek --take --focus` on the box, what the person could run
//! themselves, with every check that has.
//!
//! What the agent controls is the message, and it is data: shown as the notification's body only,
//! control characters and newlines made spaces, cut to BODY_CAP bytes, escaped where the server reads
//! markup, and followed by omabox's own line saying what the button does. The summary, app name,
//! icon (none), urgency (normal), the one action and its label are omabox's, fixed. One ask a box: a
//! second replaces the first (its id as `replaces_id`, its waiter ended), never a second
//! notification.
//!
//! The bus is the session's at `/run/user/UID/bus`, by the uid, never a variable the caller sets. The
//! one seam: inside a box, where that path is the box's own bus (no person there), `ask` is refused
//! unless OMABOX_ASK_STAND_IN=1 says the box stands in for the host (the suite's, finding 26); that
//! lifts the refusal and nothing else, and reaches no desktop but that box's.
//!
//! Who listens: the process that sent Notify, on its connection (a server may send its signals to
//! that sender alone): `ask --wait` itself, or else a waiter of omabox's own (`_ask-wait`, started
//! with `setsid -f`), recorded in the box dir (`ask`: ID PID START) and ended by `down`. It ends at
//! the button (the lend started), the notification closed or dismissed, the server gone, the box
//! gone, a signal, or its timeout, when it closes the notification, so no button is left to open
//! the box later. Only a signal from the server's own unique name counts.

use crate::cat;
use crate::dbus::{self, Arg, Conn, Msg, Val};
use crate::shell;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

pub const SERVER: &str = "org.freedesktop.Notifications";
pub const SERVER_PATH: &str = "/org/freedesktop/Notifications";
/// The one action's key and its label, fixed.
pub const ACTION: &str = "open";
pub const LABEL: &str = "Open the box";
/// omabox's line after the agent's text: what the button does.
pub const LINE: &str = "The button lends you this box until you give it back.";
/// The agent's text, at most (bytes, cut at a character, said with an ellipsis).
pub const BODY_CAP: usize = 300;
/// How long an ask waits for the button by default, and at most.
pub const DEFAULT_TIMEOUT_MS: i64 = 600_000;
pub const MAX_TIMEOUT_MS: i64 = 86_400_000;
/// The seam: inside a box, `ask` is refused unless this is 1 (finding 26's stand-in).
pub const STAND_IN: &str = "OMABOX_ASK_STAND_IN";
/// The box dir's record of the pending ask: `ID PID START`.
pub const RECORD: &str = "ask";
const LOCK: &str = "ask.lock";
/// The box dir's word from a `down` to the waiter it ends: that waiter's pid.
const DOWN: &str = "ask.down";
/// How often a wait for the button marks the box as used: well within the shortest idle limit.
const USE_EVERY: Duration = Duration::from_secs(2);

/// What the waiter reads of the message on its stdin.
pub const STDIN_CAP: usize = 64 * 1024;

/// The signal that stopped a waiter (0: none yet).
static STOP: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_stop(sig: libc::c_int) {
    STOP.store(sig, Ordering::SeqCst);
}

/// The signal that stopped the wait, if one did.
pub fn stopped() -> Option<i32> {
    Some(STOP.load(Ordering::SeqCst)).filter(|&s| s != 0)
}

/// INT, TERM and HUP end the wait (the notification closed first, when it is still this one's).
pub fn catch_stops() {
    for s in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        crate::sig::catch(s, on_stop);
    }
}

/// The notification's summary: omabox's words and the box's name (letters, digits, `.`, `_`, `-`).
pub fn summary(name: &[u8]) -> String {
    format!("omabox: box {} asks", String::from_utf8_lossy(name))
}

/// Whether C is shown as a space: a control character (C0, DEL, C1: newlines, tabs, escapes), a
/// line or paragraph separator, a direction mark or override, a byte-order mark.
fn blanked(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{2028}'
                | '\u{2029}'
                | '\u{200e}'
                | '\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}'
                | '\u{feff}'
        )
}

/// The agent's TEXT as it may be shown: UTF-8 (a byte that is none as U+FFFD), every `blanked`
/// character a space, trimmed, cut to BODY_CAP bytes at a character with "…" after.
pub fn clean(text: &[u8]) -> String {
    let s: String = String::from_utf8_lossy(text)
        .chars()
        .map(|c| if blanked(c) { ' ' } else { c })
        .collect();
    let t = s.trim();
    if t.len() <= BODY_CAP {
        return t.to_owned();
    }
    let mut at = BODY_CAP;
    while !t.is_char_boundary(at) {
        at -= 1;
    }
    format!("{}…", t[..at].trim_end())
}

/// `&`, `<` and `>` escaped, for a server that reads its body as markup (`body-markup`): the text
/// shows as written, no tag, link or image of the agent's.
pub fn escape(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            c => o.push(c),
        }
    }
    o
}

/// The body: the agent's text cleaned (escaped when MARKUP), then omabox's line.
pub fn body(text: &[u8], markup: bool) -> String {
    let t = clean(text);
    let t = if markup { escape(&t) } else { t };
    format!("{t}\n\n{LINE}")
}

/// Notify's arguments for box NAME and the agent's TEXT: app `omabox`, REPLACES (0: a new one), no
/// icon, omabox's summary, the body, the one action, urgency normal (1), and no expiry of the
/// server's (0: the ask's own timeout closes it).
pub fn notify_args(name: &[u8], text: &[u8], replaces: u32, markup: bool) -> Vec<Arg> {
    vec![
        Arg::S("omabox".into()),
        Arg::U(replaces),
        Arg::S(String::new()),
        Arg::S(summary(name)),
        Arg::S(body(text, markup)),
        Arg::Strs(vec![ACTION.into(), LABEL.into()]),
        Arg::ByteHints(vec![("urgency".into(), 1)]),
        Arg::I(0),
    ]
}

/// What a signal on the ask's connection means for notification ID of the server OWNER (its unique
/// name): only the server's own signals count, never another client's with the same words.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// The button: ActionInvoked for ID with ACTION.
    Pressed,
    /// NotificationClosed for ID, its reason (1 expired, 2 dismissed, 3 closed by a call, 4 other).
    Closed(u32),
    /// The server let go of its name.
    ServerGone,
}

pub fn event(m: &Msg, owner: &str, id: u32) -> Option<Event> {
    if m.kind != dbus::SIGNAL {
        return None;
    }
    if m.sender == dbus::BUS && m.member == "NameOwnerChanged" {
        return match m.values()?.as_slice() {
            [Val::S(n), Val::S(_), Val::S(new)] if n == SERVER && new != owner => {
                Some(Event::ServerGone)
            }
            _ => None,
        };
    }
    if m.sender != owner || m.interface != SERVER || m.path != SERVER_PATH {
        return None;
    }
    match (m.member.as_str(), m.values()?.as_slice()) {
        ("ActionInvoked", [Val::U(i), Val::S(k)]) if *i == id && k == ACTION => {
            Some(Event::Pressed)
        }
        ("NotificationClosed", [Val::U(i), Val::U(r)]) if *i == id => Some(Event::Closed(*r)),
        _ => None,
    }
}

/// Why an ask is refused before anything is sent, from what is known of the caller and the box:
/// (exit code, code, words), or None.
pub struct Facts {
    /// The caller is inside a box (tools/common/box.h's test), and STAND_IN does not say it stands
    /// in for the host.
    pub in_box: bool,
    /// The caller cannot make a namespace (ai-jail without the broker) or is the broker's.
    pub jailed: bool,
    pub interactive: bool,
    /// The box is lent now (lend.rs).
    pub lent: bool,
}

pub fn refusal(f: &Facts, name: &[u8]) -> Option<(u8, &'static str, Vec<u8>)> {
    if f.in_box {
        return Some((
            1,
            "in_box",
            b"ask: this omabox runs inside a box: there is no person's desktop here to ask (the box's own bus has no one at it); ask from the host".to_vec(),
        ));
    }
    if f.jailed {
        return Some((
            1,
            "jailed",
            b"ask: an agent inside ai-jail cannot ask the user through omabox (it reaches their desktop, as peek does); say it in the chat".to_vec(),
        ));
    }
    if f.interactive {
        return Some((
            1,
            "interactive",
            cat!(
                "ask: box '",
                name,
                "' is interactive: it is a window on the user's desktop already, nothing to lend"
            ),
        ));
    }
    if f.lent {
        return Some((
            crate::lend::LENT_RC,
            "lent",
            cat!(
                "ask: box '",
                name,
                "' is lent to the user already (omabox wait released waits for it)"
            ),
        ));
    }
    None
}

/// What the server answered that refuses an ask: OWNER (None: nobody owns its name), CAPS (its
/// capabilities), SERVER_NAME (its own name, for the words).
pub fn server_refusal(
    bus: &str,
    owner: Option<&str>,
    caps: &[String],
    server_name: &str,
) -> Option<(&'static str, String)> {
    if owner.is_none() {
        return Some((
            "no_server",
            format!(
                "ask: no notification server on the desktop's session bus ({bus}: nothing owns {SERVER}); ask needs one"
            ),
        ));
    }
    if !caps.iter().any(|c| c == "actions") {
        let who = if server_name.is_empty() {
            String::new()
        } else {
            format!(" ({})", crate::term::plain_str(server_name))
        };
        return Some((
            "no_actions",
            format!(
                "ask: the desktop's notification server{who} shows no buttons (its capabilities lack \"actions\"); ask needs one"
            ),
        ));
    }
    None
}

/// The session bus omabox asks on: `/run/user/UID/bus`, by this process's uid.
pub fn host_bus() -> String {
    format!("/run/user/{}/bus", crate::procfs::uid())
}

/// Whether this process is inside a box, as tools/common/box.h tells it: `/opt/omabox/share` a mount
/// point and no system bus.
pub fn inside_box() -> bool {
    if std::path::Path::new("/run/dbus/system_bus_socket").exists() {
        return false;
    }
    let share = std::path::Path::new("/opt/omabox/share");
    let (Ok(s), Ok(p)) = (
        std::fs::symlink_metadata(share),
        std::fs::metadata("/opt/omabox"),
    ) else {
        return false;
    };
    use std::os::unix::fs::MetadataExt;
    // (a mount point is on another device than the dir it is in; a bind of the same device is
    // told by its inode being its filesystem's root, as statx's MOUNT_ROOT does)
    s.is_dir() && (s.dev() != p.dev() || mount_root(share))
}

fn mount_root(p: &std::path::Path) -> bool {
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_encoded_bytes()) else {
        return false;
    };
    // SAFETY: statx into a zeroed struct of ours, a NUL-ended path.
    unsafe {
        let mut sx: libc::statx = std::mem::zeroed();
        if libc::statx(
            libc::AT_FDCWD,
            c.as_ptr(),
            libc::AT_NO_AUTOMOUNT,
            libc::STATX_BASIC_STATS,
            &raw mut sx,
        ) != 0
        {
            return false;
        }
        let root = u64::try_from(libc::STATX_ATTR_MOUNT_ROOT).unwrap_or(0);
        sx.stx_attributes_mask & root != 0 && sx.stx_attributes & root != 0
    }
}

/// Whether the caller is a jailed agent: the broker's own call (OMABOX_JAIL), or a process that
/// cannot make a user namespace (ai-jail's seccomp; front.rs's relay_wanted asks the same).
pub fn jailed() -> bool {
    if !shell::env_or_empty("OMABOX_JAIL").is_empty() {
        return true;
    }
    let mut c = crate::sig::command("unshare");
    c.args(["-U", "true"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    !c.status().is_ok_and(|s| s.success())
}

/// An ask sent: its connection (the one its server's signals come to), the server's unique name,
/// the notification's id.
pub struct Asked {
    conn: Conn,
    owner: String,
    pub id: u32,
}

/// The pending ask's record in box dir D: (id, pid, start).
fn record(d: &[u8]) -> Option<(u32, Vec<u8>, Vec<u8>)> {
    let t = std::fs::read(crate::boxes::at(d, RECORD)).ok()?;
    parse_record(&t)
}

fn parse_record(t: &[u8]) -> Option<(u32, Vec<u8>, Vec<u8>)> {
    match <[Vec<u8>; 3]>::try_from(shell::words(t)) {
        Ok([i, p, s]) if shell::is_num(&p) && shell::is_num(&s) => {
            Some((std::str::from_utf8(&i).ok()?.parse().ok()?, p, s))
        }
        _ => None,
    }
}

fn me() -> (Vec<u8>, Vec<u8>) {
    (
        std::process::id().to_string().into_bytes(),
        crate::procfs::self_start().unwrap_or_default(),
    )
}

/// Whether the record still names this process (not replaced by a later ask).
fn mine(d: &[u8]) -> bool {
    let (p, s) = me();
    record(d).is_some_and(|(_, rp, rs)| rp == p && rs == s)
}

fn write_record(d: &[u8], id: u32) -> bool {
    let (p, s) = me();
    let tmp = crate::boxes::at(d, &format!("{RECORD}.{}", std::process::id()));
    let ok = std::fs::write(&tmp, cat!(id.to_string(), " ", p, " ", s, "\n")).is_ok()
        && std::fs::rename(&tmp, crate::boxes::at(d, RECORD)).is_ok();
    if !ok {
        let _ = std::fs::remove_file(&tmp);
    }
    ok
}

fn drop_record_if_mine(d: &[u8]) {
    if mine(d) {
        let _ = std::fs::remove_file(crate::boxes::at(d, RECORD));
    }
}

/// The box dir's ask lock (flock, 15 s at most): one ask at a time replaces, sends and records.
fn lock(d: &[u8]) -> Option<std::fs::File> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(crate::boxes::at(d, LOCK))
        .ok()?;
    let deadline = crate::settle::mono_ms().saturating_add(15_000);
    // SAFETY: flock on a descriptor this function owns.
    while unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        if crate::settle::mono_ms() >= deadline {
            return None;
        }
        crate::sig::sleep(Duration::from_millis(50));
    }
    Some(f)
}

/// The recorded waiter of box dir D, pinned: its start time the recorded one and its command line
/// an ask's (`ask` or `_ask-wait`), never a process that took its pid since.
fn pin_waiter(d: &[u8]) -> Option<(u32, crate::pidfd::Pidfd)> {
    let (id, p, s) = record(d)?;
    if p == me().0 {
        return None;
    }
    let pin = crate::pidfd::Pidfd::pin(&p, || {
        crate::procfs::proc_start(&p).is_some_and(|x| x == s)
            && crate::procfs::read(&p, "cmdline").is_some_and(|cl| {
                cl.split(|&c| c == 0)
                    .any(|w| w == b"ask" || w == b"_ask-wait")
            })
    })?;
    Some((id, pin))
}

/// `down`'s part (S6): the box's pending ask's waiter ended (TERM: it closes its notification, which
/// still names it, first), waited for 3 s at most.
pub fn end_waiter(d: &[u8]) {
    if let Some((_, pin)) = pin_waiter(d) {
        // (said before the signal, so that its --wait can say why it ended, #607)
        let _ = std::fs::write(crate::boxes::at(d, DOWN), pin.pid());
        pin.signal(libc::SIGTERM);
        pin.wait(Duration::from_secs(3));
    }
}

/// A pending ask on box dir D replaced: its record taken away first (so its waiter, ended, leaves
/// the notification), the waiter ended; the id to replace, or 0.
fn replace_old(d: &[u8]) -> u32 {
    let Some((id, _, _)) = record(d) else {
        return 0;
    };
    let pin = pin_waiter(d);
    let _ = std::fs::remove_file(crate::boxes::at(d, RECORD));
    if let Some((_, pin)) = pin {
        pin.signal(libc::SIGTERM);
        pin.wait(Duration::from_secs(3));
    }
    id
}

/// The notification sent for box NAME (dir D) with the agent's TEXT: the bus at host_bus, its server
/// and capabilities checked, a pending ask replaced, the record written. Err: (code, words).
pub fn send(name: &[u8], d: &[u8], text: &[u8]) -> Result<Asked, (&'static str, String)> {
    let bus = host_bus();
    let mut conn = Conn::open(std::path::Path::new(&bus))
        .map_err(|e| ("no_bus", format!("ask: no session bus at {bus} ({e})")))?;
    let lost = |e: String| ("bus", format!("ask: the session bus at {bus}: {e}"));
    let owner = match conn.call(
        dbus::BUS,
        "/org/freedesktop/DBus",
        dbus::BUS,
        "GetNameOwner",
        &[Arg::S(SERVER.into())],
    ) {
        Ok(r) => match r.values().as_deref() {
            Some([Val::S(o)]) => Some(o.clone()),
            _ => None,
        },
        Err(_) => None,
    };
    let (caps, server_name) = if owner.is_some() {
        let caps = conn
            .call(SERVER, SERVER_PATH, SERVER, "GetCapabilities", &[])
            .map_err(lost)?;
        let caps = match caps.values() {
            Some(v) => match v.as_slice() {
                [Val::Strs(c)] => c.clone(),
                _ => Vec::new(),
            },
            None => Vec::new(),
        };
        let server_name = conn
            .call(SERVER, SERVER_PATH, SERVER, "GetServerInformation", &[])
            .ok()
            .and_then(|m| match m.values()?.first()? {
                Val::S(n) => Some(n.chars().take(64).collect::<String>()),
                _ => None,
            })
            .unwrap_or_default();
        (caps, server_name)
    } else {
        (Vec::new(), String::new())
    };
    if let Some(r) = server_refusal(&bus, owner.as_deref(), &caps, &server_name) {
        return Err(r);
    }
    let owner = owner.unwrap_or_default();
    for rule in [
        format!("type='signal',sender='{owner}',path='{SERVER_PATH}',interface='{SERVER}'"),
        format!(
            "type='signal',sender='{}',member='NameOwnerChanged',arg0='{SERVER}'",
            dbus::BUS
        ),
    ] {
        conn.call(
            dbus::BUS,
            "/org/freedesktop/DBus",
            dbus::BUS,
            "AddMatch",
            &[Arg::S(rule)],
        )
        .map_err(lost)?;
    }
    let Some(_lock) = lock(d) else {
        return Err((
            "busy",
            "ask: another ask on this box is still being sent (try again)".into(),
        ));
    };
    let replaces = replace_old(d);
    let markup = caps.iter().any(|c| c == "body-markup");
    let r = conn
        .call(
            SERVER,
            SERVER_PATH,
            SERVER,
            "Notify",
            &notify_args(name, text, replaces, markup),
        )
        .map_err(lost)?;
    let id = match r.values().as_deref() {
        Some([Val::U(id)]) => *id,
        _ => return Err(lost("Notify gave no id".into())),
    };
    let mut a = Asked { conn, owner, id };
    if !write_record(d, id) {
        close(&mut a);
        return Err((
            "failed",
            "ask: could not record the ask in the box's folder (the notification was closed)"
                .into(),
        ));
    }
    Ok(a)
}

/// The notification closed (CloseNotification), its button gone.
pub fn close(a: &mut Asked) {
    let _ = a.conn.call(
        SERVER,
        SERVER_PATH,
        SERVER,
        "CloseNotification",
        &[Arg::U(a.id)],
    );
}

/// How a wait for the button ended.
#[derive(Debug, PartialEq, Eq)]
pub enum End {
    Pressed,
    Closed(u32),
    ServerGone,
    Timeout,
    BoxGone,
    /// A signal ended it (its number); the notification closed.
    Stopped(i32),
    /// A later ask on the box took its place.
    Replaced,
    /// The bus connection broke.
    Lost(String),
}

pub fn box_up(d: &[u8]) -> bool {
    match crate::boxes::box_pid(d) {
        crate::boxes::BoxPid::Pid(p) => crate::procfs::running(&p),
        crate::boxes::BoxPid::Unknown => true,
        crate::boxes::BoxPid::None => false,
    }
}

/// Waits for the button on ask A of box dir D until DEADLINE (mono ms). Every end but the button,
/// a close by the server and a lost bus closes the notification (once its record still names this
/// process: a replaced one is the later ask's), so no button is left to open the box later; the
/// record goes with it.
///
/// It is use of the box (#607): the idle limit does not end it while the person has yet to answer.
pub fn watch(d: &[u8], a: &mut Asked, deadline: i64) -> End {
    let mut used: Option<std::time::Instant> = None;
    let end = loop {
        let sig = STOP.load(Ordering::SeqCst);
        if sig != 0 {
            if !mine(d) {
                return End::Replaced;
            }
            let down = crate::boxes::at(d, DOWN);
            if sig == libc::SIGTERM && std::fs::read(&down).is_ok_and(|p| p == me().0) {
                let _ = std::fs::remove_file(&down);
                break End::BoxGone;
            }
            break End::Stopped(sig);
        }
        let left = deadline - crate::settle::mono_ms();
        if left <= 0 {
            break End::Timeout;
        }
        if !box_up(d) {
            break End::BoxGone;
        }
        if used.is_none_or(|t| t.elapsed() >= USE_EVERY) {
            crate::boxes::touch(&crate::boxes::at(d, "used"));
            used = Some(std::time::Instant::now());
        }
        match a
            .conn
            .next(Duration::from_millis(left.clamp(1, 500).unsigned_abs()))
        {
            Err(e) => {
                drop_record_if_mine(d);
                return End::Lost(e);
            }
            Ok(Some(m)) => match event(&m, &a.owner, a.id) {
                Some(Event::Pressed) => break End::Pressed,
                Some(Event::Closed(r)) => {
                    drop_record_if_mine(d);
                    return End::Closed(r);
                }
                Some(Event::ServerGone) => {
                    drop_record_if_mine(d);
                    return End::ServerGone;
                }
                None => {}
            },
            Ok(None) => {}
        }
    };
    // (the button too: a server that keeps a pressed notification would keep a button that
    // lends the box again)
    if mine(d) {
        close(a);
    }
    drop_record_if_mine(d);
    end
}

/// The lend the button asked for: `omabox peek -b NAME --take --focus`, run as the person would run
/// it (the same command, every check of its own: one already lent, the peek's lock, its exit 75).
/// Ok, or its words (exit code and what it said).
pub fn start_lend(name: &[u8]) -> Result<(), String> {
    let mut c = crate::sig::omabox_cmd();
    c.arg("peek")
        .arg("-b")
        .arg(shell::path(name))
        .arg("--take")
        .arg("--focus")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null());
    match crate::sig::run_stderr(c) {
        Ok((0, _)) => Ok(()),
        Ok((rc, e)) => Err(format!(
            "peek --take: exit {rc}: {}",
            crate::term::plain_str(String::from_utf8_lossy(&shell::strip_nl(&e)).trim())
        )),
        Err(e) => Err(format!("peek --take could not run: {e}")),
    }
}

/// The detached waiter's first line, which `ask` reads: `asked ID`, or `refused CODE WORDS`.
pub fn status_line(r: &Result<u32, (&'static str, String)>) -> String {
    match r {
        Ok(id) => format!("asked {id}\n"),
        Err((code, m)) => format!("refused {code} {}\n", m.replace('\n', " ")),
    }
}

/// A status line read back: Ok(id) or Err((code, words)).
pub fn parse_status(l: &[u8]) -> Option<Result<u32, (String, String)>> {
    let l = String::from_utf8_lossy(l);
    let l = l.trim_end_matches('\n');
    if let Some(id) = l.strip_prefix("asked ") {
        return id.parse().ok().map(Ok);
    }
    let r = l.strip_prefix("refused ")?;
    let (code, m) = r.split_once(' ')?;
    Some(Err((code.to_owned(), m.to_owned())))
}

/// `omabox _ask-wait NAME TIMEOUT_MS` (the message on stdin): the detached waiter `ask` starts
/// (`setsid -f`, its stderr the box dir's `ask.log`). Sends the notification, says how on stdout (one
/// status line, then stdout is the log), waits for the button and starts the lend.
pub fn waiter_main(args: &[std::ffi::OsString]) -> std::process::ExitCode {
    use std::os::unix::ffi::OsStrExt;
    let fail = std::process::ExitCode::from(1);
    let (Some(name), Some(tmo)) = (args.first(), args.get(1)) else {
        return std::process::ExitCode::from(2);
    };
    let name = name.as_bytes().to_vec();
    let Some(tmo) = std::str::from_utf8(tmo.as_bytes())
        .ok()
        .and_then(|t| t.parse::<i64>().ok())
        .filter(|t| (1..=MAX_TIMEOUT_MS).contains(t))
    else {
        return std::process::ExitCode::from(2);
    };
    let rt = shell::env_or_empty("XDG_RUNTIME_DIR");
    if rt.is_empty() || crate::select::tame(&name) != name {
        return std::process::ExitCode::from(2);
    }
    let d = cat!(rt, "/omabox/", name);
    catch_stops();
    // (ask gone before it read the status line: the write fails, the wait goes on, never a waiter
    // killed by SIGPIPE with its notification left up)
    // SAFETY: SIG_IGN for SIGPIPE, at the start of this process.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
    let mut text = Vec::new();
    let _ = std::io::stdin()
        .take(STDIN_CAP as u64)
        .read_to_end(&mut text);
    let deadline = crate::settle::mono_ms().saturating_add(tmo);
    let sent = send(&name, &d, &text);
    let mut o = std::io::stdout();
    let line = status_line(
        &sent
            .as_ref()
            .map(|a| a.id)
            .map_err(|(c, m)| (*c, m.clone())),
    );
    let _ = o.write_all(line.as_bytes()).and_then(|()| o.flush());
    // (stdout from here is the log: the pipe ask reads closes, so it stops waiting)
    // SAFETY: dup2 of our own stderr over our stdout.
    unsafe {
        libc::dup2(2, 1);
    }
    let Ok(mut a) = sent else {
        return fail;
    };
    let end = watch(&d, &mut a, deadline);
    let log = |m: String| eprintln!("omabox _ask-wait {}: {m}", String::from_utf8_lossy(&name));
    match end {
        End::Pressed => match start_lend(&name) {
            Ok(()) => {
                log("the button: lent".into());
                std::process::ExitCode::SUCCESS
            }
            Err(e) => {
                log(format!("the button, but no lend: {e}"));
                fail
            }
        },
        e => {
            log(format!("ended unanswered: {e:?}"));
            fail
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // #598 (S13): the agent's text is data: control characters and newlines spaces, a direction
    // override and a line separator too, trimmed, cut at a character past BODY_CAP with "…", a byte
    // that is no UTF-8 shown as U+FFFD; escaped for a server that reads markup, raw for one that
    // does not; omabox's line after it.
    #[test]
    fn body_is_data() {
        assert_eq!(
            clean(b"  Sign in\nnow\r\x1b[31m\t\x7f "),
            "Sign in now  [31m"
        );
        assert_eq!(clean("a\u{202e}b\u{2028}c\u{85}d".as_bytes()), "a b c d");
        assert_eq!(clean(b"x\xffy"), "x\u{fffd}y");
        let long = "é".repeat(400);
        let c = clean(long.as_bytes());
        assert!(c.ends_with('…'), "cut, said");
        assert!(c.len() <= BODY_CAP + '…'.len_utf8(), "{} bytes", c.len());
        assert_eq!(c.trim_end_matches('…').len() % 2, 0, "at a character");
        let hostile = b"<b>bold</b> & <a href=\"http://x\">x</a><img src=\"file:///etc\"/>\nline2";
        let b = body(hostile, true);
        assert_eq!(
            b,
            format!(
                "&lt;b&gt;bold&lt;/b&gt; &amp; &lt;a href=\"http://x\"&gt;x&lt;/a&gt;&lt;img src=\"file:///etc\"/&gt; line2\n\n{LINE}"
            )
        );
        assert!(!b.contains('<') && !b.contains('>'), "no tag left: {b}");
        assert_eq!(
            body(hostile, false),
            format!(
                "<b>bold</b> & <a href=\"http://x\">x</a><img src=\"file:///etc\"/> line2\n\n{LINE}"
            ),
            "a server without body-markup shows it as written"
        );
        // Escaped after the cut: an entity is never cut in two.
        let amps = "&".repeat(400);
        let e = body(amps.as_bytes(), true);
        assert!(
            e.starts_with("&amp;&amp;") && e.contains("&amp;…\n\n"),
            "{e}"
        );
        assert_eq!(clean(b"\n\t "), "", "nothing left");
    }

    // #598 (S13): Notify's fields from (box, text): omabox's app name, summary, empty icon, the one
    // action and label, urgency normal, no expiry of the server's; the agent's text in the body only.
    #[test]
    fn fields_are_omaboxs() {
        let a = notify_args(b"b1", b"Open <x>\nnow", 7, true);
        assert_eq!(
            a,
            vec![
                Arg::S("omabox".into()),
                Arg::U(7),
                Arg::S(String::new()),
                Arg::S("omabox: box b1 asks".into()),
                Arg::S(format!("Open &lt;x&gt; now\n\n{LINE}")),
                Arg::Strs(vec!["open".into(), "Open the box".into()]),
                Arg::ByteHints(vec![("urgency".into(), 1)]),
                Arg::I(0),
            ]
        );
        for (i, x) in a.iter().enumerate() {
            if i != 4 {
                assert!(
                    !format!("{x:?}").contains("now"),
                    "the agent's text only in the body: {x:?}"
                );
            }
        }
    }

    // #598: the refusals' table, in its order, and the server's.
    #[test]
    fn refusals() {
        let f = |in_box, jailed, interactive, lent| Facts {
            in_box,
            jailed,
            interactive,
            lent,
        };
        let r =
            |x: &Facts| refusal(x, b"b1").map(|(rc, c, m)| (rc, c, String::from_utf8(m).unwrap()));
        assert!(r(&f(false, false, false, false)).is_none());
        let (rc, c, m) = r(&f(true, true, true, true)).unwrap();
        assert_eq!((rc, c), (1, "in_box"), "inside a box first");
        assert!(m.contains("no person's desktop"), "{m}");
        assert_eq!(r(&f(false, true, true, true)).unwrap().1, "jailed");
        assert_eq!(r(&f(false, false, true, true)).unwrap().1, "interactive");
        let (rc, c, m) = r(&f(false, false, false, true)).unwrap();
        assert_eq!((rc, c), (75, "lent"), "lent: the lend's own exit");
        assert!(m.contains("wait released"), "{m}");
        let s = |o: Option<&str>, caps: &[&str], n: &str| {
            let caps: Vec<String> = caps.iter().map(|c| (*c).to_owned()).collect();
            server_refusal("/run/user/1/bus", o, &caps, n)
        };
        let (c, m) = s(None, &[], "").unwrap();
        assert_eq!(c, "no_server");
        assert!(
            m.contains("nothing owns org.freedesktop.Notifications"),
            "{m}"
        );
        let (c, m) = s(Some(":1.4"), &["body", "body-markup"], "mako\x1b]52;").unwrap();
        assert_eq!(c, "no_actions");
        assert!(
            m.contains("(mako?]52;)") && m.contains("\"actions\""),
            "{m}"
        );
        assert!(s(Some(":1.4"), &["actions"], "x").is_none());
    }

    fn signal(sender: &str, member: &str, args: &[Arg]) -> Msg {
        let mut m =
            dbus::parse(&dbus::call_bytes(1, "", SERVER_PATH, SERVER, member, args)).unwrap();
        m.kind = dbus::SIGNAL;
        m.sender = sender.into();
        m
    }

    // #598 (S13): only the server's own ActionInvoked for this id and its one action is the button;
    // the same words from another client, another id or another key are not; a close and the
    // server's going are read.
    #[test]
    fn events_read() {
        let o = ":1.7";
        let act = |s: &str, id: u32, k: &str| {
            event(
                &signal(s, "ActionInvoked", &[Arg::U(id), Arg::S(k.into())]),
                o,
                5,
            )
        };
        assert_eq!(act(o, 5, "open"), Some(Event::Pressed));
        assert_eq!(act(":1.99", 5, "open"), None, "another client's");
        assert_eq!(act(o, 6, "open"), None, "another notification's");
        assert_eq!(act(o, 5, "default"), None, "another action");
        let closed = signal(o, "NotificationClosed", &[Arg::U(5), Arg::U(2)]);
        assert_eq!(event(&closed, o, 5), Some(Event::Closed(2)));
        assert_eq!(event(&closed, o, 4), None);
        let mut call = closed.clone();
        call.kind = dbus::CALL;
        assert_eq!(event(&call, o, 5), None, "a call is no signal");
        let mut gone = signal(
            dbus::BUS,
            "NameOwnerChanged",
            &[
                Arg::S(SERVER.into()),
                Arg::S(o.into()),
                Arg::S(String::new()),
            ],
        );
        gone.interface = dbus::BUS.into();
        assert_eq!(event(&gone, o, 5), Some(Event::ServerGone));
        let other = signal(
            dbus::BUS,
            "NameOwnerChanged",
            &[
                Arg::S("x.y".into()),
                Arg::S(o.into()),
                Arg::S(String::new()),
            ],
        );
        assert_eq!(event(&other, o, 5), None);
    }

    // The record and the waiter's status line, read back.
    #[test]
    fn records_and_status() {
        assert_eq!(
            parse_record(b"12 345 6789\n"),
            Some((12, b"345".to_vec(), b"6789".to_vec()))
        );
        assert_eq!(parse_record(b"12 x 6789\n"), None);
        assert_eq!(parse_record(b"12 345\n"), None);
        assert_eq!(parse_status(status_line(&Ok(9)).as_bytes()), Some(Ok(9)));
        assert_eq!(
            parse_status(status_line(&Err(("no_server", "ask: no\nserver".into()))).as_bytes()),
            Some(Err(("no_server".into(), "ask: no server".into())))
        );
        assert_eq!(parse_status(b"junk"), None);
        assert_eq!(summary(b"b-1.x"), "omabox: box b-1.x asks");
    }
}
