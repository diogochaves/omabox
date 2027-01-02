//! The numbers `omabox controls` gives a window's controls (#597, rule 10, NOTES finding 928), and
//! what `press` and its answer need of them. Pure: no box, no file; `cmd/controls.rs` reads the
//! helper (`omabox-tree --controls`), loads and saves the numbers file under its lock, and calls these.
//!
//! - One counter per box. A control is known by its window (kind, address, pid) and the accessible's
//!   bus name and object path, both opaque (GTK 4's paths are the app's own, not `/org/a11y/...`),
//!   with its role. A text item of a layer (no bus identity) is known by its text.
//! - A control keeps its number while its window lists it with that role ([`renumber`]); anything
//!   else new gets the next number; no number is ever given twice ([`Numbers::next`] only grows).
//! - A listing is numbered whole, then filtered for printing ([`shown`]); only what was printed has
//!   its name and states recorded as last printed ([`Numbers::printed`]), which the stale check
//!   ([`stale_check`]) compares with: a press must name what the agent saw.
//! - A walk cut short retires nothing; a whole one retires the window's numbers it no longer lists; a
//!   window gone has its numbers retired when noticed ([`Numbers::retire_gone`]).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Retired entries kept (the oldest dropped past it): a `press` on one says it is gone; past it,
/// that there is no such number. Their numbers stay used: `next` never goes back.
pub const RETIRED_KEEP: usize = 2000;

/// What a control's number belongs to: a window or a layer surface.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Window,
    Layer,
}

/// The window (or layer) a listing is of: Hyprland's address and the client's pid; `label` its words
/// for a message (a window's class and title, a layer's namespace).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Win {
    pub kind: Kind,
    pub address: String,
    pub pid: i64,
    pub label: String,
}

/// A control as the helper lists it (one object of `omabox-tree --controls`), its object kept whole
/// in `raw` for `--json`.
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub bus: String,
    pub path: String,
    pub role: String,
    pub name: String,
    /// What describes one with no name (an icon's tooltip, #702); None for one that has a name.
    pub description: Option<String>,
    pub value: Option<String>,
    pub states: Vec<String>,
    pub in_view: bool,
    /// The row, tab or dialog it sits in (the helper's `in`).
    pub inside: Option<String>,
    /// How a press would go: action, select, pointer, disabled or refused (the helper's `how.how`).
    pub how: String,
    pub raw: Value,
}

impl Control {
    /// One object of the helper's array; None for one without a role.
    pub fn from_value(v: &Value) -> Option<Control> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        Some(Control {
            bus: s("bus").unwrap_or_default(),
            path: s("path").unwrap_or_default(),
            role: s("role")?,
            name: s("name").unwrap_or_default(),
            description: s("description"),
            value: s("value"),
            states: strings(v.get("states")),
            in_view: v.get("in_view").and_then(Value::as_bool).unwrap_or(true),
            inside: s("in"),
            how: v
                .get("how")
                .and_then(|h| h.get("how"))
                .and_then(Value::as_str)
                .unwrap_or("pointer")
                .to_string(),
            raw: v.clone(),
        })
    }

    /// A layer's text item (`tree --layer --json`'s `text` node, the shell's text, #467) as a control
    /// to press with the pointer: role `text item`, no bus identity.
    pub fn text_item(v: &Value) -> Option<Control> {
        let name = v.get("name").and_then(Value::as_str)?.to_string();
        let states = strings(v.get("states"));
        let mut raw = serde_json::json!({
            "bus": "", "path": "", "role": "text item", "name": name, "value": null, "states": states,
        });
        for k in ["x", "y", "w", "h"] {
            if let (Some(n), Value::Object(m)) = (v.get(k), &mut raw) {
                m.insert(k.to_string(), n.clone());
            }
        }
        if let Value::Object(m) = &mut raw {
            m.insert("in_view".into(), Value::Bool(true));
            m.insert("in".into(), Value::Null);
            m.insert("how".into(), serde_json::json!({"how": "pointer"}));
        }
        Control::from_value(&raw)
    }

    /// Whether C is this control, by identity (bus name, path and role; a text item by its text).
    fn same(&self, bus: &str, path: &str, role: &str, name: &str) -> bool {
        self.bus == bus
            && self.path == path
            && self.role == role
            && (!self.path.is_empty() || self.name == name)
    }
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// The helper's array (its stdout) as controls; Err: it is not one.
pub fn parse(out: &[u8]) -> Result<Vec<Control>, String> {
    match serde_json::from_slice::<Value>(out) {
        Ok(v) => of_array(&v),
        Err(e) => Err(e.to_string()),
    }
}
/// parse, of the array itself.
pub fn of_array(v: &Value) -> Result<Vec<Control>, String> {
    let a = v.as_array().ok_or("not a JSON array")?;
    Ok(a.iter().filter_map(Control::from_value).collect())
}

/// A layer's text items, from `tree --layer --json`'s array: its `text` nodes.
pub fn text_items(out: &[u8]) -> Vec<Control> {
    match serde_json::from_slice::<Value>(out) {
        Ok(Value::Array(a)) => a
            .iter()
            .filter(|v| v.get("role").and_then(Value::as_str) == Some("text"))
            .filter_map(Control::text_item)
            .collect(),
        _ => Vec::new(),
    }
}

/// The helper's one line for a walk cut short (#597 step 3), as `omabox-tree: read: cut` with its
/// prefix (tree::read takes it off) or without; `controls: cut` from a helper of 1.16 or before, in
/// a box started by it.
const CUT_LINES: [&[u8]; 2] = [b"read: cut", b"controls: cut"];
fn is_cut_line(l: &[u8]) -> bool {
    CUT_LINES.contains(&bare_line(l))
}
fn bare_line(l: &[u8]) -> &[u8] {
    l.strip_prefix(b"omabox-tree: ")
        .unwrap_or(l)
        .trim_ascii_end()
}

/// The helper's line for a --find that found nothing and looks through long texts to their end (#671).
/// A helper of 1.20 or before, in a box started by it, looks at 4000 characters of each and says none.
const TO_THE_END: &[u8] = b"find: to the end";

/// Whether the helper whose words WHY are looks through long texts, by that line.
pub fn looks_to_the_end(why: &[u8]) -> bool {
    why.split(|&c| c == b'\n')
        .any(|l| bare_line(l) == TO_THE_END)
}

/// Whether the helper read the window whole: a walk stopped at its deadline, at its node budget, or
/// by an app that stopped answering adds its machine line (`omabox-tree: read: cut`, matched whole);
/// the words for people before it (tools/tree's walk_cut_note, `stopped at N nodes`) count too, for a
/// helper from before that line, at a line's start only: `nothing in the window holds "stopped at"`
/// quotes what the caller looked for. The one reader is tree::read (Reading.whole).
pub fn walk_whole(why: &[u8]) -> bool {
    !why.split(|&c| c == b'\n').any(|l| {
        let w = l.strip_prefix(b"omabox-tree: ").unwrap_or(l);
        is_cut_line(l)
            || w.starts_with(b"stopped at ")
            || w.starts_with(b"the app stopped answering")
    })
}

/// The helper's words for people: its machine lines (walk_whole's, looks_to_the_end's) left out.
pub fn why_words(why: &[u8]) -> Vec<u8> {
    let kept: Vec<&[u8]> = why
        .split(|&c| c == b'\n')
        .filter(|l| !is_cut_line(l) && bare_line(l) != TO_THE_END)
        .collect();
    let mut out = kept.join(&b'\n');
    while out.last() == Some(&b'\n') {
        out.pop();
    }
    out
}

/// One number of the box's file: whose it is, the control's identity, and what was last printed.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub n: u64,
    pub kind: Kind,
    pub address: String,
    pub pid: i64,
    pub label: String,
    pub bus: String,
    pub path: String,
    pub role: String,
    /// The name and states as last printed (as first listed, until printed). Never the value: nothing
    /// compares it, and it is what a field holds (#604).
    pub name: String,
    pub states: Vec<String>,
    /// The row, tab or dialog it was in as last printed (empty: none), as `name` is (#609): a page
    /// that keeps a row's button and puts other data in the row keeps the button's path and name too.
    /// None: a file from an omabox that did not record it.
    #[serde(default)]
    pub inside: Option<String>,
    /// No longer listed (a whole walk without it, or its window gone): never given again.
    #[serde(default)]
    pub retired: bool,
}

impl Entry {
    fn of(&self, w: &Win) -> bool {
        self.kind == w.kind && self.address == w.address && self.pid == w.pid
    }
}

/// The box's numbers file (`<box dir>/controls.json`): the next number, and every number given.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Numbers {
    pub next: u64,
    pub entries: Vec<Entry>,
}

impl Default for Numbers {
    fn default() -> Self {
        Numbers {
            next: 1,
            entries: Vec::new(),
        }
    }
}

/// A control with its number.
#[derive(Clone, Debug, PartialEq)]
pub struct Numbered {
    pub n: u64,
    pub c: Control,
}

impl Numbers {
    /// The file's bytes as numbers; a file that does not read is a new one, its counter past every
    /// number it still names (so a damaged file never hands out a number twice that it shows).
    pub fn load(bytes: &[u8]) -> Numbers {
        serde_json::from_slice::<Numbers>(bytes).unwrap_or_default()
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut v = serde_json::to_vec(self).unwrap_or_default();
        v.push(b'\n');
        v
    }

    /// Number N's entry, live or retired.
    pub fn get(&self, n: u64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.n == n)
    }

    /// Records what was printed of SHOWN (as [`shown`] picked it): the name and states the
    /// stale check holds a press to.
    pub fn printed(&mut self, shown: &[&Numbered]) {
        for s in shown {
            if let Some(e) = self.entries.iter_mut().find(|e| e.n == s.n) {
                e.name.clone_from(&s.c.name);
                e.states.clone_from(&s.c.states);
                e.inside = Some(s.c.inside.clone().unwrap_or_default());
            }
        }
    }

    /// The names and window titles that hold H's text, by their length (#604). A control named so
    /// is then stale for a later `press N` until it is listed again.
    pub fn hide(&mut self, h: &crate::hide::Hide) {
        for e in &mut self.entries {
            e.name = h.words(&e.name);
            e.label = h.line(&e.label);
            e.inside = e.inside.as_deref().map(|r| h.words(r));
        }
    }

    /// Retires the numbers of every window or layer not in LIVE (their kind and address): gone.
    pub fn retire_gone(&mut self, live: &[(Kind, String)]) {
        for e in self.entries.iter_mut().filter(|e| !e.retired) {
            if !live.iter().any(|(k, a)| *k == e.kind && *a == e.address) {
                e.retired = true;
            }
        }
        self.prune();
    }

    /// Drops the oldest retired entries past RETIRED_KEEP (their numbers stay used).
    fn prune(&mut self) {
        let retired = self.entries.iter().filter(|e| e.retired).count();
        if retired <= RETIRED_KEEP {
            return;
        }
        let mut drop = retired - RETIRED_KEEP;
        self.entries.retain(|e| {
            if e.retired && drop > 0 {
                drop -= 1;
                return false;
            }
            true
        });
    }
}

/// Numbers LISTED, the whole listing of W: a control W listed before with that identity keeps its
/// number, any other gets the next one. When WHOLE (the walk was not cut short), W's numbers not
/// The numbers W's text items had, retired where LISTED holds more or fewer items of the same words
/// (#611): only their order tells those apart, so which one went or came is not known.
fn retire_alike(numbers: &mut Numbers, w: &Win, listed: &[Control]) {
    for c in listed.iter().filter(|c| c.path.is_empty()) {
        let now = listed
            .iter()
            .filter(|x| x.same(&c.bus, &c.path, &c.role, &c.name))
            .count();
        let mut had: Vec<&mut Entry> = numbers
            .entries
            .iter_mut()
            .filter(|e| !e.retired && e.of(w) && c.same(&e.bus, &e.path, &e.role, &e.name))
            .collect();
        if had.len() != now {
            had.iter_mut().for_each(|e| e.retired = true);
        }
    }
}

/// listed now are retired. Returns the listing numbered, in its order.
pub fn renumber(
    numbers: &mut Numbers,
    w: &Win,
    listed: Vec<Control>,
    whole: bool,
) -> Vec<Numbered> {
    let mut used: Vec<u64> = Vec::with_capacity(listed.len());
    let mut out = Vec::with_capacity(listed.len());
    numbers.next = numbers
        .next
        .max(numbers.entries.iter().map(|e| e.n + 1).max().unwrap_or(1));
    retire_alike(numbers, w, &listed);
    for c in listed {
        let kept = numbers.entries.iter().find(|e| {
            !e.retired
                && e.of(w)
                && !used.contains(&e.n)
                && c.same(&e.bus, &e.path, &e.role, &e.name)
        });
        let n = if let Some(e) = kept {
            e.n
        } else {
            let n = numbers.next;
            numbers.next += 1;
            numbers.entries.push(Entry {
                n,
                kind: w.kind,
                address: w.address.clone(),
                pid: w.pid,
                label: w.label.clone(),
                bus: c.bus.clone(),
                path: c.path.clone(),
                role: c.role.clone(),
                name: c.name.clone(),
                states: c.states.clone(),
                inside: Some(c.inside.clone().unwrap_or_default()),
                retired: false,
            });
            n
        };
        used.push(n);
        out.push(Numbered { n, c });
    }
    if whole {
        for e in numbers.entries.iter_mut() {
            if !e.retired && e.of(w) && !used.contains(&e.n) {
                e.retired = true;
            }
        }
    }
    numbers.prune();
    out
}

/// What `--find`, `--role` and `--limit` leave of a numbered listing to print, and how many more
/// matched past the limit. FIND: any case, in the role, name, description, value or row; ROLE: the role, any case.
pub fn shown<'a>(
    all: &'a [Numbered],
    find: Option<&str>,
    role: Option<&str>,
    limit: Option<usize>,
) -> (Vec<&'a Numbered>, usize) {
    let find = find.map(str::to_lowercase);
    let hits: Vec<&Numbered> = all
        .iter()
        .filter(|x| role.is_none_or(|r| x.c.role.eq_ignore_ascii_case(r)))
        .filter(|x| {
            find.as_ref().is_none_or(|f| {
                [
                    Some(&x.c.role),
                    Some(&x.c.name),
                    x.c.description.as_ref(),
                    x.c.value.as_ref(),
                    x.c.inside.as_ref(),
                ]
                .into_iter()
                .flatten()
                .any(|s| s.to_lowercase().contains(f.as_str()))
            })
        })
        .collect();
    let cap = limit.unwrap_or(usize::MAX);
    let more = hits.len().saturating_sub(cap);
    (hits.into_iter().take(cap).collect(), more)
}

/// A value or name cut for the text view, ending in an ellipsis past N characters.
pub fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut c: String = s.chars().take(n - 1).collect();
    c.push('…');
    c
}

/// Whether ROLE is an editable field's (controls.h's FIELD_ROLES): what `press --text` fills.
pub fn is_field(role: &str) -> bool {
    matches!(role, "text" | "entry" | "password text")
}

/// One control's line: `12 button "Approve" in "Invoice 7" [disabled]`; a field's value after its
/// name (`=VALUE`), what describes one with no name (`button described "Delete the row"`), its states, `(out of view)` for one outside its viewport, and the way a press
/// goes only where it is not its plain action (`pointer`, `refused`). A field never says `pointer`:
/// it is filled (`press --text`), not pressed, and the hint would mislead (#597 step 5).
pub fn line(x: &Numbered) -> String {
    let c = &x.c;
    let mut l = format!("{} {}", x.n, c.role);
    if !c.name.is_empty() {
        l += &format!(" {}", quote(&cut(&c.name, 80)));
    } else if let Some(d) = &c.description {
        l += &format!(" described {}", quote(&cut(d, 80)));
    }
    if let Some(v) = &c.value
        && *v != c.name
    {
        l += &format!(" ={}", quote(&cut(v, 40)));
    }
    if let Some(r) = &c.inside {
        l += &format!(" in {}", quote(&cut(r, 40)));
    }
    if !c.states.is_empty() {
        l += &format!(" [{}]", c.states.join(" "));
    }
    let mut notes: Vec<&str> = Vec::new();
    if !c.in_view {
        notes.push("out of view");
    }
    if c.how == "refused" || (c.how == "pointer" && !is_field(&c.role)) {
        notes.push(&c.how);
    }
    if !notes.is_empty() {
        l += &format!(" ({})", notes.join(", "));
    }
    l
}

/// S in double quotes, a quote or backslash in it escaped, a control character a space.
pub fn quote(s: &str) -> String {
    let mut q = String::with_capacity(s.len() + 2);
    q.push('"');
    for ch in s.chars() {
        match ch {
            '"' | '\\' => {
                q.push('\\');
                q.push(ch);
            }
            c if c.is_control() => q.push(' '),
            c => q.push(c),
        }
    }
    q.push('"');
    q
}

/// The `--json` object of X: `n`, then the helper's fields as it gave them.
pub fn json_of(x: &Numbered) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("n".into(), Value::from(x.n));
    if let Value::Object(o) = &x.c.raw {
        for (k, v) in o {
            if k != "n" {
                m.insert(k.clone(), v.clone());
            }
        }
    }
    Value::Object(m)
}

/// Why a number no longer names what was printed for it (`press N` refuses it, exit 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stale {
    /// Its window no longer lists it (or the number was retired, or its window is gone).
    Gone,
    /// The read of its window was cut short before it: not seen, not known gone.
    NotReached,
    /// Its path is listed with another role now.
    Role { was: String, now: String },
    /// Its name is not the one printed.
    Name { was: String, now: String },
    /// The row, tab or dialog it is in is not the one printed (empty: in none).
    Inside { was: String, now: String },
}

impl Stale {
    /// The reason in words: `gone`, `now a check box, not a button`, `its name changed from "A" to "B"`.
    pub fn words(&self) -> String {
        match self {
            Stale::Gone => "gone".into(),
            Stale::NotReached => "not reached: the read of its window was cut short".into(),
            Stale::Role { was, now } => format!("now a {now}, not a {was}"),
            Stale::Name { was, now } => {
                format!("its name changed from {} to {}", quote(was), quote(now))
            }
            Stale::Inside { was, now } => {
                let w = |s: &str| {
                    if s.is_empty() {
                        "no row".into()
                    } else {
                        quote(s)
                    }
                };
                format!("it was in {}, and is in {} now", w(was), w(now))
            }
        }
    }
}

/// The stale check of `press N`: E (N's entry) against LISTING, a fresh listing of E's window (WHOLE
/// when the walk was not cut short). OK (its index in LISTING) only if that window lists E's bus name
/// and path with E's role and the name and row last printed for it; else why not. The caller says Gone itself
/// for a window that is gone.
pub fn stale_check(e: &Entry, listing: &[Control], whole: bool) -> Result<usize, Stale> {
    if e.retired {
        return Err(Stale::Gone);
    }
    let by_path = |c: &Control| {
        c.bus == e.bus && c.path == e.path && (!e.path.is_empty() || c.name == e.name)
    };
    let Some(i) = listing.iter().position(|c| by_path(c) && c.role == e.role) else {
        if let Some(c) = listing.iter().find(|c| by_path(c)) {
            return Err(Stale::Role {
                was: e.role.clone(),
                now: c.role.clone(),
            });
        }
        return Err(if whole {
            Stale::Gone
        } else {
            Stale::NotReached
        });
    };
    if listing[i].name != e.name {
        return Err(Stale::Name {
            was: e.name.clone(),
            now: listing[i].name.clone(),
        });
    }
    let now = listing[i].inside.as_deref().unwrap_or_default();
    if let Some(was) = e.inside.as_deref().filter(|was| *was != now) {
        return Err(Stale::Inside {
            was: was.into(),
            now: now.into(),
        });
    }
    Ok(i)
}

/// What a name names in a numbered listing ([`lookup`]).
#[derive(Debug, PartialEq)]
pub enum Lookup<'a> {
    One(&'a Numbered),
    /// Several match: they are listed (exit 3).
    Several(Vec<&'a Numbered>),
    None,
}

/// Whether NAME starts with TEXT (both in lower case), to the end of a word (#703): "save" starts "save
/// as…", "new" not "newsletter", nor "can" "can't undo".
fn starts(name: &str, text: &str) -> bool {
    let Some(rest) = name.strip_prefix(text) else {
        return false;
    };
    // (a letter, or a mark that goes on the one before it)
    let letter = |c: char| c.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&c);
    let mut next = rest.chars();
    let goes_on = match next.next() {
        Some('\'' | '’') => next.next().is_some_and(letter),
        Some(c) => letter(c),
        None => false,
    };
    !goes_on || !text.chars().next_back().is_some_and(letter)
}

/// The controls of ALL (ROLE narrows) that hold every word of TEXT, in any case and order, in their name, what
/// describes them or their value: what a name that names none may have meant.
pub fn holding<'a>(all: &'a [Numbered], text: &str, role: Option<&str>) -> Vec<&'a Numbered> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let has = |x: &Numbered| {
        let c = &x.c;
        let s = [Some(&c.name), c.description.as_ref(), c.value.as_ref()];
        let s: Vec<String> = s.into_iter().flatten().map(|s| s.to_lowercase()).collect();
        words.iter().all(|w| s.iter().any(|s| s.contains(w)))
    };
    all.iter()
        .filter(|x| role.is_none_or(|r| x.c.role.eq_ignore_ascii_case(r)))
        .filter(|x| !words.is_empty() && has(x))
        .collect()
}

/// The control TEXT names in ALL (ROLE, when given, narrows it, any case): the one whose name is TEXT
/// (any case); else the one whose name starts with TEXT (any case, three letters or more, whole words).
/// Several at either step: those.
pub fn lookup<'a>(all: &'a [Numbered], text: &str, role: Option<&str>) -> Lookup<'a> {
    let t = text.trim().to_lowercase();
    let pool: Vec<&Numbered> = all
        .iter()
        .filter(|x| role.is_none_or(|r| x.c.role.eq_ignore_ascii_case(r)))
        .collect();
    let pick = |v: Vec<&'a Numbered>| match v.len() {
        0 => Lookup::None,
        1 => Lookup::One(v[0]),
        _ => Lookup::Several(v),
    };
    if t.is_empty() {
        return Lookup::None;
    }
    let exact: Vec<&Numbered> = pool
        .iter()
        .copied()
        .filter(|x| x.c.name.to_lowercase() == t)
        .collect();
    if !exact.is_empty() {
        return pick(exact);
    }
    if t.chars().filter(|c| c.is_alphanumeric()).count() < 3 {
        return Lookup::None;
    }
    pick(
        pool.into_iter()
            .filter(|x| starts(&x.c.name.to_lowercase(), &t))
            .collect(),
    )
}

/// One control changed between two listings, by number: each part that changed, old then new.
#[derive(Debug, PartialEq)]
pub struct Changed {
    pub n: u64,
    pub name: Option<(String, String)>,
    /// What describes one with no name: a play button's tooltip, once it pauses (#702).
    pub description: Option<(Option<String>, Option<String>)>,
    pub value: Option<(Option<String>, Option<String>)>,
    pub states: Option<(Vec<String>, Vec<String>)>,
    /// The row, tab or dialog it is in.
    pub inside: Option<(Option<String>, Option<String>)>,
}

/// The difference between two numbered listings of one window (rule 11): `new` (numbers only
/// AFTER has), `changed`, `gone` (numbers only BEFORE has), and how many are the same.
#[derive(Debug, PartialEq)]
pub struct Diff<'a> {
    pub new: Vec<&'a Numbered>,
    pub changed: Vec<Changed>,
    pub gone: Vec<&'a Numbered>,
    pub unchanged: usize,
}

/// Whether two state lists differ in more than `focused`: a change of focus alone is no change
/// (GTK 4 moves focus to what was pressed on every press: noise, #597 step 5).
fn states_differ(a: &[String], b: &[String]) -> bool {
    let not_focus =
        |v: &[String]| -> Vec<String> { v.iter().filter(|s| *s != "focused").cloned().collect() };
    not_focus(a) != not_focus(b)
}

/// BEFORE against AFTER, by number. States that differ only in `focused` are the same; states that
/// differ otherwise are given whole, `focused` too.
pub fn diff<'a>(before: &'a [Numbered], after: &'a [Numbered]) -> Diff<'a> {
    let mut d = Diff {
        new: Vec::new(),
        changed: Vec::new(),
        gone: Vec::new(),
        unchanged: 0,
    };
    for a in after {
        let Some(b) = before.iter().find(|b| b.n == a.n) else {
            d.new.push(a);
            continue;
        };
        let (bc, ac) = (&b.c, &a.c);
        let ch = Changed {
            n: a.n,
            name: (bc.name != ac.name).then(|| (bc.name.clone(), ac.name.clone())),
            description: (bc.description != ac.description)
                .then(|| (bc.description.clone(), ac.description.clone())),
            value: (bc.value != ac.value).then(|| (bc.value.clone(), ac.value.clone())),
            states: states_differ(&bc.states, &ac.states)
                .then(|| (bc.states.clone(), ac.states.clone())),
            inside: (bc.inside != ac.inside).then(|| (bc.inside.clone(), ac.inside.clone())),
        };
        if ch.name.is_none()
            && ch.description.is_none()
            && ch.value.is_none()
            && ch.states.is_none()
            && ch.inside.is_none()
        {
            d.unchanged += 1;
        } else {
            d.changed.push(ch);
        }
    }
    d.gone = before
        .iter()
        .filter(|b| !after.iter().any(|a| a.n == b.n))
        .collect();
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctl(path: &str, role: &str, name: &str) -> Control {
        Control::from_value(&serde_json::json!({
            "bus": ":1.5", "path": path, "role": role, "name": name, "value": null, "states": [],
            "x": 1, "y": 2, "w": 3, "h": 4, "in_view": true, "in": null,
            "how": {"how": "action", "action": "click", "index": 0}
        }))
        .unwrap()
    }

    fn win(addr: &str) -> Win {
        Win {
            kind: Kind::Window,
            address: addr.into(),
            pid: 42,
            label: "app".into(),
        }
    }

    fn ns(v: &[Numbered]) -> Vec<u64> {
        v.iter().map(|x| x.n).collect()
    }

    #[test]
    fn numbers_kept_across_listings_new_ones_next() {
        let mut nb = Numbers::default();
        let w = win("0xa");
        let a = renumber(
            &mut nb,
            &w,
            vec![ctl("/1", "button", "A"), ctl("/2", "button", "B")],
            true,
        );
        assert_eq!(ns(&a), [1, 2]);
        // the same again, another order, and a new one
        let b = renumber(
            &mut nb,
            &w,
            vec![
                ctl("/3", "button", "C"),
                ctl("/2", "button", "B"),
                ctl("/1", "button", "A"),
            ],
            true,
        );
        assert_eq!(ns(&b), [3, 2, 1]);
        assert_eq!(nb.next, 4);
    }

    #[test]
    fn a_name_change_keeps_the_number_a_role_change_does_not() {
        let mut nb = Numbers::default();
        let w = win("0xa");
        renumber(&mut nb, &w, vec![ctl("/1", "button", "A")], true);
        let b = renumber(&mut nb, &w, vec![ctl("/1", "button", "Renamed")], true);
        assert_eq!(ns(&b), [1]);
        let c = renumber(
            &mut nb,
            &w,
            vec![ctl("/1", "toggle button", "Renamed")],
            true,
        );
        assert_eq!(ns(&c), [2]);
        assert!(
            nb.get(1).unwrap().retired,
            "the button's number retired by the whole walk"
        );
    }

    #[test]
    fn whole_walk_retires_and_numbers_are_never_reused() {
        let mut nb = Numbers::default();
        let w = win("0xa");
        renumber(
            &mut nb,
            &w,
            vec![ctl("/1", "button", "A"), ctl("/2", "button", "B")],
            true,
        );
        let b = renumber(&mut nb, &w, vec![ctl("/1", "button", "A")], true);
        assert_eq!(ns(&b), [1]);
        assert!(nb.get(2).unwrap().retired);
        // the same path back: a new number, never 2 again
        let c = renumber(
            &mut nb,
            &w,
            vec![ctl("/1", "button", "A"), ctl("/2", "button", "B")],
            true,
        );
        assert_eq!(ns(&c), [1, 3]);
    }

    #[test]
    fn a_cut_walk_retires_nothing() {
        let mut nb = Numbers::default();
        let w = win("0xa");
        renumber(
            &mut nb,
            &w,
            vec![ctl("/1", "button", "A"), ctl("/2", "button", "B")],
            true,
        );
        let b = renumber(&mut nb, &w, vec![ctl("/1", "button", "A")], false);
        assert_eq!(ns(&b), [1]);
        assert!(!nb.get(2).unwrap().retired);
        let c = renumber(&mut nb, &w, vec![ctl("/2", "button", "B")], true);
        assert_eq!(ns(&c), [2], "kept: the cut walk had not retired it");
    }

    #[test]
    fn windows_share_the_counter_and_are_apart() {
        let mut nb = Numbers::default();
        let a = renumber(&mut nb, &win("0xa"), vec![ctl("/1", "button", "A")], true);
        // the same bus and path in another window is another control
        let b = renumber(&mut nb, &win("0xb"), vec![ctl("/1", "button", "A")], true);
        assert_eq!((ns(&a), ns(&b)), (vec![1], vec![2]));
        // a whole walk of one window retires none of the other's
        renumber(&mut nb, &win("0xb"), vec![], true);
        assert!(!nb.get(1).unwrap().retired && nb.get(2).unwrap().retired);
        nb.retire_gone(&[(Kind::Layer, "0xa".into())]);
        assert!(
            nb.get(1).unwrap().retired,
            "a window gone: its numbers retired"
        );
        let c = renumber(&mut nb, &win("0xa"), vec![ctl("/1", "button", "A")], true);
        assert_eq!(ns(&c), [3]);
    }

    #[test]
    fn twins_in_one_listing_get_numbers_of_their_own() {
        let mut nb = Numbers::default();
        let w = win("0xa");
        let a = renumber(
            &mut nb,
            &w,
            vec![ctl("/1", "button", "A"), ctl("/1", "button", "A")],
            true,
        );
        assert_eq!(ns(&a), [1, 2]);
    }

    #[test]
    fn text_items_are_known_by_their_text() {
        let mut nb = Numbers::default();
        let w = Win {
            kind: Kind::Layer,
            address: "0xl".into(),
            pid: 7,
            label: "omarchy-bar".into(),
        };
        let items = text_items(
            br#"[{"depth":0,"role":"frame","name":"omarchy-bar","states":[]},
                 {"depth":1,"role":"text","name":"12:30","states":[],"x":5,"y":6,"w":7,"h":8},
                 {"depth":1,"role":"text","name":"Wi-Fi","states":["cut"],"x":9,"y":6,"w":7,"h":8}]"#,
        );
        assert_eq!(items.len(), 2);
        assert_eq!(
            (
                items[0].role.as_str(),
                items[0].how.as_str(),
                items[1].states.clone()
            ),
            ("text item", "pointer", vec!["cut".to_string()])
        );
        assert_eq!(
            json_of(&Numbered {
                n: 1,
                c: items[0].clone()
            })["x"],
            5
        );
        let a = renumber(&mut nb, &w, items.clone(), true);
        let b = renumber(&mut nb, &w, items.into_iter().rev().collect(), true);
        assert_eq!((ns(&a), ns(&b)), (vec![1, 2], vec![2, 1]));
    }

    #[test]
    fn the_file_round_trips_and_a_bad_one_starts_over() {
        let mut nb = Numbers::default();
        renumber(&mut nb, &win("0xa"), vec![ctl("/1", "button", "A")], true);
        assert_eq!(Numbers::load(&nb.to_bytes()), nb);
        assert_eq!(Numbers::load(b"garbage"), Numbers::default());
        // a file whose counter is behind its entries: never a number twice
        let mut odd = nb.clone();
        odd.next = 1;
        let b = renumber(&mut odd, &win("0xb"), vec![ctl("/9", "button", "Z")], true);
        assert_eq!(ns(&b), [2]);
    }

    #[test]
    fn retired_entries_are_capped() {
        let mut nb = Numbers::default();
        let w = win("0xa");
        for i in 0..(RETIRED_KEEP + 5) {
            renumber(
                &mut nb,
                &w,
                vec![ctl(&format!("/{i}"), "button", "x")],
                true,
            );
        }
        let retired = nb.entries.iter().filter(|e| e.retired).count();
        assert_eq!(retired, RETIRED_KEEP);
        assert_eq!(nb.next as usize, RETIRED_KEEP + 6);
        assert!(nb.get(1).is_none() && nb.get(6).is_some());
    }

    #[test]
    fn printed_records_only_what_was_shown() {
        let mut nb = Numbers::default();
        let w = win("0xa");
        renumber(
            &mut nb,
            &w,
            vec![ctl("/1", "button", "A"), ctl("/2", "button", "B")],
            true,
        );
        let now = renumber(
            &mut nb,
            &w,
            vec![ctl("/1", "button", "A2"), ctl("/2", "button", "B2")],
            true,
        );
        let (s, more) = shown(&now, Some("a2"), None, None);
        assert_eq!(
            (
                ns(&s.iter().map(|x| (*x).clone()).collect::<Vec<_>>()),
                more
            ),
            (vec![1], 0)
        );
        nb.printed(&s);
        assert_eq!(nb.get(1).unwrap().name, "A2");
        assert_eq!(
            nb.get(2).unwrap().name,
            "B",
            "not printed: still the name the agent saw"
        );
    }

    #[test]
    fn shown_filters_by_find_role_limit() {
        let mut nb = Numbers::default();
        let mut field = ctl("/3", "text", "Name");
        field.value = Some("Ada".into());
        let mut row_btn = ctl("/4", "button", "Open");
        row_btn.inside = Some("Invoice 7".into());
        let all = renumber(
            &mut nb,
            &win("0xa"),
            vec![
                ctl("/1", "button", "Approve"),
                ctl("/2", "check box", "Remember"),
                field,
                row_btn,
            ],
            true,
        );
        let pick = |f: Option<&str>, r: Option<&str>, l: Option<usize>| {
            let (v, more) = shown(&all, f, r, l);
            (v.iter().map(|x| x.n).collect::<Vec<_>>(), more)
        };
        assert_eq!(pick(Some("APPROVE"), None, None), (vec![1], 0));
        assert_eq!(
            pick(Some("ada"), None, None),
            (vec![3], 0),
            "a field's value"
        );
        assert_eq!(pick(Some("invoice"), None, None), (vec![4], 0), "its row");
        assert_eq!(pick(None, Some("Button"), None), (vec![1, 4], 0));
        assert_eq!(pick(None, None, Some(2)), (vec![1, 2], 2));
        assert_eq!(pick(Some("nothing"), None, None), (vec![], 0));
    }

    #[test]
    fn lines_say_value_row_states_view_and_how() {
        let mut c = ctl("/1", "button", "Approve");
        c.inside = Some("Invoice 7".into());
        c.states = vec!["disabled".into()];
        c.how = "disabled".into();
        assert_eq!(
            line(&Numbered { n: 12, c }),
            r#"12 button "Approve" in "Invoice 7" [disabled]"#
        );
        let mut f = ctl("/2", "text", "Name");
        f.value = Some("Ada \"L\"".into());
        f.in_view = false;
        assert_eq!(
            line(&Numbered { n: 3, c: f }),
            r#"3 text "Name" ="Ada \"L\"" (out of view)"#
        );
        let mut p = ctl("/3", "check box", "");
        p.how = "pointer".into();
        assert_eq!(line(&Numbered { n: 4, c: p }), "4 check box (pointer)");
        let mut e = ctl("/6", "entry", "Name");
        e.how = "pointer".into();
        assert_eq!(
            line(&Numbered { n: 7, c: e }),
            r#"7 entry "Name""#,
            "a field is filled, not pressed: no pointer hint"
        );
        let mut s = ctl("/4", "slider", "Level");
        s.value = Some("20".into());
        s.how = "refused".into();
        s.in_view = false;
        assert_eq!(
            line(&Numbered { n: 5, c: s }),
            r#"5 slider "Level" ="20" (out of view, refused)"#
        );
        let mut icon = ctl("/6", "button", "");
        icon.description = Some("Delete the row".into());
        assert_eq!(
            line(&Numbered {
                n: 8,
                c: icon.clone()
            }),
            r#"8 button described "Delete the row""#,
            "#702: no name, its tooltip marked as one"
        );
        icon.name = "Delete".into();
        assert_eq!(line(&Numbered { n: 8, c: icon }), r#"8 button "Delete""#);
        let long = "x".repeat(100);
        let l = line(&Numbered {
            n: 6,
            c: ctl("/5", "button", &long),
        });
        assert!(l.ends_with("x…\"") && l.chars().count() < 100, "{l}");
    }

    #[test]
    fn json_puts_n_first_and_keeps_the_helpers_fields() {
        let x = Numbered {
            n: 7,
            c: ctl("/1", "button", "A"),
        };
        let j = json_of(&x);
        let keys: Vec<&String> = j.as_object().unwrap().keys().collect();
        assert_eq!(keys[0], "n");
        assert_eq!(
            (
                j["n"].clone(),
                j["path"].clone(),
                j["how"]["action"].clone()
            ),
            (7.into(), "/1".into(), "click".into())
        );
    }

    #[test]
    fn text_items_of_the_same_words_keep_their_order_or_no_number() {
        let mut nb = Numbers::default();
        let mut w = win("0xa");
        w.kind = Kind::Layer;
        let t = |n: &str| {
            Control::text_item(&serde_json::json!({"role": "text", "name": n, "states": []}))
                .unwrap()
        };
        let mut ns = |names: &[&str]| -> Vec<u64> {
            let v = names.iter().map(|n| t(n)).collect();
            renumber(&mut nb, &w, v, true).iter().map(|x| x.n).collect()
        };
        assert_eq!(ns(&["30", "1", "30"]), [1, 2, 3]);
        assert_eq!(ns(&["30", "1", "30"]), [1, 2, 3], "nothing moved");
        assert_eq!(ns(&["1", "30"]), [2, 4], "one went: which is not known");
        assert_eq!(ns(&["1", "30", "30"]), [2, 5, 6], "one came");
        assert_eq!(ns(&["30", "30"]), [5, 6]);
    }

    #[test]
    fn stale_check_says_why() {
        let mut nb = Numbers::default();
        let w = win("0xa");
        renumber(&mut nb, &w, vec![ctl("/1", "button", "Approve")], true);
        let e = nb.get(1).unwrap().clone();
        assert_eq!(
            stale_check(
                &e,
                &[ctl("/0", "button", "X"), ctl("/1", "button", "Approve")],
                true
            ),
            Ok(1)
        );
        assert_eq!(
            stale_check(&e, &[ctl("/2", "button", "Approve")], true),
            Err(Stale::Gone)
        );
        assert_eq!(
            stale_check(&e, &[ctl("/2", "button", "Approve")], false),
            Err(Stale::NotReached)
        );
        let r = stale_check(&e, &[ctl("/1", "check box", "Approve")], true);
        assert_eq!(
            r.clone().unwrap_err().words(),
            "now a check box, not a button"
        );
        let r = stale_check(&e, &[ctl("/1", "button", "Delete")], true);
        assert_eq!(
            r.unwrap_err().words(),
            r#"its name changed from "Approve" to "Delete""#
        );
        let mut gone = e.clone();
        gone.retired = true;
        assert_eq!(
            stale_check(&gone, &[ctl("/1", "button", "Approve")], true),
            Err(Stale::Gone)
        );
        // another bus with that path is another app's
        let mut other = ctl("/1", "button", "Approve");
        other.bus = ":1.9".into();
        assert_eq!(stale_check(&e, &[other], true), Err(Stale::Gone));
    }

    #[test]
    fn lookup_exact_then_one_prefix() {
        let mut nb = Numbers::default();
        let all = renumber(
            &mut nb,
            &win("0xa"),
            vec![
                ctl("/1", "button", "Save"),
                ctl("/2", "button", "Save as…"),
                ctl("/3", "check box", "Save"),
                ctl("/4", "button", "Approve all"),
                ctl("/5", "button", "Open"),
                ctl("/6", "button", "Open recent"),
            ],
            true,
        );
        let n = |l: Lookup| match l {
            Lookup::One(x) => format!("one {}", x.n),
            Lookup::Several(v) => {
                format!("several {:?}", v.iter().map(|x| x.n).collect::<Vec<_>>())
            }
            Lookup::None => "none".into(),
        };
        assert_eq!(
            n(lookup(&all, "save", None)),
            "several [1, 3]",
            "two exact: listed"
        );
        assert_eq!(
            n(lookup(&all, "Save", Some("button"))),
            "one 1",
            "--role narrows"
        );
        assert_eq!(
            n(lookup(&all, "approve", None)),
            "one 4",
            "the one it starts"
        );
        assert_eq!(
            n(lookup(&all, "appr", None)),
            "none",
            "#703: never in the middle of a word"
        );
        assert_eq!(
            n(lookup(&all, "open", None)),
            "one 5",
            "exact wins over a prefix"
        );
        assert_eq!(n(lookup(&all, "Open r", None)), "none");
        let held = |t: &str, r| -> Vec<u64> { holding(&all, t, r).iter().map(|x| x.n).collect() };
        assert_eq!(
            held("SAV", Some("button")),
            [1, 2],
            "what holds it, to list"
        );
        assert_eq!(held("all appr", None), [4], "every word, in any order");
        assert!(held("save all", None).is_empty() && held(" ", None).is_empty());
        assert_eq!(n(lookup(&all, "", None)), "none");
        assert_eq!(n(lookup(&all, "zzz", None)), "none");
    }

    #[test]
    fn a_start_ends_with_a_word() {
        for (name, text, yes) in [
            ("save as…", "save", true),
            ("save: all", "save", true),
            ("save", "save", true),
            ("newsletter", "new", false),
            ("new", "newsletter", false),
            ("row 12", "row 1", false),
            ("can't undo", "can", false),
            ("dogs' names", "dogs", true),
            ("cafe\u{301} noir", "cafe", false),
            ("c++ (beta)", "c++", true),
            ("保存する", "保存", false),
        ] {
            assert_eq!(starts(name, text), yes, "{name} / {text}");
        }
    }

    #[test]
    fn diff_by_number() {
        let mut nb = Numbers::default();
        let w = win("0xa");
        let mut f = ctl("/2", "text", "Name");
        f.value = Some("a".into());
        let before = renumber(
            &mut nb,
            &w,
            vec![
                ctl("/1", "button", "Approve"),
                f.clone(),
                ctl("/3", "button", "Gone"),
            ],
            true,
        );
        let mut f2 = f;
        f2.value = Some("ab".into());
        let mut a = ctl("/1", "button", "Approved");
        a.states = vec!["disabled".into()];
        let after = renumber(&mut nb, &w, vec![a, f2, ctl("/4", "button", "New")], true);
        let d = diff(&before, &after);
        assert_eq!(d.new.iter().map(|x| x.n).collect::<Vec<_>>(), [4]);
        assert_eq!(d.gone.iter().map(|x| x.n).collect::<Vec<_>>(), [3]);
        assert_eq!(d.unchanged, 0);
        assert_eq!(d.changed.len(), 2);
        assert_eq!(
            d.changed[0].name,
            Some(("Approve".into(), "Approved".into()))
        );
        assert_eq!(d.changed[0].states, Some((vec![], vec!["disabled".into()])));
        assert_eq!(
            d.changed[1].value,
            Some((Some("a".into()), Some("ab".into())))
        );
        let same = diff(&after, &after);
        assert_eq!(
            (
                same.unchanged,
                same.changed.len(),
                same.new.len(),
                same.gone.len()
            ),
            (3, 0, 0, 0)
        );
    }

    #[test]
    fn a_change_of_focus_alone_is_no_change() {
        let mut nb = Numbers::default();
        let w = win("0xa");
        let mut focused = ctl("/1", "button", "Add");
        focused.states = vec!["focused".into()];
        let mut checked = ctl("/2", "check box", "Remember");
        checked.states = vec!["focused".into()];
        let before = renumber(
            &mut nb,
            &w,
            vec![ctl("/1", "button", "Add"), checked.clone()],
            true,
        );
        let mut checked2 = ctl("/2", "check box", "Remember");
        checked2.states = vec!["checked".into()];
        let after = renumber(&mut nb, &w, vec![focused, checked2], true);
        let d = diff(&before, &after);
        assert_eq!(d.unchanged, 1, "focus moved onto Add: unchanged");
        assert_eq!(d.changed.len(), 1);
        assert_eq!(
            d.changed[0].states,
            Some((vec!["focused".into()], vec!["checked".into()])),
            "a change beyond focus: given whole, focused too"
        );
    }

    #[test]
    fn whole_by_the_helpers_words() {
        assert!(walk_whole(b""));
        assert!(walk_whole(b"a Chromium or Electron window shows its page in the tree only when started with --force-renderer-accessibility"));
        assert!(!walk_whole(
            b"stopped at its deadline (22500 ms): what it read in time (40 nodes)"
        ));
        assert!(!walk_whole(
            b"stopped at 20000 nodes (or 2000 children of one)"
        ));
        assert!(!walk_whole(b"the app stopped answering mid-read (a call got no reply in 2000 ms): what it read before that (3 nodes)"));
        // (#597 step 3: the helper's machine line, whole, with or without its prefix)
        assert!(!walk_whole(b"some words\ncontrols: cut"));
        assert!(!walk_whole(b"omabox-tree: controls: cut\n"));
        assert!(walk_whole(b"a page about controls: cutting boards"));
        // (#603: the same line in every mode; the text looked for is no word of the helper's)
        assert!(!walk_whole(b"read: cut"));
        assert!(walk_whole(
            b"nothing in the window holds \"stopped at 4000 nodes\" (5 lines)"
        ));
        assert_eq!(
            why_words(b"stopped at 4000 nodes\nread: cut"),
            b"stopped at 4000 nodes"
        );
        assert_eq!(
            why_words(b"stopped at 4000 nodes\ncontrols: cut"),
            b"stopped at 4000 nodes"
        );
        assert_eq!(why_words(b"controls: cut"), b"");
        assert_eq!(why_words(b"no cut here"), b"no cut here");
        // (#671: a helper of before says no such line; what was looked for is no word of the helper's)
        let end = b"omabox-tree: nothing in the window holds \"x\" (2 lines)\nomabox-tree: find: to the end\n";
        assert!(looks_to_the_end(end) && walk_whole(end));
        assert_eq!(
            why_words(end),
            b"omabox-tree: nothing in the window holds \"x\" (2 lines)"
        );
        assert!(!looks_to_the_end(
            b"nothing in the window holds \"find: to the end\" (2 lines)"
        ));
    }

    #[test]
    fn parse_takes_the_helpers_array() {
        let v = parse(br#"[{"bus":":1.2","path":"/org/gtk/a/1","role":"button","name":"Go","value":null,"states":["focused"],"in_view":false,"in":"Row","how":{"how":"select"}}]"#).unwrap();
        assert_eq!(
            (
                v[0].path.as_str(),
                v[0].in_view,
                v[0].inside.as_deref(),
                v[0].how.as_str(),
                v[0].states.clone()
            ),
            (
                "/org/gtk/a/1",
                false,
                Some("Row"),
                "select",
                vec!["focused".to_string()]
            )
        );
        assert!(parse(b"{}").is_err() && parse(b"nope").is_err());
        assert_eq!(parse(b"[]").unwrap(), vec![]);
    }
}
