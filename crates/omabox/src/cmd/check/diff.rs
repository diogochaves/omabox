//! `check diff`: two shots, and the reports' people's copies.

use super::*;

/// REPORT.png's people's copy at N (#402): REPORT@Nx.png beside it.
pub(super) fn scaled_path(png: &[u8], n: u32) -> Vec<u8> {
    let stem = png.strip_suffix(b".png").unwrap_or(png);
    cat!(stem, "@", n.to_string(), "x.png")
}

// --- check diff ---

pub(super) fn check_diff(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let (mut files, mut masks) = (Vec::<Vec<u8>>::new(), Vec::<Vec<u8>>::new());
    let (mut speck, mut outp, mut report, mut json) = (CHECK_SPECK, Vec::new(), Vec::new(), false);
    let mut scale = 0u32;
    let mut i = 0;
    while i < args.len() {
        let x = &args[i];
        let v = args.get(i + 1);
        match x.as_slice() {
            b"--json" => json = true,
            b"--ignore" => {
                optarg(ctx, x, v)?;
                let g = geom_parse(&args[i + 1]).ok_or_else(|| {
                    ctx.die(cat!(
                        "check diff: --ignore is \"X,Y WxH\", got ",
                        args[i + 1]
                    ))
                })?;
                masks.push(g.join(&b' '));
                i += 1;
            }
            b"--speck" => {
                optarg(ctx, x, v)?;
                let s = &args[i + 1];
                if !shell::re_match("^[0-9]{1,6}$", s) {
                    return Err(ctx.die(cat!("check diff: --speck is a number of pixels, got ", s)));
                }
                speck = shell::dec(s).unwrap_or(0);
                i += 1;
            }
            b"-o" | b"--output" => {
                optarg(ctx, x, v)?;
                outp = args[i + 1].clone();
                i += 1;
            }
            b"--report" => {
                optarg(ctx, x, v)?;
                report = args[i + 1].clone();
                i += 1;
            }
            b"--report-scale" => {
                optarg(ctx, x, v)?;
                scale = report_scale(ctx, "check diff", &args[i + 1])?;
                i += 1;
            }
            b"-h" | b"--help" => return crate::args::usage("check"),
            y if y.starts_with(b"-") => return Err(unknown_opt(ctx, "check diff", x)),
            _ => files.push(x.clone()),
        }
        i += 1;
    }
    if files.len() != 2 {
        return Err(ctx.die("check diff: two shots, A.png B.png"));
    }
    if scale > 0 && report.is_empty() {
        return Err(ctx.die(
            "check diff: --report-scale goes with --report R.png (it writes R@Nx.png beside it)",
        ));
    }
    ctx.parsed();
    need_magick(ctx)?;
    for f in &files {
        if !shell::path(f).is_file() {
            return Err(ctx.die(cat!("check diff: no such file: ", f)));
        }
        if !report.is_empty() && f.iter().any(|&c| c == b'\t' || c == b'\n') {
            return Err(
                ctx.die("check diff: --report takes no file whose name has a tab or a newline")
            );
        }
    }
    let sa = identify("%wx%h", &files[0])
        .ok_or_else(|| ctx.die(cat!("check diff: not an image: ", files[0])))?;
    let sb = identify("%wx%h", &files[1])
        .ok_or_else(|| ctx.die(cat!("check diff: not an image: ", files[1])))?;
    // The report's plan: check run's, one pair (the shots' names its label).
    let mut plan = Vec::new();
    if !report.is_empty() {
        let tmpd = shell::env("TMPDIR")
            .filter(|t| !t.is_empty())
            .unwrap_or(b"/tmp".to_vec());
        let (_, p) = shell::mktemp_in(&cat!(tmpd, "/omabox-check-XXXXXX"))
            .map_err(|_| ctx.die("check diff: no temporary file for the report"))?;
        plan = p;
        let mut pid = shell::basename(&files[1]);
        if pid.ends_with(b".png") {
            pid.truncate(pid.len() - 4);
        }
        put(
            &plan,
            &cat!(
                "title\tcheck diff: ",
                shell::basename(&files[0]),
                ", then ",
                shell::basename(&files[1]),
                "; red: pixels that changed\npoint\t",
                pid,
                "\t",
                files[0],
                "\t",
                files[1],
                "\t\t\t\n"
            ),
        )?;
    }
    // A refusal past here takes the plan with it (finding 431: bash's left it in $TMPDIR).
    let plan_g = PlanGuard(plan.clone());
    // (With --json the text lines are not said: the object at the end says it all.)
    let said = |v: &[u8]| -> Res<()> { if json { Ok(()) } else { out(v) } };
    let diff_json = |res: &str,
                     size: &[u8],
                     regs: &[u8],
                     sp: &[u8],
                     marked: &[u8],
                     (rep, rs): (&[u8], &[u8])| {
        if json {
            let o = chk_json(
                &[
                    ("res", res.as_bytes()),
                    ("size", size),
                    ("regs", regs),
                    ("sp", sp),
                    ("marked", marked),
                    ("rep", rep),
                    ("rs", rs),
                ],
                CHK_DIFF_JQ,
            );
            let _ = out(&o);
        }
    };
    if sa != sb {
        said(&cat!("size ", sa, " -> ", sb, "\n"))?;
        let (mut rep, mut rs) = (Vec::new(), Vec::new());
        if !plan.is_empty() {
            append(&plan, &cat!("size\t", sa, " -> ", sb, "\n"));
            let (ok, s) = diff_report(&plan, &report, scale, &said);
            if ok {
                rep = report.clone();
            }
            rs = s;
        }
        plan_g.forget();
        diff_json("changed", &cat!(sa, " -> ", sb), b"", b"", b"", (&rep, &rs));
        return Err(Exit(1));
    }
    let res = check_regions(&files[0], &files[1], speck.to_string().as_bytes(), &masks)
        .ok_or_else(|| ctx.die("check diff: could not compare them (magick)"))?;
    let (regions, spl) = split_specks(&res);
    let sp = pct_sp(&spl).to_vec();
    if regions.is_empty() {
        if !plan.is_empty() {
            rm(&plan);
        }
        plan_g.forget();
        said(&cat!(
            "same (specks: ",
            pct_sp(&sp),
            ", ",
            hash_sp(&sp),
            " px)\n"
        ))?;
        diff_json("same", b"", b"", &spl, b"", (b"", b""));
        return Ok(());
    }
    for r in lines(&regions) {
        said(&cat!(pct_sp(r), " (", hash2_sp(r), " px)\n"))?;
        if !plan.is_empty() {
            if let Some(m) = mask_of(r) {
                append(&plan, &cat!("region\t", tabs(&m), "\n"));
            }
        }
    }
    said(&cat!("specks: ", pct_sp(&sp), ", ", hash_sp(&sp), " px\n"))?;
    if !outp.is_empty() {
        let rs: Vec<Vec<u8>> = lines(&regions).iter().map(|l| l.to_vec()).collect();
        if !check_mark(&files[1], &outp, &rs) {
            return Err(ctx.die(cat!("check diff: could not draw ", outp, " (magick)")));
        }
    }
    let (mut rep, mut rs) = (Vec::new(), Vec::new());
    if !plan.is_empty() {
        let (ok, s) = diff_report(&plan, &report, scale, &said);
        if ok {
            rep = report.clone();
        }
        rs = s;
    }
    plan_g.forget();
    diff_json("changed", b"", &regions, &spl, &outp, (&rep, &rs));
    Err(Exit(1))
}

/// check diff's plan in $TMPDIR, removed when a refusal ends the command first (finding 431).
struct PlanGuard(Vec<u8>);

impl PlanGuard {
    fn forget(self) {
        std::mem::forget(self);
    }
}

impl Drop for PlanGuard {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            rm(&self.0);
        }
    }
}

/// check_diff_report PLAN REPORT: the report of a plan (and at --report-scale N its people's copy,
/// REPORT@Nx.png: #402), then the plan gone; a failure said (the answer stands). Whether the report
/// was drawn, and the copy's path ("" for none).
fn diff_report(
    plan: &[u8],
    report: &[u8],
    scale: u32,
    said: &dyn Fn(&[u8]) -> Res<()>,
) -> (bool, Vec<u8>) {
    let ok = match check_report(plan, report, "sheet") {
        Some(left) => {
            let more = if left.is_empty() {
                Vec::new()
            } else {
                cat!(" (not in it, no room: ", left, ")")
            };
            let _ = said(&cat!("report: ", report, more, "\n"));
            true
        }
        None => {
            say(cat!(
                "check diff: the report could not be drawn (magick, to ",
                report,
                ")"
            ));
            false
        }
    };
    let scaled = people_copy(plan, report, "sheet", scale, "report", "check diff", said);
    rm(plan);
    (ok, scaled)
}

/// The people's copy of a report or overview at --report-scale N (#402), drawn and said ("LEAD at
/// Nx: PATH ..."), or why not on stderr (WHO's words); its path, "" for none (N under 2 too).
pub(super) fn people_copy(
    plan: &[u8],
    png: &[u8],
    kind: &str,
    n: u32,
    lead: &str,
    who: &str,
    said: &dyn Fn(&[u8]) -> Res<()>,
) -> Vec<u8> {
    if n < 2 {
        return Vec::new();
    }
    match scaled_report(plan, png, kind, n) {
        Some((p, pages)) => {
            // (an overview's pages after the first, a line each)
            let more = if kind == "overview" && !pages.is_empty() {
                let pl = lines(&pages);
                let joined: Vec<u8> = pl.iter().flat_map(|l| cat!(" ", l)).collect();
                cat!(" and ", pl.len().to_string(), " more pages:", joined)
            } else {
                Vec::new()
            };
            let _ = said(&cat!(
                lead,
                " at ",
                n.to_string(),
                "x: ",
                p,
                more,
                " (for people: the same, ",
                n.to_string(),
                " times its size; agents read the 1x one)\n"
            ));
            p
        }
        None => {
            say(cat!(
                who,
                ": the ",
                lead,
                " at ",
                n.to_string(),
                "x could not be drawn (magick, to ",
                scaled_path(png, n),
                ")"
            ));
            Vec::new()
        }
    }
}

/// --report-scale's value: 2 to 4 (#402).
pub(super) fn report_scale(ctx: &Ctx, who: &str, v: &[u8]) -> Res<u32> {
    if !shell::re_match("^[2-4]$", v) {
        return Err(ctx.die(cat!(
            who,
            ": --report-scale is 2 to 4 (report.png itself is 1, sized for an agent), got ",
            v
        )));
    }
    Ok(u32::try_from(shell::dec(v).unwrap_or(2)).unwrap_or(2))
}
