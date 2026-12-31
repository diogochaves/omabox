//! The jq programs that only read a plain place of a value, answered here instead of by a jq started
//! for each (#705): a path (`.pid`, `.size[0]`, `.`), a string of paths (`"\(.size[0])x\(.size[1])"`),
//! a path with `// empty`, and `length`. The bytes are jq's: whatever could come out otherwise (a number
//! with a point or an exponent, a value of another type than the path takes, text that is not JSON or not
//! one value) is None, and jq is asked.

use serde_json::Value;

/// `jq ARGS <<<"$INPUT"`'s output, when ARGS is such a program and INPUT leaves no doubt of it.
pub fn answer<A: AsRef<[u8]>>(args: &[A], input: &[u8]) -> Option<Vec<u8>> {
    let words: Vec<&str> = args
        .iter()
        .map(|a| std::str::from_utf8(a.as_ref()).ok())
        .collect::<Option<_>>()?;
    let (raw, prog) = match words[..] {
        ["-r", p] => (true, p),
        ["-c", p] => (false, p),
        ["length"] => (false, "length"),
        _ => return None,
    };
    let prog = Prog::of(prog)?;
    let v: Value = serde_json::from_slice(input).ok()?;
    let mut out = match prog {
        Prog::Length => match &v {
            Value::Array(a) => a.len().to_string(),
            Value::Object(m) => m.len().to_string(),
            _ => return None,
        },
        Prog::Path(p, or_empty) => match at(&v, &p)? {
            Value::Null | Value::Bool(false) if or_empty => return Some(Vec::new()),
            Value::String(s) if raw => s.clone(),
            // (jq's own way without -c: a value of several on lines of its own)
            x if raw && sure(x) => crate::json::pretty(x),
            x => compact(x)?,
        },
        // (with -c the string would be quoted: no caller has it)
        Prog::Text(_) if !raw => return None,
        Prog::Text(parts) => {
            let mut s = String::new();
            for part in &parts {
                match part {
                    Part::Lit(l) => s.push_str(l),
                    Part::At(p) => match at(&v, p)? {
                        Value::String(x) => s.push_str(x),
                        x => s.push_str(&compact(x)?),
                    },
                }
            }
            s
        }
    };
    out.push('\n');
    Some(out.into_bytes())
}

enum Step<'a> {
    Key(&'a str),
    Index(usize),
}

enum Part<'a> {
    Lit(&'a str),
    At(Vec<Step<'a>>),
}

enum Prog<'a> {
    Length,
    Path(Vec<Step<'a>>, bool),
    Text(Vec<Part<'a>>),
}

impl<'a> Prog<'a> {
    fn of(p: &'a str) -> Option<Prog<'a>> {
        let p = p.trim_matches(' ');
        if p == "length" {
            return Some(Prog::Length);
        }
        if let Some(t) = p.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
            return text(t).map(Prog::Text);
        }
        match p.strip_suffix("// empty") {
            Some(q) => Some(Prog::Path(path(q.trim_end_matches(' '))?, true)),
            None => Some(Prog::Path(path(p)?, false)),
        }
    }
}

/// The inside of a jq string: its text, with paths in `\(...)`; None for any other escape or quote.
fn text(mut t: &str) -> Option<Vec<Part<'_>>> {
    let mut parts = Vec::new();
    while !t.is_empty() {
        let i = t.find('\\').unwrap_or(t.len());
        if t[..i].contains('"') {
            return None;
        }
        parts.push(Part::Lit(&t[..i]));
        t = &t[i..];
        if let Some(r) = t.strip_prefix("\\(") {
            let e = r.find(')')?;
            parts.push(Part::At(path(&r[..e])?));
            t = &r[e + 1..];
        } else if !t.is_empty() {
            return None;
        }
    }
    Some(parts)
}

/// A path of names and indexes: `.`, `.a.b`, `.a[0]`, `.[0]`.
fn path(p: &str) -> Option<Vec<Step<'_>>> {
    let mut steps = Vec::new();
    let mut t = p.strip_prefix('.')?;
    // (whether a name may come here: after a dot)
    let mut dot = true;
    while !t.is_empty() {
        if let Some(r) = t.strip_prefix('[') {
            let e = r.find(']')?;
            let n = &r[..e];
            if n.is_empty() || !n.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            steps.push(Step::Index(n.parse().ok()?));
            t = &r[e + 1..];
            dot = false;
        } else if let Some(r) = t.strip_prefix('.').filter(|_| !dot) {
            t = r;
            dot = true;
            if t.is_empty() {
                return None;
            }
        } else if dot {
            let e = t
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(t.len());
            if e == 0 || t.as_bytes()[0].is_ascii_digit() {
                return None;
            }
            steps.push(Step::Key(&t[..e]));
            t = &t[e..];
            dot = false;
        } else {
            return None;
        }
    }
    Some(steps)
}

/// The value there, null where there is none, as jq has it; None where jq says an error.
fn at<'v>(v: &'v Value, steps: &[Step]) -> Option<&'v Value> {
    steps.iter().try_fold(v, |v, s| match (s, v) {
        (_, Value::Null) => Some(v),
        (Step::Key(k), Value::Object(m)) => Some(m.get(*k).unwrap_or(&Value::Null)),
        (Step::Index(i), Value::Array(a)) => Some(a.get(*i).unwrap_or(&Value::Null)),
        _ => None,
    })
}

/// A value as `jq -c` writes it; None when it holds something jq's versions write each their way: a
/// number that is not a short whole one, a DEL.
pub fn compact(v: &Value) -> Option<String> {
    sure(v).then(|| crate::json::compact(v))
}

fn sure(v: &Value) -> bool {
    match v {
        Value::Number(n) => {
            let n = n.to_string();
            let d = n.strip_prefix('-').unwrap_or(&n);
            d.len() <= 15 && d.bytes().all(|c| c.is_ascii_digit()) && n != "-0"
        }
        Value::String(s) => !s.contains('\u{7f}'),
        Value::Array(a) => a.iter().all(sure),
        Value::Object(m) => m.iter().all(|(k, x)| !k.contains('\u{7f}') && sure(x)),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jq::{Err, asked};

    const INPUTS: &[&str] = &[
        r#"{"pid":12,"title":"a \"b\"\n\u001b é\\","size":[940,1056],"at":[-3,0],"active":true,"off":false,"none":null,"scale":1.50,"big":12345678901234567890,"o":{"k":[{"z":1}],"":2}}"#,
        r#"[{"address":"0xa","size":[1,2],"on":true,"cover":[]},{"b":[]}]"#,
        r#"[]"#,
        r#"{}"#,
        r#"null"#,
        r#""text""#,
        r#"7"#,
        r#"{"pid":1} {"pid":2}"#,
        r#"{"pid":1"#,
        r#"{"pid":1,"pid":2,"title":"\u007f","size":["a",null]}"#,
        "",
    ];
    const PROGS: &[&str] = &[
        ".",
        ".pid",
        ".title",
        ".size",
        ".size[0]",
        ".size[7]",
        ".at[0]",
        ".active",
        ".none",
        ".scale",
        ".big",
        ".o.k[0].z",
        ".o",
        ".[0]",
        ".[1]",
        ".[0].size[1]",
        ".pid // empty",
        ".off // empty",
        ".gone // empty",
        ".[0] // empty",
        r#""\(.size[0])x\(.size[1])""#,
        r#""\(.pid) \(.title)""#,
        r#""\(.none), \(.o)""#,
        "length",
    ];

    // Every answer given here is jq's, to the byte.
    #[test]
    fn as_jq() {
        let mut given = 0;
        for i in INPUTS {
            for p in PROGS {
                for f in ["-r", "-c"] {
                    let a: Vec<&str> = if *p == "length" { vec![p] } else { vec![f, p] };
                    let Some(out) = answer(&a, i.as_bytes()) else {
                        continue;
                    };
                    let r = asked(&a, Some(i.as_bytes()), Err::Null);
                    assert!(r.ok(), "{a:?} {i}");
                    assert_eq!(
                        String::from_utf8_lossy(&out),
                        String::from_utf8_lossy(&r.out),
                        "{a:?} {i}"
                    );
                    given += 1;
                }
            }
        }
        assert!(given > 150, "{given}");
    }

    #[test]
    fn asked_when_in_doubt() {
        let o = br#"{"a":1.50,"b":[1],"s":"x","n":123456789012345678}"#;
        for p in [
            ".a",
            ".n",
            ".b.c",
            ".s[0]",
            ".b[]",
            ".b[-1]",
            ".b | length",
            ".a?",
            ".s // \"y\"",
            "..",
            ".a.",
            ".1",
            "(.a)",
            "\"\\(.b | length)\"",
            "\"\\n\"",
            "\"a\" + \"b\"",
            ". as $x | $x",
        ] {
            assert_eq!(answer(&["-r", p], o), None, "{p}");
        }
        assert_eq!(answer(&["-r", "-e", ".s"], o), None);
        assert_eq!(answer(&["-r", ".s"], b"{\"s\":\"\xff\"}"), None);
    }
}
