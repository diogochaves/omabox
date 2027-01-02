//! `check run`: a scenario in a box, its runs, and the scenario's own process.

use super::*;

// --- check run ---

/// check_env BOX: what the box of a run was (`ls --json` | jq), `{}` when that fails.
fn check_env(box_name: &[u8]) -> Vec<u8> {
    let mut c = crate::sig::omabox_cmd();
    c.args(["ls", "--json"])
        .stdin(Stdio::inherit())
        .stderr(Stdio::null());
    let (lrc, lout) = crate::sig::run_output(c).unwrap_or((127, Vec::new()));
    let ver = crate::cmd::version::version_text();
    let r = jq::tool(
        "jq",
        &Args::new(&["-c"])
            .kv("--arg", "n", box_name)
            .kv("--arg", "v", &ver)
            .arg(CHK_ENV_JQ)
            .into_words(),
        Some(&lout),
        jq::Err::Null,
    );
    let mut o = r.out.clone();
    if lrc != 0 || !r.ok() {
        o.extend_from_slice(b"{}\n");
    }
    o
}

/// `out=$(cd "$out" && pwd)`: OUT as cd -L makes it (logical, its . and .. taken out by name).
fn logical(dir: &[u8]) -> Vec<u8> {
    let full = if dir.starts_with(b"/") {
        dir.to_vec()
    } else {
        cat!(shell::pwd(), "/", dir)
    };
    let mut parts: Vec<&[u8]> = Vec::new();
    for c in full.split(|&c| c == b'/') {
        match c {
            b"" | b"." => {}
            b".." => {
                parts.pop();
            }
            c => parts.push(c),
        }
    }
    if parts.is_empty() {
        return b"/".to_vec();
    }
    let mut o = Vec::new();
    for p in parts {
        o.push(b'/');
        o.extend_from_slice(p);
    }
    // (a path whose .. went past a link: cd then takes the physical one)
    match (
        std::fs::metadata(shell::path(&o)),
        std::fs::metadata(shell::path(&full)),
    ) {
        (Ok(a), Ok(b))
            if std::os::unix::fs::MetadataExt::ino(&a)
                == std::os::unix::fs::MetadataExt::ino(&b)
                && std::os::unix::fs::MetadataExt::dev(&a)
                    == std::os::unix::fs::MetadataExt::dev(&b) =>
        {
            o
        }
        _ => std::fs::canonicalize(shell::path(&full))
            .map(|p| shell::bytes(&p).to_vec())
            .unwrap_or(o),
    }
}

/// Whether DIR has a file matching `*.png` (compgen -G "$base/*.png": hidden ones aside).
fn has_png(dir: &[u8]) -> bool {
    std::fs::read_dir(shell::path(dir)).is_ok_and(|rd| {
        rd.flatten().any(|e| {
            let n = e.file_name();
            let n = n.as_bytes();
            n.ends_with(b".png") && n.first() != Some(&b'.')
        })
    })
}

/// `$(grep . FILE | tail -n 1)`.
fn last_line(p: &[u8]) -> Vec<u8> {
    let d = std::fs::read(shell::path(p)).unwrap_or_default();
    let g = shell::grep_lines(&d);
    g.rsplit(|&c| c == b'\n')
        .next()
        .unwrap_or_default()
        .to_vec()
}

pub(super) fn check_run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let (mut approve, mut runs, mut base, mut outd, mut speck, mut json) = (
        false,
        Vec::new(),
        b"omabox-check".to_vec(),
        Vec::new(),
        Vec::new(),
        false,
    );
    let mut upopts: Vec<Vec<u8>> = Vec::new();
    let mut scen: Vec<Vec<u8>> = Vec::new();
    let mut opts = Opts::default();
    let mut i = 0;
    while i < args.len() {
        let x = &args[i];
        let v = args.get(i + 1);
        match x.as_slice() {
            b"--approve" => approve = true,
            b"--json" => json = true,
            b"--only" => {
                optarg(ctx, x, v)?;
                let Some(ps) = only_split(&args[i + 1]) else {
                    return Err(ctx.die(cat!(
                        "check run: --only takes checkpoint IDs or globs of them (letters, digits, . _ - and * ? [ ]), comma-separated, like main,settings-*; got ",
                        args[i + 1]
                    )));
                };
                opts.only.extend(ps);
                i += 1;
            }
            b"--report-scale" => {
                optarg(ctx, x, v)?;
                opts.scale = report_scale(ctx, "check run", &args[i + 1])?;
                i += 1;
            }
            b"--runs" => {
                optarg(ctx, x, v)?;
                if !shell::re_match("^[2-9]$", &args[i + 1]) {
                    return Err(ctx.die(cat!(
                        "check run: --runs is 2 to 9 (for --approve), got ",
                        args[i + 1]
                    )));
                }
                runs = args[i + 1].clone();
                i += 1;
            }
            b"--base" => {
                optarg(ctx, x, v)?;
                base = args[i + 1].clone();
                i += 1;
            }
            b"-o" | b"--output" => {
                optarg(ctx, x, v)?;
                outd = args[i + 1].clone();
                i += 1;
            }
            b"--speck" => {
                optarg(ctx, x, v)?;
                if !shell::re_match("^[0-9]{1,6}$", &args[i + 1]) {
                    return Err(ctx.die(cat!(
                        "check run: --speck is a number of pixels, got ",
                        args[i + 1]
                    )));
                }
                speck = shell::dec(&args[i + 1])
                    .unwrap_or(0)
                    .to_string()
                    .into_bytes();
                i += 1;
            }
            b"-h" | b"--help" => return crate::args::usage("check"),
            b"--" => {
                scen = args[i + 1..].to_vec();
                break;
            }
            b"-b" | b"--box" | b"--new" | b"--interactive" | b"-i" => {
                return Err(ctx.die(cat!(
                    "check run: the scenario gets a box of its own (no ",
                    x,
                    ")"
                )));
            }
            b"--clean" | b"--stock" => {}
            // A check's box is clean on either desktop (#247): a plain one's sentinel is its
            // background colour. --shell (a plain box's own) as up takes it: up refuses what does
            // not go together.
            b"--desktop" | b"--shell" => {
                optarg(ctx, x, v)?;
                // (#321: a desk box runs the user's own desktop, its shell and config as they are
                // that day; a check compares against a base, and needs a box that is the same each
                // run. Not until the desk has a clean form of its own.)
                if x == b"--desktop" && args[i + 1] == b"desk" {
                    return Err(ctx.die(
                        "check run: --desktop desk is not for a check: a desk box runs your own desktop as it is today, and a check needs one that is the same every run (--desktop plain or omarchy)",
                    ));
                }
                upopts.push(x.clone());
                upopts.push(args[i + 1].clone());
                i += 1;
            }
            b"--idle" => {
                optarg(ctx, x, v)?;
                match idle_duration(&args[i + 1], "--idle ") {
                    Ok(_) => {}
                    Err(2) => return Err(Exit(2)),
                    Err(_) => {
                        return Err(ctx.die(cat!(
                            "check run: --idle takes a duration like 30m or 2h, or 0 (never), got ",
                            args[i + 1]
                        )));
                    }
                }
                upopts.push(x.clone());
                upopts.push(args[i + 1].clone());
                i += 1;
            }
            b"--size" | b"--plugin" | b"--net" | b"--allow" | b"--addr" | b"--from"
            | b"--home-ram" | b"--gpu" | b"--hyprland" | b"--quickshell" | b"--omarchy"
            | b"--seed" | b"--no-seed" | b"--monitor" | b"--theme-dir" | b"--theme" | b"--keep"
            | b"--env" | b"--overlay" | b"--ro-bind" | b"--pkg" => {
                optarg(ctx, x, v)?;
                upopts.push(x.clone());
                upopts.push(args[i + 1].clone());
                i += 1;
            }
            b"--xwayland" | b"--autoreload" | b"--no-shell" | b"--systemd" | b"--audio"
            | b"--polkit" | b"--stock-bar" | b"--no-pointer" | b"--dnd" | b"--no-dock" => {
                upopts.push(x.clone())
            }
            b"--desk-shell" => {
                return Err(ctx.die(
                    "check run: a check's box is clean (--keep bar keeps your bar), not your desk's shell",
                ));
            }
            y if y.starts_with(b"-") => return Err(unknown_opt(ctx, "check run", x)),
            y => {
                return Err(ctx.die(cat!(
                    "check run: the scenario goes after -- (omabox check run [OPTIONS] -- SCENARIO...), got ",
                    y
                )));
            }
        }
        i += 1;
    }
    if scen.is_empty() {
        return Err(
            ctx.die("check run: which scenario? omabox check run [OPTIONS] -- SCENARIO [ARG...]")
        );
    }
    if !runs.is_empty() && !approve {
        return Err(ctx.die("check run: --runs goes with --approve (a check is one run)"));
    }
    if json && approve {
        return Err(ctx.die(
            "check run: --json reports a check against its baseline, not --approve (whose baseline.png is for looking at)",
        ));
    }
    ctx.parsed();
    if crate::jail::in_jail() {
        return Err(ctx.die(
            "check run: not inside ai-jail yet (it starts boxes of its own and reads their shots on the host)",
        ));
    }
    need_magick(ctx)?;
    if !crate::exec::executable(b"/usr/bin/python3") {
        return Err(ctx.die("check: needs /usr/bin/python3 (package python)"));
    }
    let scen_text = scen.join(&b' ');
    // No baseline: exit 4, its own (1 is "changed").
    if !approve && !has_png(&base) {
        say(cat!(
            "check run: no baseline in ",
            base,
            ": omabox check run --approve [--base DIR] -- ",
            scen_text,
            " makes one"
        ));
        if json {
            let o = Args::new(&["-nc"])
                .kv("--arg", "b", &base)
                .arg(r#"{result: "no_baseline", base: $b}"#)
                .run(None, jq::Err::Inherit)
                .out;
            let _ = out(&o);
        }
        return Err(Exit(4));
    }
    // A check's --only names checkpoints of its baseline: one that names none (a typo) is said
    // before a run is spent on it. (--approve may name a new one.)
    if !approve {
        let ids = base_ids(&base);
        for p in &opts.only {
            if !ids.iter().any(|id| glob_match(p, id)) {
                return Err(ctx.die(cat!(
                    "check run: --only ",
                    p,
                    " names no checkpoint of the baseline in ",
                    base,
                    " (it has: ",
                    ids.join(&b' '),
                    "; a new one: --approve --only ID)"
                )));
            }
        }
    }
    if outd.is_empty() {
        let state = shell::env("XDG_STATE_HOME")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| cat!(shell::env_or_empty("HOME"), "/.local/state"));
        let date = shell::date("%Y%m%d-%H%M%S");
        outd = cat!(
            state,
            "/omabox/check/",
            date,
            "-",
            std::process::id().to_string()
        );
    }
    mkdirs(ctx, &outd)?;
    enter(ctx, &outd)?;
    let outd = logical(&outd);
    let nruns: usize = if approve {
        if runs.is_empty() {
            3
        } else {
            usize::try_from(shell::dec(&runs).unwrap_or(3)).unwrap_or(3)
        }
    } else {
        1
    };
    let boxes = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Vec<u8>>::new()));
    let bx = boxes.clone();
    // Every box made so far taken down however this ends (bash's EXIT trap): on INT, TERM or HUP
    // once the step in progress is over (its up, its scenario: bounded, trap.rs), unless a terminal's
    // Ctrl-C was taken by the scenario and it went on.
    let trap = crate::trap::on_exit(move || {
        let all = bx.lock().map(|v| v.clone()).unwrap_or_default();
        for b in all {
            let _ = crate::sig::omabox_cmd()
                .args(["down", "--keep-shots"])
                .arg(OsStr::from_bytes(&b))
                .stdin(Stdio::inherit())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    });
    let prefix = shell::env("OMABOX_CHECK_NAME")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| cat!("check-", std::process::id().to_string()));
    let root_bin = shell::bytes(&crate::root().join("bin")).to_vec();
    if !opts.only.is_empty() {
        say(cat!(
            "check: --only ",
            opts.only.join(&b','),
            ": the other checkpoints are skipped (check point does not take them; `omabox check wants ID` tells the scenario)"
        ));
    }
    for k in 1..=nruns {
        let bname = cat!(prefix, "-", k.to_string());
        say(cat!(
            "check: run ",
            k.to_string(),
            " of ",
            nruns.to_string(),
            ": a clean box (",
            bname,
            "), then: ",
            scen_text
        ));
        if let Ok(mut b) = boxes.lock() {
            b.push(bname.clone());
        }
        let t0 = std::time::Instant::now();
        let uplog = cat!(outd, "/run", k.to_string(), ".up.log");
        let mut c = crate::sig::omabox_cmd();
        c.env("OMABOX_SESSION", "")
            .arg("up")
            .arg(OsStr::from_bytes(&bname))
            .args(["--clean", "--idle", "30m"])
            .args(upopts.iter().map(|a| OsStr::from_bytes(a)))
            .stdout(Stdio::null());
        let rc = match std::fs::File::create(shell::path(&uplog)) {
            Ok(f) => {
                c.stderr(Stdio::from(f));
                crate::sig::run_status(c).unwrap_or(127)
            }
            Err(e) => {
                say(cat!("check: ", crate::shots::cant_write(&uplog, &e)));
                1
            }
        };
        if rc != 0 {
            return Err(ctx.die(cat!(
                "check: the box for run ",
                k.to_string(),
                " did not start: ",
                last_line(&uplog),
                " (",
                uplog,
                ")"
            )));
        }
        say(cat!(
            "check: run ",
            k.to_string(),
            " of ",
            nruns.to_string(),
            ": box up in ",
            t0.elapsed().as_secs().to_string(),
            " s"
        ));
        if k == 1 {
            // (#633: a seeded file the box never loads; the rest of up's stderr stays in its log)
            let err = std::fs::read(shell::path(&uplog)).unwrap_or_default();
            if let Some(t) = crate::cmd::reload::unloaded_said(&err) {
                say(cat!("note: ", t));
            }
            let e = check_env(&bname);
            put(&cat!(outd, "/env.json"), &e)?;
        }
        let rund = cat!(outd, "/run", k.to_string());
        mkdirs(ctx, &rund)?;
        // The scenario's `omabox` is this one (its bin first), driving this run's box ($OMABOX).
        let path = cat!(root_bin, ":", shell::env_or_empty("PATH"));
        let runlog = cat!(outd, "/run", k.to_string(), ".log");
        // (a Ctrl-C from the terminal the scenario outlives lets the run go on, as before:
        // sig::takes_ctrl_c)
        let only = opts.only.join(&b',');
        let rc = crate::sig::takes_ctrl_c(|| scenario(&scen, &path, &bname, &rund, &runlog, &only));
        let mut c = crate::sig::omabox_cmd();
        c.args(["down", "--keep-shots"])
            .arg(OsStr::from_bytes(&bname))
            .stdin(Stdio::inherit())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let _ = crate::sig::run_status(c);
        if k == 1 {
            // (#565: what the scenario's omabox warns of stays in the log, where nobody looks)
            for l in Ctx::deprecated_said(&std::fs::read(shell::path(&runlog)).unwrap_or_default())
            {
                say(cat!("check: the scenario: ", l));
            }
        }
        if rc != 0 {
            say(cat!(
                "check: the scenario failed in run ",
                k.to_string(),
                " (exit ",
                rc.to_string(),
                "): ",
                last_line(&runlog),
                " (",
                runlog,
                ")"
            ));
            if json {
                let o = Args::new(&["-nc"])
                    .kv("--argjson", "rc", rc.to_string())
                    .kv("--arg", "log", &runlog)
                    .arg(r#"{result: "failed", exit: $rc, log: $log}"#)
                    .run(None, jq::Err::Inherit)
                    .out;
                let _ = out(&o);
            }
            return Err(Exit(3));
        }
        if check_ids(&rund).is_empty() {
            let msg = if opts.only.is_empty() {
                b"the scenario took no checkpoint (omabox check point ID in it)".to_vec()
            } else {
                cat!(
                    "the scenario took none of the checkpoints --only names (",
                    only,
                    ")"
                )
            };
            say(cat!("check: ", msg));
            if json {
                let o = Args::new(&["-nc"])
                    .kv("--arg", "log", &runlog)
                    .kv("--arg", "m", &msg)
                    .arg(r#"{result: "failed", exit: 0, log: $log, message: ($m | sub(" \\(omabox check point ID in it\\)$"; ""))}"#)
                    .run(None, jq::Err::Inherit)
                    .out;
                let _ = out(&o);
            }
            return Err(Exit(3));
        }
    }
    trap.forget();
    let spk = if speck.is_empty() {
        None
    } else {
        Some(ai(&speck))
    };
    if approve {
        return check_approve(ctx, &outd, &base, spk, nruns, &opts);
    }
    if json {
        check_compare_json(ctx, &outd, &base, spk, &opts)
    } else {
        check_compare(ctx, &outd, &base, spk, None, &opts).map(|_| ())
    }
}

/// The out folder entered (`$(cd "$out" && pwd)`), or why not said and the command ended (failed:
/// bash's were cd's words and 1, check's "changed": findings 441, 442).
pub(super) fn enter(ctx: &Ctx, d: &[u8]) -> Res<()> {
    if shell::path(d).is_dir() {
        return Ok(());
    }
    let why = match std::fs::metadata(shell::path(d)) {
        Ok(_) => "Not a directory".to_string(),
        Err(e) => crate::shots::why(&e),
    };
    Err(failed(ctx, cat!("cannot enter ", d, ": ", why)))
}

/// The scenario, as bash's `PATH=... OMABOX=BOX OMABOX_SESSION="" OMABOX_CHECK_OUT=DIR SCEN... >
/// LOG 2>&1`: its status (127 when there is none such, 126 when it cannot run). ONLY, --only's
/// patterns comma-separated, is its OMABOX_CHECK_ONLY (#376; none set when empty).
pub(super) fn scenario(
    scen: &[Vec<u8>],
    path: &[u8],
    bname: &[u8],
    rund: &[u8],
    log: &[u8],
    only: &[u8],
) -> i32 {
    let f = match std::fs::File::create(shell::path(log)) {
        Ok(f) => f,
        Err(e) => {
            say(cat!("check: ", crate::shots::cant_write(log, &e)));
            return 1;
        }
    };
    let Ok(f2) = f.try_clone() else { return 1 };
    // (Why it cannot run, in omabox's words, where its stderr goes: the run's log. Bash's were its
    // own, "bash: X: bad interpreter: ...": finding 441. The codes are bash's: 127 none such, 126
    // one that cannot run.)
    let prog = &scen[0];
    let said = |m: Vec<u8>, rc: i32| -> i32 {
        let mut e = &f2;
        let _ = e.write_all(&cat!(
            "omabox: check: cannot run scenario ",
            prog,
            ": ",
            m,
            "\n"
        ));
        rc
    };
    // (bash looks the scenario up in the PATH it is given: the first executable file, else the
    // first file there, which it then cannot run)
    let exe: Vec<u8> = if prog.contains(&b'/') {
        prog.clone()
    } else {
        let cands: Vec<Vec<u8>> = path
            .split(|&c| c == b':')
            .map(|d| cat!(if d.is_empty() { b".".as_slice() } else { d }, "/", prog))
            .filter(|p| shell::path(p).is_file())
            .collect();
        match cands
            .iter()
            .find(|p| crate::exec::executable(p))
            .or(cands.first())
        {
            Some(p) => p.clone(),
            None => return said(b"not found in PATH".to_vec(), 127),
        }
    };
    let pth = shell::path(&exe);
    match std::fs::metadata(&pth) {
        Err(_) => return said(b"no such file".to_vec(), 127),
        Ok(m) if m.is_dir() => return said(b"it is a directory".to_vec(), 126),
        Ok(_) if !crate::exec::executable(&exe) => {
            return said(b"it is not executable (chmod +x)".to_vec(), 126);
        }
        Ok(_) => {}
    }
    // The kernel runs it or says why: execve here in the child (std's execvp would hand a file it
    // cannot run to /bin/sh, which bash never does), then bash's own ways with what it said.
    let mut envv: Vec<(Vec<u8>, Vec<u8>)> = std::env::vars_os()
        .map(|(k, v)| (k.as_bytes().to_vec(), v.as_bytes().to_vec()))
        .filter(|(k, _)| {
            !matches!(
                k.as_slice(),
                b"PATH"
                    | b"OMABOX"
                    | b"OMABOX_SESSION"
                    | b"OMABOX_CHECK_OUT"
                    | b"OMABOX_CHECK_ONLY"
            )
        })
        .collect();
    envv.extend([
        (b"PATH".to_vec(), path.to_vec()),
        (b"OMABOX".to_vec(), bname.to_vec()),
        (b"OMABOX_SESSION".to_vec(), Vec::new()),
        (b"OMABOX_CHECK_OUT".to_vec(), rund.to_vec()),
    ]);
    if !only.is_empty() {
        envv.push((b"OMABOX_CHECK_ONLY".to_vec(), only.to_vec()));
    }
    let envp: Vec<std::ffi::CString> = envv
        .into_iter()
        .filter_map(|(k, v)| std::ffi::CString::new(cat!(k, "=", v)).ok())
        .collect();
    let mut argv = vec![prog.clone()];
    argv.extend(scen[1..].iter().cloned());
    match exec_in_child(&exe, &argv, &envp, &f2) {
        Ok(rc) => rc,
        Err(e) => match e.raw_os_error() {
            Some(libc::ENOEXEC) => {
                let mut head = [0u8; 256];
                let n = std::fs::File::open(&pth)
                    .and_then(|mut h| std::io::Read::read(&mut h, &mut head))
                    .unwrap_or(0);
                let line = head[..n].split(|&b| b == b'\n').next().unwrap_or_default();
                if line.contains(&0) {
                    return said(
                        b"it is a binary this system cannot run (Exec format error)".to_vec(),
                        126,
                    );
                }
                // (No #!: a script run by bash, $0 its path, as bash ran it: callers rely on it.)
                let mut av = vec![b"bash".to_vec(), exe.clone()];
                av.extend(scen[1..].iter().cloned());
                match exec_in_child(b"/usr/bin/bash", &av, &envp, &f2) {
                    Ok(rc) => rc,
                    Err(e) => said(cat!("bash: ", crate::shots::why(&e)), 126),
                }
            }
            Some(errno) => {
                // (E2BIG, ENOMEM: the words alone, #! or not)
                let plain = matches!(errno, libc::E2BIG | libc::ENOMEM);
                match interp_of(&pth).filter(|_| !plain) {
                    Some(name) => {
                        let what = if errno == libc::ENOENT {
                            "is not there".to_string()
                        } else {
                            format!("cannot run: {}", crate::shots::why(&e))
                        };
                        let crlf = if crate::exit::contains(&name, b"^M") {
                            " (CRLF line ends?)"
                        } else {
                            ""
                        };
                        said(cat!("its #! interpreter '", name, "' ", what, crlf), 126)
                    }
                    // (an ELF whose loader is not there)
                    None if errno == libc::ENOENT => said(
                        b"a file it needs to start (its ELF loader) is not there".to_vec(),
                        127,
                    ),
                    None => said(crate::shots::why(&e).into_bytes(), 126),
                }
            }
            None => said(crate::shots::why(&e).into_bytes(), 126),
        },
    }
}

/// A `#!` file's interpreter as the kernel reads it: its first line (256 bytes at most), blanks
/// after the #! skipped, up to a blank or newline; each CR in it shown ^M (any other byte as it is).
/// None for a file with no #!.
pub(super) fn interp_of(p: &std::path::Path) -> Option<Vec<u8>> {
    let mut head = [0u8; 256];
    let n = std::fs::File::open(p)
        .and_then(|mut h| std::io::Read::read(&mut h, &mut head))
        .unwrap_or(0);
    let rest = head[..n].strip_prefix(b"#!")?;
    let st = rest
        .iter()
        .position(|&c| c != b' ' && c != b'\t')
        .unwrap_or(rest.len());
    let rest = &rest[st..];
    let end = rest
        .iter()
        .position(|&c| matches!(c, b' ' | b'\t' | b'\n'))
        .unwrap_or(rest.len());
    let mut name = Vec::new();
    for &c in &rest[..end] {
        if c == b'\r' {
            name.extend_from_slice(b"^M");
        } else {
            name.push(c);
        }
    }
    Some(name)
}

/// PROGRAM run with ARGV and ENVP, its stdout and stderr OUT, by execve in the child: its status,
/// or the errno the kernel refused it with.
fn exec_in_child(
    program: &[u8],
    argv: &[Vec<u8>],
    envp: &[std::ffi::CString],
    out: &std::fs::File,
) -> std::io::Result<i32> {
    let prog = std::ffi::CString::new(program.to_vec())
        .map_err(|_| std::io::Error::from_raw_os_error(libc::ENOENT))?;
    let cargv: Vec<std::ffi::CString> = argv
        .iter()
        .filter_map(|a| std::ffi::CString::new(a.clone()).ok())
        .collect();
    // (as addresses: the closure must be Send; they point into prog, cargv and envp, alive until
    // the spawn below has returned, and the child has its own copy of them)
    let mut pa: Vec<usize> = cargv.iter().map(|c| c.as_ptr() as usize).collect();
    pa.push(0);
    let mut pe: Vec<usize> = envp.iter().map(|c| c.as_ptr() as usize).collect();
    pe.push(0);
    let pp = prog.as_ptr() as usize;
    let mut c = crate::sig::command(OsStr::from_bytes(program));
    c.stdout(Stdio::from(out.try_clone()?));
    c.stderr(Stdio::from(out.try_clone()?));
    // SAFETY: execve is async-signal-safe; its arguments are NUL-ended arrays of pointers to
    // NUL-ended strings that outlive the spawn; it returns only when the kernel refused.
    unsafe {
        c.pre_exec(move || {
            libc::execve(
                pp as *const libc::c_char,
                pa.as_ptr().cast(),
                pe.as_ptr().cast(),
            );
            Err(std::io::Error::last_os_error())
        });
    }
    // (a foreground child, sig::run_child: a group Ctrl-C that kills it is the foreground's)
    let r = crate::sig::run_status(c);
    drop((prog, cargv));
    r
}

use std::os::unix::process::CommandExt;

/// idle_duration VALUE HOW: up --idle's reading, whole seconds (rounded up); Err(2) for a bare
/// number (said, refused since 1.0), Err(1) for anything else that is no duration.
pub fn idle_duration(v: &[u8], how: &str) -> Result<i64, i32> {
    if shell::re_match("^0+(\\.0+)?(ms|s|m|h)?$", v) {
        return Ok(0);
    }
    if shell::re_match("^[0-9]{1,6}$", v) {
        say(cat!(
            how,
            v,
            " is refused since 1.0 (a bare number was minutes there, and is seconds everywhere else): write ",
            how,
            shell::dec(v).unwrap_or(0).to_string(),
            "m"
        ));
        return Err(2);
    }
    if shell::re_match("^[0-9.]+$", v) {
        return Err(1);
    }
    crate::num::ms_duration(v)
        .map(|ms| (ms + 999) / 1000)
        .ok_or(1)
}
