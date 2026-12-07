//! check run --json's records: a checkpoint's Point, the run's RunSum.

use super::*;

// --- the comparisons ---

/// One checkpoint of check run --json, a line of its JSONL (design-3: built here and written by
/// serde, where 13 strings went to a jq program that split them again at their tabs and newlines).
/// Its fields in the object's order.
#[derive(Debug, Default, PartialEq, serde::Serialize)]
pub(super) struct Point {
    pub(super) id: String,
    pub(super) result: &'static str,
    #[serde(rename = "as")]
    pub(super) as_: Option<String>,
    pub(super) size: Option<Size>,
    pub(super) regions: Vec<Region>,
    pub(super) holes: Vec<Region>,
    pub(super) tree: Vec<String>,
    pub(super) specks: Option<Specks>,
    pub(super) marked: Option<String>,
    pub(super) approved_holes: i64,
    pub(super) still: Option<bool>,
    pub(super) expect: Vec<String>,
    pub(super) proofs: Vec<Proof>,
}

/// A checkpoint's size change, `FROM -> TO`.
#[derive(Debug, PartialEq, serde::Serialize)]
pub(super) struct Size {
    from: String,
    to: Option<String>,
}

/// A region (a change, or a hole): `X,Y WxH PIXELS`.
#[derive(Debug, PartialEq, serde::Serialize)]
pub(super) struct Region {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
    pixels: i64,
}

/// check.py's `N PIXELS LARGEST` (from its `specks` line).
#[derive(Debug, PartialEq, serde::Serialize)]
pub(super) struct Specks {
    count: i64,
    pixels: Option<i64>,
    largest: Option<i64>,
}

/// A .point's `proof\tSTATUS\tWHAT[\tWHY]` line.
#[derive(Debug, PartialEq, serde::Serialize)]
pub(super) struct Proof {
    proof: Option<String>,
    held: bool,
    why: Option<String>,
}

/// A text of the JSON, as `jq --arg` took it (bytes that are no UTF-8 as U+FFFD).
fn text(v: &[u8]) -> String {
    String::from_utf8_lossy(v).into_owned()
}

/// A path of the JSON: none when empty.
pub(super) fn path_of(v: &[u8]) -> Option<String> {
    (!v.is_empty()).then(|| text(v))
}

/// V's lines that are not empty.
fn full_lines(v: &[u8]) -> impl Iterator<Item = &[u8]> {
    v.split(|&c| c == b'\n').filter(|l| !l.is_empty())
}

/// `X,Y WxH PIXELS` lines (what follows on a line is not read; a line not so is left out).
pub(super) fn regions_of(v: &[u8]) -> Vec<Region> {
    let Some(re) = shell::Re::new("^(-?[0-9]+),(-?[0-9]+) ([0-9]+)x([0-9]+) ([0-9]+)") else {
        return Vec::new();
    };
    full_lines(v)
        .filter_map(|l| {
            let caps = re.captures(l, false)?;
            let n = |i: usize| -> Option<i64> {
                let (a, b) = caps.get(i).copied().flatten()?;
                std::str::from_utf8(&l[a..b]).ok()?.parse().ok()
            };
            Some(Region {
                x: n(1)?,
                y: n(2)?,
                w: n(3)?,
                h: n(4)?,
                pixels: n(5)?,
            })
        })
        .collect()
}

/// `N PIXELS LARGEST` (none when empty, or when a word is no number).
fn specks_of(v: &[u8]) -> Option<Specks> {
    if v.is_empty() {
        return None;
    }
    let n: Vec<i64> = v
        .split(|&c| c == b' ')
        .map(|w| std::str::from_utf8(w).ok()?.parse().ok())
        .collect::<Option<_>>()?;
    Some(Specks {
        count: n[0],
        pixels: n.get(1).copied(),
        largest: n.get(2).copied(),
    })
}

/// `FROM -> TO` (none when empty).
fn size_of(v: &[u8]) -> Option<Size> {
    if v.is_empty() {
        return None;
    }
    let t = text(v);
    let mut f = t.split(" -> ");
    Some(Size {
        from: f.next().unwrap_or_default().to_owned(),
        to: f.next().map(str::to_owned),
    })
}

/// A .point's proofs: a held one's WHAT whole, a failed one's WHAT to its first tab and WHY the
/// rest (as `failed_proofs` reads it).
fn proofs_of(point: &[u8]) -> Vec<Proof> {
    file_lines(point)
        .iter()
        .filter_map(|l| l.strip_prefix(b"proof\t"))
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut f = l.splitn(2, |&c| c == b'\t');
            let held = f.next() == Some(b"held".as_slice());
            let (what, why) = match f.next() {
                Some(r) if !held => {
                    let mut g = r.splitn(2, |&c| c == b'\t');
                    (g.next(), g.next())
                }
                r => (r, None),
            };
            Proof {
                proof: what.map(text),
                held,
                why: why.map(text),
            }
        })
        .collect()
}

impl Point {
    /// Checkpoint ID's RESULT, from what check_one found (C; none for a new or missing one) and its
    /// .point POINT (its expects and proofs); the rest none until the caller sets it.
    pub(super) fn new(id: &[u8], result: &'static str, c: &Chk, point: &[u8]) -> Point {
        let e = Chk::default();
        let c = if matches!(result, "new" | "missing") {
            &e
        } else {
            c
        };
        Point {
            id: text(id),
            result,
            size: size_of(&c.size),
            regions: regions_of(&c.regions),
            tree: full_lines(&c.tree).map(text).collect(),
            specks: specks_of(&c.specks),
            expect: point_expect(point)
                .iter()
                .filter(|e| !e.is_empty())
                .map(|e| text(e))
                .collect(),
            proofs: proofs_of(point),
            ..Point::default()
        }
    }

    /// Its line of the JSONL (when there is one).
    pub(super) fn write(&self, jsonl: Option<&[u8]>) {
        let Some(f) = jsonl else { return };
        let mut o = serde_json::to_vec(self).unwrap_or_default();
        o.push(b'\n');
        append(f, &o);
    }
}

/// chk_still POINT: false when a checkpoint's .point says it was not still when taken.
pub(super) fn chk_still(p: &[u8]) -> bool {
    !file_lines(p).iter().any(|l| l == b"settled no")
}

pub(super) fn check_compare_json(
    ctx: &Ctx,
    outd: &[u8],
    base: &[u8],
    speck: Option<i64>,
    opts: &Opts,
) -> Res<()> {
    let jsonl = cat!(outd, "/.check.jsonl");
    put(&jsonl, b"")?;
    let (crc, sum) = {
        // (a #[test] hearing out's lines keeps fd 1, which its other threads share)
        #[cfg(test)]
        let _o = (!crate::exit::hearing_out()).then(|| crate::exec::Redir::null(1));
        #[cfg(not(test))]
        let _o = crate::exec::Redir::null(1);
        let (same, sum) = compare(ctx, outd, base, speck, Some(&jsonl), opts)?;
        (i32::from(!same), sum)
    };
    let o = Args::new(&["-sc"])
        .kv("--argjson", "sum", sum.json().to_string())
        .kv("--argjson", "rc", crc.to_string())
        .arg(format!("{CHK_JQ}{CHK_RUN_JQ}"))
        .arg(&jsonl)
        .run_file(jq::Err::Inherit)
        .out;
    out(&o)?;
    rm(&jsonl);
    if crc == 0 { Ok(()) } else { Err(Exit(1)) }
}

/// A check run's summary, for check run --json (finding 754: it was 15 tab-joined fields read back by
/// position, which a tab in --base or -o shifted, and --json then printed nothing).
#[derive(Debug, Default, PartialEq)]
pub(super) struct RunSum {
    pub(super) base: Vec<u8>,
    pub(super) shots: Vec<u8>,
    pub(super) report: Vec<u8>,
    pub(super) setup: Vec<u8>,
    pub(super) report_scaled: Vec<u8>,
    pub(super) only: Vec<Vec<u8>>,
    pub(super) checkpoints: usize,
    pub(super) same: usize,
    pub(super) changed: usize,
    pub(super) as_another: usize,
    pub(super) holes: usize,
    pub(super) new: usize,
    pub(super) missing: usize,
    pub(super) skipped: usize,
    pub(super) proof_failed: usize,
}

impl RunSum {
    /// Its part of check run --json's object, in the object's order (an empty path null).
    fn json(&self) -> serde_json::Value {
        let s = crate::json::bytes;
        let path = |v: &[u8]| {
            if v.is_empty() {
                serde_json::Value::Null
            } else {
                s(v)
            }
        };
        serde_json::json!({
            "base": s(&self.base),
            "shots": s(&self.shots),
            "report": path(&self.report),
            "setup": path(&self.setup),
            "report_scaled": path(&self.report_scaled),
            "only": if self.only.is_empty() {
                serde_json::Value::Null
            } else {
                self.only.iter().map(|o| s(o)).collect()
            },
            "counts": {
                "checkpoints": self.checkpoints,
                "same": self.same,
                "changed": self.changed,
                "as_another": self.as_another,
                "holes": self.holes,
                "new": self.new,
                "missing": self.missing,
                "skipped": self.skipped,
                "proof_failed": self.proof_failed,
            },
        })
    }
}
