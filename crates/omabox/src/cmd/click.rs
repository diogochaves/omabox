//! `omabox click [-b NAME] [--window SEL [--no-raise] | --in SHOT] [--wait] X Y [BTN] [--double]
//! [--steps N | --glide DURATION] [--mod MODS]`, `omabox click ... --find TEXT [--window SEL | --layer
//! SEL] [--index N] [BTN]`, `omabox click ... --image FILE [--similar S] [--offset DX,DY] [--window
//! SEL] [--index N] [BTN]` and `omabox scroll ... X Y DY [DX] [--source ...]`
//! and click's [--shot [FILE]] [--after DURATION] (crate::cmd::shot_after)
//! (#134, finding 213): the pointer there, then a click or a scroll. X Y are screen pixels; with
//! --window the window's own (finding 81), with --in a shot's image's. --steps travels there from
//! where the pointer is (#38), --glide in that time (#176), --mod holds modifiers down (#25), --wait
//! watches what it does (finding 82). --find (#318) clicks the middle of what the accessibility tree
//! names TEXT, read fresh by omabox-tree --click, with the real pointer as X Y would. --image FILE
//! (#267) clicks the middle of where that image is (find --image's search), --offset beside it.
//! `--in SHOT --cell C3` (#268) clicks the middle of a cell of a grid shot (shot --grid N).

use crate::args::{optarg, unexpected, unknown_opt};
use crate::boxes::need_box;
use crate::cat;
use crate::cmd::find;
use crate::cmd::hyprctl::code;
use crate::cmd::shot_after::ShotAfter;
use crate::cmd::tree;
use crate::exec::{ErrTo, Out, on_box};
use crate::exit::{Ctx, Exit, Res, say};
use crate::input::{
    BOX_POINTER, glide_arg, glide_to, mods_add, num, on_screen, pointer_at, pointer_marks,
    steps_arg, steps_to, wheel_note, with_mods, xy,
};
use crate::marks::{epoch_us, mark, rec_glide, rec_input};
use crate::num::awk_num;
use crate::screen::{Point, extent, shot_point_act};
use crate::select::select_box;
use crate::settle::{Settle, cursor_now, cursor_rect};
use crate::shell;
use crate::shellnote::shell_note;
use crate::win::{Raise, box_windows, jq_r, screen_layer, win_point, win_select};

/// A button word.
fn button(w: &[u8]) -> bool {
    matches!(
        w,
        b"left" | b"right" | b"middle" | b"side" | b"extra" | b"back" | b"forward"
    )
}

/// `on_box "$BOX_POINTER" --extent EXT SEQ...`: the pointer tool's status (a refusal ends the
/// command).
pub fn pointer_tool(ctx: &Ctx, ext: &[u8], seq: &[Vec<u8>]) -> Res<i32> {
    crate::lend::refuse_input(ctx)?;
    let mut a = vec![
        BOX_POINTER.as_bytes().to_vec(),
        b"--extent".to_vec(),
        ext.to_vec(),
    ];
    a.extend(seq.iter().cloned());
    crate::exit::input_sent();
    Ok(on_box(ctx, &a, false, Out::Inherit, ErrTo::Inherit)
        .or_exit()?
        .rc)
}

/// Under set -e: a status that is not 0 ends the command with it.
pub fn sh_e(rc: i32) -> Res<()> {
    code(rc)
}

/// X Y mapped to the screen (click's and scroll's): from a shot's image (--in), then from a
/// window's coordinates (win_point, which raises it unless --no-raise); with --window, --wait's -g
/// and --ignore moved as X Y is (F8).
fn to_screen(
    ctx: &Ctx,
    st: &mut Settle,
    raise: bool,
    inp: &[u8],
    sels: &mut Vec<Vec<u8>>,
    x: i64,
    y: i64,
) -> Res<(i64, i64)> {
    let (mut x, mut y) = (x, y);
    if !inp.is_empty() {
        match shot_point_act(ctx, inp, &num(x), &num(y))? {
            Point::Window(a, wx, wy) => {
                (x, y) = (wx, wy);
                *sels = vec![a];
            }
            Point::Screen(sx, sy) => (x, y) = (sx, sy),
        }
    }
    if !sels.is_empty() {
        let r = if raise { Raise::Yes } else { Raise::No };
        let p = win_point(ctx, r, &num(x), &num(y), sels)?;
        let (px, py) = xy(&p);
        let px = crate::num::read(ctx, "the window's point", &px)?;
        let py = crate::num::read(ctx, "the window's point", &py)?;
        if st.window {
            st.in_window(ctx, &num(px.saturating_sub(x)), &num(py.saturating_sub(y)))?;
        }
        (x, y) = (px, py);
    } else {
        // The screen's X Y: a layer over the window there said as --window says it (#361).
        screen_layer(ctx, &num(x), &num(y));
    }
    Ok((x, y))
}

/// --find TEXT: where omabox-tree --click says the one node named TEXT is, in the window SELS picks
/// (none: the active one; to the screen as --window maps X Y, SELS set to it) or on the layer LAYER
/// (the screen's coordinates already); its line said.
fn found(
    ctx: &mut Ctx,
    st: &mut Settle,
    raise: bool,
    sels: &mut Vec<Vec<u8>>,
    layer: &[u8],
    find: &[u8],
    index: Option<i64>,
) -> Res<(i64, i64)> {
    let mut targs = vec![b"--click".to_vec(), find.to_vec()];
    if let Some(n) = index {
        targs.extend([b"--index".to_vec(), num(n)]);
    }
    let r = tree::read(ctx, "click", sels, layer, targs, true)?;
    match r.rc {
        0 => {}
        1 | 9 => {
            say(cat!("click: ", r.what, ": ", r.why));
            return Err(Exit(1));
        }
        8 => {
            say(cat!("click: ", r.what, ": ", r.why));
            return Err(Exit(2));
        }
        _ => {
            tree::fail(ctx, "click", &r)?;
            return Err(Exit(1));
        }
    }
    let (first, line) = match r.out.iter().position(|&c| c == b'\n') {
        Some(i) => (&r.out[..i], shell::subst(&r.out[i + 1..])),
        None => (&r.out[..], Vec::new()),
    };
    let (wx, wy) = xy(first);
    let (Some(x), Some(y)) = (shell::dec(&wx), shell::dec(&wy)) else {
        return Err(ctx.die(cat!("click: omabox-tree gave no point (", r.out, ")")));
    };
    say(cat!("click: ", line, ": at ", num(x), ",", num(y)));
    if !layer.is_empty() {
        return Ok((x, y));
    }
    *sels = vec![jq_r(".address", &r.win)];
    to_screen(ctx, st, raise, &[], sels, x, y)
}

/// --image FILE: the middle of the one match of SPEC (--index N: the Nth in reading order), moved by
/// OFFSET; in the window SELS picks, to the screen as --window maps X Y; its line said. None is exit 1,
/// several without --index exit 2 with their lines, numbered (as --find's), a near tie (a scaled
/// template's one match with a look-alike within find::NEAR of it) exit 2 with both.
fn found_image(
    ctx: &mut Ctx,
    st: &mut Settle,
    raise: bool,
    sels: &mut Vec<Vec<u8>>,
    spec: &find::Spec,
    index: Option<i64>,
    offset: (i64, i64),
) -> Res<(i64, i64)> {
    let (f, fr) = find::prepare(ctx, "click", spec)?;
    if !f.note.is_empty() {
        say(&f.note);
    }
    let s = f.look(&fr);
    if s.hits.is_empty() {
        say(cat!("click: ", f.none_words(&s)));
        return Err(Exit(1));
    }
    // (a near tie is refused with --index too: the place it ties with is no match to pick)
    if let Some(w) = find::tie_words(&s) {
        say(cat!(
            "click: ",
            f.name,
            " matched at ",
            s.hits[0].line(),
            ", but ",
            w
        ));
        return Err(Exit(2));
    }
    let n = s.hits.len();
    let m = match index {
        Some(k) => {
            let Some(m) = usize::try_from(k - 1).ok().and_then(|i| s.hits.get(i)) else {
                let (es, are) = if n == 1 { ("", "is") } else { ("es", "are") };
                say(format!("click: --index {k}: {n} match{es} {are} in view"));
                return Err(Exit(1));
            };
            m
        }
        None if n > 1 => {
            let more = if s.more { "more than " } else { "" };
            say(cat!(
                "click: ",
                more,
                n.to_string(),
                " matches of ",
                f.name,
                " in ",
                f.where_(),
                ": pick one with --index N"
            ));
            let _ = std::io::Write::write_all(&mut std::io::stderr(), &find::numbered(&s.hits, 20));
            return Err(Exit(2));
        }
        None => &s.hits[0],
    };
    let (dx, dy) = offset;
    let (x, y) = match &m.win {
        Some((addr, wx, wy)) => {
            *sels = vec![addr.clone()];
            (wx + m.w / 2 + dx, wy + m.h / 2 + dy)
        }
        None => {
            let (cx, cy) = m.middle();
            (cx + dx, cy + dy)
        }
    };
    let (x, y) = to_screen(ctx, st, raise, &[], sels, x, y)?;
    say(cat!(
        "click: ",
        f.name,
        " at ",
        m.line(),
        ": at ",
        num(x),
        ",",
        num(y)
    ));
    Ok((x, y))
}

/// --offset's DX,DY: whole pixels, either way.
fn offset_arg(ctx: &Ctx, v: &[u8]) -> Res<(i64, i64)> {
    let p = shell::re_match("^-?[0-9]{1,5},-?[0-9]{1,5}$", v)
        .then(|| {
            let i = v.iter().position(|&c| c == b',')?;
            Some((shell::dec(&v[..i])?, shell::dec(&v[i + 1..])?))
        })
        .flatten();
    p.ok_or_else(|| {
        ctx.die(cat!(
            "click: --offset takes DX,DY in pixels (40,0: 40 to the right), got ",
            v
        ))
    })
}

/// --wait: the cursor where it is and where it goes is not the change looked for.
fn ignore_cursor(ctx: &Ctx, st: &mut Settle, x: i64, y: i64) -> Res<()> {
    let p = cursor_now(ctx)?;
    if !p.is_empty() {
        let r = cursor_rect(&p).ok_or(Exit(1))?;
        st.args.extend([b"--ignore".to_vec(), r]);
    }
    let r = cursor_rect(&cat!(num(x), " ", num(y))).ok_or(Exit(1))?;
    st.args.extend([b"--ignore".to_vec(), r]);
    Ok(())
}

/// The watch begun and `ready` read: SETTLE_FACTS and SETTLE_FXY set first.
fn watch(ctx: &Ctx, st: &mut Settle, facts: &'static str, x: i64, y: i64) -> Res<()> {
    st.facts = facts;
    st.fxy = cat!(num(x), " ", num(y));
    let mut tool = vec![b"settle".to_vec()];
    tool.extend(st.args.iter().cloned());
    st.begin(ctx, &tool)?;
    let json = st.json;
    st.ready(ctx, json)
}

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let (mut name, mut btn, mut double, mut xyv) =
        (Vec::new(), b"left".to_vec(), false, Vec::new());
    let (mut sels, mut raise, mut inp) = (Vec::new(), true, Vec::new());
    let (mut steps, mut mods, mut glide): (Option<i64>, Vec<u8>, Option<i64>) =
        (None, Vec::new(), None);
    let (mut find, mut layer, mut index) = (Vec::new(), Vec::new(), None);
    let (mut spec, mut offset) = (find::Spec::default(), None);
    let mut cell = None;
    let mut st = Settle::default();
    let mut sa = ShotAfter::new("click");
    let mut geom: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let v = args.get(i + 1);
        match a.as_slice() {
            b"-b" | b"--box" => {
                optarg(ctx, a, v)?;
                name = args[i + 1].clone();
                i += 1;
            }
            b"-w" | b"--window" => {
                optarg(ctx, a, v)?;
                sels.push(args[i + 1].clone());
                i += 1;
            }
            b"--active" => sels.push(b"active".to_vec()),
            b"--in" => {
                optarg(ctx, a, v)?;
                inp = args[i + 1].clone();
                i += 1;
            }
            b"--no-raise" => raise = false,
            b"--double" => double = true,
            b"--find" => {
                optarg(ctx, a, v)?;
                if args[i + 1].is_empty() {
                    return Err(ctx.die("click: --find takes a name (any case, or part of one)"));
                }
                find = args[i + 1].clone();
                i += 1;
            }
            b"-l" | b"--layer" => {
                optarg(ctx, a, v)?;
                layer = args[i + 1].clone();
                i += 1;
            }
            b"--image" => {
                optarg(ctx, a, v)?;
                spec.file = args[i + 1].clone();
                i += 1;
            }
            b"--similar" => {
                optarg(ctx, a, v)?;
                spec.sim = Some(find::similar_arg(ctx, "click", &args[i + 1])?);
                i += 1;
            }
            b"--offset" => {
                optarg(ctx, a, v)?;
                offset = Some(offset_arg(ctx, &args[i + 1])?);
                i += 1;
            }
            b"--index" => {
                optarg(ctx, a, v)?;
                let n = &args[i + 1];
                if !shell::re_match("^[1-9][0-9]{0,3}$", n) {
                    return Err(ctx.die(cat!("click: --index is 1 or more, got ", n)));
                }
                index = shell::dec(n);
                i += 1;
            }
            b"--steps" => {
                optarg(ctx, a, v)?;
                steps = Some(steps_arg(ctx, "click", &args[i + 1])?);
                i += 1;
            }
            b"--glide" => {
                optarg(ctx, a, v)?;
                glide = Some(glide_arg(ctx, "click", &args[i + 1])?);
                i += 1;
            }
            b"--mod" => {
                optarg(ctx, a, v)?;
                mods = mods_add(ctx, &mods, &args[i + 1])?;
                i += 1;
            }
            b"--cell" => {
                optarg(ctx, a, v)?;
                let Some(c) = crate::grid::cell_arg(&args[i + 1]) else {
                    return Err(ctx.die(cat!(
                        "click: --cell takes a cell of a grid shot, like C3 (column letter, row number) or C3:D3, got ",
                        args[i + 1]
                    )));
                };
                cell = Some(c);
                i += 1;
            }
            b"--shot" | b"--after" | b"--fit" => i += sa.opt(ctx, &args[i..])? - 1,
            w if button(w) => btn = w.to_vec(),
            w if w == b"-g" || w.starts_with(b"--") => {
                st.opt(ctx, &args[i..])?;
                if st.took == 0 {
                    return Err(unknown_opt(ctx, "click", a));
                }
                if w == b"-g" {
                    geom = args[i + 1].clone();
                }
                i += st.took - 1;
            }
            w => {
                if !shell::is_num(w) {
                    return Err(unexpected(
                        ctx,
                        "click",
                        w,
                        "(X Y in whole pixels, then a button: left, right, middle, side, extra, back or forward)",
                    ));
                }
                xyv.push(shell::dec(w).unwrap_or(0));
            }
        }
        i += 1;
    }
    sa.check(ctx, st.wait, st.json)?;
    st.wait |= sa.settles();
    sa.region(&geom, &mut st);
    // --find without --window clicks in the active window: its coordinates, as --window's.
    let on_window = sels.len() + usize::from(!find.is_empty() && layer.is_empty());
    st.opts_check(ctx, on_window)?;
    let image = !spec.file.is_empty();
    if cell.is_some() {
        if inp.is_empty() {
            return Err(ctx.die(
                "click: --cell goes with --in SHOT, the grid shot it is a cell of (shot --grid N)",
            ));
        }
        if !find.is_empty() || !xyv.is_empty() || image {
            return Err(ctx.die("click: --cell C3, X Y, --find TEXT or --image FILE: one of them"));
        }
    }
    if image && !find.is_empty() {
        return Err(ctx.die("click: --find TEXT or --image FILE, not both"));
    }
    if !image && (spec.sim.is_some() || offset.is_some()) {
        return Err(ctx.die("click: --similar and --offset go with --image FILE"));
    }
    if image {
        if !layer.is_empty() {
            return Err(ctx.die(
                "click: --layer goes with --find TEXT (--image looks at the screen, or at --window SEL's own pixels)",
            ));
        }
        if !xyv.is_empty() {
            return Err(ctx.die("click: --image FILE or X Y, not both"));
        }
        if !inp.is_empty() {
            return Err(ctx.die("click: --image FILE or --in SHOT, not both"));
        }
    } else if find.is_empty() {
        if !layer.is_empty() || index.is_some() {
            return Err(ctx.die("click: --layer and --index go with --find TEXT or --image FILE"));
        }
        if xyv.len() != 2 && cell.is_none() {
            let s = if xyv.len() == 1 { "" } else { "s" };
            return Err(ctx.die(format!("click: need X Y, got {} number{s}", xyv.len())));
        }
    } else if !xyv.is_empty() {
        return Err(ctx.die("click: --find TEXT or X Y, not both"));
    } else if !inp.is_empty() {
        return Err(ctx.die("click: --find TEXT or --in SHOT, not both"));
    } else if !layer.is_empty() && !sels.is_empty() {
        return Err(ctx.die("click: --window or --layer, not both"));
    }
    if !inp.is_empty() && !sels.is_empty() {
        return Err(ctx.die("click: --in or --window, not both"));
    }
    if !raise && inp.is_empty() && sels.is_empty() && (find.is_empty() || !layer.is_empty()) {
        return Err(ctx.die("click: --no-raise goes with --window or --in"));
    }
    if steps.is_some() && glide.is_some() {
        return Err(ctx.die("click: --steps or --glide, not both"));
    }
    select_box(ctx, &name)?;
    need_box(ctx)?;
    shell_note(ctx)?;
    sa.writable(ctx)?;
    // A recording's glide (record start --glide) unless --steps says how to get there.
    if steps.is_none() && glide.is_none() {
        glide = rec_glide(ctx).and_then(|g| shell::dec(&g));
    }
    // --cell (#268): the cell's middle, as an image pixel of the grid shot (--in maps it on).
    if let Some(c) = &cell {
        let (sizes, gn, m) = crate::screen::shot_grid(ctx, &inp)?;
        if !c.fits(gn) {
            return Err(ctx.die(cat!("click: --cell ", crate::grid::past(c, gn))));
        }
        let Some((px, py)) = crate::grid::middle_px(sizes, gn, m, *c) else {
            return Err(ctx.die(cat!(
                "--in: ",
                inp,
                ": its record in shots.tsv is not one omabox reads"
            )));
        };
        xyv = vec![px, py];
    }
    spec.sels = sels.clone();
    let (x, y) = if image {
        let off = offset.unwrap_or((0, 0));
        found_image(ctx, &mut st, raise, &mut sels, &spec, index, off)?
    } else if find.is_empty() {
        to_screen(ctx, &mut st, raise, &inp, &mut sels, xyv[0], xyv[1])?
    } else {
        found(ctx, &mut st, raise, &mut sels, &layer, &find, index)?
    };
    // --shot's picture: the window named, or that --find looked in; the layer named (#681). By its
    // address, read before the click: a title or the focus may change with it.
    if sa.shoots() && st.window {
        let w = win_select(ctx, &box_windows(ctx, None)?, &sels)?;
        sa.of_window(jq_r(".address", &w));
    } else if !layer.is_empty() {
        sa.of_layer(&layer);
    }
    let seq = click_seq(x, y, &btn, double);
    let ext = extent(ctx)?;
    on_screen(ctx, "click", &num(x), &num(y), &ext)?;
    travel(ctx, &ext, x, y, steps, glide)?;
    let marks = click_marks(&ext, &seq, &mods);
    if !st.wait {
        let t0 = epoch_us();
        sh_e(with_mods(ctx, &mods, |c| pointer_tool(c, &ext, &seq))?)?;
        mark(ctx, &t0, false, &marks);
        sa.pause();
        return sa.take(ctx);
    }
    ignore_cursor(ctx, &mut st, x, y)?;
    (st.expect_sels, st.expect_layer) = (sels, layer);
    watch(ctx, &mut st, "click", x, y)?;
    let t0 = epoch_us();
    sh_e(with_mods(ctx, &mods, |c| pointer_tool(c, &ext, &seq))?)?;
    mark(ctx, &t0, false, &marks);
    let json = st.json;
    let rc = st.end(ctx, "settle", json, b"the click was sent")?;
    if rc != 1 {
        sa.take(ctx)?;
    }
    code(rc)
}

/// The pointer tool's steps for a click of BTN at the screen's X Y (twice when DOUBLE).
fn click_seq(x: i64, y: i64, btn: &[u8], double: bool) -> Vec<Vec<u8>> {
    let mut seq = vec![
        b"move".to_vec(),
        num(x),
        num(y),
        b"click".to_vec(),
        btn.to_vec(),
    ];
    if double {
        seq.extend([b"click".to_vec(), btn.to_vec()]);
    }
    seq
}

/// --steps or --glide: the way to the screen's X Y first, on its own, so --wait watches what the
/// click does, not the pointer crossing the screen, and --mod holds its modifiers for the click alone.
fn travel(
    ctx: &Ctx,
    ext: &[u8],
    x: i64,
    y: i64,
    steps: Option<i64>,
    glide: Option<i64>,
) -> Res<()> {
    if steps.unwrap_or(1) > 1 || glide.is_some() {
        let (fx, fy) = pointer_at(ctx)?;
        let mut way = Vec::new();
        match glide {
            Some(g) => glide_to(&mut way, [&num(fx), &num(fy), &num(x), &num(y)], g),
            None => steps_to(&mut way, [fx, fy, x, y], steps.unwrap_or(1)),
        }
        let t0 = epoch_us();
        if !way.is_empty() {
            sh_e(pointer_tool(ctx, ext, &way)?)?;
            rec_input(ctx, &t0, &[cat!("ptr ", ext, " ", way.join(&b' '))]);
        }
    }
    Ok(())
}

/// The marks (for a peek window) of a click: the screen pixels it went to, however they were given.
fn click_marks(ext: &[u8], seq: &[Vec<u8>], mods: &[u8]) -> Vec<Vec<u8>> {
    let mut marks = vec![cat!("ptr ", ext, " ", seq.join(&b' '))];
    if !mods.is_empty() {
        marks.push(cat!("combo ", mods, "+click"));
    }
    marks
}

/// A left click at X,Y of the window SELS picks (its own coordinates), or with no SELS at the
/// screen's X,Y: sent as `click --window SEL X Y` (or `click X Y`) sends it, the window raised, a
/// covered point or one outside the window refused as click refuses them, a recording's glide taken.
/// `press` (#597) presses a control with no action through it. The screen point it went to.
pub fn click_at(ctx: &mut Ctx, sels: &[Vec<u8>], x: i64, y: i64, popup: bool) -> Res<(i64, i64)> {
    let (x, y) = press_point(ctx, sels, x, y, popup)?;
    let glide = rec_glide(ctx).and_then(|g| shell::dec(&g));
    let seq = click_seq(x, y, b"left", false);
    let ext = extent(ctx)?;
    on_screen(ctx, "click", &num(x), &num(y), &ext)?;
    travel(ctx, &ext, x, y, None, glide)?;
    let t0 = epoch_us();
    sh_e(pointer_tool(ctx, &ext, &seq)?)?;
    mark(ctx, &t0, false, &click_marks(&ext, &seq, b""));
    Ok((x, y))
}

/// X,Y of the window SELS picks (none: the screen's) on the screen; POPUP: in a list it has open, which
/// may go on past its edges (#622).
fn press_point(ctx: &Ctx, sels: &[Vec<u8>], x: i64, y: i64, popup: bool) -> Res<(i64, i64)> {
    if popup && !sels.is_empty() {
        let (px, py) = xy(&crate::win::popup_point(ctx, &num(x), &num(y), sels)?);
        return Ok((
            crate::num::read(ctx, "the list's point", &px)?,
            crate::num::read(ctx, "the list's point", &py)?,
        ));
    }
    let mut sels = sels.to_vec();
    to_screen(ctx, &mut Settle::default(), true, &[], &mut sels, x, y)
}

/// The wheel turned NOTCHES (down where positive) at X,Y of the window SELS picks, sent as `scroll
/// --window SEL X Y` sends it: `press` (#610) goes through a combo box's open list with it.
pub fn scroll_at(ctx: &mut Ctx, sels: &[Vec<u8>], x: i64, y: i64, notches: i64) -> Res<()> {
    let (x, y) = press_point(ctx, sels, x, y, true)?;
    let ext = extent(ctx)?;
    on_screen(ctx, "scroll", &num(x), &num(y), &ext)?;
    let seq = [
        b"move".to_vec(),
        num(x),
        num(y),
        b"scroll".to_vec(),
        num(notches * 15),
    ];
    let t0 = epoch_us();
    sh_e(pointer_tool(ctx, &ext, &seq)?)?;
    mark(
        ctx,
        &t0,
        false,
        &[cat!("ptr ", ext, " ", pointer_marks(&seq))],
    );
    Ok(())
}

/// `awk -v a=V 'BEGIN { exit a == 0 }'` and the like: a number awk reads from a word.
fn zero(v: &[u8]) -> bool {
    awk_num(v) == 0.0
}

/// V of WORD (scroll, hscroll) for a wheel of HIRES events a notch: whole notches for the tool, each made a
/// HIRES-th by finer_wheel's factor; at most 600 a word (the tool's own bound is 10000).
fn hires_scrolls(word: &[u8], v: f64, hires: i64) -> Vec<Vec<u8>> {
    let mut left = ((v.abs() / 15.0 * hires as f64).round() as i64).max(1);
    let mut out = Vec::new();
    while left > 0 {
        let n = left.min(600);
        left -= n;
        out.extend([word.to_vec(), num(if v < 0.0 { -15 * n } else { 15 * n })]);
    }
    out
}

/// The box's `input:scroll_factor` divided by HIRES until the Trap is dropped (#683): a virtual pointer
/// sends whole notches only, and Hyprland's factor is what makes one a part (value and value120 both).
///
/// One call at a time in a box: a second that read the factor meanwhile would put back the first's. The Trap
/// goes before the lock.
fn finer_wheel(ctx: &Ctx, hires: i64) -> Res<(crate::trap::Trap, crate::boxes::Lock)> {
    let lock = crate::boxes::lock_file(&ctx.at("hires-lock"), std::time::Duration::from_secs(60))
        .ok_or_else(|| {
        ctx.die("scroll --hires: another one in this box has not ended in 60 s (nothing sent)")
    })?;
    let now = crate::hypr::hypr_json(ctx, &["getoption", "input:scroll_factor"])?;
    let f = serde_json::from_slice::<serde_json::Value>(&now)
        .ok()
        .and_then(|j| j.get("float")?.as_f64())
        .ok_or_else(|| ctx.die("scroll --hires: cannot read the box's input:scroll_factor"))?;
    let set = |ctx: &Ctx, v: f64| {
        let a = [
            "timeout".into(),
            "6".into(),
            "hyprctl".into(),
            "eval".into(),
            format!("hl.config({{ input = {{ scroll_factor = {v} }} }})"),
        ]
        .map(String::into_bytes);
        on_box(ctx, &a, false, Out::Null, ErrTo::Null)
    };
    let c = ctx.clone();
    crate::trap::made(|| {
        let r = set(ctx, f / hires as f64).or_exit()?.rc;
        let t = crate::trap::on_exit(move || {
            let _ = set(&c, f);
        });
        if r != 0 {
            return Err(ctx.die("scroll --hires: the box's Hyprland did not take the finer wheel"));
        }
        Ok((t, lock))
    })
}

pub fn scroll(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let (mut name, mut sels, mut raise) = (Vec::new(), Vec::new(), true);
    let mut xyv: Vec<Vec<u8>> = Vec::new();
    let (mut inp, mut source, mut mods) = (Vec::new(), Vec::new(), Vec::new());
    let (mut every, mut hires): (Option<i64>, i64) = (None, 1);
    let mut st = Settle::default();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let v = args.get(i + 1);
        match a.as_slice() {
            b"-b" | b"--box" => {
                optarg(ctx, a, v)?;
                name = args[i + 1].clone();
                i += 1;
            }
            b"-w" | b"--window" => {
                optarg(ctx, a, v)?;
                sels.push(args[i + 1].clone());
                i += 1;
            }
            b"--active" => sels.push(b"active".to_vec()),
            b"--in" => {
                optarg(ctx, a, v)?;
                inp = args[i + 1].clone();
                i += 1;
            }
            b"--no-raise" => raise = false,
            b"--mod" => {
                optarg(ctx, a, v)?;
                mods = mods_add(ctx, &mods, &args[i + 1])?;
                i += 1;
            }
            b"--every" => {
                optarg(ctx, a, v)?;
                every = Some(crate::input::pause_ms(ctx, "scroll --every", &args[i + 1])?);
                i += 1;
            }
            b"--hires" => {
                optarg(ctx, a, v)?;
                // (a notch is 120 in wl_pointer's value120: a part of it is a whole number too)
                hires = shell::dec(&args[i + 1])
                    .filter(|n| (2..=120).contains(n) && 120 % n == 0)
                    .ok_or_else(|| {
                        ctx.die(cat!(
                            "scroll: --hires is the events one notch is sent as, a divisor of 120 (2, 4, 8, 12, ...), got ",
                            args[i + 1]
                        ))
                    })?;
                i += 1;
            }
            b"--source" => {
                optarg(ctx, a, v)?;
                let s = &args[i + 1];
                if !shell::re_match("^(wheel|finger|continuous|tilt)$", s) {
                    return Err(ctx.die(cat!(
                        "scroll: --source is wheel, finger, continuous or tilt, got ",
                        s
                    )));
                }
                source = s.clone();
                i += 1;
            }
            b"-h" | b"--help" => return crate::args::usage("scroll"),
            w if w == b"-g" || w.starts_with(b"--") => {
                st.opt(ctx, &args[i..])?;
                if st.took == 0 {
                    return Err(unknown_opt(ctx, "scroll", a));
                }
                i += st.took - 1;
            }
            w => {
                if !shell::re_match(r"^-?[0-9]+(\.[0-9]+)?$", w) {
                    return Err(unexpected(
                        ctx,
                        "scroll",
                        w,
                        "(X Y DY [DX]: numbers; 15 is one wheel notch, positive down and right)",
                    ));
                }
                xyv.push(w.to_vec());
            }
        }
        i += 1;
    }
    st.opts_check(ctx, sels.len())?;
    if !(3..=4).contains(&xyv.len()) {
        return Err(
            ctx.die("scroll: need X Y DY [DX] (15 is one wheel notch; positive is down and right)")
        );
    }
    if !(shell::is_num(&xyv[0]) && shell::is_num(&xyv[1])) {
        return Err(ctx.die(cat!(
            "scroll: X Y are whole pixels, got ",
            xyv[0],
            " ",
            xyv[1]
        )));
    }
    let dx: Vec<u8> = xyv.get(3).cloned().unwrap_or_default();
    let (a, b) = (
        awk_num(&xyv[2]),
        awk_num(if dx.is_empty() { b"0" } else { &dx }),
    );
    let inr = |v: f64| (-10_000.0..=10_000.0).contains(&v);
    if !(inr(a) && inr(b) && (a != 0.0 || b != 0.0)) {
        return Err(ctx.die("scroll: DY and DX are -10000 to 10000, not both 0"));
    }
    if (every.is_some() || hires > 1) && source != b"wheel" && source != b"tilt" {
        return Err(
            ctx.die("scroll: --every and --hires are a wheel's: add --source wheel (or tilt)")
        );
    }
    if !inp.is_empty() && !sels.is_empty() {
        return Err(ctx.die("scroll: --in or --window, not both"));
    }
    if !raise && inp.is_empty() && sels.is_empty() {
        return Err(ctx.die("scroll: --no-raise goes with --window or --in"));
    }
    select_box(ctx, &name)?;
    need_box(ctx)?;
    shell_note(ctx)?;
    let (x0, y0) = (
        shell::dec(&xyv[0]).unwrap_or(0),
        shell::dec(&xyv[1]).unwrap_or(0),
    );
    let (x, y) = to_screen(ctx, &mut st, raise, &inp, &mut sels, x0, y0)?;
    let ext = extent(ctx)?;
    on_screen(ctx, "scroll", &num(x), &num(y), &ext)?;
    let mut seq = vec![b"move".to_vec(), num(x), num(y)];
    if !source.is_empty() {
        seq.extend([b"source".to_vec(), source.clone()]);
    }
    if every.is_some() || hires > 1 {
        let gap = every.unwrap_or(15) as f64 / hires as f64;
        seq.extend([b"every".to_vec(), format!("{gap:.3}").into_bytes()]);
    }
    for (w, v) in [(&b"scroll"[..], &xyv[2]), (b"hscroll", &dx)] {
        if v.is_empty() || zero(v) {
        } else if hires > 1 {
            seq.extend(hires_scrolls(w, awk_num(v), hires));
        } else {
            seq.extend([w.to_vec(), v.clone()]);
        }
    }
    if hires == 1 && (source == b"wheel" || source == b"tilt") {
        let note = wheel_note(&xyv[2], if dx.is_empty() { b"0" } else { &dx });
        if !note.is_empty() {
            say(cat!(
                "scroll: a ",
                source,
                " turns in notches of 15: ",
                note
            ));
        }
    }
    // --mod (#167): Omarchy's SUPER+wheel binds (workspaces, groups), held as click and drag hold them.
    let mut marks = vec![cat!("ptr ", ext, " ", pointer_marks(&seq))];
    if !mods.is_empty() {
        marks.push(cat!("combo ", mods, "+scroll"));
    }
    let _factor = (hires > 1).then(|| finer_wheel(ctx, hires)).transpose()?;
    let t0 = epoch_us();
    if !st.wait {
        sh_e(with_mods(ctx, &mods, |c| pointer_tool(c, &ext, &seq))?)?;
        mark(ctx, &t0, false, &marks);
        return Ok(());
    }
    ignore_cursor(ctx, &mut st, x, y)?;
    st.expect_sels = sels;
    watch(ctx, &mut st, "scroll", x, y)?;
    let t0 = epoch_us();
    sh_e(with_mods(ctx, &mods, |c| pointer_tool(c, &ext, &seq))?)?;
    mark(ctx, &t0, false, &marks);
    let json = st.json;
    code(st.end(ctx, "settle", json, b"the scroll was sent")?)
}
