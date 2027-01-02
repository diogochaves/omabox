//! A text given on stdin (`press --text -`, #604), never said: not in an answer, a message, the
//! command log or the box's numbers file, but by its length, `(hidden: N characters)`, as the tree
//! says a password field's.
//!
//! An app shows what a field holds wherever it likes: the field's value, a copy in another field, a
//! row's name, the window's title. So a string is judged whole, as the accessibility tree gives it
//! (white space as one space, cut at 4000 characters), in any case (a field that upper-cases), and
//! hidden whole when it holds the text. A text under MIN characters is hidden only where it is the
//! whole string: "a" is in every other word, and hiding those would say it.

use crate::controls::{Changed, Numbered};
use serde_json::Value;
use std::sync::OnceLock;

/// The shortest text looked for inside a longer string.
const MIN: usize = 4;

pub struct Hide {
    text: String,
    /// The text as `norm` makes a string to compare.
    norm: String,
}

/// S with white space as one space and in lower case, as two strings are compared.
fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// What stands for S.
pub fn mark(s: &str) -> String {
    format!("(hidden: {} characters)", s.chars().count())
}

impl Hide {
    pub fn new(text: &str) -> Hide {
        Hide {
            text: text.to_string(),
            norm: norm(text),
        }
    }

    /// Whether S holds the text (or, cut with an ellipsis, a first part of it).
    fn holds(&self, s: &str) -> bool {
        if self.norm.is_empty() {
            return false;
        }
        let n = norm(s);
        if n == self.norm {
            return true;
        }
        let long = |t: &str| t.chars().count() >= MIN;
        (long(&self.norm) && n.contains(&self.norm))
            || n.strip_suffix('…')
                .is_some_and(|c| long(c) && self.norm.starts_with(c))
    }

    /// S, or its mark when it holds the text.
    pub fn words(&self, s: &str) -> String {
        if self.holds(s) {
            mark(s)
        } else {
            s.to_string()
        }
    }

    /// Whether S, a text an app shows, is to be hidden in what a press says of it (#701): an app says what it
    /// was given in more ways than it names a control by it. Hidden too where S holds the text with other
    /// spaces or signs in it (a card's number in fours), where S is a part of it (a key's lines, a label
    /// each), or where S is cut and ends in its beginning. With a text under MIN characters, every S.
    pub fn text(&self, s: &str) -> bool {
        let bare = |t: &str| -> String { t.chars().filter(|c| c.is_alphanumeric()).collect() };
        if self.norm.is_empty() {
            return false;
        }
        let long = |t: &str| t.chars().count() >= MIN;
        let (n, text) = (norm(s), bare(&self.norm));
        let part = bare(&n);
        let ends = || {
            let c = n.strip_suffix('…')?;
            let at = self.norm.char_indices().skip(MIN).map(|(i, _)| i);
            at.chain([self.norm.len()])
                .any(|i| c.ends_with(&self.norm[..i]))
                .then_some(())
        };
        !long(&self.norm)
            || self.holds(s)
            || (long(&text) && part.contains(&text))
            || (long(&part) && text.contains(&part))
            || ends().is_some()
    }

    /// X as it may be printed: the control the text went INTO by its value's length whatever that
    /// is (the app may have rewritten it), any other where it holds the text.
    pub fn control(&self, x: &Numbered, into: bool) -> Numbered {
        let mut x = x.clone();
        let c = &mut x.c;
        c.name = self.words(&c.name);
        c.description = c.description.as_deref().map(|v| self.words(v));
        c.value = c.value.as_deref().map(|v| self.value(v, into));
        c.inside = c.inside.as_deref().map(|v| self.words(v));
        for (k, into) in [
            ("name", false),
            ("description", false),
            ("value", into),
            ("in", false),
        ] {
            if let Some(Value::String(s)) = c.raw.get_mut(k) {
                *s = self.value(s, into);
            }
        }
        x
    }

    fn value(&self, v: &str, into: bool) -> String {
        // (a password field's comes as a mark already)
        let marked = v
            .strip_prefix("(hidden: ")
            .and_then(|r| r.strip_suffix(" characters)"))
            .is_some_and(|n| n.bytes().all(|c| c.is_ascii_digit()));
        if into && !v.is_empty() && !marked {
            mark(v)
        } else {
            self.words(v)
        }
    }

    /// CH as it may be printed, INTO as control's.
    /// Old and new of what one thing showed: both or none, since what shows the text now held the one
    /// before it, which this call was never given (as Change::said does for a label).
    fn pair(&self, o: &mut String, n: &mut String) {
        if self.holds(o) || self.holds(n) {
            for v in [o, n].into_iter().filter(|v| !v.is_empty()) {
                *v = mark(v);
            }
        }
    }

    pub fn changed(&self, ch: &mut Changed, into: bool) {
        if let Some((o, n)) = &mut ch.name {
            self.pair(o, n);
        }
        if into && let Some((o, n)) = &mut ch.value {
            for v in [o, n].into_iter().flatten() {
                *v = self.value(v, true);
            }
        }
        let value = ch.value.as_mut().filter(|_| !into);
        for (o, n) in [ch.inside.as_mut(), ch.description.as_mut(), value]
            .into_iter()
            .flatten()
        {
            match (o, n) {
                (Some(o), Some(n)) => self.pair(o, n),
                (Some(v), None) | (None, Some(v)) => *v = self.words(v),
                (None, None) => {}
            }
        }
    }

    /// A message with the text replaced by its mark where it stands as given or as controls::quote
    /// writes it; left out whole when it holds it otherwise (another case, other white space). One
    /// under MIN characters: only where it is all that is quoted.
    pub fn line(&self, m: &str) -> String {
        let quoted = crate::controls::quote(&self.text);
        if self.text.trim().chars().count() < MIN {
            return m.replace(&quoted, &mark(&self.text));
        }
        let mut m = m.to_string();
        for t in [
            self.text.as_str(),
            self.text.trim(),
            &quoted[1..quoted.len() - 1],
        ] {
            m = m.replace(t, &mark(&self.text));
        }
        if self.holds(&m) {
            return "(a message left out: it holds the text given on stdin)".into();
        }
        m
    }
}

/// The text of this call, for the messages said whoever says them: a window's title may hold it.
static SAID: OnceLock<Hide> = OnceLock::new();

/// From here say (and with it the command log's error line and --json's error) hides TEXT.
pub fn in_messages(text: &str) {
    let _ = SAID.set(Hide::new(text));
}

/// M as say may print it.
pub fn message(m: &[u8]) -> Vec<u8> {
    match SAID.get() {
        Some(h) => h.line(&String::from_utf8_lossy(m)).into_bytes(),
        None => m.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_string_that_holds_it_is_hidden_whole() {
        let h = Hide::new("sk-Live\n9f3a");
        assert_eq!(h.words("sk-Live 9f3a"), "(hidden: 12 characters)");
        assert_eq!(h.words("copy: SK-LIVE 9F3A."), "(hidden: 19 characters)");
        assert_eq!(h.words("sk-Li…"), "(hidden: 6 characters)", "cut short");
        assert_eq!(h.words("API key"), "API key");
        assert_eq!(h.words(""), "");
        // A short one: only the whole string.
        let h = Hide::new("ab");
        assert_eq!(h.words("AB"), "(hidden: 2 characters)");
        assert_eq!(h.words("absent"), "absent");
        assert_eq!(Hide::new("").words("x"), "x");
    }

    #[test]
    fn what_shows_it_now_held_the_one_before() {
        let h = Hide::new("hunter22");
        let pair = |o: &str, n: &str| {
            let (mut o, mut n) = (o.to_string(), n.to_string());
            h.pair(&mut o, &mut n);
            (o, n)
        };
        let hid = |n| format!("(hidden: {n} characters)");
        assert_eq!(pair("is old-one", "is hunter22"), (hid(10), hid(11)));
        assert_eq!(pair("", "hunter22"), (String::new(), hid(8)));
        assert_eq!(pair("31", "32"), ("31".into(), "32".into()));
    }

    #[test]
    fn a_text_shown_is_hidden_in_more_ways() {
        let h = Hide::new("4111 2222-33334444\nend");
        let hid = |s: &str| h.text(s);
        assert!(hid("Card 4111222233334444 END"), "other spaces and signs");
        assert!(hid("4111 2222"), "a part of it");
        assert!(hid("card: 4111 22…"), "cut, ending in its start");
        assert!(!hid("Saved"));
        assert!(!hid("41"), "too short to be said of it");
        assert!(!hid(""));
        assert!(Hide::new("12").text("Saved"), "a short one: every text");
        assert!(!Hide::new("").text("Saved"));
    }

    #[test]
    fn a_message_loses_only_the_text() {
        let h = Hide::new(r#"pa"ss word"#);
        let m = "(hidden: 10 characters)";
        assert_eq!(
            h.line(r#"window "x pa"ss word" is busy"#),
            format!(r#"window "x {m}" is busy"#)
        );
        assert_eq!(h.line(r#"named "pa\"ss word""#), format!(r#"named "{m}""#));
        assert!(
            h.line("PA\"SS  WORD now")
                .starts_with("(a message left out")
        );
        assert_eq!(h.line("nothing of it"), "nothing of it");
        let h = Hide::new("no");
        assert_eq!(
            h.line(r#"no option named "no""#),
            "no option named (hidden: 2 characters)"
        );
    }

    #[test]
    fn a_control_by_its_length_and_its_json() {
        let c = crate::controls::Control::from_value(&serde_json::json!({
            "bus": ":1.5", "path": "/1", "role": "text", "name": "Key", "value": "REWRITTEN",
            "states": [], "in_view": true, "in": "row hunter22", "how": {"how": "action"}
        }))
        .unwrap();
        let x = Numbered { n: 1, c };
        let h = Hide::new("hunter22");
        let into = h.control(&x, true);
        assert_eq!(into.c.value.as_deref(), Some("(hidden: 9 characters)"));
        assert_eq!(into.c.raw["value"], "(hidden: 9 characters)");
        assert_eq!(into.c.raw["in"], "(hidden: 12 characters)");
        assert_eq!((into.c.name.as_str(), into.c.path.as_str()), ("Key", "/1"));
        let other = h.control(&x, false);
        assert_eq!(other.c.value.as_deref(), Some("REWRITTEN"));
        assert_eq!(h.control(&into, true), into, "hidden once");
    }
}
