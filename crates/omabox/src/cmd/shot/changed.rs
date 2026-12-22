//! shot --changed (#145, finding 243): the frame just taken against the last whole shot, the image
//! cropped to what differs.

use super::*;

const NO_EARLIER: &[u8] = b"no earlier shot of it to compare with";

/// shot --changed (#145, finding 243): the whole frame just taken against the last whole shot of the
/// same window or screen, or --since's; the image is the box around what differs, 16 px more each
/// side, recorded as a -g crop for --in. Not changes: where the pointer was (when it moved since),
/// --ignore's regions, and a caret alone (4 px thin, 40 long at most).
pub(super) fn changed(ctx: &mut Ctx, s: &mut Shot, lw: i64, lh: i64) -> Res<()> {
    let dir = cat!(ctx.d, "/changed");
    let rmf = |f: &[u8]| {
        let _ = std::fs::remove_file(shell::path(f));
    };
    let Some((iw, ih)) = png_size(&s.file) else {
        rmf(&s.file);
        return Err(ctx.die("shot: grim's image is not a PNG"));
    };
    // (the frame just taken not left in $D/changed when the box stops answering here: finding 427)
    let screen = match box_screen(ctx) {
        Ok(v) => v,
        Err(e) => {
            rmf(&s.file);
            return Err(e);
        }
    };
    let mode = split_at(&screen, b' ').1;
    let (key, what, ptr) = if !s.win.is_empty() {
        (
            s.where_
                .strip_prefix(b"window ".as_slice())
                .unwrap_or(&s.where_)
                .to_vec(),
            cat!("window ", win_desc(&s.win)),
            b"-".to_vec(),
        )
    } else {
        let p = crate::exit::muted(|| cursor_now(ctx).ok().filter(|p| !p.is_empty()));
        (
            s.ref_key(),
            if s.layer.is_empty() {
                b"the screen".to_vec()
            } else {
                cat!("layer ", crate::layer::layer_desc(&s.layer))
            },
            p.unwrap_or(b"-".to_vec()),
        )
    };
    // A layer's shot is a crop of the screen (#473): the pointer and --ignore's regions are the
    // screen's, moved by its place into the shot's.
    let (ox, oy) = if s.layer.is_empty() {
        (0, 0)
    } else {
        (bi(&s.gx)?, bi(&s.gy)?)
    };
    let moved = |r: &[u8]| -> Res<[i64; 4]> {
        let f = shell::read_ifs(r, 4, b",");
        Ok([bi(&f[0])? - ox, bi(&f[1])? - oy, bi(&f[2])?, bi(&f[3])?])
    };
    let geo = cat!(s.lw, "x", s.lh, " ", n(iw), "x", n(ih));
    let (mut rfile, mut rshot, mut rptr, mut rt) =
        (Vec::new(), Vec::new(), b"-".to_vec(), b"0".to_vec());
    let mut why = Vec::new();
    if let Some(r) = &s.sref {
        let (rmode, rkind, rgeo);
        [rfile, rshot, rmode, rkind, rgeo, rptr, rt] = r.clone();
        if rkind != s.where_ {
            rmf(&s.file);
            return Err(ctx.die(cat!(
                "shot --since: ",
                rshot,
                " is a shot of ",
                rkind,
                ", not of ",
                what
            )));
        }
        if rmode != mode {
            rmf(&s.file);
            return Err(ctx.die(cat!(
                "shot --since: ",
                rshot,
                " was taken at ",
                rmode,
                ", the box's mode is ",
                mode,
                " now"
            )));
        }
        if rgeo != geo {
            rmf(&s.file);
            let (a, b) = match rgeo.iter().position(|&c| c == b' ') {
                Some(i) => (rgeo[..i].to_vec(), rgeo[i + 1..].to_vec()),
                None => (rgeo.clone(), rgeo.clone()),
            };
            return Err(ctx.die(cat!(
                "shot --since: ",
                rshot,
                " is ",
                a,
                " as a ",
                b,
                " image; ",
                what,
                " is ",
                s.lw,
                "x",
                s.lh,
                " as ",
                n(iw),
                "x",
                n(ih),
                " now (--since takes a whole shot of it: no -g or --fit, and --fit 0 while shot-fit is set)"
            )));
        }
    } else if shell::path(&cat!(dir, "/", key, ".png")).is_file()
        && shell::path(&cat!(dir, "/", key, ".tsv")).is_file()
    {
        // `IFS=$'\t' read -r rshot rmode rgeo rptr rt ident < KEY.tsv`
        let line = std::fs::read(shell::path(&cat!(dir, "/", key, ".tsv"))).unwrap_or_default();
        let r = shell::read_ifs(&line, 6, b"\t");
        let (rmode, rgeo);
        [rshot, rmode, rgeo, rptr, rt] = [
            r[0].clone(),
            r[1].clone(),
            r[2].clone(),
            r[3].clone(),
            r[4].clone(),
        ];
        rfile = cat!(dir, "/", key, ".png");
        let (_, ident) = crate::shotcmp::rec_extras(&r[5..]);
        if crate::shotcmp::ident_differs(&ident, &s.win) {
            // (a closed window's address goes to the next one at once: #611)
            why = NO_EARLIER.to_vec();
        } else if rmode != mode {
            why = cat!("the box's mode was ", rmode, " at the last shot of it");
        } else if rgeo != geo {
            let a = rgeo
                .split(|&c| c == b' ')
                .next()
                .unwrap_or_default()
                .to_vec();
            why = cat!("it was ", a, " at the last shot of it");
        }
    } else {
        why = NO_EARLIER.to_vec();
        // Shots the shot-fit setting scales leave none (#188).
        let sf = crate::exit::muted(|| shot_fit_default().unwrap_or_default());
        if !sf.is_empty() {
            why.extend(b" (a shot scaled by shot-fit leaves none: shot --fit 0 for one)");
        }
    }
    // The image to the caller: renamed into place, or into a jailed caller's fd.
    let put_image = |ctx: &Ctx, s: &Shot, src: &[u8]| -> Res<()> {
        let ok = if !s.tofd.is_empty() {
            let fd: i32 = String::from_utf8_lossy(&s.tofd).parse().unwrap_or(-1);
            let data = std::fs::read(shell::path(src));
            // SAFETY: fd_file checked fd N is open for writing; ManuallyDrop keeps it open.
            let mut f = std::mem::ManuallyDrop::new(unsafe { std::fs::File::from_raw_fd(fd) });
            data.is_ok_and(|d| f.write_all(&d).is_ok())
        } else {
            let part = cat!(s.out, ".part");
            // (never through a link at PART: #338; in the folder held, when there is one)
            let (pb, ob) = (shell::basename(&part), shell::basename(&s.out));
            let made = |d: Option<&crate::shots::OutDir>| match d {
                Some(d) => d.create(&pb),
                None => crate::shots::create_nofollow(&part),
            };
            std::fs::File::open(shell::path(src))
                .and_then(|mut f| std::io::copy(&mut f, &mut made(s.dir.as_ref())?))
                .is_ok()
                && match &s.dir {
                    Some(d) => d.rename(&pb, &ob).is_ok(),
                    None => crate::shots::mv_f(&part, &s.out),
                }
        };
        if !ok {
            let _ = std::fs::remove_file(shell::path(&s.file));
            let _ = std::fs::remove_file(shell::path(&cat!(s.out, ".part")));
            return Err(ctx.die(cat!("shot: cannot write ", s.out)));
        }
        Ok(())
    };
    let rec = if s.tofd.is_empty() {
        s.out.clone()
    } else {
        cat!("/dev/fd/", s.tofd)
    };
    if !why.is_empty() {
        put_image(ctx, s, &s.file)?;
        let rgeo = cat!(geo, crate::shotcmp::ident_field(&s.win));
        shot_record(ctx, &s.out, &mode, &s.where_, &rgeo, &rec)?;
        let o = s.out.clone();
        s.layout_save(ctx, &o, &rec);
        shot_ref_save(ctx, &s.file, &key, &s.win, [&s.out, &mode, &geo, &ptr])?;
        rmf(&s.file);
        say(cat!(
            "--changed: ",
            why,
            ": a whole shot of ",
            what,
            " (",
            s.lw,
            "x",
            s.lh,
            "); click with --in ",
            s.out
        ));
        return s.said(
            [&s.out, &n(ox), &n(oy), &s.lw, &s.lh, &n(iw), &n(ih)],
            [b"whole", b"", &why],
        );
    }
    // What is left out, in image pixels: the pointer where it was, when it moved since; --ignore's.
    let mut rs = s.masks.clone();
    if rptr != b"-" && rptr != ptr {
        rs.push(cursor_rect(&rptr).ok_or(Exit(1))?);
    }
    let mut m = Vec::new();
    for r in &rs {
        m.push(to_image_px(moved(r)?, lw, lh, iw, ih).ok_or(Exit(1))?);
    }
    let Some(dbox) = diff_box(&rfile, &s.file, &m) else {
        rmf(&s.file);
        return Err(ctx.die("shot: --changed could not compare the frames (magick)"));
    };
    let ago = ms_s(n(now_ms().saturating_sub(bi(&rt)?)));
    let (mut x0, mut y0, mut x1, mut y1) = (0i64, 0i64, 0i64, 0i64);
    let mut caret = Vec::new();
    let mut boxed = dbox;
    if let Some([dx, dy, dw, dh]) = dbox {
        x0 = dx.saturating_mul(lw) / iw;
        y0 = dy.saturating_mul(lh) / ih;
        x1 = (dx
            .saturating_add(dw)
            .saturating_mul(lw)
            .saturating_add(iw)
            .saturating_sub(1))
            / iw;
        y1 = (dy
            .saturating_add(dh)
            .saturating_mul(lh)
            .saturating_add(ih)
            .saturating_sub(1))
            / ih;
        let (w, h) = (x1 - x0, y1 - y0);
        if caret_shaped(w, h) {
            caret = format!("; a caret? {w}x{h} at {x0},{y0} left out").into_bytes();
            boxed = None;
        }
    }
    // All of it where the pointer is now, which moved there: perhaps the pointer alone.
    let mut alone: &[u8] = b"";
    if boxed.is_some() && ptr != b"-" && ptr != rptr {
        let [x, y, w, h] = moved(&cursor_rect(&ptr).ok_or(Exit(1))?)?;
        if !(x0 < x || y0 < y || x1 > x + w || y1 > y + h) {
            alone = b"; all of it around the pointer, which moved there: perhaps the pointer alone";
        }
    }
    if boxed.is_none() {
        rmf(&s.file);
        say(cat!(
            "--changed: nothing changed in ",
            what,
            " since ",
            rshot,
            " (",
            ago,
            " ago)",
            caret,
            ": no image"
        ));
        return s.said(
            [b"", b"", b"", b"", b"", b"", b""],
            [b"nothing", &rshot, b""],
        );
    }
    // The crop: 16 px around it, inside the target; in image pixels as the image is scaled.
    x0 = if x0 > 16 { x0 - 16 } else { 0 };
    y0 = if y0 > 16 { y0 - 16 } else { 0 };
    x1 = if x1 + 16 < lw { x1 + 16 } else { lw };
    y1 = if y1 + 16 < lh { y1 + 16 } else { lh };
    let (cw, ch) = (x1 - x0, y1 - y0);
    let (ix, iy) = (x0 * iw / lw, y0 * ih / lh);
    let mut ciw = (x1 * iw + lw - 1) / lw - ix;
    let mut cih = (y1 * ih + lh - 1) / lh - iy;
    if ix + ciw > iw {
        ciw = iw - ix;
    }
    if iy + cih > ih {
        cih = ih - iy;
    }
    let crop = match shell::mktemp_in(&cat!(dir, "/.crop-XXXXXX")) {
        Ok((_, c)) => c,
        Err(e) => return Err(e),
    };
    let ok = crate::sig::command("magick")
        .arg(std::ffi::OsStr::from_bytes(&crate::shots::png_arg(&s.file)))
        .arg("-crop")
        .arg(format!("{ciw}x{cih}+{ix}+{iy}"))
        .arg("+repage")
        .args(["-define", "png:compression-level=1"])
        .arg(std::ffi::OsStr::from_bytes(&cat!("png:", crop)))
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        rmf(&s.file);
        rmf(&crop);
        return Err(ctx.die("shot: --changed could not crop the frame (magick)"));
    }
    put_image(ctx, s, &crop)?;
    rmf(&crop);
    let rwhere = if !s.win.is_empty() {
        cat!(s.where_, " ", n(x0), ",", n(y0), " ", s.lw, "x", s.lh)
    } else {
        cat!("screen ", n(ox + x0), ",", n(oy + y0))
    };
    shot_record(
        ctx,
        &s.out,
        &mode,
        &rwhere,
        &cat!(
            n(cw),
            "x",
            n(ch),
            " ",
            n(ciw),
            "x",
            n(cih),
            crate::shotcmp::ident_field(&s.win)
        ),
        &rec,
    )?;
    let o = s.out.clone();
    s.layout_save(ctx, &o, &rec);
    shot_ref_save(ctx, &s.file, &key, &s.win, [&s.out, &mode, &geo, &ptr])?;
    // Changes far apart make one big box: each named when they would be much smaller.
    let (mut places, mut cnt, mut area) = (Vec::new(), 0i64, 0i64);
    if cw * ch > 40_000 {
        for [px, py, pw, ph] in diff_parts(&rfile, &s.file, &m) {
            let (px, py, pw, ph) = (bi(&px)?, bi(&py)?, bi(&pw)?, bi(&ph)?);
            cnt += 1;
            area += pw * ph;
            if cnt <= 4 {
                if !places.is_empty() {
                    places.extend(b", ");
                }
                places.extend(
                    format!(
                        "{},{} {}x{}",
                        ox + px * lw / iw,
                        oy + py * lh / ih,
                        pw * lw / iw,
                        ph * lh / ih
                    )
                    .into_bytes(),
                );
            }
        }
        if !(cnt >= 2 && area * 2 * lw * lh / (iw * ih) < cw * ch) {
            places.clear();
        }
        if !places.is_empty() && cnt > 4 {
            places.extend(format!(" and {} more", cnt - 4).into_bytes());
        }
    }
    rmf(&s.file);
    let mut k = Vec::new();
    if ciw != cw {
        k = cat!("; image ", n(ciw), "x", n(cih), " (x", ratio(cw, ciw), ")");
    }
    let coords: &[u8] = if s.win.is_empty() {
        b""
    } else {
        b" (its coordinates)"
    };
    let pl = if places.is_empty() {
        Vec::new()
    } else {
        cat!("; it changed in ", n(cnt), " places: ", places)
    };
    say(cat!(
        "--changed since ",
        rshot,
        " (",
        ago,
        " ago): ",
        n(cw),
        "x",
        n(ch),
        " at ",
        n(ox + x0),
        ",",
        n(oy + y0),
        " of ",
        what,
        coords,
        k,
        pl,
        alone,
        "; click with --in ",
        s.out
    ));
    s.said(
        [
            &s.out,
            &n(ox + x0),
            &n(oy + y0),
            &n(cw),
            &n(ch),
            &n(ciw),
            &n(cih),
        ],
        [b"changed", &rshot, b""],
    )
}
