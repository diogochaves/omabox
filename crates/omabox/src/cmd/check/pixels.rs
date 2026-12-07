//! Two shots compared: the changed regions, their marks, the report sheet.

use super::*;

// --- the comparison ------------------------------------------------------------------------------------

/// check_regions A B SPECK [MASK]...: where two shots of one size differ, "X,Y WxH PIXELS" a region,
/// then "specks N PIXELS LARGEST"; each MASK ("X Y W H") painted black in both first. None when
/// magick or check.py fails (never an empty answer read as "same").
pub(super) fn check_regions(
    fa: &[u8],
    fb: &[u8],
    speck: &[u8],
    masks: &[Vec<u8>],
) -> Option<Vec<u8>> {
    check_regions_in(fa, fb, speck, masks)
}

fn check_regions_in(fa: &[u8], fb: &[u8], speck: &[u8], masks: &[Vec<u8>]) -> Option<Vec<u8>> {
    let mut draw: Vec<Vec<u8>> = Vec::new();
    for m in masks {
        let f = shell::read_fields(m, 4);
        // (`$((x + w - 1))`; the first point is the words as they are)
        let x2 = arith(&[&f[0], &f[2]])?;
        let y2 = arith(&[&f[1], &f[3]])?;
        draw.push(b"-draw".to_vec());
        draw.push(cat!(
            "rectangle ",
            f[0],
            ",",
            f[1],
            " ",
            (x2 - 1).to_string(),
            ",",
            (y2 - 1).to_string()
        ));
    }
    let (pa, pb) = (png_arg(fa), png_arg(fb));
    let mut a = w(&[pa.as_slice(), &pb, b"-alpha", b"off", b"-fill", b"black"]);
    a.extend(draw);
    a.extend(w(&[
        "-compose",
        "difference",
        "-composite",
        "-alpha",
        "off",
        "-grayscale",
        "Brightness",
        "-threshold",
        "0",
        "-define",
        "connected-components:verbose=true",
        "-connected-components",
        "8",
        "null:",
    ]));
    let cc = magick(&a);
    if !cc.ok() {
        return None;
    }
    let r = py(
        &w(&[b"regions".as_slice(), speck, CHECK_GAP.as_bytes()]),
        Some(&here(&cc.text())),
        false,
    );
    r.ok().then(|| r.text())
}

/// check_mark NEW OUT REGION...: the regions drawn on the new shot.
pub(super) fn check_mark(new: &[u8], outp: &[u8], regions: &[Vec<u8>]) -> bool {
    let mut a = w(&[
        png_arg(new).as_slice(),
        b"-fill",
        b"none",
        b"-stroke",
        b"#ff2020",
        b"-strokewidth",
        b"2",
    ]);
    for r in regions {
        let Some([x, y, ww, h]) = region_of(r) else {
            continue;
        };
        let (x, y, ww, h) = (ai(&x), ai(&y), ai(&ww), ai(&h));
        a.push(b"-draw".to_vec());
        a.push(format!("rectangle {},{} {},{}", x - 2, y - 2, x + ww + 1, y + h + 1).into_bytes());
    }
    a.push(png_arg(outp));
    magick(&a).ok()
}

/// check_report PLAN OUT.png [KIND]: the report of a plan (check.py's layout, magick's drawing);
/// what was left out of it ("" when nothing). None when check.py or magick fails.
pub(super) fn check_report(plan: &[u8], png: &[u8], kind: &str) -> Option<Vec<u8>> {
    check_report_in(plan, png, kind, 1)
}

/// The people's copy of a report (#402): the same plan laid out as check_report's, drawn N times its
/// size, to PNG@Nx.png; its path and what check_report gives (None when N is under 2 or it failed).
pub(super) fn scaled_report(
    plan: &[u8],
    png: &[u8],
    kind: &str,
    n: u32,
) -> Option<(Vec<u8>, Vec<u8>)> {
    if n < 2 {
        return None;
    }
    let p = scaled_path(png, n);
    check_report_in(plan, &p, kind, n).map(|left| (p, left))
}

fn check_report_in(plan: &[u8], png: &[u8], kind: &str, scale: u32) -> Option<Vec<u8>> {
    let font = jq::tool(
        "fc-match",
        &["-f", "%{file}", "monospace"],
        None,
        jq::Err::Null,
    );
    let mut fontp = if font.ok() { font.text() } else { Vec::new() };
    if fontp.is_empty() || !shell::path(&fontp).is_file() {
        fontp.clear();
    }
    let part = cat!(png, ".part");
    let argsf = cat!(plan, ".args");
    let mut pa = w(&[kind.as_bytes(), plan, &part, &fontp]);
    if scale > 1 {
        pa.push(scale.to_string().into_bytes());
    }
    let r = py(&pa, None, false);
    // (`> "$plan.args"`: written whatever the status)
    let _ = std::fs::write(shell::path(&argsf), &r.out);
    if !r.ok() {
        rm(&argsf);
        return None;
    }
    let data = std::fs::read(shell::path(&argsf)).unwrap_or_default();
    rm(&argsf);
    let mut a: Vec<Vec<u8>> = data.split(|&c| c == 0).map(<[u8]>::to_vec).collect();
    if a.last().is_some_and(Vec::is_empty) {
        a.pop();
    }
    if a.len() <= 1 {
        return None;
    }
    if !magick(&a[1..]).ok() {
        rm(&part);
        return None;
    }
    // (A report that could not be put in place is none: the caller says so, its part gone. Bash's
    // mv failed unseen, the caller's `if` holding set -e off: finding 442.)
    if !crate::shots::mv_f(&part, png) {
        rm(&part);
        return None;
    }
    Some(a[0].clone())
}
