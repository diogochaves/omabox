//! A small D-Bus client on a unix socket (#598, finding 931): what `omabox ask` needs of a session
//! bus and no more. The EXTERNAL login with this process's uid, `Hello`, method calls whose arguments
//! are strings, numbers, a string array and a dict of byte hints, and the messages that come back
//! (replies, errors, signals) read whole and decoded for the few signatures it asks about. One
//! connection: a notification server may send ActionInvoked and NotificationClosed to the sender
//! of the notification alone (a unicast signal), so the process that sends Notify is the one that
//! listens, on the same connection. No crate of D-Bus's: the wire format is small and this keeps
//! omabox's dependencies as they are.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// A message's size past which it is refused (a session bus's own cap is 128 MiB; nothing omabox
/// asks about comes near 1 MiB).
const MAX_MSG: usize = 1 << 20;

/// How long a call waits for its reply.
pub const CALL_WAIT: Duration = Duration::from_secs(10);

pub const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";

/// A call's argument: the types `ask` sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arg {
    S(String),
    U(u32),
    I(i32),
    /// `as`
    Strs(Vec<String>),
    /// `a{sv}`, each value a byte (`y`): a notification's urgency.
    ByteHints(Vec<(String, u8)>),
}

impl Arg {
    fn sig(&self) -> &'static str {
        match self {
            Arg::S(_) => "s",
            Arg::U(_) => "u",
            Arg::I(_) => "i",
            Arg::Strs(_) => "as",
            Arg::ByteHints(_) => "a{sv}",
        }
    }
}

/// A decoded value of a message's body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Val {
    S(String),
    U(u32),
    Strs(Vec<String>),
}

/// The four kinds of message.
pub const CALL: u8 = 1;
pub const RETURN: u8 = 2;
pub const ERROR: u8 = 3;
pub const SIGNAL: u8 = 4;

/// A message read from the bus: its kind, header fields and body (still marshalled).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Msg {
    pub kind: u8,
    pub serial: u32,
    pub reply_serial: Option<u32>,
    pub path: String,
    pub interface: String,
    pub member: String,
    pub error_name: String,
    pub sender: String,
    pub sig: String,
    pub body: Vec<u8>,
    pub big_endian: bool,
}

impl Msg {
    /// The body's values, for the signatures this client reads (s, o, g, u, b, i, y, as and their
    /// sequences); None for any other or a body that does not hold them.
    pub fn values(&self) -> Option<Vec<Val>> {
        decode(&self.sig, &self.body, self.big_endian)
    }

    /// An error's text: its name, and its message when its body starts with one.
    pub fn error_text(&self) -> String {
        match self.values().as_deref() {
            Some([Val::S(m), ..]) => format!("{}: {m}", self.error_name),
            _ => self.error_name.clone(),
        }
    }
}

/// The marshalling buffer: alignment counts from its own start, which is 8-aligned in the message.
#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn pad(&mut self, n: usize) {
        while self.0.len() % n != 0 {
            self.0.push(0);
        }
    }
    fn y(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u(&mut self, v: u32) {
        self.pad(4);
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i(&mut self, v: i32) {
        self.pad(4);
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn s(&mut self, v: &str) {
        self.u(u32::try_from(v.len()).unwrap_or(u32::MAX));
        self.0.extend_from_slice(v.as_bytes());
        self.0.push(0);
    }
    fn g(&mut self, v: &str) {
        self.y(u8::try_from(v.len()).unwrap_or(u8::MAX));
        self.0.extend_from_slice(v.as_bytes());
        self.0.push(0);
    }
    /// An array: its length (bytes, from its first element's aligned start), then its elements.
    fn array(&mut self, elem_align: usize, f: impl FnOnce(&mut W)) {
        self.pad(4);
        let at = self.0.len();
        self.0.extend_from_slice(&[0; 4]);
        self.pad(elem_align);
        let start = self.0.len();
        f(self);
        let len = u32::try_from(self.0.len() - start).unwrap_or(u32::MAX);
        self.0[at..at + 4].copy_from_slice(&len.to_le_bytes());
    }
    fn arg(&mut self, a: &Arg) {
        match a {
            Arg::S(s) => self.s(s),
            Arg::U(u) => self.u(*u),
            Arg::I(i) => self.i(*i),
            Arg::Strs(v) => self.array(4, |w| {
                for s in v {
                    w.s(s);
                }
            }),
            Arg::ByteHints(v) => self.array(8, |w| {
                for (k, b) in v {
                    w.pad(8);
                    w.s(k);
                    w.g("y");
                    w.y(*b);
                }
            }),
        }
    }
}

/// A method call, marshalled (little-endian): SERIAL, DEST, PATH, IFACE, MEMBER and its ARGS.
pub fn call_bytes(
    serial: u32,
    dest: &str,
    path: &str,
    iface: &str,
    member: &str,
    args: &[Arg],
) -> Vec<u8> {
    let mut body = W::default();
    let mut sig = String::new();
    for a in args {
        sig.push_str(a.sig());
        body.arg(a);
    }
    // (the fixed header, its body's length filled in below; then the header fields' array, whose
    // length is at 12 and whose 8-aligned elements begin at 16: alignment counts from the message's
    // start)
    let mut m = W(vec![b'l', CALL, 0, 1, 0, 0, 0, 0]);
    m.0.extend_from_slice(&serial.to_le_bytes());
    let field = |w: &mut W, code: u8, t: &str, v: &str| {
        w.pad(8);
        w.y(code);
        w.g(t);
        if t == "g" { w.g(v) } else { w.s(v) }
    };
    m.array(8, |w| {
        field(w, 1, "o", path);
        if !iface.is_empty() {
            field(w, 2, "s", iface);
        }
        field(w, 3, "s", member);
        if !dest.is_empty() {
            field(w, 6, "s", dest);
        }
        if !sig.is_empty() {
            field(w, 8, "g", &sig);
        }
    });
    m.pad(8);
    let len = u32::try_from(body.0.len()).unwrap_or(u32::MAX);
    m.0[4..8].copy_from_slice(&len.to_le_bytes());
    m.0.extend_from_slice(&body.0);
    m.0
}

/// Reading a marshalled buffer: alignment from its start.
struct R<'a> {
    b: &'a [u8],
    at: usize,
    be: bool,
}

impl R<'_> {
    fn align(&mut self, n: usize) -> Option<()> {
        while self.at % n != 0 {
            if *self.b.get(self.at)? != 0 {
                return None;
            }
            self.at += 1;
        }
        Some(())
    }
    fn y(&mut self) -> Option<u8> {
        let v = *self.b.get(self.at)?;
        self.at += 1;
        Some(v)
    }
    fn u(&mut self) -> Option<u32> {
        self.align(4)?;
        let x: [u8; 4] = self.b.get(self.at..self.at + 4)?.try_into().ok()?;
        self.at += 4;
        Some(if self.be {
            u32::from_be_bytes(x)
        } else {
            u32::from_le_bytes(x)
        })
    }
    fn text(&mut self, len: usize) -> Option<String> {
        let end = self.at.checked_add(len)?;
        let t = std::str::from_utf8(self.b.get(self.at..end)?)
            .ok()?
            .to_owned();
        if *self.b.get(end)? != 0 {
            return None;
        }
        self.at = end + 1;
        Some(t)
    }
    fn s(&mut self) -> Option<String> {
        let n = usize::try_from(self.u()?).ok()?;
        self.text(n)
    }
    fn g(&mut self) -> Option<String> {
        let n = usize::from(self.y()?);
        self.text(n)
    }
}

/// The values of BODY by its signature SIG: s, o, g, u, b, i, y and `as`, in any sequence.
pub fn decode(sig: &str, body: &[u8], be: bool) -> Option<Vec<Val>> {
    let mut r = R { b: body, at: 0, be };
    let mut out = Vec::new();
    let mut cs = sig.chars();
    while let Some(c) = cs.next() {
        out.push(match c {
            's' | 'o' => Val::S(r.s()?),
            'g' => Val::S(r.g()?),
            'u' | 'b' | 'i' => Val::U(r.u()?),
            'y' => Val::U(u32::from(r.y()?)),
            'a' => {
                if cs.next()? != 's' {
                    return None;
                }
                let n = usize::try_from(r.u()?).ok()?;
                r.align(4)?;
                let end = r.at.checked_add(n)?;
                let mut v = Vec::new();
                while r.at < end {
                    v.push(r.s()?);
                }
                if r.at != end {
                    return None;
                }
                Val::Strs(v)
            }
            _ => return None,
        });
    }
    Some(out)
}

/// A whole message (its fixed header, fields, padding and body) read as a Msg.
pub fn parse(m: &[u8]) -> Option<Msg> {
    let be = match *m.first()? {
        b'l' => false,
        b'B' => true,
        _ => return None,
    };
    let mut r = R { b: m, at: 1, be };
    let kind = r.y()?;
    let _flags = r.y()?;
    if r.y()? != 1 {
        return None;
    }
    let body_len = usize::try_from(r.u()?).ok()?;
    let serial = r.u()?;
    let fields_len = usize::try_from(r.u()?).ok()?;
    let fields_end = 16usize.checked_add(fields_len)?;
    let mut msg = Msg {
        kind,
        serial,
        big_endian: be,
        ..Msg::default()
    };
    r.at = 16;
    while r.at < fields_end {
        r.align(8)?;
        let code = r.y()?;
        let t = r.g()?;
        match t.as_str() {
            "s" | "o" => {
                let v = r.s()?;
                match code {
                    1 => msg.path = v,
                    2 => msg.interface = v,
                    3 => msg.member = v,
                    4 => msg.error_name = v,
                    7 => msg.sender = v,
                    _ => {}
                }
            }
            "g" => {
                let v = r.g()?;
                if code == 8 {
                    msg.sig = v;
                }
            }
            "u" => {
                let v = r.u()?;
                if code == 5 {
                    msg.reply_serial = Some(v);
                }
            }
            _ => return None,
        }
    }
    if r.at != fields_end {
        return None;
    }
    let body_at = fields_end.checked_add(7)? / 8 * 8;
    msg.body = m.get(body_at..body_at.checked_add(body_len)?)?.to_vec();
    Some(msg)
}

/// The length of the message whose first 16 bytes are HEAD, or None when they are not one's.
fn msg_len(head: &[u8; 16]) -> Option<usize> {
    let be = match head[0] {
        b'l' => false,
        b'B' => true,
        _ => return None,
    };
    let num = |i: usize| {
        let x: [u8; 4] = head[i..i + 4].try_into().ok()?;
        usize::try_from(if be {
            u32::from_be_bytes(x)
        } else {
            u32::from_le_bytes(x)
        })
        .ok()
    };
    let (body, fields) = (num(4)?, num(12)?);
    let n = (16usize.checked_add(fields)?.checked_add(7)? / 8 * 8).checked_add(body)?;
    (n <= MAX_MSG).then_some(n)
}

/// A connection to a session bus.
pub struct Conn {
    s: UnixStream,
    serial: u32,
    /// Messages read while a call waited for its reply (signals): handed out by `next`.
    queue: VecDeque<Msg>,
    /// The name the bus gave this connection.
    pub unique: String,
}

impl Conn {
    /// Connects to the bus at PATH (a unix socket), logs in as this process's uid and says Hello.
    pub fn open(path: &std::path::Path) -> Result<Conn, String> {
        let s = UnixStream::connect(path).map_err(|e| format!("cannot connect: {e}"))?;
        let _ = s.set_read_timeout(Some(CALL_WAIT));
        let _ = s.set_write_timeout(Some(CALL_WAIT));
        let mut c = Conn {
            s,
            serial: 0,
            queue: VecDeque::new(),
            unique: String::new(),
        };
        c.auth()?;
        let r = c.call(BUS, BUS_PATH, BUS, "Hello", &[])?;
        match r.values().as_deref() {
            Some([Val::S(n)]) => c.unique.clone_from(n),
            _ => return Err("the bus gave no name".into()),
        }
        Ok(c)
    }

    fn auth(&mut self) -> Result<(), String> {
        // SAFETY: geteuid has no failure.
        let uid = unsafe { libc::geteuid() }.to_string();
        let hex: String = uid.bytes().map(|b| format!("{b:02x}")).collect();
        let w = |s: &mut UnixStream, t: &[u8]| s.write_all(t).map_err(|e| format!("login: {e}"));
        w(&mut self.s, b"\0")?;
        w(&mut self.s, format!("AUTH EXTERNAL {hex}\r\n").as_bytes())?;
        let line = self.line()?;
        if !line.starts_with(b"OK ") {
            return Err(format!(
                "the bus refused the login: {}",
                String::from_utf8_lossy(&line)
            ));
        }
        w(&mut self.s, b"BEGIN\r\n")
    }

    /// One line of the login's answer, without its \r\n (512 bytes at most).
    fn line(&mut self) -> Result<Vec<u8>, String> {
        let mut l = Vec::new();
        let mut b = [0u8; 1];
        while !l.ends_with(b"\r\n") {
            if l.len() > 512 {
                return Err("the bus's login answer is too long".into());
            }
            match self.s.read(&mut b) {
                Ok(1) => l.push(b[0]),
                Ok(_) => return Err("the bus closed the connection".into()),
                Err(e) => return Err(format!("login: {e}")),
            }
        }
        l.truncate(l.len() - 2);
        Ok(l)
    }

    /// Sends a method call, without waiting for its reply: its serial.
    pub fn send(
        &mut self,
        dest: &str,
        path: &str,
        iface: &str,
        member: &str,
        args: &[Arg],
    ) -> Result<u32, String> {
        self.serial = self.serial.wrapping_add(1).max(1);
        let m = call_bytes(self.serial, dest, path, iface, member, args);
        self.s
            .write_all(&m)
            .map_err(|e| format!("{member}: cannot write to the bus: {e}"))?;
        Ok(self.serial)
    }

    /// A method call and its reply (an error reply as Err, with its name and message), CALL_WAIT at
    /// most. Signals read meanwhile wait in the queue for `next`.
    pub fn call(
        &mut self,
        dest: &str,
        path: &str,
        iface: &str,
        member: &str,
        args: &[Arg],
    ) -> Result<Msg, String> {
        let serial = self.send(dest, path, iface, member, args)?;
        let deadline = crate::settle::mono_ms()
            .saturating_add(i64::try_from(CALL_WAIT.as_millis()).unwrap_or(i64::MAX));
        loop {
            let left = deadline - crate::settle::mono_ms();
            if left <= 0 {
                return Err(format!("{member}: no answer in 10 s"));
            }
            let Some(m) = self.read_one(Duration::from_millis(left.unsigned_abs()))? else {
                continue;
            };
            if m.reply_serial == Some(serial) && (m.kind == RETURN || m.kind == ERROR) {
                if m.kind == ERROR {
                    return Err(m.error_text());
                }
                return Ok(m);
            }
            if m.kind == SIGNAL {
                self.queue.push_back(m);
            }
        }
    }

    /// The next signal, a queued one first, else one read within WAIT: None when none came.
    pub fn next(&mut self, wait: Duration) -> Result<Option<Msg>, String> {
        if let Some(m) = self.queue.pop_front() {
            return Ok(Some(m));
        }
        Ok(self.read_one(wait)?.filter(|m| m.kind == SIGNAL))
    }

    /// One message, when the socket has one within WAIT (read whole once it begins).
    fn read_one(&mut self, wait: Duration) -> Result<Option<Msg>, String> {
        if !crate::sig::readable_within(self.s.as_fd(), wait) {
            return Ok(None);
        }
        let mut head = [0u8; 16];
        self.s
            .read_exact(&mut head)
            .map_err(|e| format!("the bus closed the connection ({e})"))?;
        let n = msg_len(&head).ok_or("a message from the bus this client cannot read")?;
        let mut m = head.to_vec();
        m.resize(n, 0);
        self.s
            .read_exact(&mut m[16..])
            .map_err(|e| format!("the bus closed the connection ({e})"))?;
        parse(&m)
            .map(Some)
            .ok_or_else(|| "a message from the bus this client cannot read".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A message as a bus would send it: a reply or a signal, from the parts call_bytes takes,
    /// re-labelled (kind, sender, reply serial) the way parse reads them.
    fn as_from(kind: u8, sender: &str, reply: Option<u32>, m: &[u8]) -> Msg {
        let mut msg = parse(m).expect("parses");
        msg.kind = kind;
        msg.sender = sender.into();
        msg.reply_serial = reply;
        msg
    }

    // #598: Notify's call, marshalled as the spec lays it out, read back the same: every argument
    // where it should be (the padding before the array of hints, the variant's signature).
    #[test]
    fn notify_marshalled_and_read_back() {
        let args = [
            Arg::S("omabox".into()),
            Arg::U(7),
            Arg::S(String::new()),
            Arg::S("omabox: box b1 asks".into()),
            Arg::S("Sign in &lt;here&gt;".into()),
            Arg::Strs(vec!["open".into(), "Open the box".into()]),
            Arg::ByteHints(vec![("urgency".into(), 1)]),
            Arg::I(0),
        ];
        let m = call_bytes(
            3,
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
            "Notify",
            &args,
        );
        assert_eq!(
            &m[..4],
            b"l\x01\x00\x01",
            "little-endian, a call, version 1"
        );
        let msg = parse(&m).expect("parses");
        assert_eq!(msg.serial, 3);
        assert_eq!(msg.member, "Notify");
        assert_eq!(msg.interface, "org.freedesktop.Notifications");
        assert_eq!(msg.path, "/org/freedesktop/Notifications");
        assert_eq!(msg.sig, "susssasa{sv}i");
        // (a{sv} and i are not decode's: the strings before them are, in place)
        let mut r = R {
            b: &msg.body,
            at: 0,
            be: false,
        };
        assert_eq!(r.s().as_deref(), Some("omabox"));
        assert_eq!(r.u(), Some(7));
        assert_eq!(r.s().as_deref(), Some(""));
        assert_eq!(r.s().as_deref(), Some("omabox: box b1 asks"));
        assert_eq!(r.s().as_deref(), Some("Sign in &lt;here&gt;"));
        let n = r.u().unwrap();
        assert_eq!(
            n,
            4 + 5 + 3 + 4 + 13,
            "two strings, their lengths and NULs, the second 4-aligned"
        );
        assert_eq!(r.s().as_deref(), Some("open"));
        assert_eq!(r.s().as_deref(), Some("Open the box"));
        let hints = r.u().unwrap();
        r.align(8).unwrap();
        assert_eq!(r.s().as_deref(), Some("urgency"));
        assert_eq!(r.g().as_deref(), Some("y"));
        assert_eq!(r.y(), Some(1));
        assert_eq!(hints, 4 + 8 + 3 + 1, "one entry: key, signature, byte");
        assert_eq!(r.u(), Some(0), "expire_timeout");
        assert_eq!(r.at, msg.body.len(), "nothing after");
    }

    // The signals ask listens for, and a reply's values, decoded; what decode cannot read is None.
    #[test]
    fn values_decoded() {
        let sig = |member: &str, args: &[Arg]| {
            as_from(
                SIGNAL,
                ":1.5",
                None,
                &call_bytes(9, "", "/org/freedesktop/Notifications", "x", member, args),
            )
        };
        let a = sig("ActionInvoked", &[Arg::U(12), Arg::S("open".into())]);
        assert_eq!(a.sig, "us");
        assert_eq!(a.values(), Some(vec![Val::U(12), Val::S("open".into())]));
        let c = sig("NotificationClosed", &[Arg::U(12), Arg::U(2)]);
        assert_eq!(c.values(), Some(vec![Val::U(12), Val::U(2)]));
        let caps = sig("x", &[Arg::Strs(vec!["body".into(), "actions".into()])]);
        assert_eq!(
            caps.values(),
            Some(vec![Val::Strs(vec!["body".into(), "actions".into()])])
        );
        let empty = sig("x", &[Arg::Strs(vec![])]);
        assert_eq!(empty.values(), Some(vec![Val::Strs(vec![])]));
        // (a dict, a truncated body, a string with no NUL: not read)
        let hints = sig("x", &[Arg::ByteHints(vec![("a".into(), 1)])]);
        assert_eq!(hints.values(), None);
        let mut cut = a.clone();
        cut.body.truncate(6);
        assert_eq!(cut.values(), None);
        assert_eq!(decode("s", b"\x01\0\0\0ab", false), None);
        assert_eq!(decode("s", b"\x01\0\0\0\xff\0", false), None, "no UTF-8");
        // Big-endian, as another client's message may come.
        assert_eq!(decode("u", &[0, 0, 0, 5], true), Some(vec![Val::U(5)]));
    }

    // A message's length from its fixed header, the cap, and an error's text.
    #[test]
    fn lengths_and_errors() {
        let m = call_bytes(1, "d", "/p", "i", "M", &[Arg::S("hi".into())]);
        let head: [u8; 16] = m[..16].try_into().unwrap();
        assert_eq!(msg_len(&head), Some(m.len()));
        let mut big = head;
        big[4..8].copy_from_slice(&(2u32 << 20).to_le_bytes());
        assert_eq!(msg_len(&big), None, "past MAX_MSG");
        let mut junk = head;
        junk[0] = b'x';
        assert_eq!(msg_len(&junk), None);
        let e = Msg {
            error_name: "org.freedesktop.DBus.Error.NameHasNoOwner".into(),
            sig: "s".into(),
            body: {
                let mut w = W::default();
                w.s("no one");
                w.0
            },
            ..Msg::default()
        };
        assert_eq!(
            e.error_text(),
            "org.freedesktop.DBus.Error.NameHasNoOwner: no one"
        );
    }
}
