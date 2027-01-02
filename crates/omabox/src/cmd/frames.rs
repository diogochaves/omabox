//! `omabox frames [-b NAME] [--monitor NAME] [DURATION | [--hold DURATION] -- ACTION...] [--idle
//! DURATION] [--json]` (#488, finding 763): how a box's screen ran. The times of the compositor's
//! frames on one output, watched by tools/burst (`omabox-burst frames`: one wlr-screencopy
//! copy_with_damage after another, each completing at the output's next commit), for DURATION (5s)
//! or around one action as `record -- ACTION` runs it; then the time between frames (median, p95,
//! p99, max) and the frames that came late: more than LATE refreshes after the one before.
//!
//! A compositor draws only when something changed, so the time between two frames is how long the
//! second took only while something kept changing: a longer one is a frame that came late, or a
//! moment with nothing to draw, and the frames cannot say which. Up to --idle (250 ms) it counts as
//! late; past that as a pause, listed on its own and left out of the figures.

use crate::args::{optarg, unknown_opt};
use crate::boxes::need_box;
use crate::boxmeta::BoxMeta;
use crate::cat;
use crate::cmd::shot::BOX_BURST;
use crate::exec::{ErrTo, In, Out, on_box_bg, pipe, read_all};
use crate::exit::{Ctx, Exit, Res, out, say};
use crate::gpu::{cost_context, cost_lines};
use crate::jail::in_jail;
use crate::num::ms_duration;
use crate::select::select_box;
use serde_json::{Value, json};
use std::io::BufRead;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::sync::mpsc;
use std::time::Duration;

/// A frame is late when it came more than this many refreshes after the one before.
pub const LATE: f64 = 1.5;
/// --idle's default: no frame for longer is a pause, not a late frame (ms).
const IDLE_MS: i64 = 250;

/// What the tool said: the output, and each frame's time (the compositor's, ns) with the tool's own
/// clock when it heard of it.
#[derive(Debug, Default, PartialEq)]
pub struct Watch {
    pub output: Vec<u8>,
    pub mode: Vec<u8>,
    pub mhz: i64,
    pub how: Vec<u8>,
    pub ready: Option<(i64, i64)>,
    pub frames: Vec<(i64, i64)>,
    pub end: Option<i64>,
}

/// The tool's lines (`watch`, `ready`, `f`, `end`); one it does not know is left out.
pub fn parse_watch(raw: &[u8]) -> Watch {
    let mut w = Watch::default();
    let num = |v: &[u8]| -> Option<i64> { std::str::from_utf8(v).ok()?.parse().ok() };
    for l in raw.split(|&c| c == b'\n') {
        let f: Vec<&[u8]> = l.split(|&c| c == b' ').collect();
        match (f[0], f.len()) {
            (b"watch", 5) => {
                w.output = f[1].to_vec();
                w.mode = f[2].to_vec();
                w.mhz = num(f[3]).unwrap_or(0);
                w.how = f[4].to_vec();
            }
            (b"ready", 3) => w.ready = num(f[1]).zip(num(f[2])),
            (b"f", 3) => {
                if let Some(p) = num(f[1]).zip(num(f[2])) {
                    w.frames.push(p);
                }
            }
            (b"end", 2) => w.end = num(f[1]),
            _ => {}
        }
    }
    w
}

/// The figures of one watch. Times in ms.
#[derive(Debug, Default, PartialEq)]
pub struct Stats {
    pub frames: usize,
    /// The times between frames that count: all but the pauses.
    pub intervals: usize,
    pub median: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
    pub mean: f64,
    /// Their sum: how long the screen drew.
    pub drawing: f64,
    /// A steady pace slower than every refresh (#498): late is then counted against it.
    pub cadence: Option<Cadence>,
    pub late: usize,
    /// Of the late ones, those that came up to the action's return, and after it (the hold): with an
    /// action only.
    pub late_action: usize,
    pub late_hold: usize,
    /// The refreshes the late ones went without a frame.
    pub skipped: u64,
    /// Late ones after a frame the watcher heard of more than half a refresh after it was drawn:
    /// it asked for the next one that late, and may have missed a frame between.
    pub unsure: usize,
    pub pauses: usize,
    pub pause_total: f64,
    pub pause_longest: f64,
    /// The longest the watcher took to hear of a frame.
    pub heard_max: f64,
}

/// The P-th percentile of sorted V, nearest rank (the smallest value with P% of them at or under it).
pub fn percentile(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let rank = (p / 100.0 * v.len() as f64).ceil() as usize;
    v[rank.clamp(1, v.len()) - 1]
}

/// Fewer intervals than this are too few to call a pace steady.
const STEADY_MIN: usize = 8;
/// The share of intervals that must sit at the pace for it to be the screen's.
const STEADY_SHARE: f64 = 0.75;
/// How far from the pace an interval may be and still keep it (in refreshes): the late rule's half
/// refresh, either side (#522, finding 795: 0.3 lost a 30 Hz pace in a box under load, whose
/// intervals jitter by up to half a refresh, and called nearly every frame late).
const STEADY_SLACK: f64 = 0.5;
/// How close to a whole number of refreshes the pace must be to be "every Nth refresh".
const DIVISOR_SLACK: f64 = 0.15;

/// A steady pace (#498, finding 786): a redraw slower than every refresh that keeps to its own time
/// (a compositor's live previews at 30 Hz on a 60 Hz screen), so that its intervals are not late
/// frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cadence {
    /// The time between frames it keeps (ms): the intervals' median.
    pub pace: f64,
    /// The share of the intervals at it.
    pub share: f64,
    /// N when the pace is every Nth refresh (a divisor of the refresh rate).
    pub every: Option<u32>,
}

impl Cadence {
    /// The pace in refreshes: N for every Nth, else as measured.
    pub fn refreshes(&self, refresh: f64) -> f64 {
        self.every.map_or(self.pace / refresh, f64::from)
    }
}

/// cadence INTERVALS REFRESH (ms): a steady pace slower than the late rule: the intervals' median over
/// LATE refreshes, with at least STEADY_SHARE of them within STEADY_SLACK refreshes of it; every Nth
/// refresh when the median is that close to N of them. A screen that keeps up with every refresh,
/// or keeps no pace, has none.
pub fn cadence(ivs: &[f64], refresh: f64) -> Option<Cadence> {
    if refresh <= 0.0 || ivs.len() < STEADY_MIN {
        return None;
    }
    let mut v = ivs.to_vec();
    v.sort_by(f64::total_cmp);
    let pace = percentile(&v, 50.0);
    if pace <= LATE * refresh {
        return None;
    }
    let at = v
        .iter()
        .filter(|&&iv| (iv - pace).abs() <= STEADY_SLACK * refresh)
        .count();
    let share = at as f64 / v.len() as f64;
    if share < STEADY_SHARE {
        return None;
    }
    let n = (pace / refresh).round();
    let every = ((pace / refresh - n).abs() <= DIVISOR_SLACK).then_some(n as u32);
    Some(Cadence { pace, share, every })
}

/// The refreshes after the frame before past which a frame is late: LATE, or half a refresh past a
/// steady pace.
pub fn late_after(c: Option<&Cadence>, refresh: f64) -> f64 {
    c.map_or(LATE, |c| c.refreshes(refresh) - 1.0 + LATE)
}

/// stats FRAMES REFRESH IDLE SPLIT: FRAMES as the tool gave them (ns), REFRESH and IDLE in ms; SPLIT
/// the action's return (the frames' clock, ns), which late frames are counted before and after.
pub fn stats(frames: &[(i64, i64)], refresh: f64, idle: f64, split: Option<i64>) -> Stats {
    let mut s = Stats {
        frames: frames.len(),
        ..Stats::default()
    };
    let ms = |ns: i64| ns as f64 / 1e6;
    // (the interval, the frame that ends it, and whether the watcher heard of the one before late)
    let mut timed: Vec<(f64, i64, bool)> = Vec::new();
    for (k, &(ts, recv)) in frames.iter().enumerate() {
        s.heard_max = s.heard_max.max(ms(recv - ts));
        if k == 0 {
            continue;
        }
        let (pts, precv) = frames[k - 1];
        let iv = ms(ts - pts);
        if iv > idle {
            s.pauses += 1;
            s.pause_total += iv;
            s.pause_longest = s.pause_longest.max(iv);
            continue;
        }
        timed.push((iv, ts, ms(precv - pts) > refresh / 2.0));
    }
    let mut ivs: Vec<f64> = timed.iter().map(|t| t.0).collect();
    s.cadence = cadence(&ivs, refresh);
    let after = late_after(s.cadence.as_ref(), refresh);
    let pace = s.cadence.map_or(1.0, |c| c.refreshes(refresh));
    for &(iv, ts, heard_late) in &timed {
        if refresh > 0.0 && iv > after * refresh {
            s.late += 1;
            s.skipped += ((iv / refresh - pace).round().max(1.0)) as u64;
            if heard_late {
                s.unsure += 1;
            }
            match split {
                Some(e) if ts <= e => s.late_action += 1,
                Some(_) => s.late_hold += 1,
                None => {}
            }
        }
    }
    s.intervals = ivs.len();
    if ivs.is_empty() {
        return s;
    }
    s.drawing = ivs.iter().sum();
    s.mean = s.drawing / ivs.len() as f64;
    ivs.sort_by(f64::total_cmp);
    s.median = percentile(&ivs, 50.0);
    s.p95 = percentile(&ivs, 95.0);
    s.p99 = percentile(&ivs, 99.0);
    s.max = ivs[ivs.len() - 1];
    s
}

fn f1(v: f64) -> String {
    format!("{v:.1}")
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A rate in Hz as the report says it: whole, or to two places.
fn hz_text(hz: f64) -> String {
    if hz.fract() == 0.0 {
        format!("{hz:.0}")
    } else {
        format!("{hz:.2}")
    }
}

/// A steady pace as the report says it: "30 Hz (every 2nd refresh)", or "38 Hz (a frame every 1.6
/// refreshes)" when it is no divisor of the refresh rate (MHZ, the output's in mHz).
fn pace_words(c: &Cadence, mhz: i64, refresh: f64) -> String {
    match c.every {
        Some(n) => format!(
            "{} Hz (every {} refresh)",
            hz_text((mhz as f64 / 1000.0 / f64::from(n) * 100.0).round() / 100.0),
            nth(n)
        ),
        None => format!(
            "{:.0} Hz (a frame every {:.1} refreshes)",
            1000.0 / c.pace,
            c.pace / refresh
        ),
    }
}

/// 2nd, 3rd, 4th...
fn nth(n: u32) -> String {
    match n {
        2 => "2nd".into(),
        3 => "3rd".into(),
        _ => format!("{n}th"),
    }
}

/// When an action ran, in ms from the watch's first frame (the clock of times_ms): it started, it
/// returned, and the hold after it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Action {
    pub start: f64,
    pub end: f64,
    pub hold: f64,
}

/// The report's own lines (the box's and the GPU's follow): REFRESH, IDLE and WATCHED in ms.
pub fn report(
    name: &[u8],
    w: &Watch,
    s: &Stats,
    refresh: f64,
    idle: f64,
    watched: f64,
    action: Option<Action>,
) -> Vec<u8> {
    let hz = hz_text(w.mhz as f64 / 1000.0);
    let mut o = cat!(
        "box '",
        name,
        "': ",
        w.mode,
        "@",
        hz,
        " on ",
        w.output,
        format!(", watched {:.2}s: ", watched / 1000.0)
    );
    if s.frames == 0 {
        o.extend_from_slice(
            b"no frame: nothing on the screen changed (a compositor draws only what changes)\n",
        );
        return o;
    }
    if s.intervals == 0 {
        o.extend_from_slice(
            cat!(
                plural(s.frames, "frame", "frames"),
                ", no two of them close enough to time (frames come only while something changes)\n"
            )
            .as_slice(),
        );
    } else {
        o.extend_from_slice(
            format!(
                "{}, {:.1} a second while it drew ({:.2}s)\n",
                plural(s.frames, "frame", "frames"),
                1000.0 / s.mean,
                s.drawing / 1000.0
            )
            .as_bytes(),
        );
        o.extend_from_slice(
            format!(
                "frame time: median {} ms, p95 {}, p99 {}, max {} (a refresh is {} ms)\n",
                f1(s.median),
                f1(s.p95),
                f1(s.p99),
                f1(s.max),
                f1(refresh)
            )
            .as_bytes(),
        );
        let after = late_after(s.cadence.as_ref(), refresh);
        if let Some(c) = s.cadence {
            o.extend_from_slice(
                cat!(
                    "steady at ",
                    pace_words(&c, w.mhz, refresh),
                    format!(" for {:.0}% of the intervals: ", 100.0 * c.share),
                    if c.every.is_some() {
                        "a redraw paced at a divisor of the refresh, not late frames; "
                    } else {
                        "a redraw at its own pace, not late frames; "
                    },
                    "late counted against it\n"
                )
                .as_slice(),
            );
        }
        if s.late == 0 {
            o.extend_from_slice(
                format!(
                    "late: none of {} came over {after:.1} refreshes ({} ms) after the frame before\n",
                    s.intervals,
                    f1(after * refresh)
                )
                .as_bytes(),
            );
        } else {
            o.extend_from_slice(
                format!(
                    "late: {} of {} ({:.1}%) came over {after:.1} refreshes ({} ms) after the frame before, {} without a frame",
                    s.late,
                    s.intervals,
                    100.0 * s.late as f64 / s.intervals as f64,
                    f1(after * refresh),
                    plural(s.skipped as usize, "refresh", "refreshes"),
                )
                .as_bytes(),
            );
            if s.unsure > 0 {
                o.extend_from_slice(
                    format!(
                        "; {} of them unsure (the watcher heard of the frame before over half a refresh late, and may have missed one)",
                        s.unsure
                    )
                    .as_bytes(),
                );
            }
            o.push(b'\n');
        }
    }
    if let Some(a) = action {
        o.extend_from_slice(
            format!(
                "action: from {:.0} ms to {:.0} ms of the watch (it took {:.0} ms), then a hold of {:.0} ms; late: {} up to its return, {} in the hold\n",
                a.start,
                a.end,
                a.end - a.start,
                a.hold,
                s.late_action,
                s.late_hold
            )
            .as_bytes(),
        );
    }
    if s.pauses > 0 {
        o.extend_from_slice(
            format!(
                "pauses: {} ({:.2}s, the longest {:.0} ms): no frame for over {:.0} ms, the screen idle or stalled; not in the figures above\n",
                s.pauses,
                s.pause_total / 1000.0,
                s.pause_longest,
                idle
            )
            .as_bytes(),
        );
    }
    o
}

/// CLOCK_MONOTONIC in ns: the clock the watcher gives the frames' times on (the box shares it).
pub fn monotonic_ns() -> i64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: clock_gettime writes the timespec we own.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec * 1_000_000_000 + ts.tv_nsec
}

/// What the numbers are not, for this box: said under the report, and in --json's `notes`.
/// The box's screen is slower than the user's monitor (#680): smoothness measured at 60 Hz is not what a
/// 144 Hz desk shows. HZ the box's rate, HOST the monitor's mode (WxH@HZ). Nothing within a tenth
/// (NVIDIA's whole milliseconds: 58.82 for 60, 142.85 for 144).
fn slower_note(hz: f64, host: &[u8]) -> Option<String> {
    let at = host.iter().position(|&c| c == b'@')?;
    let mon = crate::num::awk_num(&host[at + 1..]);
    (hz > 0.0 && hz < mon * 0.9).then(|| {
        format!(
            "this box runs at {} Hz, your monitor at {}: omabox up --new --size host (or omabox mode host) measures at its rate",
            hz_text(hz),
            hz_text(mon)
        )
    })
}

fn notes(interactive: bool, software: Option<&str>) -> Vec<String> {
    let mut n = Vec::new();
    if let Some(r) = software {
        n.push(format!(
            "software rendering ({r}): these are the CPU's frame times, not a GPU's"
        ));
    }
    if interactive {
        n.push(
            "an interactive box draws when your compositor lets it: hidden (its workspace not shown) that is about 15 frames a second whatever it shows, so these are your compositor's pace, not the box's cost (a headless box draws at its own mode's rate)"
                .into(),
        );
    }
    n
}

/// How long frames waits for the watcher's first frame (`ready`): its tool's own worst case, two
/// roundtrips and the first frame at 10 s each (burst.c's FRAME_MS), and a margin.
const READY_SECS: u64 = 35;

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let (mut name, mut mon, mut json) = (Vec::new(), Vec::new(), false);
    let (mut dur, mut hold, mut idle): (Option<i64>, Option<i64>, i64) = (None, None, IDLE_MS);
    let mut act: Option<Vec<Vec<u8>>> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_slice() {
            b"-b" | b"--box" => {
                optarg(ctx, a, args.get(i + 1))?;
                name = args[i + 1].clone();
                i += 1;
            }
            b"--monitor" => {
                optarg(ctx, a, args.get(i + 1))?;
                mon = args[i + 1].clone();
                i += 1;
            }
            b"--hold" => {
                optarg(ctx, a, args.get(i + 1))?;
                match ms_duration(&args[i + 1]).filter(|&x| x <= 60_000) {
                    Some(x) => hold = Some(x),
                    None => {
                        return Err(ctx.die(cat!(
                            "frames: --hold takes a duration up to 60s, like 500ms or 2s, got ",
                            args[i + 1]
                        )));
                    }
                }
                i += 1;
            }
            b"--idle" => {
                optarg(ctx, a, args.get(i + 1))?;
                match ms_duration(&args[i + 1]).filter(|x| (50..=60_000).contains(x)) {
                    Some(x) => idle = x,
                    None => {
                        return Err(ctx.die(cat!(
                            "frames: --idle takes a duration from 50ms to 60s (no frame for longer is a pause, not a late frame; 250ms by default), got ",
                            args[i + 1]
                        )));
                    }
                }
                i += 1;
            }
            b"--json" => json = true,
            b"--" => {
                act = Some(args[i + 1..].to_vec());
                break;
            }
            _ if a.starts_with(b"-") => return Err(unknown_opt(ctx, "frames", a)),
            _ => {
                let d = ms_duration(a).filter(|x| (100..=600_000).contains(x));
                let (Some(d), None) = (d, dur) else {
                    return Err(ctx.die(cat!(
                        "frames: how long to watch, 100ms to 10m, like 5s (a bare number is seconds), or -- ACTION (an omabox command: keys, click, run -d ...), got ",
                        a
                    )));
                };
                dur = Some(d);
            }
        }
        i += 1;
    }
    if act.is_some() && dur.is_some() {
        return Err(
            ctx.die("frames: DURATION or -- ACTION, not both (after an action: --hold DURATION)")
        );
    }
    if act.is_none() && hold.is_some() {
        return Err(
            ctx.die("frames: --hold goes with -- ACTION (how long it watches on after the action)")
        );
    }
    if let Some(a) = &act {
        crate::cmd::record::action_check_as(ctx, "frames", a)?;
        // (as record's: the broker runs no action for a jail)
        if in_jail() {
            ctx.parsed();
            return Err(ctx.die(
                "frames -- ACTION: not for a jailed agent yet (start the action, then: omabox frames DURATION)",
            ));
        }
    }
    select_box(ctx, &name)?;
    need_box(ctx)?;
    crate::trap::stop_on_signals();
    if mon.is_empty() {
        let screen = crate::screen::box_screen(ctx)?;
        mon = crate::cmd::mode::screen_parts(&screen).0.to_vec();
    }
    let mut argv: Vec<Vec<u8>> = vec![
        BOX_BURST.as_bytes().to_vec(),
        b"frames".to_vec(),
        b"--output".to_vec(),
        mon.clone(),
    ];
    match dur.or(act.is_none().then_some(5000)) {
        Some(d) => argv.extend([b"--for".to_vec(), d.to_string().into_bytes()]),
        None => argv.push(b"--tied".to_vec()),
    }
    // The tool beside: its lines read as they come (a long watch is more than a pipe holds), its
    // words kept; `ready` said here, so an action starts on a watched screen. --tied: it ends when
    // its stdin closes, which this process's end does too.
    // (what else drew on the GPU over the watch, #499: read before the watcher starts and after it)
    let share_a = crate::gpushare::snap();
    let (pr, pw) = pipe().map_err(|_| Exit(1))?;
    let (er, ew) = pipe().map_err(|_| Exit(1))?;
    let (tie_r, tie_w) = pipe().map_err(|_| Exit(1))?;
    let c = ctx.clone();
    let tied = act.is_some();
    let tool = std::thread::spawn(move || {
        let stdin = if tied { In::Fd(tie_r) } else { In::Null };
        let r = on_box_bg(
            &c,
            &argv,
            stdin,
            Out::Fd(pw),
            ErrTo::Fd(ew.as_raw_fd()),
            None,
        );
        drop(ew);
        r.rc
    });
    let errs = std::thread::spawn(move || read_all(er, Some(4096)));
    let (tx, rx) = mpsc::channel::<()>();
    let lines = std::thread::spawn(move || {
        let mut rd = std::io::BufReader::new(std::fs::File::from(pr));
        let (mut all, mut line) = (Vec::new(), Vec::new());
        loop {
            line.clear();
            if rd.read_until(b'\n', &mut line).unwrap_or(0) == 0 {
                break;
            }
            if line.starts_with(b"ready ") {
                let _ = tx.send(());
            }
            all.extend_from_slice(&line);
        }
        all
    });
    let mut act_rc = 0;
    // (when the action started and returned, on the frames' clock: #498)
    let mut act_at: Option<(i64, i64, i64)> = None;
    // (the first frame: at most the tool's own worst case, READY_SECS, #523)
    let ready = rx.recv_timeout(Duration::from_secs(READY_SECS)).is_ok();
    if let (true, Some(a)) = (ready, &act) {
        let t_start = monotonic_ns();
        let mut c = crate::sig::omabox_cmd();
        c.arg("-b").arg(std::ffi::OsStr::from_bytes(&ctx.name));
        c.args(a.iter().map(|x| std::ffi::OsStr::from_bytes(x)));
        // (`>&2`: its output on this one's stderr, the report alone on stdout)
        if let Ok(e) = crate::exec::dup_hi(2) {
            c.stdout(std::process::Stdio::from(e));
        }
        act_rc = crate::sig::run_status(c).unwrap_or(127);
        let h = hold.unwrap_or(500);
        act_at = Some((t_start, monotonic_ns(), h));
        crate::trap::sleep(format!("{}.{:03}", h / 1000, h % 1000).as_bytes());
    }
    drop(tie_w);
    let rc = tool.join().unwrap_or(1);
    let raw = lines.join().unwrap_or_default();
    let said = errs.join().unwrap_or_default();
    let w = parse_watch(&raw);
    if rc != 0 || w.ready.is_none() || w.end.is_none() {
        let said = crate::shell::strip_nl(&said);
        let said = said
            .strip_prefix(b"omabox-burst: ")
            .unwrap_or(&said)
            .to_vec();
        if said.starts_with(b"usage: ") {
            return Err(ctx.die(cat!(
                "frames: box '",
                ctx.name,
                "' was started by an omabox whose tools do not time frames: omabox down ",
                ctx.name,
                ", then up again"
            )));
        }
        return Err(ctx.die(cat!(
            "frames: could not watch box '",
            ctx.name,
            "''s screen: ",
            if said.is_empty() {
                format!("the watcher ended {rc}").into_bytes()
            } else {
                said
            }
        )));
    }
    // (#523: a `ready` later than the wait above, the tool then ending cleanly at its stdin's end:
    // the action was never run, which no report of an idle screen may hide)
    if act.is_some() && act_at.is_none() {
        return Err(ctx.die(cat!(
            "frames: the watcher of box '",
            ctx.name,
            "' was not ready in ",
            READY_SECS.to_string(),
            " s: the action was not run"
        )));
    }
    let share_b = crate::gpushare::snap();
    let shared = crate::gpushare::measure(ctx, &share_a, &share_b);
    let refresh = if w.mhz > 0 { 1e6 / w.mhz as f64 } else { 0.0 };
    let s = stats(&w.frames, refresh, idle as f64, act_at.map(|a| a.1));
    let watched = (w.end.unwrap_or(0) - w.ready.map_or(0, |r| r.1)) as f64 / 1e6;
    let t0 = w.ready.map_or(0, |r| r.0);
    let action = act_at.map(|(st, en, h)| Action {
        start: (st - t0) as f64 / 1e6,
        end: (en - t0) as f64 / 1e6,
        hold: h as f64,
    });
    let cost = cost_context(ctx)?;
    let cr: Value = serde_json::from_slice(&cost.cr).unwrap_or(Value::Null);
    let software = (cr["software"] == json!(true)).then(|| {
        let r = cr["renderer"].as_str().unwrap_or("software");
        r.split(" (").next().unwrap_or(r).to_string()
    });
    let interactive = BoxMeta::load(&ctx.d).interactive();
    let mut notes = notes(interactive, software.as_deref());
    // (no desktop to ask, or one that does not answer: nothing said)
    if !interactive && let Ok(host) = crate::exit::muted(|| crate::mon::parse_mode(ctx, b"host")) {
        notes.extend(slower_note(w.mhz as f64 / 1000.0, &host));
    }
    // (one app of a box whose others draw on the GPU, #655)
    notes.extend(
        crate::jobs::cpu_notes(ctx, None)
            .iter()
            .map(|n| String::from_utf8_lossy(n).into_owned()),
    );
    if json {
        let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
        let timed = s.intervals > 0;
        let by_action = |n: usize| {
            if action.is_some() {
                json!(n)
            } else {
                Value::Null
            }
        };
        let v = json!({
            "box": String::from_utf8_lossy(&ctx.name),
            "output": String::from_utf8_lossy(&w.output),
            "mode": String::from_utf8_lossy(&w.mode),
            "refresh_hz": w.mhz as f64 / 1000.0,
            "refresh_ms": r3(refresh),
            "seconds": r3(watched / 1000.0),
            "copy": String::from_utf8_lossy(&w.how),
            "frames": s.frames,
            "intervals": s.intervals,
            "fps": if timed { json!(r3(1000.0 / s.mean)) } else { Value::Null },
            "drawing_seconds": r3(s.drawing / 1000.0),
            "frame_ms": if timed {
                json!({"median": r3(s.median), "p95": r3(s.p95), "p99": r3(s.p99), "max": r3(s.max), "mean": r3(s.mean)})
            } else { Value::Null },
            "cadence": s.cadence.map_or(Value::Null, |c| json!({
                "hz": r3(c.every.map_or(1000.0 / c.pace, |n| w.mhz as f64 / 1000.0 / f64::from(n))),
                "ms": r3(c.pace), "refreshes": r3(c.pace / refresh), "every": c.every, "share": r3(c.share)})),
            "late": {"over_ms": r3(late_after(s.cadence.as_ref(), refresh) * refresh), "count": s.late,
                "percent": if timed { json!(r3(100.0 * s.late as f64 / s.intervals as f64)) } else { Value::Null },
                "refreshes_skipped": s.skipped, "unsure": s.unsure,
                "during_action": by_action(s.late_action), "during_hold": by_action(s.late_hold)},
            "action_start_ms": action.map_or(Value::Null, |a| json!(r3(a.start))),
            "action_end_ms": action.map_or(Value::Null, |a| json!(r3(a.end))),
            "pauses": {"over_ms": idle, "count": s.pauses, "seconds": r3(s.pause_total / 1000.0), "longest_ms": r3(s.pause_longest)},
            "watcher_heard_ms_max": r3(s.heard_max),
            "interactive": interactive,
            "software": software.is_some(),
            "notes": notes,
            "aquamarine": serde_json::from_slice::<Value>(&cost.aq).unwrap_or(Value::Null),
            "render": serde_json::from_slice::<Value>(&cost.rj).unwrap_or(Value::Null),
            "client_render": cr,
            "shared": shared.as_ref().map_or(Value::Null, crate::gpushare::to_json),
            "times_ms": w.frames.iter().map(|f| r3((f.0 - t0) as f64 / 1e6)).collect::<Vec<f64>>(),
        });
        out(cat!(crate::json::pretty(&v), "\n"))?;
    } else {
        out(report(
            &ctx.name,
            &w,
            &s,
            refresh,
            idle as f64,
            watched,
            action,
        ))?;
        for n in &notes {
            out(cat!(n, "\n"))?;
        }
        cost_lines(ctx, &cost)?;
        if let Some(s) = &shared {
            out(crate::gpushare::lines(s))?;
        }
    }
    if act_rc != 0 {
        say(cat!(
            "frames: the action ended ",
            act_rc.to_string(),
            " (the frames watched are above)"
        ));
        return Err(Exit(u8::try_from(act_rc & 0xff).unwrap_or(1)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_slower_than_the_desk() {
        let n = slower_note(60.0, b"3440x1440@144").unwrap();
        assert!(
            n.starts_with("this box runs at 60 Hz, your monitor at 144: omabox up"),
            "{n}"
        );
        assert!(slower_note(58.82, b"1920x1080@60").is_none());
        assert!(slower_note(142.85, b"3440x1440@144").is_none());
        assert!(slower_note(144.0, b"1920x1080@60").is_none());
        assert!(slower_note(60.0, b"").is_none());
    }

    const R: f64 = 1000.0 / 60.0;

    /// Frames at these ms, each heard HEARD ms after it was drawn.
    fn at(ms: &[f64], heard: f64) -> Vec<(i64, i64)> {
        ms.iter()
            .map(|&t| ((t * 1e6) as i64, ((t + heard) * 1e6) as i64))
            .collect()
    }

    #[test]
    fn watch_lines() {
        let w = parse_watch(
            b"watch HEADLESS-2 1920x1080 60000 corner\nready 100 150\nf 200 260\nnoise\nf 300 x\nf 400 410\nend 500\n",
        );
        assert_eq!(w.output, b"HEADLESS-2");
        assert_eq!(w.mode, b"1920x1080");
        assert_eq!((w.mhz, w.how.as_slice()), (60000, &b"corner"[..]));
        assert_eq!(w.ready, Some((100, 150)));
        assert_eq!(w.frames, vec![(200, 260), (400, 410)]);
        assert_eq!(w.end, Some(500));
        // (cut short: no end)
        assert_eq!(
            parse_watch(b"watch A 1x1 0 whole\nready 1 2\nf 3").end,
            None
        );
    }

    #[test]
    fn percentiles_nearest_rank() {
        let v: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentile(&v, 50.0), 50.0);
        assert_eq!(percentile(&v, 95.0), 95.0);
        assert_eq!(percentile(&v, 99.0), 99.0);
        assert_eq!(percentile(&v, 100.0), 100.0);
        assert_eq!(percentile(&[7.0], 99.0), 7.0);
        assert_eq!(percentile(&[1.0, 2.0, 3.0], 50.0), 2.0);
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0], 50.0), 2.0);
        assert_eq!(percentile(&[], 50.0), 0.0);
    }

    #[test]
    fn smooth_has_no_late_frame() {
        let t: Vec<f64> = (0..61).map(|k| f64::from(k) * R).collect();
        let s = stats(&at(&t, 2.0), R, 250.0, None);
        assert_eq!((s.frames, s.intervals), (61, 60));
        assert_eq!((s.late, s.skipped, s.unsure, s.pauses), (0, 0, 0, 0));
        assert!((s.median - R).abs() < 0.01 && (s.max - R).abs() < 0.01);
        assert!((s.drawing - 1000.0).abs() < 0.1);
        assert!((s.heard_max - 2.0).abs() < 0.01);
    }

    #[test]
    fn late_frames_and_the_refreshes_they_skipped() {
        // one frame two refreshes after the one before (1 skipped), one four after (3 skipped)
        let t = [0.0, R, 3.0 * R, 4.0 * R, 8.0 * R, 9.0 * R];
        let s = stats(&at(&t, 1.0), R, 250.0, None);
        assert_eq!((s.frames, s.intervals, s.late, s.skipped), (6, 5, 2, 4));
        assert_eq!(s.unsure, 0);
        assert!((s.max - 4.0 * R).abs() < 0.01);
        assert!((s.median - R).abs() < 0.01);
        // just under the rule: 1.4 refreshes is not late; just over is, and skipped one at least
        let s = stats(&at(&[0.0, 1.4 * R, 2.95 * R], 1.0), R, 250.0, None);
        assert_eq!((s.late, s.skipped), (1, 1));
    }

    #[test]
    fn a_late_frame_after_one_heard_late_is_unsure() {
        let mut f = at(&[0.0, R, 3.0 * R, 4.0 * R], 1.0);
        f[1].1 = f[1].0 + (10.0 * 1e6) as i64; // heard 10 ms after: over half a refresh
        let s = stats(&f, R, 250.0, None);
        assert_eq!((s.late, s.unsure), (1, 1));
        assert!((s.heard_max - 10.0).abs() < 0.01);
    }

    #[test]
    fn pauses_are_not_late_frames_nor_in_the_figures() {
        let t = [0.0, R, 2.0 * R, 2.0 * R + 800.0, 3.0 * R + 800.0];
        let s = stats(&at(&t, 1.0), R, 250.0, None);
        assert_eq!((s.frames, s.intervals, s.late, s.pauses), (5, 3, 0, 1));
        assert!((s.pause_total - 800.0).abs() < 0.01 && (s.pause_longest - 800.0).abs() < 0.01);
        assert!((s.max - R).abs() < 0.01);
        // --idle longer: the same gap is a late frame
        let s = stats(&at(&t, 1.0), R, 1000.0, None);
        assert_eq!((s.intervals, s.late, s.pauses, s.skipped), (4, 1, 0, 47));
    }

    #[test]
    fn nothing_drawn() {
        assert_eq!(stats(&[], R, 250.0, None), Stats::default());
        let s = stats(&at(&[5.0], 1.0), R, 250.0, None);
        assert_eq!((s.frames, s.intervals, s.late), (1, 0, 0));
        // two frames a pause apart: none to time
        let s = stats(&at(&[0.0, 900.0], 1.0), R, 250.0, None);
        assert_eq!((s.frames, s.intervals, s.pauses), (2, 0, 1));
    }

    fn text(w: &Watch, s: &Stats) -> String {
        String::from_utf8(report(b"b", w, s, R, 250.0, 5000.0, None)).unwrap()
    }

    #[test]
    fn report_words() {
        let w = Watch {
            output: b"HEADLESS-2".to_vec(),
            mode: b"1920x1080".to_vec(),
            mhz: 60000,
            ..Watch::default()
        };
        assert_eq!(
            text(&w, &Stats::default()),
            "box 'b': 1920x1080@60 on HEADLESS-2, watched 5.00s: no frame: nothing on the screen changed (a compositor draws only what changes)\n"
        );
        let t: Vec<f64> = (0..61).map(|k| f64::from(k) * R).collect();
        assert_eq!(
            text(&w, &stats(&at(&t, 2.0), R, 250.0, None)),
            "box 'b': 1920x1080@60 on HEADLESS-2, watched 5.00s: 61 frames, 60.0 a second while it drew (1.00s)\n\
             frame time: median 16.7 ms, p95 16.7, p99 16.7, max 16.7 (a refresh is 16.7 ms)\n\
             late: none of 60 came over 1.5 refreshes (25.0 ms) after the frame before\n"
        );
        let mut f = at(&[0.0, R, 3.0 * R, 4.0 * R, 4.0 * R + 800.0], 1.0);
        f[1].1 = f[1].0 + 10_000_000;
        assert_eq!(
            text(&w, &stats(&f, R, 250.0, None)),
            "box 'b': 1920x1080@60 on HEADLESS-2, watched 5.00s: 5 frames, 45.0 a second while it drew (0.07s)\n\
             frame time: median 16.7 ms, p95 33.3, p99 33.3, max 33.3 (a refresh is 16.7 ms)\n\
             late: 1 of 3 (33.3%) came over 1.5 refreshes (25.0 ms) after the frame before, 1 refresh without a frame; 1 of them unsure (the watcher heard of the frame before over half a refresh late, and may have missed one)\n\
             pauses: 1 (0.80s, the longest 800 ms): no frame for over 250 ms, the screen idle or stalled; not in the figures above\n"
        );
        let w2 = Watch {
            mhz: 59940,
            ..Watch::default()
        };
        assert!(text(&w2, &stats(&at(&[0.0, 900.0], 1.0), R, 250.0, None)).contains(
            "@59.94 on , watched 5.00s: 2 frames, no two of them close enough to time (frames come only while something changes)\npauses: 1 "
        ));
    }

    /// Frames at T0 + each of IVS (ms) in turn.
    fn paced(ivs: &[f64]) -> Vec<f64> {
        let mut t = vec![0.0];
        for iv in ivs {
            t.push(t[t.len() - 1] + iv);
        }
        t
    }

    /// A little jitter, the same each run: +-J ms.
    fn jitter(k: usize, j: f64) -> f64 {
        [0.0, 0.6, -0.4, 1.0, -1.0, 0.3, -0.7, 0.8][k % 8] * j
    }

    #[test]
    fn cadence_steady_60_is_none() {
        let ivs: Vec<f64> = (0..120).map(|k| R + jitter(k, 0.5)).collect();
        assert_eq!(cadence(&ivs, R), None);
        let s = stats(&at(&paced(&ivs), 1.0), R, 250.0, None);
        assert_eq!((s.cadence, s.late), (None, 0));
    }

    #[test]
    fn cadence_steady_30_is_every_2nd_and_not_late() {
        // (#498: 521 of 521 late before)
        let ivs: Vec<f64> = (0..120).map(|k| 2.0 * R + jitter(k, 1.0)).collect();
        let c = cadence(&ivs, R).unwrap();
        assert_eq!((c.every, c.share), (Some(2), 1.0));
        assert!((c.pace - 2.0 * R).abs() < 1.1);
        let s = stats(&at(&paced(&ivs), 1.0), R, 250.0, None);
        assert_eq!(
            (s.cadence.and_then(|c| c.every), s.late, s.skipped),
            (Some(2), 0, 0)
        );
        // 20 Hz: every 3rd
        let ivs: Vec<f64> = (0..30).map(|_| 3.0 * R).collect();
        assert_eq!(cadence(&ivs, R).and_then(|c| c.every), Some(3));
        // too few to call
        assert_eq!(cadence(&[2.0 * R; 7], R), None);
    }

    #[test]
    fn cadence_at_its_own_pace() {
        // a headless box has no vblank: a client paced at 26 ms is 1.6 refreshes, no divisor
        let ivs: Vec<f64> = (0..60).map(|k| 26.0 + jitter(k, 1.0)).collect();
        let c = cadence(&ivs, R).unwrap();
        assert_eq!(c.every, None);
        let s = stats(&at(&paced(&ivs), 1.0), R, 250.0, None);
        assert_eq!(s.late, 0);
        let w = Watch {
            mhz: 60000,
            ..Watch::default()
        };
        assert!(text(&w, &s).contains("\nsteady at 38 Hz (a frame every 1.6 refreshes) for 100% of the intervals: a redraw at its own pace, not late frames; late counted against it\nlate: none of 60 came over 2.1 refreshes (34.3 ms)"), "{}", text(&w, &s));
    }

    #[test]
    fn cadence_30_with_a_real_stall_counts_it_late() {
        let mut ivs: Vec<f64> = (0..60).map(|k| 2.0 * R + jitter(k, 1.0)).collect();
        ivs[20] = 6.0 * R; // 100 ms: two frames of the pace missed
        ivs[40] = 3.0 * R; // one refresh behind the pace
        let s = stats(&at(&paced(&ivs), 1.0), R, 250.0, None);
        assert_eq!(s.cadence.and_then(|c| c.every), Some(2));
        assert_eq!((s.late, s.skipped), (2, 5));
        assert!((late_after(s.cadence.as_ref(), R) - 2.5).abs() < 1e-9);
        assert!((late_after(None, R) - LATE).abs() < 1e-9);
    }

    #[test]
    fn cadence_30_under_load_is_still_its_pace() {
        // (#522, finding 795) a client on its own 30 Hz clock in a box on a machine at load 31: the
        // intervals jitter by up to half a refresh around the pace, a few frames come late
        let ivs = [
            31.5, 34.2, 40.9, 31.9, 31.5, 32.1, 30.2, 34.3, 32.6, 38.4, 36.0, 26.0, 35.5, 30.9,
            33.9, 36.9, 39.0, 31.5, 24.3, 38.6, 28.2, 31.7, 36.0, 35.0, 33.0, 35.2, 29.9, 34.3,
            34.4, 34.0, 30.5, 53.0, 44.0, 39.2, 32.3, 37.6, 28.5, 40.3, 47.3, 53.7, 44.2, 31.1,
            33.5, 41.5, 47.7, 26.0, 44.0, 25.0, 35.7, 30.0, 31.2, 33.2, 33.1, 32.3, 33.2, 32.9,
        ];
        let c = cadence(&ivs, R).unwrap();
        assert_eq!(c.every, Some(2));
        assert!(c.share >= 0.8, "{c:?}");
        let s = stats(&at(&paced(&ivs), 1.0), R, 250.0, None);
        assert_eq!(s.late, 7);
        // no pace at all, frames anywhere from 1.5 to 5 refreshes apart: none
        let ivs: Vec<f64> = (0..60).map(|k| 25.0 + (k * 37 % 60) as f64).collect();
        assert_eq!(cadence(&ivs, R), None);
    }

    #[test]
    fn cadence_jittery_60_is_none_and_late_as_before() {
        // mostly every refresh, every fifth one a refresh late: not a pace, late frames
        let ivs: Vec<f64> = (0..100)
            .map(|k| {
                if k % 5 == 0 {
                    2.0 * R
                } else {
                    R + jitter(k, 2.0)
                }
            })
            .collect();
        assert_eq!(cadence(&ivs, R), None);
        let s = stats(&at(&paced(&ivs), 1.0), R, 250.0, None);
        assert_eq!((s.cadence, s.late, s.skipped), (None, 20, 20));
        // half and half: no pace either
        let ivs: Vec<f64> = (0..100)
            .map(|k| if k % 2 == 0 { 2.0 * R } else { R })
            .collect();
        assert_eq!(cadence(&ivs, R), None);
    }

    #[test]
    fn late_split_at_the_action_return() {
        // late frames at 3R and 8R; the action returned at 5R: one each side
        let t = [0.0, R, 3.0 * R, 4.0 * R, 5.0 * R, 6.0 * R, 8.0 * R, 9.0 * R];
        let split = Some((5.0 * R * 1e6) as i64);
        let s = stats(&at(&t, 1.0), R, 250.0, split);
        assert_eq!((s.late, s.late_action, s.late_hold), (2, 1, 1));
        // a late frame right at the return counts as the action's
        let s = stats(&at(&t, 1.0), R, 250.0, Some((3.0 * R * 1e6) as i64));
        assert_eq!((s.late_action, s.late_hold), (1, 1));
        // no action: neither
        let s = stats(&at(&t, 1.0), R, 250.0, None);
        assert_eq!((s.late, s.late_action, s.late_hold), (2, 0, 0));
    }

    #[test]
    fn report_says_the_pace_and_the_action() {
        let w = Watch {
            output: b"HEADLESS-2".to_vec(),
            mode: b"1920x1080".to_vec(),
            mhz: 60000,
            ..Watch::default()
        };
        let ivs: Vec<f64> = (0..30).map(|_| 2.0 * R).collect();
        let s = stats(
            &at(&paced(&ivs), 1.0),
            R,
            250.0,
            Some((10.0 * R * 1e6) as i64),
        );
        let a = Action {
            start: 3.2,
            end: 120.4,
            hold: 700.0,
        };
        let t = String::from_utf8(report(b"b", &w, &s, R, 250.0, 5000.0, Some(a))).unwrap();
        assert!(t.contains("\nsteady at 30 Hz (every 2nd refresh) for 100% of the intervals: a redraw paced at a divisor of the refresh, not late frames; late counted against it\nlate: none of 30 came over 2.5 refreshes (41.7 ms) after the frame before\n"), "{t}");
        assert!(t.ends_with("action: from 3 ms to 120 ms of the watch (it took 117 ms), then a hold of 700 ms; late: 0 up to its return, 0 in the hold\n"), "{t}");
        assert_eq!(nth(4), "4th");
        assert_eq!(hz_text(59.94 / 2.0), "29.97");
    }

    #[test]
    fn notes_say_what_the_numbers_are_not() {
        assert!(notes(false, None).is_empty());
        let n = notes(true, Some("llvmpipe"));
        assert!(n[0].starts_with("software rendering (llvmpipe): these are the CPU's frame times"));
        assert!(n[1].contains("about 15 frames a second"));
    }
}
