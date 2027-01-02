//! shot's words read (design-6, #530): every option of cmd_opts("shot") in one `Opts`, and the
//! refusals that need no box, in the order shot has always made them.

use super::*;
use crate::grid::Span;

/// What shot was asked: every option, as given or as its value reads. What it means against the box
/// (the region, the window, the layer, the scale) is resolve's.
#[derive(Default, Debug, PartialEq)]
pub(super) struct Opts {
    /// -b NAME
    pub name: Vec<u8>,
    /// -o FILE, or FILE
    pub out: Vec<u8>,
    pub nopointer: bool,
    pub json: bool,
    /// --to-fd N: a jailed caller's file (relay_shot), said as --as NAME.
    pub tofd: Vec<u8>,
    pub as_: Vec<u8>,
    /// -g as given (#478's refusal names it), and read: "X Y W H" as its words.
    pub geom: Vec<u8>,
    pub g: Option<[Vec<u8>; 4]>,
    /// --window SEL and --active, each.
    pub sels: Vec<Vec<u8>>,
    /// --monitor: the monitor cropped to (#122); with --layer it is `lmon` instead, which of one
    /// namespace's layers (as in `wait layer`), and this is empty.
    pub monitor: Vec<u8>,
    pub lmon: Vec<u8>,
    /// --layer SEL (#473)
    pub lsel: Vec<u8>,
    /// --fit N, or the shot-fit setting's where --fit could go; empty: none (0 or off).
    pub fit: Vec<u8>,
    /// --fit was given (--cell leaves a given one as it is).
    pub fit_given: bool,
    /// --zoom N, 2-16
    pub zoom: Vec<u8>,
    /// --grid N, --cell C3[:D3]
    pub grid: Option<i64>,
    pub cell: Option<Span>,
    /// --sizes, the window's sizes to shoot (#675); empty: none asked.
    pub sizes: Vec<(u32, u32)>,
    /// --cols N, the pictures a row of --sheet (#692).
    pub cols: Option<usize>,
    /// --burst N, 2-200, and what goes with it: --every (ms; 0 back to back), --sheet, --diff,
    /// --after's action.
    pub burst: Option<i64>,
    pub every: Option<i64>,
    pub sheet: bool,
    pub diff: bool,
    pub after: Vec<Vec<u8>>,
    /// --changed, or --since FILE (which is --changed against that shot); --ignore's regions.
    pub changed: bool,
    pub since: Vec<u8>,
    pub masks: Vec<Vec<u8>>,
}

/// What parse asks the host: whether ImageMagick's magick is there, and the shot-fit setting.
pub(super) struct Host<'a> {
    pub magick: &'a dyn Fn() -> bool,
    pub fit: &'a dyn Fn() -> Result<Vec<u8>, ()>,
}

/// This machine's.
pub(super) fn host_here() -> Host<'static> {
    Host {
        magick: &|| on_path("magick"),
        fit: &shot_fit_default,
    }
}

/// --fit's value, for CMD: the longest side in pixels, 0 for full size.
pub fn fit_arg(ctx: &Ctx, cmd: &str, v: &[u8]) -> Res<Vec<u8>> {
    if !shell::re_match("^(0|[1-9][0-9]{1,4})$", v) {
        return Err(ctx.die(cat!(
            cmd,
            ": --fit takes the longest side in pixels (10-99999; 0: full size), got ",
            v
        )));
    }
    Ok(v.to_vec())
}

/// shot's words to its options, refusing what needs no box: a value that is none of its forms, and
/// options that do not go together. The command line is read at the end (ctx.parsed): what is
/// refused from there exits 1.
pub(super) fn parse(ctx: &mut Ctx, args: &[Vec<u8>], host: &Host) -> Res<Opts> {
    let mut o = Opts::default();
    let mut masks_st = Settle::default();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let v = args.get(i + 1);
        let val = || args[i + 1].clone();
        match a.as_slice() {
            b"-b" | b"--box" => {
                optarg(ctx, a, v)?;
                o.name = val();
                i += 1;
            }
            b"-o" | b"--output" => {
                optarg(ctx, a, v)?;
                two_files(ctx, "shot", &o.out, &val())?;
                o.out = val();
                i += 1;
            }
            b"--no-pointer" => o.nopointer = true,
            b"--json" => o.json = true,
            // A jailed caller's omabox (relay_shot): the image goes to its file, passed as fd N.
            b"--to-fd" => {
                optarg(ctx, a, v)?;
                if !shell::re_match("^[3-9]$", &val()) {
                    return Err(ctx.die(cat!("shot: --to-fd takes 3-9, got ", val())));
                }
                o.tofd = val();
                i += 1;
            }
            b"--as" => {
                optarg(ctx, a, v)?;
                o.as_ = val();
                i += 1;
            }
            b"-g" => {
                optarg(ctx, a, v)?;
                o.geom = val();
                i += 1;
            }
            b"-w" | b"--window" => {
                optarg(ctx, a, v)?;
                o.sels.push(val());
                i += 1;
            }
            b"--active" => o.sels.push(b"active".to_vec()),
            b"--monitor" => {
                optarg(ctx, a, v)?;
                if !shell::re_match("^[A-Za-z0-9_-]{1,32}$", &val()) {
                    return Err(ctx.die(cat!(
                        "shot: --monitor takes a monitor's name (omabox monitor list), got ",
                        val()
                    )));
                }
                o.monitor = val();
                i += 1;
            }
            b"--fit" => {
                optarg(ctx, a, v)?;
                o.fit = fit_arg(ctx, "shot", &val())?;
                o.fit_given = true;
                i += 1;
            }
            b"--grid" => {
                optarg(ctx, a, v)?;
                let Some(gn) = crate::grid::n_arg(&val()) else {
                    return Err(ctx.die(cat!(
                        "shot: --grid takes the cells a side, 2-26 (columns A-Z), got ",
                        val()
                    )));
                };
                o.grid = Some(gn);
                i += 1;
            }
            b"--cell" => {
                optarg(ctx, a, v)?;
                let Some(c) = crate::grid::cell_arg(&val()) else {
                    return Err(ctx.die(cat!(
                        "shot: --cell takes a cell of the grid, like C3 (column letter, row number), or C3:D3 for the cells a line cuts a target between, got ",
                        val()
                    )));
                };
                o.cell = Some(c);
                i += 1;
            }
            b"--zoom" => {
                optarg(ctx, a, v)?;
                if !shell::re_match("^([2-9]|1[0-6])$", &val()) {
                    return Err(ctx.die(cat!(
                        "shot: --zoom takes 2-16 (each pixel N x N), got ",
                        val()
                    )));
                }
                o.zoom = val();
                i += 1;
            }
            b"--burst" => {
                optarg(ctx, a, v)?;
                let n = Some(val())
                    .filter(|v| shell::re_match("^([2-9]|[1-9][0-9]|1[0-9][0-9]|200)$", v))
                    .and_then(|v| dec(&v));
                if n.is_none() {
                    return Err(ctx.die(cat!("shot: --burst takes 2-200 frames, got ", val())));
                }
                o.burst = n;
                i += 1;
            }
            // --every 0: back to back (#191, finding 249: 100 ms apart by default).
            b"--every" => {
                optarg(ctx, a, v)?;
                if shell::re_match("^0+(ms|s)?$", &val()) {
                    o.every = Some(0);
                } else {
                    match ms_duration(&val()) {
                        Some(e) if e <= 60_000 => o.every = Some(e),
                        _ => {
                            return Err(ctx.die(cat!(
                                "shot: --every takes a duration up to 60s, like 100ms (0: back to back), got ",
                                val()
                            )));
                        }
                    }
                }
                i += 1;
            }
            b"--sizes" => {
                optarg(ctx, a, v)?;
                o.sizes = super::sizes::sizes_arg(ctx, &val())?;
                i += 1;
            }
            b"--sheet" => o.sheet = true,
            b"--cols" => {
                optarg(ctx, a, v)?;
                o.cols = Some(crate::cmd::sheet::cols_arg(ctx, "shot", &val())?);
                i += 1;
            }
            b"--diff" => o.diff = true,
            b"--changed" => o.changed = true,
            b"--since" => {
                optarg(ctx, a, v)?;
                o.since = val();
                o.changed = true;
                i += 1;
            }
            b"--ignore" => {
                optarg(ctx, a, v)?;
                let m = masks_st.mask_arg(ctx, &val())?;
                o.masks.push(m);
                i += 1;
            }
            b"--after" => {
                if !(v.is_some_and(|v| v == b"--") && args.len() >= i + 3) {
                    return Err(ctx.die(
                        "shot: --after -- ACTION... (an omabox command: keys super+space, click X Y, run -d -- CMD)",
                    ));
                }
                o.after = args[i + 2..].to_vec();
                break;
            }
            // (#473) a layer surface's rectangle, as -g would take it
            b"-l" | b"--layer" => {
                optarg(ctx, a, v)?;
                o.lsel = val();
                i += 1;
            }
            w if w.starts_with(b"-") => return Err(unknown_opt(ctx, "shot", a)),
            w => {
                two_files(ctx, "shot", &o.out, w)?;
                o.out = w.to_vec();
            }
        }
        i += 1;
    }
    together(ctx, &mut o, host)?;
    ctx.parsed();
    Ok(o)
}

/// The options against each other, in the order shot has always refused them; magick looked for
/// where an option needs it (a missing one is a failure, 1, not a usage error).
fn together(ctx: &mut Ctx, o: &mut Opts, host: &Host) -> Res<()> {
    // --layer (#473): its rectangle of the screen; --monitor picks among one namespace's layers, as
    // in `wait layer`, instead of cropping to that monitor.
    if !o.lsel.is_empty() {
        if !o.sels.is_empty() {
            return Err(ctx.die("shot: --window or --layer, not both"));
        }
        // (refused once the layer is found, #478: with the -g its rectangle would be)
        o.lmon = std::mem::take(&mut o.monitor);
    }
    if !o.geom.is_empty() {
        match geom_parse(&o.geom) {
            Some(g) => o.g = Some(g),
            None => {
                return Err(ctx.die(cat!("shot: -g is \"X,Y WxH\" (or X,Y,W,H), got ", o.geom)));
            }
        }
    }
    // No --fit: the shot-fit setting's (or $OMABOX_SHOT_FIT's), wherever --fit could go.
    if o.fit.is_empty() && !o.changed && o.zoom.is_empty() {
        o.fit = (host.fit)().map_err(|()| ctx.refused())?;
    }
    if o.fit == b"0" {
        o.fit.clear();
    }
    if !o.sizes.is_empty() {
        sizes_alone(ctx, o)?;
    } else if o.burst.is_some() {
        burst_after(ctx, o)?;
    } else if !(o.every.is_none() && !o.sheet && !o.diff && o.after.is_empty()) {
        return Err(ctx.die("shot: --every, --sheet, --diff and --after go with --burst N (--sheet with --sizes too)"));
    }
    if o.cols.is_some() && !o.sheet {
        return Err(ctx.die("shot: --cols goes with --sheet"));
    }
    // --changed (#145, finding 243): the whole window or screen is compared, and the crop is its own.
    if o.changed {
        if o.g.is_some()
            || !o.monitor.is_empty()
            || !o.zoom.is_empty()
            || !o.fit.is_empty()
            || o.burst.is_some()
        {
            return Err(ctx.die(
                "shot: --changed crops by itself: not with -g, --monitor, --zoom, --fit or --burst",
            ));
        }
        if !(host.magick)() {
            ctx.parsed();
            return Err(ctx.die(
                "shot: --changed needs ImageMagick's magick (package imagemagick, part of Omarchy)",
            ));
        }
    } else if !o.masks.is_empty() {
        return Err(ctx.die("shot: --ignore goes with --changed (and wait still)"));
    }
    // --zoom (#133): a small crop with each pixel N x N (ImageMagick's -scale repeats pixels).
    if !o.zoom.is_empty() {
        if !o.fit.is_empty() {
            return Err(ctx.die("shot: --zoom or --fit, not both"));
        }
        if o.g.is_none() && o.cell.is_none() && o.lsel.is_empty() {
            return Err(ctx.die(
                "shot: --zoom goes with -g or --layer, a small crop (shot -g \"X,Y 40x30\" --zoom 8)",
            ));
        }
        if !(host.magick)() {
            ctx.parsed();
            return Err(ctx.die(
                "shot: --zoom needs ImageMagick's magick (package imagemagick, part of Omarchy)",
            ));
        }
    }
    // --grid (#268, finding 620): drawn on the image by ImageMagick; --cell a cell of it, closer.
    if let Some(gn) = o.grid {
        if o.burst.is_some() || o.changed {
            return Err(
                ctx.die("shot: --grid goes with one shot, not --burst or --changed (--since)")
            );
        }
        if let Some(c) = &o.cell
            && !c.fits(gn)
        {
            return Err(ctx.die(cat!("shot: --cell ", crate::grid::past(c, gn))));
        }
        if !(host.magick)() {
            ctx.parsed();
            return Err(ctx.die(
                "shot: --grid needs ImageMagick's magick (package imagemagick, part of Omarchy)",
            ));
        }
    } else if o.cell.is_some() {
        return Err(ctx.die(
            "shot: --cell goes with --grid N, the grid it is a cell of (shot --grid 8 --cell C3)",
        ));
    }
    Ok(())
}

/// --sizes' own refusals (#675): it is of one window, whole, and its files go in a folder.
fn sizes_alone(ctx: &Ctx, o: &Opts) -> Res<()> {
    if o.sels.is_empty() {
        return Err(ctx.die(
            "shot: --sizes goes with --window SEL (or --active), the window to size (the screen's: omabox mode)",
        ));
    }
    if o.burst.is_some() || o.every.is_some() || o.diff || !o.after.is_empty() {
        return Err(ctx.die("shot: --sizes or --burst, not both"));
    }
    if o.g.is_some()
        || !o.monitor.is_empty()
        || !o.zoom.is_empty()
        || o.grid.is_some()
        || o.cell.is_some()
        || o.changed
        || o.json
    {
        return Err(ctx.die(
            "shot: --sizes takes --window, --sheet, --cols, --fit and -o DIR: not -g, --monitor, --zoom, --grid, --changed or --json",
        ));
    }
    Ok(())
}

/// --burst's own refusals: not with --zoom or --json, and --after's action one that acts, on the
/// burst's box, reading no host file.
fn burst_after(ctx: &Ctx, o: &Opts) -> Res<()> {
    if !o.zoom.is_empty() {
        return Err(ctx.die("shot: --burst or --zoom, not both"));
    }
    if o.json {
        return Err(ctx.die(
            "shot: --json goes with one shot, not --burst (a line each frame: path and time)",
        ));
    }
    let after = &o.after;
    let first = after.first().map(Vec::as_slice).unwrap_or_default();
    if !first.is_empty() && !crate::cmd::record::acts(after) {
        let note = if first == b"tray" {
            crate::cmd::tray::LISTING_NOTE
        } else {
            ""
        };
        return Err(ctx.die(cat!(
            "shot --after: an omabox command that acts (",
            crate::cmd::record::ACTS,
            "), got ",
            first,
            note
        )));
    }
    // (Only the action's own words, before a `--`: `run -d -- grep -b x` passes its -b to grep.)
    let own: Vec<&Vec<u8>> = after.iter().take_while(|w| *w != b"--").collect();
    if own.iter().any(|w| *w == b"-b" || *w == b"--box") {
        return Err(ctx.die("shot --after: the action runs on the burst's box (no -b)"));
    }
    // shot is on the skill's allowed-tools (#338, finding 621): its action reads no host file.
    if own
        .iter()
        .any(|w| *w == b"--env-file" || w.starts_with(b"--env-file="))
    {
        return Err(ctx.die(
            "shot --after: the action takes no --env-file (a host file: start the app with it first, or --env KEY=VAL)",
        ));
    }
    Ok(())
}
