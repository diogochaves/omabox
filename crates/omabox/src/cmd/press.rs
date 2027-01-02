//! `omabox press [-b NAME] N|NAME [--window SEL | --layer SEL] [--role ROLE] [--pointer]
//! [--no-changes] [--shot [FILE]] [--after DURATION] [--json]` (#597 step 4, NOTES finding 929): one control pressed, by the number
//! `omabox controls` gave it or by its name, and what the press changed in its window.
//!
//! - A number names one control in one window (crate::controls, rule 10): its window is read again
//!   and the number refused (exit 3) when that window no longer lists it as it was printed.
//! - A name is looked up in the window (--window/--layer, else the active one), read now: exact, or
//!   the one control whose name starts with it, to the end of a word (#703); several are listed (exit 3). A word of digits is the
//!   number while that number is live, and ambiguous (exit 3) when another control is named so too.
//! - The press goes by the control's action or its list's Selection (omabox-tree --act press, rules
//!   2-5), else by the pointer at the middle of the part that shows (#609) as `click --window` sends it (a check box with no action,
//!   a layer's text item, or --pointer); a disabled control, a slider and a spin button are refused.
//! - --text TEXT (or `-`: omabox's stdin) fills a field or chooses a combo box's option, --enter types
//!   Return into a field once it says it is focused (#597 step 5, rules 6-8): `text`.
//! - Then (rule 11) the screen is let settle as --wait does, the window read again, and the
//!   difference said by number: new, changed, gone, how many unchanged (a change of focus alone is
//!   none); the texts beside them that changed (#701, crate::texts); a window the app opened since, with its whole listing: `focus moved to` it, or `opened,
//!   not focused` (#649); with none, `focus moved to` a window of the box that took the focus, so too;
//!   `closed` when the window is gone, and `focus now on` the window that has it then. The last line is
//!   the verdict: how much changed, or that nothing did, on the screen either.
//! - Once the input went out its first line is always the answer's (#602): a window that cannot be
//!   listed after it (a page with no controls, a busy app) is `not listed after the press: WHY`, and
//!   exit 0, since what was asked for was done.

mod text;

use crate::args::{optarg, unexpected, unknown_opt};
use crate::boxes::need_box;
use crate::cat;
use crate::cmd::click;
use crate::cmd::controls as cc;
use crate::cmd::shot_after::ShotAfter;
use crate::cmd::tree::{self, Reading};
use crate::controls::{self, Changed, Diff, Entry, Kind, Lookup, Numbered};
use crate::exit::{Ctx, Exit, Res, out, say};
use crate::hide::Hide;
use crate::hypr::hypr_json;
use crate::select::select_box;
use crate::settle::Settle;
use crate::shell::strip_nl;
use crate::shellnote::shell_note;
use crate::texts::{self, Text};
use crate::win::{box_windows, jq_r, win_select};
use serde_json::{Value, json};

/// What the command line asked.
struct Opts {
    name: Vec<u8>,
    sels: Vec<Vec<u8>>,
    layer: Vec<u8>,
    role: Option<String>,
    pointer: bool,
    no_changes: bool,
    json: bool,
    word: String,
    /// --name: the word is a name, never a number.
    named: bool,
    /// --text: what to fill or choose; read from omabox's stdin for `-` (`stdin`).
    text: Option<Vec<u8>>,
    stdin: bool,
    enter: bool,
    /// --shot and --after (in place of the settling).
    sa: ShotAfter,
    /// The text given on stdin, never said (#604); None for one on the command line.
    hide: Option<Hide>,
}

impl Opts {
    /// X as it may be printed: INTO, the control the text goes into (a field's value is then hidden
    /// whatever it is; a combo box's is one of its options).
    fn seen(&self, x: &Numbered, into: bool) -> Numbered {
        match &self.hide {
            Some(h) => h.control(x, into && controls::is_field(&x.c.role)),
            None => x.clone(),
        }
    }

    /// A window in words, as they may be printed (its title may hold the text).
    fn title(&self, w: String) -> String {
        match &self.hide {
            Some(h) => h.line(&w),
            None => w,
        }
    }

    /// Whether a text a window shows is hidden in what a press of T says (#701): what was given on stdin,
    /// or went into a password field.
    fn hides(&self, t: &Numbered) -> Box<dyn Fn(&str) -> bool + '_> {
        if let Some(h) = &self.hide {
            return Box::new(|s| h.text(s));
        }
        match &self.text {
            Some(v) if t.c.role == "password text" => {
                let h = Hide::new(&String::from_utf8_lossy(v));
                Box::new(move |s| h.text(s))
            }
            _ => Box::new(|_| false),
        }
    }
}

/// The most --text - reads from stdin, as the helper takes (1 MiB).
const TEXT_MAX: usize = 1 << 20;

/// A --text value as it is used: UTF-8 with no NUL (the keyboard tool's values end at one); from
/// stdin, one final newline dropped (`echo`'s, a heredoc's). Err: why not.
fn text_value(v: &[u8], from_stdin: bool) -> Result<Vec<u8>, &'static str> {
    let mut v = v.to_vec();
    if from_stdin && v.last() == Some(&b'\n') {
        v.pop();
        if v.last() == Some(&b'\r') {
            v.pop();
        }
    }
    if v.len() > TEXT_MAX {
        return Err("is over 1 MiB");
    }
    if v.contains(&0) || std::str::from_utf8(&v).is_err() {
        return Err("is not UTF-8 text (or holds a NUL)");
    }
    Ok(v)
}

/// The command line read; None for `--help` (said).
fn parse(ctx: &Ctx, args: &[Vec<u8>]) -> Res<Option<Opts>> {
    let mut o = Opts {
        name: Vec::new(),
        sels: Vec::new(),
        layer: Vec::new(),
        role: None,
        pointer: false,
        no_changes: false,
        json: false,
        word: String::new(),
        named: false,
        text: None,
        stdin: false,
        enter: false,
        sa: ShotAfter::new("press"),
        hide: None,
    };
    let mut word: Option<Vec<u8>> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let v = args.get(i + 1);
        match a.as_slice() {
            b"-b" | b"--box" => {
                optarg(ctx, a, v)?;
                o.name = args[i + 1].clone();
                i += 1;
            }
            b"-w" | b"--window" => {
                optarg(ctx, a, v)?;
                o.sels.push(args[i + 1].clone());
                i += 1;
            }
            b"--active" => o.sels.push(b"active".to_vec()),
            b"-l" | b"--layer" => {
                optarg(ctx, a, v)?;
                o.layer = args[i + 1].clone();
                i += 1;
            }
            b"--role" => {
                optarg(ctx, a, v)?;
                o.role = Some(String::from_utf8_lossy(&args[i + 1]).into_owned());
                i += 1;
            }
            b"--pointer" => o.pointer = true,
            b"--name" => {
                optarg(ctx, a, v)?;
                if word.is_some() {
                    return Err(ctx.usage_die("press: one control: --name NAME, or N or NAME"));
                }
                word = Some(args[i + 1].clone());
                o.named = true;
                i += 1;
            }
            b"--text" => {
                optarg(ctx, a, v)?;
                o.stdin = args[i + 1] == b"-";
                o.text = Some(args[i + 1].clone());
                i += 1;
            }
            b"--enter" => o.enter = true,
            b"--no-changes" => o.no_changes = true,
            b"--shot" | b"--after" | b"--fit" => i += o.sa.opt(ctx, &args[i..])? - 1,
            b"--json" => o.json = true,
            b"-h" | b"--help" => {
                crate::args::usage("press")?;
                return Ok(None);
            }
            _ if a.starts_with(b"-") && a.len() > 1 => return Err(unknown_opt(ctx, "press", a)),
            _ if word.is_some() => {
                return Err(unexpected(
                    ctx,
                    "press",
                    a,
                    "(one control: its number, or its name in quotes when it has spaces)",
                ));
            }
            _ => word = Some(a.clone()),
        }
        i += 1;
    }
    let Some(w) = word.filter(|w| !w.trim_ascii().is_empty()) else {
        return Err(ctx.usage_die(
            "press: which control? its number (omabox controls lists them) or its name",
        ));
    };
    o.word = String::from_utf8_lossy(&w).into_owned();
    if !o.layer.is_empty() && !o.sels.is_empty() {
        return Err(ctx.usage_die("press: --window or --layer, not both"));
    }
    if o.text.is_some() || o.enter {
        if o.pointer {
            return Err(ctx.usage_die(
                "press: --pointer presses; --text and --enter focus a field by the pointer themselves where they must",
            ));
        }
        if !o.layer.is_empty() {
            return Err(ctx.usage_die(
                "press: --text and --enter are for a window's field: on a layer, click it and type (omabox keys)",
            ));
        }
    }
    if o.stdin {
        use std::io::Read;
        let mut b = Vec::new();
        let _ = std::io::stdin()
            .take(TEXT_MAX as u64 + 3)
            .read_to_end(&mut b);
        o.text = Some(b);
    }
    if let Some(t) = o.text.take() {
        match text_value(&t, o.stdin) {
            Ok(t) => {
                if o.stdin {
                    let s = String::from_utf8_lossy(&t);
                    crate::hide::in_messages(&s);
                    o.hide = Some(Hide::new(&s));
                }
                o.text = Some(t);
            }
            Err(why) => {
                let w = if o.stdin {
                    "--text - (stdin)"
                } else {
                    "--text"
                };
                return Err(ctx.usage_die(format!("press: {w} {why}")));
            }
        }
    }
    Ok(Some(o))
}

/// The word as a number, when it is all digits.
fn number_of(word: &str) -> Option<u64> {
    let w = word.trim();
    if w.is_empty() || w.len() > 18 || !w.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    w.parse().ok()
}

/// Whether ROLE (--role, when given) is R, any case.
fn role_ok(role: Option<&str>, r: &str) -> bool {
    role.is_none_or(|x| x.eq_ignore_ascii_case(r))
}

/// The controls of ALL named WORD exactly (any case; ROLE narrows) that are not number N: what a word
/// of digits would name besides the number.
fn named_besides<'a>(
    all: &'a [Numbered],
    word: &str,
    role: Option<&str>,
    n: u64,
) -> Vec<&'a Numbered> {
    let w = word.trim().to_lowercase();
    all.iter()
        .filter(|x| x.n != n && role_ok(role, &x.c.role) && x.c.name.to_lowercase() == w)
        .collect()
}

/// Why a word names no control, once the lookup by name found none either.
#[derive(Debug, PartialEq)]
enum NoneWhy {
    /// No control by that name (and the word is no number).
    Name,
    /// A number given and retired since (or dropped past the file's cap).
    Retired,
    /// A number whose window is gone.
    Closed(String),
    /// A number of another role than --role.
    OtherRole(String),
    /// A number never given in this box.
    Unknown,
}

/// The NoneWhy of WORD: NUMBER (its digits, when it is one), ENTRY its entry (live or not), NEXT the
/// box's next number, UP whether the entry's window is up, ROLE --role.
fn none_why(
    number: Option<u64>,
    entry: Option<&Entry>,
    next: u64,
    up: bool,
    role: Option<&str>,
) -> NoneWhy {
    let Some(n) = number else {
        return NoneWhy::Name;
    };
    match entry {
        Some(e) if e.retired => NoneWhy::Retired,
        Some(e) if !up => NoneWhy::Closed(e.label.clone()),
        Some(e) if !role_ok(role, &e.role) => NoneWhy::OtherRole(e.role.clone()),
        Some(_) => NoneWhy::Name,
        None if n < next => NoneWhy::Retired,
        None => NoneWhy::Unknown,
    }
}

/// What `press` says of NoneWhy WHY for WORD in WHAT (the window read, when one was), HINT the way to
/// list again.
fn none_words(
    why: &NoneWhy,
    word: &str,
    what: &str,
    role: Option<&str>,
    next: u64,
    hint: &str,
) -> String {
    let w = word.trim();
    match why {
        NoneWhy::Name => {
            let r = role.map(|r| format!(" {r}")).unwrap_or_default();
            format!(
                "press: no{r} control named {} in {what}: {hint} lists what is there",
                controls::quote(w)
            )
        }
        NoneWhy::Retired => format!(
            "press: {w} is retired: its control is gone (a number is never given again); {hint} lists what is there now"
        ),
        NoneWhy::Closed(label) => {
            format!("press: {w} was in {label}, which is closed; {hint} lists what is there now")
        }
        NoneWhy::OtherRole(r) => format!(
            "press: {w} is a {r}, not a {}; {hint} lists what is there",
            role.unwrap_or_default()
        ),
        NoneWhy::Unknown => {
            let last = if next > 1 {
                format!(" (the last one given is {})", next - 1)
            } else {
                " (none given yet)".into()
            };
            format!("press: no control is numbered {w} in this box{last}: {hint} numbers them")
        }
    }
}

/// How the press went: by an action (DID as the helper says it: `action click`), by a list's
/// Selection, or by the pointer at AT (the window's coordinates; the screen's for a layer). --text
/// and --enter (`text`): way `fill`, `keys`, `choose` or `enter`, HEAD the first line's words, ENTER
/// when Return was typed after.
#[derive(Debug, Clone, PartialEq, Default)]
struct How {
    way: &'static str,
    did: String,
    answered: bool,
    at: Option<(i64, i64)>,
    head: Option<String>,
    enter: bool,
}

/// What the first line says of Return typed (the real keyboard, its window raised: a visible effect).
const ENTER_WORDS: &str = "Enter typed by the box's keyboard (its window raised)";

/// The answer's first line: `pressed by action click: 12 button "Approve"`, `selected: …`, `clicked
/// at X,Y: …`; an action the app did not answer in time says `(sent, not answered)`. --text and
/// --enter: `filled: …`, `filled by keys: …`, `chose "Green" by selection: …`, `…, then Enter typed
/// by the box's keyboard (its window raised): …`.
fn first_line(h: &How, t: &Numbered) -> String {
    let l = controls::line(t);
    match (&h.head, h.enter) {
        (Some(hd), true) => return format!("{hd}, then {ENTER_WORDS}: {l}"),
        (Some(hd), false) => return format!("{hd}: {l}"),
        (None, true) => return format!("{ENTER_WORDS}: {l}"),
        (None, false) => {}
    }
    match (h.way, h.at) {
        ("pointer", Some((x, y))) => format!("clicked at {x},{y}: {l}"),
        ("select", _) => format!("selected: {l}"),
        _ if !h.answered => format!("pressed by {} (sent, not answered): {l}", h.did),
        _ => format!("pressed by {}: {l}", h.did),
    }
}

/// Whether focus moved to another window of the box: the active one after the press is neither the
/// one acted on nor the one that was active before (a dialog of its own, a window opened).
fn focus_moved(acted: &str, before: &str, after: &str) -> bool {
    !after.is_empty() && after != acted && after != before
}

/// A window of the box, known by the first three: Hyprland gives a closed one's address to the next at
/// once.
#[derive(Clone, Debug)]
struct BoxWin {
    address: String,
    stable_id: String,
    pid: i64,
    /// As Hyprland lists it, for its words: its title may change, and it is the same window.
    raw: Value,
}

impl PartialEq for BoxWin {
    fn eq(&self, o: &Self) -> bool {
        (&self.address, &self.stable_id, self.pid) == (&o.address, &o.stable_id, o.pid)
    }
}

/// The box's windows, in the order Hyprland lists them.
fn windows(ctx: &Ctx) -> Res<Vec<BoxWin>> {
    let v: Vec<Value> = serde_json::from_slice(&box_windows(ctx, None)?).unwrap_or_default();
    let s = |w: &Value, k: &str| w[k].as_str().unwrap_or_default().to_string();
    Ok(v.iter()
        .map(|w| BoxWin {
            address: s(w, "address"),
            stable_id: s(w, "stableId"),
            pid: w["pid"].as_i64().unwrap_or(-1),
            raw: w.clone(),
        })
        .collect())
}

/// The windows the app of PID opened, those of AFTER that were not in BEFORE: the one to list (#649:
/// the ACTIVE one, else the last), and the others in their order (#652).
fn opened<'a>(
    before: &[BoxWin],
    after: &'a [BoxWin],
    pid: i64,
    active: &str,
) -> (Option<&'a BoxWin>, Vec<&'a BoxWin>) {
    let mut new: Vec<&BoxWin> = after
        .iter()
        .filter(|w| w.pid == pid && !before.contains(w))
        .collect();
    let at = new.iter().position(|w| w.address == active);
    let one = at.or(new.len().checked_sub(1)).map(|i| new.remove(i));
    (one, new)
}

/// A window the app opened that is not the one listed (#652): its words (`0x… class "title"`).
struct Other {
    what: String,
    address: String,
}

/// The window focus moved to, or that the app opened (OPENED), with the focus or not: its words
/// (`0x… class "title"`), and its controls when they were read.
struct Focus {
    opened: bool,
    focused: bool,
    what: String,
    address: String,
    controls: Option<Vec<Numbered>>,
    /// Its own words (#701): a message's are often the answer.
    texts: Vec<Text>,
    /// Why that listing was cut short, when it was.
    cut: Option<String>,
}

/// The most controls an answer's text says as new, as changed, as gone, and of a window it lists: the
/// rest is counted (`controls` and --json have them all).
const LINES_MOST: usize = 50;

/// L's first LINES_MOST, and how many more there are.
fn capped<T>(l: &[T]) -> (&[T], usize) {
    let n = l.len().min(LINES_MOST);
    (&l[..n], l.len() - n)
}

/// What the screen did after the press, as the wait for it to settle saw it.
#[derive(Debug, Clone, PartialEq)]
enum Screen {
    /// Nothing, in so long (`2.00s`, and what was left out of it).
    Still(String),
    /// It last changed there (`12,30 80x34`).
    Changed(String),
    /// Not watched (--after), or not to be.
    Unknown,
}

impl Screen {
    fn of(st: &Settle) -> Screen {
        let t = |v: &[u8]| String::from_utf8_lossy(v).into_owned();
        match &st.said {
            Some((_, reason, msg)) if reason == b"nothing" => {
                let m = t(msg);
                Screen::Still(m.strip_prefix("nothing changed in ").unwrap_or(&m).into())
            }
            _ if st.changed_at.is_empty() => Screen::Unknown,
            _ => Screen::Changed(t(&st.changed_at)),
        }
    }

    fn json(&self) -> Value {
        match self {
            Screen::Still(_) => json!({"changed": false, "at": null}),
            Screen::Changed(at) => json!({"changed": true, "at": at}),
            Screen::Unknown => Value::Null,
        }
    }
}

/// N of WHAT, its plural with an s.
fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// What a press answers (rule 11).
struct Answer<'a> {
    how: How,
    control: &'a Numbered,
    /// None: --no-changes, or the window closed.
    diff: Option<Diff<'a>>,
    after: &'a [Numbered],
    /// Why a read was cut short, the one before the press and the one after it (#603): what the
    /// first lacks is not known to be new, what the second lacks not known to be gone.
    cut: (Option<String>, Option<String>),
    /// Why the window could not be read after the press (#602): no difference then.
    unread: Option<String>,
    /// None: not looked at (--no-changes), or the box did not say.
    closed: Option<bool>,
    focus: Option<Focus>,
    /// The app's other new windows. None: not looked at (--no-changes, a layer's control), or the box
    /// did not say.
    others: Option<Vec<Other>>,
    /// What became of the texts beside the controls (#701). None: not compared.
    texts: Option<texts::Diff>,
    screen: Screen,
}

/// A value for a changed line: quoted, or `none`.
fn val(v: &Option<String>) -> String {
    v.as_deref().map_or("none".into(), controls::quote)
}

/// One changed control's line: its number, role and name now, then each part that changed, old →
/// new: `changed: 14 combo box "Blue": name "Red" → "Blue"`.
fn changed_line(ch: &Changed, after: &[Numbered]) -> String {
    let mut l = format!("changed: {}", ch.n);
    if let Some(a) = after.iter().find(|a| a.n == ch.n) {
        l += &format!(" {}", a.c.role);
        if !a.c.name.is_empty() {
            l += &format!(" {}", controls::quote(&a.c.name));
        }
    }
    let mut parts = Vec::new();
    if let Some((o, n)) = &ch.name {
        parts.push(format!(
            "name {} → {}",
            controls::quote(o),
            controls::quote(n)
        ));
    }
    if let Some((o, n)) = &ch.description {
        parts.push(format!("described {} → {}", val(o), val(n)));
    }
    if let Some((o, n)) = &ch.value {
        parts.push(format!("value {} → {}", val(o), val(n)));
    }
    if let Some((o, n)) = &ch.states {
        parts.push(format!("states [{}] → [{}]", o.join(" "), n.join(" ")));
    }
    if let Some((o, n)) = &ch.inside {
        parts.push(format!("in {} → {}", val(o), val(n)));
    }
    format!("{l}: {}", parts.join("; "))
}

/// A gone control's line: its number, role and last name.
fn gone_line(g: &Numbered) -> String {
    let mut l = format!("gone: {} {}", g.n, g.c.role);
    if !g.c.name.is_empty() {
        l += &format!(" {}", controls::quote(&g.c.name));
    }
    l
}

impl Answer<'_> {
    /// The text: the first line, then `closed`, or the difference (`new:`, `changed:`, `gone:`, the texts'
    /// `text:`); then `focus moved to WINDOW:` (or `opened, not focused: WINDOW:`) with its listing and
    /// what it says, and `also opened: WINDOW` for each other window the app opened; last the verdict.
    fn text(&self) -> String {
        let mut v = vec![first_line(&self.how, self.control)];
        if self.closed == Some(true) {
            v.push("closed".into());
        }
        if let Some(d) = &self.diff {
            let (before, after) = &self.cut;
            let more = |v: &mut Vec<String>, what: &str, n: usize| {
                if n > 0 {
                    v.push(format!(
                        "{what}: {n} more (omabox controls lists what is there)"
                    ));
                }
            };
            if before.is_none() {
                let (l, n) = capped(&d.new);
                v.extend(l.iter().map(|x| format!("new: {}", controls::line(x))));
                more(&mut v, "new", n);
            }
            let (l, n) = capped(&d.changed);
            v.extend(l.iter().map(|c| changed_line(c, self.after)));
            more(&mut v, "changed", n);
            if after.is_none() {
                let (l, n) = capped(&d.gone);
                v.extend(l.iter().map(|g| gone_line(g)));
                more(&mut v, "gone", n);
            }
            if let Some(t) = &self.texts {
                v.extend(t.lines());
            }
            v.extend(self.cut_lines());
        }
        let mut listed = false;
        if let Some(f) = &self.focus {
            let how = if f.focused {
                "focus moved to"
            } else {
                "opened, not focused:"
            };
            match &f.controls {
                // (the window acted on is gone: where focus went, one line)
                _ if self.closed == Some(true) && !f.opened => {
                    v.push(format!("focus now on {}", f.what));
                }
                Some(cs) => {
                    listed = true;
                    v.push(format!("{how} {}:", f.what));
                    let (l, n) = capped(cs);
                    v.extend(l.iter().map(controls::line));
                    if n > 0 {
                        v.push(format!(
                            "{n} more controls (omabox controls --window {} lists them)",
                            f.address
                        ));
                    }
                    v.extend(texts::says(&f.texts));
                    if let Some(w) = &f.cut {
                        v.push(format!("read in part: that listing was cut short ({w})"));
                    }
                }
                None => v.push(format!("{how} {} (its controls not read)", f.what)),
            }
        }
        let others = self.others.iter().flatten();
        v.extend(others.map(|w| format!("also opened: {}", w.what)));
        v.extend(self.verdict(listed));
        v.join("\n") + "\n"
    }

    /// The last line, what a caller that keeps only that reads (#685): what changed, counted, or that
    /// nothing did, and how many controls are the same. None: nothing was looked at (--no-changes), or
    /// `closed` said it all (LISTED: a window's listing came after that).
    fn verdict(&self, listed: bool) -> Option<String> {
        if let Some(w) = &self.unread {
            return Some(format!("not listed after the press: {w} ({UNREAD_HINT})"));
        }
        let mut v: Vec<String> = Vec::new();
        if let Some(d) = &self.diff {
            let n =
                |n: usize, what: &str| (n > 0).then(|| format!("{} {what}", count(n, "control")));
            v.extend(n(if self.cut.0.is_some() { 0 } else { d.new.len() }, "new"));
            v.extend(n(d.changed.len(), "changed"));
            v.extend(n(
                if self.cut.1.is_some() {
                    0
                } else {
                    d.gone.len()
                },
                "gone",
            ));
            if let Some(t) = self.texts.as_ref().filter(|t| !t.changes.is_empty()) {
                v.push(format!("{} changed", count(t.changes.len(), "text")));
            }
        } else if self.closed == Some(true) && listed {
            v.push("the window closed".into());
        }
        match &self.focus {
            Some(f) if f.opened => {
                let n = 1 + self.others.as_ref().map_or(0, Vec::len);
                v.push(format!("{} opened", count(n, "window")));
            }
            Some(_) if self.closed != Some(true) => v.push("the focus moved".into()),
            _ => {}
        }
        let Some(d) = &self.diff else {
            return (listed && !v.is_empty()).then(|| v.join(", "));
        };
        let cut = self.cut.0.is_some() || self.cut.1.is_some();
        let mut notes: Vec<String> = Vec::new();
        if v.is_empty() {
            // (what a read cut short did not reach, or no read compared, may have changed)
            let what = match (&self.texts, cut) {
                (_, true) => "no change in the part read",
                (None, _) => "no control changed",
                (Some(_), _) => "no control or text changed",
            };
            v.push(match &self.screen {
                Screen::Still(t) => format!("nothing changed on the screen in {t}"),
                Screen::Changed(at) => format!("{what}; the screen last changed at {at}"),
                Screen::Unknown => what.into(),
            });
        }
        match &self.texts {
            None => notes.push("text not compared: omabox tree".into()),
            Some(t) if t.part > 0 => notes.push(format!(
                "{} compared only in the first 4000 characters",
                count(t.part, "long text")
            )),
            _ => {}
        }
        if cut {
            notes.push("read in part".into());
        }
        let notes = if notes.is_empty() {
            String::new()
        } else {
            format!(" ({})", notes.join("; "))
        };
        Some(format!(
            "{}; {} unchanged{notes}",
            v.join(", "),
            count(d.unchanged, "control")
        ))
    }

    /// What a read cut short leaves unknown, a line for each of the two (none: both whole).
    fn cut_lines(&self) -> Vec<String> {
        let Some(d) = &self.diff else {
            return Vec::new();
        };
        let mut v = Vec::new();
        if let Some(w) = &self.cut.0 {
            v.push(format!(
                "read in part before the press: {} listed now, not known to be new ({w})",
                d.new.len()
            ));
        }
        if let Some(w) = &self.cut.1 {
            v.push(format!(
                "read in part after the press: {} listed before not reached, not known gone ({w})",
                d.gone.len()
            ));
        }
        v
    }

    /// `read` and `read_why` of the --json object: whether the window was read `whole`, in `part` or
    /// not at all (`none`) for the difference (null: no difference asked for, or the window closed),
    /// and what that leaves unknown, or why.
    fn read(&self) -> (Value, Value) {
        if let Some(w) = &self.unread {
            return ("none".into(), w.clone().into());
        }
        let l = self.cut_lines();
        match (&self.diff, l.is_empty()) {
            (None, _) => (Value::Null, Value::Null),
            (Some(_), true) => ("whole".into(), Value::Null),
            (Some(_), false) => ("part".into(), l.join("; ").into()),
        }
    }

    /// The --json object: `how, control, new, changed, gone, unchanged, texts, screen, read, read_why, focus_moved,
    /// opened_not_focused, also_opened, closed` (the difference's keys null with --no-changes, once the window closed or when it was not read; `new` null
    /// too when the read before the press was cut short, `gone` when the one after was).
    fn json(&self) -> Value {
        let pair = |o: Value, n: Value| json!([o, n]);
        let (new, changed, gone, unchanged) = match &self.diff {
            None => (Value::Null, Value::Null, Value::Null, Value::Null),
            Some(d) => (
                Value::from(d.new.iter().map(|x| controls::json_of(x)).collect::<Vec<_>>()),
                Value::from(
                    d.changed
                        .iter()
                        .map(|c| {
                            let a = self.after.iter().find(|a| a.n == c.n);
                            json!({
                                "n": c.n,
                                "role": a.map(|a| a.c.role.clone()),
                                "name": c.name.as_ref().map(|(o, n)| pair(o.clone().into(), n.clone().into())),
                                "description": c.description.as_ref().map(|(o, n)| pair(json!(o), json!(n))),
                                "value": c.value.as_ref().map(|(o, n)| pair(json!(o), json!(n))),
                                "states": c.states.as_ref().map(|(o, n)| pair(json!(o), json!(n))),
                                "in": c.inside.as_ref().map(|(o, n)| pair(json!(o), json!(n))),
                            })
                        })
                        .collect::<Vec<_>>(),
                ),
                Value::from(
                    d.gone
                        .iter()
                        .map(|g| json!({"n": g.n, "role": g.c.role, "name": g.c.name}))
                        .collect::<Vec<_>>(),
                ),
                Value::from(d.unchanged),
            ),
        };
        let new = if self.cut.0.is_some() {
            Value::Null
        } else {
            new
        };
        let gone = if self.cut.1.is_some() {
            Value::Null
        } else {
            gone
        };
        let (read, read_why) = self.read();
        let focus = |focused: bool| {
            let f = self.focus.as_ref().filter(|f| f.focused == focused)?;
            Some(json!({
                "window": f.what,
                "address": f.address,
                "controls": f.controls.as_ref().map(|cs| cs.iter().map(controls::json_of).collect::<Vec<_>>()),
                "texts": f.texts.iter().filter(|t| !t.is_title()).map(Text::json).collect::<Vec<_>>(),
                "whole": f.controls.as_ref().map(|_| f.cut.is_none()),
            }))
        };
        json!({
            "how": {
                "way": self.how.way,
                "did": self.how.did,
                "answered": self.how.answered,
                "at": self.how.at.map(|(x, y)| json!([x, y])),
                "enter": self.how.enter,
            },
            "control": controls::json_of(self.control),
            "new": new,
            "changed": changed,
            "gone": gone,
            "unchanged": unchanged,
            "texts": self.diff.as_ref().and(self.texts.as_ref()).map(|t| t.json((self.cut.0.is_some(), self.cut.1.is_some()))),
            "screen": self.screen.json(),
            "read": read,
            "read_why": read_why,
            "focus_moved": focus(true),
            "opened_not_focused": focus(false),
            "also_opened": self.others.as_ref().map(|l| {
                l.iter()
                    .map(|w| json!({"window": w.what, "address": w.address}))
                    .collect::<Vec<_>>()
            }),
            "closed": self.closed,
        })
    }
}

/// What the line of a window not read after the press ends with: the press is not to be repeated.
const UNREAD_HINT: &str =
    "the press itself went out: do not press again, look with omabox shot or omabox tree";

/// F, what it says kept back: its value, or why it failed (the first line it said). For what comes
/// after the input went out, which must not end the command before its answer (#602).
fn tried<T>(f: impl FnOnce() -> Res<T>) -> Result<T, String> {
    let (r, said) = {
        // (a refusal's list of windows goes to fd 2 itself)
        let _quiet = crate::exec::Redir::null(2);
        crate::exit::overheard(f)
    };
    r.map_err(|e| {
        let l = said
            .first()
            .map(|l| String::from_utf8_lossy(l).into_owned())
            .unwrap_or_default();
        let l = l.strip_prefix("press: ").unwrap_or(&l).trim_end();
        if l.is_empty() {
            format!("the read failed (exit {})", e.0)
        } else {
            l.to_string()
        }
    })
}

/// Where a control is: its window (or layer), as press reads it again.
#[derive(Clone)]
struct Place {
    kind: Kind,
    address: String,
}

impl Place {
    /// The --window or --layer that picks it (`address:0x…` for a layer).
    fn args(&self) -> (Vec<Vec<u8>>, Vec<u8>) {
        match self.kind {
            Kind::Window => (vec![self.address.clone().into_bytes()], Vec::new()),
            Kind::Layer => (Vec::new(), format!("address:{}", self.address).into_bytes()),
        }
    }

    /// `omabox controls -b NAME --window 0x…` (or `--layer address:0x…`): the way to list it again.
    fn again(&self, ctx: &Ctx) -> String {
        let b = String::from_utf8_lossy(&ctx.name);
        match self.kind {
            Kind::Window => format!("omabox controls -b {b} --window {}", self.address),
            Kind::Layer => format!("omabox controls -b {b} --layer address:{}", self.address),
        }
    }
}

/// The way to list again where nothing is placed yet: the selector given, or the active window.
fn again_sel(ctx: &Ctx, o: &Opts) -> String {
    let b = String::from_utf8_lossy(&ctx.name);
    if !o.layer.is_empty() {
        return format!(
            "omabox controls -b {b} --layer {}",
            String::from_utf8_lossy(&o.layer)
        );
    }
    match o.sels.first() {
        Some(s) => format!(
            "omabox controls -b {b} --window {}",
            shell_word(&String::from_utf8_lossy(s))
        ),
        None => format!("omabox controls -b {b}"),
    }
}

/// S quoted for a shell when it needs it.
fn shell_word(s: &str) -> String {
    if !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.:/@%+=,".contains(&c))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// A window or layer read and numbered: the read (its `whole`: whether the walk was) and the listing
/// numbered whole.
struct Listed {
    r: Reading,
    all: Vec<Numbered>,
    /// Its texts (#701), when they were read.
    texts: Option<Vec<Text>>,
}

/// The controls of the window SELS picks (none: the active one) or of LAYER, read now and numbered
/// (the box's file written); what the helper says of the read, said.
fn list_numbered(ctx: &mut Ctx, o: &Opts, sels: &[Vec<u8>], layer: &[u8]) -> Res<Listed> {
    let l = list_quiet(ctx, o, sels, layer)?;
    if !l.r.why.is_empty() {
        say(cat!("press: ", l.r.why));
    }
    Ok(l)
}

/// list_numbered, the helper's words left in the Reading (press's answer says a cut read itself).
fn list_quiet(ctx: &mut Ctx, o: &Opts, sels: &[Vec<u8>], layer: &[u8]) -> Res<Listed> {
    let want = cc::Want {
        texts: !o.no_changes,
        bare: false,
    };
    list_as(ctx, o, sels, layer, want)
}

fn list_as(ctx: &mut Ctx, o: &Opts, sels: &[Vec<u8>], layer: &[u8], want: cc::Want) -> Res<Listed> {
    let (r, listed, texts) = cc::listing_with(ctx, "press", sels, layer, want)?;
    let w = cc::win_of(&r);
    let all = with_numbers(ctx, o, |nb| controls::renumber(nb, &w, listed, r.whole))?;
    Ok(Listed { r, all, texts })
}

/// cc::with_numbers, the text given on stdin kept out of the file.
fn with_numbers<T>(ctx: &Ctx, o: &Opts, f: impl FnOnce(&mut controls::Numbers) -> T) -> Res<T> {
    cc::with_numbers(ctx, "press", |nb| {
        let t = f(nb);
        if let Some(h) = &o.hide {
            nb.hide(h);
        }
        t
    })
}

/// Why R was cut short, when it was: the helper's words, on one line.
fn cut_of(r: &Reading) -> Option<String> {
    (!r.whole).then(|| {
        String::from_utf8_lossy(&r.why)
            .lines()
            .collect::<Vec<_>>()
            .join("; ")
    })
}

/// The place a Reading is of.
fn place_of(r: &Reading) -> Place {
    let w = cc::win_of(r);
    Place {
        kind: w.kind,
        address: w.address,
    }
}

/// The box's active window's address (empty: none).
fn active_address(ctx: &Ctx) -> Res<String> {
    let a = hypr_json(ctx, &["activewindow"])?;
    Ok(String::from_utf8_lossy(&jq_r(".address // empty", &strip_nl(&a))).into_owned())
}

/// The box's window at ADDRESS in words (`0x… class "title"`), the address alone when it is not
/// found.
fn window_words(ctx: &Ctx, address: &str) -> String {
    crate::exit::muted(|| {
        let wins = box_windows(ctx, None)?;
        win_select(ctx, &wins, &[address.as_bytes().to_vec()])
    })
    .map_or_else(
        |_| address.to_string(),
        |w| String::from_utf8_lossy(&crate::win::win_desc(&w)).into_owned(),
    )
}

/// Lines to stderr, as they are (a listing in a refusal).
fn err_lines(lines: &[String]) {
    use std::io::Write;
    let mut t = lines.join("\n");
    t.push('\n');
    let _ =
        std::io::stderr().write_all(crate::term::plain_cap(t.as_bytes(), usize::MAX).as_slice());
}

/// Records SHOWN as printed (under the file's lock): a later `press N` holds them to it.
fn printed(ctx: &Ctx, o: &Opts, shown: &[&Numbered]) -> Res<()> {
    with_numbers(ctx, o, |nb| nb.printed(shown))
}

/// A --window or --layer given with number E: it must name E's window (else exit 2).
fn check_place(ctx: &Ctx, o: &Opts, e: &Entry) -> Res<()> {
    let n = e.n;
    if !o.sels.is_empty() {
        if e.kind != Kind::Window {
            say(format!(
                "press: {n} is a control of layer {}, not of a window: drop --window (a number names one control), or press --name {n} for one named {n}",
                e.label
            ));
            return Err(Exit(2));
        }
        let w = win_select(ctx, &box_windows(ctx, None)?, &o.sels)?;
        let a = String::from_utf8_lossy(&jq_r(".address", &w)).into_owned();
        if a != e.address {
            say(cat!(
                format!(
                    "press: {n} is a control of window {} {}, not of ",
                    e.address, e.label
                ),
                crate::win::win_desc(&w),
                ": a number names one control in one window; drop --window, or list that window (omabox controls --window SEL)",
                format!("; one named {n} there: press --name {n}")
            ));
            return Err(Exit(2));
        }
    }
    if !o.layer.is_empty() {
        let lys = strip_nl(&hypr_json(ctx, &["layers"])?);
        let l = crate::layer::layer_select(ctx, &lys, &o.layer)?;
        let a = String::from_utf8_lossy(&jq_r(".address", &l)).into_owned();
        if e.kind != Kind::Layer || a != e.address {
            say(format!(
                "press: {n} is a control of {} {}, not of layer {}: drop --layer, or list that layer (omabox controls --layer SEL); one named {n} there: press --name {n}",
                if e.kind == Kind::Layer {
                    "layer"
                } else {
                    "window"
                },
                e.label,
                String::from_utf8_lossy(&o.layer)
            ));
            return Err(Exit(2));
        }
    }
    Ok(())
}

/// The control the word names, its window's listing (before the press) and its place; exit 3 when it
/// names none, several, or a number gone stale.
fn resolve(ctx: &mut Ctx, o: &Opts) -> Res<(Numbered, Listed, Place)> {
    let role = o.role.as_deref();
    let number = number_of(&o.word).filter(|_| !o.named);
    let nb = cc::numbers_now(ctx);
    let live = cc::live(ctx)?;
    let entry = number.and_then(|n| nb.get(n).cloned());
    let up = entry
        .as_ref()
        .is_some_and(|e| live.iter().any(|(k, a)| *k == e.kind && *a == e.address));
    let usable = entry
        .clone()
        .filter(|e| !e.retired && up && role_ok(role, &e.role));
    if let Some(e) = usable {
        check_place(ctx, o, &e)?;
        let place = Place {
            kind: e.kind,
            address: e.address.clone(),
        };
        let (sels, layer) = place.args();
        let l = list_numbered(ctx, o, &sels, &layer)?;
        let cs: Vec<controls::Control> = l.all.iter().map(|x| x.c.clone()).collect();
        // (a text item is known by its text, which another may have: the one that kept the number)
        let checked = controls::stale_check(&e, &cs, l.r.whole).and_then(|i| {
            if e.path.is_empty() {
                let kept = l.all.iter().position(|x| x.n == e.n);
                kept.ok_or(controls::Stale::Gone)
            } else {
                Ok(i)
            }
        });
        let i = match checked {
            Ok(i) => i,
            Err(s) => {
                say(format!(
                    "press: {} {} {} is stale: {}; list again: {}",
                    e.n,
                    e.role,
                    controls::quote(&e.name),
                    s.words(),
                    place.again(ctx)
                ));
                return Err(Exit(3));
            }
        };
        // A control named the word too (a calculator's "7"): the word is ambiguous. Looked for in
        // the window a name would be (the active one when none is given), read quietly.
        let active = if o.sels.is_empty() && o.layer.is_empty() {
            active_address(ctx)?
        } else {
            e.address.clone()
        };
        let others: Vec<Numbered> = if active == e.address || active.is_empty() {
            named_besides(&l.all, &o.word, role, e.n)
                .into_iter()
                .cloned()
                .collect()
        } else {
            let mut c = ctx.clone();
            crate::exit::muted(|| list_numbered(&mut c, o, &[active.clone().into_bytes()], &[]))
                .map(|a| {
                    named_besides(&a.all, &o.word, role, e.n)
                        .into_iter()
                        .cloned()
                        .collect()
                })
                .unwrap_or_default()
        };
        let t = l.all[i].clone();
        if !others.is_empty() {
            say(format!(
                "press: {} names more than one control: number {} and the one named so; say which by the number as listed (the one named {}: press {}, or press --name {2}), or narrow with --role:",
                o.word.trim(),
                e.n,
                controls::quote(o.word.trim()),
                others[0].n
            ));
            let mut shown: Vec<&Numbered> = vec![&t];
            shown.extend(others.iter());
            err_lines(
                &shown
                    .iter()
                    .map(|x| controls::line(&o.seen(x, false)))
                    .collect::<Vec<_>>(),
            );
            printed(ctx, o, &shown)?;
            return Err(Exit(3));
        }
        return Ok((t, l, place));
    }
    // A name (or a number not live): the window asked for, read now. For a number not live, a read
    // that fails says why the number is not live instead.
    let why = none_why(number, entry.as_ref(), nb.next, up, role);
    let l = if number.is_some() {
        let mut c = ctx.clone();
        match crate::exit::muted(|| list_numbered(&mut c, o, &o.sels, &o.layer)) {
            Ok(l) => l,
            Err(_) => {
                say(none_words(
                    &why,
                    &o.word,
                    "",
                    role,
                    nb.next,
                    &again_sel(ctx, o),
                ));
                return Err(Exit(3));
            }
        }
    } else {
        list_numbered(ctx, o, &o.sels, &o.layer)?
    };
    let place = place_of(&l.r);
    let what = String::from_utf8_lossy(&l.r.what).into_owned();
    let found = match controls::lookup(&l.all, &o.word, role) {
        Lookup::One(x) => Ok(x.clone()),
        Lookup::Several(v) => Err(v.into_iter().cloned().collect::<Vec<_>>()),
        Lookup::None => {
            let what = format!(
                "{what} ({} controls{})",
                l.all.len(),
                cc::part_words(l.r.whole)
            );
            say(none_words(
                &why,
                &o.word,
                &what,
                role,
                nb.next,
                &place.again(ctx),
            ));
            if why == NoneWhy::Name {
                maybe_meant(ctx, o, &controls::holding(&l.all, &o.word, role))?;
            }
            return Err(Exit(3));
        }
    };
    match found {
        Ok(t) => {
            printed(ctx, o, &[&t])?;
            Ok((t, l, place))
        }
        Err(v) => {
            say(format!(
                "press: {} names {} controls in {what}: say which by its number (or narrow with --role):",
                controls::quote(o.word.trim()),
                v.len()
            ));
            err_lines(
                &v.iter()
                    .map(|x| controls::line(&o.seen(x, false)))
                    .collect::<Vec<_>>(),
            );
            printed(ctx, o, &v.iter().collect::<Vec<_>>())?;
            Err(Exit(3))
        }
    }
}

/// The most controls listed as what a name may have meant.
const MEANT_MOST: usize = 10;

/// After a name that names none (#703): the controls FOUND that hold its words, to press by their numbers.
fn maybe_meant(ctx: &Ctx, o: &Opts, found: &[&Numbered]) -> Res<()> {
    if found.is_empty() {
        return Ok(());
    }
    let shown = &found[..found.len().min(MEANT_MOST)];
    let more = match found.len() - shown.len() {
        0 => String::new(),
        n => format!(" ({n} more)"),
    };
    say(format!(
        "press: what holds {} there{more}: press one by its number, or by its whole name:",
        controls::quote(o.word.trim())
    ));
    let lines = shown.iter().map(|x| controls::line(&o.seen(x, false)));
    err_lines(&lines.collect::<Vec<_>>());
    printed(ctx, o, shown)
}

/// A control's bounds (x, y, w, h) from an object that has them.
fn bounds(v: &Value) -> Option<(i64, i64, i64, i64)> {
    let g = |k: &str| v.get(k).and_then(Value::as_i64);
    Some((g("x")?, g("y")?, g("w")?, g("h")?))
}

/// Where a pointer reaches a control, from the object that has its bounds: the part that shows
/// (`visible`, #609: the middle of the whole of one cut by a scrolled list's edge is on what is below
/// the list). None: out of view. A text item, or a helper from before `visible`: the whole.
fn reach(v: &Value) -> Option<(i64, i64, i64, i64)> {
    match v.get("visible") {
        Some(p) => bounds(p),
        None if v.get("in_view") == Some(&Value::Bool(false)) => None,
        None => bounds(v),
    }
}

/// ANS where it says a place of its own (the helper's, just read), else T as it was listed.
fn placed<'a>(ans: &'a Value, t: &'a Numbered) -> &'a Value {
    if bounds(ans).is_some() { ans } else { &t.c.raw }
}

/// The pointer at the middle of what shows of V (T's object, or the helper's answer with its bounds),
/// as `click` sends it.
fn by_pointer(ctx: &mut Ctx, place: &Place, t: &Numbered, v: &Value) -> Res<How> {
    let (mx, my) = pointer_click(ctx, place, t, v)?;
    Ok(How {
        way: "pointer",
        did: "pointer click".into(),
        answered: true,
        at: Some((mx, my)),
        ..How::default()
    })
}

/// A real click at the middle of what shows of V (as `by_pointer` takes it): the point clicked. One
/// out of view is refused (exit 1) as `click` refuses a point it cannot reach.
fn pointer_click(ctx: &mut Ctx, place: &Place, t: &Numbered, v: &Value) -> Res<(i64, i64)> {
    let b = reach(v);
    if b.is_none() && bounds(v).is_some() {
        say(format!(
            "press: {}: out of view, where the pointer cannot reach it: scroll it in first (omabox controls --find TEXT --scroll, or omabox scroll), or press it by its action",
            controls::line(t)
        ));
        return Err(Exit(1));
    }
    let Some((x, y, w, h)) = b.filter(|b| b.2 > 0 && b.3 > 0) else {
        return Err(ctx.die(format!(
            "press: {}: it has no place on the screen to click",
            controls::line(t)
        )));
    };
    click_point(ctx, place, x + w / 2, y + h / 2, false)
}

/// A real click at X,Y of PLACE (the window's coordinates; the screen's for a layer), as `click`
/// sends it; POPUP: in a list it has open.
fn click_point(ctx: &mut Ctx, place: &Place, x: i64, y: i64, popup: bool) -> Res<(i64, i64)> {
    let sels = match place.kind {
        Kind::Window => vec![place.address.clone().into_bytes()],
        Kind::Layer => Vec::new(),
    };
    click::click_at(ctx, &sels, x, y, popup)?;
    Ok((x, y))
}

/// The press itself (rules 2-5): by the helper's --act press, or by the pointer.
fn act(ctx: &mut Ctx, o: &Opts, place: &Place, t: &Numbered) -> Res<How> {
    if o.pointer || t.c.how == "pointer" {
        return by_pointer(ctx, place, t, &t.c.raw);
    }
    crate::lend::refuse_input(ctx)?;
    let (sels, layer) = place.args();
    let c = &t.c;
    let targs: Vec<Vec<u8>> = [
        "--act", "press", "--bus", &c.bus, "--path", &c.path, "--role", &c.role, "--name", &c.name,
    ]
    .iter()
    .map(|s| s.as_bytes().to_vec())
    .collect();
    crate::exit::input_sent();
    let r = tree::read(ctx, "press", &sels, &layer, targs, true)?;
    let ans: Value = serde_json::from_slice(&r.out).unwrap_or(Value::Null);
    let s = |k: &str| {
        ans.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let why = || {
        let w = s("why");
        if w.is_empty() {
            String::from_utf8_lossy(&r.why).into_owned()
        } else {
            w
        }
    };
    match r.rc {
        0 if s("need") == "pointer" => by_pointer(ctx, place, t, placed(&ans, t)),
        0 => Ok(How {
            way: if ans.get("selected").is_some() {
                "select"
            } else {
                "action"
            },
            did: s("did"),
            answered: ans.get("answered").and_then(Value::as_bool).unwrap_or(true),
            ..How::default()
        }),
        1 => {
            say(format!("press: {}: {}", controls::line(t), why()));
            Err(Exit(1))
        }
        3 if ans.get("stale").is_some() => {
            say(format!(
                "press: {}: {}; list again: {}",
                controls::line(t),
                why(),
                place.again(ctx)
            ));
            Err(Exit(3))
        }
        _ => {
            tree::fail(ctx, "press", &r)?;
            Err(Exit(1))
        }
    }
}

/// Refused before anything is sent (rule 4): a disabled control, a slider or spin button.
fn refused(t: &Numbered) -> Option<String> {
    match t.c.how.as_str() {
        "disabled" => Some(format!("press: {}: disabled: refused", controls::line(t))),
        "refused" => Some(format!(
            "press: {}: a slider or spin button is not pressed: focus it and use arrow keys (omabox keys --window SEL Right)",
            controls::line(t)
        )),
        _ => None,
    }
}

/// The window the answer goes on to, once the press went out: one its app (ACTED's pid) opened since
/// BEFORE, focused or not (#649), else the one the focus moved to (None: neither); and the others its
/// app opened (#652; None: not known).
fn followed(
    ctx: &mut Ctx,
    o: &Opts,
    hides: &dyn Fn(&str) -> bool,
    (place, acted, closed): (&Place, Option<&BoxWin>, bool),
    (before, active_before): (&[BoxWin], &str),
) -> (Option<Focus>, Option<Vec<Other>>) {
    let active = tried(|| active_address(ctx)).unwrap_or_default();
    let after = tried(|| windows(ctx)).ok();
    let (new, others) = match (acted, &after) {
        (Some(a), Some(l)) => {
            let (one, rest) = opened(before, l, a.pid, &active);
            (one, Some(rest.into_iter().map(|w| other(o, w)).collect()))
        }
        _ => (None, None),
    };
    let address = match new {
        Some(w) => w.address.clone(),
        None if focus_moved(&place.address, active_before, &active) => active.clone(),
        None => return (None, others),
    };
    let mut f = Focus {
        opened: new.is_some(),
        focused: address == active,
        what: String::new(),
        address,
        controls: None,
        texts: Vec::new(),
        cut: None,
    };
    if closed && !f.opened {
        // The window acted on is gone (a dialog answered): where focus went, not its listing.
        f.what = o.title(window_words(ctx, &f.address));
        return (Some(f), others);
    }
    let sels = [f.address.clone().into_bytes()];
    let want = cc::Want {
        texts: true,
        bare: true,
    };
    match list_as(ctx, o, &sels, &[], want) {
        Ok(l) => {
            if !l.r.why.is_empty() {
                say(cat!("press: ", l.r.why));
            }
            f.texts = l.texts.unwrap_or_default();
            for t in f.texts.iter_mut().filter(|t| hides(&t.words)) {
                t.words = crate::hide::mark(&t.words);
            }
            f.what = o.title(String::from_utf8_lossy(&l.r.what).into_owned());
            f.cut = cut_of(&l.r);
            f.controls = Some(l.all.iter().map(|x| o.seen(x, false)).collect());
        }
        Err(_) => f.what = o.title(f.address.clone()),
    }
    (Some(f), others)
}

/// W, one of the app's other new windows, as it may be printed.
fn other(o: &Opts, w: &BoxWin) -> Other {
    let what = crate::win::win_desc(w.raw.to_string().as_bytes());
    Other {
        what: o.title(String::from_utf8_lossy(&what).into_owned()),
        address: w.address.clone(),
    }
}

/// The screen let settle (rule 11), as ST watched it; no change begun within --start (a window not
/// shown, a press that changed nothing on the screen) is no wait to the timeout: listed as it is. Why
/// it did not settle, when it did not.
fn settled(ctx: &Ctx, st: &mut Settle) -> Option<Vec<u8>> {
    let ended = tried(|| st.end(ctx, "settle", false, b""));
    let (_, reason, msg) = st.said.clone().unwrap_or_default();
    match ended {
        Ok(0) => None,
        Ok(124) if reason == b"nothing" => None,
        Ok(124) if reason == b"changing" => Some(cat!(
            msg,
            "; does it never stop (a video)? --after 1s: a fixed pause in place of this wait"
        )),
        Ok(124) => Some(msg),
        Err(why) => {
            st.stop();
            say(cat!(
                "press: the screen could not be watched (",
                why,
                "): read at once"
            ));
            None
        }
        Ok(_) => {
            say(cat!(
                "press: the screen could not be watched (",
                msg,
                "): read at once"
            ));
            None
        }
    }
}

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let Some(mut o) = parse(ctx, args)? else {
        return Ok(());
    };
    o.sa.check(ctx, false, o.json)?;
    select_box(ctx, &o.name)?;
    need_box(ctx)?;
    shell_note(ctx)?;
    o.sa.writable(ctx)?;
    let (t, before, place) = resolve(ctx, &o)?;
    // What goes into a password field is hidden wherever the app then shows it, not in its labels only: in
    // another field's value, a dialog's title. (--text - is hidden from the start: parse)
    if let (None, Some(v), "password text") = (&o.hide, &o.text, t.c.role.as_str()) {
        o.hide = Some(Hide::new(&String::from_utf8_lossy(v)));
    }
    // --shot: of the window or layer named, as for keys and click (#681)
    if !o.layer.is_empty() {
        o.sa.of_layer(&o.layer);
    } else if !o.sels.is_empty() {
        o.sa.of_window(place.address.clone().into());
    }
    if let Some(m) = refused(&t) {
        say(m);
        return Err(Exit(1));
    }
    let active_before = active_address(ctx)?;
    let wins_before = windows(ctx)?;
    let acted_on = wins_before
        .iter()
        .find(|w| place.kind == Kind::Window && w.address == place.address);
    let mut st = None;
    // (--no-changes waits for nothing but its --shot)
    if o.sa.settles() || !(o.no_changes || o.sa.pauses()) {
        let mut s = Settle::default();
        s.quiet = true;
        s.begin(ctx, &[b"settle".to_vec()])?;
        s.ready(ctx, false)?;
        st = Some(s);
    }
    let acted = if o.text.is_some() || o.enter {
        text::act(ctx, &o, &place, &t)
    } else {
        act(ctx, &o, &place, &t)
    };
    let how = match acted {
        Ok(h) => h,
        Err(e) => {
            if let Some(s) = st.as_mut() {
                s.stop();
            }
            return Err(e);
        }
    };
    if o.no_changes {
        let a = Answer {
            how,
            control: &o.seen(&t, true),
            diff: None,
            after: &[],
            cut: (None, None),
            unread: None,
            closed: None,
            focus: None,
            others: None,
            texts: None,
            screen: Screen::Unknown,
        };
        emit(&o, &a)?;
        o.sa.pause();
        let late = st.and_then(|mut st| settled(ctx, &mut st));
        o.sa.take(ctx)?;
        return in_time(late, false);
    }
    o.sa.pause();
    let late = st.as_mut().and_then(|st| settled(ctx, st));
    let screen = st.as_ref().map_or(Screen::Unknown, Screen::of);
    // From here nothing ends the command before its answer (#602).
    let is_up = |ctx: &Ctx| match acted_on {
        // (its address alone may be the next window's by now: #649)
        Some(a) => tried(|| windows(ctx)).map(|l| l.contains(a)),
        None => tried(|| cc::live(ctx)).map(|l| {
            l.iter()
                .any(|(k, a)| *k == place.kind && *a == place.address)
        }),
    };
    let mut up = is_up(ctx);
    let mut read = match &up {
        Ok(true) => {
            let (sels, layer) = place.args();
            Some(tried(|| list_quiet(ctx, &o, &sels, &layer)))
        }
        Ok(false) => None,
        Err(why) => Some(Err(why.clone())),
    };
    if matches!(read, Some(Err(_))) && up == Ok(true) {
        // (closed between the look and the read: that is the answer, no failed read)
        up = is_up(ctx);
        if up == Ok(false) {
            read = None;
        }
    }
    let closed = up == Ok(false);
    let (after, texts_after, cut_after, unread) = match read {
        None => (Vec::new(), None, None, None),
        Some(Ok(l)) => {
            let cut = cut_of(&l.r);
            (l.all, l.texts, cut, None)
        }
        Some(Err(why)) => (Vec::new(), None, None, Some(why)),
    };
    let hides = o.hides(&t);
    let (focus, others) = followed(
        ctx,
        &o,
        &*hides,
        (&place, acted_on, closed),
        (&wins_before, &active_before),
    );
    // (compared as read, then said as it may be printed: two hidden values may look the same)
    let as_said =
        |v: &[Numbered]| -> Vec<Numbered> { v.iter().map(|x| o.seen(x, x.n == t.n)).collect() };
    let (said_before, said_after) = (as_said(&before.all), as_said(&after));
    let diff = (!closed && unread.is_none()).then(|| {
        let mut d = controls::diff(&before.all, &after);
        if let Some(h) = &o.hide {
            for c in &mut d.changed {
                h.changed(c, c.n == t.n && controls::is_field(&t.c.role));
            }
        }
        let of = |v: Vec<&Numbered>, all| -> Vec<&Numbered> {
            v.iter().filter_map(|x| by_n(all, x.n)).collect()
        };
        Diff {
            new: of(d.new, &said_after),
            changed: d.changed,
            gone: of(d.gone, &said_before),
            unchanged: d.unchanged,
        }
    });
    // (as above: compared as read)
    let texts = before.texts.as_ref().zip(texts_after).map(|(b, a)| {
        let mut d = texts::diff(b, &a, (!before.r.whole, cut_after.is_some()));
        for c in &mut d.changes {
            c.said(&*hides);
        }
        d
    });
    // What is printed now is what a later `press N` holds a number to.
    {
        let most = if o.json { usize::MAX } else { LINES_MOST };
        let mut shown: Vec<&Numbered> = Vec::new();
        if let Some(d) = &diff {
            if before.r.whole {
                shown.extend(d.new.iter().take(most).copied());
            }
            let changed = d.changed.iter().take(most);
            shown.extend(changed.filter_map(|c| by_n(&said_after, c.n)));
        }
        if let Some(cs) = focus.as_ref().and_then(|f| f.controls.as_ref()) {
            shown.extend(cs.iter().take(most));
        }
        if !shown.is_empty() {
            // (not recorded: said, and the answer goes out all the same)
            let _ = printed(ctx, &o, &shown);
        }
    }
    let a = Answer {
        how,
        control: &o.seen(&t, true),
        diff,
        after: &said_after,
        cut: (cut_of(&before.r), cut_after),
        unread,
        closed: up.ok().map(|u| !u),
        focus,
        others,
        texts,
        screen,
    };
    emit(&o, &a)?;
    o.sa.take(ctx)?;
    in_time(late, a.diff.is_some())
}

/// The end of a press: exit 124 with LATE, why the screen did not settle, when it did not. DIFF: a
/// difference was said.
fn in_time(late: Option<Vec<u8>>, diff: bool) -> Res<()> {
    let Some(m) = late else {
        return Ok(());
    };
    say(cat!(
        "press: the screen did not settle (",
        m,
        if diff {
            "): the difference above is as it stood then"
        } else {
            "): the press went out all the same"
        }
    ));
    Err(Exit(124))
}

/// Number N in ALL.
fn by_n(all: &[Numbered], n: u64) -> Option<&Numbered> {
    all.iter().find(|x| x.n == n)
}

/// The answer on stdout, as text or --json.
fn emit(o: &Opts, a: &Answer) -> Res<()> {
    if o.json {
        out(cat!(crate::json::compact(&a.json()), "\n"))
    } else {
        out(crate::term::plain_cap(a.text().as_bytes(), usize::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{Control, Numbers, Win, renumber};

    fn ctl(path: &str, role: &str, name: &str) -> Control {
        Control::from_value(&json!({
            "bus": ":1.5", "path": path, "role": role, "name": name, "value": null, "states": [],
            "x": 10, "y": 20, "w": 30, "h": 40, "in_view": true, "in": null,
            "how": {"how": "action", "action": "click", "index": 0}
        }))
        .unwrap()
    }

    fn win() -> Win {
        Win {
            kind: Kind::Window,
            address: "0xa".into(),
            pid: 4,
            label: "app Calc".into(),
        }
    }

    #[test]
    fn a_word_of_digits_is_a_number() {
        assert_eq!(number_of("12"), Some(12));
        assert_eq!(number_of(" 7 "), Some(7));
        assert_eq!(number_of("7a"), None);
        assert_eq!(number_of("Approve"), None);
        assert_eq!(number_of(""), None);
        assert_eq!(number_of("-3"), None);
        assert_eq!(
            number_of("1234567890123456789"),
            None,
            "past 18 digits: a name"
        );
    }

    #[test]
    fn digits_named_by_another_control_are_ambiguous() {
        let mut nb = Numbers::default();
        let all = renumber(
            &mut nb,
            &win(),
            vec![
                ctl("/1", "button", "Back"),
                ctl("/2", "button", "7"),
                ctl("/3", "label", "7"),
            ],
            true,
        );
        let ns = |v: Vec<&Numbered>| v.iter().map(|x| x.n).collect::<Vec<_>>();
        assert_eq!(ns(named_besides(&all, "7", None, 1)), [2, 3]);
        assert_eq!(
            ns(named_besides(&all, "7", Some("Button"), 1)),
            [2],
            "--role narrows"
        );
        assert_eq!(
            ns(named_besides(&all, "7", None, 2)),
            [3],
            "the number's own control is no other"
        );
        assert!(named_besides(&all, "1", None, 1).is_empty());
    }

    #[test]
    fn why_a_word_names_nothing() {
        let mut nb = Numbers::default();
        renumber(&mut nb, &win(), vec![ctl("/1", "button", "A")], true);
        let e = nb.get(1).unwrap().clone();
        assert_eq!(none_why(None, None, 2, false, None), NoneWhy::Name);
        assert_eq!(none_why(Some(9), None, 2, false, None), NoneWhy::Unknown);
        assert_eq!(
            none_why(Some(1), None, 2, false, None),
            NoneWhy::Retired,
            "given, then dropped past the cap"
        );
        let mut r = e.clone();
        r.retired = true;
        assert_eq!(none_why(Some(1), Some(&r), 2, true, None), NoneWhy::Retired);
        assert_eq!(
            none_why(Some(1), Some(&e), 2, false, None),
            NoneWhy::Closed("app Calc".into())
        );
        assert_eq!(
            none_why(Some(1), Some(&e), 2, true, Some("check box")),
            NoneWhy::OtherRole("button".into())
        );
        let h = "omabox controls -b b1";
        assert_eq!(
            none_words(&NoneWhy::Unknown, "9", "", None, 4, h),
            "press: no control is numbered 9 in this box (the last one given is 3): omabox controls -b b1 numbers them"
        );
        assert_eq!(
            none_words(&NoneWhy::Retired, "1", "", None, 4, h),
            "press: 1 is retired: its control is gone (a number is never given again); omabox controls -b b1 lists what is there now"
        );
        assert_eq!(
            none_words(
                &NoneWhy::Name,
                "Nope",
                "0xa app \"Calc\" (3 controls)",
                Some("button"),
                4,
                h
            ),
            "press: no button control named \"Nope\" in 0xa app \"Calc\" (3 controls): omabox controls -b b1 lists what is there"
        );
        assert!(
            none_words(&NoneWhy::Closed("app Calc".into()), "1", "", None, 4, h)
                .starts_with("press: 1 was in app Calc, which is closed;")
        );
    }

    #[test]
    fn the_first_line_says_which_way_it_went() {
        let t = Numbered {
            n: 12,
            c: ctl("/1", "button", "Approve"),
        };
        let h = |way: &'static str, did: &str, answered: bool, at| How {
            way,
            did: did.into(),
            answered,
            at,
            ..How::default()
        };
        assert_eq!(
            first_line(&h("action", "action click", true, None), &t),
            r#"pressed by action click: 12 button "Approve""#
        );
        assert_eq!(
            first_line(&h("action", "action Press", false, None), &t),
            r#"pressed by action Press (sent, not answered): 12 button "Approve""#
        );
        assert_eq!(
            first_line(&h("select", "select", true, None), &t),
            r#"selected: 12 button "Approve""#
        );
        assert_eq!(
            first_line(&h("pointer", "pointer click", true, Some((25, 40))), &t),
            r#"clicked at 25,40: 12 button "Approve""#
        );
    }

    #[test]
    fn focus_moved_only_to_a_window_not_active_before() {
        assert!(focus_moved("0xa", "0xa", "0xd"), "a dialog of its own");
        assert!(!focus_moved("0xa", "0xa", "0xa"));
        assert!(
            !focus_moved("0xa", "0xb", "0xb"),
            "a covered window pressed: the one over it was active and still is"
        );
        assert!(!focus_moved("0xa", "0xa", ""), "nothing active after");
        assert!(focus_moved("0xl", "0xb", "0xd"));
    }

    #[test]
    fn opened_by_address_stable_id_and_pid() {
        let w = |address: &str, stable_id: &str, pid| BoxWin {
            address: address.into(),
            stable_id: stable_id.into(),
            pid,
            raw: Value::Null,
        };
        let main = w("0xa", "1", 7);
        let (dialog, reused, other) = (w("0xd", "2", 7), w("0xd", "3", 7), w("0xe", "4", 9));
        let before = [main.clone(), dialog.clone()];
        let at = |after: &[BoxWin], active: &str| {
            let id = |w: &BoxWin| w.stable_id.clone();
            let (one, others) = opened(&before, after, 7, active);
            (one.map(id), others.into_iter().map(id).collect::<Vec<_>>())
        };
        let none = (None, vec![]);
        let one = |n: &str| (Some(n.to_string()), Vec::<String>::new());
        assert_eq!(at(&before, "0xd"), none, "a dialog already open");
        let mut renamed = before.clone();
        renamed[1].raw = json!({"title": "another"});
        assert_eq!(at(&renamed, "0xd"), none, "...its title changed since");
        assert_eq!(
            at(&[main.clone(), other.clone()], "0xe"),
            none,
            "another app's"
        );
        assert_eq!(
            at(&[main.clone(), reused.clone(), other], "0xe"),
            one("3"),
            "the closed dialog's address, another window; another app's has the focus"
        );
        let last = w("0xf", "5", 7);
        let three = [main, reused, w("0x9", "6", 7), last];
        let ids = |one: &str, rest: [&str; 2]| (Some(one.into()), rest.map(String::from).to_vec());
        assert_eq!(
            at(&three, "0x9"),
            ids("6", ["3", "5"]),
            "of three, the active one"
        );
        assert_eq!(at(&three, "0xa"), ids("5", ["3", "6"]), "...else the last");
    }

    #[test]
    fn the_answer_by_number_text_and_json() {
        let mut nb = Numbers::default();
        let w = win();
        let mut combo = ctl("/2", "combo box", "Red");
        combo.value = Some("Red".into());
        let before = renumber(
            &mut nb,
            &w,
            vec![
                ctl("/1", "button", "Add"),
                combo.clone(),
                ctl("/3", "button", "Extra 1"),
                ctl("/4", "check box", "Remember"),
            ],
            true,
        );
        let mut combo2 = combo;
        combo2.name = "Blue".into();
        combo2.value = Some("Blue".into());
        let mut check = ctl("/4", "check box", "Remember");
        check.states = vec!["checked".into()];
        let after = renumber(
            &mut nb,
            &w,
            vec![
                ctl("/1", "button", "Add"),
                combo2,
                check,
                ctl("/5", "button", "Extra 2"),
            ],
            true,
        );
        let a = Answer {
            how: How {
                way: "action",
                did: "action click".into(),
                answered: true,
                ..How::default()
            },
            control: &before[0],
            diff: Some(controls::diff(&before, &after)),
            after: &after,
            cut: (None, None),
            unread: None,
            closed: Some(false),
            focus: Some(Focus {
                opened: false,
                focused: true,
                what: "0xd app \"Sure?\"".into(),
                address: "0xd".into(),
                controls: Some(vec![Numbered {
                    n: 9,
                    c: ctl("/9", "button", "OK"),
                }]),
                texts: vec![told("/20", "Discard it?")],
                cut: None,
            }),
            others: Some(Vec::new()),
            texts: Some(texts::diff(
                &[told("/10", "chair: 31")],
                &[told("/10", "chair: 32")],
                (false, false),
            )),
            screen: Screen::Unknown,
        };
        assert_eq!(
            a.text(),
            "pressed by action click: 1 button \"Add\"\n\
             new: 5 button \"Extra 2\"\n\
             changed: 2 combo box \"Blue\": name \"Red\" → \"Blue\"; value \"Red\" → \"Blue\"\n\
             changed: 4 check box \"Remember\": states [] → [checked]\n\
             gone: 3 button \"Extra 1\"\n\
             text: \"chair: 31\" → \"chair: 32\"\n\
             focus moved to 0xd app \"Sure?\":\n\
             9 button \"OK\"\n\
             says: \"Discard it?\"\n\
             1 control new, 2 controls changed, 1 control gone, 1 text changed, the focus moved; 1 control unchanged\n"
        );
        let j = a.json();
        let keys: Vec<&String> = j.as_object().unwrap().keys().collect();
        let mut want = vec![
            "also_opened",
            "changed",
            "closed",
            "control",
            "focus_moved",
            "gone",
            "how",
            "new",
            "opened_not_focused",
            "read",
            "read_why",
            "screen",
            "texts",
            "unchanged",
        ];
        want.sort_unstable();
        let mut got: Vec<&str> = keys.iter().map(|k| k.as_str()).collect();
        got.sort_unstable();
        assert_eq!(got, want);
        assert_eq!(j["how"]["way"], "action");
        assert_eq!(j["control"]["n"], 1);
        assert_eq!(j["new"][0]["n"], 5);
        assert_eq!(j["changed"][0]["name"], json!(["Red", "Blue"]));
        assert_eq!(j["changed"][1]["states"], json!([[], ["checked"]]));
        assert_eq!(j["changed"][1]["name"], Value::Null);
        assert_eq!(
            j["gone"][0],
            json!({"n": 3, "role": "button", "name": "Extra 1"})
        );
        assert_eq!(j["unchanged"], 1);
        assert_eq!(j["focus_moved"]["controls"][0]["n"], 9);
        assert_eq!(j["closed"], false);
        assert_eq!(
            (&j["read"], &j["read_why"]),
            (&json!("whole"), &Value::Null)
        );
        assert_eq!(j["focus_moved"]["whole"], true);
        assert_eq!(j["opened_not_focused"], Value::Null);

        // #649: the app's window opened without the focus.
        let mut a = a;
        a.focus.as_mut().unwrap().focused = false;
        a.focus.as_mut().unwrap().opened = true;
        assert!(
            a.text()
                .contains("\nopened, not focused: 0xd app \"Sure?\":\n9 button \"OK\"\nsays: ")
        );
        let j = a.json();
        assert_eq!(j["focus_moved"], Value::Null);
        assert_eq!(j["opened_not_focused"]["controls"][0]["n"], 9);
        assert_eq!(j["also_opened"], json!([]));

        // #652: and the others it opened, a line each.
        a.others = Some(vec![Other {
            what: "0xe app \"Really?\"".into(),
            address: "0xe".into(),
        }]);
        assert!(
            a.text()
                .contains("says: \"Discard it?\"\nalso opened: 0xe app \"Really?\"\n1 control new")
        );
        assert_eq!(
            a.json()["also_opened"],
            json!([{"window": "0xe app \"Really?\"", "address": "0xe"}])
        );

        // #603: the same difference from reads cut short says nothing as new, nothing as gone.
        let a = Answer {
            cut: (
                Some("stopped at 4000 nodes".into()),
                Some("its deadline".into()),
            ),
            focus: None,
            others: Some(Vec::new()),
            texts: Some(texts::Diff::default()),
            ..a
        };
        assert_eq!(
            a.text(),
            "pressed by action click: 1 button \"Add\"\n\
             changed: 2 combo box \"Blue\": name \"Red\" → \"Blue\"; value \"Red\" → \"Blue\"\n\
             changed: 4 check box \"Remember\": states [] → [checked]\n\
             read in part before the press: 1 listed now, not known to be new (stopped at 4000 nodes)\n\
             read in part after the press: 1 listed before not reached, not known gone (its deadline)\n\
             2 controls changed; 1 control unchanged (read in part)\n"
        );
        let j = a.json();
        assert_eq!((&j["new"], &j["gone"]), (&Value::Null, &Value::Null));
        assert_eq!((&j["read"], &j["unchanged"]), (&json!("part"), &json!(1)));
        assert!(j["read_why"].as_str().unwrap().contains("not known gone"));
    }

    fn told(path: &str, words: &str) -> Text {
        let o = json!({"controls": [], "texts": [{"bus": ":1.5", "path": path, "role": "label", "text": words}]});
        texts::parse(o.to_string().as_bytes()).unwrap().1.remove(0)
    }

    #[test]
    fn the_verdict_when_nothing_changed() {
        let mut nb = Numbers::default();
        let all = renumber(&mut nb, &win(), vec![ctl("/1", "button", "Add")], true);
        let mut a = Answer {
            how: How::default(),
            control: &all[0],
            diff: Some(controls::diff(&all, &all)),
            after: &all,
            cut: (None, None),
            unread: None,
            closed: Some(false),
            focus: None,
            others: Some(Vec::new()),
            texts: Some(texts::Diff::default()),
            screen: Screen::Still("2.01s".into()),
        };
        let last = |a: &Answer| a.text().lines().last().unwrap().to_string();
        assert_eq!(
            last(&a),
            "nothing changed on the screen in 2.01s; 1 control unchanged"
        );
        assert_eq!(a.json()["screen"], json!({"changed": false, "at": null}));
        a.screen = Screen::Changed("12,30 80x34".into());
        assert_eq!(
            last(&a),
            "no control or text changed; the screen last changed at 12,30 80x34; 1 control unchanged"
        );
        a.screen = Screen::Unknown;
        assert_eq!(last(&a), "no control or text changed; 1 control unchanged");
        // A cut read claims nothing of what it did not reach, an older box's helper reads no text.
        a.cut.1 = Some("its deadline".into());
        assert_eq!(
            last(&a),
            "no change in the part read; 1 control unchanged (read in part)"
        );
        a.cut.1 = None;
        a.texts = None;
        assert_eq!(
            last(&a),
            "no control changed; 1 control unchanged (text not compared: omabox tree)"
        );
        assert_eq!(a.json()["texts"], Value::Null);
        a.texts = Some(texts::Diff {
            part: 1,
            ..texts::Diff::default()
        });
        assert!(last(&a).ends_with("(1 long text compared only in the first 4000 characters)"));
    }

    #[test]
    fn fifty_lines_of_each_and_the_rest_counted() {
        let mut nb = Numbers::default();
        let b = |n: usize| {
            (0..n)
                .map(|i| ctl(&format!("/{i}"), "button", "B"))
                .collect()
        };
        let before = renumber(&mut nb, &win(), b(1), true);
        let after = renumber(&mut nb, &win(), b(61), true);
        let a = Answer {
            how: How::default(),
            control: &before[0],
            diff: Some(controls::diff(&before, &after)),
            after: &after,
            cut: (None, None),
            unread: None,
            closed: Some(false),
            focus: None,
            others: None,
            texts: None,
            screen: Screen::Unknown,
        };
        let t = a.text();
        assert_eq!(t.lines().filter(|l| l.starts_with("new: ")).count(), 51);
        assert!(t.contains("\nnew: 10 more (omabox controls lists what is there)\n"));
        assert!(t.contains("\n60 controls new; 1 control unchanged"));
        assert_eq!(a.json()["new"].as_array().unwrap().len(), 60);
    }

    #[test]
    fn closed_and_no_changes() {
        let t = Numbered {
            n: 3,
            c: ctl("/1", "button", "Quit"),
        };
        let how = How {
            way: "action",
            did: "action click".into(),
            answered: true,
            ..How::default()
        };
        let a = Answer {
            how: how.clone(),
            control: &t,
            diff: None,
            after: &[],
            cut: (None, None),
            unread: None,
            closed: Some(true),
            focus: None,
            others: None,
            texts: Some(texts::Diff::default()),
            screen: Screen::Unknown,
        };
        assert_eq!(
            a.text(),
            "pressed by action click: 3 button \"Quit\"\nclosed\n"
        );
        let f = Answer {
            how: how.clone(),
            control: &t,
            diff: None,
            after: &[],
            cut: (None, None),
            unread: None,
            closed: Some(true),
            focus: Some(Focus {
                opened: false,
                focused: true,
                what: "0xa app \"Calc\"".into(),
                address: "0xa".into(),
                controls: Some(vec![Numbered {
                    n: 9,
                    c: ctl("/9", "button", "OK"),
                }]),
                texts: Vec::new(),
                cut: None,
            }),
            others: Some(Vec::new()),
            texts: Some(texts::Diff::default()),
            screen: Screen::Unknown,
        };
        assert_eq!(
            f.text(),
            "pressed by action click: 3 button \"Quit\"\nclosed\nfocus now on 0xa app \"Calc\"\n",
            "closed: where focus went is one line, never a listing"
        );
        let mut f = f;
        f.focus.as_mut().unwrap().opened = true;
        assert!(
            f.text()
                .ends_with("closed\nfocus moved to 0xa app \"Calc\":\n9 button \"OK\"\nthe window closed, 1 window opened\n"),
            "...a window the press opened is listed"
        );
        assert_eq!(a.json()["closed"], true);
        assert_eq!(a.json()["new"], Value::Null);
        let n = Answer {
            how,
            control: &t,
            diff: None,
            after: &[],
            cut: (None, None),
            unread: None,
            closed: None,
            focus: None,
            others: None,
            texts: Some(texts::Diff::default()),
            screen: Screen::Unknown,
        };
        assert_eq!(n.text(), "pressed by action click: 3 button \"Quit\"\n");
        assert_eq!(
            (n.json()["closed"].clone(), n.json()["unchanged"].clone()),
            (Value::Null, Value::Null),
            "--no-changes: nothing known of the difference"
        );
        assert_eq!(n.json()["read"], Value::Null);
        assert_eq!(n.json()["also_opened"], Value::Null);
        // #602: the window could not be read after the press: the press first, then why.
        let u = Answer {
            unread: Some("0xa app \"Calc\": publishes no controls".into()),
            closed: Some(false),
            ..n
        };
        let x = u.text();
        assert!(
            x.starts_with(
                "pressed by action click: 3 button \"Quit\"\nnot listed after the press: 0xa app \"Calc\": publishes no controls (the press itself went out"
            ),
            "{x}"
        );
        let j = u.json();
        assert_eq!((&j["read"], &j["gone"]), (&json!("none"), &Value::Null));
        assert_eq!(j["closed"], false);
        assert!(j["read_why"].as_str().unwrap().contains("no controls"));
    }

    #[test]
    fn a_failure_after_the_press_is_words_not_the_end() {
        let ((), said) = crate::exit::heard(|| {
            assert_eq!(tried(|| Ok(7)), Ok(7));
            let r: Result<(), String> = tried(|| {
                say("press: the app did not answer");
                say("press: a hint");
                Err(Exit(1))
            });
            assert_eq!(r, Err("the app did not answer".into()));
            let r: Result<(), String> = tried(|| Err(Exit(75)));
            assert_eq!(r, Err("the read failed (exit 75)".into()));
        });
        assert_eq!(said, "", "nothing of it said");
    }

    #[test]
    fn refused_before_anything_is_sent() {
        let mut d = ctl("/1", "button", "Forbidden");
        d.how = "disabled".into();
        let mut s = ctl("/2", "slider", "Level");
        s.how = "refused".into();
        assert_eq!(
            refused(&Numbered { n: 4, c: d }).unwrap(),
            r#"press: 4 button "Forbidden": disabled: refused"#
        );
        assert!(
            refused(&Numbered { n: 5, c: s })
                .unwrap()
                .contains("focus it and use arrow keys")
        );
        assert_eq!(
            refused(&Numbered {
                n: 6,
                c: ctl("/3", "button", "Go")
            }),
            None
        );
    }

    #[test]
    fn bounds_and_shell_words() {
        assert_eq!(
            bounds(&json!({"x": 1, "y": 2, "w": 3, "h": 4})),
            Some((1, 2, 3, 4))
        );
        assert_eq!(bounds(&json!({"x": 1, "y": 2})), None);
        assert_eq!(shell_word("title:^Calc$"), "'title:^Calc$'");
        assert_eq!(shell_word("0x55"), "0x55");
        assert_eq!(shell_word("it's"), r"'it'\''s'");
    }
}
