//! What shot's options mean against the box (design-6, #530): the file written, the box, the region
//! (--monitor, --layer, -g, a window), --since's shot, --cell's region and zoom, --zoom's limit and
//! --fit's scale. What reads the box is here; what it makes of what it read is in helpers of their
//! own, each tested without a box.

use super::opts::Opts;
use super::*;

/// What resolve leaves the capture beside the Shot: the region's size in the layout's pixels, its
/// longest side, and whether grim scales it (--fit).
pub(super) struct Size {
    pub lw: i64,
    pub lh: i64,
    pub long: i64,
    pub scaled: bool,
}

impl Shot {
    /// The shot asked for, before resolve aims it.
    fn asked(o: &Opts) -> Shot {
        Shot {
            out: o.out.clone(),
            tofd: o.tofd.clone(),
            zoom: o.zoom.clone(),
            fit: o.fit.clone(),
            monitor: o.monitor.clone(),
            json: o.json,
            changed: o.changed,
            g: o.g.clone(),
            masks: o.masks.clone(),
            grid: o.grid,
            ..Shot::default()
        }
    }
}

/// The options against the box, in the order shot has always read it. O's windows become --since's
/// shot's, when none was named.
pub(super) fn resolve(ctx: &mut Ctx, o: &mut Opts) -> Res<(Shot, Size)> {
    let mut s = Shot::asked(o);
    // A path that cannot be written is said so before anything is captured (issue #63).
    out_file(ctx, o, &mut s)?;
    if o.burst.is_none()
        && let Some(m) = png_named(&s.out)
    {
        say(m);
    }
    select_box(ctx, &o.name)?;
    need_box(ctx)?;
    shell_note(ctx)?;
    // (#487: a hang Hyprland shows, warned; the clients read through hypr_json, so a Hyprland that
    // does not answer is said here at once, never after a second wait of the hang check's own)
    let clients = hypr_json(ctx, &["clients"])?;
    crate::anr::note(&crate::anr::hangs_of(ctx, &clients));
    // --monitor (#122): that monitor's part of the layout, as -g would take it.
    if !s.monitor.is_empty() {
        if s.g.is_some() || !o.sels.is_empty() {
            return Err(ctx.die("shot: --monitor, -g or --window: one of them"));
        }
        let mons = strip_nl(&hypr_json(ctx, &["monitors"])?);
        s.g = Some(monitor_g(ctx, &mons, &s.monitor)?);
    }
    if !o.lsel.is_empty() {
        let lys = strip_nl(&hypr_json(ctx, &["layers"])?);
        let (l, r) = layer_g(ctx, &lys, o, || {
            Ok(strip_nl(&hypr_json(ctx, &["monitors"])?))
        })?;
        s.g = Some(r.clone());
        s.lrect = Some(r);
        s.layer = l;
    }
    if !o.since.is_empty() {
        let (sref, win) = since_ref(ctx, &o.since, !o.lsel.is_empty(), &o.sels)?;
        if let Some(w) = win
            && o.sels.is_empty()
        {
            o.sels = vec![w];
        }
        s.sref = Some(sref);
    }
    if s.tofd.is_empty() && s.out.is_empty() && o.burst.is_none() {
        let tmp = shell::env("TMPDIR")
            .filter(|t| !t.is_empty())
            .unwrap_or(b"/tmp".to_vec());
        let (out, f, d) = shot_path(ctx, &cat!(tmp, "/omabox-", ctx.name, "-", hms_ms(), ".png"))?;
        crate::cmd::down::note_unnamed(ctx, &out); // (`down` takes it with the box, #712)
        (s.out, s.file, s.dir) = (out, f, Some(d));
    }
    let mut wgeo = aim(ctx, &mut s, &o.sels)?;
    if let Some(gn) = s.grid {
        let (lw, lh) = grid_fine(ctx, &s, gn)?;
        // --cell: that cell of the grid over what was asked, shot as -g would take it, enlarged
        // (--zoom: to about shot-fit's size, 1000 px with none) and gridded again.
        if let Some(c) = o.cell {
            let at = |v: &[u8]| if v.is_empty() { Ok(0) } else { bi(v) };
            let r = crate::grid::rect([at(&s.gx)?, at(&s.gy)?, lw, lh], gn, c);
            s.g = Some(r.map(n));
            wgeo = aim(ctx, &mut s, &o.sels)?;
            grid_fine(ctx, &s, gn)?;
            if s.zoom.is_empty()
                && !o.fit_given
                && let Some(z) = cell_zoom(&s.fit, r)?
            {
                s.zoom = n(z);
                s.fit.clear();
            }
        }
    }
    let (lw, lh) = (bi(&s.lw)?, bi(&s.lh)?);
    zoom_fits(ctx, &s, lw, lh)?;
    let long = lw.max(lh);
    let scaled = !s.fit.is_empty() && fit_scale(ctx, &mut s, &wgeo, long)?;
    Ok((
        s,
        Size {
            lw,
            lh,
            long,
            scaled,
        },
    ))
}

/// The file the image goes to: a jailed caller's fd (--to-fd, said as --as), or OUT's path made
/// ready (shot_path); never a path here for a jailed agent.
fn out_file(ctx: &Ctx, o: &Opts, s: &mut Shot) -> Res<()> {
    if !s.tofd.is_empty() {
        if o.as_.is_empty() || !s.out.is_empty() {
            return Err(ctx.die("shot: --to-fd goes with --as NAME, without -o"));
        }
        fd_file(ctx, &s.tofd, true, "shot")?;
        s.out = o.as_.clone();
        s.file = cat!("/dev/fd/", s.tofd);
    } else {
        if in_jail() {
            return Err(ctx.die(
                "shot: a jailed agent's shot is written by its own omabox (--to-fd), never at a path here",
            ));
        }
        if !s.out.is_empty() && o.burst.is_none() {
            let (out, f, d) = shot_path(ctx, &s.out)?;
            // (as said: a RAM HOME's path in its stable DIR/home form, #520; written through D)
            (s.out, s.file, s.dir) = (crate::homeram::shown(&out), f, Some(d));
        }
    }
    Ok(())
}

/// --monitor NAME (#122): its part of the layout in MONS (hyprctl's monitors), "X Y W H" as -g's
/// words. One the box does not have, or listed 0x0, refused.
pub(super) fn monitor_g(ctx: &Ctx, mons: &[u8], name: &[u8]) -> Res<[Vec<u8>; 4]> {
    let r = Args::new(&["-r"])
        .kv("--arg", "n", name)
        .arg(format!("{JQ_MON}{}", crate::jqprog::SHOT_MON_JQ))
        .run(Some(mons), jq::Err::Inherit);
    sh_e(r.rc)?;
    let g = r.text();
    if g.is_empty() {
        let names = jq_r(crate::jqprog::MON_NAMES_JQ, mons);
        return Err(ctx.die(cat!(
            "shot: box '",
            ctx.name,
            "' has no monitor ",
            name,
            " (",
            names,
            ")"
        )));
    }
    if shell::re_match(r"^[-0-9]+\ [-0-9]+\ (0\ |[0-9]+\ 0$)", &g) {
        let one = Args::new(&["-c"])
            .kv("--arg", "n", name)
            .arg(crate::jqprog::MON_NAMED_JQ)
            .run(Some(mons), jq::Err::Inherit)
            .text();
        let zn = zero_note(&one, BoxMeta::load(&ctx.d).wayland_screen, None);
        let m = if zn.is_empty() {
            cat!("monitor ", name, " is listed 0x0: nothing to take")
        } else {
            zn
        };
        return Err(ctx.die(cat!("shot: ", m)));
    }
    let f = shell::read_fields(&g, 4);
    Ok([f[0].clone(), f[1].clone(), f[2].clone(), f[3].clone()])
}

/// --layer SEL (#473): the layer picked from LYS (hyprctl's layers; --monitor among one namespace's)
/// and its rectangle as -g takes the screen's (a fractional scale's crop is the screen's own pixels,
/// #423). One spanning its monitor (MONS, read only then) is all of it, said, with -g for a part: no
/// guess at what of it is drawn. With -g too, refused naming both (#478).
pub(super) fn layer_g(
    ctx: &Ctx,
    lys: &[u8],
    o: &Opts,
    mons: impl FnOnce() -> Res<Vec<u8>>,
) -> Res<(Vec<u8>, [Vec<u8>; 4])> {
    let l = crate::layer::layer_pick(ctx, "shot", lys, &o.lsel, &o.lmon)?;
    let f = shell::read_fields(&jq_r(r#""\(.x) \(.y) \(.w) \(.h)""#, &l), 4);
    let r = [f[0].clone(), f[1].clone(), f[2].clone(), f[3].clone()];
    if r.iter().any(|v| dec(v).is_none()) {
        return Err(ctx.die(cat!(
            "shot: layer ",
            crate::layer::layer_desc(&l),
            " has no place to crop to"
        )));
    }
    let mons = mons()?;
    let sp = Args::new(&["-r"])
        .kv("--argjson", "l", &l)
        .arg(format!("{JQ_MON}{}", crate::jqprog::SHOT_LAYER_SPAN_JQ))
        .run(Some(&mons), jq::Err::Null)
        .text();
    let spans = sp.strip_prefix(b"spans ".as_slice()).map(|rest| {
        match rest.iter().position(|&c| c == b' ') {
            Some(i) => (rest[..i].to_vec(), rest[i + 1..].to_vec()),
            None => (rest.to_vec(), Vec::new()),
        }
    });
    if !o.geom.is_empty() {
        let strip = spans.as_ref().filter(|(_, st)| !st.is_empty());
        return Err(ctx.usage_die(layer_and_g_text(
            &ctx.name,
            &crate::layer::layer_desc(&l),
            &r,
            &o.geom,
            strip.map(|(m, st)| (m.as_slice(), st.as_slice())),
        )));
    }
    if let Some((mon, strip)) = spans {
        let part = if strip.is_empty() {
            b"a part of it: shot -g \"X,Y WxH\" (the screen's coordinates)".to_vec()
        } else {
            cat!(
                "its bar, the strip ",
                mon,
                " reserves for it: shot -g \"",
                strip,
                "\""
            )
        };
        say(cat!(
            "shot: layer ",
            crate::layer::layer_desc(&l),
            " spans its monitor ",
            mon,
            ": the shot is all of it, drawn on or not; for ",
            part
        ));
    }
    Ok((l, r))
}

/// --since's shot as Shot.sref holds it.
pub(super) type SinceRef = [Vec<u8>; 7];

/// --since FILE: a whole shot of this box, unchanged, to compare with: its record (Shot.sref: the
/// file, as given, its mode, kind, region, pointer then and time in ms), and the window it was of
/// (for when none was named). LAYER: --layer was given (its shot is a crop of the screen at the
/// layer's place); SELS: the windows named.
pub(super) fn since_ref(
    ctx: &Ctx,
    since: &[u8],
    layer: bool,
    sels: &[Vec<u8>],
) -> Res<(SinceRef, Option<Vec<u8>>)> {
    if in_jail() {
        return Err(ctx.die("shot --since: a jailed agent's paths are never opened here"));
    }
    let sf = crate::repo::readlink_f(since).filter(|f| shell::path(f).is_file());
    let Some(sf) = sf else {
        return Err(ctx.die(cat!("shot --since: no such file: ", since)));
    };
    let rec = tsv_last(&ctx.at("shots.tsv"), &sf);
    if rec.is_empty() {
        let owner = crate::shotcmp::shot_owner(ctx, &sf);
        return Err(ctx.die(crate::shotcmp::not_shot_text(
            "shot --since",
            since,
            &ctx.name,
            owner.as_ref(),
        )));
    }
    let r = shell::read_ifs(&rec, 7, b"\t");
    let (grid, ident) = crate::shotcmp::rec_extras(&r[5..]);
    let (stp, smode, skind, sgeo) = (r[1].clone(), r[2].clone(), r[3].clone(), r[4].clone());
    if stamp(&sf) != stp {
        return Err(ctx.die(cat!("shot --since: ", since, " changed since the shot")));
    }
    if crate::grid::rec_parse(&grid).is_some() {
        return Err(ctx.die(cat!(
            "shot --since: ",
            since,
            " is a grid shot (lines drawn on it); --since takes a whole shot"
        )));
    }
    let mut win = None;
    if skind == b"screen 0,0" {
        if !sels.is_empty() {
            return Err(ctx.die(cat!(
                "shot --since: ",
                since,
                " is a shot of the screen, not of a window"
            )));
        }
    } else if layer && skind.starts_with(b"screen ") {
        // (a layer's shot is a crop of the screen at its place: changed() holds it to that)
    } else if shell::re_match("^window .* ", &skind) || skind.starts_with(b"screen ") {
        return Err(ctx.die(cat!(
            "shot --since: ",
            since,
            " is a crop (-g or --monitor); --since takes a whole shot"
        )));
    } else if let Some(a) = skind.strip_prefix(b"window ".as_slice()) {
        // The window at its address now must be the one shot (#593), whichever window is named.
        // (An older record's, with no id: by its address alone, as before.)
        if !ident.is_empty() {
            crate::shotcmp::shot_window(ctx, "shot --since", a, &ident)?;
        }
        win = Some(a.to_vec());
    }
    // (awk's last $2 of those lines: the field after the first tab, up to the next)
    let sptr = {
        let all = std::fs::read(ctx.at("changed/pointers.tsv")).unwrap_or_default();
        let mut p = Vec::new();
        for l in all.split(|&c| c == b'\n') {
            let mut f = l.split(|&c| c == b'\t');
            if f.next() == Some(sf.as_slice()) && !l.is_empty() {
                p = f.next().unwrap_or_default().to_vec();
            }
        }
        p
    };
    let t = split_at(&stp, b' ').1;
    let ms = fixed((awk_num(&t) * 1000.0).trunc(), 0);
    Ok((
        [
            sf,
            since.to_vec(),
            smode,
            skind,
            sgeo,
            if sptr.is_empty() { b"-".to_vec() } else { sptr },
            ms.into_bytes(),
        ],
        win,
    ))
}

/// --grid N over the region aimed (S.lw x S.lh): its size as numbers, or refused when a cell would be
/// under a pixel.
pub(super) fn grid_fine(ctx: &Ctx, s: &Shot, gn: i64) -> Res<(i64, i64)> {
    let (lw, lh) = (bi(&s.lw)?, bi(&s.lh)?);
    if lw < gn || lh < gn {
        return Err(ctx.die(cat!(
            "shot: a grid of ",
            n(gn),
            "x",
            n(gn),
            " over ",
            s.lw,
            "x",
            s.lh,
            " has cells under a pixel: fewer cells or a bigger region"
        )));
    }
    Ok((lw, lh))
}

/// --cell's enlargement when no --zoom or --fit was given: the zoom that brings cell R to about FIT
/// (the shot-fit setting's; 1000 px with none), at most 16 and 2000 px a side; None under 2.
pub(super) fn cell_zoom(fit: &[u8], r: [i64; 4]) -> Res<Option<i64>> {
    let t = if fit.is_empty() { 1000 } else { bi(fit)? };
    let long = r[2].max(r[3]).max(1);
    let z = (t / long).min(2000 / long).min(16);
    Ok((z >= 2).then_some(z))
}

/// --zoom's limit on the region left once -g was cut (#240): 2000 px a side.
pub(super) fn zoom_fits(ctx: &Ctx, s: &Shot, lw: i64, lh: i64) -> Res<()> {
    if s.zoom.is_empty() {
        return Ok(());
    }
    let z = bi(&s.zoom)?;
    if lw.max(lh).saturating_mul(z) > 2000 {
        return Err(ctx.die(cat!(
            "shot: --zoom ",
            s.zoom,
            " of ",
            s.lw,
            "x",
            s.lh,
            " is ",
            n(lw.saturating_mul(z)),
            "x",
            n(lh.saturating_mul(z)),
            ": at most 2000 px a side, a smaller -g"
        )));
    }
    Ok(())
}

/// --fit: grim scales the capture (-s), truncating the size, so the factor is rounded up. What is
/// compared with N is the image grim writes without -s (#227): the layout's size times the highest
/// scale of the outputs captured; a window's capture is its buffer (finding 300). Whether it scales.
fn fit_scale(ctx: &Ctx, s: &mut Shot, wgeo: &[u8], long: i64) -> Res<bool> {
    let (native, base): (Vec<u8>, Vec<u8>);
    if !s.win.is_empty() {
        if !wgeo.is_empty() {
            native = win_native(wgeo)?;
        } else {
            let wsc = win_scale(ctx, &jq_r(".address", &s.win))?;
            native = fixed((long as f64 * awk_num(&wsc) + 0.5).trunc(), 0).into_bytes();
        }
        base = native.clone();
    } else {
        let mons = strip_nl(&hypr_json(ctx, &["monitors"])?);
        native = screen_native(&mons, [&s.gx, &s.gy, &s.lw, &s.lh], long);
        base = n(long);
    }
    let Some(f) = fit_factor(&native, &base, &s.fit) else {
        return Ok(false);
    };
    // (scaled, no pixel is the screen's: grim takes the region asked for, uncut)
    if s.cut.take().is_some()
        && let Some(i) = s.grim.iter().position(|w| w == b"-g")
    {
        s.grim[i + 1] = cat!(s.gx, ",", s.gy, " ", s.lw, "x", s.lh);
    }
    s.grim.extend([b"-s".to_vec(), f]);
    Ok(true)
}

/// A window crop's longest side in its buffer's pixels: WGEO is win_buf_geom's "X,Y WxH".
pub(super) fn win_native(wgeo: &[u8]) -> Res<Vec<u8>> {
    let f = shell::read_ifs(wgeo, 3, b"x ");
    let (bw, bh) = (bi(&f[1])?, bi(&f[2])?);
    Ok(n(bw.max(bh)))
}

/// A screen region's longest side (LONG) in the pixels grim writes: times the highest scale of the
/// outputs it touches in MONS (1 for none, or one that is no number). R: X Y W H as words, X and Y
/// empty for 0.
pub(super) fn screen_native(mons: &[u8], r: [&[u8]; 4], long: i64) -> Vec<u8> {
    let rx: &[u8] = if r[0].is_empty() { b"0" } else { r[0] };
    let ry: &[u8] = if r[1].is_empty() { b"0" } else { r[1] };
    let a = Args::new(&["-r"])
        .kv("--argjson", "x", rx)
        .kv("--argjson", "y", ry)
        .kv("--argjson", "w", r[2])
        .kv("--argjson", "h", r[3])
        .arg(format!("{JQ_MON}{}", crate::jqprog::SHOT_SCALE_JQ))
        .run(Some(mons), jq::Err::Null);
    let mut sc = if a.ok() { a.text() } else { b"1".to_vec() };
    if !shell::re_match(r"^[0-9]+(\.[0-9]+)?$", &sc) {
        sc = b"1".to_vec();
    }
    fixed(long as f64 * awk_num(&sc), 6).into_bytes()
}

/// grim's -s for --fit FIT, when the image (NATIVE px, its longest side) is bigger: FIT over BASE
/// (the side -s scales), rounded up at the sixth place. None: it fits as it is.
pub(super) fn fit_factor(native: &[u8], base: &[u8], fit: &[u8]) -> Option<Vec<u8>> {
    let fitn = awk_num(fit);
    if awk_num(native) <= fitn + 1e-9 {
        return None;
    }
    let f = ((fitn / awk_num(base) * 1e6 + 1.0).trunc()) / 1e6;
    Some(fixed(f, 6).into_bytes())
}
