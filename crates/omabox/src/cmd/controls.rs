//! `omabox controls [-b NAME] [--window SEL | --layer SEL] [--find TEXT] [--role ROLE] [--limit N]
//! [--json]` (#597 step 2, NOTES finding 928): what can be pressed in a window, numbered, a line
//! each. omabox-tree --controls lists them in the box (step 1, finding 927); the numbers are the
//! box's (crate::controls, rule 10), kept in `<box dir>/controls.json` under `controls.lock`. A layer
//! that publishes no control lists the text the shell draws, as `tree --layer` reads it, to press
//! with the pointer (rule 13); a window that publishes nothing says so (rule 14). One outside the
//! window or its viewport is listed `(out of view)`; `--find TEXT --scroll` scrolls the one it finds
//! into view by its toolkit's scroll_to (rule 9, #597 step 5).

use crate::args::{optarg, unexpected, unknown_opt};
use crate::boxes::{lock_file, need_box, state_write};
use crate::cat;
use crate::cmd::tree::{self, Reading};
use crate::controls::{self, Control, Kind, Numbers, Win};
use crate::exit::{Ctx, Exit, Res, out, say};
use crate::select::select_box;
use crate::shell;
use crate::shellnote::shell_note;
use crate::texts::{self, Text};
use crate::win::jq_r;
use serde_json::Value;
use std::time::Duration;

/// What the command line asked.
struct Opts {
    name: Vec<u8>,
    sels: Vec<Vec<u8>>,
    layer: Vec<u8>,
    find: Option<String>,
    role: Option<String>,
    limit: Option<usize>,
    json: bool,
    scroll: bool,
}

/// The command line read; None for `--help` (said).
fn parse(ctx: &Ctx, args: &[Vec<u8>]) -> Res<Option<Opts>> {
    let mut o = Opts {
        name: Vec::new(),
        sels: Vec::new(),
        layer: Vec::new(),
        find: None,
        role: None,
        limit: None,
        json: false,
        scroll: false,
    };
    let text = |v: &[u8]| String::from_utf8_lossy(v).into_owned();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let v = args.get(i + 1);
        match a.as_slice() {
            b"-b" | b"--box" => {
                optarg(ctx, a, v)?;
                o.name = args[i + 1].clone();
                i += 1;
            }
            b"-w" | b"--window" => {
                optarg(ctx, a, v)?;
                o.sels.push(args[i + 1].clone());
                i += 1;
            }
            b"--active" => o.sels.push(b"active".to_vec()),
            b"-l" | b"--layer" => {
                optarg(ctx, a, v)?;
                o.layer = args[i + 1].clone();
                i += 1;
            }
            b"--find" => {
                optarg(ctx, a, v)?;
                o.find = Some(text(&args[i + 1]));
                i += 1;
            }
            b"--role" => {
                optarg(ctx, a, v)?;
                o.role = Some(text(&args[i + 1]));
                i += 1;
            }
            b"--limit" => {
                optarg(ctx, a, v)?;
                let n = &args[i + 1];
                if !shell::re_match("^[1-9][0-9]{0,5}$", n) {
                    return Err(ctx.usage_die(cat!("controls: --limit is 1 or more, got ", n)));
                }
                o.limit = text(n).parse().ok();
                i += 1;
            }
            b"--json" => o.json = true,
            b"--scroll" => o.scroll = true,
            b"-h" | b"--help" => {
                crate::args::usage("controls")?;
                return Ok(None);
            }
            _ if a.starts_with(b"-") => return Err(unknown_opt(ctx, "controls", a)),
            _ => {
                return Err(unexpected(
                    ctx,
                    "controls",
                    a,
                    "(the window is --window SEL, a layer --layer SEL; text to look for, --find TEXT)",
                ));
            }
        }
        i += 1;
    }
    if !o.layer.is_empty() && !o.sels.is_empty() {
        return Err(ctx.usage_die("controls: --window or --layer, not both"));
    }
    if o.scroll && o.find.is_none() {
        return Err(ctx.usage_die(
            "controls: --scroll scrolls the one control --find TEXT finds into view: give --find",
        ));
    }
    Ok(Some(o))
}

/// The way on where nothing is published: the screen and the pointer.
const NOTHING_HINT: &str = "nothing to press by name there: look with omabox shot --window SEL (or --layer SEL), press with omabox click X Y (or click --find TEXT where tree finds it)";

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let Some(o) = parse(ctx, args)? else {
        return Ok(());
    };
    select_box(ctx, &o.name)?;
    need_box(ctx)?;
    shell_note(ctx)?;
    let (r, listed) = match listing(ctx, "controls", &o.sels, &o.layer) {
        Ok(l) => l,
        Err(e) => {
            // (a window gone is noticed by any call: its numbers retired, quietly)
            let _ = retire_gone(ctx);
            return Err(e);
        }
    };
    let whole = r.whole;
    if !r.why.is_empty() {
        say(cat!("controls: ", r.why));
    }
    let w = win_of(&r);
    let (all, shown, more) = with_numbers(ctx, "controls", |nb| {
        let all = controls::renumber(nb, &w, listed, whole);
        let (s, m) = controls::shown(&all, o.find.as_deref(), o.role.as_deref(), o.limit);
        nb.printed(&s);
        let shown: Vec<controls::Numbered> = s.into_iter().cloned().collect();
        (all, shown, m)
    })?;
    if shown.is_empty() {
        let what: Vec<String> = [
            o.find.as_ref().map(|f| format!("holds \"{f}\"")),
            o.role.as_ref().map(|r| format!("is a {r}")),
        ]
        .into_iter()
        .flatten()
        .collect();
        say(cat!(
            "controls: no control in ",
            r.what,
            " ",
            what.join(" and "),
            format!(" ({} controls{})", all.len(), part_words(whole))
        ));
        return Err(Exit(1));
    }
    if o.scroll {
        return scroll(ctx, &o, &r, &shown);
    }
    if o.json {
        let items: Vec<String> = shown
            .iter()
            .map(|x| crate::json::compact(&controls::json_of(x)))
            .collect();
        out(cat!("[", items.join(",\n "), "]\n"))?;
    } else {
        let lines: Vec<String> = shown.iter().map(controls::line).collect();
        out(cat!(lines.join("\n"), "\n"))?;
    }
    if more > 0 {
        say(format!(
            "controls: {more} more past --limit {}",
            o.limit.unwrap_or_default()
        ));
    }
    Ok(())
}

/// `--find TEXT --scroll` (rule 9): the one control SHOWN holds, scrolled into view by the helper's
/// `--act scroll` (the toolkit's scroll_to), then listed again: its line, in view, on stdout. Several
/// found: listed, exit 3 (as `press` says several); the toolkit's scroll_to refusing or not moving it:
/// exit 1 in the helper's words, which name `omabox scroll`.
fn scroll(ctx: &mut Ctx, o: &Opts, r: &Reading, shown: &[controls::Numbered]) -> Res<()> {
    use std::io::Write;
    if shown.len() > 1 {
        say(format!(
            "controls: --scroll: {} found {} controls: narrow --find (or --role) to one:",
            controls::quote(o.find.as_deref().unwrap_or_default()),
            shown.len()
        ));
        let lines: Vec<String> = shown.iter().map(controls::line).collect();
        let _ = std::io::stderr().write_all(
            crate::term::plain_cap((lines.join("\n") + "\n").as_bytes(), usize::MAX).as_slice(),
        );
        return Err(Exit(3));
    }
    let t = &shown[0];
    let c = &t.c;
    if c.path.is_empty() {
        say(format!(
            "controls: {}: a text the shell draws has no accessible to scroll: use omabox scroll",
            controls::line(t)
        ));
        return Err(Exit(1));
    }
    crate::lend::refuse_input(ctx)?;
    let w = win_of(r);
    let (sels, layer) = match w.kind {
        Kind::Window => (vec![w.address.clone().into_bytes()], Vec::new()),
        Kind::Layer => (Vec::new(), format!("address:{}", w.address).into_bytes()),
    };
    let targs: Vec<Vec<u8>> = [
        "--act", "scroll", "--bus", &c.bus, "--path", &c.path, "--role", &c.role, "--name", &c.name,
    ]
    .iter()
    .map(|s| s.as_bytes().to_vec())
    .collect();
    crate::exit::input_sent();
    let a = tree::read(ctx, "controls", &sels, &layer, targs, true)?;
    let ans: serde_json::Value = serde_json::from_slice(&a.out).unwrap_or_default();
    let why = ans
        .get("why")
        .and_then(serde_json::Value::as_str)
        .map_or_else(
            || String::from_utf8_lossy(&a.why).into_owned(),
            str::to_string,
        );
    match a.rc {
        0 => {}
        1 => {
            say(format!("controls: {}: {why}", controls::line(t)));
            return Err(Exit(1));
        }
        3 if ans.get("stale").is_some() => {
            say(format!(
                "controls: {}: {why}; list again",
                controls::line(t)
            ));
            return Err(Exit(3));
        }
        _ => {
            tree::fail(ctx, "controls", &a)?;
            return Err(Exit(1));
        }
    }
    // Listed again: its line now (its number kept: the same path and role).
    let (r2, listed) = listing(ctx, "controls", &sels, &layer)?;
    let whole = r2.whole;
    let w2 = win_of(&r2);
    let now = with_numbers(ctx, "controls", |nb| {
        let all = controls::renumber(nb, &w2, listed, whole);
        let x = all.iter().find(|x| x.n == t.n).cloned();
        if let Some(x) = &x {
            nb.printed(&[x]);
        }
        x
    })?;
    let Some(now) = now else {
        say(format!(
            "controls: {}: scrolled, then not listed again: gone, or the read was cut short",
            controls::line(t)
        ));
        return Err(Exit(1));
    };
    if o.json {
        out(cat!(crate::json::compact(&controls::json_of(&now)), "\n"))?;
    } else {
        out(cat!(controls::line(&now), "\n"))?;
    }
    if !now.c.in_view {
        say("controls: scroll_to answered, and it is still out of view: use omabox scroll");
        return Err(Exit(1));
    }
    Ok(())
}

/// F on the box's numbers (`<box dir>/controls.json`), under their lock: those of windows and
/// layers gone retired first, the file written back after. CMD names the command in a refusal.
pub fn with_numbers<T>(ctx: &Ctx, cmd: &str, f: impl FnOnce(&mut Numbers) -> T) -> Res<T> {
    let live = live(ctx)?;
    let Some(_lock) = lock_file(&ctx.at("controls.lock"), Duration::from_secs(10)) else {
        return Err(ctx.die(cat!(
            cmd,
            ": the box's numbers are held by another call (10 s)"
        )));
    };
    let file = ctx.at("controls.json");
    let mut nb = Numbers::load(&std::fs::read(&file).unwrap_or_default());
    nb.retire_gone(&live);
    let t = f(&mut nb);
    if state_write(&file, &nb.to_bytes()).is_err() {
        return Err(ctx.die(cat!(
            cmd,
            ": could not write the box's numbers (controls.json)"
        )));
    }
    Ok(t)
}

/// The box's numbers as the file holds them now (read alone: what a call means by a number).
pub fn numbers_now(ctx: &Ctx) -> Numbers {
    Numbers::load(&std::fs::read(ctx.at("controls.json")).unwrap_or_default())
}

/// The numbers of the windows and layers that are gone, retired (under the file's lock).
pub fn retire_gone(ctx: &Ctx) -> Res<()> {
    let live = live(ctx)?;
    let Some(_lock) = lock_file(&ctx.at("controls.lock"), Duration::from_secs(10)) else {
        return Ok(());
    };
    let file = ctx.at("controls.json");
    let Ok(bytes) = std::fs::read(&file) else {
        return Ok(());
    };
    let mut nb = Numbers::load(&bytes);
    let was = nb.clone();
    nb.retire_gone(&live);
    if nb != was {
        let _ = state_write(&file, &nb.to_bytes());
    }
    Ok(())
}

/// What a listing is asked for beside the controls.
#[derive(Clone, Copy, Default)]
pub struct Want {
    /// The texts the walk passes over (#701), of a window.
    pub texts: bool,
    /// A window that has such texts and no control is a listing all the same (a message's).
    pub bare: bool,
}

/// The helper's controls of the window SELS picks (none: the active one) or of the layer LAYER, and
/// its read; refused (exit 1) where nothing is published. CMD names the command in what it says.
pub fn listing(
    ctx: &mut Ctx,
    cmd: &str,
    sels: &[Vec<u8>],
    layer: &[u8],
) -> Res<(Reading, Vec<Control>)> {
    listing_with(ctx, cmd, sels, layer, Want::default()).map(|(r, l, _)| (r, l))
}

/// listing, and the texts of the same read when WANT asks for them. None: not read (a layer that has
/// controls; a box whose helper is from before them). Those of a layer that has none are its controls.
pub fn listing_with(
    ctx: &mut Ctx,
    cmd: &str,
    sels: &[Vec<u8>],
    layer: &[u8],
    want: Want,
) -> Res<(Reading, Vec<Control>, Option<Vec<Text>>)> {
    let layered = !layer.is_empty();
    let mut targs = vec![b"--controls".to_vec()];
    let mut texts = want.texts && !layered;
    if texts {
        targs.push(b"--texts".to_vec());
    }
    let mut r = tree::read(ctx, cmd, sels, layer, targs, true)?;
    if texts && r.rc == 2 {
        texts = false;
        r = tree::read(ctx, cmd, sels, layer, vec![b"--controls".to_vec()], true)?;
    }
    let items = |ctx: &mut Ctx, r: Reading| {
        let (r, l) = text_listing(ctx, cmd, sels, layer, r)?;
        Ok((r, l, want.texts.then(Vec::new)))
    };
    match r.rc {
        0 => {}
        3 if layered => return items(ctx, r),
        3 => {
            let e = tree::fail(ctx, cmd, &r);
            say(cat!(cmd, ": ", NOTHING_HINT));
            return Err(e.err().unwrap_or(Exit(1)));
        }
        _ => {
            tree::fail(ctx, cmd, &r)?;
            return Err(Exit(1));
        }
    }
    let read = if texts {
        texts::parse(&r.out).map(|(l, t)| (l, Some(t)))
    } else {
        controls::parse(&r.out).map(|l| (l, None))
    };
    let (listed, said) = match read {
        Ok(l) => l,
        Err(e) => {
            return Err(ctx.die(cat!(
                cmd,
                ": ",
                r.what,
                ": the helper's listing did not read (",
                e,
                ")"
            )));
        }
    };
    let words = |t: &Vec<Text>| t.iter().any(|t| !t.is_title());
    if !listed.is_empty() || (want.bare && said.as_ref().is_some_and(words)) {
        return Ok((r, listed, said));
    }
    if layered {
        return items(ctx, r);
    }
    say(cat!(
        cmd,
        ": ",
        r.what,
        ": publishes no controls",
        part_words(r.whole)
    ));
    if !r.why.is_empty() {
        say(cat!(cmd, ": ", r.why));
    }
    say(cat!(cmd, ": ", NOTHING_HINT));
    Err(Exit(1))
}

/// Rule 13: a layer that publishes no control (the Omarchy shell's frames), its text items as `tree
/// --layer` reads them, each a `text item` to press with the pointer. FIRST is the read that found
/// no control.
fn text_listing(
    ctx: &mut Ctx,
    cmd: &str,
    sels: &[Vec<u8>],
    layer: &[u8],
    first: Reading,
) -> Res<(Reading, Vec<Control>)> {
    let r = tree::read(ctx, cmd, sels, layer, vec![b"--json".to_vec()], true)?;
    if r.rc != 0 {
        let e = tree::fail(ctx, cmd, &r);
        say(cat!(cmd, ": ", NOTHING_HINT));
        return Err(e.err().unwrap_or(Exit(1)));
    }
    let items = controls::text_items(&r.out);
    if items.is_empty() {
        say(cat!(
            cmd,
            ": ",
            first.what,
            ": publishes no controls, and shows no text the box can read"
        ));
        say(cat!(cmd, ": ", NOTHING_HINT));
        return Err(Exit(1));
    }
    Ok((r, items))
}

/// What a count or an absence is said of when the read was not WHOLE (#603).
pub fn part_words(whole: bool) -> &'static str {
    if whole {
        ""
    } else {
        " in the part read: the read was cut short"
    }
}

/// The window or layer R read, as its numbers are kept.
pub fn win_of(r: &Reading) -> Win {
    let s = |p: &str, j: &[u8]| String::from_utf8_lossy(&jq_r(p, j)).into_owned();
    if r.win.is_empty() {
        let l = r.layer();
        Win {
            kind: Kind::Layer,
            address: s(".address", l),
            pid: s(".pid", l).parse().unwrap_or(0),
            label: s(".namespace", l),
        }
    } else {
        Win {
            kind: Kind::Window,
            address: s(".address", &r.win),
            pid: s(".pid", &r.win).parse().unwrap_or(0),
            label: s(r#""\(.class) \(.title)""#, &r.win),
        }
    }
}

/// The box's windows and layers now, by kind and address: the numbers of any other are retired.
pub fn live(ctx: &Ctx) -> Res<Vec<(Kind, String)>> {
    let [clients, layers] = crate::hypr::hypr_all(ctx, ["clients", "layers"])?;
    Ok(places(&clients, &layers))
}

/// The address of every window of CLIENTS and every layer of LAYERS (hyprctl's lists).
fn places(clients: &[u8], layers: &[u8]) -> Vec<(Kind, String)> {
    let of = |j: &[u8]| serde_json::from_slice::<Value>(j).unwrap_or_default();
    let at = |k: Kind, v: &Value| Some((k, v.get("address")?.as_str()?.to_string()));
    let (clients, monitors) = (of(clients), of(layers));
    let windows = clients.as_array().into_iter().flatten();
    let layers = monitors
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(|m| m["levels"].as_object())
        .flat_map(|levels| levels.values())
        .filter_map(Value::as_array)
        .flatten();
    windows
        .filter_map(|w| at(Kind::Window, w))
        .chain(layers.filter_map(|l| at(Kind::Layer, l)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_of_both_lists() {
        let c = br#"[{"address":"0xa","mapped":true},{"address":"0xb"}]"#;
        let l = br#"{"M1":{"levels":{"0":[{"address":"0x1"}],"3":[{"address":"0x2"},{"address":"0x3"}]}},"M2":{"levels":{}}}"#;
        let got: Vec<String> = places(c, l)
            .into_iter()
            .map(|(k, a)| format!("{k:?} {a}"))
            .collect();
        assert_eq!(
            got.join(", "),
            "Window 0xa, Window 0xb, Layer 0x1, Layer 0x2, Layer 0x3"
        );
        assert!(places(b"[]", b"{}").is_empty());
    }
}
