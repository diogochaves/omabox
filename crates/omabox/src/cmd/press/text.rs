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
//!   a real click on it) and the option clicked with the pointer. An option that is not among those
//!   seen: exit 3 with them; none took: Escape where something was left open, exit 1.
//! - --enter (rule 8): the field focused (as above), FOCUSED read back with its window the active one
//!   (made so as `keys --window` makes it: GTK 3 says FOCUSED only then), and only then Return typed
//!   through the box's keyboard. Not focused: exit 1, nothing typed. Never the field's `activate`.

use super::{How, Opts, Place, bounds, click_point, pointer_click, tried};
use crate::cmd::{keys, tree};
use crate::controls::{self, Control, Kind, Numbered};
use crate::exec::{Redir, feed, pipe};
use crate::exit::{Ctx, Exit, Res, say};
use crate::hide::Hide;
use serde_json::Value;
use std::os::fd::AsRawFd;
use std::time::Duration;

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

/// `omabox-tree --act VERB` on ID in PLACE, EXTRA after its words, STDIN (fill's text) on its stdin.
/// Exit 3 (said) when the control is stale but for a name the app changed, which is asked again once;
/// a read that failed otherwise is said as `tree` says it (exit 1).
fn call(
    ctx: &mut Ctx,
    place: &Place,
    id: &mut Ident,
    t: &Numbered,
    verb: &str,
    extra: &[&str],
    stdin: Option<&[u8]>,
) -> Res<Act> {
    let (sels, layer) = place.args();
    for again in [false, true] {
        let mut targs: Vec<Vec<u8>> = [
            "--act", verb, "--bus", &id.bus, "--path", &id.path, "--role", &id.role, "--name",
            &id.name,
        ]
        .iter()
        .map(|w| w.as_bytes().to_vec())
        .collect();
        targs.extend(extra.iter().map(|w| w.as_bytes().to_vec()));
        let r = match stdin {
            None => tree::read(ctx, "press", &sels, &layer, targs, true)?,
            Some(data) => {
                let Ok((rd, w)) = pipe() else {
                    return Err(ctx.die("press: could not make a pipe for the helper"));
                };
                let f = feed(w, data.to_vec());
                let r = {
                    let _in = Redir::to(0, rd.as_raw_fd());
                    tree::read(ctx, "press", &sels, &layer, targs, true)
                };
                drop(rd);
                let _ = f.join();
                r?
            }
        };
        let ans: Value = serde_json::from_slice(&r.out).unwrap_or(Value::Null);
        match r.rc {
            0 | 1 => return Ok(Act { rc: r.rc, ans }),
            3 if s(&ans, "stale") == "name" && !again && !s(&ans, "name").is_empty() => {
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

/// The steps of a choice (rule 7), in their order.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    /// `--act choose-selection`: the combo's own Selection.
    Selection,
    /// `--act choose-option`: the option's own select or click action.
    Option,
    /// `--act open --option`: opened by an action, the option's place read.
    Open,
    /// `--act open --option` again, after the pointer opened it.
    Reopen,
    /// `--act read` after the option was clicked: the combo's shown choice.
    Confirm,
}

/// What follows a step's answer.
#[derive(Debug, PartialEq)]
enum Next {
    /// The combo shows the option.
    Took,
    /// That step next.
    Try(Step),
    /// The option shows at X,Y (the window's coordinates): click it, then Confirm.
    ClickOption(i64, i64),
    /// Nothing opens it but the pointer: click it, then Reopen.
    ClickCombo,
    /// The option is not among the options seen (exit 3); ESCAPE: something was left open.
    NoSuch { escape: bool },
    /// None took (exit 1).
    Failed { escape: bool },
}

/// Whether ANS says something is left open: the combo (or its toggle) EXPANDED, options showing.
fn left_open(ans: &Value) -> bool {
    ans.get("expanded") == Some(&Value::Bool(true))
        || ans.get("showing").and_then(Value::as_i64).unwrap_or(0) > 0
        || names(ans, "states").iter().any(|s| s == "expanded")
}

/// The choice's state machine: after STEP answered (RC, ANS) for the option WANT, what next.
fn choose_next(step: Step, rc: i32, ans: &Value, want: &str) -> Next {
    let opts = names(ans, "options");
    let absent = !opts.is_empty() && option_pick(&opts, want).is_none();
    match step {
        Step::Selection | Step::Option => {
            if rc == 0 && ans.get("chose") == Some(&Value::Bool(true)) {
                Next::Took
            } else if absent {
                Next::NoSuch { escape: false }
            } else if step == Step::Selection {
                Next::Try(Step::Option)
            } else {
                Next::Try(Step::Open)
            }
        }
        Step::Open | Step::Reopen => {
            if rc == 0 && s(ans, "need") == "pointer" {
                return if step == Step::Open {
                    Next::ClickCombo
                } else {
                    Next::Failed { escape: false }
                };
            }
            if rc == 0
                && let Some((x, y, w, h)) = ans.get("option").and_then(bounds)
                && w > 0
                && h > 0
            {
                return Next::ClickOption(x + w / 2, y + h / 2);
            }
            let escape = left_open(ans);
            if absent {
                Next::NoSuch { escape }
            } else {
                Next::Failed { escape }
            }
        }
        Step::Confirm => {
            let reads = s(ans, "reads");
            if rc == 0 && (reads == want || reads.eq_ignore_ascii_case(want)) {
                Next::Took
            } else {
                Next::Failed {
                    escape: left_open(ans),
                }
            }
        }
    }
}

/// The window's controls now (quietly: none when it cannot be read), as `controls` reads them.
fn window_controls(ctx: &mut Ctx, place: &Place) -> Vec<Control> {
    let (sels, layer) = place.args();
    let mut c = ctx.clone();
    crate::exit::muted(|| crate::cmd::controls::listing(&mut c, "press", &sels, &layer))
        .map(|(_, l)| l)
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

/// The options as a list for a refusal: `"Red", "Green"`, or `none seen`.
fn options_words(seen: &[String], hide: Option<&Hide>) -> String {
    if seen.is_empty() {
        return "none seen".into();
    }
    seen.iter()
        .map(|o| option_word(o, hide))
        .collect::<Vec<_>>()
        .join(", ")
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
    let mut seen: Vec<String> = Vec::new();
    let mut did: Vec<String> = Vec::new();
    let mut at: Option<(i64, i64)> = None;
    let mut step = Step::Selection;
    let mut reopen_tries = 0;
    let mut before: Vec<Control> = Vec::new();
    crate::exit::input_sent();
    loop {
        let a = match step {
            Step::Selection => call(
                ctx,
                place,
                id,
                t,
                "choose-selection",
                &["--option", want],
                None,
            )?,
            Step::Option => call(
                ctx,
                place,
                id,
                t,
                "choose-option",
                &["--option", want],
                None,
            )?,
            Step::Open | Step::Reopen => {
                call(ctx, place, id, t, "open", &["--option", want], None)?
            }
            Step::Confirm => {
                // (the app applies a click a moment later: read again for a second at most)
                let mut look = || tried(|| call(ctx, place, id, t, "read", &[], None));
                let mut a = look();
                for _ in 0..4 {
                    match &a {
                        Ok(x) if choose_next(step, x.rc, &x.ans, want) != Next::Took => {}
                        _ => break,
                    }
                    crate::sig::sleep(Duration::from_millis(250));
                    a = look();
                }
                match a {
                    Ok(a) => a,
                    // (the option clicked already: a choice that closed the window or led to another
                    // page is said as made, not read back, #602)
                    Err(why) => {
                        let name = option_pick(&seen, want).map_or(want, |i| seen[i].as_str());
                        let (x, y) = at.unwrap_or_default();
                        let head = format!(
                            "chose {}, opened and clicked at {x},{y} (not read back: {why})",
                            option_word(name, hide)
                        );
                        return Ok(How {
                            way: "choose",
                            did: did.join("; "),
                            answered: true,
                            at,
                            head: Some(head),
                            enter: false,
                        });
                    }
                }
            }
        };
        let opts = names(&a.ans, "options");
        if !opts.is_empty() {
            seen = opts;
        }
        let d = s(&a.ans, "did");
        if !d.is_empty() && !d.starts_with("nothing") && step != Step::Confirm {
            did.push(d);
        }
        let shown_name = option_pick(&seen, want).map_or(want.to_string(), |i| seen[i].clone());
        match choose_next(step, a.rc, &a.ans, want) {
            Next::Took => {
                let way = match step {
                    Step::Selection => " by selection".to_string(),
                    Step::Option => " by its action".to_string(),
                    _ => match at {
                        Some((x, y)) => format!(", opened and clicked at {x},{y}"),
                        None => ", opened and clicked".to_string(),
                    },
                };
                return Ok(How {
                    way: "choose",
                    did: did.join("; "),
                    answered: true,
                    at,
                    head: Some(format!("chose {}{way}", option_word(&shown_name, hide))),
                    enter: false,
                });
            }
            Next::Try(n) => step = n,
            Next::ClickOption(x, y) => {
                at = Some(click_point(ctx, place, x, y)?);
                did.push("pointer click on the option".into());
                step = Step::Confirm;
            }
            Next::ClickCombo => {
                before = window_controls(ctx, place);
                pointer_click(ctx, place, t, bounds(&a.ans).or(bounds(&t.c.raw)))?;
                did.push("pointer click on the combo box".into());
                step = Step::Reopen;
                crate::sig::sleep(Duration::from_millis(250));
            }
            Next::Failed { escape: false }
                if step == Step::Reopen && s(&a.ans, "need") == "pointer" && reopen_tries < 3 =>
            {
                // (the popup the click opens can take a moment to show)
                reopen_tries += 1;
                crate::sig::sleep(Duration::from_millis(250));
            }
            Next::Failed { escape: false }
                if step == Step::Reopen && s(&a.ans, "need") == "pointer" =>
            {
                // Qt Quick puts the open list in the window's overlay, not under the combo: the
                // options are the rows the click brought into the window's listing.
                let after = window_controls(ctx, place);
                let new = popup_options(&before, &after);
                if new.is_empty() {
                    say(format!(
                        "press: {}: could not choose {}: a click on it showed no options the box can read",
                        controls::line(t),
                        option_word(want, hide)
                    ));
                    return Err(Exit(1));
                }
                seen = new.iter().map(|c| c.name.clone()).collect();
                let Some(i) = option_pick(&seen, want) else {
                    escape(ctx, place)?;
                    say(format!(
                        "press: {}: no option named {} among those it shows: {}",
                        controls::line(t),
                        option_word(want, hide),
                        options_words(&seen, hide)
                    ));
                    return Err(Exit(3));
                };
                let Some((x, y, w, h)) = bounds(&new[i].raw).filter(|b| b.2 > 0 && b.3 > 0) else {
                    escape(ctx, place)?;
                    say(format!(
                        "press: {}: the option {} has no place to click",
                        controls::line(t),
                        option_word(want, hide)
                    ));
                    return Err(Exit(1));
                };
                at = Some(click_point(ctx, place, x + w / 2, y + h / 2)?);
                did.push("pointer click on the option".into());
                step = Step::Confirm;
            }
            Next::NoSuch { escape: esc } => {
                if esc {
                    escape(ctx, place)?;
                }
                say(format!(
                    "press: {}: no option named {} among those it shows: {}",
                    controls::line(t),
                    option_word(want, hide),
                    options_words(&seen, hide)
                ));
                return Err(Exit(3));
            }
            Next::Failed { escape: esc } => {
                if esc {
                    escape(ctx, place)?;
                }
                let why = s(&a.ans, "why");
                say(format!(
                    "press: {}: could not choose {}: neither its selection, the option's action nor a click on it took{}{}; the options seen: {}",
                    controls::line(t),
                    option_word(want, hide),
                    if why.is_empty() { "" } else { " (" },
                    if why.is_empty() {
                        String::new()
                    } else {
                        format!("{why})")
                    },
                    options_words(&seen, hide)
                ));
                return Err(Exit(1));
            }
        }
    }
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
    if focused(&call(ctx, place, id, t, "read", &[], None)?.ans) {
        return Ok(None);
    }
    let f = call(ctx, place, id, t, "focus", &[], None)?;
    let mut at = None;
    let mut how = s(&f.ans, "did");
    if f.ans.get("focused") != Some(&Value::Bool(true)) {
        at = Some(pointer_click(
            ctx,
            place,
            t,
            bounds(&f.ans).or(bounds(&t.c.raw)),
        )?);
        how += ", then a pointer click";
    }
    for i in 0..5 {
        if focused(&call(ctx, place, id, t, "read", &[], None)?.ans) {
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
    let a = call(ctx, place, id, t, "fill", &[], Some(text.as_bytes()))?;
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
                let r = match tried(|| call(ctx, place, id, t, "read", &[], None)) {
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
    fn the_choice_steps_in_order() {
        let n = |step, rc, v: Value| choose_next(step, rc, &v, "Green");
        let opts = json!(["Red", "Green", "Blue"]);
        // GTK 3: its own Selection takes.
        assert_eq!(
            n(
                Step::Selection,
                0,
                json!({"chose": true, "reads": "Green", "options": opts})
            ),
            Next::Took
        );
        // Chromium: the Selection refused, the option's action takes.
        assert_eq!(
            n(Step::Selection, 1, json!({"chose": false, "options": opts})),
            Next::Try(Step::Option)
        );
        assert_eq!(
            n(Step::Option, 0, json!({"chose": true, "options": opts})),
            Next::Took
        );
        // Qt Quick, GTK 4: no options while closed: on to open it.
        assert_eq!(
            n(Step::Selection, 1, json!({"chose": false, "options": []})),
            Next::Try(Step::Option)
        );
        assert_eq!(
            n(Step::Option, 1, json!({"chose": false, "options": []})),
            Next::Try(Step::Open)
        );
        // An option the combo publishes none of: exit 3 at once, nothing opened.
        assert_eq!(
            n(
                Step::Selection,
                1,
                json!({"chose": false, "options": ["Red", "Blue"]})
            ),
            Next::NoSuch { escape: false }
        );
        // Opened: the option's place, its middle clicked.
        assert_eq!(
            n(
                Step::Open,
                0,
                json!({"expanded": true, "showing": 3, "options": opts,
                "option": {"x": 10, "y": 100, "w": 80, "h": 20}})
            ),
            Next::ClickOption(50, 110)
        );
        // No action opens it: the pointer, then read again; still nothing: it failed.
        assert_eq!(
            n(Step::Open, 0, json!({"did": "nothing", "need": "pointer"})),
            Next::ClickCombo
        );
        assert_eq!(
            n(
                Step::Reopen,
                0,
                json!({"did": "nothing", "need": "pointer"})
            ),
            Next::Failed { escape: false }
        );
        // Opened, the option not among those showing: closed again, exit 3.
        assert_eq!(
            n(
                Step::Open,
                1,
                json!({"expanded": true, "showing": 2, "options": ["Red", "Blue"], "option": null})
            ),
            Next::NoSuch { escape: true }
        );
        assert_eq!(
            n(
                Step::Reopen,
                1,
                json!({"expanded": false, "showing": 0, "options": []})
            ),
            Next::Failed { escape: false }
        );
        // The click read back.
        assert_eq!(
            n(Step::Confirm, 0, json!({"reads": "Green", "states": []})),
            Next::Took
        );
        assert_eq!(
            n(
                Step::Confirm,
                0,
                json!({"reads": "Red", "states": ["expanded"]})
            ),
            Next::Failed { escape: true }
        );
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
