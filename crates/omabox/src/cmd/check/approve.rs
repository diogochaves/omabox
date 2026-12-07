//! `check run --approve`: the runs made the baseline.

use super::*;

/// check_approve OUT BASE SPECK RUNS: the runs made the baseline. With --only (#376), the checkpoints
/// it names are replaced (or added), every other one kept as it was.
pub(super) fn check_approve(
    ctx: &Ctx,
    outd: &[u8],
    base: &[u8],
    speck: Option<i64>,
    runs: usize,
    opts: &Opts,
) -> Res<()> {
    let cs = speck.unwrap_or(CHECK_SPECK);
    let plan = cat!(outd, "/baseline.plan");
    let body = cat!(plan, ".body");
    let run = |k: usize| cat!(outd, "/run", k.to_string());
    mkdirs(ctx, base)?;
    put(&body, b"")?;
    let ids1 = check_ids(&run(1));
    for k in 2..=runs {
        for id in &ids1 {
            if !shell::path(&cat!(run(k), "/", id, ".point")).is_file() {
                return Err(ctx.die(cat!(
                    "check: run ",
                    k.to_string(),
                    " took no ",
                    id,
                    ": the scenario must take the same checkpoints each time"
                )));
            }
        }
        for id in check_ids(&run(k)) {
            if !shell::path(&cat!(run(1), "/", id, ".point")).is_file() {
                return Err(ctx.die(cat!(
                    "check: run 1 took no ",
                    id,
                    ": the scenario must take the same checkpoints each time"
                )));
            }
        }
    }
    // A run whose proof failed at a checkpoint is not its baseline (#266); one failed in every run
    // keeps the whole baseline as it was.
    let mut held: HashMap<Vec<u8>, Vec<bool>> = HashMap::new();
    let mut refused = Vec::new();
    for id in &ids1 {
        let h: Vec<bool> = (1..=runs)
            .map(|k| failed_proofs(&cat!(run(k), "/", id, ".point")).is_empty())
            .collect();
        if !h.iter().any(|&x| x) {
            let np = cat!(run(1), "/", id, ".point");
            let pf = failed_proofs(&np);
            out(cat!(
                "proof    ",
                id,
                ": proof failed in every run: ",
                pf.first().cloned().unwrap_or_default(),
                "\n"
            ))?;
            for p in pf.iter().skip(1) {
                out(cat!("  proof failed: ", p, "\n"))?;
            }
            say_expect(&np)?;
            out(cat!("  shot: ", run(1), "/", id, ".png\n"))?;
            refused.push(id.clone());
        }
        held.insert(id.clone(), h);
    }
    if !refused.is_empty() {
        out(cat!(
            "check: not approved: ",
            refused.len().to_string(),
            " checkpoint",
            s_unless1(refused.len()),
            " failed a proof in every run (",
            refused.join(&b' '),
            "), so no run of ",
            if refused.len() == 1 { "it" } else { "them" },
            " is kept as the baseline: ",
            base,
            " is as it was. Fix the screen (or the proof) and approve again; runs in ",
            outd,
            "\n"
        ))?;
        return Err(Exit(1));
    }
    // A checkpoint the scenario no longer takes leaves the baseline (only the files a check writes);
    // one --only does not name is kept as it was.
    let mut kept = 0usize;
    let mut wspeck: HashMap<Vec<u8>, i64> = HashMap::new();
    for id in base_ids(base) {
        if !wanted(&opts.only, &id) {
            kept += 1;
            // (its window's speck stands for the checkpoints of it approved now)
            let pl = file_lines(&cat!(base, "/", id, ".point"));
            let win = pl.first().and_then(|l| l.strip_prefix(b"of window "));
            let sp = pl
                .iter()
                .filter_map(|l| l.strip_prefix(b"speck "))
                .find(|d| shell::re_match("^[0-9]{1,6}$", d))
                .and_then(shell::dec);
            if let (Some(l), Some(sp), None) = (win, sp, speck) {
                let e = wspeck.entry(l.to_vec()).or_insert(0);
                *e = (*e).max(sp);
            }
            continue;
        }
        if shell::path(&cat!(run(1), "/", id, ".point")).is_file() {
            continue;
        }
        for ext in [".png", ".tree.json", ".point", ".unstable"] {
            rm(&cat!(base, "/", id, ext));
        }
        out(cat!(
            "dropped  ",
            id,
            " (the scenario no longer takes it)\n"
        ))?;
    }
    let mut n = 0usize;
    let mut unst = 0usize;
    let mut holed: Vec<Vec<u8>> = Vec::new();
    let mut hoff = Vec::new();
    let mut pspeck: HashMap<Vec<u8>, i64> = HashMap::new();
    let mut wof: HashMap<Vec<u8>, Vec<u8>> = HashMap::new();
    let cmp_fail = |id: &[u8]| ctx.die(cat!("check: could not compare ", id, "'s runs (magick)"));
    for id in check_ids(&run(1)) {
        n += 1;
        // Which runs match which: the baseline is the run with the most matches, of those whose
        // proofs held.
        let ok = held.get(&id).cloned().unwrap_or_default();
        let (mut best, mut most) = (1usize, -1i64);
        for k in 1..=runs {
            if !ok.get(k - 1).copied().unwrap_or(true) {
                continue;
            }
            let mut agree = 0i64;
            for j in 1..=runs {
                if j == k {
                    continue;
                }
                let c = check_one(&run(k), &run(j), &id, cs, b"").ok_or_else(|| cmp_fail(&id))?;
                if c.size.is_empty() && c.regions.is_empty() && c.tree.is_empty() {
                    agree += 1;
                }
            }
            if agree > most {
                best = k;
                most = agree;
            }
        }
        let uf = cat!(outd, "/", id, ".unstable");
        put(&uf, b"")?;
        let mut odd: Vec<usize> = Vec::new();
        for j in 1..=runs {
            if j == best {
                continue;
            }
            let c = check_one(&run(best), &run(j), &id, cs, b"").ok_or_else(|| cmp_fail(&id))?;
            if !c.size.is_empty() {
                return Err(ctx.die(cat!(
                    "check: ",
                    id,
                    " is ",
                    c.size,
                    " between runs ",
                    best.to_string(),
                    " and ",
                    j.to_string(),
                    ": a window that is not the same size each time cannot have a baseline"
                )));
            }
            if c.regions.is_empty() && c.tree.is_empty() {
                continue;
            }
            odd.push(j);
            let mut add = Vec::new();
            if !c.regions.is_empty() {
                for l in cut12(&c.regions) {
                    add.extend_from_slice(&cat!(l, "\n"));
                }
            }
            if !c.tree.is_empty() {
                let jp = cat!(run(j), "/", id, ".png");
                let tm = tree_masks(
                    &cat!(run(j), "/", id, ".point"),
                    &identify("%wx%h", &jp).unwrap_or_default(),
                );
                let mut a = w(&[
                    b"tree-keys".as_slice(),
                    &cat!(run(best), "/", id, ".tree.json"),
                    &cat!(run(j), "/", id, ".tree.json"),
                    b"",
                ]);
                a.extend(tm);
                let r = py(&a, None, false);
                for l in r.out.split_inclusive(|&ch| ch == b'\n') {
                    add.extend_from_slice(b"tree ");
                    add.extend_from_slice(l);
                }
            }
            append(&uf, &add);
        }
        if run_tool(
            "sort",
            &[b"-u".to_vec(), b"-o".to_vec(), uf.clone(), uf.clone()],
        ) != 0
        {
            return Err(failed(ctx, cat!("cannot sort ", uf)));
        }
        // The noise: what is left between the runs outside the unstable regions, all specks.
        let mut big = 0i64;
        for j in 1..=runs {
            if j == best {
                continue;
            }
            let c = check_one(&run(best), &run(j), &id, cs, &uf).ok_or_else(|| cmp_fail(&id))?;
            let last = ai(hash2_sp(&c.specks));
            if last > big {
                big = last;
            }
        }
        let ps = match speck {
            Some(s) => s,
            None => {
                let mut ps = 2 * big;
                if big == 0 {
                    ps = CHECK_SPECK_AGREED;
                } else if ps < CHECK_SPECK_MIN {
                    ps = CHECK_SPECK_MIN;
                }
                ps.min(CHECK_SPECK)
            }
        };
        let rb = run(best);
        for ext in [".png", ".point"] {
            copy(ctx, &cat!(rb, "/", id, ext), &cat!(base, "/", id, ext))?;
        }
        pspeck.insert(id.clone(), ps);
        let bpoint = cat!(base, "/", id, ".point");
        let first = file_lines(&bpoint).first().cloned().unwrap_or_default();
        if let Some(l) = first.strip_prefix(b"of window ") {
            let l = l.to_vec();
            wof.insert(id.clone(), l.clone());
            if wspeck.get(&l).copied().unwrap_or(0) < ps {
                wspeck.insert(l, ps);
            }
        }
        let rbt = cat!(rb, "/", id, ".tree.json");
        if shell::path(&rbt).is_file() {
            copy(ctx, &rbt, &cat!(base, "/", id, ".tree.json"))?;
        } else {
            rm(&cat!(base, "/", id, ".tree.json"));
        }
        let given = speck.is_some();
        let unst_data = std::fs::read(shell::path(&uf)).unwrap_or_default();
        // (its --ignore regions are left out too: counted with the unstable ones, #342)
        if !unst_data.is_empty() || has_line_starting(&bpoint, b"ignore ") {
            unst += 1;
        }
        if !unst_data.is_empty() {
            copy(ctx, &uf, &cat!(base, "/", shell::basename(&uf)))?;
            if odd.len() + 1 < runs {
                let odds: Vec<String> = odd.iter().map(ToString::to_string).collect();
                out(cat!(
                    "unstable ",
                    id,
                    ": run ",
                    odds.join(" "),
                    " of ",
                    runs.to_string(),
                    " differed from the others: an app that is not the same from one start to the next, or a time that changed between runs (left out from now on; that run: ",
                    outd,
                    "/run",
                    odd.first().map(ToString::to_string).unwrap_or_default(),
                    "/",
                    id,
                    ".png):\n"
                ))?;
            } else {
                out(cat!(
                    "unstable ",
                    id,
                    ": every run differed: data or a time the scenario does not pin (left out from now on):\n"
                ))?;
            }
            for l in file_lines(&uf) {
                out(cat!("  ", l, "\n"))?;
            }
            out(cat!("  ", speck_text(ps, big, given), "\n"))?;
        } else {
            rm(&cat!(base, "/", id, ".unstable"));
            out(cat!(
                "baseline ",
                id,
                " (",
                speck_text(ps, big, given),
                ")\n"
            ))?;
        }
        let rpoint = cat!(rb, "/", id, ".point");
        if file_lines(&rpoint).iter().any(|l| l == b"settled no") {
            out(cat!("  note: ", id, " was not still when taken\n"))?;
        }
        let bad: Vec<usize> = (1..=runs)
            .filter(|&k| !ok.get(k - 1).copied().unwrap_or(true))
            .collect();
        if let Some(&k) = bad.first() {
            let ks: Vec<String> = bad.iter().map(ToString::to_string).collect();
            out(cat!(
                "proof    ",
                id,
                ": proof failed in run ",
                ks.join(" "),
                " of ",
                runs.to_string(),
                ": ",
                failed_proofs(&cat!(run(k), "/", id, ".point"))
                    .first()
                    .cloned()
                    .unwrap_or_default(),
                "; run ",
                best.to_string(),
                ", where it held, kept (that run: ",
                run(k),
                "/",
                id,
                ".png)\n"
            ))?;
        }
        say_expect(&rpoint)?;
        // Holes go into the baseline as they are (a check fails only on new ones): said here.
        if has_line_starting(&rpoint, b"hole ") {
            holed.push(id.clone());
            let what = hole_what(&rpoint);
            for (l, r) in word_rest(&rpoint) {
                if l == b"hole" {
                    out(cat!(
                        "holes    ",
                        id,
                        ": ",
                        what,
                        " at ",
                        pct_sp(&r),
                        " (",
                        hash2_sp(&r),
                        " px)\n"
                    ))?;
                }
            }
        }
        if hoff.is_empty() {
            for l in file_lines(&rpoint) {
                if let Some(h) = l.strip_prefix(b"holes off: ") {
                    if !hoff.is_empty() {
                        hoff.push(b'\n');
                    }
                    hoff.extend_from_slice(h);
                }
            }
        }
        // The overview's card: the checkpoint as kept, what is left out of it, its holes.
        let what = file_lines(&bpoint)
            .first()
            .and_then(|l| l.strip_prefix(b"of ").map(<[u8]>::to_vec))
            .unwrap_or_default();
        let bun = cat!(base, "/", id, ".unstable");
        let l = if shell::path(&bun).is_file() {
            file_lines(&bun)
                .iter()
                .filter(|x| !x.starts_with(b"tree "))
                .count()
        } else {
            0
        };
        let r = count_starting(&bpoint, b"hole ");
        let lt = if l == 0 {
            String::new()
        } else {
            format!(", {l} unstable (amber)")
        };
        let rt = if r == 0 {
            String::new()
        } else {
            format!(", {r} hole{} (red)", if r == 1 { "" } else { "s" })
        };
        append(
            &body,
            &cat!(
                "point\t", id, "\t", base, "/", id, ".png\t", what, lt, rt, "\n"
            ),
        );
        append(&body, &plan_expect(&bpoint));
        if shell::path(&bun).is_file() {
            for x in file_lines(&bun) {
                if let Some(m) = mask_of(&x) {
                    append(&body, &cat!("unstable\t", tabs(&m), "\n"));
                }
            }
        }
        for (x, r) in word_rest(&bpoint) {
            if x != b"hole" {
                continue;
            }
            if let Some(m) = mask_of(&r) {
                append(&body, &cat!("hole\t", tabs(&m), "\n"));
            }
        }
    }
    // Each checkpoint's speck in its .point, a window's largest for each of its checkpoints.
    for id in check_ids(&run(1)) {
        let mut ps = pspeck.get(&id).copied().unwrap_or(0);
        if speck.is_none() {
            if let Some(l) = wof.get(&id) {
                let wsp = wspeck.get(l).copied().unwrap_or(0);
                if wsp > ps {
                    ps = wsp;
                    out(cat!(
                        "speck    ",
                        id,
                        ": under ",
                        ps.to_string(),
                        " px, as the other checkpoints of its window (the app's noise; its own runs differed by less)\n"
                    ))?;
                }
            }
        }
        append(
            &cat!(base, "/", id, ".point"),
            format!("speck {ps}\n").as_bytes(),
        );
    }
    // The setup the baseline was made with. A part approved with --only on another setup than the
    // rest's keeps the rest's (said): the next checks say it, which is true of the rest.
    let cj = cat!(base, "/check.json");
    let mut other_setup = Vec::new();
    if kept > 0 && shell::path(&cj).is_file() {
        let r = jq::tool(
            "jq",
            &Args::new(&["-rn"])
                .kv("--slurpfile", "a", &cj)
                .kv("--slurpfile", "b", &cat!(outd, "/env.json"))
                .arg(CHK_SETUP_JQ)
                .into_words(),
            None,
            jq::Err::Null,
        );
        if r.ok() {
            other_setup = r.text();
        }
    }
    if other_setup.is_empty() {
        copy(ctx, &cat!(outd, "/env.json"), &cj)?;
    }
    if opts.only.is_empty() {
        out(cat!(
            "check: baseline of ",
            n.to_string(),
            " checkpoints in ",
            base,
            " (",
            unst.to_string(),
            " with regions left out); runs in ",
            outd,
            "\n"
        ))?;
    } else {
        out(cat!(
            "check: ",
            n.to_string(),
            " checkpoint",
            s_unless1(n),
            " approved in ",
            base,
            " (--only ",
            opts.only.join(&b','),
            "; ",
            unst.to_string(),
            " with regions left out), ",
            kept.to_string(),
            " other",
            s_unless1(kept),
            " kept as ",
            if kept == 1 { "it was" } else { "they were" },
            "; runs in ",
            outd,
            "\n"
        ))?;
    }
    if !other_setup.is_empty() {
        out(cat!(
            "note: the baseline's other checkpoints were made with another setup (",
            other_setup,
            "): its check.json stays theirs; --approve without --only brings them all to this one\n"
        ))?;
    }
    // The baseline in one image (finding 363): a person or an agent looks before keeping it. With
    // --only, the checkpoints approved now.
    let mut p = if opts.only.is_empty() {
        cat!(
            "title\tthe baseline in ",
            base,
            ", each checkpoint as a check will compare it; amber: unstable, left out; red: holes\n"
        )
    } else {
        cat!(
            "title\tthe checkpoints approved in ",
            base,
            " (--only ",
            opts.only.join(&b','),
            "; the others kept), each as a check will compare it; amber: unstable, left out; red: holes\n"
        )
    };
    p.extend(std::fs::read(shell::path(&body)).unwrap_or_default());
    put(&plan, &p)?;
    let bpng = cat!(outd, "/baseline.png");
    match check_report(&plan, &bpng, "overview") {
        Some(pages) if pages.is_empty() => {
            out(cat!(
                "overview: ",
                bpng,
                " (the baseline's ",
                n.to_string(),
                " checkpoints in one image)\n"
            ))?;
            out(
                "check: look at it before you keep this baseline: what most runs showed is kept, a wrong screen too (an error, a page not loaded yet)\n",
            )?;
        }
        Some(pages) => {
            // Too many to read in one look (#256): pages, each one look.
            let pl = lines(&pages);
            let joined: Vec<u8> = pl.iter().flat_map(|l| cat!(l, " ")).collect();
            out(cat!(
                "overview: ",
                bpng,
                " and ",
                pl.len().to_string(),
                " more pages: ",
                joined,
                "(the baseline's ",
                n.to_string(),
                " checkpoints, one look a page)\n"
            ))?;
            out(
                "check: look at them before you keep this baseline: what most runs showed is kept, a wrong screen too (an error, a page not loaded yet)\n",
            )?;
        }
        None => say(cat!(
            "check: the baseline's image could not be drawn (magick): look at its shots in ",
            base,
            " before you keep it"
        )),
    }
    people_copy(
        &plan,
        &bpng,
        "overview",
        opts.scale,
        "overview",
        "check",
        &|v| out(v),
    );
    rm(&plan);
    rm(&body);
    if !hoff.is_empty() {
        out(cat!(
            "note: no holes looked for on the screen: ",
            hoff,
            "\n"
        ))?;
    }
    if !holed.is_empty() {
        out(cat!(
            "check: HOLES in ",
            holed.len().to_string(),
            " of ",
            n.to_string(),
            " checkpoints (",
            holed.join(&b' '),
            "): see-through inside a window, the bar or a popup (a transparent part, a gap, a surface that did not draw). Approved as they are, a check fails only on new ones: look at them (the shots in ",
            base,
            "), fix them and approve again, unless that is how it should look.\n"
        ))?;
    }
    Ok(())
}
