//! shot's unit tests: parse's options and refusals, resolve's helpers, and the words it says.

use super::*;

/// #478: --layer with -g names both as commands: the -g given, the layer's rectangle as -g.
#[test]
fn layer_and_g_names_both() {
    let r = [
        b"0".to_vec(),
        b"0".to_vec(),
        b"1920".to_vec(),
        b"1080".to_vec(),
    ];
    let d = br#""omarchy-bar" (pid 7, 1920x1080 at 0,0)"#;
    let m = String::from_utf8(layer_and_g_text(
        b"b1",
        d,
        &r,
        b"0,0 1920x26",
        Some((b"HEADLESS-2", b"0,0 1920x26")),
    ))
    .unwrap();
    assert_eq!(
        m,
        r#"shot: --layer or -g, not both: -g alone is that rectangle of the screen, omabox shot -b b1 -g "0,0 1920x26"; layer "omarchy-bar" (pid 7, 1920x1080 at 0,0) is omabox shot -b b1 -g "0,0 1920x1080" (or --layer alone); its bar, the strip HEADLESS-2 reserves for it, is omabox shot -b b1 -g "0,0 1920x26""#
    );
    let m = String::from_utf8(layer_and_g_text(b"b1", d, &r, b"1,1 2x2", None)).unwrap();
    assert!(m.ends_with("(or --layer alone)"), "{m}");
}

// #346: a name of another image format gets the note; .png, no extension or a dot folder none.
#[test]
fn png_named_note() {
    assert_eq!(
        png_named(b"/t/x.PPM"),
        Some(b"shot: /t/x.PPM holds a PNG (shot writes PNG only, whatever the name)".to_vec())
    );
    assert!(png_named(b"/t/x.jpg").is_some());
    for n in [
        &b"/t/x.png"[..],
        b"/t/x",
        b"/t/.ppm",
        b"/t.ppm/x",
        b"",
        b"x.ppm.png",
    ] {
        assert_eq!(png_named(n), None, "{}", String::from_utf8_lossy(n));
    }
}

// What bash's geom_clip printed for each, but numbers written as numbers and read as decimal
// (finding 448: it printed X and Y as given, 010, and clipped them as octal).
// t_unit_shot_hidden (finding 90): when an interactive box gives no frame, shot never says to
// show its window but to ask the user; for a box started before drawn_hidden, or whose window
// confirm-close replaced, that it needs a restart. grim failing otherwise: its reason.
#[test]
fn no_frame_as_bash() {
    let d = std::env::temp_dir().join(format!("omabox-shoth-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let mut ctx = Ctx::new(b"shot", Vec::new());
    ctx.name = b"oldbox".to_vec();
    ctx.d = shell::bytes(&d).to_vec();
    let words =
        |grc| String::from_utf8_lossy(&no_frame_words(&ctx, grc).unwrap_or_default()).into_owned();
    std::fs::write(
        d.join("box.json"),
        r#"{"mode": "interactive", "workspace": "9"}"#,
    )
    .unwrap();
    let out = words(124);
    assert!(
        shell::re_match("needs a restart.*ask the user", out.as_bytes()),
        "an old interactive box: it needs a restart, ask the user: {out}"
    );
    assert!(!out.contains("omabox down"), "...not told to restart it");
    std::fs::write(
        d.join("box.json"),
        r#"{"mode": "interactive", "workspace": "9", "drawn_hidden": true}"#,
    )
    .unwrap();
    let out = words(124);
    assert!(
        out.contains("never switch the user's workspace or focus"),
        "a new one: never switch the user's workspace for a frame: {out}"
    );
    assert!(out.contains("ask the user"), "...ask the user");
    assert!(!out.contains("restart"), "...and no restart");
    assert_eq!(
        no_frame_words(&ctx, 1),
        None,
        "...grim failing otherwise: not no frame"
    );
    assert_eq!(
        grim_failed_words(b"grim: bad geometry".to_vec(), 1, b""),
        b"shot: grim failed: grim: bad geometry",
        "...its reason, not ask the user"
    );
    std::fs::create_dir_all(d.join("run")).unwrap();
    std::fs::write(d.join("run/omabox.reopened"), "1\n").unwrap();
    let out = words(124);
    assert!(
        shell::re_match(
            "confirm-close.*not drawn while hidden.*ask the user",
            out.as_bytes()
        ),
        "a window confirm-close reopened: not drawn while hidden, ask the user: {out}"
    );
    assert!(
        out.contains("Never switch the user's workspace or focus"),
        "...never switch the user's workspace for a frame"
    );
    std::fs::write(
        d.join("box.json"),
        r#"{"mode": "headless", "workspace": "9", "drawn_hidden": true}"#,
    )
    .unwrap();
    assert_eq!(
        no_frame_words(&ctx, 124),
        None,
        "a headless box: grim's words"
    );
    assert_eq!(
        grim_failed_words(Vec::new(), 124, b"MINE listed 0x0"),
        b"shot: grim failed: it gave nothing in 10 s; MINE listed 0x0",
        "...saying nothing (#217): how it ended, and a 0x0 output's note (#213)"
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn clip_as_bash() {
    let c = |v: [&str; 6]| {
        clip(
            v[0].as_bytes(),
            v[1].as_bytes(),
            v[2].as_bytes(),
            v[3].as_bytes(),
            v[4].as_bytes(),
            v[5].as_bytes(),
        )
        .map(|(g, n)| (g.map(|w| String::from_utf8(w).unwrap_or_default()), n))
    };
    assert_eq!(
        c(["010", "0", "100", "50", "1920", "1080"]),
        Some((
            ["10".into(), "0".into(), "100".into(), "50".into()],
            Vec::new()
        ))
    );
    assert_eq!(
        c(["-5", "-5", "100", "50", "1920", "1080"]),
        Some((
            ["0".into(), "0".into(), "95".into(), "45".into()],
            b"5 px past the left edge, 5 px past the top edge".to_vec()
        ))
    );
    assert_eq!(
        c(["08", "0", "1", "1", "10", "10"]),
        Some((["8".into(), "0".into(), "1".into(), "1".into()], Vec::new()))
    );
    assert_eq!(c(["x", "0", "1", "1", "10", "10"]), None);
    assert_eq!(c(["5000", "0", "10", "10", "1920", "1080"]), None);
    assert_eq!(
        split_at(b"1920x1080@60 x", b' '),
        (b"1920x1080@60".to_vec(), b"x".to_vec())
    );
}

// --- parse (design-6, #530): every option of cmd_opts("shot"), its value forms and its refusals.

use super::opts::{Host, Opts};

fn magick_yes() -> bool {
    true
}
fn magick_no() -> bool {
    false
}
fn fit_1600() -> Result<Vec<u8>, ()> {
    Ok(b"1600".to_vec())
}
fn fit_off() -> Result<Vec<u8>, ()> {
    Ok(Vec::new())
}
fn fit_refused() -> Result<Vec<u8>, ()> {
    Err(())
}
fn fit_unread() -> Result<Vec<u8>, ()> {
    panic!("the shot-fit setting read where --fit cannot go")
}

/// A host with magick and shot-fit 1600.
const HERE: Host<'static> = Host {
    magick: &magick_yes,
    fit: &fit_1600,
};

/// F's result and what it said, each line without say's `omabox: `.
fn hear<T>(f: impl FnOnce() -> T) -> (T, String) {
    let (r, s) = crate::exit::heard(f);
    let s = s
        .lines()
        .map(|l| format!("{}\n", l.strip_prefix("omabox: ").unwrap_or(l)))
        .collect();
    (r, s)
}

/// parse WORDS on HOST: its options or exit code, what it said, and the code a refusal after it
/// would get (1 once the command line is read).
fn parse_on(host: &Host, words: &[&str]) -> (Result<Opts, Exit>, String, Exit) {
    let mut ctx = Ctx::new(b"shot", b"/nonexistent".to_vec());
    let w: Vec<Vec<u8>> = words.iter().map(|a| a.as_bytes().to_vec()).collect();
    let (r, said) = hear(|| parse(&mut ctx, &w, host));
    (r, said, ctx.refused())
}

fn parsed(words: &[&str]) -> Opts {
    let (r, said, after) = parse_on(&HERE, words);
    assert_eq!(after, Exit(1), "{words:?}: the command line read");
    r.unwrap_or_else(|e| panic!("{words:?}: refused, {e:?}: {said}"))
}

/// The refusal of WORDS on HOST: its code and its first line.
fn refusal_on(host: &Host, words: &[&str]) -> (u8, String) {
    let (r, said, _) = parse_on(host, words);
    match r {
        Ok(o) => panic!("{words:?}: taken: {o:?}"),
        Err(Exit(c)) => (c, said.lines().next().unwrap_or_default().to_string()),
    }
}

fn refusal(words: &[&str]) -> (u8, String) {
    refusal_on(&HERE, words)
}

fn b(v: &str) -> Vec<u8> {
    v.as_bytes().to_vec()
}

fn g4(x: &str, y: &str, w: &str, h: &str) -> Option<[Vec<u8>; 4]> {
    Some([b(x), b(y), b(w), b(h)])
}

// No option: the shot-fit setting's --fit, wherever --fit could go (not with --zoom or --changed);
// 0 and off are none; a setting refused refuses the command (2, still reading it).
#[test]
fn parse_defaults_and_the_fit_setting() {
    assert_eq!(
        parsed(&[]),
        Opts {
            fit: b("1600"),
            ..Opts::default()
        }
    );
    let fit = |f: &'static dyn Fn() -> Result<Vec<u8>, ()>, w: &[&str]| {
        let h = Host {
            magick: &magick_yes,
            fit: f,
        };
        parse_on(&h, w).0.map(|o| (o.fit, o.fit_given))
    };
    assert_eq!(fit(&fit_off, &[]), Ok((Vec::new(), false)));
    assert_eq!(fit(&fit_refused, &[]), Err(Exit(2)));
    assert_eq!(fit(&fit_unread, &["--fit", "800"]), Ok((b("800"), true)));
    assert_eq!(fit(&fit_unread, &["--fit", "0"]), Ok((Vec::new(), true)));
    assert_eq!(
        fit(&fit_unread, &["--zoom", "4", "-g", "0,0 8x8"]),
        Ok((Vec::new(), false))
    );
    assert_eq!(fit(&fit_unread, &["--changed"]), Ok((Vec::new(), false)));
    assert_eq!(
        fit(&fit_unread, &["--since", "/t/a.png"]),
        Ok((Vec::new(), false))
    );
}

// Each option and its value forms, short and long.
#[test]
fn parse_reads_every_option() {
    assert_eq!(
        parsed(&[
            "-b",
            "b1",
            "--no-pointer",
            "--json",
            "-g",
            "10,20 30x40",
            "-w",
            "class:a",
            "--active",
            "--fit",
            "800",
            "/t/a.png",
        ]),
        Opts {
            name: b("b1"),
            out: b("/t/a.png"),
            nopointer: true,
            json: true,
            geom: b("10,20 30x40"),
            g: g4("10", "20", "30", "40"),
            sels: vec![b("class:a"), b("active")],
            fit: b("800"),
            fit_given: true,
            ..Opts::default()
        }
    );
    let o = parsed(&[
        "--box", "b2", "--output", "/t/b.png", "--window", "x", "-g", "1,2,3,4",
    ]);
    assert_eq!(
        (o.name, o.out, o.sels, o.g),
        (b("b2"), b("/t/b.png"), vec![b("x")], g4("1", "2", "3", "4"))
    );
    assert_eq!(parsed(&["-o", "/t/c.png"]).out, b("/t/c.png"));
    assert_eq!(
        parsed(&["--monitor", "HEADLESS-2"]).monitor,
        b("HEADLESS-2")
    );
    // --layer: --monitor is which of its namespace's layers, not a crop.
    for l in ["-l", "--layer"] {
        let o = parsed(&[l, "omarchy-bar", "--monitor", "DP-2"]);
        assert_eq!(
            (o.lsel, o.lmon, o.monitor),
            (b("omarchy-bar"), b("DP-2"), Vec::new())
        );
    }
    let o = parsed(&["--grid", "8", "--cell", "C3"]);
    assert!(o.cell.is_some());
    assert_eq!((o.grid, o.cell), (Some(8), crate::grid::cell_arg(b"C3")));
    assert_eq!(
        parsed(&["--grid", "26", "--cell", "C3:D3"]).cell,
        crate::grid::cell_arg(b"C3:D3")
    );
    let o = parsed(&["--zoom", "16", "-g", "0,0 4x4"]);
    assert_eq!((o.zoom, o.fit), (b("16"), Vec::new()));
    assert_eq!(
        parsed(&["--zoom", "2", "--grid", "4", "--cell", "A1"]).zoom,
        b("2")
    );
    assert_eq!(parsed(&["--zoom", "9", "--layer", "x"]).zoom, b("9"));
    let o = parsed(&[
        "--burst", "2", "--every", "0ms", "--sheet", "--diff", "--after", "--", "keys", "a",
    ]);
    assert_eq!(
        (o.burst, o.every, o.sheet, o.diff, o.after),
        (Some(2), Some(0), true, true, vec![b("keys"), b("a")])
    );
    for (e, ms) in [
        ("0", 0),
        ("00", 0),
        ("0s", 0),
        ("250ms", 250),
        ("2s", 2000),
        ("60s", 60_000),
    ] {
        assert_eq!(
            parsed(&["--burst", "200", "--every", e]).every,
            Some(ms),
            "{e}"
        );
    }
    // --after takes the rest, options of shot's or not; a -b past its action's `--` is the
    // command's.
    let o = parsed(&[
        "--burst", "3", "--after", "--", "run", "-d", "--", "x", "--json",
    ]);
    assert_eq!((o.json, o.after.len()), (false, 5));
    assert_eq!(
        parsed(&[
            "--burst", "3", "--after", "--", "run", "-d", "--", "grep", "-b", "x",
        ])
        .after[4],
        b("-b")
    );
    let o = parsed(&["--changed", "--ignore", "1,2 3x4", "--ignore", "5,6,7,8"]);
    assert_eq!(
        (o.changed, o.masks, o.fit),
        (true, vec![b("1,2,3,4"), b("5,6,7,8")], Vec::new())
    );
    let o = parsed(&["--since", "/t/s.png"]);
    assert_eq!((o.since, o.changed), (b("/t/s.png"), true));
    let o = parsed(&["--to-fd", "3", "--as", "x.png"]);
    assert_eq!((o.tofd, o.as_), (b("3"), b("x.png")));
    assert_eq!(parsed(&["--to-fd", "9"]).tofd, b("9"));
}

// A value that is none of the option's forms, a word that is no option, a second file: usage
// errors (2), naming what was given.
#[test]
fn parse_refuses_values() {
    for (w, said) in [
        (&["--to-fd", "2"][..], "shot: --to-fd takes 3-9, got 2"),
        (&["--to-fd", "10"], "shot: --to-fd takes 3-9, got 10"),
        (
            &["--monitor", "a b"],
            "shot: --monitor takes a monitor's name (omabox monitor list), got a b",
        ),
        (
            &["--fit", "9"],
            "shot: --fit takes the longest side in pixels (10-99999; 0: full size), got 9",
        ),
        (&["--fit", "100000"], "shot: --fit takes the longest side"),
        (&["--fit", "010"], "shot: --fit takes the longest side"),
        (
            &["--grid", "1"],
            "shot: --grid takes the cells a side, 2-26 (columns A-Z), got 1",
        ),
        (&["--grid", "27"], "shot: --grid takes the cells a side"),
        (
            &["--cell", "3C"],
            "shot: --cell takes a cell of the grid, like C3",
        ),
        (
            &["--zoom", "1"],
            "shot: --zoom takes 2-16 (each pixel N x N), got 1",
        ),
        (&["--zoom", "17"], "shot: --zoom takes 2-16"),
        (&["--burst", "1"], "shot: --burst takes 2-200 frames, got 1"),
        (
            &["--burst", "201"],
            "shot: --burst takes 2-200 frames, got 201",
        ),
        (
            &["--burst", "02"],
            "shot: --burst takes 2-200 frames, got 02",
        ),
        (
            &["--every", "61s"],
            "shot: --every takes a duration up to 60s, like 100ms (0: back to back), got 61s",
        ),
        (
            &["--every", "soon"],
            "shot: --every takes a duration up to 60s",
        ),
        (
            &["-g", "1,2"],
            "shot: -g is \"X,Y WxH\" (or X,Y,W,H), got 1,2",
        ),
        (
            &["--ignore", "1,2"],
            "--ignore is \"X,Y WxH\" (or X,Y,W,H), got 1,2",
        ),
        (&["--after", "keys", "a"], "shot: --after -- ACTION..."),
        (
            &["--burst", "2", "--after", "--"],
            "shot: --after -- ACTION...",
        ),
        (
            &["/t/a.png", "-o", "/t/b.png"],
            "shot: two files, /t/a.png and /t/b.png",
        ),
    ] {
        let (c, s) = refusal(w);
        assert_eq!(c, 2, "{w:?}: {s}");
        assert!(s.starts_with(said), "{w:?}: {s}");
    }
    let (c, s) = refusal(&["--frobnicate"]);
    assert!(c == 2 && s.contains("--frobnicate"), "{s}");
    let (c, s) = refusal(&["-b"]);
    assert!(c == 2 && s.contains("-b"), "a value missing: {s}");
    let many: Vec<String> = (0..17).map(|i| format!("{i},0 1x1")).collect();
    let mut w = vec!["--changed"];
    for m in &many {
        w.extend(["--ignore", m.as_str()]);
    }
    let (c, s) = refusal(&w);
    assert!(
        c == 2 && s.starts_with("--ignore: at most 16 regions"),
        "{s}"
    );
}

// Options that do not go together, refused before the box is read: usage errors (2).
#[test]
fn parse_refuses_what_does_not_go_together() {
    for (w, said) in [
        (
            &["--layer", "x", "--window", "y"][..],
            "shot: --window or --layer, not both",
        ),
        (
            &["--burst", "2", "--zoom", "2", "-g", "0,0 8x8"],
            "shot: --burst or --zoom, not both",
        ),
        (
            &["--burst", "2", "--json"],
            "shot: --json goes with one shot, not --burst",
        ),
        (
            &["--burst", "2", "--after", "--", "frobnicate"],
            "shot --after: an omabox command that acts (keys, click, press, scroll, drag, pointer, run, hyprctl, lua, output, monitor, mode, window, tray menu|activate|click, restart-shell), got frobnicate",
        ),
        (
            &["--burst", "2", "--after", "--", "tray"],
            "shot --after: an omabox command that acts",
        ),
        (
            &["--burst", "2", "--after", "--", "keys", "-b", "x", "a"],
            "shot --after: the action runs on the burst's box (no -b)",
        ),
        (
            &[
                "--burst",
                "2",
                "--after",
                "--",
                "run",
                "--env-file=/x",
                "--",
                "y",
            ],
            "shot --after: the action takes no --env-file",
        ),
        (
            &[
                "--burst",
                "2",
                "--after",
                "--",
                "run",
                "--env-file",
                "/x",
                "--",
                "y",
            ],
            "shot --after: the action takes no --env-file",
        ),
        (
            &["--every", "1s"],
            "shot: --every, --sheet, --diff and --after go with --burst N",
        ),
        (
            &["--sheet"],
            "shot: --every, --sheet, --diff and --after go with --burst N",
        ),
        (
            &["--diff"],
            "shot: --every, --sheet, --diff and --after go with --burst N",
        ),
        (
            &["--after", "--", "keys", "a"],
            "shot: --every, --sheet, --diff and --after go with --burst N",
        ),
        (
            &["--changed", "-g", "0,0 8x8"],
            "shot: --changed crops by itself",
        ),
        (
            &["--changed", "--monitor", "DP-1"],
            "shot: --changed crops by itself",
        ),
        (
            &["--changed", "--zoom", "2"],
            "shot: --changed crops by itself",
        ),
        (
            &["--changed", "--fit", "100"],
            "shot: --changed crops by itself",
        ),
        (
            &["--since", "/t/a.png", "--burst", "2"],
            "shot: --changed crops by itself",
        ),
        (
            &["--ignore", "0,0 1x1"],
            "shot: --ignore goes with --changed (and wait still)",
        ),
        (
            &["--zoom", "2", "--fit", "100", "-g", "0,0 8x8"],
            "shot: --zoom or --fit, not both",
        ),
        (
            &["--zoom", "2"],
            "shot: --zoom goes with -g or --layer, a small crop",
        ),
        (
            &["--zoom", "2", "--monitor", "DP-1"],
            "shot: --zoom goes with -g or --layer",
        ),
        (
            &["--grid", "4", "--burst", "2"],
            "shot: --grid goes with one shot, not --burst or --changed (--since)",
        ),
        (
            &["--grid", "4", "--since", "/t/a.png"],
            "shot: --grid goes with one shot",
        ),
        (&["--grid", "4", "--cell", "E1"], "shot: --cell "),
        (&["--grid", "4", "--cell", "A5"], "shot: --cell "),
        (
            &["--cell", "A1"],
            "shot: --cell goes with --grid N, the grid it is a cell of",
        ),
    ] {
        let (c, s) = refusal(w);
        assert_eq!(c, 2, "{w:?}: {s}");
        assert!(s.starts_with(said), "{w:?}: {s}");
    }
    // --layer with --monitor and --changed: the monitor is the layer's, no crop to refuse.
    assert!(parsed(&["--layer", "x", "--monitor", "DP-1", "--changed"]).changed);
}

// magick missing: what needs it fails (1, the command line read), where its option is checked; a
// shot that needs none is taken.
#[test]
fn parse_without_magick() {
    let none = Host {
        magick: &magick_no,
        fit: &fit_1600,
    };
    for (w, said) in [
        (
            &["--changed"][..],
            "shot: --changed needs ImageMagick's magick (package imagemagick, part of Omarchy)",
        ),
        (
            &["--zoom", "2", "-g", "0,0 8x8"],
            "shot: --zoom needs ImageMagick's magick (package imagemagick, part of Omarchy)",
        ),
        (
            &["--grid", "4"],
            "shot: --grid needs ImageMagick's magick (package imagemagick, part of Omarchy)",
        ),
        // (--changed's magick before --grid's refusal of --changed)
        (
            &["--grid", "4", "--changed"],
            "shot: --changed needs ImageMagick's magick (package imagemagick, part of Omarchy)",
        ),
    ] {
        assert_eq!(refusal_on(&none, w), (1, said.to_string()), "{w:?}");
    }
    // (what goes together is said first, as a usage error)
    assert_eq!(refusal_on(&none, &["--changed", "-g", "0,0 8x8"]).0, 2);
    assert_eq!(refusal_on(&none, &["--zoom", "2"]).0, 2);
    let (r, _, _) = parse_on(&none, &["-g", "0,0 8x8", "--burst", "5", "--sheet"]);
    assert!(r.is_ok(), "--sheet's magick is the burst's to look for");
}

// Which refusal comes first: the words in order, then --layer with --window, -g, --burst's, the
// --burst-only ones, --changed's, --zoom's, --grid's.
#[test]
fn parse_refusals_in_order() {
    let first = |w: &[&str], said: &str| {
        let (c, s) = refusal(w);
        assert!(c == 2 && s.starts_with(said), "{w:?}: {s}");
    };
    first(&["--fit", "5", "--zoom", "1"], "shot: --fit takes");
    first(&["--zoom", "1", "--fit", "5"], "shot: --zoom takes");
    first(
        &["--frobnicate", "--fit", "5"],
        "shot: unknown option --frobnicate",
    );
    first(
        &["--layer", "x", "-w", "y", "-g", "bad"],
        "shot: --window or --layer",
    );
    first(&["-g", "bad", "--burst", "2", "--json"], "shot: -g is");
    first(
        &["--burst", "2", "--zoom", "2", "--json"],
        "shot: --burst or --zoom",
    );
    first(
        &["--every", "1s", "--changed", "-g", "0,0 1x1"],
        "shot: --every, --sheet",
    );
    first(
        &["--changed", "--zoom", "2", "--fit", "100"],
        "shot: --changed crops",
    );
    first(
        &["--zoom", "2", "--fit", "100", "--grid", "4", "--burst", "2"],
        "shot: --burst or --zoom",
    );
    first(
        &["--zoom", "2", "--fit", "100", "--cell", "A1"],
        "shot: --zoom or --fit",
    );
}

// --- resolve's helpers (design-6, #530): what shot makes of what it read of the box.

use super::resolve::{
    cell_zoom, fit_factor, grid_fine, layer_g, monitor_g, screen_native, since_ref, win_native,
    zoom_fits,
};

/// Two monitors side by side, the second at scale 2; a third listed 0x0.
const MONS: &[u8] = br#"[{"name": "DP-1", "x": 0, "y": 0, "width": 1920, "height": 1080, "scale": 1, "transform": 0, "disabled": false},
  {"name": "DP-2", "x": 1920, "y": 0, "width": 2560, "height": 1440, "scale": 2, "transform": 0, "disabled": false},
  {"name": "Z-0", "x": 0, "y": 0, "width": 0, "height": 0, "scale": 1, "transform": 0, "disabled": false}]"#;

fn ctx_read() -> Ctx {
    let mut ctx = Ctx::new(b"shot", b"/nonexistent".to_vec());
    ctx.name = b("b1");
    ctx.d = b("/nonexistent/b1");
    ctx.parsed();
    ctx
}

// --monitor: its part of the layout as -g's words, in its logical size; one the box lacks names
// those it has; one listed 0x0 has nothing to take. Both 1, the command line read.
#[test]
fn monitor_g_by_name() {
    let ctx = ctx_read();
    let mg = |n: &str| hear(|| monitor_g(&ctx, MONS, n.as_bytes()));
    assert_eq!(mg("DP-1").0, Ok([b("0"), b("0"), b("1920"), b("1080")]));
    assert_eq!(mg("DP-2").0, Ok([b("1920"), b("0"), b("1280"), b("720")]));
    let (r, s) = mg("DP-9");
    assert_eq!(r, Err(Exit(1)));
    assert_eq!(s, "shot: box 'b1' has no monitor DP-9 (DP-1, DP-2, Z-0)\n");
    let (r, s) = mg("Z-0");
    assert_eq!(r, Err(Exit(1)));
    assert!(s.starts_with("shot: ") && s.contains("0x0"), "{s}");
}

/// The layers of layer.rs's tests, and a background spanning DP-1.
const LYS: &[u8] = br#"{"DP-1": {"levels": {"0": [{"address": "0xa", "namespace": "omarchy-background", "pid": 7, "x": 0, "y": 0, "w": 1920, "h": 1080}],
    "2": [{"address": "0xb", "namespace": "omarchy-bar", "pid": 7, "x": 0, "y": 0, "w": 1920, "h": 26},
          {"address": "0xn", "namespace": "t-new", "pid": 8, "x": 0, "y": 0, "w": 0, "h": 0}]}},
  "DP-2": {"levels": {"2": [{"address": "0xd", "namespace": "omarchy-bar", "pid": 7, "x": 1920, "y": 0, "w": 800, "h": 26},
    {"address": "0xe", "namespace": "solo", "pid": 9, "x": 2100, "y": 300, "w": 200, "h": 60}]}}}"#;

// --layer: the layer picked and its rectangle; one spanning its monitor said so; with -g refused
// naming both (2); the monitors read only once a layer is found.
#[test]
fn layer_g_picks_and_places() {
    let ctx = ctx_read();
    let read = std::cell::Cell::new(0);
    let lg = |sel: &str, mon: &str, geom: &str| {
        let o = Opts {
            lsel: b(sel),
            lmon: b(mon),
            geom: b(geom),
            ..Opts::default()
        };
        hear(|| {
            layer_g(&ctx, LYS, &o, || {
                read.set(read.get() + 1);
                Ok(MONS.to_vec())
            })
            .map(|(l, r)| (jq_r(".address", &l), r))
        })
    };
    let (r, s) = lg("solo", "", "");
    assert_eq!(r, Ok((b("0xe"), [b("2100"), b("300"), b("200"), b("60")])));
    assert_eq!((s.as_str(), read.get()), ("", 1));
    let (r, s) = lg("omarchy-bar", "DP-2", "");
    assert_eq!(r, Ok((b("0xd"), [b("1920"), b("0"), b("800"), b("26")])));
    assert_eq!(s, "");
    let (r, s) = lg("omarchy-background", "", "");
    assert_eq!(r.map(|(a, _)| a), Ok(b("0xa")));
    assert!(s.starts_with("shot: layer "), "{s}");
    assert!(
        s.contains(" spans its monitor DP-1: the shot is all of it, drawn on or not; for "),
        "{s}"
    );
    let (r, s) = lg("solo", "", "0,0 8x8");
    assert_eq!(r, Err(Exit(2)));
    assert!(s.starts_with("shot: --layer or -g, not both: "), "{s}");
    read.set(0);
    assert_eq!(lg("nope", "", "").0, Err(Exit(2)));
    assert_eq!(lg("t-new", "", "").0, Err(Exit(1)));
    assert_eq!(read.get(), 0, "no layer, no monitors read");
}

// --since: a whole shot of this box, unchanged, its record for --changed: the pointer then, the time
// in ms; the window it was of. Refused (1): a path in a jail, no file, not this box's shot, changed
// since, a grid shot, a crop, a screen shot for a window.
#[test]
fn since_ref_takes_whole_shots() {
    let d = std::env::temp_dir().join(format!("omabox-since-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("b1/changed")).unwrap();
    let mut ctx = ctx_read();
    ctx.boxes = shell::bytes(&d).to_vec();
    ctx.d = shell::bytes(&d.join("b1")).to_vec();
    let f = d.join("s.png");
    std::fs::write(&f, b"png").unwrap();
    let fb = shell::bytes(&f).to_vec();
    let key = crate::repo::readlink_f(&fb).unwrap();
    let st = stamp(&key);
    let rec = |kind: &str, six: &str, st: &[u8]| {
        let l = cat!(key, "\t", st, "\tgrim\t", kind, "\t0,0 100x50\t", six, "\n");
        std::fs::write(d.join("b1/shots.tsv"), l).unwrap();
    };
    let sr = |sels: &[&str], layer: bool| {
        let sels: Vec<Vec<u8>> = sels.iter().map(|s| b(s)).collect();
        let (r, s) = hear(|| {
            shell::with_env(&[("OMABOX_JAIL", None)], || {
                since_ref(&ctx, &fb, layer, &sels)
            })
        });
        (r, s.lines().next().unwrap_or_default().to_string())
    };
    let since = String::from_utf8_lossy(&fb).into_owned();
    let (r, s) = sr(&[], false);
    assert_eq!(r, Err(Exit(1)));
    assert!(
        s.starts_with(&format!("shot --since: {since} is not a shot of box 'b1'")),
        "{s}"
    );
    rec("screen 0,0", "", &st);
    std::fs::write(
        d.join("b1/changed/pointers.tsv"),
        cat!(key, "\t1,1\n", "/other\t9,9\n", key, "\t10,20\n"),
    )
    .unwrap();
    let (sref, win) = sr(&[], false).0.unwrap();
    let ms = (awk_num(&split_at(&st, b' ').1) * 1000.0).trunc();
    assert_eq!(
        sref,
        [
            key.clone(),
            fb.clone(),
            b("grim"),
            b("screen 0,0"),
            b("0,0 100x50"),
            b("10,20"),
            fixed(ms, 0).into_bytes(),
        ]
    );
    assert_eq!(win, None);
    std::fs::remove_file(d.join("b1/changed/pointers.tsv")).unwrap();
    assert_eq!(
        sr(&[], false).0.unwrap().0[5],
        b("-"),
        "no pointer recorded: -"
    );
    assert_eq!(
        sr(&["active"], false).1,
        format!("shot --since: {since} is a shot of the screen, not of a window")
    );
    rec("window 0xabc", "", &st);
    assert_eq!(sr(&[], false).0.unwrap().1, Some(b("0xabc")));
    rec("window 0xabc 1,2", "", &st);
    assert_eq!(
        sr(&[], false).1,
        format!("shot --since: {since} is a crop (-g or --monitor); --since takes a whole shot")
    );
    rec("screen 5,5", "", &st);
    assert!(
        sr(&[], false)
            .1
            .ends_with("is a crop (-g or --monitor); --since takes a whole shot")
    );
    assert!(
        sr(&[], true).0.is_ok(),
        "a layer's shot: a crop of the screen"
    );
    rec("screen 0,0", "grid 8 24", &st);
    assert_eq!(
        sr(&[], false).1,
        format!(
            "shot --since: {since} is a grid shot (lines drawn on it); --since takes a whole shot"
        )
    );
    rec("screen 0,0", "", b"1 2.3");
    assert_eq!(
        sr(&[], false).1,
        format!("shot --since: {since} changed since the shot")
    );
    let (r, s) = hear(|| {
        shell::with_env(&[("OMABOX_JAIL", Some("{\"id\":\"j\"}"))], || {
            since_ref(&ctx, &fb, false, &[]).map(|_| ())
        })
    });
    assert_eq!(r, Err(Exit(1)));
    assert!(s.starts_with("shot --since: a jailed agent's paths are never opened here"));
    std::fs::remove_file(&f).unwrap();
    let (r, s) = sr(&[], false);
    assert_eq!(r.map(|_| ()), Err(Exit(1)));
    assert_eq!(s, format!("shot --since: no such file: {since}"));
    let _ = std::fs::remove_dir_all(&d);
}

// --grid over the region: refused when a cell would be under a pixel (1).
#[test]
fn grid_fine_cells_a_pixel_or_more() {
    let ctx = ctx_read();
    let s = |w: &str, h: &str| Shot {
        lw: b(w),
        lh: b(h),
        ..Shot::default()
    };
    assert_eq!(grid_fine(&ctx, &s("8", "100"), 8), Ok((8, 100)));
    let (r, said) = hear(|| grid_fine(&ctx, &s("7", "100"), 8));
    assert_eq!(r, Err(Exit(1)));
    assert_eq!(
        said,
        "shot: a grid of 8x8 over 7x100 has cells under a pixel: fewer cells or a bigger region\n"
    );
}

// --cell's own zoom: the cell to about shot-fit's size (1000 px with none), at most 16 and 2000 px a
// side; none under 2.
#[test]
fn cell_zoom_to_the_fit() {
    assert_eq!(cell_zoom(b"", [0, 0, 100, 50]), Ok(Some(10)));
    assert_eq!(cell_zoom(b"", [0, 0, 600, 10]), Ok(None));
    assert_eq!(cell_zoom(b"1600", [0, 0, 50, 50]), Ok(Some(16)));
    assert_eq!(cell_zoom(b"1600", [0, 0, 150, 40]), Ok(Some(10)));
    assert_eq!(cell_zoom(b"3000", [0, 0, 150, 40]), Ok(Some(13)));
    assert_eq!(cell_zoom(b"1600", [0, 0, 1000, 10]), Ok(None));
    assert_eq!(cell_zoom(b"", [0, 0, 0, 0]), Ok(Some(16)));
}

// --zoom's limit: 2000 px a side of what is left once -g was cut (1).
#[test]
fn zoom_fits_2000_a_side() {
    let ctx = ctx_read();
    let s = |z: &str, w: &str, h: &str| Shot {
        zoom: b(z),
        lw: b(w),
        lh: b(h),
        ..Shot::default()
    };
    assert_eq!(zoom_fits(&ctx, &s("", "9000", "9000"), 9000, 9000), Ok(()));
    assert_eq!(zoom_fits(&ctx, &s("8", "250", "10"), 250, 10), Ok(()));
    let (r, said) = hear(|| zoom_fits(&ctx, &s("8", "251", "10"), 251, 10));
    assert_eq!(r, Err(Exit(1)));
    assert_eq!(
        said,
        "shot: --zoom 8 of 251x10 is 2008x80: at most 2000 px a side, a smaller -g\n"
    );
}

// --fit: grim's -s when the image grim writes is bigger than N, rounded up at the sixth place; the
// screen's image at the highest scale of the outputs the region touches; a window crop's its
// buffer's.
#[test]
fn fit_scales_what_grim_writes() {
    assert_eq!(fit_factor(b"3840", b"1920", b"1600"), Some(b("0.833334")));
    assert_eq!(fit_factor(b"1920", b"1920", b"1000"), Some(b("0.520834")));
    assert_eq!(fit_factor(b"1600", b"1600", b"1600"), None);
    assert_eq!(fit_factor(b"1600.000000", b"1600", b"1600"), None);
    assert_eq!(fit_factor(b"800", b"800", b"1600"), None);
    let sn = |r: [&str; 4], long| {
        String::from_utf8(screen_native(MONS, r.map(str::as_bytes), long)).unwrap()
    };
    assert_eq!(sn(["0", "0", "100", "100"], 100), "100.000000");
    assert_eq!(sn(["", "", "100", "100"], 100), "100.000000", "no X, Y: 0");
    assert_eq!(sn(["2000", "0", "100", "100"], 100), "200.000000");
    assert_eq!(
        sn(["1900", "0", "100", "100"], 100),
        "200.000000",
        "across both: the highest"
    );
    assert_eq!(
        String::from_utf8(screen_native(b"nope", [b"0", b"0", b"1", b"1"], 10)).unwrap(),
        "10.000000",
        "monitors unread: scale 1"
    );
    assert_eq!(win_native(b"0,0 300x200"), Ok(b("300")));
    assert_eq!(win_native(b"5,5 30x2000"), Ok(b("2000")));
}
