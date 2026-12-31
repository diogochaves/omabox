use super::*;
use crate::exit;

// A SCENARIO is a program: one named like a shell builtin or a function of bash's omabox
// (`say`, `shopt`) that names no program in PATH is not there, 127, said in the run's log;
// one that names a program there runs it (finding 451: bash ran its builtin or function).
#[test]
fn a_scenario_is_a_program_whatever_its_name() {
    let d = std::env::temp_dir().join(format!("omabox-scen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let empty = shell::bytes(&d).to_vec();
    let log = cat!(empty, "/log");
    for name in ["say", "shopt", "true"] {
        let rc = scenario(&[name.as_bytes().to_vec()], &empty, b"b", &empty, &log, b"");
        assert_eq!(rc, 127, "{name}");
        assert_eq!(
            std::fs::read(shell::path(&log)).unwrap(),
            cat!(
                "omabox: check: cannot run scenario ",
                name,
                ": not found in PATH\n"
            )
        );
    }
    for (name, want) in [("true", 0), ("false", 1)] {
        let rc = scenario(
            &[name.as_bytes().to_vec()],
            b"/usr/bin",
            b"b",
            &empty,
            &log,
            b"",
        );
        assert_eq!(rc, want, "{name}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn ignore_regions_in_shot_pixels() {
    // (a 200x100 window shot at scale 2, its origin 10,20)
    assert_eq!(
        ignore_px([10, 20, 200, 100, 400, 200, 0, 0, 30, 30]),
        Some(b"0 0 40 20".to_vec())
    );
    assert_eq!(ignore_px([0, 0, 100, 100, 100, 100, 200, 200, 5, 5]), None);
    assert_eq!(
        ignore_px([0, 0, 3, 3, 10, 10, 1, 1, 1, 1]),
        Some(b"3 3 4 4".to_vec())
    );
}

#[test]
fn words_cut_as_bash() {
    assert_eq!(pct_sp(b"a b c"), b"a b");
    assert_eq!(hash2_sp(b"a b c"), b"c");
    assert_eq!(hash_sp(b"a b c"), b"b c");
    assert_eq!(pct_sp(b"abc"), b"abc");
    assert_eq!(
        split_specks(b"1,2 3x4 5\nspecks 2 10 7"),
        (b"1,2 3x4 5".to_vec(), b"2 10 7".to_vec())
    );
    assert_eq!(
        split_specks(b"specks 0 0 0"),
        (Vec::new(), b"0 0 0".to_vec())
    );
    assert_eq!(
        cut12(b"1,2 3x4 5\nx"),
        vec![b"1,2 3x4".to_vec(), b"x".to_vec()]
    );
    assert_eq!(mask_of(b"-1,2 3x4 5"), Some(b"-1 2 3 4".to_vec()));
}

#[test]
fn python_not_run_said() {
    let e = std::io::Error::from_raw_os_error(libc::ENOENT);
    assert_eq!(
        py_not_run(&e),
        (
            127,
            b"omabox: check: cannot run /usr/bin/python3: No such file or directory\n".to_vec()
        )
    );
    let e = std::io::Error::from_raw_os_error(libc::EACCES);
    assert_eq!(py_not_run(&e).0, 126);
}

// A folder that is a file, or not there: said, 2 (check's own failure), not 1 ("changed").
#[test]
fn out_folder_not_entered() {
    let mut ctx = Ctx::new(b"check", b"/x".to_vec());
    ctx.die_rc = Some(2);
    ctx.parsed();
    let f = std::env::temp_dir().join(format!("omabox-enter-{}", std::process::id()));
    let _ = std::fs::write(&f, b"");
    assert_eq!(enter(&ctx, shell::bytes(&f)), Err(Exit(2)));
    let _ = std::fs::remove_file(&f);
    assert_eq!(enter(&ctx, shell::bytes(&f)), Err(Exit(2)));
    assert_eq!(enter(&ctx, b"/"), Ok(()));
}

#[test]
fn interpreters_as_the_kernel_reads_them() {
    let d = std::env::temp_dir().join(format!("omabox-interp-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    let t = |body: &[u8]| {
        let f = d.join("s");
        let _ = std::fs::write(&f, body);
        interp_of(&f)
    };
    assert_eq!(t(b"#!/bin/sh\r\nx\n"), Some(b"/bin/sh^M".to_vec()));
    // (whole: bash's 128-byte sample less its last byte cut it: finding 441)
    assert_eq!(
        t(b"#!/nonexistent/interp"),
        Some(b"/nonexistent/interp".to_vec())
    );
    assert_eq!(t(b"#! /x -e\n"), Some(b"/x".to_vec()));
    assert_eq!(t(b"#!/bin/s\rh x\n"), Some(b"/bin/s^Mh".to_vec()));
    assert_eq!(t(b"\x7fELF"), None);
    let longer = cat!("#!/", [b'a'; 130].as_slice(), "\n");
    assert_eq!(t(&longer).map(|v| v.len()), Some(131));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn ignore_px_as_bash() {
    // (t_unit_check's check_ignore_px: OX OY LW LH IW IH X Y W H)
    let t = |v| ignore_px(v).map(|b| String::from_utf8(b).unwrap());
    assert_eq!(
        t([100, 0, 400, 26, 400, 26, 150, 5, 20, 10]).as_deref(),
        Some("50 5 20 10"),
        "a crop at 100,0 at scale 1: less its origin"
    );
    assert_eq!(
        t([100, 0, 400, 26, 800, 52, 150, 5, 20, 10]).as_deref(),
        Some("100 10 40 20"),
        "...at scale 2: twice that"
    );
    assert_eq!(
        t([0, 0, 100, 100, 150, 150, 1, 1, 3, 3]).as_deref(),
        Some("1 1 5 5"),
        "...at 1.5, rounded outwards (1.5 to 6)"
    );
    assert_eq!(
        t([100, 0, 400, 26, 400, 26, 90, -5, 20, 40]).as_deref(),
        Some("0 0 10 26"),
        "...cut to the shot"
    );
    assert_eq!(
        t([100, 0, 400, 26, 400, 26, 900, 0, 10, 10]),
        None,
        "...none of it in the shot: fails"
    );
    // ignore_cut (#342): what the shot kept of one it cut, in the coordinates given
    let c = |v| ignore_cut(v);
    assert_eq!(
        c([100, 0, 400, 26, 400, 26, 150, 5, 20, 10]),
        None,
        "inside"
    );
    assert_eq!(
        c([100, 0, 400, 26, 400, 26, 90, -5, 20, 40]).as_deref(),
        Some("10x26 at 100,0")
    );
    assert_eq!(
        c([568, 78, 760, 875, 760, 875, 230, 130, 430, 52]).as_deref(),
        Some("92x52 at 568,130"),
        "#342's: given relative to the crop"
    );
    assert_eq!(
        c([100, 0, 400, 26, 400, 26, 900, 0, 10, 10]),
        None,
        "outside"
    );
}

/// A scratch dir of this test's own, empty.
fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("omabox-check-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn pb(p: &std::path::Path) -> Vec<u8> {
    shell::bytes(p).to_vec()
}

fn write(p: &std::path::Path, data: &str) {
    std::fs::write(p, data).unwrap();
}

/// The jq program a checkpoint's line of check run --json was until design-3, for the goldens.
const OLD_POINT_JQ: &str = r#"
{id: $id, result: $res, as: ($as | path), size: ($size | size), regions: ($regs | regions),
 holes: ($holes | regions),
 tree: ($tree | split("\n") | map(select(. != ""))), specks: ($sp | specks), marked: ($marked | path),
 approved_holes: ($ok | tonumber), still: (if $still == "" then null else $still == "true" end),
 expect: ($expect | split("\n") | map(select(. != ""))),
 proofs: ($proofs | split("\n") | map(select(. != "") | split("\t") | {proof: .[1], held: (.[0] == "held"), why: (.[2] // null)}))}"#;

/// One checkpoint's line as the old point_json wrote it: its 13 arguments, through jq.
struct OldPoint<'a> {
    c: Chk,
    res: &'a str,
    as_: &'a str,
    holes: &'a str,
    marked: &'a str,
    ok: i64,
    still: &'a str,
    point: &'a str,
}

impl OldPoint<'_> {
    /// The old line, and Point's (the same arguments), each as the JSONL holds it.
    fn both(&self, d: &std::path::Path) -> (String, String) {
        let pf = d.join("p.point");
        write(&pf, self.point);
        let point = pb(&pf);
        let none = matches!(self.res, "new" | "missing");
        let e: &[u8] = b"";
        let expect = point_expect(&point).join(b"\n".as_slice());
        let proofs: Vec<u8> = file_lines(&point)
            .iter()
            .filter_map(|l| l.strip_prefix(b"proof\t"))
            .flat_map(|l| cat!(l, "\n"))
            .collect();
        let c = &self.c;
        let old = chk_json(
            &[
                ("id", b"cp-1"),
                ("res", self.res.as_bytes()),
                ("as", self.as_.as_bytes()),
                ("holes", self.holes.as_bytes()),
                ("marked", self.marked.as_bytes()),
                ("ok", self.ok.to_string().as_bytes()),
                ("still", self.still.as_bytes()),
                ("size", if none { e } else { &c.size }),
                ("regs", if none { e } else { &c.regions }),
                ("tree", if none { e } else { &c.tree }),
                ("sp", if none { e } else { &c.specks }),
                ("expect", &expect),
                ("proofs", &proofs),
            ],
            OLD_POINT_JQ,
        );
        let res: &'static str = match self.res {
            "new" => "new",
            "missing" => "missing",
            "same" => "same",
            "changed" => "changed",
            "holes" => "holes",
            _ => "proof",
        };
        let mut p = Point::new(b"cp-1", res, c, &point);
        p.as_ = path_of(self.as_.as_bytes());
        p.holes = regions_of(self.holes.as_bytes());
        p.marked = path_of(self.marked.as_bytes());
        p.approved_holes = self.ok;
        p.still = (!self.still.is_empty()).then(|| self.still == "true");
        let jl = d.join("p.jsonl");
        write(&jl, "");
        p.write(Some(&pb(&jl)));
        (
            String::from_utf8(old).unwrap(),
            std::fs::read_to_string(&jl).unwrap(),
        )
    }
}

fn chk(size: &str, regions: &str, specks: &str, tree: &str) -> Chk {
    Chk {
        size: size.into(),
        regions: regions.into(),
        specks: specks.into(),
        tree: tree.into(),
        tmasks: Vec::new(),
    }
}

// design-3: a checkpoint's line of check run --json, built as a Point and written by serde, is
// the old jq program's, byte for byte once jq has printed both (check run --json prints the
// JSONL through `jq -sc`), on every kind of checkpoint compare writes.
#[test]
fn point_as_the_old_jq_program() {
    let d = scratch("point");
    const SCREEN: &str = "of screen\nshot 1280x800\nspeck 8\n";
    let regs = "10,20 30x40 1200\n-4,0 8x8 64 left out\nnot a region\n\n0,0 1x1 1";
    let cases = [
        // a proof failed, no baseline: no comparison (specks none)
        OldPoint {
            c: Chk::default(),
            res: "proof",
            as_: "",
            holes: "",
            marked: "",
            ok: 0,
            still: "false",
            point: "of screen\nsettled no\nexpect the lock screen\nproof\theld\tcommand x\nproof\tfailed\ttree \"Password\"\tno line holds it\n",
        },
        OldPoint {
            c: chk("", regs, "3 40 20", "line a\n\nline b\n"),
            res: "proof",
            as_: "",
            holes: "",
            marked: "",
            ok: 0,
            still: "true",
            point: "of window\nproof\tfailed\ttree \"x\"\nproof\theld\nproof\t\nproof\tfailed\ttree y\t\nexpect \nexpect a; b\n",
        },
        OldPoint {
            c: chk("", "", "", ""),
            res: "new",
            as_: "",
            holes: "",
            marked: "",
            ok: 0,
            still: "",
            point: SCREEN,
        },
        OldPoint {
            c: chk("1x1 -> 2x2", regs, "1 2 3", "t"),
            res: "missing",
            as_: "",
            holes: "",
            marked: "",
            ok: 0,
            still: "",
            point: "of screen\nexpect gone\n",
        },
        OldPoint {
            c: chk("", "", "0 0 0", ""),
            res: "same",
            as_: "",
            holes: "",
            marked: "",
            ok: 2,
            still: "true",
            point: SCREEN,
        },
        OldPoint {
            c: chk("1280x800 -> 1920x1080", "", "0 0 0", ""),
            res: "changed",
            as_: "",
            holes: "",
            marked: "",
            ok: 0,
            still: "true",
            point: SCREEN,
        },
        OldPoint {
            c: chk(
                "",
                regs,
                "5 120",
                "  - button \"OK\"\n  + button \"Cancel\"",
            ),
            res: "changed",
            as_: "first",
            holes: "1,2 3x4 12\n5,6 7x8 56",
            marked: "/o/cp-1.diff.png",
            ok: 1,
            still: "false",
            point: "of window\nsettled no\nhole 1,2 3x4 12\nexpect the dialog\n",
        },
        OldPoint {
            c: chk("", "", "0 0 0", ""),
            res: "holes",
            as_: "",
            holes: "100,0 20x20 400",
            marked: "/o/x y.diff.png",
            ok: 0,
            still: "true",
            point: "of screen\nhole 100,0 20x20 400\n",
        },
    ];
    let jq_c = |s: &str| {
        jq::tool(
            "jq",
            &w(&[b"-c".as_slice(), b"."]),
            Some(s.as_bytes()),
            jq::Err::Inherit,
        )
        .text()
    };
    for (i, c) in cases.iter().enumerate() {
        let (old, new) = c.both(&d);
        assert!(
            old.ends_with('\n') && new.ends_with('\n'),
            "{i}: {old}{new}"
        );
        let (ov, nv): (serde_json::Value, serde_json::Value) = (
            serde_json::from_str(&old).unwrap(),
            serde_json::from_str(&new).unwrap(),
        );
        assert_eq!(ov, nv, "case {i}");
        // Field for field, in the same order, and the same bytes once jq prints them.
        let keys = |v: &serde_json::Value| -> Vec<String> {
            v.as_object().unwrap().keys().cloned().collect()
        };
        assert_eq!(keys(&ov), keys(&nv), "case {i}");
        assert_eq!(old, new, "case {i}: serde's line is jq's");
        assert_eq!(jq_c(&old), jq_c(&new), "case {i}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

// design-3: a text with a tab comes through whole. The old program cut a held proof at its tab
// and showed the rest as its why; a failed one's why lost what followed a second tab.
#[test]
fn point_keeps_a_tab_whole() {
    let d = scratch("point-tab");
    let c = OldPoint {
        c: Chk::default(),
        res: "proof",
        as_: "",
        holes: "",
        marked: "",
        ok: 0,
        still: "true",
        point: "proof\theld\ttree \"a\tb\"\nproof\tfailed\ttree c\tno\tline\n",
    };
    let (old, new) = c.both(&d);
    let (ov, nv): (serde_json::Value, serde_json::Value) = (
        serde_json::from_str(&old).unwrap(),
        serde_json::from_str(&new).unwrap(),
    );
    assert_eq!(
        ov["proofs"],
        serde_json::json!([
            {"proof": "tree \"a", "held": true, "why": "b\""},
            {"proof": "tree c", "held": false, "why": "no"},
        ])
    );
    assert_eq!(
        nv["proofs"],
        serde_json::json!([
            {"proof": "tree \"a\tb\"", "held": true, "why": null},
            {"proof": "tree c", "held": false, "why": "no\tline"},
        ])
    );
    let _ = std::fs::remove_dir_all(&d);
}

// check_new_holes BASE NEW (t_unit_check's two cases).
#[test]
fn new_holes_as_bash() {
    let d = scratch("nh");
    write(
        &d.join("hb.point"),
        "of screen\nholes checked\nhole 10,10 5x5 25\n",
    );
    write(
        &d.join("hn.point"),
        "of screen\nholes checked\nhole 12,12 5x5 25\nhole 100,100 5x5 25\n",
    );
    write(&d.join("a.json"), "[{\"depth\":0}]");
    assert_eq!(
        check_new_holes(&pb(&d.join("hb.point")), &pb(&d.join("hn.point"))),
        vec![b"100,100 5x5 25".to_vec()],
        "new holes: those the baseline has none overlapping"
    );
    assert_eq!(
        check_new_holes(&pb(&d.join("a.json")), &pb(&d.join("hn.point"))),
        vec![b"12,12 5x5 25".to_vec(), b"100,100 5x5 25".to_vec()],
        "...a baseline from before holes: all of them"
    );
    let _ = std::fs::remove_dir_all(&d);
}

// check_holes_off (t_unit_check's four cases): whether a box's screen can show holes.
#[test]
fn holes_off_as_bash() {
    let d = scratch("hoff");
    let bg = d.join("home/.local/state/omarchy/current/background");
    std::fs::create_dir_all(bg.parent().unwrap()).unwrap();
    let mut ctx = Ctx::new(b"check", b"/x".to_vec());
    ctx.d = pb(&d);
    let off = |json: &str| {
        write(&d.join("box.json"), json);
        String::from_utf8(check_holes_off(&ctx)).unwrap()
    };
    assert_eq!(off("{}"), "not a clean box", "holes off: not a clean box");
    assert_eq!(
        off(r#"{"clean": {"keep": ["clock", "wallpaper"]}}"#),
        "--keep wallpaper"
    );
    std::os::unix::fs::symlink("/home/sbx/.config/omabox/clean-wallpaper.png", &bg).unwrap();
    assert_eq!(
        off(r#"{"clean": {"keep": []}}"#),
        "",
        "...clean, the sentinel's wallpaper: on"
    );
    std::fs::remove_file(&bg).unwrap();
    std::os::unix::fs::symlink(
        "/home/sbx/.local/state/omarchy/current/theme/backgrounds/1.jpg",
        &bg,
    )
    .unwrap();
    assert!(
        off(r#"{"clean": {"keep": []}}"#).contains("not the sentinel"),
        "...a theme's wallpaper since"
    );
    // A plain box (#247): its Hyprland's background colour, read live, is the sentinel.
    let plain = |json: &str, bg: Option<i64>| {
        write(&d.join("box.json"), json);
        String::from_utf8(check_holes_off_in(&ctx, &|| bg)).unwrap()
    };
    let pj = r#"{"desktop": "plain", "clean": {"keep": []}}"#;
    assert_eq!(plain(pj, Some(0xffff_00ff)), "", "plain, the sentinel: on");
    assert!(plain(pj, Some(0xff1a_1b26)).contains("not the sentinel"));
    assert!(plain(pj, None).contains("did not say"));
    assert_eq!(
        plain(r#"{"desktop": "plain"}"#, Some(0xffff_00ff)),
        "not a clean box"
    );
    assert_eq!(
        plain(
            r#"{"desktop": "plain", "clean": {"keep": ["wallpaper"]}}"#,
            Some(0xffff_00ff)
        ),
        "--keep wallpaper"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// `magick ARGS...`, which must work.
fn mg(args: &[&std::ffi::OsStr]) {
    let st = std::process::Command::new("magick")
        .args(args)
        .status()
        .unwrap();
    assert!(st.success(), "magick {args:?}");
}

macro_rules! os {
    ($($a:expr),* $(,)?) => { &[$(AsRef::<std::ffi::OsStr>::as_ref(&$a)),*] };
}

/// t_unit_check's made images: a.png (a block), specks.png (two stray pixels), new.png (a new
/// block).
fn images(d: &std::path::Path) {
    mg(os![
        "-size",
        "200x100",
        "xc:#202030",
        "-fill",
        "#c0c0d0",
        "-draw",
        "rectangle 20,20 80,40",
        d.join("a.png")
    ]);
    mg(os![
        d.join("a.png"),
        "-fill",
        "#c1c0d0",
        "-draw",
        "point 150,80",
        "-draw",
        "point 10,90",
        d.join("specks.png")
    ]);
    mg(os![
        d.join("a.png"),
        "-fill",
        "#c0c0d0",
        "-draw",
        "rectangle 120,20 160,40",
        d.join("new.png")
    ]);
}

// check_holes SHOT KIND [REGION] (finding 362; t_unit_check's seven cases).
#[test]
#[ignore = "runs magick and python: run by test/run.sh (cargo test -- --ignored)"]
fn holes_as_bash() {
    let d = scratch("holes");
    images(&d);
    let p = |n: &str| pb(&d.join(n));
    mg(os![
        "-size",
        "400x300",
        "xc:#ff00ff",
        "-fill",
        "#202030",
        "-draw",
        "rectangle 10,10 190,289",
        "-draw",
        "rectangle 200,10 389,289",
        "-fill",
        "#ff00ff",
        "-draw",
        "rectangle 60,100 99,129",
        d.join("hole.png")
    ]);
    let h = |f: &str, kind: &str, within: &str| {
        String::from_utf8(check_holes(&p(f), kind, within.as_bytes()).unwrap()).unwrap()
    };
    assert_eq!(
        h("hole.png", "screen", ""),
        "60,100 40x30 1200\ncorners 0",
        "holes: one inside a window; the gap between two windows reaches the margin, open"
    );
    assert_eq!(
        h("hole.png", "screen", "50 90 30 30"),
        "10,10 20x20 400\ncorners 0",
        "...a region cutting it: its part, in the region's pixels"
    );
    assert_eq!(
        h("hole.png", "screen", "250 90 30 30"),
        "corners 0",
        "...a region beside it: none"
    );
    mg(os![
        "-size",
        "400x300",
        "xc:#ff00ff",
        "-fill",
        "#7aa2f7",
        "-draw",
        "rectangle 10,10 389,289",
        "-fill",
        "#ff00ff",
        "-draw",
        "rectangle 12,12 387,287",
        "-fill",
        "#202030",
        "-draw",
        "roundrectangle 12,12 387,287 14,14",
        d.join("round.png")
    ]);
    assert_eq!(
        h("round.png", "screen", ""),
        "corners 4",
        "...rounded content inside a window's border: its 4 corners, no hole"
    );
    mg(os![
        "-size",
        "400x300",
        "xc:#ff00ff",
        "-fill",
        "#202030",
        "-draw",
        "rectangle 10,10 389,289",
        "-fill",
        "#ff00ff",
        "-draw",
        "rectangle 380,100 399,140",
        d.join("edge.png")
    ]);
    assert_eq!(
        h("edge.png", "screen", ""),
        "corners 0",
        "...a gap that reaches the screen's edge: open wallpaper"
    );
    mg(os![
        "-size",
        "200x100",
        "xc:none",
        "-fill",
        "#202030",
        "-draw",
        "roundrectangle 0,0 199,99 12,12",
        "(",
        "-size",
        "40x20",
        "xc:none",
        ")",
        "-geometry",
        "+50+30",
        "-compose",
        "copy",
        "-composite",
        "(",
        "-size",
        "20x30",
        "xc:none",
        ")",
        "-geometry",
        "+180+40",
        "-compose",
        "copy",
        "-composite",
        d.join("win.png")
    ]);
    assert_eq!(
        h("win.png", "window", ""),
        "50,30 40x20 800\n180,40 20x30 600\ncorners 4",
        "...a window's own pixels: its transparent parts, one at its edge too; its rounded corners not"
    );
    assert_eq!(
        h("a.png", "window", ""),
        "corners 0",
        "...an opaque window: none"
    );
    let _ = std::fs::remove_dir_all(&d);
}

fn check_ctx() -> Ctx {
    let mut ctx = Ctx::new(b"check", b"/x".to_vec());
    ctx.die_rc = Some(2);
    ctx.parsed();
    ctx
}

/// Whether OUT has a line starting with LEAD.
fn line_at(out: &str, lead: &str) -> bool {
    out.lines().any(|l| l.starts_with(lead))
}

/// The `^speck` line of a .point.
fn speck_of(p: &std::path::Path) -> String {
    std::fs::read_to_string(p)
        .unwrap()
        .lines()
        .filter(|l| l.starts_with("speck"))
        .collect::<Vec<_>>()
        .join("\n")
}

const SCREEN: &str = "of screen\nsettled yes\ntree none\nholes off: test\n";
const ENV: &str = r#"{"gpu":"x","locale":"en_US.UTF-8","timezone":"UTC"}"#;

// check_approve and check_compare on made runs (finding 363, #257; t_unit_check's cases).
#[test]
#[ignore = "runs magick and python: run by test/run.sh (cargo test -- --ignored)"]
fn approve_and_compare_as_bash() {
    let d = scratch("ap");
    images(&d);
    let ctx = check_ctx();
    let cp = |a: &str, b: &std::path::Path| {
        std::fs::copy(d.join(a), b).unwrap();
    };
    // --approve: each checkpoint's speck is twice the largest stray part between its runs (8 when
    // they agreed to the pixel), and one image of the baseline is written.
    let ap = d.join("ap");
    for k in 1..=3 {
        let r = ap.join(format!("run{k}"));
        std::fs::create_dir_all(&r).unwrap();
        write(&r.join("p.point"), SCREEN);
        write(&r.join("q.point"), SCREEN);
        cp("a.png", &r.join("q.png"));
        cp(
            if k == 2 { "specks.png" } else { "a.png" },
            &r.join("p.png"),
        );
    }
    write(&ap.join("env.json"), ENV);
    let approve = |outd: &std::path::Path, base: &str, speck: Option<i64>| {
        exit::heard_all(|| {
            check_approve(
                &ctx,
                &pb(outd),
                &pb(&d.join(base)),
                speck,
                3,
                &Opts::default(),
            )
        })
    };
    let (rc, out) = approve(&ap, "apbase", None);
    assert_eq!(rc, Ok(()), "{out}");
    assert!(
        out.lines().any(
            |l| l.starts_with("baseline p (specks under 16 px left out: the runs")
                && l.contains("largest stray part was 1 px)")
        ),
        "approve: a checkpoint whose runs differ by a pixel: specks under 16 px (twice 1, 16 at least): {out}"
    );
    assert!(
        line_at(
            &out,
            "baseline q (specks under 8 px left out: the runs agreed to the pixel)"
        ),
        "...one whose runs agreed: specks under 8 px: {out}"
    );
    assert_eq!(
        (
            speck_of(&d.join("apbase/p.point")),
            speck_of(&d.join("apbase/q.point"))
        ),
        ("speck 16".into(), "speck 8".into()),
        "...kept in its .point"
    );
    let ls: Vec<&str> = out.lines().collect();
    assert!(
        ls.windows(2).any(|w| w[0].starts_with("overview: ")
            && w[0].contains("/ap/baseline.png ")
            && w[1].starts_with("check: look at it before you keep this baseline")),
        "...the baseline's image, and to look at it: {out}"
    );
    assert!(
        std::fs::metadata(ap.join("baseline.png")).is_ok_and(|m| m.len() > 0),
        "...written"
    );
    let (_, out) = approve(&ap, "apbase2", Some(5));
    assert!(
        line_at(&out, "baseline q (specks under 5 px left out (--speck))"),
        "...--speck given: that one: {out}"
    );
    assert_eq!(
        speck_of(&d.join("apbase2/q.point")),
        "speck 5",
        "...in the .point"
    );
    // Checkpoints of one window share its largest speck (the noise is the app's).
    let aw = d.join("aw");
    for k in 1..=3 {
        let r = aw.join(format!("run{k}"));
        std::fs::create_dir_all(&r).unwrap();
        write(
            &r.join("w1.point"),
            "of window W\nsettled yes\ntree none\nholes off: test\n",
        );
        write(
            &r.join("w2.point"),
            "of window W\ncrop 0,0 50x50\nsettled yes\ntree none\nholes off: test\n",
        );
        std::fs::copy(ap.join(format!("run{k}/p.png")), r.join("w1.png")).unwrap();
        cp("a.png", &r.join("w2.png"));
    }
    write(&aw.join("env.json"), ENV);
    let (_, out) = approve(&aw, "awbase", None);
    assert!(
        line_at(
            &out,
            "speck    w2: under 16 px, as the other checkpoints of its window"
        ),
        "...a crop of a window whose runs agreed takes the window's speck, said: {out}"
    );
    assert_eq!(
        speck_of(&d.join("awbase/w2.point")),
        "speck 16",
        "...in its .point"
    );
    for k in 1..=3 {
        cp("a.png", &aw.join(format!("run{k}/w1.png")));
    }
    let (rc, _) = approve(&aw, "awbase0", None);
    assert_eq!(
        (
            speck_of(&d.join("awbase0/w1.point")),
            speck_of(&d.join("awbase0/w2.point")),
            rc
        ),
        ("speck 8".into(), "speck 8".into(), Ok(())),
        "...a window whose checkpoints all agreed: 8 for both, exit 0"
    );
    // A check with each checkpoint's speck: a 10 px part, so p (speck 16) is the same and says what
    // it left out, q (8, its runs agreed) changes; a baseline from before specks were measured: 32.
    let c = ap.join("c");
    let c1 = c.join("run1");
    std::fs::create_dir_all(&c1).unwrap();
    std::fs::copy(ap.join("run1/p.point"), c1.join("p.point")).unwrap();
    std::fs::copy(ap.join("run1/q.point"), c1.join("q.point")).unwrap();
    mg(os![
        d.join("a.png"),
        "-fill",
        "#c1c0d0",
        "-draw",
        "rectangle 150,80 154,81",
        c1.join("p.png")
    ]);
    std::fs::copy(c1.join("p.png"), c1.join("q.png")).unwrap();
    write(&c.join("env.json"), ENV);
    let base = d.join("apbase");
    let compare = |speck: Option<i64>| {
        exit::heard_all(|| {
            check_compare(&ctx, &pb(&c), &pb(&base), speck, None, &Opts::default()).map(|_| ())
        })
    };
    let (rc, out) = compare(None);
    assert!(
        out.lines()
            .any(|l| l == "same     p (1 speck left out, the largest 10 px)"),
        "check: the same, saying what it left out: {out}"
    );
    assert!(
        line_at(&out, "changed  q: 1 region"),
        "...where the runs agreed (8): changed: {out}"
    );
    assert!(
        line_at(&out, "check: 1 of 2 same, 1 changed;") && rc == Err(Exit(1)),
        "...counted, exit 1: {out}"
    );
    let qp = base.join("q.point");
    let kept: String = std::fs::read_to_string(&qp)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with("speck "))
        .map(|l| format!("{l}\n"))
        .collect();
    write(&qp, &kept);
    let (_, out) = compare(None);
    assert!(
        line_at(&out, "same     q (1 speck left out, the largest 10 px)"),
        "...a baseline without a speck: 32, as before: {out}"
    );
    let (_, out) = compare(Some(0));
    assert!(
        line_at(&out, "changed  p: 1 region"),
        "...--speck 0 by hand wins: {out}"
    );
    std::fs::remove_file(c1.join("q.point")).unwrap();
    write(&c1.join("r.point"), SCREEN);
    cp("a.png", &c1.join("r.png"));
    let (rc, out) = compare(None);
    assert!(
        line_at(&out, "check: 1 of 3 same, 1 new, 1 missing;") && rc == Err(Exit(1)),
        "...new and missing counted: {out}"
    );
    write(
        &base.join("check.json"),
        r#"{"gpu":"x","locale":"pt_BR.UTF-8","timezone":"America/Sao_Paulo"}"#,
    );
    let (_, out) = compare(None);
    assert!(
        out.contains(
            "another setup (locale pt_BR.UTF-8 -> en_US.UTF-8, timezone America/Sao_Paulo -> UTC)"
        ),
        "...another locale and timezone said: {out}"
    );
    write(&base.join("check.json"), r#"{"gpu":"x"}"#);
    let (_, out) = compare(None);
    assert!(
        !out.contains("another setup"),
        "...not for a baseline from before they were recorded: {out}"
    );
    // One change in several checkpoints (#257): said once, a later one "as" the first.
    let (gb, gc) = (d.join("gbase"), d.join("gc"));
    let g1 = gc.join("run1");
    std::fs::create_dir_all(&gb).unwrap();
    std::fs::create_dir_all(&g1).unwrap();
    for id in ["s1", "s2", "s3"] {
        write(
            &gb.join(format!("{id}.point")),
            &format!("{SCREEN}speck 8\n"),
        );
        cp("a.png", &gb.join(format!("{id}.png")));
        write(&g1.join(format!("{id}.point")), SCREEN);
    }
    cp("new.png", &g1.join("s1.png"));
    cp("new.png", &g1.join("s2.png"));
    mg(os![
        d.join("a.png"),
        "-fill",
        "#c0c0d0",
        "-draw",
        "rectangle 120,60 160,80",
        g1.join("s3.png")
    ]);
    write(&gc.join("env.json"), ENV);
    write(&gb.join("check.json"), ENV);
    let (rc, out) = exit::heard_all(|| {
        check_compare(&ctx, &pb(&gc), &pb(&gb), None, None, &Opts::default()).map(|_| ())
    });
    assert!(
        out.lines()
            .any(|l| l == "changed  s2: as s1 (its 1 region)"),
        "check: one change in two checkpoints: the second said as the first: {out}"
    );
    assert!(
        !line_at(&out, "changed  s2: 1 region"),
        "...not its regions again: {out}"
    );
    assert!(
        line_at(&out, "changed  s3: 1 region"),
        "...another change: its own lines: {out}"
    );
    assert!(
        line_at(&out, "check: 0 of 3 same, 3 changed (1 as another);") && rc == Err(Exit(1)),
        "...each counted as changed, the alike said; exit 1: {out}"
    );
    assert!(
        std::fs::metadata(gc.join("s2.diff.png")).is_ok_and(|m| m.len() > 0),
        "...its diff image written all the same"
    );
    let _ = std::fs::remove_dir_all(&d);
}

// Finding 754: a tab in --base or -o no longer shifts check run --json's summary (15 tab-joined
// fields read by position, $s[4] | tonumber met another field and jq printed nothing).
#[test]
fn compare_json_tab_in_paths() {
    let d = scratch("tab");
    let (base, out) = (d.join("ba\tse"), d.join("o\tut"));
    std::fs::create_dir_all(&base).unwrap();
    std::fs::create_dir_all(out.join("run1")).unwrap();
    write(&out.join("run1/p1.png"), "");
    write(&out.join("run1/p1.point"), "of screen\n");
    let ctx = check_ctx();
    let (rc, said) =
        exit::heard_all(|| check_compare_json(&ctx, &pb(&out), &pb(&base), None, &Opts::default()));
    let j: serde_json::Value = serde_json::from_str(said.lines().last().unwrap_or_default())
        .unwrap_or_else(|e| panic!("{e}: {said}"));
    assert_eq!(rc, Err(Exit(1)), "{said}");
    assert_eq!(j["result"], "changed");
    assert_eq!(j["base"].as_str(), base.to_str());
    assert_eq!(j["shots"].as_str(), out.join("run1").to_str());
    assert_eq!(j["only"], serde_json::Value::Null);
    assert_eq!(
        j["counts"].to_string(),
        r#"{"checkpoints":1,"same":0,"changed":0,"as_another":0,"holes":0,"new":1,"missing":0,"skipped":0,"proof_failed":0}"#
    );
    assert_eq!(j["checkpoints"][0]["id"], "p1");
    let _ = std::fs::remove_dir_all(&d);
}

// check run --json's object (check_compare_json; t_unit_json's cases), on a baseline and a run
// made here.
#[test]
#[ignore = "runs magick and python: run by test/run.sh (cargo test -- --ignored)"]
fn compare_json_as_bash() {
    let d = scratch("json");
    mg(os!["-size", "200x100", "xc:white", d.join("a.png")]);
    mg(os![
        "-size",
        "200x100",
        "xc:white",
        "-fill",
        "black",
        "-draw",
        "rectangle 10,10 60,40",
        d.join("b.png")
    ]);
    for (f, src) in [
        ("base/p1", "a"),
        ("base/p2", "a"),
        ("base/gone", "a"),
        ("out/run1/p1", "a"),
        ("out/run1/p2", "b"),
        ("out/run1/p3", "a"),
    ] {
        let p = d.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::copy(d.join(format!("{src}.png")), p.with_extension("png")).unwrap();
    }
    for f in [
        "base/p1",
        "base/p2",
        "base/gone",
        "out/run1/p1",
        "out/run1/p2",
        "out/run1/p3",
    ] {
        // Once each, in this order: a run lists its checkpoints by when they were taken (the
        // .point's mtime), so rewriting p2 after p3 put it last whenever the writes crossed a
        // timestamp tick (under load).
        let point = if f == "out/run1/p2" {
            "of screen\nsettled no\n"
        } else {
            "of screen\n"
        };
        write(&d.join(f).with_extension("point"), point);
    }
    let ctx = check_ctx();
    let (rc, out) = exit::heard_all(|| {
        check_compare_json(
            &ctx,
            &pb(&d.join("out")),
            &pb(&d.join("base")),
            None,
            &Opts::default(),
        )
    });
    let j: serde_json::Value =
        serde_json::from_str(out.lines().last().unwrap_or_default()).unwrap();
    let c = &j["counts"];
    assert_eq!(
        (
            j["result"].as_str(),
            [
                &c["checkpoints"],
                &c["same"],
                &c["changed"],
                &c["new"],
                &c["missing"]
            ]
            .map(|v| v.as_i64()),
            rc
        ),
        (Some("changed"), [4, 1, 1, 1, 1].map(Some), Err(Exit(1))),
        "check run --json: result, counts, exit 1"
    );
    let ids: Vec<String> = j["checkpoints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            format!(
                "{}:{}",
                p["id"].as_str().unwrap(),
                p["result"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(
        ids.join(" "),
        "p1:same p2:changed p3:new gone:missing",
        "...each checkpoint's id and result"
    );
    let p2 = &j["checkpoints"][1];
    assert_eq!(
        (
            p2["regions"].to_string(),
            p2["marked"]
                .as_str()
                .is_some_and(|m| m.ends_with("p2.diff.png")),
            &p2["still"]
        ),
        (
            r#"[{"x":10,"y":10,"w":51,"h":31,"pixels":1581}]"#.to_string(),
            true,
            &serde_json::Value::Bool(false)
        ),
        "...a changed one: its region, marked copy, not still"
    );
    assert_eq!(
        (
            j["base"].as_str(),
            j["shots"].as_str(),
            j["report"]
                .as_str()
                .is_some_and(|r| r.ends_with("report.png"))
        ),
        (
            Some(d.join("base").to_str().unwrap()),
            Some(d.join("out/run1").to_str().unwrap()),
            true
        ),
        "...base, shots, the report"
    );
    assert!(
        !d.join("out/.check.jsonl").exists(),
        "...its gathering file gone"
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn idle_as_up_reads_it() {
    assert_eq!(idle_duration(b"0", "--idle "), Ok(0));
    assert_eq!(idle_duration(b"30m", "--idle "), Ok(1800));
    assert_eq!(idle_duration(b"1.5", "--idle "), Err(1));
    assert_eq!(idle_duration(b"x", "--idle "), Err(1));
}

// --only's patterns (#376): IDs or globs of them, comma-separated; none: every checkpoint.
#[test]
fn only_names_checkpoints_by_id_or_glob() {
    let v = |s: &str| s.as_bytes().to_vec();
    assert_eq!(
        only_split(b"main,settings-*"),
        Some(vec![v("main"), v("settings-*")])
    );
    assert_eq!(
        only_split(b"a,,b"),
        Some(vec![v("a"), v("b")]),
        "empty parts"
    );
    assert_eq!(only_split(b","), None, "nothing named");
    assert_eq!(only_split(b"a b"), None, "a blank");
    assert_eq!(only_split(b"../x"), None, "a path");
    let only = vec![v("main"), v("settings-*"), v("tab[12]")];
    let took: Vec<&str> = ["main", "main2", "settings-a", "settings", "tab1", "tab3"]
        .into_iter()
        .filter(|id| wanted(&only, id.as_bytes()))
        .collect();
    assert_eq!(took, ["main", "settings-a", "tab1"]);
    assert!(wanted(&[], b"anything"), "no --only: every one");
    assert_eq!(scaled_path(b"/o/report.png", 2), v("/o/report@2x.png"));
    assert_eq!(scaled_path(b"r", 3), v("r@3x.png"));
}

// check run --only (#376): a check of the named checkpoints, the baseline's others skipped (not
// missing); --approve --only replaces those and keeps every other one as it was.
#[test]
#[ignore = "runs magick and python: run by test/run.sh (cargo test -- --ignored)"]
fn only_checks_and_approves_the_named() {
    let d = scratch("only");
    images(&d);
    let ctx = check_ctx();
    let only = |ps: &[&str]| Opts {
        only: ps.iter().map(|p| p.as_bytes().to_vec()).collect(),
        scale: 0,
    };
    let put_point = |dir: &std::path::Path, id: &str, img: &str, point: &str| {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::copy(d.join(img), dir.join(format!("{id}.png"))).unwrap();
        write(&dir.join(format!("{id}.point")), point);
    };
    let base = d.join("base");
    for id in ["main", "set-a", "set-b"] {
        put_point(&base, id, "a.png", &format!("{SCREEN}speck 8\n"));
    }
    write(&base.join("check.json"), ENV);
    // A run that took set-a alone (its scenario skipped the rest), changed.
    let run1 = d.join("c/run1");
    put_point(&run1, "set-a", "new.png", SCREEN);
    write(&d.join("c/env.json"), ENV);
    let (rc, out) = exit::heard_all(|| {
        check_compare(
            &ctx,
            &pb(&d.join("c")),
            &pb(&base),
            None,
            None,
            &only(&["set-*"]),
        )
        .map(|_| ())
    });
    assert_eq!(rc, Err(Exit(1)), "{out}");
    assert!(line_at(&out, "changed  set-a: 1 region"), "{out}");
    assert!(
        line_at(&out, "missing  set-b"),
        "set-b named, not taken: {out}"
    );
    assert!(
        !out.contains("missing  main"),
        "main not named: skipped: {out}"
    );
    assert!(
        line_at(
            &out,
            "check: 0 of 2 same, 1 changed, 1 missing, 1 skipped (--only)"
        ),
        "{out}"
    );
    // --json: skipped counted, the patterns said.
    let (_, out) = exit::heard_all(|| {
        check_compare_json(&ctx, &pb(&d.join("c")), &pb(&base), None, &only(&["set-a"]))
    });
    let j: serde_json::Value =
        serde_json::from_str(out.lines().last().unwrap_or_default()).unwrap();
    assert_eq!(
        (
            j["counts"]["checkpoints"].as_i64(),
            j["counts"]["skipped"].as_i64(),
            j["only"].to_string(),
            j["report_scaled"].is_null()
        ),
        (Some(1), Some(2), r#"["set-a"]"#.to_string(), true),
        "{out}"
    );
    // --report-scale 2: report@2x.png beside report.png, twice its size.
    let (_, out) = exit::heard_all(|| {
        let o = Opts {
            scale: 2,
            ..only(&["set-a"])
        };
        check_compare(&ctx, &pb(&d.join("c")), &pb(&base), None, None, &o).map(|_| ())
    });
    let (r1, r2) = (d.join("c/report.png"), d.join("c/report@2x.png"));
    assert!(line_at(&out, "report at 2x: "), "{out}");
    let size = |p: &std::path::Path| crate::shots::png_size(&pb(p));
    let (Some((w1, h1)), Some((w2, h2))) = (size(&r1), size(&r2)) else {
        panic!("no reports: {out}");
    };
    assert_eq!(
        (w2, h2),
        (2 * w1, 2 * h1),
        "the same report, twice its size"
    );
    // --approve --only set-a: set-a replaced, main and set-b kept as they were (byte for byte).
    let ap = d.join("ap");
    for k in 1..=3 {
        put_point(&ap.join(format!("run{k}")), "set-a", "new.png", SCREEN);
    }
    write(&ap.join("env.json"), ENV);
    let before = std::fs::read(base.join("main.png")).unwrap();
    let (rc, out) =
        exit::heard_all(|| check_approve(&ctx, &pb(&ap), &pb(&base), None, 3, &only(&["set-a"])));
    assert_eq!(rc, Ok(()), "{out}");
    assert!(!out.contains("dropped"), "nothing dropped: {out}");
    assert!(
        line_at(&out, "check: 1 checkpoint approved in ")
            && out.contains("2 others kept as they were"),
        "{out}"
    );
    assert_eq!(
        (
            std::fs::read(base.join("main.png")).unwrap() == before,
            base.join("set-b.point").is_file(),
            std::fs::read(base.join("set-a.png")).unwrap()
                == std::fs::read(d.join("new.png")).unwrap()
        ),
        (true, true, true),
        "main and set-b kept, set-a replaced"
    );
    // Another setup: check.json stays the rest's, said.
    write(
        &ap.join("env.json"),
        r#"{"gpu":"y","locale":"en_US.UTF-8","timezone":"UTC"}"#,
    );
    let (_, out) =
        exit::heard_all(|| check_approve(&ctx, &pb(&ap), &pb(&base), None, 3, &only(&["set-a"])));
    assert!(
        line_at(
            &out,
            "note: the baseline's other checkpoints were made with another setup (gpu x -> y)"
        ),
        "{out}"
    );
    assert_eq!(
        std::fs::read_to_string(base.join("check.json")).unwrap(),
        ENV
    );
    let _ = std::fs::remove_dir_all(&d);
}

// Proofs on a checkpoint (#266, finding 614): --describe said with its result and on its card; a
// failed proof its own result in a run, and at --approve no run of it kept where it failed.
#[test]
#[ignore = "runs magick and python: run by test/run.sh (cargo test -- --ignored)"]
fn proofs_fail_a_checkpoint_and_its_approval() {
    let d = scratch("proof");
    images(&d);
    let ctx = check_ctx();
    let put_point = |dir: &std::path::Path, id: &str, img: &str, point: &str| {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::copy(d.join(img), dir.join(format!("{id}.png"))).unwrap();
        write(&dir.join(format!("{id}.point")), point);
    };
    let lock_failed = format!(
        "{SCREEN}expect the lock screen, its password field\nproof\theld\tcommand omarchy-hyprland-session-locked\nproof\tfailed\ttree \"Password\"\tno line holds it\n"
    );
    let main_exp = format!("{SCREEN}expect the menu is open, Beta selected\n");
    let base = d.join("base");
    for id in ["lock", "main"] {
        put_point(&base, id, "a.png", &format!("{SCREEN}speck 8\n"));
    }
    write(&base.join("check.json"), ENV);
    // The lock screen's pixels are the baseline's, but its proof failed: "proof", not "same".
    let run1 = d.join("c/run1");
    put_point(&run1, "lock", "a.png", &lock_failed);
    put_point(&run1, "main", "new.png", &main_exp);
    write(&d.join("c/env.json"), ENV);
    let (rc, out) = exit::heard_all(|| {
        check_compare(
            &ctx,
            &pb(&d.join("c")),
            &pb(&base),
            None,
            None,
            &Opts::default(),
        )
        .map(|_| ())
    });
    assert_eq!(rc, Err(Exit(1)), "{out}");
    assert!(
        out.contains(
            "proof    lock: proof failed: tree \"Password\" (no line holds it)\n  expect: the lock screen, its password field\n  shot: "
        ) && out.contains("lock.png (the same as the baseline's: the baseline shows it too)"),
        "{out}"
    );
    assert!(
        out.contains("changed  main: 1 region")
            && out.contains("\n  expect: the menu is open, Beta selected\n"),
        "{out}"
    );
    assert!(
        line_at(&out, "check: 0 of 2 same, 1 changed, 1 failed a proof; "),
        "{out}"
    );
    // --json: the result, each proof, the text.
    let (_, out) = exit::heard_all(|| {
        check_compare_json(&ctx, &pb(&d.join("c")), &pb(&base), None, &Opts::default())
    });
    let j: serde_json::Value =
        serde_json::from_str(out.lines().last().unwrap_or_default()).unwrap();
    let lock = &j["checkpoints"][0];
    assert_eq!(
        (
            lock["result"].as_str(),
            lock["proofs"].to_string(),
            lock["expect"].to_string(),
            j["checkpoints"][1]["proofs"].to_string(),
            j["counts"]["proof_failed"].as_i64(),
        ),
        (
            Some("proof"),
            r#"[{"proof":"command omarchy-hyprland-session-locked","held":true,"why":null},{"proof":"tree \"Password\"","held":false,"why":"no line holds it"}]"#.to_string(),
            r#"["the lock screen, its password field"]"#.to_string(),
            "[]".to_string(),
            Some(1),
        ),
        "{out}"
    );
    // The report's card says the text beside the crop.
    let plan = d.join("plan");
    write(
        &plan,
        &format!(
            "title\tt\npoint\tmain\t{}\t{}\t\t\t\nexpect\tthe menu is open, Beta selected\nregion\t120\t20\t41\t21\n",
            d.join("a.png").display(),
            d.join("new.png").display()
        ),
    );
    let r = py(
        &w(&[b"sheet".as_slice(), &pb(&plan), &pb(&d.join("r.png"))]),
        None,
        false,
    );
    assert!(
        r.ok()
            && String::from_utf8_lossy(&r.out).contains("expect: the menu is open, Beta selected"),
        "{}",
        String::from_utf8_lossy(&r.out)
    );
    // --approve: a proof failed in every run keeps the whole baseline as it was.
    let ap = d.join("ap");
    for k in 1..=3 {
        let rk = ap.join(format!("run{k}"));
        put_point(&rk, "lock", "new.png", &lock_failed);
        put_point(&rk, "main", "a.png", &main_exp);
    }
    write(&ap.join("env.json"), ENV);
    let before = std::fs::read(base.join("main.png")).unwrap();
    let (rc, out) =
        exit::heard_all(|| check_approve(&ctx, &pb(&ap), &pb(&base), None, 3, &Opts::default()));
    assert_eq!(rc, Err(Exit(1)), "{out}");
    assert!(
        line_at(
            &out,
            "proof    lock: proof failed in every run: tree \"Password\" (no line holds it)"
        ) && line_at(
            &out,
            "check: not approved: 1 checkpoint failed a proof in every run (lock)"
        ),
        "{out}"
    );
    assert_eq!(
        (
            std::fs::read(base.join("lock.png")).unwrap()
                == std::fs::read(d.join("a.png")).unwrap(),
            std::fs::read(base.join("main.png")).unwrap() == before,
            ap.join("baseline.png").exists(),
        ),
        (true, true, false),
        "nothing kept"
    );
    // Failed in runs 1 and 2, which agree: run 3, where it held, is the baseline.
    let held = format!(
        "{SCREEN}expect the lock screen, its password field\nproof\theld\ttree \"Password\"\n"
    );
    put_point(&ap.join("run3"), "lock", "a.png", &held);
    let (rc, out) =
        exit::heard_all(|| check_approve(&ctx, &pb(&ap), &pb(&base), None, 3, &Opts::default()));
    assert_eq!(rc, Ok(()), "{out}");
    assert!(
        line_at(
            &out,
            "proof    lock: proof failed in run 1 2 of 3: tree \"Password\" (no line holds it); run 3, where it held, kept"
        ),
        "{out}"
    );
    assert!(
        out.contains("\n  expect: the lock screen, its password field\n")
            && out.contains("\n  expect: the menu is open, Beta selected\n"),
        "said at --approve: {out}"
    );
    assert_eq!(
        std::fs::read(base.join("lock.png")).unwrap(),
        std::fs::read(d.join("a.png")).unwrap(),
        "run 3's shot kept"
    );
    let _ = std::fs::remove_dir_all(&d);
}

// check point's proofs refused before a box is needed.
#[test]
fn proof_options_refused_as_written() {
    let d = scratch("proofopts");
    let o = pb(&d);
    let mut ctx = check_ctx();
    let a = |v: &[&str]| -> Vec<Vec<u8>> { v.iter().map(|x| x.as_bytes().to_vec()).collect() };
    for (args, said) in [
        (
            a(&["p", "-o", "", "--expect-tree", "Beta"]),
            "--expect-tree reads a window's tree: give --window SEL",
        ),
        (
            a(&["p", "-o", "", "--expect-cmd", "true"]),
            "--expect-cmd -- CMD [ARG...], last",
        ),
        (
            a(&["p", "-o", "", "--window", "x", "--expect-cmd", "--"]),
            "--expect-cmd -- CMD [ARG...], last",
        ),
        (
            a(&["p", "-o", "", "--describe", " \n"]),
            "--describe takes a text, got an empty one",
        ),
        // (#565: the name of before 1.22, read as --describe and warned, once a call)
        (
            a(&["p", "-o", "", "--expect", "a", "--expect", "b", "--bogus"]),
            "check point --expect: write check point --describe (",
        ),
    ] {
        let args: Vec<Vec<u8>> = args
            .into_iter()
            .map(|x| if x.is_empty() { o.clone() } else { x })
            .collect();
        let (rc, out) = exit::heard_all(|| check_point(&mut ctx, &args));
        assert_eq!(rc, Err(Exit(2)), "{out}");
        assert!(out.contains(said), "{said}: {out}");
    }
    assert_eq!(
        one_line(b"a\tb\nc\rd"),
        b"a b c d".to_vec(),
        "one line in a .point"
    );
    let _ = std::fs::remove_dir_all(&d);
}
