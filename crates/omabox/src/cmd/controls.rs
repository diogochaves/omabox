//! `omabox controls [-b NAME] [--window SEL | --layer SEL] [--find TEXT] [--role ROLE] [--limit N]
//! [--json]` (#597 step 2, NOTES finding 928): what can be pressed in a window, numbered, a line
//! each. omabox-tree --controls lists them in the box (step 1, finding 927); the numbers are the
//! box's (crate::controls, rule 10), kept in `<box dir>/controls.json` under `controls.lock`. A layer
//! that publishes no control lists the text the shell draws, as `tree --layer` reads it, to press
//! with the pointer (rule 13); a window that publishes nothing says so (rule 14).

use crate::args::{optarg, unexpected, unknown_opt};
use crate::boxes::{lock_file, need_box, state_write};
use crate::cat;
use crate::cmd::tree::{self, Reading};
use crate::controls::{self, Control, Kind, Numbers, Win};
use crate::exit::{Ctx, Exit, Res, out, say};
use crate::hypr::hypr_json;
use crate::jq;
use crate::select::select_box;
use crate::shell;
use crate::shellnote::shell_note;
use crate::win::jq_r;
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
    let whole = controls::walk_whole(&r.why);
    let words = controls::why_words(&r.why);
    if !words.is_empty() {
        say(cat!("controls: ", words));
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
            format!(" ({} controls)", all.len())
        ));
        return Err(Exit(1));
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

/// The helper's controls of the window SELS picks (none: the active one) or of the layer LAYER, and
/// its read; refused (exit 1) where nothing is published. CMD names the command in what it says.
pub fn listing(
    ctx: &mut Ctx,
    cmd: &str,
    sels: &[Vec<u8>],
    layer: &[u8],
) -> Res<(Reading, Vec<Control>)> {
    let r = tree::read(ctx, cmd, sels, layer, vec![b"--controls".to_vec()], true)?;
    let layered = !layer.is_empty();
    match r.rc {
        0 => {}
        3 if layered => return text_listing(ctx, cmd, sels, layer, r),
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
    let listed = match controls::parse(&r.out) {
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
    if !listed.is_empty() {
        return Ok((r, listed));
    }
    if layered {
        return text_listing(ctx, cmd, sels, layer, r);
    }
    say(cat!(cmd, ": ", r.what, ": publishes no controls"));
    let words = controls::why_words(&r.why);
    if !words.is_empty() {
        say(cat!(cmd, ": ", words));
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
    let addrs = |prog: &str, json: &[u8]| -> Vec<String> {
        let t = jq::jq(&["-r", prog], Some(json), jq::Err::Null).text();
        String::from_utf8_lossy(&t)
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect()
    };
    let clients = hypr_json(ctx, &["clients"])?;
    let layers = hypr_json(ctx, &["layers"])?;
    let mut v: Vec<(Kind, String)> = addrs(".[].address", &clients)
        .into_iter()
        .map(|a| (Kind::Window, a))
        .collect();
    let lp = format!("{} | .[].address", crate::jqprog::LAYER_LIST_JQ);
    v.extend(addrs(&lp, &layers).into_iter().map(|a| (Kind::Layer, a)));
    Ok(v)
}
