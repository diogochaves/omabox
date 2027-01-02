//! `check point`: a scenario's checkpoint, its shot, tree, proofs and holes.

use super::*;

// --- check point ---

/// check_ignore_px OX OY LW LH IW IH X Y W H: a checkpoint's --ignore region in its shot's pixels,
/// "X Y W H", cut to the shot and rounded outwards; None when none of it is in the shot.
pub(super) fn ignore_px(v: [i64; 10]) -> Option<Vec<u8>> {
    let [ox, oy, lw, lh, iw, ih, mut x, mut y, gw, gh] = v;
    let (mut x2, mut y2) = (x + gw, y + gh);
    if x <= ox {
        x = ox;
    }
    if y <= oy {
        y = oy;
    }
    if x2 >= ox + lw {
        x2 = ox + lw;
    }
    if y2 >= oy + lh {
        y2 = oy + lh;
    }
    if !(x2 > x && y2 > y) || lw == 0 || lh == 0 {
        return None;
    }
    let (x, y) = ((x - ox) * iw / lw, (y - oy) * ih / lh);
    let (x2, y2) = (
        ((x2 - ox) * iw + lw - 1) / lw,
        ((y2 - oy) * ih + lh - 1) / lh,
    );
    Some(format!("{x} {y} {} {}", x2 - x, y2 - y).into_bytes())
}

/// ignore_px's region cut to the shot, as "WxH at X,Y" in its own coordinates, when the shot cut it
/// (#342: a region given in the wrong coordinates was kept as a sliver, without a word); None when
/// it lies wholly inside, or wholly outside (ignore_px's None, said apart).
pub(super) fn ignore_cut(v: [i64; 10]) -> Option<String> {
    let [ox, oy, lw, lh, _, _, x, y, gw, gh] = v;
    let (cx, cy) = (x.max(ox), y.max(oy));
    let (cx2, cy2) = ((x + gw).min(ox + lw), (y + gh).min(oy + lh));
    let cut = (cx, cy, cx2, cy2) != (x, y, x + gw, y + gh);
    (cut && cx2 > cx && cy2 > cy).then(|| format!("{}x{} at {cx},{cy}", cx2 - cx, cy2 - cy))
}

/// `"$self" -b NAME ARGS... >/dev/null 2>FILE` (FILE None: 2>&1 to /dev/null), with ENV: its status.
fn self_cmd(ctx: &Ctx, args: &[Vec<u8>], err: Option<&[u8]>, env: &[(&str, &str)]) -> i32 {
    let mut c = crate::sig::omabox_cmd();
    c.arg("-b").arg(OsStr::from_bytes(&ctx.name));
    c.args(args.iter().map(|a| OsStr::from_bytes(a)));
    for (k, v) in env {
        c.env(k, v);
    }
    c.stdout(Stdio::null());
    match err {
        Some(p) => match std::fs::File::create(shell::path(p)) {
            Ok(f) => c.stderr(Stdio::from(f)),
            Err(e) => {
                say(cat!("check: ", crate::shots::cant_write(p, &e)));
                return 1;
            }
        },
        None => c.stderr(Stdio::null()),
    };
    crate::sig::run_status(c).unwrap_or(127)
}

/// `$(tail -n 1 FILE)`.
fn tail1(p: &[u8]) -> Vec<u8> {
    let d = std::fs::read(shell::path(p)).unwrap_or_default();
    let d = d.strip_suffix(b"\n").unwrap_or(&d);
    let l = d.rsplit(|&c| c == b'\n').next().unwrap_or_default();
    strip_nl(l)
}

pub(super) fn check_point(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let (mut name, mut id, mut sels, mut geom) =
        (Vec::new(), Vec::new(), Vec::<Vec<u8>>::new(), Vec::new());
    let mut masks: Vec<Vec<u8>> = Vec::new();
    let mut outd = shell::env_or_empty("OMABOX_CHECK_OUT");
    let mut tmo = b"15s".to_vec();
    // Proofs (#266): what the screen must show, in words (for whoever judges it), and checked.
    let (mut expects, mut etrees, mut ecmd) = (Vec::new(), Vec::new(), Vec::<Vec<u8>>::new());
    let mut eimgs: Vec<Vec<u8>> = Vec::new();
    let mut warned = false;
    let mut i = 0;
    while i < args.len() {
        let x = &args[i];
        let v = args.get(i + 1);
        match x.as_slice() {
            b"-b" | b"--box" => {
                optarg(ctx, x, v)?;
                name = args[i + 1].clone();
                i += 1;
            }
            b"-w" | b"--window" => {
                optarg(ctx, x, v)?;
                sels.push(args[i + 1].clone());
                i += 1;
            }
            b"--active" => sels.push(b"active".to_vec()),
            b"-g" => {
                optarg(ctx, x, v)?;
                let Some(g) = geom_parse(&args[i + 1]) else {
                    return Err(ctx.die(cat!("check point: -g is \"X,Y WxH\", got ", args[i + 1])));
                };
                geom = geom_text(&g);
                i += 1;
            }
            b"--ignore" => {
                optarg(ctx, x, v)?;
                let g = geom_parse(&args[i + 1]).ok_or_else(|| {
                    ctx.die(cat!(
                        "check point: --ignore is \"X,Y WxH\" (with --window in its coordinates, else the screen's), got ",
                        args[i + 1]
                    ))
                })?;
                masks.push(g.join(&b' '));
                i += 1;
            }
            b"--timeout" => {
                optarg(ctx, x, v)?;
                let t = &args[i + 1];
                if !crate::num::ms_duration(t).is_some_and(|ms| ms <= WAIT_MAX_MS) {
                    return Err(ctx.die(cat!(
                        "check point: --timeout takes a duration up to 10m, like 15s (a bare number is seconds), got ",
                        t
                    )));
                }
                tmo = t.clone();
                i += 1;
            }
            b"-o" | b"--output" => {
                optarg(ctx, x, v)?;
                outd = args[i + 1].clone();
                i += 1;
            }
            b"--describe" | b"--expect" | b"--expect-tree" => {
                optarg(ctx, x, v)?;
                let t = one_line(&args[i + 1]);
                if t.iter().all(|&c| c == b' ') {
                    return Err(ctx.die(cat!(
                        "check point: ",
                        x,
                        " takes a text, got an empty one"
                    )));
                }
                if x == b"--expect-tree" {
                    etrees.push(t);
                } else {
                    expects.push(t);
                }
                // (#565: its name before 1.22 reads as a check, beside --expect-tree; it checks nothing)
                if x == b"--expect" && !warned {
                    ctx.deprecated(b"check point --expect", b"check point --describe", "1.25")?;
                    warned = true;
                }
                i += 1;
            }
            b"--expect-image" => {
                optarg(ctx, x, v)?;
                if args[i + 1].is_empty() {
                    return Err(
                        ctx.die("check point: --expect-image takes a PNG, a crop of a shot")
                    );
                }
                eimgs.push(args[i + 1].clone());
                i += 1;
            }
            b"--expect-cmd" => {
                if v.map(Vec::as_slice) != Some(b"--") || i + 2 >= args.len() {
                    return Err(ctx.die(
                        "check point: --expect-cmd -- CMD [ARG...], last: everything after -- is the command, run in the box",
                    ));
                }
                ecmd = args[i + 2..].to_vec();
                break;
            }
            b"-h" | b"--help" => return crate::args::usage("check"),
            y if y.starts_with(b"-") => return Err(unknown_opt(ctx, "check point", x)),
            y => {
                if !id.is_empty() {
                    return Err(ctx.die(cat!("check point: one ID, got ", id, " and ", y)));
                }
                id = y.to_vec();
            }
        }
        i += 1;
    }
    if id.is_empty() {
        return Err(ctx.die("check point: which checkpoint? (an ID: letters, digits, . _ -)"));
    }
    if !shell::re_match(CHECK_ID_RE, &id) {
        return Err(ctx.die(cat!(
            "check point: an ID is letters, digits, . _ - (64 at most, not starting with . _ -), got ",
            id
        )));
    }
    if outd.is_empty() {
        return Err(ctx.die(
            "check point: outside a check run (omabox check run -- SCENARIO calls it), give -o DIR",
        ));
    }
    if !etrees.is_empty() && sels.is_empty() {
        return Err(ctx.die(
            "check point: --expect-tree reads a window's tree: give --window SEL (the shell's layers have no tree a check reads)",
        ));
    }
    // A checkpoint the run's --only does not name is not taken (#376): no wait, no shot.
    let only = env_only();
    if !wanted(&only, &id) {
        say(cat!(
            "check point ",
            id,
            ": skipped, not in --only (",
            only.join(&b','),
            ")"
        ));
        return Ok(());
    }
    mkdirs(ctx, &outd)?;
    let f = |ext: &str| cat!(outd, "/", id, ext);
    let png = f(".png");
    // (`[ ! -e ]`: a link to nothing is no shot taken)
    if shell::path(&png).exists() {
        return Err(ctx.die(cat!(
            "check point: ",
            id,
            " was taken already in this run (each ID once)"
        )));
    }
    select_box(ctx, &name)?;
    need_box(ctx)?;
    let mut wargs: Vec<Vec<u8>> = Vec::new();
    for s in &sels {
        wargs.push(b"--window".to_vec());
        wargs.push(s.clone());
    }
    let mut sargs = wargs.clone();
    if !geom.is_empty() {
        sargs.push(b"-g".to_vec());
        sargs.push(geom.clone());
        if sels.is_empty() {
            wargs = vec![b"-g".to_vec(), geom.clone()];
        }
    }
    let mut wa = w(&[
        b"wait".as_slice(),
        b"--timeout",
        &tmo,
        b"still",
        b"--quiet",
        b"500ms",
    ]);
    wa.extend(wargs.iter().cloned());
    let mut settled = "yes";
    match self_cmd(ctx, &wa, Some(&f(".wait")), &[]) {
        0 => {}
        124 => {
            settled = "no";
            say(cat!(
                "check point ",
                id,
                ": not still after ",
                tmo,
                ": taken anyway, marked unsettled (",
                tail1(&f(".wait")),
                ")"
            ));
        }
        _ => return Err(ctx.die(cat!("check point ", id, ": ", tail1(&f(".wait"))))),
    }
    rm(&f(".wait"));
    // Full size (--fit 0): a baseline is the same image on every machine (#281).
    let mut sa = vec![b"shot".to_vec()];
    sa.extend(sargs.iter().cloned());
    sa.extend(w(&[b"--fit".as_slice(), b"0", b"-o", &png]));
    if self_cmd(
        ctx,
        &sa,
        Some(&f(".shot")),
        &[("OMABOX_SHOT_NO_BASELINE", "1")],
    ) != 0
    {
        return Err(ctx.die(cat!(
            "check point ",
            id,
            ": the shot failed: ",
            tail1(&f(".shot"))
        )));
    }
    rm(&f(".shot"));
    // --ignore regions into the shot's pixels (#281): what the shot covers is in its record.
    if !masks.is_empty() {
        let p = crate::repo::readlink_f(&png).unwrap_or_default();
        let rec = std::fs::read(ctx.at("shots.tsv"))
            .ok()
            .map(|d| {
                let mut last = Vec::new();
                for l in d.split(|&c| c == b'\n') {
                    if l.split(|&c| c == b'\t').next() == Some(p.as_slice())
                        && !(l.is_empty() && p.is_empty())
                    {
                        last = l.to_vec();
                    }
                }
                last
            })
            .unwrap_or_default();
        // (fields after the sizes, a window shot's id (#584), are not read here)
        let fr = shell::read_ifs(&rec, 7, b"\t");
        let (kind, geo) = (fr[3].clone(), fr[4].clone());
        let gs = shell::read_ifs(&geo, 4, b"x ");
        let (lw, lh, iw, ih) = (&gs[0], &gs[1], &gs[2], &gs[3]);
        if !shell::re_match(
            "^[1-9][0-9]* [1-9][0-9]* [1-9][0-9]* [1-9][0-9]*$",
            &cat!(lw, " ", lh, " ", iw, " ", ih),
        ) {
            rm(&png);
            return Err(ctx.die(cat!(
                "check point ",
                id,
                ": no record of what its shot covers, for --ignore (a path with a tab or newline?)"
            )));
        }
        let (mut ox, mut oy) = (b"0".to_vec(), b"0".to_vec());
        let org = if shell::re_match("^window .* ", &kind) {
            Some(shell::read_fields(&kind, 4)[2].clone())
        } else {
            kind.strip_prefix(b"screen ").map(<[u8]>::to_vec)
        };
        if let Some(org) = org {
            ox = org
                .iter()
                .rposition(|&c| c == b',')
                .map_or(org.clone(), |i| org[..i].to_vec());
            oy = org
                .iter()
                .position(|&c| c == b',')
                .map_or(org.clone(), |i| org[i + 1..].to_vec());
        }
        let space = if sels.is_empty() {
            "the screen's coordinates"
        } else {
            "the window's coordinates"
        };
        let mut px = Vec::new();
        for g in &masks {
            let gw = shell::read_fields(g, 4);
            // (`local ... x2=$(($7 + $9)) y2=$(($8 + ${10}))`: one that is no number is said, and
            // the region left out)
            let ok = arith(&[&gw[0], &gw[2]]).is_some() && arith(&[&gw[1], &gw[3]]).is_some();
            let v = [
                ai(&ox),
                ai(&oy),
                ai(lw),
                ai(lh),
                ai(iw),
                ai(ih),
                ai(&gw[0]),
                ai(&gw[1]),
                ai(&gw[2]),
                ai(&gw[3]),
            ];
            match ignore_px(v).filter(|_| ok) {
                Some(m) => {
                    // (part of it outside the shot: what was kept said, #342)
                    if let Some(c) = ignore_cut(v) {
                        say(cat!(
                            "check point ",
                            id,
                            ": --ignore \"",
                            gw[0],
                            ",",
                            gw[1],
                            " ",
                            gw[2],
                            "x",
                            gw[3],
                            "\" is partly outside the shot (",
                            space,
                            "; it covers ",
                            lw,
                            "x",
                            lh,
                            " at ",
                            ox,
                            ",",
                            oy,
                            "): cut to ",
                            c
                        ));
                    }
                    px.push(m);
                }
                None => say(cat!(
                    "check point ",
                    id,
                    ": --ignore \"",
                    gw[0],
                    ",",
                    gw[1],
                    " ",
                    gw[2],
                    "x",
                    gw[3],
                    "\" has nothing in the shot (",
                    space,
                    "; it covers ",
                    lw,
                    "x",
                    lh,
                    " at ",
                    ox,
                    ",",
                    oy,
                    "): left out"
                )),
            }
        }
        masks = px;
    }
    let mut tree = "none";
    if !sels.is_empty() {
        let tj = f(".tree.json");
        let mut ta = vec![b"tree".to_vec()];
        ta.extend(wargs.iter().cloned());
        ta.push(b"--json".to_vec());
        let mut rc = self_out(ctx, &ta, &tj);
        if rc == 0 && !geom.is_empty() {
            let crop = f(".tree.crop");
            rc = 1;
            if let Some(cg) = geom_parse(&geom) {
                let mut a = w(&[b"crop-tree".as_slice(), &tj]);
                a.extend(cg.iter().cloned());
                let r = py(&a, None, false);
                let wrote = std::fs::write(shell::path(&crop), &r.out).is_ok();
                if r.ok() && wrote && crate::shots::mv_f(&crop, &tj) {
                    rc = 0;
                }
            }
            rm(&crop);
        }
        if rc == 0 {
            tree = "yes";
        } else {
            rm(&tj);
        }
    }
    // The proofs, read as the shot was taken (#266): each held or failed, with why.
    let mut proofs = Vec::new();
    for t in &etrees {
        let mut ta = vec![b"tree".to_vec()];
        for s in &sels {
            ta.push(b"--window".to_vec());
            ta.push(s.clone());
        }
        ta.extend([b"--find".to_vec(), t.clone()]);
        let pf = f(".proof");
        let rc = self_cmd(ctx, &ta, Some(&pf), &[]);
        let why = match rc {
            0 => Vec::new(),
            _ => {
                let l = tail1(&pf);
                let l = l.strip_prefix(b"omabox: ").unwrap_or(&l);
                let l = l.strip_prefix(b"tree: ").unwrap_or(l);
                if l.is_empty() {
                    format!("exit {rc}").into_bytes()
                } else {
                    one_line(l)
                }
            }
        };
        rm(&pf);
        proofs.push((cat!("tree \"", t, "\""), why));
    }
    // --expect-image FILE (#267): find --image on the screen, or in --window's own pixels.
    for im in &eimgs {
        let mut ta = vec![b"find".to_vec(), b"--image".to_vec(), im.clone()];
        for s in &sels {
            ta.push(b"--window".to_vec());
            ta.push(s.clone());
        }
        let pf = f(".proof");
        let rc = self_cmd(ctx, &ta, Some(&pf), &[]);
        let why = match rc {
            0 => Vec::new(),
            _ => {
                let l = tail1(&pf);
                let l = l.strip_prefix(b"omabox: ").unwrap_or(&l);
                let l = l.strip_prefix(b"find: ").unwrap_or(l);
                if l.is_empty() {
                    format!("exit {rc}").into_bytes()
                } else {
                    one_line(l)
                }
            }
        };
        rm(&pf);
        proofs.push((cat!("image ", one_line(im)), why));
    }
    if !ecmd.is_empty() {
        let ms = crate::num::ms_duration(&tmo).unwrap_or(15_000);
        let mut ra = w(&[b"run".as_slice(), b"--", b"timeout", b"-k", b"2"]);
        ra.push(format!("{}.{:03}", ms / 1000, ms % 1000).into_bytes());
        ra.extend(ecmd.iter().cloned());
        let pf = f(".proof");
        let rc = self_all(ctx, &ra, &pf);
        let last = one_line(&tail1(&pf));
        let why = match rc {
            0 => Vec::new(),
            124 => cat!("did not end within ", tmo, " (--timeout)"),
            125 => cat!("not run: ", last),
            126 | 127 => cat!("cannot run it (exit ", rc.to_string(), "): ", last),
            _ if last.is_empty() => format!("exit {rc}").into_bytes(),
            _ => cat!("exit ", rc.to_string(), ": ", last),
        };
        rm(&pf);
        let words: Vec<Vec<u8>> = ecmd.iter().map(|a| one_line(a)).collect();
        proofs.push((cat!("command ", words.join(&b' ')), why));
    }
    for (what, why) in &proofs {
        if !why.is_empty() {
            say(cat!(
                "check point ",
                id,
                ": proof failed: ",
                what,
                " (",
                why,
                ")"
            ));
        }
    }
    // Holes: a window's own transparent pixels; on the screen, the sentinel wallpaper enclosed by
    // surfaces. A region's are the screen's, shot once more whole.
    let (mut hoff, mut hres) = (Vec::new(), Vec::new());
    // (#508: a see-through bar's rectangles, left out of the holes only: never an ignore of the point)
    let mut bars: Vec<Vec<u8>> = Vec::new();
    let unreadable = b"could not read the shot (magick)".to_vec();
    if !sels.is_empty() {
        match check_holes(&png, "window", b"") {
            Some(h) => hres = h,
            None => hoff = unreadable,
        }
    } else {
        hoff = check_holes_off(ctx);
        if hoff.is_empty() && geom.is_empty() {
            match check_holes(&png, "screen", b"") {
                Some(h) => hres = h,
                None => hoff = unreadable,
            }
            bars = see_through_bars(ctx, &png);
        } else if hoff.is_empty() {
            let g = geom_parse(&geom).unwrap_or_default();
            let iws = crate::shots::png_size(&png)
                .map_or(g[2].clone(), |(a, _)| a.to_string().into_bytes());
            let sp = f(".screen.png");
            let sa = w(&[b"shot".as_slice(), b"--fit", b"0", b"-o", &sp]);
            if self_cmd(ctx, &sa, None, &[("OMABOX_SHOT_NO_BASELINE", "1")]) == 0 {
                // (`$((x * iw / w))` ...: one that is no number is said, its holes unread)
                let mut vals = Vec::new();
                for v in [&g[0], &iws, &g[2], &g[1], &g[3]] {
                    match arith(&[v]) {
                        Some(n) => vals.push(n),
                        None => break,
                    }
                }
                let within = (vals.len() == 5 && vals[2] != 0).then(|| {
                    let (x, iw, gw, y, h) = (vals[0], vals[1], vals[2], vals[3], vals[4]);
                    format!(
                        "{} {} {} {}",
                        x * iw / gw,
                        y * iw / gw,
                        String::from_utf8_lossy(&iws),
                        h * iw / gw
                    )
                    .into_bytes()
                });
                match within.and_then(|wn| check_holes(&sp, "screen", &wn)) {
                    Some(hh) => hres = hh,
                    None => hoff = unreadable,
                }
                bars = see_through_bars(ctx, &sp);
            } else {
                hoff = b"the screen's shot failed".to_vec();
            }
            rm(&sp);
        }
    }
    // A hole inside an --ignore region is left out with it.
    let mut holes = Vec::new();
    let hre = shell::Re::new(r"^(-?[0-9]+),(-?[0-9]+) ([0-9]+)x([0-9]+) [0-9]+$");
    'h: for hr in lines(&hres) {
        let Some(caps) = hre.as_ref().and_then(|re| re.captures(hr, false)) else {
            continue;
        };
        let g = |i: usize| {
            ai(&caps
                .get(i)
                .copied()
                .flatten()
                .map(|(a, b)| hr[a..b].to_vec())
                .unwrap_or_default())
        };
        for m in masks.iter().chain(&bars) {
            let mf = shell::read_fields(m, 4);
            let (x, y, mw, mh) = (ai(&mf[0]), ai(&mf[1]), ai(&mf[2]), ai(&mf[3]));
            if g(1) >= x && g(2) >= y && g(1) + g(3) <= x + mw && g(2) + g(4) <= y + mh {
                continue 'h;
            }
        }
        holes.extend_from_slice(&cat!("hole ", hr, "\n"));
    }
    let mut point = Vec::new();
    if !sels.is_empty() {
        point.extend_from_slice(&cat!("of window ", sels.join(&b' '), "\n"));
        if !geom.is_empty() {
            point.extend_from_slice(&cat!("crop ", geom, "\n"));
        }
    } else if !geom.is_empty() {
        point.extend_from_slice(&cat!("of region ", geom, "\n"));
    } else {
        point.extend_from_slice(b"of screen\n");
    }
    point.extend_from_slice(&cat!("settled ", settled, "\ntree ", tree, "\n"));
    for e in &expects {
        point.extend_from_slice(&cat!("expect ", e, "\n"));
    }
    for (what, why) in &proofs {
        if why.is_empty() {
            point.extend_from_slice(&cat!("proof\theld\t", what, "\n"));
        } else {
            point.extend_from_slice(&cat!("proof\tfailed\t", what, "\t", why, "\n"));
        }
    }
    for g in &masks {
        point.extend_from_slice(&cat!("ignore ", g, "\n"));
    }
    if !hoff.is_empty() {
        point.extend_from_slice(&cat!("holes off: ", hoff, "\n"));
    } else {
        point.extend_from_slice(b"holes checked\n");
        point.extend_from_slice(&holes);
    }
    let pf = f(".point");
    if let Err(e) = std::fs::write(shell::path(&pf), &point) {
        return Err(failed(ctx, crate::shots::cant_write(&pf, &e)));
    }
    if hoff.is_empty() && !holes.is_empty() {
        let what = hole_what(&pf);
        for l in lines(strip_nl1(&holes)) {
            let hr = shell::read_fields(l, 2)[1].clone();
            say(cat!(
                "check point ",
                id,
                ": ",
                what,
                " at ",
                pct_sp(&hr),
                " (",
                hash2_sp(&hr),
                " px): a hole"
            ));
        }
    }
    out(cat!(png, "\n"))
}

/// A text of the scenario's as one line of a .point (#266): tabs, newlines and returns as spaces.
pub(super) fn one_line(v: &[u8]) -> Vec<u8> {
    v.iter()
        .map(|&c| {
            if matches!(c, b'\n' | b'\r' | b'\t') {
                b' '
            } else {
                c
            }
        })
        .collect()
}

/// A .point's `expect` lines: what the scenario says that screen must show (#266).
pub(super) fn point_expect(p: &[u8]) -> Vec<Vec<u8>> {
    file_lines(p)
        .iter()
        .filter_map(|l| l.strip_prefix(b"expect ").map(<[u8]>::to_vec))
        .collect()
}

/// A .point's proofs that failed, "WHAT (WHY)" each (#266).
pub(super) fn failed_proofs(p: &[u8]) -> Vec<Vec<u8>> {
    file_lines(p)
        .iter()
        .filter_map(|l| l.strip_prefix(b"proof\tfailed\t"))
        .map(|r| {
            let mut f = r.splitn(2, |&c| c == b'\t');
            let what = f.next().unwrap_or_default();
            cat!(what, " (", f.next().unwrap_or_default(), ")")
        })
        .collect()
}

/// `  expect: TEXT` lines of a checkpoint, for check run's output.
pub(super) fn say_expect(p: &[u8]) -> Res<()> {
    for e in point_expect(p) {
        out(cat!("  expect: ", e, "\n"))?;
    }
    Ok(())
}

/// A plan's `expect` line for a checkpoint's card (none when it has no --describe).
pub(super) fn plan_expect(p: &[u8]) -> Vec<u8> {
    let e = point_expect(p);
    if e.is_empty() {
        return Vec::new();
    }
    cat!("expect\t", one_line(&e.join(b"; ".as_slice())), "\n")
}

/// `${V%$'\n'}`.
fn strip_nl1(v: &[u8]) -> &[u8] {
    v.strip_suffix(b"\n").unwrap_or(v)
}

/// `"$self" -b NAME ARGS... < /dev/null > FILE 2>&1`: its status (a proof's command, #266).
fn self_all(ctx: &Ctx, args: &[Vec<u8>], file: &[u8]) -> i32 {
    let f = match std::fs::File::create(shell::path(file)) {
        Ok(f) => f,
        Err(e) => {
            say(cat!("check: ", crate::shots::cant_write(file, &e)));
            return 125;
        }
    };
    let Ok(f2) = f.try_clone() else { return 125 };
    let mut c = crate::sig::omabox_cmd();
    c.arg("-b").arg(OsStr::from_bytes(&ctx.name));
    c.args(args.iter().map(|a| OsStr::from_bytes(a)));
    c.stdin(Stdio::null())
        .stdout(Stdio::from(f))
        .stderr(Stdio::from(f2));
    crate::sig::run_status(c).unwrap_or(127)
}

/// `"$self" -b NAME ARGS... > FILE 2>/dev/null`: its status.
fn self_out(ctx: &Ctx, args: &[Vec<u8>], file: &[u8]) -> i32 {
    let f = match std::fs::File::create(shell::path(file)) {
        Ok(f) => f,
        Err(e) => {
            say(cat!("check: ", crate::shots::cant_write(file, &e)));
            return 1;
        }
    };
    let mut c = crate::sig::omabox_cmd();
    c.arg("-b").arg(OsStr::from_bytes(&ctx.name));
    c.args(args.iter().map(|a| OsStr::from_bytes(a)));
    c.stdout(Stdio::from(f)).stderr(Stdio::null());
    crate::sig::run_status(c).unwrap_or(127)
}
