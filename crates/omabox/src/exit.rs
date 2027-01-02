//! Exit codes and messages, one meaning in every command (#273; `omabox help exit-codes`): 1 a
//! command that ran and failed, 2 one called wrong (a usage error), 124 not in time, 125 run's own
//! failure. DIE_RC: the exit code of every refusal when set (2 under `check`, 125 under `run`).
//! PARSING: true while the command line is read (until `parsed` or select_box), when a refusal is a
//! usage error: exit 2, and where the command's options are.

use std::io::Write;

/// How a command ends: its exit code, its words said already.
#[derive(Debug, PartialEq, Eq)]
pub struct Exit(pub u8);

pub type Res<T> = Result<T, Exit>;

/// The bytes of each part, one after the other: a message from names, paths and words.
#[macro_export]
macro_rules! cat {
    ($($p:expr),* $(,)?) => {{
        let mut v: Vec<u8> = Vec::new();
        $( v.extend_from_slice(AsRef::<[u8]>::as_ref(&$p)); )*
        v
    }};
}

thread_local! {
    /// This thread's words held back (muted): `( ... ) 2>/dev/null` for one helper's refusals,
    /// without moving fd 2, which other threads and an exec would see.
    static MUTE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// What this thread says while overheard runs: kept for the caller, not printed.
    static KEPT: std::cell::RefCell<Option<Vec<Vec<u8>>>> = const { std::cell::RefCell::new(None) };
}

/// F's result and the lines it said (without `omabox: `), none of them printed: for a failure that
/// is part of a command's own answer, not its end (press's read after the input went out, #602).
pub fn overheard<T>(f: impl FnOnce() -> T) -> (T, Vec<Vec<u8>>) {
    let was = KEPT.with(|k| k.replace(Some(Vec::new())));
    let r = f();
    let got = KEPT.with(|k| k.replace(was)).unwrap_or_default();
    (r, got)
}

/// F with what it says held back (say's lines, its refusals' words), on this thread only.
pub fn muted<T>(f: impl FnOnce() -> T) -> T {
    let was = MUTE.with(|m| m.replace(true));
    let r = f();
    MUTE.with(|m| m.set(was));
    r
}

/// Whether this thread's words are held back (inside muted).
pub fn is_muted() -> bool {
    MUTE.with(std::cell::Cell::get)
}

/// The last line `say` said (a command's error line, for its command log: #447).
static LAST_SAID: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

pub fn last_said() -> Vec<u8> {
    LAST_SAID.lock().map(|l| l.clone()).unwrap_or_default()
}

/// --json asked (#547): an error that escapes prints one object on stdout, unless the command's own
/// document went out first.
static JSON_ERRORS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Whether out wrote anything on stdout (the command's own document, a wait's answer).
static WROTE_OUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The refusal's code (no_box, no_window...), set by the site that refuses: `failed` when none.
static CODE: std::sync::Mutex<&'static str> = std::sync::Mutex::new("");
/// An input command's (keys, click, scroll, drag) delivery: 0 not one, 1 nothing sent yet, 2 sent.
static INPUT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// --json was asked of this call: its errors go on stdout as JSON too.
pub fn json_errors() {
    JSON_ERRORS.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The command's stdout was written by other means than out (a stream of lines of its own).
pub fn wrote_out() {
    WROTE_OUT.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The code of the refusal that follows: what an agent branches on (`{"error": {"code": ...}}`).
pub fn code(c: &'static str) {
    if let Ok(mut l) = CODE.lock() {
        *l = c;
    }
}

/// This call sends input (keys, click, scroll, drag): its errors say whether any went out.
pub fn input_command() {
    let _ = INPUT.compare_exchange(
        0,
        1,
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// The input is about to go out: from here a failure may have delivered some of it.
pub fn input_sent() {
    let _ = INPUT.compare_exchange(
        1,
        2,
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// An input command's refusal before anything went out: " (nothing sent)", for its line.
fn nothing_sent() -> &'static str {
    if INPUT.load(std::sync::atomic::Ordering::Relaxed) == 1 {
        " (nothing sent)"
    } else {
        ""
    }
}

/// A refusal with an exit code of its own (lend's LENT_RC, #591): said as die says it, "(nothing
/// sent)" too for an input command that sent nothing yet.
pub fn refuse_rc(rc: u8, m: impl AsRef<[u8]>) -> Exit {
    say(cat!(m, nothing_sent()));
    Exit(rc)
}

/// The hint in a line: its last parenthesised part, when that names something to run (`omabox
/// ...`, `--option`) or a way out (`start`, `clear`, `try`).
fn hint_of(line: &str) -> Option<String> {
    let l = line.strip_suffix(" (nothing sent)").unwrap_or(line);
    let l = l.strip_suffix(')')?;
    let mut depth = 0usize;
    let mut open = None;
    for (i, c) in l.char_indices().rev() {
        match c {
            ')' => depth += 1,
            '(' if depth == 0 => {
                open = Some(i);
                break;
            }
            '(' => depth -= 1,
            _ => {}
        }
    }
    let h = l[open? + 1..].trim();
    let useful = h.contains("omabox ")
        || h.contains(" --")
        || h.starts_with("--")
        || ["start", "clear", "try", "use", "run", "pass", "give", "add"]
            .iter()
            .any(|w| h.starts_with(w));
    useful.then(|| h.to_owned())
}

/// The error object an escaping exit RC prints under --json: `{"error": {exit, code, message,
/// hint}}` (and `delivered, retry` for an input command); None when --json was not asked, the exit
/// is 0, or the command's own document went out.
pub fn error_json(rc: u8) -> Option<String> {
    use std::sync::atomic::Ordering::Relaxed;
    if rc == 0 || !JSON_ERRORS.load(Relaxed) || WROTE_OUT.load(Relaxed) {
        return None;
    }
    Some(error_object(
        rc,
        CODE.lock().map(|c| *c).unwrap_or(""),
        &last_said(),
        INPUT.load(Relaxed),
    ))
}

fn error_object(rc: u8, code: &str, said: &[u8], input: u8) -> String {
    let line = String::from_utf8_lossy(said);
    let line = line.trim_end_matches('\n');
    let message = line.strip_prefix("omabox: ").unwrap_or(line);
    let code = match (code, rc) {
        ("", 2) => "usage",
        ("", 124) => "timeout",
        ("", _) => "failed",
        (c, _) => c,
    };
    let mut e = serde_json::json!({
        "exit": rc,
        "code": code,
        "message": message,
        "hint": hint_of(message),
    });
    if input != 0 {
        let sent = input == 2;
        e["delivered"] = (if sent { "sent" } else { "none" }).into();
        e["retry"] = (if sent { "unsafe" } else { "safe" }).into();
    }
    let mut s = serde_json::json!({ "error": e }).to_string();
    s.push('\n');
    s
}

/// `say`: one line on stderr.
pub fn say(m: impl AsRef<[u8]>) {
    if MUTE.with(std::cell::Cell::get) {
        return;
    }
    let m = crate::hide::message(m.as_ref());
    let kept = KEPT.with(|k| k.borrow_mut().as_mut().map(|v| v.push(m.clone())));
    if kept.is_some() {
        return;
    }
    let mut line = b"omabox: ".to_vec();
    line.extend_from_slice(&m);
    line.push(b'\n');
    if let Ok(mut l) = LAST_SAID.lock() {
        l.clone_from(&line);
    }
    #[cfg(test)]
    if HEARD.with(|h| h.borrow_mut().as_mut().map(|h| h.extend_from_slice(&line))) == Some(()) {
        return;
    }
    let _ = std::io::stderr().write_all(&line);
}

#[cfg(test)]
thread_local! {
    /// This test thread's said lines, while heard runs.
    static HEARD: std::cell::RefCell<Option<Vec<u8>>> = const { std::cell::RefCell::new(None) };
    /// Whether out's lines are heard too (heard_all).
    static HEAR_OUT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether this test thread hears out's lines (heard_all): what a `>/dev/null` around a helper
/// leaves to the hearing instead of moving fd 1, which every test thread shares.
#[cfg(test)]
pub fn hearing_out() -> bool {
    HEAR_OUT.with(std::cell::Cell::get)
}

/// F's result and the lines it said (say's, its refusals' words), as `2>&1` gave the suite; on this
/// thread only.
#[cfg(test)]
pub fn heard<T>(f: impl FnOnce() -> T) -> (T, String) {
    let was = HEARD.with(|h| h.replace(Some(Vec::new())));
    let r = f();
    let got = HEARD.with(|h| h.replace(was)).unwrap_or_default();
    (r, String::from_utf8_lossy(&got).into_owned())
}

/// heard, out's lines too, in the order said: what `2>&1` gave the suite of a helper that prints.
#[cfg(test)]
pub fn heard_all<T>(f: impl FnOnce() -> T) -> (T, String) {
    let was = HEAR_OUT.with(|h| h.replace(true));
    let r = heard(f);
    HEAR_OUT.with(|h| h.set(was));
    r
}

/// What bash's globals hold for one call: the refusal conventions and the box selected.
#[derive(Clone)]
pub struct Ctx {
    pub parsing: bool,
    pub die_rc: Option<u8>,
    /// MAIN_CMD: the command asked for.
    pub main_cmd: Vec<u8>,
    /// BOXES: $XDG_RUNTIME_DIR/omabox, as written.
    pub boxes: Vec<u8>,
    /// NAME and D (the box dir), set by select_box.
    pub name: Vec<u8>,
    pub d: Vec<u8>,
    /// NAME_DERIVED: the name came from default_name, not from the caller.
    pub name_derived: bool,
    /// FELL_BACK: no box had that name, and the agent's one box was taken instead (#686).
    pub fell_back: bool,
    /// PASS (run --pass): the caller's variables for the command, by name.
    pub pass: Vec<Vec<u8>>,
    /// ENVKV (run --env-file, then --env): KEY=VAL entries for the command, before --pass's.
    pub envkv: Vec<Vec<u8>>,
    /// BOX_GONE_SAID: a box that went down while a command entered it was said so (ns_said).
    pub box_gone_said: bool,
}

impl Ctx {
    pub fn new(main_cmd: &[u8], boxes: Vec<u8>) -> Ctx {
        Ctx {
            parsing: true,
            die_rc: None,
            main_cmd: main_cmd.to_vec(),
            boxes,
            name: Vec::new(),
            d: Vec::new(),
            name_derived: false,
            fell_back: false,
            pass: Vec::new(),
            envkv: Vec::new(),
            box_gone_said: false,
        }
    }

    /// `${MAIN_CMD:+$MAIN_CMD: }`.
    pub fn label(&self) -> Vec<u8> {
        if self.main_cmd.is_empty() {
            Vec::new()
        } else {
            cat!(self.main_cmd, ": ")
        }
    }

    /// die: a refusal; a usage error while the command line is read.
    pub fn die(&self, m: impl AsRef<[u8]>) -> Exit {
        if self.parsing {
            return self.usage_die(m);
        }
        say(cat!(m, nothing_sent()));
        Exit(self.die_rc.unwrap_or(1))
    }

    /// A usage error: exit 2 (run's 125), the message followed by where the command's options are.
    pub fn usage_die(&self, m: impl AsRef<[u8]>) -> Exit {
        let mut m = m.as_ref().to_vec();
        if !contains(&m, b"omabox help") && !contains(&m, b"--help") {
            m.extend_from_slice(b" (omabox help");
            if !self.main_cmd.is_empty() {
                m.push(b' ');
                m.extend_from_slice(&self.main_cmd);
            }
            m.push(b')');
        }
        say(m);
        Exit(self.die_rc.unwrap_or(2))
    }

    /// deprecated OLD NEW (#287): the one helper every deprecation warning goes through, `omabox:
    /// deprecated: OLD: write NEW (refused in X.Y)`, the next minor release of the one this was
    /// built from; OMABOX_STRICT=1 refuses the form at once (usage_die).
    pub fn deprecated(&self, old: &[u8], new: &[u8]) -> Res<()> {
        const VERSION: &str = include_str!("../../../VERSION");
        let mut p = VERSION.trim().split('.');
        let v = match (
            p.next().map(str::parse::<u64>),
            p.next().map(str::parse::<u64>),
        ) {
            (Some(Ok(a)), Some(Ok(b))) => format!("{a}.{}", b + 1),
            _ => "the next minor release".to_string(),
        };
        if crate::shell::env_or_empty("OMABOX_STRICT") == b"1" {
            return Err(self.usage_die(crate::cat!(
                "deprecated: ",
                old,
                ": write ",
                new,
                " (refused now: OMABOX_STRICT=1)"
            )));
        }
        say(crate::cat!(
            "deprecated: ",
            old,
            ": write ",
            new,
            format!(" (refused in {v})")
        ));
        Ok(())
    }

    /// The lines of LOG that deprecated said, each once, without `omabox: `.
    pub fn deprecated_said(log: &[u8]) -> Vec<Vec<u8>> {
        let mut v: Vec<Vec<u8>> = Vec::new();
        for l in log.split(|&c| c == b'\n') {
            if l.starts_with(b"omabox: deprecated: ") {
                let l = crate::shell::cut_line(&l[b"omabox: ".len()..], 200).to_vec();
                if !v.contains(&l) {
                    v.push(l);
                }
            }
        }
        v
    }

    /// Exit as die would, for a refusal a helper has said already.
    pub fn refused(&self) -> Exit {
        match self.die_rc {
            Some(rc) => Exit(rc),
            None if self.parsing => Exit(2),
            None => Exit(1),
        }
    }

    /// The command line read: refusals from here are failures (1), not usage errors.
    pub fn parsed(&mut self) {
        self.parsing = false;
    }

    /// `$D/REL`.
    pub fn at(&self, rel: &str) -> std::path::PathBuf {
        crate::shell::path(&cat!(self.d, "/", rel))
    }

    /// `$BOXES/REL`.
    pub fn in_boxes(&self, rel: impl AsRef<[u8]>) -> std::path::PathBuf {
        crate::shell::path(&cat!(self.boxes, "/", rel))
    }

    /// W is the name of a box there is (up or down with its folder left).
    pub fn names_box(&self, w: &[u8]) -> bool {
        crate::shell::re_match("^[A-Za-z0-9][A-Za-z0-9_.-]{0,39}$", w) && self.in_boxes(w).is_dir()
    }
}

/// omarchy_too_old WHAT INSTALLED (#312): why an Omarchy box cannot run on WHAT (as
/// install::omarchy_before_45 names it): omabox needs Omarchy 4.5 or later since the first release
/// after 2026-12-04, a month after 4.5 reached Omarchy's stable channel; for the installed one (not
/// an --omarchy tree), how to update it. up refuses with it, setup says it.
pub fn omarchy_too_old(what: &[u8], installed: bool) -> Vec<u8> {
    crate::cat!(
        what,
        ": omabox needs Omarchy 4.5 or later for an Omarchy box",
        if installed {
            " (omarchy update brings it; --desktop plain runs without it)"
        } else {
            ""
        }
    )
}

pub fn contains(hay: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || hay.windows(needle.len()).any(|w| w == needle)
}

/// Lines on stdout. A write that fails (stdout closed) ends the command, 1, as bash's echo under
/// set -e does.
pub fn out(v: impl AsRef<[u8]>) -> Res<()> {
    #[cfg(test)]
    if hearing_out()
        && HEARD.with(|h| {
            h.borrow_mut()
                .as_mut()
                .map(|h| h.extend_from_slice(v.as_ref()))
        }) == Some(())
    {
        return Ok(());
    }
    if !v.as_ref().is_empty() {
        wrote_out();
    }
    let mut o = std::io::stdout().lock();
    o.write_all(v.as_ref())
        .and_then(|()| o.flush())
        .map_err(|_| Exit(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        let mut c = Ctx::new(b"path", b"/x".to_vec());
        assert_eq!(c.die("a"), Exit(2));
        assert_eq!(c.refused(), Exit(2));
        c.parsed();
        assert_eq!(c.die("a"), Exit(1));
        assert_eq!(c.usage_die("a"), Exit(2));
        c.die_rc = Some(125);
        assert_eq!(c.die("a"), Exit(125));
        assert_eq!(c.refused(), Exit(125));
    }

    // t_unit_deprecated (#287): one line on stderr, naming the new form and the release that
    // refuses it; OMABOX_STRICT=1 refuses it at once (2, or run's own failure).
    #[test]
    fn deprecated_as_bash() {
        let v = include_str!("../../../VERSION");
        let mut p = v.trim().split('.');
        let (a, b): (u64, u64) = (
            p.next().unwrap().parse().unwrap(),
            p.next().unwrap().parse().unwrap(),
        );
        let next = format!("{a}.{}", b + 1);
        let mut ctx = Ctx::new(b"up", Vec::new());
        let dep = |ctx: &Ctx, strict: Option<&str>| {
            heard(|| {
                crate::shell::with_env(&[("OMABOX_STRICT", strict)], || {
                    ctx.deprecated(b"up --old", b"up --new")
                })
            })
        };
        let (r, said) = dep(&ctx, None);
        assert!(r.is_ok());
        assert_eq!(
            said,
            format!("omabox: deprecated: up --old: write up --new (refused in {next})\n"),
            "deprecated: one line on stderr, naming the new form and the release that refuses it; then read"
        );
        assert!(
            dep(&ctx, Some("0")).0.is_ok(),
            "...OMABOX_STRICT=0: the same"
        );
        let (r, said) = dep(&ctx, Some("1"));
        assert_eq!(
            (r.err().map(|e| e.0), said.as_str()),
            (
                Some(2),
                "omabox: deprecated: up --old: write up --new (refused now: OMABOX_STRICT=1) (omabox help up)\n"
            ),
            "...OMABOX_STRICT=1: refused at once, exit 2, nothing read"
        );
        ctx.die_rc = Some(125);
        assert_eq!(
            dep(&ctx, Some("1")).0.err().map(|e| e.0),
            Some(125),
            "...under run: run's own failure, 125"
        );
    }

    // #312: an Omarchy before 4.5 named, the installed one with how to update it or go plain, an
    // --omarchy tree without.
    #[test]
    fn omarchy_too_old_line() {
        assert_eq!(
            omarchy_too_old(b"Omarchy 4.0.6-1", true),
            b"Omarchy 4.0.6-1: omabox needs Omarchy 4.5 or later for an Omarchy box (omarchy update brings it; --desktop plain runs without it)"
        );
        assert_eq!(
            omarchy_too_old(b"--omarchy /t (an Omarchy before 4.5)", false),
            b"--omarchy /t (an Omarchy before 4.5): omabox needs Omarchy 4.5 or later for an Omarchy box"
        );
    }

    // #547: the object an escaping exit prints under --json; delivered and retry for an input
    // command; the hint a line's last parenthesised way out.
    #[test]
    fn error_objects() {
        let o = |rc, code, said: &str, input| -> serde_json::Value {
            serde_json::from_str(&error_object(rc, code, said.as_bytes(), input)).unwrap()
        };
        assert_eq!(
            o(
                1,
                "no_box",
                "omabox: no box 'x' is up (start one with: omabox up x)\n",
                0
            ),
            serde_json::json!({"error": {"exit": 1, "code": "no_box",
                "message": "no box 'x' is up (start one with: omabox up x)",
                "hint": "start one with: omabox up x"}}),
            "a refusal: its code, its line, the way out as the hint"
        );
        assert_eq!(
            o(
                2,
                "",
                "omabox: windows: unknown option --x (omabox help windows)\n",
                0
            )["error"]["code"],
            "usage",
            "...no code set: usage for 2"
        );
        assert_eq!(
            o(124, "", "omabox: late\n", 0)["error"]["code"],
            "timeout",
            "...timeout for 124"
        );
        assert_eq!(
            o(1, "", "omabox: odd\n", 0)["error"]["code"],
            "failed",
            "...failed otherwise"
        );
        assert_eq!(
            o(1, "", "omabox: odd\n", 0)["error"]["hint"],
            serde_json::Value::Null,
            "...no hint"
        );
        let e = &o(
            2,
            "no_window",
            "omabox: no window matches 'a'; the box's windows:\n",
            1,
        )["error"];
        assert_eq!(
            (e["delivered"].as_str(), e["retry"].as_str()),
            (Some("none"), Some("safe")),
            "an input command refused before sending: none delivered, safe to retry"
        );
        let e = &o(1, "", "omabox: the pointer tool failed\n", 2)["error"];
        assert_eq!(
            (e["delivered"].as_str(), e["retry"].as_str()),
            (Some("sent"), Some("unsafe")),
            "...once the tool ran: sent, never safe to resend"
        );
        assert_eq!(
            hint_of("no box 'x' is up (start one with: omabox up x) (nothing sent)").as_deref(),
            Some("start one with: omabox up x"),
            "the hint past (nothing sent)"
        );
        assert_eq!(
            hint_of("box 'x' did not list its windows (is it going down?)"),
            None,
            "...a question is no hint"
        );
        assert_eq!(
            hint_of("tree: w (a (nested) one; --depth 3 shows more)").as_deref(),
            Some("a (nested) one; --depth 3 shows more"),
            "...nested parentheses kept"
        );
    }
}
