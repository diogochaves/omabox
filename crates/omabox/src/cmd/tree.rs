//! `omabox tree [-b NAME] [--window SEL | --layer SEL] [--find TEXT | --absent TEXT] [--json] [--all]` (#178,
//! finding 317): a window's accessibility tree as text, read by omabox-tree in the box (its session
//! bus, its pids), in the coordinates `click --window` takes; --layer SEL a layer surface's (#254),
//! in the screen's. `--absent TEXT` (#658) is the check that a window does not show TEXT.

use crate::args::{optarg, unexpected, unknown_opt};
use crate::boxes::{box_alive, need_box};
use crate::cat;
use crate::exec::{ErrTo, Out, Redir, on_box};
use crate::exit::{Ctx, Exit, Res, out, say};
use crate::hypr::hypr_json;
use crate::layer::{
    BOX_TREE, box_sys_err, layer_desc, layer_lines, layer_qs_note, layer_read, layer_select,
    layer_tied,
};
use crate::select::select_box;
use crate::settle::mono_ms;
use crate::shell::{self, strip_nl};
use crate::shellnote::shell_note;
use crate::treewait::{NO_ANSWER, Target, TreeWant, secs_left, target};
use crate::win::{box_windows, jq_length, jq_r, win_desc, win_select};
use serde_json::Value;
use std::io::{Read, Seek};
use std::os::fd::AsRawFd;

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let (mut name, mut sels, mut layer, mut find) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut gone: Option<Vec<u8>> = None;
    let (mut json, mut all) = (false, false);
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let v = args.get(i + 1);
        match a.as_slice() {
            b"-b" | b"--box" => {
                optarg(ctx, a, v)?;
                name = args[i + 1].clone();
                i += 1;
            }
            b"-w" | b"--window" => {
                optarg(ctx, a, v)?;
                sels.push(args[i + 1].clone());
                i += 1;
            }
            b"--active" => sels.push(b"active".to_vec()),
            b"-l" | b"--layer" => {
                optarg(ctx, a, v)?;
                layer = args[i + 1].clone();
                i += 1;
            }
            b"--find" => {
                optarg(ctx, a, v)?;
                find = args[i + 1].clone();
                i += 1;
            }
            b"--absent" => {
                optarg(ctx, a, v)?;
                gone = Some(args[i + 1].clone());
                i += 1;
            }
            b"--json" => json = true,
            b"--all" => all = true,
            b"-h" | b"--help" => return crate::args::usage("tree"),
            _ if a.starts_with(b"-") => return Err(unknown_opt(ctx, "tree", a)),
            _ => {
                return Err(unexpected(
                    ctx,
                    "tree",
                    a,
                    "(the window is --window SEL, a layer --layer SEL; text to look for, --find TEXT; to check that it is not there, --absent TEXT)",
                ));
            }
        }
        i += 1;
    }
    if !layer.is_empty() && !sels.is_empty() {
        return Err(ctx.usage_die("tree: --window or --layer, not both"));
    }
    if let Some(t) = &gone {
        if !find.is_empty() {
            return Err(ctx.usage_die("tree: --absent or --find, not both"));
        }
        // (nothing is in every window and in none: a script's unset variable)
        if t.trim_ascii().is_empty() {
            return Err(
                ctx.usage_die("tree: --absent takes the text that must not be there, got none")
            );
        }
    }
    select_box(ctx, &name)?;
    need_box(ctx)?;
    shell_note(ctx)?;
    if let Some(text) = gone {
        return absent(ctx, TreeWant { text, sels, layer }, json, all);
    }
    let mut targs: Vec<Vec<u8>> = Vec::new();
    if !find.is_empty() {
        targs.extend([b"--find".to_vec(), find]);
    }
    if json {
        targs.push(b"--json".to_vec());
    }
    if all {
        targs.push(b"--all".to_vec());
    }
    let r = read(ctx, "tree", &sels, &layer, targs, false)?;
    match r.rc {
        0 => {
            if !r.why.is_empty() {
                say(cat!("tree: ", r.why));
            }
            Ok(())
        }
        1 => {
            say(cat!("tree: ", r.why));
            Err(Exit(1))
        }
        _ => fail(ctx, "tree", &r),
    }
}

/// How long --absent goes on reading a window again that it could not read whole, and what one read may
/// take (ms).
const ABSENT_RETRY: i64 = 3_000;
const ABSENT_READ: i64 = 10_000;

/// `tree --absent TEXT` (#658): 0 only when the window or layer W names is up, was read whole and does
/// not hold W's text; 1 when it does; 2 when there is no such window or layer; 124 when no read was
/// whole in ABSENT_RETRY. The first pick is the one checked, by its address, to the end.
fn absent(ctx: &mut Ctx, w: TreeWant, json: bool, all: bool) -> Res<()> {
    let mut targs = vec![b"--find".to_vec(), w.text.clone()];
    if all {
        targs.push(b"--all".to_vec());
    }
    let q = crate::settle::quoted(&w.text);
    let t0 = mono_ms();
    let t = up(ctx, &w, &w, &q)?;
    let pin = w.only(&t);
    loop {
        let secs = secs_left(ABSENT_READ, 0);
        let r = match read_within(
            ctx,
            "tree",
            &pin.sels,
            &pin.layer,
            targs.clone(),
            true,
            &secs,
        ) {
            Ok(r) => r,
            // (said: a stopped app, one with no pid. 1 is only for a text that is there)
            Err(Exit(1)) if box_alive(ctx)? => {
                up(ctx, &w, &pin, &q)?;
                return Err(Exit(124));
            }
            Err(e) => return Err(e),
        };
        if r.rc == 0 {
            return there(&r, &q, json);
        }
        let (part, why) = match r.rc {
            1 => match not_whole(&r) {
                None => {
                    // (an app that closes its window goes on answering)
                    up(ctx, &w, &pin, &q)?;
                    let why = first_line(&r.why);
                    if json {
                        return absent_json(Some(true), "whole", None, &[]);
                    }
                    return out(cat!("absent: ", why, "\n"));
                }
                Some(x) => x,
            },
            3 | 5 | 6 | 7 => ("none", first_line(&r.why)),
            124 => (
                "none",
                b"it did not answer in time (busy or hung?)".to_vec(),
            ),
            _ => return fail(ctx, "tree", &r),
        };
        // (a text too long, an old helper: the next read has them too)
        let settled = r.whole && r.long.is_some();
        if !settled && mono_ms() - t0 < ABSENT_RETRY {
            crate::sig::sleep(std::time::Duration::from_millis(200));
            up(ctx, &w, &pin, &q)?;
            continue;
        }
        say(cat!("tree: ", q, " not known absent: ", r.what, ": ", why));
        if json {
            absent_json(None, part, Some(&why), &[])?;
        }
        return Err(Exit(124));
    }
}

/// The window or layer PIN names now (W as it was asked, the first time), or exit 2, said with the
/// box's: nothing is known of the text Q in a window that is not there.
fn up(ctx: &mut Ctx, w: &TreeWant, pin: &TreeWant, q: &[u8]) -> Res<Target> {
    let why = match target(ctx, pin) {
        Ok(Target::Absent(why)) => why,
        Err(Exit(NO_ANSWER)) => {
            return Err(ctx.die(cat!(
                "tree: box '",
                ctx.name,
                "' did not list its windows (is it going down?)"
            )));
        }
        t => return t,
    };
    crate::exit::code("no_window");
    let why = if std::ptr::eq(w, pin) {
        why
    } else if w.layer.is_empty() {
        b"the window closed".to_vec()
    } else {
        b"the layer closed".to_vec()
    };
    say(cat!(
        "tree: ",
        why,
        ": ",
        q,
        " not known absent; the box's ",
        if w.layer.is_empty() {
            "windows:"
        } else {
            "layers: omabox hyprctl layers"
        }
    ));
    if w.layer.is_empty() {
        crate::win::win_lines(&box_windows(ctx, None)?);
    }
    Err(Exit(2))
}

/// --absent's text Q there, on R's lines: they are printed, 1.
fn there(r: &Reading, q: &[u8], json: bool) -> Res<()> {
    let found: Vec<&[u8]> = r
        .out
        .split(|&c| c == b'\n')
        .filter(|l| !l.is_empty())
        .collect();
    say(cat!(
        "tree: ",
        q,
        " is there: ",
        found.len().to_string(),
        if found.len() == 1 {
            " line of "
        } else {
            " lines of "
        },
        if r.layered { "" } else { "window " },
        r.what,
        if found.len() == 1 {
            " holds it"
        } else {
            " hold it"
        }
    ));
    if json {
        absent_json(
            Some(false),
            if r.whole { "whole" } else { "part" },
            None,
            &found,
        )?;
    } else {
        out(&r.out)?;
    }
    Err(Exit(1))
}

/// --absent --json's object: `absent` null when it is not known, `read` whole, part or none.
fn absent_json(absent: Option<bool>, read: &str, why: Option<&[u8]>, found: &[&[u8]]) -> Res<()> {
    let v = serde_json::json!({
        "absent": absent,
        "read": read,
        "read_why": why.map(crate::json::bytes),
        "found": found.iter().map(|l| crate::json::bytes(l)).collect::<Vec<_>>(),
    });
    out(cat!(crate::json::compact(&v), "\n"))
}

/// Why a read R that found nothing (1) does not show that the text is not there, and how much it read
/// ("part", or "none": nothing but the frame): it was cut short, a text is too long to be looked
/// through, or the app publishes nothing of what the window shows. None: read whole.
fn not_whole(r: &Reading) -> Option<(&'static str, Vec<u8>)> {
    if !r.whole {
        return Some(("part", first_line(&r.why)));
    }
    if let Some(l) = &r.long {
        return Some(("part", l.clone()));
    }
    let lines: Vec<&[u8]> = r.why.split(|&c| c == b'\n').collect();
    if let Some(l) = lines.iter().find(|l| l.starts_with(CHROMIUM_PAGE)) {
        return Some(("none", l.to_vec()));
    }
    // (the tool's own count ends its line, after the text quoted, which may be of several lines)
    let bare = lines
        .iter()
        .any(|l| l.ends_with(b"\" (1 lines)") || l.ends_with(b"\" (0 lines)"));
    bare.then(|| {
        (
            "none",
            b"the app publishes nothing under its frame (drawn by itself, or not ready yet?): look with a shot".to_vec(),
        )
    })
}

/// How the tool's note on a Chromium window without its page begins (tools/tree/tree.c).
const CHROMIUM_PAGE: &[u8] = b"a Chromium or Electron window shows its page in the tree only when";

fn first_line(v: &[u8]) -> Vec<u8> {
    v.split(|&c| c == b'\n').next().unwrap_or_default().to_vec()
}

/// What `read` read: omabox-tree's status, its words (stderr, each line's prefix off) and, when
/// captured, its output; the window or layer it read, as said in a message, and the window (its
/// box_windows object; empty for a layer).
pub struct Reading {
    pub rc: i32,
    /// Whether the window or layer was read to its end (#603). A read cut short (its deadline, the
    /// node limit, an app that stopped answering) does not hold everything: what it lacks is not
    /// known to be gone. `why` says it in words, for people.
    pub whole: bool,
    /// --find's: the texts too long to be looked through to their end, said (#671), or that the box's
    /// helper is an older one, which looks through none past its 4000th character. Not `whole`'s
    /// matter: every read of that window has them, so a --gone waiting for one without never ends.
    pub long: Option<Vec<u8>>,
    pub why: Vec<u8>,
    pub out: Vec<u8>,
    pub what: Vec<u8>,
    pub win: Vec<u8>,
    layered: bool,
    l: Vec<u8>,
    lys: Vec<u8>,
}

impl Reading {
    /// The layer read (its LAYER_LIST_JQ object: namespace, address, pid...); empty for a window.
    pub fn layer(&self) -> &[u8] {
        &self.l
    }
}

/// omabox-tree with TARGS on the window SELS picks (none: the active one) or the layer LAYER: its
/// output on stdout, or in Read's `out` when CAPTURE. CMD names the command in what it says. A read
/// may take 30 s (then 124).
pub fn read(
    ctx: &mut Ctx,
    cmd: &str,
    sels: &[Vec<u8>],
    layer: &[u8],
    targs: Vec<Vec<u8>>,
    capture: bool,
) -> Res<Reading> {
    read_within(ctx, cmd, sels, layer, targs, capture, b"30")
}

/// read, the tool given SECS (`timeout`'s duration) instead of 30 s: a wait's time left (#319).
pub fn read_within(
    ctx: &mut Ctx,
    cmd: &str,
    sels: &[Vec<u8>],
    layer: &[u8],
    targs: Vec<Vec<u8>>,
    capture: bool,
    secs: &[u8],
) -> Res<Reading> {
    let finding = targs.iter().any(|a| a == b"--find");
    let (what, rc, mut err, path, l, lys, win, out);
    let mut twinned = false;
    if !layer.is_empty() {
        lys = strip_nl(&hypr_json(ctx, &["layers"])?);
        l = layer_select(ctx, &lys, layer)?;
        what = cat!("layer ", layer_desc(&l));
        win = Vec::new();
        let (f, p) = shell::mktemp()?;
        (rc, out) = captured(capture, || layer_read(ctx, &l, &lys, &f, &targs, secs))?;
        (err, path) = (f, p);
    } else {
        (l, lys) = (Vec::new(), Vec::new());
        let wins = box_windows(ctx, None)?;
        if sels.is_empty() && jq_length(&wins) == b"0" {
            say(cat!(
                cmd,
                ": the box has no window; the shell's bar, panels and menus are layers: ",
                cmd,
                " --layer NAMESPACE (omabox hyprctl layers)"
            ));
            return Err(Exit(2));
        }
        let active = [b"active".to_vec()];
        let w = win_select(ctx, &wins, if sels.is_empty() { &active } else { sels })?;
        crate::win::win_not_stopped(ctx, cmd, &w)?;
        let pid = jq_r(".pid", &w);
        let title = jq_r(".title", &w);
        let size = jq_r(crate::jqprog::WIN_SIZE_JQ, &w);
        what = win_desc(&w);
        if !shell::re_match("^[1-9][0-9]*$", &pid) {
            return Err(ctx.die(cat!(
                cmd,
                ": window ",
                what,
                " has no pid to find its app by (",
                pid,
                ")"
            )));
        }
        // Its app's other windows of its size: its only frame stands for it only when there are none
        // (#302). And those of its title (#700), which one frame's name does not tell from it: given
        // only when there are some, a box from before having a helper that does not know the option.
        let (twins, peers) = mates(&wins, &w);
        let (f, p) = shell::mktemp()?;
        let mut argv: Vec<Vec<u8>> = vec![
            b"/usr/bin/timeout".to_vec(),
            secs.to_vec(),
            BOX_TREE.as_bytes().to_vec(),
            b"--pid".to_vec(),
            pid,
            b"--title".to_vec(),
            title,
            b"--size".to_vec(),
            size,
            b"--twins".to_vec(),
            twins,
            // (#542: the tool's own deadline, inside timeout's, so a slow read keeps what it read)
            b"--deadline-ms".to_vec(),
            deadline_ms(secs).to_string().into_bytes(),
        ];
        let it: &[u8] = if jq_r(".active", &w) == b"true" {
            b"yes"
        } else {
            b"no"
        };
        argv.extend([b"--active".to_vec(), it.to_vec()]);
        twinned = !peers.is_empty();
        if twinned {
            argv.extend([
                b"--peers".to_vec(),
                peers,
                b"--address".to_vec(),
                jq_r(".address", &w),
            ]);
        }
        argv.extend(targs);
        (rc, out) = captured(capture, || box_sys_err(ctx, &argv, f.as_raw_fd()))?;
        (err, path, win) = (f, p, w);
    }
    // (127: timeout found nothing to run)
    if rc == 127 && !has_helper(ctx)? {
        let _ = std::fs::remove_file(shell::path(&path));
        return Err(ctx.die(cat!(
            cmd,
            ": box '",
            ctx.name,
            "' has no ",
            BOX_TREE,
            " (started by an omabox without it): omabox down ",
            ctx.name,
            ", then up again"
        )));
    }
    // `why=$(sed 's/^omabox-tree: //' "$err"); rm -f "$err"`
    let mut text = Vec::new();
    let _ = err.rewind();
    let _ = err.read_to_end(&mut text);
    let words = tool_words(&text);
    let whole = crate::controls::walk_whole(&words);
    let (mut why, long) = said(&words, rc == 1 && finding, &ctx.name);
    if rc == 6 && why.ends_with(FOCUS_FIRST) {
        let addr = jq_r(".address", &win);
        why = cat!(
            why,
            ": omabox hyprctl -b ",
            ctx.name,
            " dispatch 'hl.dsp.focus({ window = \"address:",
            addr,
            "\" })'"
        );
    } else if rc == 2 && twinned && why.starts_with(b"usage:") {
        why = cat!(
            "the box was started by an older omabox, whose tree does not tell windows of one title apart: omabox down ",
            ctx.name,
            ", then up again"
        );
    }
    let _ = std::fs::remove_file(shell::path(&path));
    Ok(Reading {
        rc,
        whole,
        long,
        why,
        out,
        what,
        win,
        layered: !layer.is_empty(),
        l,
        lys,
    })
}

/// Whether the box has omabox-tree.
fn has_helper(ctx: &Ctx) -> Res<bool> {
    let test = [b"test".to_vec(), b"-x".to_vec(), BOX_TREE.into()];
    let t = on_box(ctx, &test, false, Out::Inherit, ErrTo::Null).or_exit()?;
    Ok(t.rc == 0)
}

/// Of WINS (box_windows'), window W's app's other windows: how many have its size, and those with its
/// title, "WxH" each, "*" after the active one.
fn mates(wins: &[u8], w: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let of = |j: &[u8]| serde_json::from_slice::<Value>(j).unwrap_or_default();
    let (wins, w) = (of(wins), of(w));
    let others: Vec<&Value> = wins
        .as_array()
        .into_iter()
        .flatten()
        .filter(|o| o["pid"] == w["pid"] && o["address"] != w["address"])
        .collect();
    let twins = others.iter().filter(|o| o["size"] == w["size"]).count();
    let peers: Vec<String> = others
        .iter()
        .filter(|o| o["title"] == w["title"])
        .map(|o| {
            let star = if o["active"] == true { "*" } else { "" };
            format!("{}x{}{star}", o["size"][0], o["size"][1])
        })
        .collect();
    (twins.to_string().into_bytes(), peers.join(" ").into_bytes())
}

/// How omabox-tree ends its words when a focus would tell the window from its twins (#700).
const FOCUS_FIRST: &[u8] = b": focus the window first";

/// The flag that has a Chromium or Electron app export its page to the accessibility bus.
pub const A11Y_FLAG: &[u8] = b"--force-renderer-accessibility";

/// Before `run` starts CMD in a box that is up (#551): a command with --force-renderer-accessibility
/// asks for a tree, so the box's accessibility bus is turned on first (IsEnabled, as the first `tree`
/// does): a Chromium started while it is off never joins it, flag or not. A box nobody asks keeps it
/// off (finding 317). Quiet, and nothing when the box has no omabox-tree or no bus.
pub fn bus_on_for(ctx: &mut Ctx, cmd: &[Vec<u8>]) {
    if !cmd.iter().any(|w| crate::exit::contains(w, A11Y_FLAG)) {
        return;
    }
    let _ = crate::layer::box_sys_out(ctx, &[BOX_TREE.as_bytes().to_vec(), b"--bus-on".to_vec()]);
}

/// The tool's own deadline for a read given SECS (`timeout`'s duration, #542): three quarters of it,
/// so a read cut there, and a call the app takes its quarter to refuse, end before timeout kills it
/// with nothing kept; 30 s when SECS does not read.
pub fn deadline_ms(secs: &[u8]) -> u64 {
    let s: f64 = String::from_utf8_lossy(secs).parse().unwrap_or(30.0);
    (s.max(0.2) * 750.0) as u64
}

/// F's result, and what it wrote on stdout when CAPTURE (else it goes to ours).
fn captured(capture: bool, f: impl FnOnce() -> Res<i32>) -> Res<(i32, Vec<u8>)> {
    if !capture {
        return Ok((f()?, Vec::new()));
    }
    let (mut file, p) = shell::mktemp()?;
    let rc = {
        let _o = Redir::to(1, file.as_raw_fd());
        f()
    };
    let mut out = Vec::new();
    let _ = file.rewind();
    let _ = file.read_to_end(&mut out);
    let _ = std::fs::remove_file(shell::path(&p));
    Ok((rc?, out))
}

/// What a read that failed (R's status, not 0 or 1) says: CMD's error, its exit code.
pub fn fail(ctx: &mut Ctx, cmd: &str, r: &Reading) -> Res<()> {
    let (n, what, why) = (ctx.name.clone(), &r.what, &r.why);
    match r.rc {
        3 if !r.layered && jq_r(".class", &r.win) == crate::anr::DIALOG_CLASS.as_bytes() => {
            // Hyprland's own dialog (#487, finding 784), not an app on AccessKit: what it is, the
            // app it is up for when that is a hang.
            let addr = jq_r(".address", &r.win);
            let hs: Vec<_> = crate::anr::hangs(ctx)
                .into_iter()
                .filter(|h| h.dialog == addr)
                .collect();
            if hs.is_empty() {
                say(cat!(
                    cmd,
                    ": ",
                    what,
                    ": Hyprland's own dialog (hyprland-dialog), which has no accessibility tree: look with a shot (shot --window ",
                    addr,
                    ")"
                ));
            } else {
                say(cat!(
                    cmd,
                    ": ",
                    what,
                    ": Hyprland's not-responding dialog: ",
                    crate::anr::words(&hs),
                    ". The dialog has no accessibility tree (its buttons: Terminate, Wait; look with a shot); it closes by itself once the app answers again"
                ));
            }
            Err(Exit(1))
        }
        3 => {
            say(cat!(cmd, ": ", what, ": ", why));
            if r.layered {
                layer_qs_note(ctx, &r.l);
            } else {
                say(
                    "GTK, Qt, WebKitGTK and egui/winit (AccessKit) apps have one; Chromium and Electron only when started with --force-renderer-accessibility; terminals (foot) have none: look with a shot (shot --window SEL). The shell's bar, panels and menus are layers: tree --layer NAMESPACE",
                );
            }
            Err(Exit(1))
        }
        5 | 7 => {
            say(cat!(cmd, ": ", what, ": ", why));
            Err(Exit(1))
        }
        6 => {
            if r.layered {
                say(cat!(
                    cmd,
                    ": ",
                    what,
                    ": ",
                    why,
                    "; the layers of that pid and size:"
                ));
                layer_lines(&layer_tied(&r.l, &r.lys));
            } else {
                say(cat!(cmd, ": ", what, ": ", why));
            }
            Err(Exit(1))
        }
        4 => {
            let w: &[u8] = if why.is_empty() {
                b"no accessibility bus"
            } else {
                why
            };
            Err(ctx.die(cat!(
                cmd,
                ": ",
                w,
                " (a box started by an omabox before 0.5.3, or with --env ATSPI_DBUS_IMPLEMENTATION=dbus-broker: omabox down ",
                n,
                ", then up again)"
            )))
        }
        124 => Err(ctx.die(cat!(
            cmd,
            ": ",
            what,
            " did not answer in 30 s (busy or hung?)"
        ))),
        _ => {
            if !box_alive(ctx)? {
                return Err(ctx.die(cat!(cmd, ": box '", n, "' went down")));
            }
            let w = if why.is_empty() {
                Vec::new()
            } else {
                cat!(": ", why)
            };
            Err(ctx.die(cat!(
                cmd,
                ": reading the tree failed",
                w,
                " (status ",
                r.rc.to_string(),
                ")"
            )))
        }
    }
}

/// Reading's `why` and `long` from the helper's WORDS (tool_words), box NAME's; NOT_FOUND: a --find
/// that found nothing.
fn said(words: &[u8], not_found: bool, name: &[u8]) -> (Vec<u8>, Option<Vec<u8>>) {
    let why = crate::controls::why_words(words);
    match long_words(words) {
        None if not_found && !crate::controls::looks_to_the_end(words) => {
            let l = old_helper(name);
            (cat!(why, "\n", l), Some(l))
        }
        long => (why, long),
    }
}

/// What a --find that found nothing says in box NAME, whose helper is from before #671.
fn old_helper(name: &[u8]) -> Vec<u8> {
    cat!(
        "only the first 4000 characters of each text were looked through: box '",
        name,
        "' was started by an older omabox (omabox down ",
        name,
        ", then up again)"
    )
}

/// The helper's line on texts --find did not look through to their end, among its WORDS (tool_words):
/// `1 long text not looked through ...`. The line before it quotes what was looked for, so only a line
/// that begins so counts.
fn long_words(words: &[u8]) -> Option<Vec<u8>> {
    words
        .split(|&c| c == b'\n')
        .find(|l| {
            let rest = &l[l.iter().take_while(|c| c.is_ascii_digit()).count()..];
            rest.len() < l.len()
                && (rest.starts_with(b" long text not looked through ")
                    || rest.starts_with(b" long texts not looked through "))
        })
        .map(<[u8]>::to_vec)
}

/// `$(sed 's/^omabox-tree: //' FILE)`: the tool's words, each line's own prefix off.
fn tool_words(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut lines: Vec<&[u8]> = text.split(|&c| c == b'\n').collect();
    if lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    for l in lines {
        out.extend_from_slice(l.strip_prefix(b"omabox-tree: ").unwrap_or(l));
        out.push(b'\n');
    }
    shell::subst(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mates_of_a_window() {
        let wins = br#"[
            {"pid":7,"address":"0x1","title":"a","size":[4,3],"active":false},
            {"pid":7,"address":"0x2","title":"a","size":[4,3],"active":true},
            {"pid":7,"address":"0x3","title":"a","size":[5,3],"active":false},
            {"pid":7,"address":"0x4","title":"b","size":[4,3],"active":false},
            {"pid":8,"address":"0x5","title":"a","size":[4,3],"active":false}]"#;
        let of = |w: &[u8]| {
            let (t, p) = mates(wins, w);
            String::from_utf8(cat!(t, " / ", p)).unwrap()
        };
        let w = br#"{"pid":7,"address":"0x1","title":"a","size":[4,3]}"#;
        assert_eq!(of(w), "2 / 4x3* 5x3");
        assert_eq!(
            of(br#"{"pid":9,"address":"0x6","title":"a","size":[4,3]}"#),
            "0 / "
        );
    }

    #[test]
    fn long_texts_line() {
        let l = b"2 long texts not looked through to the end (--find looks through 8 characters of them)";
        let w = |v: &[u8]| {
            cat!(
                "nothing in the window holds \"x\" (3 lines)\n",
                v,
                "\nread: cut"
            )
        };
        assert_eq!(long_words(&w(l)), Some(l.to_vec()));
        assert!(long_words(&w(b"1 long text not looked through to the end")).is_some());
        assert_eq!(
            long_words(b"nothing in the window holds \"1 long text not looked through \""),
            None
        );
        assert_eq!(
            long_words(b" long text not looked through to the end"),
            None
        );
        assert_eq!(long_words(b""), None);
        // (not a read cut short: a --gone takes it, #671)
        assert!(crate::controls::walk_whole(l));
    }

    #[test]
    fn reads_that_show_no_absence() {
        let by = |why: &str| {
            let words = tool_words(why.as_bytes());
            let (why, long) = said(&words, true, b"b");
            Reading {
                rc: 1,
                whole: crate::controls::walk_whole(&words),
                long,
                why,
                out: Vec::new(),
                what: Vec::new(),
                win: Vec::new(),
                layered: false,
                l: Vec::new(),
                lys: Vec::new(),
            }
        };
        let r = |why: &str| by(&format!("{why}omabox-tree: find: to the end\n"));
        let how = |why: &str| not_whole(&r(why)).map(|(p, _)| p);
        // (a box from an omabox of before #671: its helper may have left a text's end out, and the same
        // words show no absence)
        let old = by("omabox-tree: nothing in the window holds \"x\" (12 lines)\n");
        let (part, why) = not_whole(&old).unwrap();
        assert_eq!(part, "part");
        assert!(why.starts_with(b"only the first 4000 characters of each text were looked through: box 'b' was started by an older omabox"));
        assert!(old.whole && old.why.ends_with(&why));
        assert_eq!(
            how("omabox-tree: nothing in the window holds \"x\" (12 lines)\n"),
            None
        );
        // (what was looked for is quoted: none of its words count)
        assert_eq!(
            how("omabox-tree: nothing in the window holds \"a (1 lines)\" (12 lines)\n"),
            None
        );
        assert_eq!(
            how("omabox-tree: nothing in the window holds \"x\" (1 lines)\n"),
            Some("none")
        );
        assert_eq!(
            how(
                "omabox-tree: a Chromium or Electron window shows its page in the tree only when started with --force-renderer-accessibility\nomabox-tree: nothing in the window holds \"x\" (3 lines)\n"
            ),
            Some("none")
        );
        assert_eq!(
            how(
                "omabox-tree: stopped at 4000 nodes (or 500 children of one)\nomabox-tree: nothing in the part of the window read holds \"x\" (900 lines)\nomabox-tree: read: cut\n"
            ),
            Some("part")
        );
        assert_eq!(
            how(
                "omabox-tree: nothing in the window holds \"x\" (9 lines)\nomabox-tree: 1 long text not looked through to the end (--find looks through 8 characters of them)\n"
            ),
            Some("part")
        );
        assert_eq!(
            how("omabox-tree: nothing in the window holds \"x\ny\" (1 lines)\n"),
            Some("none")
        );
        // (the note is the tool's, in these words)
        let c = include_str!("../../../../tools/tree/tree.c")
            .replace("\"\n                        \"", "");
        assert!(c.contains(std::str::from_utf8(CHROMIUM_PAGE).unwrap()));
        assert!(c.contains(" holds \\\"%s\\\" (%d lines)"));
        assert!(c.contains("\"omabox-tree: find: to the end\\n\""));
    }

    #[test]
    fn tool_prefix_off_each_line() {
        assert_eq!(
            tool_words(b"omabox-tree: a\nb omabox-tree: c\nomabox-tree: d\n\n"),
            b"a\nb omabox-tree: c\nd".to_vec()
        );
    }
}
