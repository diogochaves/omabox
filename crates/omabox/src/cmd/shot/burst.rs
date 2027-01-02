//! shot --burst N (#132, finding 212): N frames of one capture into a folder.

use super::*;

/// shot --burst N (#132, finding 212): N frames of the same capture, EVERY ms apart (0: back to
/// back), into a folder; each a shot of its own. From tools/burst, one capture client for the whole
/// burst (#196, finding 314); a box without it takes a grim a frame. --after: the action beside the
/// rest, from the first frame on; --diff: per frame, where it differs from the one before; --sheet:
/// one contact sheet (its --cols, when given).
pub(super) fn burst_run(
    ctx: &mut Ctx,
    s: &mut Shot,
    nf: i64,
    every: i64,
    sheet: Option<Option<usize>>,
    bd: bool,
    act_args: &[Vec<u8>],
) -> Res<()> {
    if !s.tofd.is_empty() {
        return Err(ctx.die(
            "shot --burst: not for a jailed agent yet (its frames would each need a file of the jail's)",
        ));
    }
    if (sheet.is_some() || bd) && !on_path("magick") {
        return Err(ctx.die(
            "shot: --sheet and --diff need ImageMagick's magick (package imagemagick, part of Omarchy)",
        ));
    }
    if s.out.is_empty() {
        // A folder of its own (#167), to the millisecond, made here (no -p): two bursts started
        // together never share one.
        let tmp = shell::env("TMPDIR")
            .filter(|t| !t.is_empty())
            .unwrap_or(b"/tmp".to_vec());
        let base = cat!(tmp, "/omabox-", ctx.name, "-burst-", hms_ms());
        let mut k = 1;
        s.out = base.clone();
        while std::fs::create_dir(shell::path(&s.out)).is_err() {
            if std::fs::symlink_metadata(shell::path(&s.out)).is_err() {
                return Err(ctx.die(cat!("shot --burst: cannot make ", s.out)));
            }
            k += 1;
            s.out = cat!(base, "-", n(k));
        }
    } else {
        let p = shell::path(&s.out);
        if p.exists() && !p.is_dir() {
            return Err(ctx.die(cat!(
                "shot --burst: ",
                s.out,
                " is a file; -o names a folder for the frames"
            )));
        }
        if !crate::shots::mkdir_p(&s.out) {
            return Err(ctx.die(cat!("shot --burst: cannot make ", s.out)));
        }
        // A folder used before (#167): the frames and sheet a burst wrote there go; only those.
        // (`rm -f -- "$out"/frame-[0-9][0-9][0-9].png "$out"/sheet.png`: a glob that matches
        // nothing, or a folder that cannot be listed, is the pattern itself, which rm -f takes as a
        // name: only a name that is not there is no failure.)
        let mut ok = true;
        let mut names: Vec<Vec<u8>> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&p) {
            for e in rd.flatten() {
                let nm = e.file_name().as_encoded_bytes().to_vec();
                if nm.len() == 13
                    && nm.starts_with(b"frame-")
                    && nm.ends_with(b".png")
                    && nm[6..9].iter().all(u8::is_ascii_digit)
                {
                    names.push(nm);
                }
            }
        }
        if names.is_empty() {
            names.push(b"frame-[0-9][0-9][0-9].png".to_vec());
        }
        names.push(b"sheet.png".to_vec());
        // Only what a burst writes goes (#338): a link, or a file that is not an image, refuses it.
        if let Some(m) = names
            .iter()
            .find_map(|nm| crate::shots::overwrite_refusal(&cat!(s.out, "/", nm)))
        {
            return Err(ctx.die(cat!("shot --burst: ", m)));
        }
        for nm in names {
            if let Err(e) = std::fs::remove_file(shell::path(&cat!(s.out, "/", nm))) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    ok = false;
                }
            }
        }
        if !ok {
            return Err(ctx.die(cat!(
                "shot --burst: cannot clear the frames an earlier burst left in ",
                s.out,
                " (frame-NNN.png, sheet.png)"
            )));
        }
    }
    s.out = crate::shots::real_or_end(ctx, &s.out)?;
    let (_, err) = shell::mktemp()?;
    let probe: Vec<Vec<u8>> = vec![
        b"test".to_vec(),
        b"-x".to_vec(),
        BOX_BURST.as_bytes().to_vec(),
    ];
    let one = on_box(ctx, &probe, false, Out::Inherit, ErrTo::Null).rc == 0;
    let (mut ts, mut files): (Vec<Vec<u8>>, Vec<Vec<u8>>) = (Vec::new(), Vec::new());
    let mut act: Option<std::process::Child> = None;
    // (`frame-%03d.png` of the tool's frame number, decimal: the tool writes them with %ld)
    let frame = |out: &[u8], i: &[u8]| -> Res<Vec<u8>> {
        Ok(cat!(out, "/frame-", format!("{:03}", bi(i)?)))
    };
    let spawn_act = |ctx: &Ctx| -> Option<std::process::Child> {
        if act_args.is_empty() {
            return None;
        }
        let mut c = crate::sig::omabox_cmd();
        c.arg("-b").arg(std::ffi::OsStr::from_bytes(&ctx.name));
        for a in act_args {
            c.arg(std::ffi::OsStr::from_bytes(a));
        }
        // (its output on stderr, not holding the frames' pipe; an asynchronous command's stdin is
        // /dev/null in a shell without job control)
        let e = crate::exec::dup_hi(2).ok()?;
        c.stdout(std::process::Stdio::from(e))
            .stdin(std::process::Stdio::null());
        crate::exec::background(&mut c);
        c.spawn().ok()
    };
    let fail =
        |ctx: &Ctx, at: usize, said: Vec<u8>, act: &mut Option<std::process::Child>| -> Exit {
            if let Some(a) = act.as_mut() {
                let _ = a.wait();
            }
            let _ = std::fs::remove_file(shell::path(&err));
            match box_alive(ctx) {
                Err(e) => return e,
                Ok(false) => {
                    return ctx.die(cat!(
                        "shot --burst: box '",
                        ctx.name,
                        "' went down at frame ",
                        n(at as i64)
                    ));
                }
                Ok(true) => {}
            }
            match hypr_answers(ctx) {
                Err(e) => return e,
                Ok(false) => {
                    return match hung_text(ctx, "") {
                        Ok(t) => ctx.die(cat!("shot --burst: ", t)),
                        Err(e) => e,
                    };
                }
                Ok(true) => {}
            }
            ctx.die(cat!(
                "shot --burst: frame ",
                n(at as i64),
                " failed: ",
                said
            ))
        };
    if one {
        // One client in the box (tools/burst), streaming `taken 1` once the first frame is taken (its
        // PNG is made beside the next ones, #710), then `frame I T LEN` and LEN bytes of PNG each. A
        // window is primed in it (finding 81).
        let mut a = vec![
            BOX_BURST.as_bytes().to_vec(),
            b"-n".to_vec(),
            n(nf),
            b"-e".to_vec(),
            n(every),
        ];
        if !s.win.is_empty() {
            a.extend([b"--prime".to_vec(), b"100".to_vec()]);
        }
        a.extend(s.grim[1..].iter().cloned());
        let Ok((pr, pw)) = crate::exec::pipe() else {
            let _ = std::fs::remove_file(shell::path(&err));
            return Err(Exit(1));
        };
        let ef = std::fs::File::create(shell::path(&err)).ok();
        let efd = ef.as_ref().map_or(-1, AsRawFd::as_raw_fd);
        let c = ctx.clone();
        // (bash's `<(...)`: SIGINT and SIGQUIT ignored in it)
        let tool = std::thread::spawn(move || {
            let r = crate::exec::on_box_bg(
                &c,
                &a,
                crate::exec::In::Inherit,
                Out::Fd(pw),
                if efd >= 0 {
                    ErrTo::Fd(efd)
                } else {
                    ErrTo::Null
                },
                None,
            );
            drop(ef);
            r.rc
        });
        let mut rd = std::io::BufReader::new(std::fs::File::from(pr));
        loop {
            let mut line = Vec::new();
            if rd.read_until(b'\n', &mut line).unwrap_or(0) == 0 || line.last() != Some(&b'\n') {
                break;
            }
            line.pop();
            line.retain(|&c| c != 0);
            if line == b"taken 1" {
                // The action, once the first frame is taken: beside the rest.
                act = spawn_act(ctx);
                continue;
            }
            let f = shell::read_fields(&line, 4);
            let (w, fno, ft, fl) = (&f[0], &f[1], &f[2], &f[3]);
            let digits = cat!(fno, ft, fl);
            if w != b"frame" || digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
                break;
            }
            let fpath = cat!(frame(&s.out, fno)?, ".png");
            let len = fl.iter().fold(0u64, |a, &c| {
                a.saturating_mul(10).saturating_add(u64::from(c - b'0'))
            });
            let mut data = Vec::new();
            let _ = (&mut rd).take(len).read_to_end(&mut data);
            let wrote = crate::shots::create_nofollow(&fpath)
                .and_then(|mut f| f.write_all(&data))
                .is_ok();
            // (`[ "$(stat -c %s -- "$f")" = "$fl" ]`: the words, so a length with a zero in front
            // is not the one written)
            if !wrote || data.len().to_string().as_bytes() != fl.as_slice() {
                let _ = std::fs::remove_file(shell::path(&fpath));
                break;
            }
            ts.push(ft.clone());
            files.push(fpath);
            // (a box started before the tool said `taken`)
            if fno == b"1" && act.is_none() {
                act = spawn_act(ctx);
            }
        }
        drop(rd);
        let rc = tool.join().unwrap_or(1);
        if files.len() as i64 != nf {
            let errs = std::fs::read(shell::path(&err)).unwrap_or_default();
            let mut said = Vec::new();
            let re = shell::Re::new("^omabox-burst: (frame [0-9]*: )?");
            for l in errs.split_inclusive(|&c| c == b'\n') {
                let (body, nl) = match l.strip_suffix(b"\n") {
                    Some(b) => (b, true),
                    None => (l, false),
                };
                let cut = re
                    .as_ref()
                    .and_then(|r| r.captures(body, false))
                    .and_then(|m| m[0])
                    .map_or(0, |(_, e)| e);
                said.extend(&body[cut..]);
                if nl {
                    said.push(b' ');
                }
            }
            let said = cat!(said, format!("(status {rc})"));
            return Err(fail(ctx, files.len() + 1, said, &mut act));
        }
    } else {
        say(cat!(
            "box '",
            ctx.name,
            "' has no ",
            BOX_BURST,
            " (started by an omabox without it): a grim a frame, four Hyprland events each (omabox down ",
            ctx.name,
            ", then up again, for one client a burst)"
        ));
        let mut g = vec![b"timeout".to_vec(), b"10".to_vec()];
        g.extend(s.grim.iter().cloned());
        g.push(b"-".to_vec());
        // A window off screen draws on its first capture (finding 81): primed once.
        if !s.win.is_empty() {
            let _ = on_box(ctx, &g, false, Out::Null, ErrTo::Null);
        }
        let t0 = crate::settle::mono_ms();
        for k in 1..=nf {
            let fpath = cat!(frame(&s.out, &n(k))?, ".png");
            let t = crate::settle::mono_ms() - t0;
            let ef = std::fs::File::create(shell::path(&err)).ok();
            let rc = match (crate::shots::create_nofollow(&fpath), ef.as_ref()) {
                (Ok(f), Some(e)) => {
                    on_box(ctx, &g, false, Out::Fd(f.into()), ErrTo::Fd(e.as_raw_fd())).rc
                }
                _ => 1,
            };
            drop(ef);
            if rc != 0 || !nonempty(&fpath) {
                let _ = std::fs::remove_file(shell::path(&fpath));
                let errs = std::fs::read(shell::path(&err)).unwrap_or_default();
                let said: Vec<u8> = errs
                    .iter()
                    .map(|&c| if c == b'\n' { b' ' } else { c })
                    .collect();
                return Err(fail(
                    ctx,
                    usize::try_from(k).unwrap_or(0),
                    strip_nl(&said),
                    &mut act,
                ));
            }
            ts.push(n(t));
            files.push(fpath);
            if k == 1 {
                act = spawn_act(ctx);
            }
            if every > 0 && k < nf {
                let next = t0 + k * every - crate::settle::mono_ms();
                if next > 0 {
                    crate::sig::sleep(Duration::from_millis(u64::try_from(next).unwrap_or(0)));
                }
            }
        }
    }
    let _ = std::fs::remove_file(shell::path(&err));
    let mut arc = 0;
    if let Some(mut a) = act.take() {
        arc = a.wait().map(|s| crate::exec::status(s).0).unwrap_or(1);
    }
    // A region off a whole pixel at a fractional scale (#423): each frame cut as one shot is.
    if let Some(c) = s.cut {
        for f in &files {
            if !crate::shots::png_crop(f, c.crop) {
                return Err(ctx.die(cat!(
                    "shot --burst: could not cut ",
                    f,
                    " to the region (ImageMagick)"
                )));
            }
        }
    }
    let screen = box_screen(ctx)?;
    let mode = split_at(&screen, b' ').1;
    let Some((iw, ih)) = files.first().and_then(|f| png_size(f)) else {
        return Err(ctx.die("shot --burst: frame 1 is not a PNG"));
    };
    let geo = cat!(s.lw, "x", s.lh, " ", n(iw), "x", n(ih));
    let rgeo = cat!(geo, crate::shotcmp::ident_field(&s.win));
    for f in &files {
        shot_record(ctx, f, &mode, &s.where_, &rgeo, b"")?;
    }
    // --diff's box in the coordinates a click takes for this capture (#167): the screen's, or with
    // --window the window's own; the image's pixels scaled back outwards, from where it starts.
    let org = if let Some(o) = s.where_.strip_prefix(b"screen ".as_slice()) {
        o.to_vec()
    } else {
        let o = shell::read_fields(&s.where_, 4)[2].clone();
        if o.is_empty() { b"0,0".to_vec() } else { o }
    };
    let (ox, oy) = (
        bi(&split_at(&org, b',').0)?,
        bi(&org[org.iter().position(|&c| c == b',').map_or(0, |i| i + 1)..])?,
    );
    let (lw, lh) = (bi(&s.lw)?, bi(&s.lh)?);
    let mut prev: Option<&Vec<u8>> = None;
    for (k, f) in files.iter().enumerate() {
        let mut line = cat!(f, " ", ms_s(&ts[k]));
        if bd {
            if let Some(p) = prev {
                match diff_box(p, f, &[]).flatten() {
                    Some([dx, dy, dw, dh]) => {
                        let x0 = dx * lw / iw;
                        let y0 = dy * lh / ih;
                        let x1 = ((dx + dw) * lw + iw - 1) / iw;
                        let y1 = ((dy + dh) * lh + ih - 1) / ih;
                        line.extend(
                            format!(" changed {},{} {}x{}", ox + x0, oy + y0, x1 - x0, y1 - y0)
                                .into_bytes(),
                        );
                    }
                    None => line.extend(b" same"),
                }
            }
        }
        prev = Some(f);
        out(cat!(line, "\n"))?;
    }
    if let Some(cols) = sheet {
        // Each frame's number and time under it, 5 a row at most, 320 px wide or more where few leave
        // room in a sheet read whole (#692); never wider than the frame (--fit's).
        let cols = cols
            .unwrap_or(crate::cmd::sheet::cols_for(files.len(), 5))
            .min(files.len());
        let w = crate::cmd::sheet::width(
            &vec![(iw, ih); files.len()],
            cols,
            3,
            crate::cmd::sheet::Wide::Read(320),
        )
        .unwrap_or(320);
        let mut c = crate::sig::command("magick");
        c.arg("montage");
        let font = crate::grid::font("sans");
        if !font.is_empty() {
            c.arg("-font").arg(std::ffi::OsStr::from_bytes(&font));
        }
        for (k, f) in files.iter().enumerate() {
            c.arg("-label")
                .arg(format!("{}: {}", k + 1, ms_s(&ts[k])))
                .arg(std::ffi::OsStr::from_bytes(&crate::shots::png_arg(f)));
        }
        c.arg("-tile")
            .arg(format!("{cols}x"))
            .args([
                "-geometry",
                &format!("{w}x>+3+3"),
                "-pointsize",
                "16",
                "-background",
                "white",
            ])
            .args(["-alpha", "off", "-depth", "8"])
            .arg(std::ffi::OsStr::from_bytes(&cat!(
                "png:",
                s.out,
                "/sheet.png"
            )))
            .stdout(std::process::Stdio::null());
        match crate::sig::run_stderr(c) {
            Ok((0, _)) => {}
            Ok((_, err)) => {
                let why = crate::grid::last_line(&err);
                return Err(ctx.die(cat!(
                    "shot --burst: the contact sheet failed (magick montage",
                    if why.is_empty() {
                        b"".as_slice()
                    } else {
                        b": "
                    },
                    why,
                    ")"
                )));
            }
            Err(_) => {
                return Err(ctx.die("shot --burst: the contact sheet failed (magick montage)"));
            }
        }
        out(cat!(s.out, "/sheet.png\n"))?;
    }
    let last = &ts[ts.len() - 1];
    let apart = n(bi(last)? / (nf - 1));
    say(cat!(
        n(nf),
        " frames of ",
        s.lw,
        "x",
        s.lh,
        " (",
        s.where_,
        ") over ",
        ms_s(last),
        ", ",
        ms_s(&apart),
        " apart, in ",
        s.out,
        "; click with --in a frame"
    ));
    if let Some(m) = behind(every, bi(last)?, nf) {
        say(m);
    }
    // Frames identical to the one before (#191): the same pixels give the same PNG (grim -l 1).
    let mut same = 0;
    let mut pd: Option<Vec<u8>> = None;
    for f in &files {
        let d = std::fs::read(shell::path(f)).ok();
        if d.is_some() && pd.is_some() && d == pd {
            same += 1;
        }
        pd = d;
    }
    if same > 0 {
        if !one && every < 100 {
            say(format!(
                "{same} of {} frames identical to the one before: nothing new drawn between them, or the grabs held the box up (each is four Hyprland screencast events; a shell or widget that works on each stalls its timers and animations): --every 100ms or slower to tell",
                nf - 1
            ));
        } else {
            say(format!(
                "{same} of {} frames identical to the one before: nothing new drawn between them",
                nf - 1
            ));
        }
    }
    if !act_args.is_empty() && arc != 0 {
        let words: Vec<&[u8]> = act_args.iter().map(Vec::as_slice).collect();
        say(cat!(
            "the action (",
            words.join(&b' '),
            ") failed: exit ",
            n(i64::from(arc))
        ));
        return Err(Exit(1));
    }
    Ok(())
}

/// What to say of a burst that fell well short of --every's pace (#710): NF frames asked EVERY ms
/// apart, the last taken at LAST ms. None: on its pace, near it, or back to back (0).
fn behind(every: i64, last: i64, nf: i64) -> Option<String> {
    let got = last / (nf - 1).max(1);
    (every > 0 && got * 2 > every * 3 && got > every + 5).then(|| {
        format!(
            "shot --burst: asked for a frame every {every} ms, got one every {got}: a smaller -g or fewer frames would be nearer it"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::behind;

    #[test]
    fn a_pace_missed_is_said() {
        assert_eq!(behind(0, 5000, 10), None, "back to back: none asked for");
        assert_eq!(behind(100, 900, 10), None);
        assert_eq!(behind(100, 1300, 10), None, "near it");
        assert_eq!(behind(5, 90, 10), None, "a few ms");
        let m = behind(30, 1690, 14).unwrap();
        assert!(m.contains("every 30 ms, got one every 130:"), "{m}");
    }
}
