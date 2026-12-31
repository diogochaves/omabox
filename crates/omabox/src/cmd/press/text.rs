//! `press N|NAME --text TEXT|-` and `--enter` (#597 step 5, rules 6-8, NOTES finding 929).
//!
//! - A field (`text`, `entry`, `password text`): the helper's `--act fill`, its text on the helper's
//!   stdin (never a command line the box's process list shows), read back. A field with no
//!   EditableText (a Chromium page's) is focused (its own way, else a real click), its text selected
//!   and typed through the box's keyboard as `keys --window` types (the text on the keyboard tool's
//!   stdin, as `keys --pass`), then read back. A field that reads otherwise after: exit 1, what it
//!   says (a secret's only by its length: a password field, or a text given on stdin with `-`).
//! - A combo box: the option chosen by the first way that takes, each read back from the combo's
//!   shown choice (rule 7): its own Selection, the option's own action, then opened (its action, else
//!   a real click on it) and the option clicked with the pointer, once its place held still while the
//!   compositor answered (#617), the open list turned with the wheel where the option is not in view
//!   (#610). An option not in the whole list: exit 3 with those seen; none took: Escape where
//!   something was left open, exit 1 with what the combo shows now.
//! - --enter (rule 8): the field focused (as above), FOCUSED read back with its window the active one
//!   (made so as `keys --window` makes it: GTK 3 says FOCUSED only then), and only then Return typed
//!   through the box's keyboard. Not focused: exit 1, nothing typed. Never the field's `activate`.

use super::{How, Opts, Place, bounds, click_point, placed, pointer_click, reach, tried};
use crate::cat;
use crate::cmd::{click, keys, tree};
use crate::controls::{self, Control, Kind, Numbered};
use crate::exec::{Redir, feed, pipe};
use crate::exit::{Ctx, Exit, Res, say};
use crate::hide::Hide;
use serde_json::Value;
use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

/// The control as the helper is asked for it. Its name follows the app's: a GTK 4 drop-down is named
/// by its choice, a field by its placeholder until it holds text, so a call refused as stale by name
/// alone (the same bus name, path and role) is asked again by the name it has now.
struct Ident {
    bus: String,
    path: String,
    role: String,
    name: String,
}

impl Ident {
    fn of(t: &Numbered) -> Ident {
        Ident {
            bus: t.c.bus.clone(),
            path: t.c.path.clone(),
            role: t.c.role.clone(),
            name: t.c.name.clone(),
        }
    }
}

/// One `--act` answer the CLI goes on from: the helper's exit (0 or 1) and its JSON object.
struct Act {
    rc: i32,
    ans: Value,
}

/// K of ANS as text (empty when absent).
fn s(ans: &Value, k: &str) -> String {
    ans.get(k)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The names under K of ANS (`options`).
fn names(ans: &Value, k: &str) -> Vec<String> {
    ans.get(k)
        .and_then(Value::as_array)
        .map(|v| {
            v.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// `omabox-tree --act VERB` on ID in PLACE, for the option WANT (empty: none) or with fill's TEXT: all
/// three on its stdin, never its command line, which the box's programs and the host's can read (a
/// GTK 4 drop-down's name is its choice, so the name too).
/// Exit 3 (said) when the control is stale but for a name the app changed, which is asked again once;
/// a read that failed otherwise is said as `tree` says it (exit 1).
fn call(
    ctx: &mut Ctx,
    place: &Place,
    id: &mut Ident,
    t: &Numbered,
    verb: &str,
    want: &str,
    text: &[u8],
) -> Res<Act> {
    let (sels, layer) = place.args();
    for again in [false, true] {
        let targs: Vec<Vec<u8>> = [
            "--act", verb, "--bus", &id.bus, "--path", &id.path, "--role", &id.role, "--stdin",
        ]
        .iter()
        .map(|w| w.as_bytes().to_vec())
        .collect();
        // (a name holds no NUL: it came as JSON from a C string)
        let data = cat!(&id.name, "\0", want, "\0", text);
        let Ok((rd, w)) = pipe() else {
            return Err(ctx.die("press: could not make a pipe for the helper"));
        };
        let f = feed(w, data);
        let r = {
            let _in = Redir::to(0, rd.as_raw_fd());
            tree::read(ctx, "press", &sels, &layer, targs, true)
        };
        drop(rd);
        let _ = f.join();
        let r = r?;
        let ans: Value = serde_json::from_slice(&r.out).unwrap_or(Value::Null);
        match r.rc {
            0 | 1 => return Ok(Act { rc: r.rc, ans }),
            3 if s(&ans, "stale") == "name" && !again => {
                id.name = s(&ans, "name");
            }
            3 if ans.get("stale").is_some() => {
                say(format!(
                    "press: {}: {}; list again: {}",
                    controls::line(t),
                    s(&ans, "why"),
                    place.again(ctx)
                ));
                return Err(Exit(3));
            }
            2 if r.why.starts_with(b"usage:") => {
                let b = String::from_utf8_lossy(&ctx.name).into_owned();
                return Err(ctx.die(format!(
                    "press: box '{b}' was started by an older omabox, whose helper takes no text this way: omabox down {b}, then up again"
                )));
            }
            _ => {
                tree::fail(ctx, "press", &r)?;
                return Err(Exit(1));
            }
        }
    }
    Err(Exit(3))
}

/// What a `--act fill` answer means (rule 6).
#[derive(Debug, PartialEq)]
enum Fill {
    /// Set and read back the same.
    Done,
    /// Set; the field has no Text to read it back by.
    Unchecked,
    /// No EditableText, or the set refused: the keyboard's way.
    Keys,
    /// Set, and it reads otherwise: what it says (words).
    Differs(String),
    /// Not done: why.
    Failed(String),
}

/// The words for a field that reads otherwise than WANT (its length in characters): what it says,
/// or for a SECRET only how many characters it holds (#586).
fn differs_words(ans: &Value, secret: bool, want: usize) -> String {
    let len = ans
        .get("reads_length")
        .or_else(|| ans.get("length"))
        .and_then(Value::as_i64)
        .or_else(|| {
            let r = ans.get("reads").and_then(Value::as_str)?;
            i64::try_from(r.chars().count()).ok()
        });
    if secret {
        return match len {
            Some(n) => format!("the field holds {n} characters, not {want}"),
            None => format!("the field does not hold the {want} characters given"),
        };
    }
    match ans.get("reads").and_then(Value::as_str) {
        Some(r) => format!("the field now says {}", controls::quote(r)),
        None => "the field reads nothing back".into(),
    }
}

/// The verdict of a fill answer (RC, ANS): SECRET as differs_words, WANT the text's length.
fn fill_verdict(rc: i32, ans: &Value, secret: bool, want: usize) -> Fill {
    let read = ans.get("reads").is_some() || ans.get("reads_length").is_some();
    match rc {
        0 if s(ans, "need") == "keys" => Fill::Keys,
        0 if ans.get("checked") == Some(&Value::Bool(false)) => Fill::Unchecked,
        0 if ans.get("equal") == Some(&Value::Bool(true)) => Fill::Done,
        _ if read => Fill::Differs(differs_words(ans, secret, want)),
        _ => Fill::Failed(s(ans, "why")),
    }
}

/// A `--act read` answer against WANT (TEXT, LEN its characters): None when the field holds it, else
/// the words (a SECRET by its length: the helper never reads a password field's text).
fn read_differs(ans: &Value, text: &str, len: usize, secret: bool) -> Option<String> {
    let same = match ans.get("reads").and_then(Value::as_str) {
        Some(r) => r == text,
        None => ans.get("length").and_then(Value::as_i64) == Some(len as i64),
    };
    if same {
        return None;
    }
    Some(differs_words(ans, secret, len))
}

/// The option WANT names among NAMES (rule 7, as the helper's ctl_option_pick): the same name, else
/// the same without case (ASCII); the first of several.
fn option_pick(names: &[String], want: &str) -> Option<usize> {
    names
        .iter()
        .position(|n| n == want)
        .or_else(|| names.iter().position(|n| n.eq_ignore_ascii_case(want)))
}

/// The two ways a choice is made without the pointer (rule 7), in their order.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    /// `--act choose-selection`: the combo's own Selection.
    Selection,
    /// `--act choose-option`: the option's own select or click action.
    Option,
}

/// What follows a step's answer.
#[derive(Debug, PartialEq)]
enum Next {
    /// The combo shows the option.
    Took,
    /// The next way.
    On,
    /// The option is not among those the combo publishes (exit 3).
    NoSuch,
}

/// Whether ANS says something is left open: the combo (or its toggle) EXPANDED, options showing.
fn left_open(ans: &Value) -> bool {
    ans.get("expanded") == Some(&Value::Bool(true))
        || ans.get("showing").and_then(Value::as_i64).unwrap_or(0) > 0
        || names(ans, "states").iter().any(|s| s == "expanded")
}

/// Whether ANS's options are not all there are (the helper stopped short, or lost a call): what they
/// lack is not known to be no option.
fn options_cut(ans: &Value) -> bool {
    ans.get("cut") == Some(&Value::Bool(true))
}

/// After a way answered (RC, ANS) for the option WANT, what next.
fn choose_next(rc: i32, ans: &Value, want: &str) -> Next {
    let opts = names(ans, "options");
    if rc == 0 && ans.get("chose") == Some(&Value::Bool(true)) {
        Next::Took
    } else if !opts.is_empty() && !options_cut(ans) && option_pick(&opts, want).is_none() {
        Next::NoSuch
    } else {
        Next::On
    }
}

/// Whether a `--act read` answer shows the choice WANT.
fn shows(a: &Act, want: &str) -> bool {
    a.rc == 0 && s(&a.ans, "reads").eq_ignore_ascii_case(want)
}

type Bounds = (i64, i64, i64, i64);

/// The options an open list shows: each one's name and the part of it that shows.
#[derive(Debug, Default)]
struct Shown {
    list: Vec<(String, Bounds)>,
    cut: bool,
    open: bool,
}

impl Shown {
    /// From `--act open` or `place`.
    fn of(ans: &Value) -> Shown {
        let places = ans
            .get("places")
            .and_then(Value::as_array)
            .map(|v| v.iter().filter_map(bounds).collect::<Vec<_>>())
            .unwrap_or_default();
        Shown {
            list: names(ans, "options").into_iter().zip(places).collect(),
            cut: options_cut(ans),
            open: left_open(ans),
        }
        .sorted()
    }

    /// From the top down: an app that reuses its rows lists them in another order (Qt Quick).
    fn sorted(mut self) -> Shown {
        self.list.sort_by_key(|(_, b)| (b.1, b.0));
        self
    }

    fn names(&self) -> Vec<String> {
        self.list.iter().map(|o| o.0.clone()).collect()
    }

    /// A row's height: the middle one.
    fn row(&self) -> i64 {
        let mut h: Vec<i64> = self.list.iter().map(|(_, b)| b.3).collect();
        h.sort_unstable();
        h.get(h.len() / 2).copied().unwrap_or(0).max(1)
    }

    /// Where the rows begin and end, and a row's height.
    fn span(&self) -> Span {
        Span {
            top: self.list.first().map_or(0, |(_, b)| b.1),
            end: self.list.iter().map(|(_, b)| b.1 + b.3).max().unwrap_or(0),
            row: self.row(),
        }
    }

    /// The rows with room for another one above them, after the row before.
    fn gaps(&self) -> Vec<usize> {
        let row = self.row();
        let gap = |i: &usize| self.list[*i].1.1 - self.list[i - 1].1.1 - self.list[i - 1].1.3;
        (1..self.list.len()).filter(|i| gap(i) >= row).collect()
    }
}

/// The part of the screen the rows of a look take, from the top down, and a row's height.
#[derive(Clone, Copy, Debug)]
struct Span {
    top: i64,
    end: i64,
    row: i64,
}

/// Where the open list's options are read.
enum List {
    /// Under the combo box (`--act place`).
    Combo,
    /// Qt Quick puts the open list in the window's overlay, not under the combo: the rows the click
    /// brought into the window's listing, which had these before.
    Window(Vec<Control>),
}

/// Which part of an open list is being gone through.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Part {
    /// From where it opened (at the choice it has) down to its end.
    #[default]
    Below,
    /// Back to its start, in one turn.
    ToStart,
    /// From its start down to what was seen already.
    Above,
}

/// What an open list shows, by turns of the wheel until the option is in view or there is no more.
#[derive(Default)]
struct Search {
    seen: Vec<String>,
    last: Vec<String>,
    part: Part,
    /// The notches of the turn before.
    turned: i64,
    /// Looks in a row at which the list stood where the turn before left it.
    stuck: u32,
    /// How many of `seen` were seen from where the list opened down.
    below: usize,
    /// A turn went past rows it never showed: what was not seen is not known to be no option.
    skipped: bool,
    /// Which row is right below which, and the rows with room for more between them: Qt Quick leaves
    /// rows of a still list out of its tree (#679), and says them once they went out of view and back.
    next: HashMap<String, String>,
    holes: Vec<(String, String)>,
    /// All the rows have taken at any look, and where they began at the list's start and ended at its
    /// end: with room for a row there, the first or the last ones are missing (#679).
    view: Option<Span>,
    at_start: Option<i64>,
    at_end: Option<i64>,
    /// Back at the start a second time, for the first rows.
    again: bool,
}

impl Search {
    /// The rows between the two of a hole were seen since: from one to the other with no room left.
    fn filled(&self, hole: &(String, String)) -> bool {
        let mut at = &hole.0;
        for _ in 0..self.next.len() {
            match self.next.get(at) {
                Some(n) if *n == hole.1 => return true,
                Some(n) => at = n,
                None => return false,
            }
        }
        false
    }

    /// Whether all of the list was seen, once it was gone through.
    fn whole(&self) -> bool {
        !self.skipped && !self.short() && self.holes.iter().all(|h| self.filled(h))
    }

    /// SPAN taken into the view.
    fn see(&mut self, span: Span) {
        self.view = Some(self.view.map_or(span, |v| Span {
            top: v.top.min(span.top),
            end: v.end.max(span.end),
            row: v.row.max(span.row),
        }));
    }

    /// Whether SPAN leaves room for a row at either edge of the view: rows are missing there, or the
    /// list is past its end and about to spring back (Qt Quick).
    fn room(&self, span: Span) -> bool {
        self.view
            .is_some_and(|v| v.end - span.end >= v.row || span.top - v.top >= v.row)
    }

    /// Whether rows are missing at the list's end or its start.
    fn short(&self) -> bool {
        self.view
            .is_some_and(|v| self.at_end.is_some_and(|e| v.end - e >= v.row) || self.short_start())
    }

    fn short_start(&self) -> bool {
        self.view
            .zip(self.at_start)
            .is_some_and(|(v, t)| t - v.top >= v.row)
    }

    /// The list shows NAMES (from the top down; GAPS and SPAN: `Shown`'s) and not the option: the notches to turn (down where
    /// positive), or None once all of it was seen. A list counts as at its end when two turns in a row
    /// moved nothing: one turn's answer may come from before the app drew it.
    fn turn(&mut self, names: Vec<String>, gaps: &[usize], span: Span) -> Option<i64> {
        const TO_START: i64 = -600;
        self.see(span);

        for i in 1..names.len() {
            let (a, b) = (names[i - 1].clone(), names[i].clone());
            if !gaps.contains(&i) {
                self.next.insert(a, b);
            } else if !self.holes.contains(&(a.clone(), b.clone())) {
                self.holes.push((a, b));
            }
        }
        for n in &names {
            if !self.seen.contains(n) {
                self.seen.push(n.clone());
            }
        }
        self.stuck = if names == self.last {
            self.stuck + 1
        } else {
            0
        };
        let mut last = std::mem::replace(&mut self.last, names.clone());
        match self.part {
            Part::Below if self.stuck >= 2 => {
                self.part = Part::ToStart;
                self.at_end = Some(span.end);
                self.below = self.seen.len();
                self.stuck = 0;
                return Some(TO_START);
            }
            Part::ToStart if self.stuck < 2 => return Some(TO_START),
            Part::ToStart => {
                self.at_start = Some(span.top);
                if self.again {
                    return None;
                }
                self.part = Part::Above;
                self.stuck = 0;
                last.clear();
            }
            _ => {}
        }
        if self.part == Part::Above {
            let below = &self.seen[..self.below];
            // (from rows above where it opened to rows below, none of either in both looks)
            if last.last().is_some_and(|l| !below.contains(l))
                && !last.iter().any(|n| names.contains(n))
            {
                self.skipped = true;
            }
            if self.stuck >= 2 {
                self.at_end = Some(span.end);
                // The first rows are read once they went out of view and came back.
                if self.short_start() {
                    self.again = true;
                    self.part = Part::ToStart;
                    self.stuck = 0;
                    return Some(TO_START);
                }
                return None;
            }
            if names.iter().all(|n| below.contains(n))
                && !self.short()
                && self.holes.iter().all(|h| self.filled(h))
            {
                return None;
            }
        }
        // The rows the turn before moved, by where the first row is in the look before: 1 to 3 a
        // notch, by toolkit. The next turn aims at over half of what shows, twice the last at most.
        let rows = names.len() as i64;
        let moved = last
            .iter()
            .position(|n| Some(n) == names.first())
            .map(|m| m as i64);
        let n = match moved {
            _ if last.is_empty() => rows / 4,
            Some(0) => self.turned,
            Some(m) => (rows * 6 / 10 * self.turned / m).min(self.turned * 2),
            // (Qt Quick goes past its end and comes back up a little)
            None if last.iter().any(|n| names.contains(n)) => self.turned,
            None => {
                self.skipped = true;
                self.turned / 2
            }
        };
        self.turned = n.clamp(1, 20);
        Some(self.turned)
    }
}

/// The window's controls now (quietly: none when it cannot be read), as `controls` reads them, and
/// whether they are all of them.
fn window_controls(ctx: &mut Ctx, place: &Place) -> (bool, Vec<Control>) {
    let (sels, layer) = place.args();
    let mut c = ctx.clone();
    crate::exit::muted(|| crate::cmd::controls::listing(&mut c, "press", &sels, &layer))
        .map(|(r, l)| (r.whole, l))
        .unwrap_or_default()
}

/// The options a click opened: the rows (list, menu or tree items, options) in view in AFTER that
/// BEFORE did not list (by bus name and path).
fn popup_options<'a>(before: &[Control], after: &'a [Control]) -> Vec<&'a Control> {
    const ROLES: &[&str] = &[
        "list item",
        "menu item",
        "check menu item",
        "radio menu item",
        "option",
        "tree item",
    ];
    after
        .iter()
        .filter(|c| c.in_view && ROLES.contains(&c.role.as_str()))
        .filter(|c| !before.iter().any(|b| b.bus == c.bus && b.path == c.path))
        .collect()
}

/// Escape typed into the window (what a choice left open closed), as `keys --window` types it.
fn escape(ctx: &mut Ctx, place: &Place) -> Res<()> {
    keys::window_for_keys(ctx, "press", &[place.address.clone().into_bytes()])?;
    keys::type_keys(ctx, &[b"Escape"], &[], &[b"combo Escape".to_vec()])
}

/// An option's name as it may be printed: quoted, or by its length when it is the text HIDE holds.
fn option_word(name: &str, hide: Option<&Hide>) -> String {
    match hide.map(|h| h.words(name)) {
        Some(m) if m != name => m,
        _ => controls::quote(name),
    }
}

/// The options as a list for a refusal: `"Red", "Green"`, or `none seen`; the first OPTIONS_SAID.
fn options_words(seen: &[String], hide: Option<&Hide>) -> String {
    const OPTIONS_SAID: usize = 40;
    if seen.is_empty() {
        return "none seen".into();
    }
    let mut l = seen
        .iter()
        .take(OPTIONS_SAID)
        .map(|o| option_word(o, hide))
        .collect::<Vec<_>>()
        .join(", ");
    if seen.len() > OPTIONS_SAID {
        l += &format!(" and {} more", seen.len() - OPTIONS_SAID);
    }
    l
}

/// Waits until the compositor has answered twice: what an app asked of it before (a popup's place) is
/// decided by then, however slow it is, and on its way to the app.
fn compositor_answered(ctx: &Ctx) -> Res<()> {
    for _ in 0..2 {
        crate::hypr::hypr_json(ctx, &["cursorpos"])?;
    }
    Ok(())
}

/// A choice being made (rule 7): the option WANT in the combo box T.
struct Choice<'a> {
    place: &'a Place,
    t: &'a Numbered,
    want: &'a str,
    hide: Option<&'a Hide>,
    /// What was done, in order.
    did: Vec<String>,
    /// The options seen so far.
    seen: Vec<String>,
}

impl Choice<'_> {
    fn call(&self, ctx: &mut Ctx, id: &mut Ident, verb: &str, want: &str) -> Res<Act> {
        call(ctx, self.place, id, self.t, verb, want, b"")
    }

    /// The answer of a choice made: HOW it went, after its name as the list has it.
    fn made(&self, how: &str, at: Option<(i64, i64)>) -> How {
        let name = option_pick(&self.seen, self.want).map_or(self.want, |i| self.seen[i].as_str());
        How {
            way: "choose",
            did: self.did.join("; "),
            answered: true,
            at,
            head: Some(format!("chose {}{how}", option_word(name, self.hide))),
            enter: false,
        }
    }

    /// Exit 3: the option is not in the list (closed again where OPEN).
    fn no_such(&self, ctx: &mut Ctx, open: bool) -> Exit {
        if open && let Err(e) = escape(ctx, self.place) {
            return e;
        }
        say(format!(
            "press: {}: no option named {} among those it shows: {}",
            controls::line(self.t),
            option_word(self.want, self.hide),
            options_words(&self.seen, self.hide)
        ));
        Exit(3)
    }

    /// Exit 1: not chosen, WHY; what was left open closed, and what the combo box shows now said: a
    /// click may have taken another option, and the app then holds that one (#617).
    fn failed(&self, ctx: &mut Ctx, id: &mut Ident, open: bool, why: &str) -> Exit {
        if open && let Err(e) = escape(ctx, self.place) {
            return e;
        }
        let now = tried(|| self.call(ctx, id, "read", ""))
            .map(|a| s(&a.ans, "reads"))
            .unwrap_or_default();
        let now = if now.is_empty() {
            "what it shows now could not be read".into()
        } else {
            format!("it shows {} now", option_word(&now, self.hide))
        };
        say(format!(
            "press: {}: could not choose {}: {why}; {now}; the options seen: {}",
            controls::line(self.t),
            option_word(self.want, self.hide),
            options_words(&self.seen, self.hide)
        ));
        Exit(1)
    }

    /// What LIST shows now.
    fn look(&self, ctx: &mut Ctx, id: &mut Ident, list: &List) -> Res<Shown> {
        match list {
            List::Combo => Ok(Shown::of(&self.call(ctx, id, "place", "")?.ans)),
            List::Window(before) => {
                let (whole, after) = window_controls(ctx, self.place);
                let list: Vec<(String, Bounds)> = popup_options(before, &after)
                    .iter()
                    .filter_map(|c| Some((c.name.clone(), reach(&c.raw)?)))
                    .collect();
                Ok(Shown {
                    open: !list.is_empty(),
                    cut: !whole,
                    list,
                }
                .sorted())
            }
        }
    }

    /// The combo box opened, by its action or else a click on it: where its options are read, and what
    /// they were first.
    fn open(&mut self, ctx: &mut Ctx, id: &mut Ident) -> Res<(List, Shown)> {
        let a = self.call(ctx, id, "open", self.want)?;
        let clicked = s(&a.ans, "need") == "pointer";
        if a.rc != 0 {
            let why = s(&a.ans, "why");
            return Err(self.failed(ctx, id, left_open(&a.ans), &why));
        }
        let mut before = Vec::new();
        let mut shown = Shown::default();
        if clicked {
            before = window_controls(ctx, self.place).1;
            pointer_click(ctx, self.place, self.t, placed(&a.ans, self.t))?;
            self.did.push("pointer click on the combo box".into());
        } else {
            self.did.push(s(&a.ans, "did"));
            shown = Shown::of(&a.ans);
        }
        // (the list can take a moment to show; each look waits half a second for one)
        for _ in 0..3 {
            if !shown.list.is_empty() {
                return Ok((List::Combo, shown));
            }
            shown = self.look(ctx, id, &List::Combo)?;
        }
        if !shown.list.is_empty() {
            return Ok((List::Combo, shown));
        }
        if clicked {
            let list = List::Window(before);
            let first = self.look(ctx, id, &list)?;
            if !first.list.is_empty() {
                return Ok((list, first));
            }
        }
        let why = if clicked {
            "a click on it showed no options the box can read"
        } else {
            "opened, it showed no options the box can read"
        };
        Err(self.failed(ctx, id, shown.open, why))
    }

    /// The place of the option in LIST, which showed FIRST: the same twice with the compositor heard in
    /// between (#617), the wheel turned while it is not in view (#610). A look without it counts once
    /// the next one is the same (#679): the rows are read one by one, and one that changes place, or is
    /// used again for another option, while they are is in neither.
    fn find(&mut self, ctx: &mut Ctx, id: &mut Ident, list: &List, first: Shown) -> Res<Bounds> {
        let end = Instant::now() + Duration::from_secs(30);
        let mut search = Search::default();
        let (mut shown, mut last, mut cut, mut blank) = (first, None, false, 0);
        // (a list past its end rests there for some 0.2 s before it springs back: one with room at an
        // edge has to hold still for longer)
        const SPRING: Duration = Duration::from_millis(600);
        let mut since = Instant::now();
        // (what the list showed at the look before, while it is not known to hold still)
        let mut moving: Option<Vec<(String, Bounds)>> = None;
        loop {
            let names = shown.names();
            let found = option_pick(&names, self.want).map(|i| shown.list[i].1);
            let late = Instant::now() > end;
            if !names.is_empty() {
                blank = 0;
                search.see(shown.span());
            }
            if last != found {
                since = Instant::now();
            }
            let turn = match found {
                Some(b)
                    if last == found
                        && (!search.room(shown.span()) || since.elapsed() >= SPRING) =>
                {
                    self.seen = names;
                    return Ok(b);
                }
                Some(_) => None,
                // (Qt Quick shows no row for a moment while a long turn is under way)
                None if names.is_empty() && blank < 4 && !late => {
                    blank += 1;
                    crate::sig::sleep(Duration::from_millis(250));
                    shown = self.look(ctx, id, list)?;
                    continue;
                }
                None if names.is_empty() => {
                    return Err(self.failed(ctx, id, false, "its list closed by itself"));
                }
                None if !late && moving.as_ref() != Some(&shown.list) => {
                    moving = Some(shown.list);
                    last = None;
                    shown = self.look(ctx, id, list)?;
                    continue;
                }
                None if moving.as_ref() != Some(&shown.list) => None,
                None => {
                    cut |= shown.cut;
                    moving = None;
                    let turn = search.turn(names, &shown.gaps(), shown.span());
                    self.seen.clone_from(&search.seen);
                    if turn.is_none() && !cut && search.whole() {
                        return Err(self.no_such(ctx, true));
                    }
                    if turn.is_none() || late {
                        let why = "not among the options read, and its list was read in part";
                        return Err(self.failed(ctx, id, true, why));
                    }
                    turn
                }
            };
            if late {
                return Err(self.failed(ctx, id, true, "its list does not hold still"));
            }
            last = found;
            if let Some(n) = turn {
                let (x, y, w, h) = shown.list[shown.list.len() / 2].1;
                let sels = [self.place.address.clone().into_bytes()];
                click::scroll_at(ctx, &sels, x + w / 2, y + h / 2, n)?;
            }
            compositor_answered(ctx)?;
            if turn.is_some() {
                crate::sig::sleep(Duration::from_millis(60));
            }
            shown = self.look(ctx, id, list)?;
        }
    }
}

/// Rule 7: the option WANT chosen in the combo box T.
fn choose(
    ctx: &mut Ctx,
    place: &Place,
    id: &mut Ident,
    t: &Numbered,
    want: &str,
    hide: Option<&Hide>,
) -> Res<How> {
    let mut c = Choice {
        place,
        t,
        want,
        hide,
        did: Vec::new(),
        seen: Vec::new(),
    };
    crate::exit::input_sent();
    for step in [Step::Selection, Step::Option] {
        let (verb, way) = match step {
            Step::Selection => ("choose-selection", " by selection"),
            Step::Option => ("choose-option", " by its action"),
        };
        let a = c.call(ctx, id, verb, want)?;
        let opts = names(&a.ans, "options");
        if !opts.is_empty() {
            c.seen = opts;
        }
        let d = s(&a.ans, "did");
        if !d.is_empty() && d != "nothing" {
            c.did.push(d);
        }
        match choose_next(a.rc, &a.ans, want) {
            Next::Took => return Ok(c.made(way, None)),
            Next::NoSuch => return Err(c.no_such(ctx, false)),
            Next::On => {}
        }
    }
    let (list, first) = c.open(ctx, id)?;
    let (x, y, w, h) = c.find(ctx, id, &list, first)?;
    let at = click_point(ctx, place, x + w / 2, y + h / 2, true)?;
    c.did.push("pointer click on the option".into());
    let how = format!(", opened and clicked at {},{}", at.0, at.1);
    // (the app applies a click a moment later: read again for a second at most)
    let mut open = false;
    for i in 0..5 {
        if i > 0 {
            crate::sig::sleep(Duration::from_millis(250));
        }
        match tried(|| c.call(ctx, id, "read", "")) {
            Ok(a) if shows(&a, want) => return Ok(c.made(&how, Some(at))),
            Ok(a) => open = left_open(&a.ans),
            // (the option clicked already: a choice that closed the window or led to another page is
            // said as made, not read back, #602)
            Err(why) => {
                return Ok(c.made(&format!("{how} (not read back: {why})"), Some(at)));
            }
        }
    }
    let why = "neither its selection, the option's action nor a click on it took";
    Err(c.failed(ctx, id, open, why))
}

/// Whether a read answer says FOCUSED.
fn focused(ans: &Value) -> bool {
    names(ans, "states").iter().any(|s| s == "focused")
}

/// T focused for the keyboard (rule 8): its window made the keyboard's as `keys --window` makes it,
/// then (unless it says FOCUSED already) its own way (grab_focus, Set Focus), else a real click on it;
/// FOCUSED read back. The point clicked, when the pointer was used. Not focused: exit 1, nothing typed.
fn focus_field(
    ctx: &mut Ctx,
    place: &Place,
    id: &mut Ident,
    t: &Numbered,
) -> Res<Option<(i64, i64)>> {
    keys::window_for_keys(ctx, "press", &[place.address.clone().into_bytes()])?;
    if focused(&call(ctx, place, id, t, "read", "", b"")?.ans) {
        return Ok(None);
    }
    let f = call(ctx, place, id, t, "focus", "", b"")?;
    let mut at = None;
    let mut how = s(&f.ans, "did");
    if f.ans.get("focused") != Some(&Value::Bool(true)) {
        at = Some(pointer_click(ctx, place, t, placed(&f.ans, t))?);
        how += ", then a pointer click";
    }
    for i in 0..5 {
        if focused(&call(ctx, place, id, t, "read", "", b"")?.ans) {
            return Ok(at);
        }
        if i < 4 {
            crate::sig::sleep(Duration::from_millis(200));
        }
    }
    say(format!(
        "press: {}: it does not say it is focused after {how}: nothing typed",
        controls::line(t)
    ));
    Err(Exit(1))
}

/// The peek's mark for typed text: a SECRET as its length, as `keys --pass` marks one.
fn text_mark(text: &str, secret: bool) -> Vec<u8> {
    if secret {
        return format!("secret {}", text.chars().count()).into_bytes();
    }
    let t: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect();
    format!("text {t}").into_bytes()
}

/// Why TEXT cannot be typed into a field that takes it only by keys (#610), where a newline is Return
/// and a tab the Tab key: Return submits a one-line field before the rest is in, and Tab sends the
/// rest to the next field, MULTI_LINE or not.
fn typed_refusal(text: &str, multi_line: bool) -> Option<&'static str> {
    if text.contains('\t') {
        return Some(
            "it takes its text by keys only, and a tab in it is the Tab key, which would send the rest to the next field (leave the tab out)",
        );
    }
    (text.contains('\n') && !multi_line).then_some(
        "it takes its text by keys only, on one line, and a newline in it is Return, which would submit what is before it (fill it line by line, --enter after each)",
    )
}

/// Rule 6: TEXT into the field T.
fn fill(
    ctx: &mut Ctx,
    place: &Place,
    id: &mut Ident,
    t: &Numbered,
    text: &str,
    secret: bool,
) -> Res<How> {
    let len = text.chars().count();
    crate::exit::input_sent();
    let a = call(ctx, place, id, t, "fill", "", text.as_bytes())?;
    let done = |head: &str, way: &'static str, did: &str, at| How {
        way,
        did: did.into(),
        answered: true,
        at,
        head: Some(head.into()),
        enter: false,
    };
    match fill_verdict(a.rc, &a.ans, secret, len) {
        Fill::Done => Ok(done("filled", "fill", "set text", None)),
        Fill::Unchecked => Ok(done(
            "filled (not read back: the field publishes no text)",
            "fill",
            "set text",
            None,
        )),
        Fill::Differs(w) | Fill::Failed(w) => {
            say(format!("press: {}: {w}", controls::line(t)));
            Err(Exit(1))
        }
        Fill::Keys => {
            if let Some(w) =
                typed_refusal(text, a.ans.get("multi_line") == Some(&Value::Bool(true)))
            {
                say(format!("press: {}: {w}: nothing typed", controls::line(t)));
                return Err(Exit(1));
            }
            let at = focus_field(ctx, place, id, t)?;
            keys::type_keys(
                ctx,
                &[b"ctrl+a", b"BackSpace", b"-T"],
                &[text.as_bytes()],
                &[
                    b"combo ctrl+a".to_vec(),
                    b"combo BackSpace".to_vec(),
                    text_mark(text, secret),
                ],
            )?;
            let mut last = String::new();
            for i in 0..5 {
                // (typed already: a read back that fails is said, not the end, #602)
                let r = match tried(|| call(ctx, place, id, t, "read", "", b"")) {
                    Ok(r) => r,
                    Err(why) => {
                        let head = format!("filled by keys (not read back: {why})");
                        return Ok(done(&head, "keys", "selected all and typed", at));
                    }
                };
                match read_differs(&r.ans, text, len, secret) {
                    None => {
                        return Ok(done("filled by keys", "keys", "selected all and typed", at));
                    }
                    Some(w) => last = w,
                }
                if i < 4 {
                    crate::sig::sleep(Duration::from_millis(200));
                }
            }
            say(format!(
                "press: {}: typed by keys, but {last}",
                controls::line(t)
            ));
            Err(Exit(1))
        }
    }
}

/// `press --text` and `--enter` on T: a field filled, a combo box's option chosen, Return typed.
pub(super) fn act(ctx: &mut Ctx, o: &Opts, place: &Place, t: &Numbered) -> Res<How> {
    crate::lend::refuse_input(ctx)?;
    let mut id = Ident::of(t);
    // (named to the helper as it is; said as it may be printed, #604)
    let t = &o.seen(t, true);
    let role = t.c.role.as_str();
    let field = controls::is_field(role);
    let line = controls::line(t);
    if place.kind != Kind::Window {
        say(format!(
            "press: {line}: --text and --enter are for a window's field: on a layer, click it and type (omabox keys)"
        ));
        return Err(Exit(1));
    }
    if o.text.is_some() && !field && role != "combo box" {
        say(format!(
            "press: {line}: --text fills a field (text, entry, password text) or chooses a combo box's option; this is a {role}"
        ));
        return Err(Exit(1));
    }
    if o.enter && !field {
        say(format!(
            "press: {line}: --enter types Return into a field (text, entry, password text); this is a {role}: press it instead"
        ));
        return Err(Exit(1));
    }
    let text = o
        .text
        .as_ref()
        .map(|v| String::from_utf8_lossy(v).into_owned());
    // A secret: a password field's text, or one given on stdin (`-`): said nowhere but by length.
    let secret = role == "password text" || o.stdin;
    let mut how = match &text {
        Some(x) if field => fill(ctx, place, &mut id, t, x, secret)?,
        Some(x) => choose(ctx, place, &mut id, t, x, o.hide.as_ref())?,
        None => How {
            way: "enter",
            did: String::new(),
            answered: true,
            ..How::default()
        },
    };
    if o.enter {
        let typed = focus_field(ctx, place, &mut id, t).and_then(|at| {
            keys::type_keys(ctx, &[b"Return"], &[], &[b"combo Return".to_vec()])?;
            Ok(at)
        });
        let at = match typed {
            Ok(at) => at,
            Err(e) => {
                if let Some(h) = &how.head {
                    say(format!(
                        "press: {line}: {h} before that: the text is in, only Enter failed"
                    ));
                }
                return Err(e);
            }
        };
        how.enter = true;
        how.at = how.at.or(at);
        if how.did.is_empty() {
            how.did = "Return".into();
        } else {
            how.did += "; Return";
        }
    }
    Ok(how)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_fill_answer_read() {
        let f = |rc, v: Value, secret| fill_verdict(rc, &v, secret, 3);
        assert_eq!(
            f(
                0,
                json!({"did": "set text", "reads": "abc", "equal": true}),
                false
            ),
            Fill::Done
        );
        assert_eq!(
            f(
                0,
                json!({"did": "nothing", "need": "keys", "why": "no EditableText"}),
                false
            ),
            Fill::Keys
        );
        assert_eq!(
            f(
                0,
                json!({"did": "set text", "need": "keys", "why": "refused"}),
                false
            ),
            Fill::Keys,
            "the set refused: the keyboard's way too"
        );
        assert_eq!(
            f(0, json!({"did": "set text", "checked": false}), false),
            Fill::Unchecked
        );
        assert_eq!(
            f(1, json!({"reads": "ABC", "equal": false}), false),
            Fill::Differs(r#"the field now says "ABC""#.into())
        );
        assert_eq!(
            f(
                1,
                json!({"length": 3, "reads_length": 5, "equal": false}),
                true
            ),
            Fill::Differs("the field holds 5 characters, not 3".into()),
            "a secret: by its length, never its text"
        );
        assert_eq!(
            f(1, json!({"reads": "hunter2", "equal": false}), true),
            Fill::Differs("the field holds 7 characters, not 3".into()),
            "a secret given on stdin into a plain field: its text is not said either"
        );
        assert_eq!(
            f(
                1,
                json!({"why": "the app did not answer the set in time"}),
                false
            ),
            Fill::Failed("the app did not answer the set in time".into())
        );
    }

    #[test]
    fn a_read_back_after_keys() {
        assert_eq!(
            read_differs(&json!({"reads": "abc"}), "abc", 3, false),
            None
        );
        assert_eq!(
            read_differs(&json!({"reads": "ABC"}), "abc", 3, false).unwrap(),
            r#"the field now says "ABC""#
        );
        assert_eq!(
            read_differs(&json!({"length": 7}), "hunter2", 7, true),
            None
        );
        assert_eq!(
            read_differs(&json!({"length": 6}), "hunter2", 7, true).unwrap(),
            "the field holds 6 characters, not 7"
        );
    }

    #[test]
    fn options_by_name_then_without_case() {
        let o: Vec<String> = ["Red", "green", "Green"].map(String::from).to_vec();
        assert_eq!(option_pick(&o, "Green"), Some(2));
        assert_eq!(option_pick(&o, "RED"), Some(0));
        assert_eq!(option_pick(&o, "Blue"), None);
    }

    #[test]
    fn the_ways_without_the_pointer_in_order() {
        let n = |rc, v: Value| choose_next(rc, &v, "Green");
        let opts = json!(["Red", "Green", "Blue"]);
        assert_eq!(
            n(0, json!({"chose": true, "reads": "Green", "options": opts})),
            Next::Took
        );
        // Chromium: the Selection refused: on to the option's action.
        assert_eq!(n(1, json!({"chose": false, "options": opts})), Next::On);
        // Qt Quick, GTK 4: no options while closed: on, to open it.
        assert_eq!(n(1, json!({"chose": false, "options": []})), Next::On);
        // An option the combo publishes none of: exit 3 at once, nothing opened.
        let lacks = |cut: bool| json!({"chose": false, "options": ["Red", "Blue"], "cut": cut});
        assert_eq!(n(1, lacks(false)), Next::NoSuch);
        assert_eq!(
            n(1, lacks(true)),
            Next::On,
            "a list read in part proves no absence (#610)"
        );
    }

    #[test]
    fn an_open_list_read() {
        let s = Shown::of(
            &json!({"expanded": false, "showing": 2, "options": ["Red", "Green"], "cut": false,
            "places": [{"x": 1, "y": 2, "w": 3, "h": 4}, {"x": 1, "y": 6, "w": 3, "h": 4}]}),
        );
        assert!(s.open && !s.cut);
        assert_eq!(s.list[1], ("Green".into(), (1, 6, 3, 4)));
        assert!(
            Shown::of(&json!({"options": [], "places": []}))
                .list
                .is_empty()
        );
    }

    /// Rows that fill the view.
    const FULL: Span = Span {
        top: 0,
        end: 240,
        row: 30,
    };

    // #610: a list that shows part of its options is gone through from where it opened down, then from
    // its start to there.
    #[test]
    fn a_list_gone_through_whole() {
        let all: Vec<String> = (0..90).map(|i| format!("o{i}")).collect();
        for (from, rows_a_notch) in [(0, 1), (40, 1), (82, 3), (30, 3)] {
            let (mut top, mut s, mut turns) = (from, Search::default(), 0);
            while let Some(n) = s.turn(all[top as usize..top as usize + 8].to_vec(), &[], FULL) {
                top = (top + rows_a_notch * n).clamp(0, 82);
                turns += 1;
                assert!(
                    turns < 40,
                    "from {from}, {rows_a_notch} rows a notch: {turns}"
                );
            }
            let mut seen = s.seen.clone();
            seen.sort_by_key(|o| o[1..].parse::<u32>().unwrap());
            assert_eq!(seen, all, "each option seen, from {from}");
            assert!(!s.skipped);
        }
        // One that shows whole: a few turns that move nothing.
        let mut s = Search::default();
        let turns =
            std::iter::from_fn(|| s.turn(vec!["Red".into(), "Blue".into()], &[], FULL)).count();
        assert_eq!(turns, 4);
        // The turn back to the start not drawn yet at the look after it: not taken for the start (#679).
        let (mut top, mut s, mut late) = (40i64, Search::default(), true);
        while let Some(n) = s.turn(all[top as usize..top as usize + 8].to_vec(), &[], FULL) {
            if n < -20 && std::mem::take(&mut late) {
                continue;
            }
            top = (top + n).clamp(0, 82);
        }
        assert_eq!(s.seen.len(), all.len());
        // Rows the app leaves out of a still list (o50 to o55, on the way down): gone on for, past what
        // was seen already, and the list not whole while they are missing.
        for ever in [false, true] {
            let (mut top, mut s) = (40i64, Search::default());
            loop {
                let mut list = Shown::default();
                for i in top..top + 8 {
                    if !((50..56).contains(&i) && (ever || s.part == Part::Below)) {
                        list.list
                            .push((all[i as usize].clone(), (0, i * 30, 90, 30)));
                    }
                }
                let Some(n) = s.turn(list.names(), &list.gaps(), list.span()) else {
                    break;
                };
                top = (top + n).clamp(0, 82);
            }
            assert_eq!(s.whole(), !ever);
            assert_eq!(s.seen.len(), if ever { 84 } else { 90 });
        }
        // The last rows (o84 on) or the first (up to o5) left out, there being no row past them to make a hole
        // with: gone back for once they were out of view, and the list not whole while they are missing.
        for (out, from) in [(84..90, 40), (84..90, 0), (0..6, 40), (0..6, 82)] {
            for ever in [false, true] {
                let (mut top, mut s, mut gone, mut turns) = (from, Search::default(), false, 0);
                loop {
                    // (a full view first: the row past each edge is what tells its size)
                    let near = (top..top + 8).any(|i| out.contains(&i));
                    let mut list = Shown::default();
                    for i in top..top + 8 {
                        if !(out.contains(&i) && (ever || !gone)) {
                            let y = (i - top) * 30;
                            list.list.push((all[i as usize].clone(), (0, y, 90, 30)));
                        }
                    }
                    let Some(n) = s.turn(list.names(), &list.gaps(), list.span()) else {
                        break;
                    };
                    top = (top + n).clamp(0, 82);
                    gone |= near && !(top..top + 8).any(|i| out.contains(&i));
                    turns += 1;
                    assert!(turns < 80, "{out:?} left out, from {from}: {turns}");
                }
                assert_eq!(s.whole(), !ever, "{out:?} left out, from {from}");
                assert_eq!(s.seen.len(), if ever { 84 } else { 90 });
            }
        }
        // From above where the list opened to below it with the rows between in no look.
        let mut s = Search {
            seen: all[20..30].to_vec(),
            below: 10,
            part: Part::Above,
            last: all[8..12].to_vec(),
            ..Search::default()
        };
        s.turn(all[20..24].to_vec(), &[], FULL);
        assert!(!s.whole());
        // A list past its end, with room below its last row, is not taken to hold still at once.
        assert!(!s.room(FULL) && s.room(Span { end: 180, ..FULL }));
        // A notch that jumps past a page: said to be skipped, not to be all.
        let mut s = Search::default();
        s.turn(all[0..4].to_vec(), &[], FULL);
        s.turn(all[9..13].to_vec(), &[], FULL);
        assert!(s.skipped);
    }

    #[test]
    fn a_text_typed_by_keys_holds_no_key_that_leaves_the_field() {
        assert_eq!(typed_refusal("one two", false), None);
        assert!(typed_refusal("one\ntwo", false).unwrap().contains("submit"));
        assert_eq!(
            typed_refusal("one\ntwo", true),
            None,
            "a text area's new line"
        );
        assert!(typed_refusal("one\ttwo", true).unwrap().contains("Tab key"));
    }

    #[test]
    fn the_options_a_click_opened() {
        let c = |path: &str, role: &str, name: &str, in_view: bool| {
            Control::from_value(&json!({
                "bus": ":1.5", "path": path, "role": role, "name": name, "value": null,
                "states": [], "x": 1, "y": 2, "w": 3, "h": 4, "in_view": in_view, "in": null,
                "how": {"how": "action", "action": "Press", "index": 0}
            }))
            .unwrap()
        };
        let before = vec![
            c("/1", "combo box", "Colour", true),
            c("/2", "list item", "alpha", true),
        ];
        let after = vec![
            c("/1", "combo box", "Colour", true),
            c("/2", "list item", "alpha", true),
            c("/3", "list item", "Red", true),
            c("/4", "list item", "Green", true),
            c("/5", "list item", "Blue", false),
            c("/6", "button", "OK", true),
        ];
        let names: Vec<&str> = popup_options(&before, &after)
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(names, ["Red", "Green"], "new rows in view only");
    }

    #[test]
    fn an_option_given_on_stdin_is_not_named() {
        let h = Hide::new("green");
        let o: Vec<String> = ["Red", "Green"].map(String::from).to_vec();
        assert_eq!(options_words(&o, None), r#""Red", "Green""#);
        assert_eq!(
            options_words(&o, Some(&h)),
            r#""Red", (hidden: 5 characters)"#
        );
    }

    #[test]
    fn typed_text_marked_as_keys_marks_it() {
        assert_eq!(text_mark("hunter2", true), b"secret 7");
        assert_eq!(text_mark("a\nb", false), b"text a b");
    }
}
