//! `omabox check run | point | diff | wants` (#252, findings 357-363): visual checks. A scenario's
//! checkpoints (shots, and with --window the window's tree) against a baseline, compared exactly in
//! the rendering users see, specks (parts under a checkpoint's speck) left out; holes (see-through
//! parts inside a surface) found on a clean box's sentinel wallpaper. Every refusal and setup error
//! exits 2 (#281): 1 is "changed"; 3 a scenario that failed, 4 no baseline. ImageMagick and
//! share/check.py do the pixels and the layout; this side runs them as bash did, word for word.

use crate::args::{optarg, unknown_opt, unknown_word};
use crate::boxes::need_box;
use crate::cat;
use crate::exit::{Ctx, Exit, Res, out, say};
use crate::jq::{self, Args};
use crate::select::select_box;
use crate::settle::{geom_parse, geom_text};
use crate::shell::{self, dec, strip_nl};
use crate::shots::png_arg;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::process::Stdio;

const CHECK_SPECK: i64 = 32;
const CHECK_GAP: &str = "12";
const CHECK_SPECK_MIN: i64 = 16;
const CHECK_SPECK_AGREED: i64 = 8;
const CHECK_CORNER: &str = "32";
const CHECK_ID_RE: &str = "^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$";
const CLEAN_WALLPAPER: &str = "#ff00ff";
const WAIT_MAX_MS: i64 = 600_000;

/// check --json's helpers (#273, audit J1), bin/omabox's CHK_JQ byte for byte.
pub const CHK_JQ: &str = r#"def regions: split("\n") | map(select(. != "") | capture("^(?<x>-?[0-9]+),(?<y>-?[0-9]+) (?<w>[0-9]+)x(?<h>[0-9]+) (?<p>[0-9]+)")
    | {x: (.x | tonumber), y: (.y | tonumber), w: (.w | tonumber), h: (.h | tonumber), pixels: (.p | tonumber)});
  def specks: if . == "" then null else split(" ") | map(tonumber) | {count: .[0], pixels: .[1], largest: (.[2] // null)} end;
  def size: if . == "" then null else split(" -> ") | {from: .[0], to: .[1]} end;
  def path: if . == "" then null else . end;"#;
/// check diff --json's object.
pub const CHK_DIFF_JQ: &str = r#"
    {result: $res, size: ($size | size), regions: ($regs | regions), specks: ($sp | specks), marked: ($marked | path),
     report: ($rep | path), report_scaled: ($rs | path)}"#;
/// check run --json's object: its result, $sum (RunSum::json, carried whole: finding 754) and its
/// checkpoints.
pub const CHK_RUN_JQ: &str = r#"
    {result: (if $rc == 0 then "same" else "changed" end)} + $sum + {checkpoints: .}"#;
/// The box of a run, for the baseline's check.json.
pub const CHK_ENV_JQ: &str = r#"first(.[] | select(.name == $n)) | {omabox: $v, hyprland: .hyprland_version, omarchy: .omarchy_version, theme,
      size, gpu: (.render.driver // null), locale: (.clean.locale // null), timezone: (.clean.timezone // null), clean}"#;
/// A baseline from another setup.
pub const CHK_SETUP_JQ: &str = r#"($a[0] // {}) as $x | ($b[0] // {}) as $y | [("omabox", "hyprland", "omarchy", "gpu", "theme", "size", "locale", "timezone")
        | select($x[.] != $y[.] and ((. != "locale" and . != "timezone") or $x[.] != null))
        | "\(.) \($x[.] // "?") -> \($y[.] // "?")"] | join(", ")"#;

mod approve;
mod compare;
mod diff;
mod holes;
mod only;
mod pixels;
mod point;
mod record;
mod run;
mod tools;

use approve::*;
use compare::*;
use diff::*;
use holes::*;
use only::*;
use pixels::*;
use point::*;
use record::*;
use run::*;
use tools::*;

pub use run::idle_duration;

// --- the command ------------------------------------------------------------------------------------

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    ctx.die_rc = Some(2);
    crate::trap::stop_on_signals();
    let mut a: &[Vec<u8>] = args;
    let mut name = Vec::new();
    if a.first().is_some_and(|x| x == b"-b" || x == b"--box") {
        optarg(ctx, &a[0], a.get(1))?;
        name = a[1].clone();
        a = &a[2..];
    }
    let sub = a.first().cloned().unwrap_or_default();
    if !a.is_empty() {
        a = &a[1..];
    }
    if !name.is_empty() && sub != b"point" {
        return Err(ctx.die(cat!(
            "check ",
            sub,
            ": -b NAME goes with check point (run starts boxes of its own, diff reads files)"
        )));
    }
    match sub.as_slice() {
        b"run" => check_run(ctx, a),
        b"point" => {
            let mut v = Vec::new();
            if !name.is_empty() {
                v.push(b"-b".to_vec());
                v.push(name);
            }
            v.extend(a.iter().cloned());
            check_point(ctx, &v)
        }
        b"diff" => check_diff(ctx, a),
        b"wants" => check_wants(ctx, a),
        b"-h" | b"--help" => crate::args::usage("check"),
        b"" => {
            crate::args::usage("check")?;
            Err(Exit(2))
        }
        _ => Err(unknown_word(
            ctx,
            "check",
            "subcommand",
            &sub,
            "(run, point, diff or wants)",
            &["run", "point", "diff", "wants"],
        )),
    }
}

/// check wants ID... (#376): whether the run the scenario is in takes any of these checkpoints (its
/// --only, in OMABOX_CHECK_ONLY; without one, every checkpoint): exit 0 yes, 1 no. A scenario skips
/// a section with it, where the time is (driving the app to a screen, not the shot).
fn check_wants(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let mut ids: Vec<Vec<u8>> = Vec::new();
    for x in args {
        match x.as_slice() {
            b"-h" | b"--help" => return crate::args::usage("check"),
            y if y.starts_with(b"-") => return Err(unknown_opt(ctx, "check wants", x)),
            y => {
                if !shell::re_match(CHECK_ID_RE, y) {
                    return Err(ctx.die(cat!(
                        "check wants: an ID is letters, digits, . _ - (64 at most, not starting with . _ -), got ",
                        y
                    )));
                }
                ids.push(y.to_vec());
            }
        }
    }
    if ids.is_empty() {
        return Err(ctx.die(
            "check wants: which checkpoints? (their IDs: if omabox check wants settings about; then ...)",
        ));
    }
    ctx.parsed();
    let only = env_only();
    if ids.iter().any(|id| wanted(&only, id)) {
        Ok(())
    } else {
        Err(Exit(1))
    }
}

fn need_magick(ctx: &Ctx) -> Res<()> {
    if crate::exec::executable_on_path(b"magick") {
        return Ok(());
    }
    Err(ctx.die("check: needs ImageMagick's magick (package imagemagick, part of Omarchy)"))
}

/// `jq -nc --arg K V ... "$CHK_JQ"PROG`: one line of check's JSON, on stdout or appended to a file.
fn chk_json(pairs: &[(&str, &[u8])], prog: &str) -> Vec<u8> {
    let mut a = Args::new(&["-nc"]);
    for (k, v) in pairs {
        a = a.kv("--arg", k, v);
    }
    a.arg(format!("{CHK_JQ}{prog}"))
        .run(None, jq::Err::Inherit)
        .out
}

#[cfg(test)]
mod tests;
