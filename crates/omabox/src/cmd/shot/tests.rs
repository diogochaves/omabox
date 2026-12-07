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
