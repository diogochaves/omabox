//! A run against its baseline: each checkpoint compared (check_one), the run's verdict.

use super::*;

/// check_ids DIR: the IDs a run took, in the order taken (the .point files' times).
pub(super) fn check_ids(dir: &[u8]) -> Vec<Vec<u8>> {
    check_ids_in(dir)
}

fn check_ids_in(dir: &[u8]) -> Vec<Vec<u8>> {
    if !shell::path(dir).is_dir() {
        return Vec::new();
    }
    let mut c = crate::sig::command("find");
    c.arg(OsStr::from_bytes(dir))
        .args(["-maxdepth", "1", "-name", "*.point", "-printf", "%T@ %f\n"])
        .stdin(Stdio::inherit())
        .stderr(Stdio::null());
    let find = crate::sig::run_output(c)
        .map(|(_, o)| o)
        .unwrap_or_default();
    let sorted = jq::tool("sort", &["-n"], Some(&find), jq::Err::Inherit).out;
    let sed = jq::tool(
        "sed",
        &[r"s/^[^ ]* //; s/\.point$//"],
        Some(&sorted),
        jq::Err::Inherit,
    );
    // (`for id in $(check_ids ...)`: split at blanks)
    shell::words(&sed.out)
}

/// What check_one sets: CHK_REGIONS, CHK_SPECKS, CHK_SIZE, CHK_TREE, CHK_TMASKS.
#[derive(Default, Clone)]
pub(super) struct Chk {
    pub(super) regions: Vec<u8>,
    pub(super) specks: Vec<u8>,
    pub(super) size: Vec<u8>,
    pub(super) tree: Vec<u8>,
    pub(super) tmasks: Vec<Vec<u8>>,
}

/// check_tree_masks POINT WxH: the tree diff's view of a checkpoint's --ignore regions.
pub(super) fn tree_masks(point: &[u8], wh: &[u8]) -> Vec<Vec<u8>> {
    let Some(caps) = shell::Re::new("^([0-9]+)x([0-9]+)$").and_then(|re| re.captures(wh, false))
    else {
        return Vec::new();
    };
    let g = |i: usize| {
        caps.get(i)
            .copied()
            .flatten()
            .map(|(a, b)| wh[a..b].to_vec())
            .unwrap_or_default()
    };
    if !has_line_starting(point, b"ignore ") {
        return Vec::new();
    }
    let mut m = vec![b"--shot".to_vec(), g(1), g(2)];
    for l in file_lines(point) {
        let f = shell::read_fields(&l, 5);
        if f[0] == b"ignore" {
            m.push(b"--mask".to_vec());
            m.extend(f[1..].iter().cloned());
        }
    }
    m
}

/// check_one BASE NEW ID SPECK [UNSTABLE]: one checkpoint of NEW against BASE, its --ignore regions
/// and what UNSTABLE lists left out. None when magick fails.
pub(super) fn check_one(
    base: &[u8],
    new: &[u8],
    id: &[u8],
    speck: i64,
    unstable: &[u8],
) -> Option<Chk> {
    let mut c = Chk {
        specks: b"0 0 0".to_vec(),
        ..Chk::default()
    };
    let mut masks: Vec<Vec<u8>> = word_rest(&cat!(new, "/", id, ".point"))
        .into_iter()
        .filter(|(l, _)| l == b"ignore")
        .map(|(_, m)| m)
        .collect();
    let has_unst = !unstable.is_empty() && shell::path(unstable).is_file();
    if has_unst {
        for l in file_lines(unstable) {
            if l.starts_with(b"tree ") {
                continue;
            }
            if let Some(m) = mask_of(&l) {
                masks.push(m);
            }
        }
    }
    let (bp, np) = (cat!(base, "/", id, ".png"), cat!(new, "/", id, ".png"));
    let sa = identify("%wx%h", &bp)?;
    let sb = identify("%wx%h", &np)?;
    if sa != sb {
        c.size = cat!(sa, " -> ", sb);
    } else {
        let res = check_regions(&bp, &np, speck.to_string().as_bytes(), &masks)?;
        (c.regions, c.specks) = split_specks(&res);
    }
    let (bt, nt) = (
        cat!(base, "/", id, ".tree.json"),
        cat!(new, "/", id, ".tree.json"),
    );
    if shell::path(&bt).is_file() && shell::path(&nt).is_file() {
        let mut ign = Vec::new();
        if has_unst {
            ign = cat!(new, "/", id, ".tree-ignore");
            tree_lines_to(unstable, &ign);
        }
        c.tmasks = tree_masks(&cat!(new, "/", id, ".point"), &sb);
        let mut a = w(&[b"tree".as_slice(), &bt, &nt, &ign]);
        a.extend(c.tmasks.iter().cloned());
        // (`CHK_TREE=$(python3 ... tree ...)`)
        let r = py(&a, None, false);
        c.tree = r.text();
        if !ign.is_empty() {
            rm(&ign);
        }
    }
    Some(c)
}

/// check_change_key BASE NEW ID BASE_TREE NEW_TREE [HOLE...]: what a changed checkpoint's change
/// is, to tell one seen before (#257).
fn change_key(
    c: &Chk,
    base: &[u8],
    new: &[u8],
    id: &[u8],
    bt: &[u8],
    nt: &[u8],
    holes: &[Vec<u8>],
) -> Vec<u8> {
    change_key_in(c, base, new, id, bt, nt, holes)
}

fn change_key_in(
    c: &Chk,
    base: &[u8],
    new: &[u8],
    id: &[u8],
    bt: &[u8],
    nt: &[u8],
    holes: &[Vec<u8>],
) -> Vec<u8> {
    let mut k = cat!("size ", c.size, "\ntree ", c.tree, "\n");
    if !c.size.is_empty() {
    } else if !c.tree.is_empty() && !bt.is_empty() && !c.regions.is_empty() {
        let mut ra: Vec<Vec<u8>> = Vec::new();
        for r in lines(&c.regions) {
            if let Some(m) = mask_of(r) {
                ra.push(b"--region".to_vec());
                ra.extend(shell::words(&m));
            }
        }
        let mut ign = Vec::new();
        let unst = cat!(base, "/", id, ".unstable");
        if shell::path(&unst).is_file() {
            ign = cat!(new, "/", id, ".key-ignore");
            tree_lines_to(&unst, &ign);
        }
        let np = cat!(new, "/", id, ".png");
        let mut tm = tree_masks(
            &cat!(new, "/", id, ".point"),
            &identify("%wx%h", &np).unwrap_or_default(),
        );
        if tm.is_empty() {
            tm = vec![b"--shot".to_vec()];
            tm.extend(shell::words(&identify("%w %h", &np).unwrap_or_default()));
        }
        let mut a = w(&[b"unexplained".as_slice(), bt, nt, &ign]);
        a.extend(tm);
        a.extend(ra);
        let r = py(&a, None, true);
        for l in r.out.split_inclusive(|&ch| ch == b'\n') {
            k.extend_from_slice(b"region ");
            k.extend_from_slice(l);
        }
        if !ign.is_empty() {
            rm(&ign);
        }
    } else if !c.regions.is_empty() {
        for l in cut12(&c.regions) {
            k.extend_from_slice(&cat!("region ", l, "\n"));
        }
    }
    for r in holes {
        k.extend_from_slice(&cat!("hole ", pct_sp(r), "\n"));
    }
    strip_nl(&k)
}

/// check_speck_text SPECK LARGEST GIVEN: what a checkpoint's speck is, said at --approve.
pub(super) fn speck_text(ps: i64, big: i64, given: bool) -> String {
    if given {
        format!("specks under {ps} px left out (--speck)")
    } else if big == 0 {
        format!("specks under {ps} px left out: the runs agreed to the pixel")
    } else {
        format!("specks under {ps} px left out: the runs' largest stray part was {big} px")
    }
}

/// `s` unless N is 1.
pub(super) fn s_unless1(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// The IDs of a baseline's checkpoints (its .point files), sorted.
pub(super) fn base_ids(base: &[u8]) -> Vec<Vec<u8>> {
    shell::glob_ext(base, b".point")
        .iter()
        .map(|r| {
            let id = shell::basename(r);
            id.strip_suffix(b".point").unwrap_or(&id).to_vec()
        })
        .collect()
}

/// A checkpoint's speck: SPECK when given, else its baseline .point's (32 for one from before).
fn point_speck(base: &[u8], id: &[u8], speck: Option<i64>) -> i64 {
    if let Some(s) = speck {
        return s;
    }
    file_lines(&cat!(base, "/", id, ".point"))
        .iter()
        .filter_map(|l| l.strip_prefix(b"speck "))
        .find(|d| shell::re_match("^[0-9]{1,6}$", d))
        .and_then(shell::dec)
        .unwrap_or(CHECK_SPECK)
}

/// check_compare OUT BASE SPECK: a run against the baseline: same, changed (regions, tree), new,
/// missing; Err(1) unless all same. With --only, the baseline's checkpoints it does not name are
/// skipped (counted, not missing: #376).
pub(super) fn check_compare(
    ctx: &Ctx,
    outd: &[u8],
    base: &[u8],
    speck: Option<i64>,
    jsonl: Option<&[u8]>,
    opts: &Opts,
) -> Res<RunSum> {
    let (same, sum) = compare(ctx, outd, base, speck, jsonl, opts)?;
    if same { Ok(sum) } else { Err(Exit(1)) }
}

/// check_compare's run: whether all were the same, and its summary either way.
pub(super) fn compare(
    ctx: &Ctx,
    outd: &[u8],
    base: &[u8],
    speck: Option<i64>,
    jsonl: Option<&[u8]>,
    opts: &Opts,
) -> Res<(bool, RunSum)> {
    let run1 = cat!(outd, "/run1");
    let plan = cat!(outd, "/report.plan");
    let body = cat!(plan, ".body");
    put(&body, b"")?;
    let (mut fail, mut same, mut n, mut changed, mut nholed, mut new, mut missing, mut alike) = (
        false, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize,
    );
    let mut setup = Vec::new();
    let mut firsts: HashMap<Vec<u8>, Vec<u8>> = HashMap::new();
    let (mut skipped, mut nproof) = (0usize, 0usize);
    for id in check_ids(&run1) {
        if !wanted(&opts.only, &id) {
            continue;
        }
        n += 1;
        let np = cat!(run1, "/", id, ".point");
        let has_base = shell::path(&cat!(base, "/", id, ".png")).is_file();
        // A proof that failed is the result (#266), whatever the pixels: they are said after it.
        let pf = failed_proofs(&np);
        if !pf.is_empty() {
            fail = true;
            nproof += 1;
            out(cat!("proof    ", id, ": proof failed: ", pf[0], "\n"))?;
            for p in &pf[1..] {
                out(cat!("  proof failed: ", p, "\n"))?;
            }
            say_expect(&np)?;
            let ps = point_speck(base, &id, speck);
            let c = has_base
                .then(|| check_one(base, &run1, &id, ps, &cat!(base, "/", id, ".unstable")))
                .flatten();
            let how: Vec<u8> = match &c {
                _ if !has_base => b"no baseline yet".to_vec(),
                None => b"not compared (magick)".to_vec(),
                Some(c) if !c.size.is_empty() => cat!("size ", c.size, " from the baseline"),
                Some(c) if c.regions.is_empty() && c.tree.is_empty() => {
                    b"the same as the baseline's: the baseline shows it too".to_vec()
                }
                Some(c) => {
                    let nr = lines(&c.regions).len();
                    if nr == 0 {
                        b"its tree changed from the baseline's".to_vec()
                    } else {
                        cat!(
                            nr.to_string(),
                            " region",
                            s_unless1(nr),
                            " changed from the baseline"
                        )
                    }
                }
            };
            out(cat!("  shot: ", run1, "/", id, ".png (", how, ")\n"))?;
            let c = c.unwrap_or_default();
            let mut p = Point::new(&id, "proof", &c, &np);
            p.still = Some(chk_still(&np));
            p.write(jsonl);
            continue;
        }
        if !has_base {
            out(cat!(
                "new      ",
                id,
                ": no baseline (omabox check run --approve adds it)\n"
            ))?;
            say_expect(&np)?;
            fail = true;
            new += 1;
            Point::new(&id, "new", &Chk::default(), &np).write(jsonl);
            continue;
        }
        let ps = point_speck(base, &id, speck);
        let c = check_one(base, &run1, &id, ps, &cat!(base, "/", id, ".unstable"))
            .ok_or_else(|| ctx.die(cat!("check: could not compare ", id, " (magick)")))?;
        // Holes the baseline does not have fail it even where the shots match.
        let holes = check_new_holes(&cat!(base, "/", id, ".point"), &np);
        let old = count_starting(&np, b"hole ") as i64 - holes.len() as i64;
        let what = hole_what(&np);
        let spa = shell::words(&c.specks);
        let mut sp = Vec::new();
        let s0 = spa.first().cloned().unwrap_or(b"0".to_vec());
        if s0 != b"0" {
            sp = cat!(
                s0,
                " speck",
                if s0 == b"1" { "" } else { "s" },
                " left out, the largest ",
                spa.get(2).cloned().unwrap_or(b"?".to_vec()),
                " px"
            );
        }
        let hole_text: Vec<u8> = holes.join(&b'\n');
        let okn = old.max(0);
        if c.size.is_empty() && c.regions.is_empty() && c.tree.is_empty() && holes.is_empty() {
            same += 1;
            let tail = if sp.is_empty() {
                Vec::new()
            } else {
                cat!(" (", sp, ")")
            };
            out(cat!("same     ", id, tail, "\n"))?;
            if old > 0 {
                out(cat!(
                    "  note: ",
                    old.to_string(),
                    " hole",
                    if old == 1 { "" } else { "s" },
                    " as in the baseline (",
                    what,
                    " there: approved)\n"
                ))?;
            }
            let mut p = Point::new(&id, "same", &c, &np);
            p.approved_holes = okn;
            p.still = Some(chk_still(&np));
            p.write(jsonl);
            continue;
        }
        fail = true;
        let anychange = !(c.size.is_empty() && c.regions.is_empty() && c.tree.is_empty());
        if anychange {
            changed += 1;
        } else {
            nholed += 1;
        }
        let (mut bt, mut nt) = (Vec::new(), Vec::new());
        let (btf, ntf) = (
            cat!(base, "/", id, ".tree.json"),
            cat!(run1, "/", id, ".tree.json"),
        );
        if shell::path(&btf).is_file() && shell::path(&ntf).is_file() {
            bt = btf;
            nt = ntf;
        }
        let regs: Vec<Vec<u8>> = if c.regions.is_empty() {
            Vec::new()
        } else {
            lines(&c.regions).iter().map(|l| l.to_vec()).collect()
        };
        let key = change_key(&c, base, &run1, &id, &bt, &nt, &holes);
        let png1 = cat!(run1, "/", id, ".png");
        let diffp = cat!(outd, "/", id, ".diff.png");
        let res_word = if anychange { "changed" } else { "holes" };
        if let Some(first) = firsts.get(&key).cloned() {
            alike += 1;
            append(&body, &cat!("also\t", first, "\t", id, "\n"));
            let nr = regs.len();
            if !c.size.is_empty() {
                out(cat!(
                    "changed  ",
                    id,
                    ": as ",
                    first,
                    " (size ",
                    c.size,
                    ")\n"
                ))?;
            } else if !c.tree.is_empty() {
                out(cat!(
                    "changed  ",
                    id,
                    ": as ",
                    first,
                    " (its tree lines; ",
                    nr.to_string(),
                    " region",
                    s_unless1(nr),
                    ", all on what they name)\n"
                ))?;
            } else {
                out(cat!(
                    "changed  ",
                    id,
                    ": as ",
                    first,
                    " (its ",
                    nr.to_string(),
                    " region",
                    s_unless1(nr),
                    if holes.is_empty() { "" } else { " and holes" },
                    ")\n"
                ))?;
            }
            let mut all = regs.clone();
            all.extend(holes.iter().cloned());
            let mut mk = Vec::new();
            if c.size.is_empty() && !all.is_empty() && check_mark(&png1, &diffp, &all) {
                mk = diffp.clone();
            }
            if file_lines(&np).iter().any(|l| l == b"settled no") {
                out(cat!("  note: ", id, " was not still when taken\n"))?;
            }
            say_expect(&np)?;
            let mut p = Point::new(&id, res_word, &c, &np);
            p.as_ = path_of(&first);
            p.holes = regions_of(&hole_text);
            p.marked = path_of(&mk);
            p.approved_holes = okn;
            p.still = Some(chk_still(&np));
            p.write(jsonl);
            continue;
        }
        firsts.insert(key, id.clone());
        let unst = cat!(base, "/", id, ".unstable");
        let unst_col = if shell::path(&unst).is_file() {
            unst.clone()
        } else {
            Vec::new()
        };
        append(
            &body,
            &cat!(
                "point\t", id, "\t", base, "/", id, ".png\t", png1, "\t", bt, "\t", nt, "\t",
                unst_col, "\n"
            ),
        );
        append(&body, &plan_expect(&np));
        if !c.size.is_empty() {
            append(&body, &cat!("size\t", c.size, "\n"));
            out(cat!("changed  ", id, ": size ", c.size, "\n"))?;
        } else if c.regions.is_empty() && c.tree.is_empty() {
            out(cat!(
                "holes    ",
                id,
                ": ",
                what,
                " at ",
                holes.len().to_string(),
                " place",
                s_unless1(holes.len()),
                " the baseline does not have (marked: ",
                diffp,
                ")\n"
            ))?;
        } else {
            let marked = if regs.len() + holes.len() == 0 {
                Vec::new()
            } else {
                cat!(" (marked: ", diffp, ")")
            };
            out(cat!(
                "changed  ",
                id,
                ": ",
                regs.len().to_string(),
                " region",
                s_unless1(regs.len()),
                marked,
                "\n"
            ))?;
            for r in &regs {
                out(cat!("  at ", pct_sp(r), " (", hash2_sp(r), " px)\n"))?;
                if let Some(m) = mask_of(r) {
                    append(&body, &cat!("region\t", tabs(&m), "\n"));
                }
            }
        }
        for r in &holes {
            out(cat!(
                "  hole: ",
                what,
                " at ",
                pct_sp(r),
                " (",
                hash2_sp(r),
                " px)\n"
            ))?;
            if c.size.is_empty() {
                if let Some(m) = mask_of(r) {
                    append(&body, &cat!("region\t", tabs(&m), "\n"));
                }
            }
        }
        if old > 0 {
            out(cat!(
                "  note: ",
                old.to_string(),
                " hole",
                if old == 1 { "" } else { "s" },
                " as in the baseline (approved)\n"
            ))?;
        }
        let mut all = regs.clone();
        all.extend(holes.iter().cloned());
        let mut mk = Vec::new();
        if c.size.is_empty() && !all.is_empty() && check_mark(&png1, &diffp, &all) {
            mk = diffp.clone();
        }
        if !c.tree.is_empty() {
            for r in lines(&c.tree) {
                out(cat!("  tree: ", r, "\n"))?;
            }
        }
        if !sp.is_empty() {
            out(cat!("  ", sp, " (parts under ", ps.to_string(), " px)\n"))?;
        }
        if file_lines(&np).iter().any(|l| l == b"settled no") {
            out(cat!("  note: ", id, " was not still when taken\n"))?;
        }
        say_expect(&np)?;
        let mut p = Point::new(&id, res_word, &c, &np);
        p.holes = regions_of(&hole_text);
        p.marked = path_of(&mk);
        p.approved_holes = okn;
        p.still = Some(chk_still(&np));
        p.write(jsonl);
    }
    for id in base_ids(base) {
        if !wanted(&opts.only, &id) {
            skipped += 1;
            continue;
        }
        if !shell::path(&cat!(run1, "/", id, ".point")).is_file() {
            out(cat!(
                "missing  ",
                id,
                ": in the baseline, not taken this run\n"
            ))?;
            fail = true;
            missing += 1;
            let bp = cat!(base, "/", id, ".point");
            Point::new(&id, "missing", &Chk::default(), &bp).write(jsonl);
        }
    }
    let (mut rep, mut rscaled) = (Vec::new(), Vec::new());
    if changed + nholed > 0 {
        let mut p = format!(
            "title\tcheck: {} of {n} changed. Each pair: the baseline, then this run; red: pixels that changed, blue: only the tree\n",
            changed + nholed
        )
        .into_bytes();
        p.extend(std::fs::read(shell::path(&body)).unwrap_or_default());
        put(&plan, &p)?;
        let rp = cat!(outd, "/report.png");
        match check_report(&plan, &rp, "sheet") {
            Some(left) => {
                rep = rp.clone();
                out(cat!(
                    "report:  ",
                    rp,
                    " (every change beside its baseline in one image: look at it first)\n"
                ))?;
                if !left.is_empty() {
                    out(cat!(
                        "  not in it, no room: ",
                        left,
                        " (their changes are listed above)\n"
                    ))?;
                }
            }
            None => say(
                "check: the report could not be drawn (magick); each change is marked in its ID.diff.png",
            ),
        }
        rscaled = people_copy(&plan, &rp, "sheet", opts.scale, "report", "check", &|v| {
            out(v)
        });
    }
    rm(&plan);
    rm(&body);
    // A baseline from another omabox, Hyprland, Omarchy or GPU: differences may be that.
    let cj = cat!(base, "/check.json");
    if shell::path(&cj).is_file() {
        // (`e=$(jq -rn --slurpfile ...)`)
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
        let e = if r.ok() { r.text() } else { Vec::new() };
        if !e.is_empty() {
            out(cat!(
                "note: the baseline was made with another setup (",
                e,
                "): a difference may be that\n"
            ))?;
            setup = e;
        }
    }
    let mut e = String::new();
    if changed > 0 {
        e += &format!(", {changed} changed");
    }
    if alike > 0 {
        e += &format!(" ({alike} as another)");
    }
    if nholed > 0 {
        e += &format!(", {nholed} with new holes");
    }
    if new > 0 {
        e += &format!(", {new} new");
    }
    if missing > 0 {
        e += &format!(", {missing} missing");
    }
    if nproof > 0 {
        e += &format!(", {nproof} failed a proof");
    }
    if skipped > 0 {
        e += &format!(", {skipped} skipped (--only)");
    }
    out(cat!(
        "check: ",
        same.to_string(),
        " of ",
        (n + missing).to_string(),
        " same",
        e,
        "; shots in ",
        run1,
        "\n"
    ))?;
    let sum = RunSum {
        base: base.to_vec(),
        shots: run1,
        report: rep,
        setup,
        report_scaled: rscaled,
        only: opts.only.clone(),
        checkpoints: n + missing,
        same,
        changed,
        as_another: alike,
        holes: nholed,
        new,
        missing,
        skipped,
        proof_failed: nproof,
    };
    Ok((!fail, sum))
}
