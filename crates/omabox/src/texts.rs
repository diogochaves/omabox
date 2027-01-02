//! The texts a window shows beside its controls (#701): what `press` compares before and after, since a
//! button's effect is often a label ("Saved", a total). omabox-tree --controls --texts gives them from the
//! walk that lists the controls. Pure: no box; `cmd/press.rs` says them, hidden where they must be.

use crate::controls::{self, Control, quote};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// The most texts an answer says of a window: changed, new and gone together; what an opened one says.
pub const MOST: usize = 8;
/// A text's characters in a line; --json has them all.
const WIDE: usize = 200;
/// How much of what two long texts share is said before where they part.
const LEAD: usize = 40;

/// One text, as the helper gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    bus: String,
    path: String,
    /// The accessible's role; `window` for the window itself, by its title.
    pub role: String,
    pub words: String,
    pub in_view: bool,
    /// `words` are the first 4000 characters of one with `length` (-1: not known).
    pub cut: bool,
    pub length: i64,
    at: (i64, i64),
}

impl Text {
    fn from_value(v: &Value) -> Option<Text> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let n = |k: &str| v.get(k).and_then(Value::as_i64);
        let b = |k: &str| v.get(k).and_then(Value::as_bool);
        Some(Text {
            bus: s("bus").unwrap_or_default(),
            path: s("path").unwrap_or_default(),
            role: s("role").unwrap_or_default(),
            words: s("text")?,
            in_view: b("in_view").unwrap_or(true),
            cut: b("cut").unwrap_or(false),
            length: n("length").unwrap_or(-1),
            at: (n("x").unwrap_or(-1), n("y").unwrap_or(-1)),
        })
    }

    pub fn is_title(&self) -> bool {
        self.role == "window"
    }

    fn same(&self, o: &Text) -> bool {
        self.words == o.words && (!self.cut || self.length == o.length)
    }

    fn out_of_view(&self) -> &'static str {
        if self.in_view { "" } else { " (out of view)" }
    }

    pub fn json(&self) -> Value {
        json!({"role": self.role, "text": self.words, "in_view": self.in_view})
    }
}

/// The helper's `{"controls": [...], "texts": [...]}`; Err: it is not that.
pub fn parse(out: &[u8]) -> Result<(Vec<Control>, Vec<Text>), String> {
    let v: Value = serde_json::from_slice(out).map_err(|e| e.to_string())?;
    let l = controls::of_array(&v["controls"])?;
    let t = v["texts"].as_array().ok_or("no texts")?;
    Ok((l, t.iter().filter_map(Text::from_value).collect()))
}

/// What became of the texts of a window, in the order it has them now (the gone ones last).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diff {
    pub changes: Vec<Change>,
    /// Texts that look the same, of which only the first 4000 characters were compared.
    pub part: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Changed(Text, Text),
    New(Text),
    Gone(Text),
}

/// BEFORE against AFTER. A text is the same one by its accessible; one drawn anew with the same words (a list
/// filled again) is no change, and one put in another's very place is that one changed. CUT: whether
/// each read was cut short: what the first lacks is not known to be new, nor what the second lacks gone.
pub fn diff(before: &[Text], after: &[Text], cut: (bool, bool)) -> Diff {
    fn id(t: &Text) -> (&str, &str) {
        (&t.bus, &t.path)
    }
    let was: HashMap<_, _> = before.iter().map(|t| (id(t), t)).collect();
    let now: HashSet<_> = after.iter().map(id).collect();
    let mut gone: Vec<&Text> = before.iter().filter(|t| !now.contains(&id(t))).collect();
    // (each new text of the same words takes one of those gone)
    let mut words: HashMap<&str, usize> = HashMap::new();
    for t in &gone {
        *words.entry(&t.words).or_default() += 1;
    }
    let mut came: HashMap<&str, usize> = HashMap::new();
    let mut d = Diff::default();
    let mut new: Vec<&Text> = Vec::new();
    for t in after.iter().filter(|t| !was.contains_key(&id(t))) {
        match words.get_mut(t.words.as_str()) {
            Some(n) if *n > 0 => {
                *n -= 1;
                *came.entry(&t.words).or_default() += 1;
            }
            _ => new.push(t),
        }
    }
    gone.retain(|t| match came.get_mut(t.words.as_str()) {
        Some(n) if *n > 0 => {
            *n -= 1;
            false
        }
        _ => true,
    });
    let fresh: HashSet<_> = new.iter().map(|t| id(t)).collect();
    for t in after {
        if let Some(w) = was.get(&id(t)) {
            if !t.same(w) {
                d.changes.push(Change::Changed((*w).clone(), t.clone()));
            } else if t.cut {
                d.part += 1;
            }
        } else if fresh.contains(&id(t)) {
            let place = |g: &&Text| g.role == t.role && g.at == t.at;
            // (one not reached may be there still: nothing took its place)
            if let Some(i) = gone.iter().position(place).filter(|_| !cut.1) {
                let w = gone.remove(i).clone();
                d.changes.push(Change::Changed(w, t.clone()));
            } else if !cut.0 {
                d.changes.push(Change::New(t.clone()));
            }
        }
    }
    if !cut.1 {
        d.changes
            .extend(gone.into_iter().cloned().map(Change::Gone));
    }
    d
}

/// OLD and NEW as a line says them: whole, or, long, from a little before where they part.
fn parted(old: &str, new: &str) -> (String, String) {
    if old.chars().count() <= WIDE && new.chars().count() <= WIDE {
        return (old.into(), new.into());
    }
    let alike = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let from = if alike > WIDE / 2 { alike - LEAD } else { 0 };
    let part = |s: &str| {
        let t: String = s.chars().skip(from).collect();
        let t = controls::cut(&t, WIDE);
        if from > 0 { format!("…{t}") } else { t }
    };
    (part(old), part(new))
}

impl Change {
    /// Its texts as they may be printed: one HIDES says must not be, by its length. Of a changed one
    /// both or none: a label that shows a secret now held the one before.
    pub fn said(&mut self, hides: &dyn Fn(&str) -> bool) {
        let mut ts = match self {
            Change::Changed(o, n) => vec![o, n],
            Change::New(t) | Change::Gone(t) => vec![t],
        };
        let hidden = ts.iter().any(|t| hides(&t.words));
        for t in &mut ts {
            if hidden && !t.words.is_empty() {
                t.words = crate::hide::mark(&t.words);
            }
        }
    }

    /// `text: "chair: 31" → "chair: 32"`, `text: new "Saved"`, `text: gone "Loading"`; a window's title
    /// says `title:`.
    fn line(&self) -> String {
        match self {
            Change::Changed(o, n) => {
                let what = if n.is_title() { "title" } else { "text" };
                let (a, b) = parted(&o.words, &n.words);
                if a == b && n.cut {
                    let l = |t: &Text| match t.length {
                        -1 => "?".to_string(),
                        l => l.to_string(),
                    };
                    return format!(
                        "{what}: {} changed past its 4000th character ({} → {} characters)",
                        quote(&controls::cut(&n.words, LEAD)),
                        l(o),
                        l(n)
                    );
                }
                format!("{what}: {} → {}{}", quote(&a), quote(&b), n.out_of_view())
            }
            Change::New(t) => format!(
                "text: new {}{}",
                quote(&controls::cut(&t.words, WIDE)),
                t.out_of_view()
            ),
            Change::Gone(t) => format!("text: gone {}", quote(&controls::cut(&t.words, WIDE))),
        }
    }
}

impl Diff {
    /// The lines of an answer: MOST at most, the rest counted.
    pub fn lines(&self) -> Vec<String> {
        let mut v: Vec<String> = self.changes.iter().take(MOST).map(Change::line).collect();
        if self.changes.len() > MOST {
            v.push(format!("text: {} more changed", self.changes.len() - MOST));
        }
        v
    }

    /// The --json object: every change, whole; `new` or `gone` null where a read CUT short cannot tell.
    pub fn json(&self, cut: (bool, bool)) -> Value {
        let (mut changed, mut new, mut gone) = (Vec::new(), Vec::new(), Vec::new());
        for c in &self.changes {
            match c {
                Change::Changed(o, n) => changed.push(json!({
                    "role": n.role, "old": o.words, "new": n.words, "in_view": n.in_view,
                })),
                Change::New(t) => new.push(t.json()),
                Change::Gone(t) => gone.push(t.json()),
            }
        }
        json!({
            "changed": changed,
            "new": (!cut.0).then_some(new),
            "gone": (!cut.1).then_some(gone),
            "in_part": self.part,
        })
    }
}

/// What a window the press opened says, a line each (`says: "Discard it?"`), its title left out.
pub fn says(texts: &[Text]) -> Vec<String> {
    let l: Vec<&Text> = texts.iter().filter(|t| !t.is_title()).collect();
    let mut v: Vec<String> = l
        .iter()
        .take(MOST)
        .map(|t| {
            let w = quote(&controls::cut(&t.words, 2 * WIDE));
            format!("says: {w}{}", t.out_of_view())
        })
        .collect();
    if l.len() > MOST {
        v.push(format!("says: {} more texts", l.len() - MOST));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(path: &str, words: &str, y: i64) -> Text {
        Text::from_value(&json!({
            "bus": ":1.5", "path": path, "role": "label", "text": words, "in_view": true,
            "cut": false, "length": words.chars().count(), "x": 1, "y": y, "w": 3, "h": 4
        }))
        .unwrap()
    }
    fn lines(a: &[Text], b: &[Text]) -> Vec<String> {
        diff(a, b, (false, false)).lines()
    }

    #[test]
    fn changed_new_and_gone() {
        let a = [
            t("/1", "chair: 31", 1),
            t("/2", "Loading", 2),
            t("/3", "same", 3),
        ];
        let b = [
            t("/1", "chair: 32", 1),
            t("/3", "same", 9),
            t("/4", "Saved", 4),
        ];
        assert_eq!(
            lines(&a, &b),
            [
                r#"text: "chair: 31" → "chair: 32""#,
                r#"text: new "Saved""#,
                r#"text: gone "Loading""#
            ]
        );
        assert!(lines(&a, &a).is_empty());
        // A cut read says nothing as new, or as gone.
        let d = diff(&a, &b, (true, true));
        assert_eq!(d.lines(), [r#"text: "chair: 31" → "chair: 32""#]);
        let j = d.json((true, true));
        assert_eq!((&j["new"], &j["gone"]), (&Value::Null, &Value::Null));
        assert_eq!(j["changed"][0]["old"], "chair: 31");
    }

    #[test]
    fn drawn_anew_is_no_change_and_in_its_place_is_one() {
        let a = [t("/1", "alpha", 1), t("/2", "beta", 2), t("/3", "beta", 3)];
        let b = [t("/7", "beta", 1), t("/8", "alpha", 2), t("/9", "gamma", 3)];
        // (one of the two betas went; nothing stands where it stood but gamma)
        let d = diff(&a, &b, (false, false));
        assert_eq!(d.changes.len(), 1, "{d:?}");
        assert_eq!(lines(&a, &b), [r#"text: "beta" → "gamma""#]);
    }

    #[test]
    fn eight_at_most_and_the_rest_counted() {
        let b: Vec<Text> = (0..12)
            .map(|i| t(&format!("/{i}"), &format!("row {i}"), i))
            .collect();
        let l = lines(&[], &b);
        assert_eq!((l.len(), l[8].as_str()), (9, "text: 4 more changed"));
        let s = says(&b);
        assert_eq!((s.len(), s[0].as_str()), (9, r#"says: "row 0""#));
        assert_eq!(s[8], "says: 4 more texts");
    }

    #[test]
    fn a_long_text_from_where_it_parts() {
        let log = "x".repeat(3000);
        let (a, b) = (t("/1", &log, 1), t("/1", &format!("{log} done"), 1));
        let l = &lines(&[a], &[b])[0];
        assert!(l.ends_with("x done\"") && l.chars().count() < 120, "{l}");
        // Past what is read of it: by its length, and said so where that is the same.
        let mut a = t("/1", &log, 1);
        (a.cut, a.length) = (true, 5000);
        let mut b = a.clone();
        assert_eq!(diff(&[a.clone()], &[b.clone()], (false, false)).part, 1);
        b.length = 5004;
        assert!(
            lines(&[a], &[b])[0]
                .ends_with("changed past its 4000th character (5000 → 5004 characters)")
        );
    }

    #[test]
    fn a_title_and_what_is_out_of_view() {
        let (mut a, mut b) = (t("/0", "Notes", 0), t("/0", "Notes *", 0));
        a.role = "window".into();
        b.role = "window".into();
        assert_eq!(lines(&[a], &[b.clone()]), [r#"title: "Notes" → "Notes *""#]);
        assert!(says(&[b]).is_empty());
        let mut c = t("/2", "far", 900);
        c.in_view = false;
        assert_eq!(lines(&[], &[c]), [r#"text: new "far" (out of view)"#]);
    }

    #[test]
    fn a_hidden_text_hides_the_one_before_it_too() {
        let mut d = diff(
            &[t("/1", "pw old", 1), t("/2", "a", 2)],
            &[t("/1", "pw new1", 1), t("/2", "b", 2)],
            (false, false),
        );
        for c in &mut d.changes {
            c.said(&|s| s.contains("new1"));
        }
        assert_eq!(
            d.lines(),
            [
                r#"text: "(hidden: 6 characters)" → "(hidden: 7 characters)""#,
                r#"text: "a" → "b""#
            ]
        );
    }

    #[test]
    fn the_helpers_object() {
        let o = br#"{"controls": [{"role": "button", "name": "A"}], "texts": [{"role": "label", "text": "x"}]}"#;
        let (c, x) = parse(o).unwrap();
        assert_eq!((c.len(), x[0].words.as_str()), (1, "x"));
        assert!(parse(b"[]").is_err());
    }
}
