//! Holes: see-through parts inside a surface, on a clean box's sentinel wallpaper.

use super::*;

/// check_holes SHOT KIND [REGION]: a shot's holes, "X,Y WxH PIXELS" a hole, then "corners N".
pub(super) fn check_holes(f: &[u8], kind: &str, within: &[u8]) -> Option<Vec<u8>> {
    check_holes_in(f, kind, within)
}

fn check_holes_in(f: &[u8], kind: &str, within: &[u8]) -> Option<Vec<u8>> {
    let sz = identify("%w %h", f)?;
    let mask: Vec<Vec<u8>> = if kind == "window" {
        w(&["-alpha", "extract", "-threshold", "0", "-negate"])
    } else {
        w(&[
            "-alpha",
            "off",
            "-fill",
            "black",
            "+opaque",
            CLEAN_WALLPAPER,
            "-fill",
            "white",
            "-opaque",
            CLEAN_WALLPAPER,
        ])
    };
    let mut a = vec![png_arg(f)];
    a.extend(mask);
    a.extend(w(&[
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
    let mut pa = w(&["holes", kind]);
    pa.extend(shell::words(&sz));
    pa.extend(w(&[CHECK_CORNER, CHECK_GAP]));
    pa.extend(shell::words(within));
    let r = py(&pa, Some(&here(&cc.text())), false);
    r.ok().then(|| r.text())
}

/// The see-through bar's rectangles in the screen's shot SHOT, "X Y W H" as --ignore takes them (#508):
/// Omarchy 4.6's stock bar has no background, so the sentinel wallpaper shows inside its glyphs and
/// icons, which are enclosed by them but are no holes. A bar layer is see-through when the sentinel
/// is more than a third of its pixels in the shot; an opaque or glassy one is checked as before.
pub(super) fn see_through_bars(ctx: &Ctx, shot: &[u8]) -> Vec<Vec<u8>> {
    let (Ok(l), Ok(m)) = (
        crate::hypr::hypr_json(ctx, &["layers"]),
        crate::hypr::hypr_json(ctx, &["monitors"]),
    ) else {
        return Vec::new();
    };
    let rects = Args::new(&["-r", "-n"])
        .kv("--argjson", "l", strip_nl(&l))
        .kv("--argjson", "m", strip_nl(&m))
        .arg(
            r#"$l | to_entries[] | .key as $mon | ([$m[]? | select(.name == $mon) | .scale] | first // 1) as $s
            | .value.levels? // {} | .[]? | .[]? | select(.namespace == "omarchy-bar" and .w > 0 and .h > 0)
            | "\(.x * $s | round) \(.y * $s | round) \(.w * $s | round) \(.h * $s | round)""#,
        )
        .run(None, jq::Err::Null);
    if !rects.ok() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for r in lines(&rects.text()) {
        let f = shell::read_fields(r, 4);
        let crop = cat!(f[2], "x", f[3], "+", f[0], "+", f[1]);
        let mean = magick(&[
            png_arg(shot),
            b"-crop".to_vec(),
            crop,
            b"+repage".to_vec(),
            b"-alpha".to_vec(),
            b"off".to_vec(),
            b"-fill".to_vec(),
            b"white".to_vec(),
            b"-opaque".to_vec(),
            CLEAN_WALLPAPER.as_bytes().to_vec(),
            b"-fill".to_vec(),
            b"black".to_vec(),
            b"+opaque".to_vec(),
            b"white".to_vec(),
            b"-format".to_vec(),
            b"%[fx:mean]".to_vec(),
            b"info:".to_vec(),
        ]);
        let see_through = mean.ok()
            && std::str::from_utf8(&strip_nl(&mean.text()))
                .ok()
                .and_then(|t| t.trim().parse::<f64>().ok())
                .is_some_and(|v| v > 1.0 / 3.0);
        if see_through {
            out.push(r.to_vec());
        }
    }
    out
}

/// check_holes_off: why a box's screen cannot show holes, or nothing when it can.
pub(super) fn check_holes_off(ctx: &Ctx) -> Vec<u8> {
    check_holes_off_in(ctx, &|| plain_background(ctx))
}

/// A plain box's background colour now (#247), as Hyprland's getoption has it (0xAARRGGBB); None
/// when it did not answer.
fn plain_background(ctx: &Ctx) -> Option<i64> {
    let argv: Vec<Vec<u8>> = [
        "timeout",
        "6",
        "hyprctl",
        "-j",
        "getoption",
        "misc:background_color",
    ]
    .iter()
    .map(|w| w.as_bytes().to_vec())
    .collect();
    let r = crate::exec::on_box_io(
        ctx,
        &argv,
        crate::exec::In::Null,
        crate::exec::Out::Capture(Some(65_536)),
        crate::exec::ErrTo::Null,
        None,
    );
    if r.refused || r.rc != 0 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&r.out).ok()?;
    v.get("int").and_then(serde_json::Value::as_i64)
}

/// CLEAN_WALLPAPER as Hyprland's colour int (opaque #ff00ff).
const CLEAN_BACKGROUND_INT: i64 = 0xffff_00ff;

/// BG: a plain box's background colour now (plain_background's).
pub(super) fn check_holes_off_in(ctx: &Ctx, bg: &dyn Fn() -> Option<i64>) -> Vec<u8> {
    let bj = cat!(ctx.d, "/box.json");
    let clean = jq::tool(
        "jq",
        &[b"-r".as_slice(), b".clean != null", &bj],
        None,
        jq::Err::Null,
    );
    if clean.text() != b"true" {
        return b"not a clean box".to_vec();
    }
    if jq::tool(
        "jq",
        &[
            b"-e".as_slice(),
            br#".clean.keep | index("wallpaper")"#,
            &bj,
        ],
        None,
        jq::Err::Null,
    )
    .ok()
    {
        return b"--keep wallpaper".to_vec();
    }
    // A plain box's sentinel is its Hyprland's background colour (#247: plain.lua, from
    // omabox.clean), read live: a `hl.config` in the box may have changed it.
    if crate::boxes::plain_like(&ctx.d) {
        return match bg() {
            Some(CLEAN_BACKGROUND_INT) => Vec::new(),
            Some(_) => {
                b"the background is not the sentinel (misc:background_color set in the box?)"
                    .to_vec()
            }
            None => b"the box's Hyprland did not say its background colour".to_vec(),
        };
    }
    let bg = std::fs::read_link(ctx.at("home/.local/state/omarchy/current/background"))
        .map(|p| shell::bytes(&p).to_vec())
        .unwrap_or_default();
    if bg
        == cat!(
            crate::boxes::box_home(&ctx.d),
            "/.config/omabox/clean-wallpaper.png"
        )
    {
        Vec::new()
    } else {
        b"the wallpaper is not the sentinel (a theme set in the box?)".to_vec()
    }
}

/// check_hole_what POINT: what a hole is, said of a checkpoint.
pub(super) fn hole_what(point: &[u8]) -> &'static str {
    if has_line_starting(point, b"of window ") {
        "the window is transparent"
    } else {
        "the wallpaper shows through"
    }
}

/// `while read -r A B; do ...; done < FILE`: each line's first word and the rest.
pub(super) fn word_rest(p: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    file_lines(p)
        .iter()
        .map(|l| {
            let f = shell::read_fields(l, 2);
            (f[0].clone(), f[1].clone())
        })
        .collect()
}

/// check_new_holes BASE NEW: the holes of NEW's point that BASE's has none overlapping.
pub(super) fn check_new_holes(base: &[u8], new: &[u8]) -> Vec<Vec<u8>> {
    let old: Vec<Vec<u8>> = word_rest(base)
        .into_iter()
        .filter(|(l, _)| l == b"hole")
        .map(|(_, b)| b)
        .collect();
    let mut outv = Vec::new();
    'new: for (l, nh) in word_rest(new) {
        if l != b"hole" {
            continue;
        }
        let Some([nx, ny, nw, nh_]) = region_of(&nh) else {
            continue;
        };
        let (nx, ny, nw, nhh) = (ai(&nx), ai(&ny), ai(&nw), ai(&nh_));
        // (`for b in ${old[@]+"${old[@]}"}`: each baseline hole whole)
        for b in &old {
            let Some([bx, by, bw, bh]) = region_of(b) else {
                continue;
            };
            let (bx, by, bw, bh) = (ai(&bx), ai(&by), ai(&bw), ai(&bh));
            if nx < bx + bw && bx < nx + nw && ny < by + bh && by < ny + nhh {
                continue 'new;
            }
        }
        outv.push(nh);
    }
    outv
}
