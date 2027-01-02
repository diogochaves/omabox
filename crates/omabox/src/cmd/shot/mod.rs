//! `omabox shot [-b NAME] [-o FILE | FILE] [--window SEL | --active] [-g "X,Y WxH"] [--fit N | --zoom
//! N] [--no-pointer] [--json]`, with `--changed` (#145, finding 243) and `--burst N` (#132, finding
//! 212): the box's screen, a region or a window's own pixels (finding 81) as a PNG, grim in the box
//! writing to us. Every shot is recorded for `--in` (shots.tsv); a whole one is what a later
//! --changed compares with.

use crate::args::{optarg, unknown_opt};
use crate::boxes::{box_alive, need_box};
use crate::boxmeta::BoxMeta;
use crate::cat;
use crate::exec::{ErrTo, Out, dev_null, on_box};
use crate::exit::{Ctx, Exit, Res, out, say};
use crate::hypr::{hung_text, hypr_answers, hypr_json};
use crate::jail::in_jail;
use crate::jq::{self, Args};
use crate::jqprog::JQ_MON;
use crate::num::{awk_num, fixed, ms_duration, ms_s};
use crate::screen::{box_screen, extent, stamp, tsv_last, win_buf_geom, win_scale};
use crate::select::select_box;
use crate::settle::{Settle, cursor_now, cursor_rect, geom_parse, kill_tree, now_ms};
use crate::shell::{self, dec, strip_nl};
use crate::shellnote::shell_note;
use crate::shots::{
    caret_shaped, diff_box, diff_parts, fd_file, geom_clip, png_size, ratio, shot_fit_default,
    shot_path, shot_record, shot_ref_save, to_image_px, two_files, zero_note,
};
use crate::win::{box_windows, jq_r, win_desc, win_select};
use std::io::{BufRead, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::Duration;

mod burst;
mod changed;
mod opts;
mod resolve;
mod sizes;
#[cfg(test)]
mod tests;

use burst::burst_run;
use changed::changed;
pub use opts::fit_arg;
use opts::{Opts, host_here, parse};
use resolve::{Size, resolve};
use sizes::sizes_run;

pub const BOX_BURST: &str = "/opt/omabox/bin/omabox-burst";

/// `command -v NAME`: an executable file of that name on PATH.
pub fn on_path(name: &str) -> bool {
    shell::env_or_empty("PATH").split(|&c| c == b':').any(|d| {
        let d: &[u8] = if d.is_empty() { b"." } else { d };
        let p = cat!(d, "/", name);
        crate::exec::executable(&p) && shell::path(&p).is_file()
    })
}

/// `$(... | cut -c1-10)` of `date +%H%M%S-%N`: the local time to the ms, for a default name.
pub fn hms_ms() -> Vec<u8> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let t = libc::time_t::try_from(now.as_secs()).unwrap_or(0);
    // SAFETY: a zeroed tm is filled in by localtime_r from a time of ours.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    };
    format!(
        "{:02}{:02}{:02}-{:03}",
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec,
        now.subsec_millis()
    )
    .into_bytes()
}

/// shot's refusal of --layer with -g (#478: a model gave both, the layer's name and the strip its
/// first shot named): the -g alone, as given (G), and the -g the layer's own rectangle R is (for one
/// spanning its monitor, STRIP: that monitor and the strip it reserves for the bar), as commands in
/// box NAME. DESC: the layer, as layer_desc says it.
fn layer_and_g_text(
    name: &[u8],
    desc: &[u8],
    r: &[Vec<u8>; 4],
    g: &[u8],
    strip: Option<(&[u8], &[u8])>,
) -> Vec<u8> {
    let cmd = cat!("omabox shot -b ", shell::quote_q(name), " -g \"");
    let mut m = cat!(
        "shot: --layer or -g, not both: -g alone is that rectangle of the screen, ",
        cmd,
        g,
        "\"; layer ",
        desc,
        " is ",
        cmd,
        &r[0],
        ",",
        &r[1],
        " ",
        &r[2],
        "x",
        &r[3],
        "\" (or --layer alone)"
    );
    if let Some((mon, st)) = strip {
        m.extend(cat!(
            "; its bar, the strip ",
            mon,
            " reserves for it, is ",
            cmd,
            st,
            "\""
        ));
    }
    m
}

/// V as a number (decimal, whatever its zeros); one that is none ends the command, said, 1 (finding
/// 448: bash's arithmetic read a 0 in front as octal and ended it at an 08 in its own words).
fn bi(v: &[u8]) -> Res<i64> {
    dec(v).ok_or_else(|| {
        crate::exit::say(cat!("shot: cannot read '", v, "' as a number"));
        Exit(1)
    })
}

fn n(v: i64) -> Vec<u8> {
    v.to_string().into_bytes()
}

/// `${V%x*}`/`${V#*x}` and the like: before the last SEP, after the first.
fn split_at(v: &[u8], sep: u8) -> (Vec<u8>, Vec<u8>) {
    let a = v
        .iter()
        .rposition(|&c| c == sep)
        .map_or(v.to_vec(), |i| v[..i].to_vec());
    let b = v
        .iter()
        .position(|&c| c == sep)
        .map_or(v.to_vec(), |i| v[i + 1..].to_vec());
    (a, b)
}

/// What one shot is: what was asked (Opts), as resolve aims it and the capture takes it.
#[derive(Default)]
struct Shot {
    out: Vec<u8>,
    file: Vec<u8>,
    /// The folder OUT and FILE are in, held (shot_path): FILE made and renamed OUT only there.
    dir: Option<crate::shots::OutDir>,
    tofd: Vec<u8>,
    zoom: Vec<u8>,
    fit: Vec<u8>,
    monitor: Vec<u8>,
    json: bool,
    changed: bool,
    /// g: the region asked for (-g, --monitor), "X Y W H" as its words.
    g: Option<[Vec<u8>; 4]>,
    gx: Vec<u8>,
    gy: Vec<u8>,
    lw: Vec<u8>,
    lh: Vec<u8>,
    ww: Vec<u8>,
    wh: Vec<u8>,
    win: Vec<u8>,
    where_: Vec<u8>,
    grim: Vec<Vec<u8>>,
    /// A region off a whole pixel at a fractional scale (#423): what grim takes, and the image cut
    /// out of it.
    cut: Option<crate::screen::PxCut>,
    /// The scale a screen crop records, when not its image's width over its own (#423).
    scale: Option<f64>,
    /// The box's monitors as a screen crop was aimed (#423).
    mons: Vec<crate::screen::MonPx>,
    masks: Vec<Vec<u8>>,
    sref: Option<[Vec<u8>; 7]>,
    /// A screen shot's desktop, being read (desk_snap) for layouts.tsv (#333).
    snap: Option<std::thread::JoinHandle<Vec<u8>>>,
    /// --grid N (#268): N x N cells drawn over the image, labels in a margin.
    grid: Option<i64>,
    /// What --json says of the grid drawn: N, the margin, the file's size, the cells.
    grid_json: Vec<u8>,
    /// --layer SEL (#473): the layer shot (LAYER_LIST_JQ's object) and its place,
    /// "X Y W H" as -g's words: a crop of the screen there.
    layer: Vec<u8>,
    lrect: Option<[Vec<u8>; 4]>,
    /// run_as's QUIET.
    quiet: bool,
}

impl Shot {
    /// A --layer shot of all of the layer (#473): not a --cell of it.
    fn whole_layer(&self) -> bool {
        !self.layer.is_empty() && self.g.is_some() && self.g == self.lrect
    }

    /// What a whole shot of it is kept as for --changed (finding 243): "screen", a layer's namespace
    /// and monitor (#473: a menu opened again is a new surface of the same name), as a file name.
    fn ref_key(&self) -> Vec<u8> {
        if self.layer.is_empty() {
            return b"screen".to_vec();
        }
        let safe = |v: Vec<u8>| -> Vec<u8> {
            v.into_iter()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == b'-' || c == b'.' {
                        c
                    } else {
                        b'_'
                    }
                })
                .collect()
        };
        cat!(
            "layer-",
            safe(jq_r(".namespace", &self.layer)),
            "@",
            safe(jq_r(".monitor", &self.layer))
        )
    }

    /// layout_save for this shot, recorded in shots.tsv as PATH (FILE: its other name): the
    /// desktop read beside the capture and the pointer now. Window shots have none.
    fn layout_save(&mut self, ctx: &Ctx, path: &[u8], file: &[u8]) {
        let Some(t) = self.snap.take() else {
            return;
        };
        let snap = t.join().unwrap_or_default();
        let ptr = crate::exit::muted(|| cursor_now(ctx).ok().unwrap_or_default());
        crate::shotcmp::layout_save(ctx, path, file, &ptr, &snap);
    }

    /// The capture goes to a file of omabox's (s.file) first, never straight into a jailed caller's
    /// fd: --changed crops it, --grid draws on it.
    fn via_file(&self) -> bool {
        self.changed || self.grid.is_some()
    }

    /// shot_said PATH X Y W H IW IH [RESULT SINCE WHY]: what shot prints on stdout: the image's
    /// path, or with --json (#273, audit J2) what it is.
    fn said(&self, v: [&[u8]; 7], changed: [&[u8]; 3]) -> Res<()> {
        if !self.json {
            if !v[0].is_empty() {
                out(cat!(v[0], "\n"))?;
            }
            return Ok(());
        }
        let kind = if !self.win.is_empty() {
            "window"
        } else if !self.layer.is_empty() {
            "layer"
        } else if !self.monitor.is_empty() {
            "monitor"
        } else if self.g.is_some() {
            "region"
        } else {
            "screen"
        };
        let ch: &[u8] = if self.changed { b"1" } else { b"0" };
        let win: &[u8] = if self.win.is_empty() {
            b"null"
        } else {
            &self.win
        };
        let r = Args::new(&["-nc"])
            .kv("--arg", "p", v[0])
            .kv("--arg", "k", kind)
            .kv("--arg", "x", v[1])
            .kv("--arg", "y", v[2])
            .kv("--arg", "w", v[3])
            .kv("--arg", "h", v[4])
            .kv("--arg", "iw", v[5])
            .kv("--arg", "ih", v[6])
            .kv(
                "--arg",
                "sc",
                self.scale.map(|v| v.to_string()).unwrap_or_default(),
            )
            .kv("--argjson", "win", win)
            .kv(
                "--argjson",
                "ly",
                if self.layer.is_empty() {
                    b"null".as_slice()
                } else {
                    &self.layer
                },
            )
            .kv("--arg", "mon", &self.monitor)
            .kv("--arg", "fit", &self.fit)
            .kv("--arg", "zoom", &self.zoom)
            .kv("--argjson", "ch", ch)
            .kv("--arg", "res", changed[0])
            .kv("--arg", "since", changed[1])
            .kv("--arg", "why", changed[2])
            .kv(
                "--argjson",
                "grid",
                if self.grid_json.is_empty() {
                    b"null".as_slice()
                } else {
                    &self.grid_json
                },
            )
            .arg(crate::jqprog::SHOT_SAID_JQ)
            .run(None, jq::Err::Inherit);
        out(&r.out)?;
        crate::cmd::hyprctl::code(r.rc)
    }
}

/// The note for a shot named as another image format (#346): shot writes PNG only, whatever the
/// name, and an agent that asked for x.ppm went on to read raw pixels from a PNG.
fn png_named(out: &[u8]) -> Option<Vec<u8>> {
    const OTHER: [&str; 17] = [
        "ppm", "pgm", "pbm", "pnm", "pam", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff",
        "avif", "jxl", "qoi", "heic", "raw",
    ];
    let name = shell::basename(out);
    let dot = name.iter().rposition(|&c| c == b'.').filter(|&i| i > 0)?;
    let ext = &name[dot + 1..];
    OTHER
        .iter()
        .any(|o| ext.eq_ignore_ascii_case(o.as_bytes()))
        .then(|| {
            cat!(
                "shot: ",
                out,
                " holds a PNG (shot writes PNG only, whatever the name)"
            )
        })
}

/// The capture's grab, run beside this command: grim in the box (through magick with --zoom), its
/// words appended to ERR; the pids that run it, for a kill.
struct Grab {
    ctx: Ctx,
    grim: Vec<Vec<u8>>,
    zoom: Vec<u8>,
    /// The image's part of grim's (#423): cut by ImageMagick, before --zoom's scaling.
    crop: Option<[i64; 4]>,
    err: Vec<u8>,
    pid: Arc<AtomicI32>,
    mpid: Arc<AtomicI32>,
    stop: Arc<AtomicBool>,
    /// A window shot's window, for its size between failed copies (#436); empty for the screen.
    addr: Vec<u8>,
    /// The last window grab's tries, and whether the window was seen changing size among them.
    tries: AtomicI32,
    resized: AtomicBool,
    /// A grab turned the window's animations off (#436).
    anim_off: AtomicBool,
}

/// How long a window's copy is taken again while the window keeps changing size (#436, finding
/// 648): Hyprland 0.57 fails about 4 in 5 copies of a window resized every 30 ms, so 4 tries ran out.
const WIN_RETRY_FOR: Duration = Duration::from_secs(4);
/// How long a resizing window's copy fails before its animations are turned off for the rest of
/// the tries (finding 650): longer than one of Omarchy's size animations (about 300 ms).
const WIN_ANIM_AFTER: Duration = Duration::from_millis(500);

impl Grab {
    fn errfile(&self) -> Option<std::fs::File> {
        std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(shell::path(&self.err))
            .ok()
    }

    /// grab > TO: its status (the pipeline's, under pipefail).
    fn grab(&self, to: OwnedFd) -> i32 {
        if self.stop.load(Ordering::SeqCst) {
            return 1;
        }
        let Some(ef) = self.errfile() else { return 1 };
        let mut a = vec![b"timeout".to_vec(), b"10".to_vec()];
        a.extend(self.grim.iter().cloned());
        a.push(b"-".to_vec());
        if self.zoom.is_empty() && self.crop.is_none() {
            let r = crate::exec::on_box_bg(
                &self.ctx,
                &a,
                crate::exec::In::Inherit,
                Out::Fd(to),
                ErrTo::Fd(ef.as_raw_fd()),
                Some(self.pid.clone()),
            );
            return r.rc;
        }
        let Ok((pr, pw)) = crate::exec::pipe() else {
            return 1;
        };
        let Ok(ef2) = ef.try_clone() else { return 1 };
        let mut mc = crate::sig::command("magick");
        mc.arg("png:-");
        if let Some([x, y, w, h]) = self.crop {
            mc.arg("-crop")
                .arg(format!("{w}x{h}+{x}+{y}"))
                .arg("+repage");
        }
        if !self.zoom.is_empty() {
            mc.arg("-scale")
                .arg(format!("{}00%", String::from_utf8_lossy(&self.zoom)));
        }
        mc.args(["-define", "png:compression-level=1"])
            .args(["-define", "png:exclude-chunks=date,time", "png:-"])
            .stdin(std::process::Stdio::from(pr))
            .stdout(std::process::Stdio::from(to))
            .stderr(std::process::Stdio::from(ef2));
        crate::exec::background(&mut mc);
        let m = mc.spawn();
        let mut m = match m {
            Ok(m) => m,
            Err(_) => return 127,
        };
        self.mpid
            .store(i32::try_from(m.id()).unwrap_or(0), Ordering::SeqCst);
        let r = crate::exec::on_box_bg(
            &self.ctx,
            &a,
            crate::exec::In::Inherit,
            Out::Fd(pw),
            ErrTo::Fd(ef.as_raw_fd()),
            Some(self.pid.clone()),
        );
        let mrc = m.wait().map(|s| crate::exec::status(s).0).unwrap_or(1);
        if mrc != 0 { mrc } else { r.rc }
    }

    /// A window's frame copy that Hyprland failed (finding 605): grim 1.5.0 dies of SIGSEGV then
    /// (its failed handler reads the output's name, and a window capture has no output); a later
    /// grim ends 1 saying "failed to copy capture source".
    fn copy_failed(&self, rc: i32) -> bool {
        rc == 139
            || (rc == 1
                && std::fs::read(shell::path(&self.err))
                    .is_ok_and(|e| e.windows(29).any(|w| w == b"failed to copy capture source")))
    }

    /// The window's size as Hyprland lists it now (`[W,H]`), None when it cannot tell.
    fn win_size(&self) -> Option<String> {
        if self.addr.is_empty() {
            return None;
        }
        let a: Vec<Vec<u8>> = ["timeout", "3", "hyprctl", "-j", "clients"]
            .iter()
            .map(|w| w.as_bytes().to_vec())
            .collect();
        let r = on_box(&self.ctx, &a, false, Out::Capture(None), ErrTo::Null);
        let v: serde_json::Value = serde_json::from_slice(&r.out).ok()?;
        v.as_array()?
            .iter()
            .find(|c| c["address"].as_str().map(str::as_bytes) == Some(self.addr.as_slice()))
            .map(|c| c["size"].to_string())
    }

    /// The window's own animations off (ON) or back as they were (Hyprland's `set_prop` no_anim,
    /// `unset`), in the box. Only for an address as Hyprland writes one.
    fn no_anim(&self, on: bool) {
        if self.addr.len() < 3
            || !self.addr.starts_with(b"0x")
            || !self.addr[2..].iter().all(u8::is_ascii_hexdigit)
        {
            return;
        }
        let v = if on { "1" } else { "unset" };
        let lua = format!(
            "hl.dsp.window.set_prop({{ prop = 'no_anim', value = '{v}', window = 'address:{}' }})",
            String::from_utf8_lossy(&self.addr)
        );
        let a: Vec<Vec<u8>> = vec![
            b"timeout".to_vec(),
            b"3".to_vec(),
            b"hyprctl".to_vec(),
            b"dispatch".to_vec(),
            lua.into_bytes(),
        ];
        let _ = on_box(&self.ctx, &a, false, Out::Null, ErrTo::Null);
    }

    /// The window's animations back, when a grab turned them off.
    fn anim_back(&self) {
        if self.anim_off.swap(false, Ordering::SeqCst) {
            self.no_anim(false);
        }
    }

    /// GRAB of a window, taken again while its copy failed (finding 605: Hyprland fails a window's
    /// copy when its buffer changes size during it, as when the window was just resized or shown),
    /// each failed try's words dropped. Up to 4 tries 100 ms apart while the window holds its size.
    /// Once its size is seen to change around a failed try, every 20 ms until UNTIL (#436, finding
    /// 648): Hyprland 0.57 fails every copy of a window through its size animation, which a window
    /// resized faster than that never ends, so after WIN_ANIM_AFTER of failed tries the window's own
    /// animations are turned off (`anim_off`; anim_back once the capture is over). Its status; its tries and whether
    /// it resized in `tries` and `resized`.
    fn win_retried(&self, until: std::time::Instant, grab: impl Fn() -> i32) -> i32 {
        let t0 = std::time::Instant::now();
        let mut before = self.win_size();
        let mut rc = grab();
        let mut tries = 1;
        loop {
            if !self.copy_failed(rc) || self.stop.load(Ordering::SeqCst) {
                break;
            }
            let after = self.win_size();
            if before.is_some() && after.is_some() && before != after {
                self.resized.store(true, Ordering::SeqCst);
            }
            let resizing = self.resized.load(Ordering::SeqCst);
            if (!resizing && tries >= 4) || std::time::Instant::now() >= until {
                break;
            }
            if resizing
                && t0.elapsed() >= WIN_ANIM_AFTER
                && !self.anim_off.swap(true, Ordering::SeqCst)
            {
                self.no_anim(true);
            }
            let _ = std::fs::File::create(shell::path(&self.err));
            crate::sig::sleep(Duration::from_millis(if resizing { 20 } else { 100 }));
            before = if resizing { self.win_size() } else { after };
            rc = grab();
            tries += 1;
        }
        self.tries.store(tries, Ordering::SeqCst);
        rc
    }
}

/// `exit $?` under set -e: a status that is not 0 ends the command with it.
fn sh_e(rc: i32) -> Res<()> {
    crate::cmd::hyprctl::code(rc)
}

/// A folder of its own for --KIND (#167), to the millisecond, made here (no -p): two started together
/// never share one.
fn new_folder(ctx: &Ctx, kind: &str) -> Res<Vec<u8>> {
    let tmp = shell::env("TMPDIR")
        .filter(|t| !t.is_empty())
        .unwrap_or(b"/tmp".to_vec());
    let base = cat!(tmp, "/omabox-", ctx.name, "-", kind, "-", hms_ms());
    let mut k = 1;
    let mut dir = base.clone();
    while std::fs::create_dir(shell::path(&dir)).is_err() {
        if std::fs::symlink_metadata(shell::path(&dir)).is_err() {
            return Err(ctx.die(cat!("shot --", kind, ": cannot make ", dir)));
        }
        k += 1;
        dir = cat!(base, "-", n(k));
    }
    crate::cmd::down::note_unnamed(ctx, &dir);
    Ok(dir)
}

/// shot's words read (parse), what they mean against the box (resolve), then the frames: a burst,
/// or one capture (--changed's and --grid's to a file of omabox's first).
pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    run_as(ctx, args, false)
}

/// run; QUIET: nothing said of a shot that went well, for --sizes, which says each its own way.
fn run_as(ctx: &mut Ctx, args: &[Vec<u8>], quiet: bool) -> Res<()> {
    let mut o = parse(ctx, args, &host_here())?;
    if !o.sizes.is_empty() {
        return sizes_run(ctx, &o);
    }
    let (
        mut s,
        Size {
            lw,
            lh,
            long,
            scaled,
        },
    ) = resolve(ctx, &mut o)?;
    s.quiet = quiet;
    // --no-pointer (#228): hidden from the first frame on, shown again when this omabox ends. A
    // window's own pixels never have it.
    if o.nopointer && s.win.is_empty() {
        crate::ptr::hold_until_exit(ctx, format!("shot {}", std::process::id()).as_bytes())?;
    }
    if let Some(nf) = o.burst {
        return burst_run(
            ctx,
            &mut s,
            nf,
            o.every.unwrap_or(100),
            o.sheet.then_some(o.cols),
            o.diff,
            &o.after,
        );
    }
    // --changed captures the whole of it beside the references, to compare; the crop is written
    // after.
    if s.changed {
        let dir = cat!(ctx.d, "/changed");
        if !crate::shots::mkdir_p(&dir) {
            return Err(ctx.die(cat!("shot: cannot write in ", ctx.d, "/changed")));
        }
        match shell::mktemp_in(&cat!(dir, "/.new-XXXXXX")) {
            // (a file of omabox's own, by its name: not in OUT's folder)
            Ok((_, f)) => (s.file, s.dir) = (f, None),
            Err(_) => return Err(ctx.die(cat!("shot: cannot write in ", ctx.d, "/changed"))),
        }
    } else if s.grid.is_some() {
        // --grid: the capture beside the box's records (a file of omabox's own, by its name: not in
        // OUT's folder), drawn on into the image after, made and renamed in OUT's folder held.
        match shell::mktemp_in(&cat!(ctx.d, "/.grid-XXXXXX")) {
            Ok((_, f)) => s.file = f,
            Err(_) => return Err(ctx.die(cat!("shot: cannot write in ", ctx.d))),
        }
    }
    // A screen shot's desktop, read beside the capture and just before it, for --in (#333): what
    // a later click at one of its points would get then.
    if s.win.is_empty() {
        let c = ctx.clone();
        s.snap = Some(std::thread::spawn(move || crate::desk::desk_snap(&c, true)));
    }
    capture(ctx, &mut s, long, lw, lh, scaled)
}

/// aim: what the image covers, a window (its own pixels, finding 81), a region, or the whole layout,
/// as grim takes it: S.grim, the region (gx, gy, lw, lh) cut to it and where_; a window crop's region
/// in its buffer's pixels returned. Again for --cell (#268), with the cell as -g.
fn aim(ctx: &mut Ctx, s: &mut Shot, sels: &[Vec<u8>]) -> Res<Vec<u8>> {
    // PNG level 1: most of a shot's time was compression, for a file an agent reads once (finding 83).
    s.grim = vec![b"grim".to_vec(), b"-l".to_vec(), b"1".to_vec()];
    s.cut = None;
    let mut wgeo = Vec::new();
    if let Some(g) = &s.g {
        [s.gx, s.gy, s.lw, s.lh] = g.clone();
    }
    if !sels.is_empty() {
        let wins = box_windows(ctx, None)?;
        s.win = win_select(ctx, &wins, sels)?;
        crate::win::win_not_stopped(ctx, "shot", &s.win)?;
        let id = jq_r(".stableId", &s.win);
        if !shell::re_match("^[0-9a-fA-F]+$", &id) {
            return Err(ctx.die(cat!(
                "shot: window ",
                win_desc(&s.win),
                " has no stableId to capture it by (",
                id,
                ")"
            )));
        }
        s.grim.extend([b"-T".to_vec(), id]);
        s.where_ = cat!("window ", jq_r(".address", &s.win));
        let f = shell::read_fields(&jq_r(crate::jqprog::WIN_SIZE2_JQ, &s.win), 2);
        (s.ww, s.wh) = (f[0].clone(), f[1].clone());
        if s.g.is_some() {
            // A region past the window is cut to it and said so (#240); only one with nothing
            // inside it is refused. Logical px here: win_buf_geom scales what is left.
            let Some((c, note)) = clip(&s.gx, &s.gy, &s.lw, &s.lh, &s.ww, &s.wh) else {
                return Err(ctx.die(cat!(
                    "shot: -g ",
                    s.gx,
                    ",",
                    s.gy,
                    " ",
                    s.lw,
                    "x",
                    s.lh,
                    " has nothing inside window ",
                    win_desc(&s.win),
                    " (",
                    s.ww,
                    "x",
                    s.wh,
                    "; -g is in the window's coordinates)"
                )));
            };
            [s.gx, s.gy, s.lw, s.lh] = c;
            if !note.is_empty() {
                say(cat!(
                    "shot: -g clipped to ",
                    s.gx,
                    ",",
                    s.gy,
                    " ",
                    s.lw,
                    "x",
                    s.lh,
                    " of window ",
                    win_desc(&s.win),
                    " (",
                    s.ww,
                    "x",
                    s.wh,
                    "; -g is in the window's coordinates): ",
                    note
                ));
            }
            // grim takes a window's -g in its buffer's pixels (finding 300): the crop scaled to them.
            let wsc = win_scale(ctx, &jq_r(".address", &s.win))?;
            wgeo = win_buf_geom([&s.gx, &s.gy, &s.lw, &s.lh, &wsc, &s.ww, &s.wh]);
            s.grim.extend([b"-g".to_vec(), wgeo.clone()]);
            s.where_ = cat!(s.where_, " ", s.gx, ",", s.gy, " ", s.ww, "x", s.wh);
        } else {
            (s.lw, s.lh) = (s.ww.clone(), s.wh.clone());
        }
    } else if s.g.is_some() {
        // Past the layout, grim pads or fails: cut to the layout instead (#240).
        let ext = extent(ctx)?;
        let (ew, eh) = crate::input::wh(&ext);
        let Some((c, note)) = clip(&s.gx, &s.gy, &s.lw, &s.lh, &ew, &eh) else {
            return Err(ctx.die(cat!(
                "shot: -g ",
                s.gx,
                ",",
                s.gy,
                " ",
                s.lw,
                "x",
                s.lh,
                " has nothing on the screen (",
                ext,
                ")"
            )));
        };
        [s.gx, s.gy, s.lw, s.lh] = c;
        if !note.is_empty() {
            say(cat!(
                "shot: -g clipped to ",
                s.gx,
                ",",
                s.gy,
                " ",
                s.lw,
                "x",
                s.lh,
                " of the screen (",
                ext,
                "): ",
                note
            ));
        }
        // Off a whole pixel at a fractional scale grim would resample it: taken from one and cut
        // (#423, finding 641). The record stays the region asked for.
        let g = [bi(&s.gx)?, bi(&s.gy)?, bi(&s.lw)?, bi(&s.lh)?];
        s.mons = crate::screen::mons_px(&strip_nl(&hypr_json(ctx, &["monitors"])?));
        s.cut = crate::screen::px_cut_in(&s.mons, g);
        if s.cut.is_some() && !on_path("magick") {
            say(
                "shot: this region starts off a whole pixel at the box's scale, so grim resamples it; ImageMagick's magick (package imagemagick, part of Omarchy) would cut it on whole pixels",
            );
            s.cut = None;
        }
        let r = s.cut.map_or(g, |c| c.grab);
        s.grim.extend([
            b"-g".to_vec(),
            format!("{},{} {}x{}", r[0], r[1], r[2], r[3]).into_bytes(),
        ]);
        s.where_ = cat!("screen ", s.gx, ",", s.gy);
    } else {
        let ext = extent(ctx)?;
        s.where_ = b"screen 0,0".to_vec();
        (s.lw, s.lh) = crate::input::wh(&ext);
    }
    Ok(wgeo)
}

/// geom_clip X Y W H LW LH: the region cut to LW x LH, as numbers (`010` is 10 and written 10:
/// bash's arithmetic clipped it as octal 8 and handed grim the word as given, finding 448). None
/// when nothing of it is inside, or a word that is no number (geom_parse took none such).
fn clip(
    x: &[u8],
    y: &[u8],
    w: &[u8],
    h: &[u8],
    lw: &[u8],
    lh: &[u8],
) -> Option<([Vec<u8>; 4], Vec<u8>)> {
    let v = [dec(x)?, dec(y)?, dec(w)?, dec(h)?];
    let ([cx, cy, cw, ch], note) = geom_clip(v, dec(lw)?, dec(lh)?)?;
    Some(([n(cx), n(cy), n(cw), n(ch)], note))
}

/// The capture, its failures in words, then the record and what shot says.
/// A capture of an interactive box that timed out (or gave nothing): no frame, in words. Never tell
/// an agent to show the window: switching the user's workspace for a frame is what the box exists to
/// avoid. Only such a capture is "no frame": grim refusing what it was asked says why (finding 176).
fn no_frame_words(ctx: &Ctx, grc: i32) -> Option<Vec<u8>> {
    let n_ = &ctx.name;
    let m = BoxMeta::load(&ctx.d);
    if !m.interactive() || !(grc == 124 || grc == 0) {
        return None;
    }
    if !m.drawn_hidden {
        return Some(cat!(
            "shot: no frame from interactive box '",
            n_,
            "': it was started by an older omabox, which does not draw its window while hidden. It needs a restart, which ends the user's session in it: ask the user. Never switch the user's workspace or focus to get a frame"
        ));
    }
    if ctx.at("run/omabox.reopened").is_file() {
        return Some(cat!(
            "shot: no frame from interactive box '",
            n_,
            "': the user closed its window and kept the box running (confirm-close), and the new window is not drawn while hidden. It needs a restart, which ends the user's session in it: ask the user. Never switch the user's workspace or focus to get a frame"
        ));
    }
    let why = match crate::settle::special_shown_text(ctx, &m.workspace) {
        Some(w) => cat!(w, ": try again later or ask the user"),
        None => b"ask the user".to_vec(),
    };
    Some(cat!(
        "shot: no frame from interactive box '",
        n_,
        "' (",
        crate::settle::ws_text(&m.workspace),
        ") in 10 s: ",
        why,
        "; never switch the user's workspace or focus to get one"
    ))
}

/// grim failing otherwise: what it said (WHY, or how it ended when it said nothing, #217), and a
/// 0x0 output's note (ZN, #213).
fn grim_failed_words(mut why: Vec<u8>, grc: i32, zn: &[u8]) -> Vec<u8> {
    if why.is_empty() {
        why = match grc {
            0 => b"it gave an empty image".to_vec(),
            124 => b"it gave nothing in 10 s".to_vec(),
            r => format!("it ended with status {r} and said nothing").into_bytes(),
        };
    }
    let zn = if zn.is_empty() {
        Vec::new()
    } else {
        cat!("; ", zn)
    };
    cat!("shot: grim failed: ", why, zn)
}

/// What a window's grim 1.5.0 dying of SIGSEGV on each of TRIES means (finding 605); RESIZED: the
/// window was seen changing size among them (#436), so they went on until WIN_RETRY_FOR was over.
fn segv_words(tries: i32, resized: bool) -> Vec<u8> {
    let why = if resized {
        cat!(
            ", and the window kept changing size for the ",
            n(i64::try_from(WIN_RETRY_FOR.as_secs()).unwrap_or(0)),
            " s it was tried: shoot it once it holds its size (omabox wait still)"
        )
    } else {
        b", as while the window keeps changing size".to_vec()
    };
    cat!(
        "it died of SIGSEGV (status 139) on each of ",
        n(i64::from(tries)),
        " tries, saying nothing: grim 1.5.0 does when Hyprland fails a window's copy",
        why
    )
}

fn capture(ctx: &mut Ctx, s: &mut Shot, _long: i64, lw: i64, lh: i64, scaled: bool) -> Res<()> {
    let (pid, mpid) = (Arc::new(AtomicI32::new(0)), Arc::new(AtomicI32::new(0)));
    let (stop, done) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    // A signal during the capture (#386): the grab stopped (its children killed until its thread is
    // over, at most 3 s, so it makes no file after this), then grim's words and the file it was
    // writing removed. Armed with the making. Any other end leaves them to the code below. Not under
    // --no-pointer's hold: its handlers give the pointer back on a signal, and arming trap.rs's would
    // replace them.
    let (gerr, _undo) = crate::trap::made(|| -> Res<_> {
        let (_, gerr) = shell::mktemp()?;
        if crate::ptr::holding() {
            return Ok((gerr, None));
        }
        let (pid, mpid, stop, done) = (pid.clone(), mpid.clone(), stop.clone(), done.clone());
        let (err, file) = (gerr.clone(), s.file.clone());
        let unput = s.tofd.is_empty() || s.via_file();
        let undo = crate::trap::on_exit(move || {
            if !crate::trap::signalled() {
                return;
            }
            stop.store(true, Ordering::SeqCst);
            let end = std::time::Instant::now() + Duration::from_secs(3);
            while !done.load(Ordering::SeqCst) && std::time::Instant::now() < end {
                for p in [&pid, &mpid] {
                    let p = p.load(Ordering::SeqCst);
                    if p > 0 {
                        kill_tree(n(i64::from(p)).as_slice());
                    }
                }
                crate::sig::sleep(Duration::from_millis(20));
            }
            let _ = std::fs::remove_file(shell::path(&err));
            if unput {
                let _ = std::fs::remove_file(shell::path(&file));
            }
        });
        Ok((gerr, Some(undo)))
    })?;
    let grab = Arc::new(Grab {
        ctx: ctx.clone(),
        grim: s.grim.clone(),
        zoom: s.zoom.clone(),
        crop: s.cut.map(|c| c.crop),
        err: gerr.clone(),
        pid,
        mpid,
        stop,
        addr: jq_r(".address", &s.win),
        tries: AtomicI32::new(0),
        resized: AtomicBool::new(false),
        anim_off: AtomicBool::new(false),
    });
    let to_fd = !s.tofd.is_empty() && !s.via_file();
    let tofd = s.tofd.clone();
    let file = s.file.clone();
    // (a grid's capture is a file of omabox's own, not in OUT's folder: never made there)
    let held = if s.grid.is_some() {
        None
    } else {
        s.dir.clone()
    };
    let has_win = !s.win.is_empty();
    // put: into a jailed caller's fd (never reopened by name), else the file.
    let put = {
        let g = grab.clone();
        let (tofd, file, held) = (tofd.clone(), file.clone(), held.clone());
        move || -> i32 {
            // (once the command gave up on the capture, nothing more is made)
            if g.stop.load(Ordering::SeqCst) {
                return 1;
            }
            let target: Option<OwnedFd> = if to_fd {
                let fd: i32 = String::from_utf8_lossy(&tofd).parse().unwrap_or(-1);
                // SAFETY: fd_file checked it is open; dup gives a descriptor of our own.
                let d = unsafe { libc::dup(fd) };
                // SAFETY: d is a new descriptor of ours.
                (d >= 0).then(|| unsafe { OwnedFd::from_raw_fd(d) })
            } else if let Some(d) = &held {
                d.create(&shell::basename(&file)).ok().map(OwnedFd::from)
            } else {
                crate::shots::create_nofollow(&file).ok().map(OwnedFd::from)
            };
            match target {
                Some(t) => g.grab(t),
                None => 1,
            }
        }
    };
    let (tx, rx) = std::sync::mpsc::channel::<i32>();
    let th: Option<std::thread::JoinHandle<()>>;
    {
        let g = grab.clone();
        let file = file.clone();
        let changed = s.via_file();
        let tofd_empty = tofd.is_empty();
        th = Some(std::thread::spawn(move || {
            // A window's first capture can be a frame from long ago (finding 81): captured twice.
            let mut rc = 0;
            let until = std::time::Instant::now() + WIN_RETRY_FOR;
            if has_win {
                rc = g.win_retried(until, || match dev_null(true) {
                    Ok(nl) => g.grab(nl),
                    Err(_) => 1,
                });
                if rc == 0 {
                    crate::sig::sleep(Duration::from_millis(100));
                }
            }
            if rc == 0 {
                rc = if has_win {
                    g.win_retried(until, &put)
                } else {
                    put()
                };
            }
            // Under load grim now and then ends 0 with no image at all (#217, finding 318).
            if rc == 0
                && (tofd_empty || changed)
                && !nonempty(&file)
                && !g.stop.load(Ordering::SeqCst)
            {
                crate::sig::sleep(Duration::from_millis(100));
                rc = put();
            }
            g.anim_back();
            done.store(true, Ordering::SeqCst);
            let _ = tx.send(rc);
        }));
    }
    let unput = |s: &Shot| {
        if s.tofd.is_empty() || s.via_file() {
            let _ = std::fs::remove_file(shell::path(&s.file));
        }
    };
    // The capture runs beside: one still going after 2 s is a big one, or a Hyprland that stopped
    // answering (#125, finding 182). Then the box is asked once.
    let grc = match rx.recv_timeout(Duration::from_secs(2)) {
        Ok(r) => r,
        Err(_) => {
            if !hypr_answers(ctx)? {
                // (bash's kill_tree of the capture's subshell: here its children killed until the
                // thread that runs them is over, so it makes no file once these are removed)
                grab.stop.store(true, Ordering::SeqCst);
                let end = std::time::Instant::now() + Duration::from_secs(3);
                loop {
                    for p in [&grab.pid, &grab.mpid] {
                        let p = p.load(Ordering::SeqCst);
                        if p > 0 {
                            kill_tree(n(i64::from(p)).as_slice());
                        }
                    }
                    if th.as_ref().is_none_or(|t| t.is_finished())
                        || std::time::Instant::now() >= end
                    {
                        break;
                    }
                    crate::sig::sleep(Duration::from_millis(20));
                }
                let _ = std::fs::remove_file(shell::path(&gerr));
                unput(s);
                if !box_alive(ctx)? {
                    return Err(ctx.die(cat!(
                        "shot: box '",
                        ctx.name,
                        "' went down (why: omabox log -b ",
                        ctx.name,
                        " all)"
                    )));
                }
                let t = hung_text(ctx, "")?;
                return Err(ctx.die(cat!("shot: ", t)));
            }
            rx.recv().unwrap_or(1)
        }
    };
    let errs = std::fs::read(shell::path(&gerr)).unwrap_or_default();
    let mut why: Vec<u8> = errs
        .iter()
        .map(|&c| if c == b'\n' { b' ' } else { c })
        .filter(|&c| c != 0)
        .collect();
    while why.last() == Some(&b' ') {
        why.pop();
    }
    let _ = std::fs::remove_file(shell::path(&gerr));
    let interactive = BoxMeta::load(&ctx.d).interactive();
    // grim's own timeout: asked again, in case the box stopped answering during it.
    if grc == 124 && !interactive && !hypr_answers(ctx)? {
        unput(s);
        let t = hung_text(ctx, "")?;
        return Err(ctx.die(cat!("shot: ", t)));
    }
    if grc != 0 || !nonempty(&s.file) {
        unput(s);
        if let Some(m) = no_frame_words(ctx, grc) {
            return Err(ctx.die(m));
        }
        // A window's copy that kept failing (finding 605): what grim 1.5.0's SIGSEGV means.
        if why.is_empty() && grc == 139 && has_win {
            why = segv_words(
                grab.tries.load(Ordering::SeqCst),
                grab.resized.load(Ordering::SeqCst),
            );
        }
        // A 0x0 output in an NVIDIA box (#213) fails a whole shot: said why.
        let mut zn = Vec::new();
        if BoxMeta::load(&ctx.d).wayland_screen {
            let a: Vec<Vec<u8>> = ["timeout", "6", "hyprctl", "-j", "monitors"]
                .iter()
                .map(|w| w.as_bytes().to_vec())
                .collect();
            let r = on_box(ctx, &a, false, Out::Capture(None), ErrTo::Null);
            zn = zero_note(&shell::subst(&r.out), true, None);
        }
        return Err(ctx.die(grim_failed_words(why, grc, &zn)));
    }
    if s.changed {
        return changed(ctx, s, lw, lh);
    }
    // --grid (#268): the image's own pixels (IW x IH) are the capture's, after the margin.
    let (iw, ih) = if let Some(gn) = s.grid {
        let Some((iw, ih)) = png_size(&s.file) else {
            unput(s);
            return Err(ctx.die("shot: the capture is not a PNG"));
        };
        if iw / gn < crate::grid::MIN_CELL || ih / gn < crate::grid::MIN_CELL {
            unput(s);
            return Err(ctx.die(cat!(
                "shot: a grid of ",
                n(gn),
                "x",
                n(gn),
                " on a ",
                n(iw),
                "x",
                n(ih),
                " image has cells under ",
                n(crate::grid::MIN_CELL),
                " px, too small for their labels: fewer cells, or a bigger image (--fit, --zoom)"
            )));
        }
        gridded(ctx, s, gn, [lw, lh, iw, ih])?;
        (iw, ih)
    } else {
        if s.tofd.is_empty() {
            // (`mv "$file" "$out"`: into a folder of that name, as mv does; in the folder held, where
            // shot_path refused a folder at OUT)
            let moved = match &s.dir {
                Some(d) => d
                    .rename(&shell::basename(&s.file), &shell::basename(&s.out))
                    .map_err(|e| {
                        say(cat!(
                            "shot: cannot write ",
                            s.out,
                            ": ",
                            crate::shots::why(&e)
                        ))
                    })
                    .is_ok(),
                None => crate::shots::mv_f(&s.file, &s.out),
            };
            if !moved {
                return Err(Exit(1));
            }
            s.file = s.out.clone();
        }
        let Some((iw, ih)) = png_size(&s.file) else {
            return Err(ctx.die(cat!("shot: ", s.out, " is not a PNG")));
        };
        (iw, ih)
    };
    // Its scale in its comment (#267, finding 616), image pixels to the layout's, which a crop of it
    // keeps: find --image scales it to a box drawn at another. (Not into a jailed caller's fd, which
    // is never read back here.)
    // A screen crop's is its monitor's when grim's size says so: a small crop's sizes are a pixel off
    // it (#423); --json says the same.
    if let Some(w) = shell::dec(&s.lw).filter(|&w| w > 0) {
        let mut sc = iw as f64 / w as f64;
        if s.g.is_some() && s.win.is_empty() && s.zoom.is_empty() && !scaled {
            let at = |v: &[u8]| shell::dec(v).unwrap_or(0);
            let g = [at(&s.gx), at(&s.gy), w, at(&s.lh)];
            sc = crate::screen::size_scale_in(&s.mons, g, iw);
            s.scale = Some(sc);
        }
        if s.tofd.is_empty() {
            crate::shots::tag_scale(&s.file, sc);
        }
    }
    let screen = box_screen(ctx)?;
    let mode = split_at(&screen, b' ').1;
    let geo = cat!(s.lw, "x", s.lh, " ", n(iw), "x", n(ih));
    // (a grid shot's record has a sixth field, "grid N M", that --in reads; a window shot's, then
    // "id STABLEID PID", #584)
    let rgeo = match s.grid {
        Some(gn) => cat!(geo, "\t", crate::grid::rec_field(gn)),
        None => geo.clone(),
    };
    let rgeo = cat!(rgeo, crate::shotcmp::ident_field(&s.win));
    shot_record(ctx, &s.out, &mode, &s.where_, &rgeo, &s.file)?;
    let (o, f) = (s.out.clone(), s.file.clone());
    s.layout_save(ctx, &o, &f);
    // A whole shot is what a later --changed compares with (finding 243); not one taken with
    // OMABOX_SHOT_NO_BASELINE=1 (the suite's evidence shots, #195, finding 266), nor a grid's.
    if (s.g.is_none() || s.whole_layer())
        && s.grid.is_none()
        && s.zoom.is_empty()
        && !scaled
        && shell::env_or_empty("OMABOX_SHOT_NO_BASELINE") != b"1"
    {
        let (key, ptr) = if !s.win.is_empty() {
            (
                s.where_
                    .strip_prefix(b"window ".as_slice())
                    .unwrap_or(&s.where_)
                    .to_vec(),
                b"-".to_vec(),
            )
        } else {
            let p = crate::exit::muted(|| cursor_now(ctx).ok().filter(|p| !p.is_empty()));
            (s.ref_key(), p.unwrap_or(b"-".to_vec()))
        };
        shot_ref_save(ctx, &s.file, &key, &s.win, [&s.out, &mode, &geo, &ptr])?;
    }
    if s.quiet {
        return Ok(());
    }
    // One line on stderr when image pixels are not screen pixels (cropped or scaled).
    let mut k = Vec::new();
    if n(iw) != s.lw {
        k = cat!(" (x", ratio(lw, iw), ")");
    }
    if !s.zoom.is_empty() {
        k = cat!(" (zoomed ", s.zoom, " times)");
    }
    if !s.win.is_empty() {
        let mut state = jq_r(crate::jqprog::WIN_STATE_JQ, &s.win);
        // (#420: the window over it Quickshell's crash dialog, said as one)
        let (cp, ca) = (
            jq_r(".cover[0].pid // empty", &s.win),
            jq_r(".cover[0].address // empty", &s.win),
        );
        if !cp.is_empty() {
            state = cat!(state, crate::shellnote::cover_note(ctx, &cp, &ca));
        }
        let crop = if s.g.is_some() {
            cat!("; ", s.lw, "x", s.lh, " of it at ", s.gx, ",", s.gy)
        } else {
            Vec::new()
        };
        let img = if k.is_empty() {
            Vec::new()
        } else {
            cat!("; image ", n(iw), "x", n(ih), k)
        };
        say(cat!(
            "window ",
            win_desc(&s.win),
            " ",
            s.ww,
            "x",
            s.wh,
            " at ",
            jq_r(crate::jqprog::WIN_AT2_JQ, &s.win),
            ", workspace ",
            jq_r(".workspace", &s.win),
            state,
            crop,
            img,
            "; click with --in ",
            s.out
        ));
    } else if !s.layer.is_empty() && s.grid.is_none() {
        // (#473) the layer named, the region it is of the screen's, for --in
        let crop = if s.whole_layer() {
            Vec::new()
        } else {
            cat!("; ", s.lw, "x", s.lh, " of it at ", s.gx, ",", s.gy)
        };
        say(cat!(
            "layer ",
            crate::layer::layer_desc(&s.layer),
            " on ",
            jq_r(".monitor", &s.layer),
            crop,
            "; image ",
            n(iw),
            "x",
            n(ih),
            k,
            "; click with --in ",
            s.out
        ));
    } else if s.grid.is_none()
        && (cat!(s.where_, " ", s.lw, " ", n(iw)) != cat!("screen 0,0 ", s.lw, " ", s.lw)
            || s.lh != n(ih))
    {
        say(cat!(
            n(iw),
            "x",
            n(ih),
            " image of the screen's ",
            s.lw,
            "x",
            s.lh,
            " at ",
            s.where_
                .strip_prefix(b"screen ".as_slice())
                .unwrap_or(&s.where_),
            k,
            "; click with --in ",
            s.out
        ));
    }
    let gx: &[u8] = if s.gx.is_empty() { b"0" } else { &s.gx };
    let gy: &[u8] = if s.gy.is_empty() { b"0" } else { &s.gy };
    if let Some(gn) = s.grid {
        let r = [bi(gx)?, bi(gy)?, lw, lh];
        say(grid_words(s, gn, r, [iw, ih], &k));
        s.grid_json = crate::grid::json(r, gn, iw, ih).into_bytes();
    }
    let (lws, lhs) = (s.lw.clone(), s.lh.clone());
    s.said(
        [&s.out, gx, gy, &lws, &lhs, &n(iw), &n(ih)],
        [b"", b"", b""],
    )
}

/// What a grid shot says on stderr (#268): the grid, each cell's box in the shot's coordinates (the
/// screen's, or the window's), how to click a cell's middle and how to look closer at one.
fn grid_words(s: &Shot, gn: i64, r: [i64; 4], [iw, ih]: [i64; 2], k: &[u8]) -> Vec<u8> {
    let m = crate::grid::MARGIN;
    let last = crate::grid::col(gn - 1);
    let mut again: Vec<u8> = b"shot".to_vec();
    if !s.win.is_empty() {
        again = cat!(again, " --window ", jq_r(".address", &s.win));
    }
    if s.whole_layer() {
        again = cat!(again, " --layer address:", jq_r(".address", &s.layer));
    } else if s.g.is_some() {
        again = cat!(
            again,
            " -g \"",
            n(r[0]),
            ",",
            n(r[1]),
            " ",
            n(r[2]),
            "x",
            n(r[3]),
            "\""
        );
    }
    cat!(
        "grid ",
        n(gn),
        "x",
        n(gn),
        " (columns A-",
        last.to_string(),
        ", rows 1-",
        n(gn),
        ") on a ",
        n(iw + m),
        "x",
        n(ih + m),
        " image: the shot's ",
        n(iw),
        "x",
        n(ih),
        k,
        " after a ",
        n(m),
        " px margin top and left, the labels'; in ",
        if s.win.is_empty() {
            "the screen's"
        } else {
            "the window's"
        },
        " coordinates, ",
        crate::grid::boxes(r, gn),
        ". A cell's middle: click --in ",
        s.out,
        " --cell C3; closer: ",
        again,
        " --grid ",
        n(gn),
        " --cell C3; a target a line cuts: both cells, --cell C3:D3"
    )
}

/// --grid (#268): the grid drawn on the capture (S.file, removed after) into the image: a jailed
/// caller's fd, or OUT whole (OUT.part renamed into place). S.file is the image after.
fn gridded(ctx: &Ctx, s: &mut Shot, gn: i64, sizes: [i64; 4]) -> Res<()> {
    let raw = s.file.clone();
    let rm = |f: &[u8]| {
        let _ = std::fs::remove_file(shell::path(f));
    };
    let part = if s.tofd.is_empty() {
        cat!(s.out, ".part")
    } else {
        Vec::new()
    };
    // A signal while it is drawn leaves no OUT.part (the capture's own undo removes RAW).
    let _undo = (!part.is_empty() && !crate::ptr::holding()).then(|| {
        let p = part.clone();
        crate::trap::on_exit(move || {
            if crate::trap::signalled() {
                let _ = std::fs::remove_file(shell::path(&p));
            }
        })
    });
    let target: Option<OwnedFd> = if part.is_empty() {
        let fd: i32 = String::from_utf8_lossy(&s.tofd).parse().unwrap_or(-1);
        // SAFETY: fd_file checked it is open; dup gives a descriptor of our own.
        let d = unsafe { libc::dup(fd) };
        // SAFETY: d is a new descriptor of ours.
        (d >= 0).then(|| unsafe { OwnedFd::from_raw_fd(d) })
    } else {
        // (never through a link at PART: #338; in OUT's folder held, when there is one)
        match &s.dir {
            Some(d) => d.create(&shell::basename(&part)),
            None => crate::shots::create_nofollow(&part),
        }
        .ok()
        .map(OwnedFd::from)
    };
    let Some(t) = target else {
        rm(&raw);
        return Err(ctx.die(cat!("shot: cannot write ", s.out)));
    };
    let r = crate::grid::draw(&raw, t, sizes, gn);
    rm(&raw);
    if let Err(why) = r {
        if !part.is_empty() {
            rm(&part);
        }
        return Err(ctx.die(cat!("shot: cannot draw the grid: ", why)));
    }
    if part.is_empty() {
        s.file = cat!("/dev/fd/", s.tofd);
    } else {
        let moved = match &s.dir {
            Some(d) => d
                .rename(&shell::basename(&part), &shell::basename(&s.out))
                .map_err(|e| {
                    say(cat!(
                        "shot: cannot write ",
                        s.out,
                        ": ",
                        crate::shots::why(&e)
                    ))
                })
                .is_ok(),
            None => crate::shots::mv_f(&part, &s.out),
        };
        if !moved {
            rm(&part);
            return Err(Exit(1));
        }
        s.file = s.out.clone();
    }
    Ok(())
}

/// `[ -s FILE ]`.
fn nonempty(f: &[u8]) -> bool {
    std::fs::metadata(shell::path(f)).is_ok_and(|m| m.len() > 0)
}
