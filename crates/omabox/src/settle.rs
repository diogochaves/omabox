//! The screen's watch (finding 82): omabox-still in the box, for `wait still|change` and an action's
//! --wait (keys, click, scroll, drag, run -d). Its options where a command parses its own
//! (settle_opt, settle_opts_check, settle_in_window, mask_arg), the tool started and its `ready` read
//! (settle_begin), its answer in words (settle_end, settle_sent), and, for an action, what the
//! desktop did meanwhile (#274: desk_snap before the input, desk_facts and desk_target after). As
//! bin/omabox's SETTLE_* globals and functions, one struct here.

use crate::boxes::{BoxSys, RealBox};
use crate::boxmeta::BoxMeta;
use crate::cat;
use crate::desk::{Target, desk_facts, desk_snap, desk_target_with};
use crate::exec::{ErrTo, In, Out, on_box, pipe};
use crate::exit::{Ctx, Exit, Res, out, say};
use crate::hypr::{hung_text_with, hypr_answers_with, hypr_json};
use crate::jobs::job_failed;
use crate::jq::{self, Args};
use crate::num::{ms_duration, ms_s, read, xywh_less, xywh_words};
use crate::procfs;
use crate::shell::{self, dec};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const BOX_STILL: &str = "/opt/omabox/bin/omabox-still";
/// --timeout and the like: 10 min at most.
pub const WAIT_MAX_MS: i64 = 600_000;

/// Milliseconds on the monotonic clock since this process first asked: what a deadline or an interval
/// is measured with (finding 450); now_ms is for a time written out.
pub fn mono_ms() -> i64 {
    i64::try_from(mono_ns() / 1_000_000).unwrap_or(i64::MAX)
}

/// mono_ms in nanoseconds.
pub fn mono_ns() -> i128 {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    i128::try_from(T0.get_or_init(std::time::Instant::now).elapsed().as_nanos())
        .unwrap_or(i128::MAX)
}

/// `date +%s%3N`: a time written out (a mark, a stamp); never a deadline (mono_ms).
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(0))
        .unwrap_or(0)
}

/// A deadline N seconds from now, on the monotonic clock (finding 450: bash's `end=$((SECONDS + N))`
/// then `[ $SECONDS -lt $end ]` counted whole seconds of the wall clock, so a wait ended 0 to 1 s
/// short of N, and a clock step moved it).
pub fn after(n: u64) -> std::time::Instant {
    std::time::Instant::now() + std::time::Duration::from_secs(n)
}

/// Whether deadline D has come.
pub fn past(d: std::time::Instant) -> bool {
    std::time::Instant::now() >= d
}

/// F tried, then again EVERY apart, till it answers or FOR_ has passed on the monotonic clock: its
/// answer, or None (its last try made at the deadline, not before). A try's own time counts against
/// FOR_ (design-8: a counted loop's "N x EVERY" was N x (the try + EVERY), a slow hyprctl's
/// seconds more), so the wait is FOR_ and the last try at most. Asleep through sig::sleep in between:
/// a trap on its way parks main there.
pub fn poll<T>(every: Duration, for_: Duration, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    match try_poll(every, for_, || Ok::<_, std::convert::Infallible>(f())) {
        Ok(v) => v,
        Err(e) => match e {},
    }
}

/// poll with a try that can fail: its first error ends the wait, and is the answer.
pub fn try_poll<T, E>(
    every: Duration,
    for_: Duration,
    mut f: impl FnMut() -> Result<Option<T>, E>,
) -> Result<Option<T>, E> {
    let end = Instant::now() + for_;
    loop {
        if let Some(v) = f()? {
            return Ok(Some(v));
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(None);
        }
        crate::sig::sleep(every.min(left));
    }
}

/// geom_parse: a -g value as its X Y W H, from grim's "X,Y WxH" or X,Y,W,H and X,Y W,H (#27); each a
/// number 64 bits hold (finding 448: bash's arithmetic wrapped past them).
pub fn geom_parse(v: &[u8]) -> Option<[Vec<u8>; 4]> {
    let re = shell::Re::new(r"^(-?[0-9]+),(-?[0-9]+)[\ ,]([1-9][0-9]*)[x,]([1-9][0-9]*)$")?;
    let m = re.captures(v, false)?;
    let g = |i: usize| {
        m.get(i)
            .copied()
            .flatten()
            .map(|(a, b)| v[a..b].to_vec())
            .unwrap_or_default()
    };
    let all = [g(1), g(2), g(3), g(4)];
    all.iter().all(|n| shell::dec(n).is_some()).then_some(all)
}

/// geom_parse's answer as grim's "X,Y WxH", its numbers as read (`010` is 10: #384).
pub fn geom_text(g: &[Vec<u8>; 4]) -> Vec<u8> {
    let n = |v: &[u8]| dec(v).map_or_else(|| v.to_vec(), |n| n.to_string().into_bytes());
    cat!(n(&g[0]), ",", n(&g[1]), " ", n(&g[2]), "x", n(&g[3]))
}

/// `${g// /,}` of geom_parse's answer: omabox-still's X,Y,W,H.
pub fn geom_csv(g: &[Vec<u8>; 4]) -> Vec<u8> {
    g.join(&b',')
}

/// `IFS=, read -r A B C D <<<"$V"`: four fields, the last taking the rest.
fn csv4(v: &[u8]) -> [Vec<u8>; 4] {
    let line = v.split(|&c| c == b'\n').next().unwrap_or_default();
    let mut it = line.splitn(4, |&c| c == b',');
    let mut f = || it.next().unwrap_or_default().to_vec();
    [f(), f(), f(), f()]
}

/// rects_meet A B: whether two X,Y,W,H rectangles overlap; None where a number is none (dec).
pub fn rects_meet(a: &[u8], b: &[u8]) -> Option<bool> {
    let n = |v: &[Vec<u8>; 4]| -> Option<[i64; 4]> {
        Some([dec(&v[0])?, dec(&v[1])?, dec(&v[2])?, dec(&v[3])?])
    };
    let [ax, ay, aw, ah] = n(&csv4(a))?;
    let [bx, by, bw, bh] = n(&csv4(b))?;
    Some(
        ax < bx.saturating_add(bw)
            && bx < ax.saturating_add(aw)
            && ay < by.saturating_add(bh)
            && by < ay.saturating_add(ah),
    )
}

/// cursor_rect "X Y": where the software cursor is drawn (findings 82, 305), as omabox-still's
/// rectangle around the point.
pub fn cursor_rect(p: &[u8]) -> Option<Vec<u8>> {
    let sp = p.iter().rposition(|&c| c == b' ').unwrap_or(0);
    let fp = p.iter().position(|&c| c == b' ').map_or(p.len(), |i| i + 1);
    let x = dec(&p[..sp])?;
    let y = dec(&p[fp.min(p.len())..])?;
    Some(format!("{},{},64,64", x.saturating_sub(16), y.saturating_sub(16)).into_bytes())
}

/// cursor_now: where the pointer is, "X Y" (nothing when it is not two numbers); a box not answering
/// ends the command (hypr_json), as does jq failing (`p=$(cursor_now) || exit $?`).
pub fn cursor_now(ctx: &Ctx) -> Res<Vec<u8>> {
    let j = shell::strip_nl(&hypr_json(ctx, &["cursorpos"])?);
    let r = jq::jq(
        &["-r", crate::jqprog::CURSOR_JQ],
        Some(&j),
        jq::Err::Inherit,
    );
    if !r.ok() {
        return Err(Exit(u8::try_from(r.rc).unwrap_or(1)));
    }
    Ok(r.text())
}

/// ws_text WS: a workspace in words.
pub fn ws_text(ws: &[u8]) -> Vec<u8> {
    if ws == b"special:scratchpad" {
        return b"the scratchpad (SUPER+S shows it)".to_vec();
    }
    if let Some(s) = ws.strip_prefix(b"special:") {
        return cat!(
            "special workspace ",
            s,
            ", which the bar widget's Show opens and a workspace switch hides"
        );
    }
    cat!("workspace ", ws)
}

/// Why a window on special workspace WS gets no frame, when it is this (finding 922): the user's
/// desktop shows another special workspace, and Hyprland 0.57.2 then counts every window on a
/// special workspace as drawn, so its render_unfocused frames skip them, while it draws only the
/// one shown. Read-only on the host (hyprctl -j monitors); nothing when WS is not special, the host
/// cannot be read (a jailed caller) or shows no other.
pub fn special_shown_text(ctx: &Ctx, ws: &[u8]) -> Option<Vec<u8>> {
    if !ws.starts_with(b"special:") {
        return None;
    }
    let (rc, mons) = crate::host::host_query(ctx, crate::host::Query::Monitors, true);
    if rc != 0 {
        return None;
    }
    other_special(&mons, ws).map(|x| {
        cat!(
            "special workspace ",
            x,
            " is open on the desktop, and Hyprland draws no other hidden special workspace meanwhile; it resumes when ",
            x,
            " is closed"
        )
    })
}

/// The no-frame words of `pixel`, `find` and `record` for an interactive box hidden on a special
/// workspace while the desktop shows another (#594, finding 922), as shot says them: ` (WS): WHY:
/// try again later or ask the user; never switch ...`. None for a headless box, a box on a
/// numbered workspace, or when special_shown_text has nothing.
pub fn special_no_frame_text(ctx: &Ctx) -> Option<Vec<u8>> {
    let m = BoxMeta::load(&ctx.d);
    if !m.interactive() {
        return None;
    }
    special_shown_text(ctx, &m.workspace).map(|why| {
        cat!(
            " (",
            ws_text(&m.workspace),
            "): ",
            why,
            ": try again later or ask the user; never switch the user's workspace or focus to get one"
        )
    })
}

/// The first special workspace MONS (`hyprctl -j monitors`) shows that is not OWN, its name
/// without `special:`.
fn other_special(mons: &[u8], own: &[u8]) -> Option<Vec<u8>> {
    let Ok(serde_json::Value::Array(a)) = serde_json::from_slice(mons) else {
        return None;
    };
    a.iter()
        .filter_map(|m| m.get("specialWorkspace")?.get("name")?.as_str())
        .find(|s| !s.is_empty() && s.as_bytes() != own)
        .map(|s| s.strip_prefix("special:").unwrap_or(s).as_bytes().to_vec())
}

/// kill_tree PID: PID, a child of this process, and everything under it, the children first. Each
/// pinned by a pidfd while it is its parent's child (#377): a pid reaped and reused since it was
/// stored is no child of ours, and is left.
pub fn kill_tree(pid: &[u8]) {
    let me = std::process::id().to_string().into_bytes();
    if let Some(p) = pin_child(pid, &me) {
        kill_pinned(&p);
    }
}

/// PID pinned while PARENT's child.
fn pin_child(pid: &[u8], parent: &[u8]) -> Option<crate::pidfd::Pidfd> {
    crate::pidfd::Pidfd::pin(pid, || procfs::proc_ppid(pid).is_some_and(|p| p == parent))
}

fn kill_pinned(p: &crate::pidfd::Pidfd) {
    for c in procfs::children(p.pid()) {
        if let Some(c) = pin_child(&c, p.pid()) {
            kill_pinned(&c);
        }
    }
    p.signal(libc::SIGKILL);
}

/// One line of the tool's, as `IFS= read -r -t 1` gives it: a whole line, what came of one before
/// the second was over, or what came of one before the end.
pub enum Got {
    Line(Vec<u8>),
    Timeout(Vec<u8>),
    Eof(Vec<u8>),
}

/// The tool's stdout and stderr (SETTLE_OUT), read a line at a time (and with_mods' keyboard tool's,
/// drag --shot's pointer tool's).
pub struct Lines {
    fd: OwnedFd,
    buf: Vec<u8>,
    eof: bool,
}

impl Lines {
    pub fn new(fd: OwnedFd) -> Lines {
        Lines {
            fd,
            buf: Vec::new(),
            eof: false,
        }
    }

    pub fn read(&mut self, t: Duration) -> Got {
        let end = Instant::now() + t;
        loop {
            if let Some(i) = self.buf.iter().position(|&c| c == b'\n') {
                let mut l: Vec<u8> = self.buf.drain(..=i).collect();
                l.pop();
                return Got::Line(l);
            }
            if self.eof {
                return Got::Eof(std::mem::take(&mut self.buf));
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Got::Timeout(std::mem::take(&mut self.buf));
            }
            let mut pfd = libc::pollfd {
                fd: self.fd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let ms = libc::c_int::try_from(left.as_millis().max(1)).unwrap_or(1000);
            // SAFETY: one pollfd of ours.
            if unsafe { libc::poll(&mut pfd, 1, ms) } <= 0 {
                continue;
            }
            let mut tmp = [0u8; 4096];
            // SAFETY: tmp is ours, its length given.
            let n = unsafe { libc::read(self.fd.as_raw_fd(), tmp.as_mut_ptr().cast(), tmp.len()) };
            match n {
                0 => self.eof = true,
                n if n < 0 => {
                    if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                        self.eof = true;
                    }
                }
                // (read drops NUL bytes)
                n => self.buf.extend(
                    tmp[..usize::try_from(n).unwrap_or(0)]
                        .iter()
                        .filter(|&&c| c != 0),
                ),
            }
        }
    }
}

/// The tool running: its stdin held here (SETTLE_IN: its end, --tied), its output read here
/// (SETTLE_OUT), the background on_box that runs it, and that one's pid (SETTLE_PID's
/// tree).
struct Tool {
    input: Option<OwnedFd>,
    lines: Lines,
    thread: JoinHandle<()>,
    pid: Arc<AtomicI32>,
}

/// SETTLE_*: what one command's watch holds.
#[derive(Default)]
pub struct Settle {
    /// SETTLE_FACTS: the action (keys, click, scroll, drag, run), empty for `wait`.
    pub facts: &'static str,
    /// SETTLE_FXY: the point ("X Y") of click, scroll, drag's start; SETTLE_FPID: run -d's job.
    pub fxy: Vec<u8>,
    pub fpid: Vec<u8>,
    /// SETTLE_ARGS, SETTLE_JSON, SETTLE_WAIT, SETTLE_TOOK, SETTLE_REGION, SETTLE_WINDOW,
    /// SETTLE_ORIGIN ("X Y").
    pub args: Vec<Vec<u8>>,
    pub json: bool,
    pub wait: bool,
    pub took: usize,
    pub region: bool,
    pub window: bool,
    pub origin: Option<(Vec<u8>, Vec<u8>)>,
    /// MASKS: --ignore regions so far.
    pub masks: usize,
    /// SETTLE_LOOKED: a 124 said where the input went and that nothing moved.
    pub looked: bool,
    /// What the action did all the same was said by end (#685).
    pub told: bool,
    /// --expect tree TEXT (#319): the text the tree holds once the screen settled, read in the window
    /// EXPECT_SELS picks (the action's) or on the layer EXPECT_LAYER, else the active window.
    pub expect: Vec<u8>,
    pub expect_sels: Vec<Vec<u8>>,
    pub expect_layer: Vec<u8>,
    /// --tree (#288): the same window's tree read before the input and once the screen settled,
    /// what changed in it said; TREE_SECRET: the input held a secret (keys --pass), no text shown.
    pub tree: bool,
    pub tree_secret: bool,
    /// wait still|change (#487): an app Hyprland holds as not responding is no screen settled or
    /// changed: None, not asked; Some(empty), any app's; Some(ADDRS), the app of those windows.
    pub anr: Option<Vec<Vec<u8>>>,
    /// The answer kept, not printed (press, #597: it prints its own): `said` holds the tool's result
    /// and reason (`unsatisfied nothing`: no change began within --start) and the message.
    pub quiet: bool,
    pub said: Option<(Vec<u8>, Vec<u8>, Vec<u8>)>,
    /// Where the screen last changed, as its words (`12,30 80x34`); empty: nowhere, or not known.
    pub changed_at: Vec<u8>,
    tree_before: Option<Result<crate::treewait::Snap, Vec<u8>>>,
    snap: Option<JoinHandle<Vec<u8>>>,
    before: Vec<u8>,
    line: Vec<u8>,
    err: Vec<u8>,
    t0: i64,
    tool: Option<Tool>,
    /// run -d --wait after a splash (#661): the first watch's start, once a window of the app's came and
    /// went and the wait went on to the next.
    first_t0: Option<i64>,
}

/// Whether snapshot NOW has a mapped window BEFORE had not, or a drawn layer of a program that had none,
/// or of another name than those drawn (a menu the command opened through the running shell, whose
/// process has the bar too). A toast or an OSD is not the app drawing (#670). Windows by their process
/// and id too: a new one often gets the address of the one just closed.
fn opened_now(before: &[u8], now: &[u8]) -> bool {
    if now.is_empty() {
        return false;
    }
    let r = Args::new(&["-n"])
        .kv("--argjson", "b", before)
        .kv("--argjson", "a", now)
        .arg(
            r#"def ls: [.layers[]?.levels[]?[]?];
            def drawn: .w > 1 and .h > 1;
            def toast: .namespace // "" | test("notif|toast|osd|mako|dunst"; "i");
            def same($o): .address == $o.address and .pid == $o.pid and .stableId == $o.stableId;
            [$b.clients[]? | select(.mapped)] as $o | ($b | ls) as $l
            | any($a.clients[]?; .mapped and (. as $x | all($o[]; same($x) | not)))
              or any($a | ls[]; drawn and (toast | not) and (. as $n
                | ($n.pid != null and all($l[]; .pid != $n.pid))
                  or all($l[]; (drawn | not) or .namespace != $n.namespace)))"#,
        )
        .run(None, jq::Err::Null);
    r.ok() && r.text() == b"true"
}

/// The words for a dialog of the same app over the window TG (desk_target's object) names, in the
/// snapshot AFTER: a floating window of its process that is not it, on a workspace shown (#663). Empty
/// for none.
fn held_by_dialog(tg: &[u8], after: &[u8]) -> Vec<u8> {
    if tg.is_empty() || after.is_empty() {
        return Vec::new();
    }
    let r = Args::new(&["-n", "-r"])
        .kv("--argjson", "t", tg)
        .kv("--argjson", "a", after)
        .arg(crate::jqprog::DIALOG_OVER_JQ)
        .run(None, jq::Err::Null);
    if r.ok() { r.text() } else { Vec::new() }
}

/// How long run -d --wait waits for the next window once the app's first one closed again (#661), or
/// for its first when only another's closing was seen (#670).
const NEXT_WINDOW: Duration = Duration::from_secs(5);

/// How long before the watch a window's closing may still be on the screen, fading out (#670), in ms:
/// Hyprland's default animation is 0.8 s.
const FADE_MS: i64 = 1500;

/// Whether the events log LOG has a window closed at SINCE (ms since the epoch) or later. Its lines
/// are `SECONDS.MILLIS EVENT>>DATA`, in order: read from the end.
fn closed_since(log: &[u8], since: i64) -> bool {
    for l in log.rsplit(|&c| c == b'\n') {
        let mut w = l.splitn(2, |&c| c == b' ');
        let (t, ev) = (w.next().unwrap_or_default(), w.next().unwrap_or_default());
        let digits: Vec<u8> = t.iter().copied().filter(|&c| c != b'.').collect();
        // (the empty end, or a line cut short)
        let (Some(t), false) = (shell::dec(&digits), ev.is_empty()) else {
            continue;
        };
        if t < since {
            return false;
        }
        if ev.starts_with(b"closewindow>>") {
            return true;
        }
    }
    false
}

/// Why a screen that settled after run -d is not the app drawn: no window or layer of its own is open.
#[derive(Clone, Copy, PartialEq)]
enum Undrawn {
    /// One came and went (a splash, #661).
    Splash,
    /// None came, and another window closed just before the watch or in it: its fading out is a
    /// change of the screen too (#670).
    OtherClosed,
}

/// The answer LINE of a watch that began MS after the first one, its times from the first's start.
fn shift_times(line: &[u8], ms: i64) -> Vec<u8> {
    let words = line.split(|&c| c == b' ').map(|w| {
        for k in [&b"t="[..], b"first=", b"last="] {
            if let Some(n) = w.strip_prefix(k).and_then(shell::dec) {
                return cat!(k, (n + ms).to_string());
            }
        }
        w.to_vec()
    });
    words.collect::<Vec<_>>().join(&b' ')
}

impl Settle {
    /// mask_arg GEOM: an --ignore region (#131) as omabox-still's X,Y,W,H; at most 16.
    pub fn mask_arg(&mut self, ctx: &Ctx, g: &[u8]) -> Res<Vec<u8>> {
        let Some(p) = geom_parse(g) else {
            return Err(ctx.die(cat!("--ignore is \"X,Y WxH\" (or X,Y,W,H), got ", g)));
        };
        self.masks += 1;
        if self.masks > 16 {
            return Err(ctx.die("--ignore: at most 16 regions"));
        }
        Ok(geom_csv(&p))
    }

    /// settle_opt OPT [VALUE]: --wait's options, taken where the command parses its own; `took`, how
    /// many words (0: not one of these).
    pub fn opt(&mut self, ctx: &Ctx, args: &[Vec<u8>]) -> Res<()> {
        self.took = 1;
        let o = args.first().map(Vec::as_slice).unwrap_or_default();
        let v = args.get(1);
        match o {
            b"--ignore" => {
                let Some(v) = v else {
                    return Err(ctx.die("--ignore takes a region: \"X,Y WxH\""));
                };
                let m = self.mask_arg(ctx, v)?;
                self.args.extend([b"--mask".to_vec(), m]);
                self.took = 2;
            }
            b"-g" => {
                let Some(g) = v.and_then(|v| geom_parse(v)) else {
                    return Err(ctx.die(
                        "-g is \"X,Y WxH\" (or X,Y,W,H): the part of the screen --wait watches",
                    ));
                };
                if self.region {
                    return Err(ctx.die("-g once: one region is watched"));
                }
                self.args.extend([b"--region".to_vec(), geom_csv(&g)]);
                self.region = true;
                self.took = 2;
            }
            b"--wait" => self.wait = true,
            b"--json" => self.json = true,
            b"--start" | b"--quiet" | b"--timeout" => {
                let Some(ms) = v.and_then(|v| ms_duration(v)) else {
                    return Err(ctx.die(cat!(o, " takes a duration: 300ms, 2s, 1m")));
                };
                if ms > WAIT_MAX_MS {
                    return Err(ctx.die(cat!(o, " is at most 10m")));
                }
                self.args.extend([o.to_vec(), ms.to_string().into_bytes()]);
                self.took = 2;
            }
            b"--strict" => self.args.push(b"--strict".to_vec()),
            b"--tree" => self.tree = true,
            b"--expect" => {
                let t = args.get(2).filter(|t| !t.is_empty());
                let (Some(b"tree"), Some(t)) = (v.map(Vec::as_slice), t) else {
                    return Err(ctx.die(
                        "--expect takes tree TEXT (as tree --find takes it): --expect tree '\"Dark mode\" [checked]'",
                    ));
                };
                if !self.expect.is_empty() {
                    return Err(ctx.die("--expect once: one text is looked for"));
                }
                self.expect = t.clone();
                self.took = 3;
            }
            _ => self.took = 0,
        }
        Ok(())
    }

    /// settle_opts_check [WINDOWS]: the options go with --wait; with one --window selector, -g and
    /// --ignore are the window's coordinates; an --ignore that misses -g's region is said (#162).
    pub fn opts_check(&mut self, ctx: &Ctx, windows: usize) -> Res<()> {
        if !self.wait
            && !(self.args.is_empty() && !self.json && self.expect.is_empty() && !self.tree)
        {
            return Err(ctx.die(
                "--start, --quiet, --timeout, --strict, --ignore, -g, --json, --expect and --tree go with --wait",
            ));
        }
        if windows != 0 {
            self.window = true;
        }
        let n = self.args.len();
        let mut region: Vec<u8> = Vec::new();
        for i in 0..n.saturating_sub(1) {
            if self.args[i] == b"--region" {
                region = self.args[i + 1].clone();
            }
        }
        if region.is_empty() {
            return Ok(());
        }
        for i in 0..n.saturating_sub(1) {
            if self.args[i] != b"--mask" {
                continue;
            }
            match rects_meet(&self.args[i + 1], &region) {
                Some(true) => continue,
                Some(false) => {}
                // (geom_parse took both: numbers it reads)
                None => {
                    return Err(ctx.die(cat!(
                        "cannot read the numbers of ",
                        self.args[i + 1],
                        " and ",
                        region
                    )));
                }
            }
            say(cat!(
                "--ignore \"",
                xywh_words(&self.args[i + 1]),
                "\" is outside -g's region: it leaves nothing out there"
            ));
        }
        Ok(())
    }

    /// settle_in_window X Y (F8, #287): the caller's regions, given in the window's coordinates,
    /// moved by the window's place (X Y: the window's, read as numbers or the command ends).
    pub fn in_window(&mut self, ctx: &Ctx, x: &[u8], y: &[u8]) -> Res<()> {
        self.origin = Some((x.to_vec(), y.to_vec()));
        let ox = crate::num::read(ctx, "the window's place", x)?;
        let oy = crate::num::read(ctx, "the window's place", y)?;
        for i in 0..self.args.len().saturating_sub(1) {
            if !matches!(self.args[i].as_slice(), b"--region" | b"--mask") {
                continue;
            }
            let [a, b, w, h] = csv4(&self.args[i + 1]);
            let a = crate::num::read(ctx, "a region", &a)?;
            let b = crate::num::read(ctx, "a region", &b)?;
            self.args[i + 1] = cat!(
                a.saturating_add(ox).to_string(),
                ",",
                b.saturating_add(oy).to_string(),
                ",",
                w,
                ",",
                h
            );
        }
        Ok(())
    }

    /// The before snapshot (an action's), read in the background while the tool starts.
    fn snap_start(&mut self, ctx: &Ctx) -> Res<()> {
        if self.facts.is_empty() {
            return Ok(());
        }
        // (bash's snapshot went to a `mktemp` file, removed once read: one that cannot be made
        // ends the command, mktemp's words said; made and removed here all the same)
        let (_, f) = shell::mktemp()?;
        let _ = std::fs::remove_file(shell::path(&f));
        self.before.clear();
        let c = ctx.clone();
        self.snap = Some(std::thread::spawn(move || desk_snap(&c, true)));
        Ok(())
    }

    /// --tree's read before the input (#288), before the screen is watched (turning accessibility on
    /// may redraw): the window EXPECT_SELS picks or the layer EXPECT_LAYER, else the one under the
    /// point of a click, scroll or drag, else the active one. Given 10 s: the box's first read turns
    /// accessibility on and waits for the app (~3 s).
    fn tree_start(&mut self, ctx: &Ctx) {
        if !self.tree || self.facts.is_empty() {
            return;
        }
        let mut sels = self.expect_sels.clone();
        if sels.is_empty() && self.expect_layer.is_empty() && !self.fxy.is_empty() {
            let w = shell::words(&self.fxy);
            if let [x, y] = w.as_slice() {
                let a = crate::treewait::window_at(ctx, x, y);
                if !a.is_empty() {
                    sels.push(a);
                }
            }
        }
        let w = crate::treewait::TreeWant {
            text: Vec::new(),
            sels,
            layer: self.expect_layer.clone(),
        };
        let mut c = ctx.clone();
        self.tree_before = Some(crate::treewait::snap(&mut c, &w, mono_ms() + 10_000));
    }

    /// --tree's part of the line once the screen settled (DEADLINE: the --timeout's end, 2 s at
    /// least): its summary, the lines under it, the `tree` object for --json.
    fn tree_end(&mut self, ctx: &Ctx, deadline: i64) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        use crate::treediff;
        let mut c = ctx.clone();
        let (what, got) = match self.tree_before.take() {
            None => return (Vec::new(), Vec::new(), Vec::new()),
            Some(Err(why)) => (b"the app's".to_vec(), Err(why)),
            Some(Ok(s)) => {
                let what = if s.layer {
                    b"the layer's".to_vec()
                } else {
                    b"the app's".to_vec()
                };
                let after = crate::treewait::snap_again(&mut c, &s, deadline.max(mono_ms() + 2000));
                let got = after.and_then(|a| {
                    match (treediff::nodes(&s.json), treediff::nodes(&a.json)) {
                        (Some(b), Some(n)) => Ok((s.what.clone(), b, n, s.cut.clone(), a.cut)),
                        _ => Err(b"omabox-tree's answer was not a tree".to_vec()),
                    }
                });
                (what, got)
            }
        };
        let what_s = String::from_utf8_lossy(&what).into_owned();
        match got {
            Err(why) => {
                let js = Args::new(&["-nc"])
                    .kv("--arg", "why", &why)
                    .arg("{window: null, changes: null, why: $why}")
                    .run(None, jq::Err::Inherit)
                    .text();
                // (why may be the box's helper's words: plain, S7)
                let why = crate::term::plain(&why);
                (cat!("no tree to compare (", why, ")"), Vec::new(), js)
            }
            Ok((win, b, n, cut_b, cut_a)) => {
                let d = treediff::diff(&b, &n, self.tree_secret);
                let d = treediff::known(d, cut_b.as_deref(), cut_a.as_deref());
                let part = [
                    treediff::part_words(cut_b.as_deref(), cut_a.as_deref()),
                    treediff::unread_words(treediff::unread(&b, &n)),
                ];
                let part: Vec<String> = part.into_iter().flatten().collect();
                let part = (!part.is_empty()).then(|| part.join("; "));
                let lines: Vec<String> = d.iter().map(|c| c.0.clone()).collect();
                let js = serde_json::json!({
                    "window": String::from_utf8_lossy(&win),
                    "changes": d.into_iter().map(|c| c.1).collect::<Vec<_>>(),
                    "why": part,
                });
                let part = part.map(|p| format!(", {}", crate::term::plain_str(&p)));
                (
                    cat!(
                        treediff::summary(lines.len(), &what_s),
                        part.unwrap_or_default()
                    ),
                    treediff::shown(&lines),
                    crate::json::compact(&js).into_bytes(),
                )
            }
        }
    }

    /// desk_snap_take: the before snapshot, once its read is over.
    fn snap_take(&mut self) {
        if let Some(t) = self.snap.take() {
            self.before = t.join().unwrap_or_default();
        }
    }

    /// settle_begin MODE TOOL_ARGS...: omabox-still in the box, waiting on its first frame (its
    /// `ready`, or its answer), 12 s at most: a hung compositor is the tool's own "unknown hung" at
    /// 10 s (finding 181).
    pub fn begin(&mut self, ctx: &Ctx, tool_args: &[Vec<u8>]) -> Res<()> {
        // OMABOX_STILL_DUMP=DIR (a path in the box; the suite's, for a flaky check: #222), refused
        // before anything is made (finding 426).
        let mut argv = vec![BOX_STILL.as_bytes().to_vec()];
        argv.extend(tool_args.iter().cloned());
        if let Some(d) = shell::env("OMABOX_STILL_DUMP").filter(|d| !d.is_empty()) {
            if !shell::re_match("^/[A-Za-z0-9._/-]+$", &d) {
                return Err(ctx.die(cat!(
                    "OMABOX_STILL_DUMP: a plain absolute path in the box, got ",
                    d
                )));
            }
            argv.extend([b"--dump".to_vec(), d]);
        }
        // (Before any input is sent: a box started by an omabox without the tool cannot watch.)
        let t = on_box(
            ctx,
            &[
                b"test".to_vec(),
                b"-x".to_vec(),
                BOX_STILL.as_bytes().to_vec(),
            ],
            false,
            Out::Inherit,
            ErrTo::Inherit,
        )
        .or_exit()?;
        if t.rc != 0 {
            return Err(ctx.die(cat!(
                "box '",
                ctx.name,
                "' has no ",
                BOX_STILL,
                " (started by an older omabox): omabox down ",
                ctx.name,
                ", then up again"
            )));
        }
        self.tree_start(ctx);
        self.snap_start(ctx)?;
        // (the tool's fifos were in a `mktemp -d` dir: the same rule)
        let (_, dir) = shell::mktemp_args(&[b"-d"])?;
        let _ = std::fs::remove_dir(shell::path(&dir));
        argv.push(b"--tied".to_vec());
        let ((in_r, in_w), (out_r, out_w)) = match (pipe(), pipe()) {
            (Ok(a), Ok(b)) => (a, b),
            _ => return Err(ctx.die("could not make the pipes for the screen's watch")),
        };
        let pid = Arc::new(AtomicI32::new(0));
        let (c, p) = (ctx.clone(), pid.clone());
        let thread = std::thread::spawn(move || {
            block_sigpipe();
            let err: RawFd = out_w.as_raw_fd();
            let o = out_w.try_clone().ok();
            if let Some(o) = o {
                // (bash's `&`: SIGINT and SIGQUIT ignored in it)
                let _ = crate::exec::on_box_bg(
                    &c,
                    &argv,
                    In::Fd(in_r),
                    Out::Fd(o),
                    ErrTo::Fd(err),
                    Some(p),
                );
            }
            drop(out_w);
        });
        self.tool = Some(Tool {
            input: Some(in_w),
            lines: Lines {
                fd: out_r,
                buf: Vec::new(),
                eof: false,
            },
            thread,
            pid,
        });
        self.err.clear();
        self.first_line(after(12));
        Ok(())
    }

    /// settle_begin's read of the tool's first line: `ready`, or its answer, by END; what else it
    /// says is SETTLE_ERR.
    fn first_line(&mut self, end: Instant) {
        let (mut line, mut part) = (Vec::new(), Vec::new());
        let answer = shell::Re::new(r"^(satisfied|unsatisfied|unknown)\ ");
        let is_answer = |l: &[u8]| answer.as_ref().is_some_and(|r| r.is_match(l));
        if let Some(tool) = self.tool.as_mut() {
            loop {
                // (IFS=: a line split at a space keeps it, #310.)
                match tool.lines.read(Duration::from_secs(1)) {
                    Got::Line(l) => {
                        line = cat!(part, l);
                        part.clear();
                        if line.starts_with(b"ready") || is_answer(&line) {
                            break;
                        }
                        let sep: &[u8] = if self.err.is_empty() { b"" } else { b"; " };
                        self.err = cat!(self.err, sep, line);
                    }
                    // A read that timed out keeps what it had of a line: the rest comes with the
                    // next one (finding 217).
                    Got::Timeout(p) => {
                        part.extend(p);
                        line.clear();
                        if past(end) {
                            break;
                        }
                    }
                    Got::Eof(p) => {
                        part.extend(p);
                        line.clear();
                        break;
                    }
                }
            }
        }
        self.line = line;
        self.t0 = mono_ms();
    }

    /// settle_ready JSON: before keys, click or run -d act; no `ready` means nothing is sent, and
    /// the answer is unknown (1), never the action done unwatched.
    pub fn ready(&mut self, ctx: &Ctx, json: bool) -> Res<()> {
        self.snap_take();
        // (what a point's input may have met: the idle notifications layer not, #431; asked here,
        // before the input, not in the snapshot's thread, as the shell's ipc mutes stderr)
        if !matches!(self.facts, "" | "keys" | "run") {
            self.before = crate::desk::judge_toasts(ctx, std::mem::take(&mut self.before));
        }
        if self.line.starts_with(b"ready") {
            return Ok(());
        }
        let _ = self.end(ctx, "settle", json, b"")?;
        say("nothing was sent: the screen could not be watched");
        Err(Exit(1))
    }

    /// Whether the tool has its first frame (`ready`): what it watches from now on is a change.
    pub fn is_ready(&self) -> bool {
        self.line.starts_with(b"ready")
    }

    /// --timeout's value, the last given (10 s).
    fn timeout_ms(&self) -> i64 {
        self.args
            .windows(2)
            .rev()
            .find(|a| a[0] == b"--timeout")
            .and_then(|a| shell::dec(&a[1]))
            .unwrap_or(10_000)
    }

    /// Whether the settled screen was something else than the app: no new window or layer is open,
    /// the command still running, and a window closed. None too when nothing closed: a program may
    /// draw no window at all, and is not waited for.
    fn undrawn<S: BoxSys + ?Sized>(&mut self, ctx: &Ctx, sys: &S) -> Option<Undrawn> {
        self.snap_take();
        if self.before.is_empty() || crate::jobs::job_over(ctx, &self.fpid).is_some() {
            return None;
        }
        let r = jq::jq(
            &["-r", ".events // empty"],
            Some(&self.before),
            jq::Err::Null,
        );
        let from = shell::dec(&r.text()).and_then(|n| usize::try_from(n).ok())?;
        let log = std::fs::read(ctx.at("home").join("events.log")).unwrap_or_default();
        let new = log.get(from..).unwrap_or_default();
        let has = |ev: &[u8]| crate::exit::contains(new, ev);
        // (the watch's start on the log's clock)
        let start = now_ms() - (mono_ms() - self.first_t0.unwrap_or(self.t0));
        let why = if has(b"openwindow>>") && has(b"closewindow>>") {
            Undrawn::Splash
        } else if closed_since(&log, start - FADE_MS) {
            Undrawn::OtherClosed
        } else {
            return None;
        };
        let now = sys.desk_snap(ctx);
        (!now.is_empty() && !opened_now(&self.before, &now)).then_some(why)
    }

    /// The tool stopped without its answer (wait change --since answered at once, #344).
    pub fn stop(&mut self) {
        self.snap_take();
        self.finish_tool();
    }

    /// The tool's ends closed, then the tool given 2 s to be gone, killed with what runs it after
    /// (#124).
    fn finish_tool(&mut self) {
        let Some(mut t) = self.tool.take() else {
            return;
        };
        t.input.take();
        drop(t.lines);
        let gone = poll(Duration::from_millis(50), Duration::from_secs(2), || {
            t.thread.is_finished().then_some(())
        })
        .is_some();
        if !gone {
            let p = t.pid.load(Ordering::SeqCst);
            if p > 0 {
                kill_tree(p.to_string().as_bytes());
            }
            // (Killed with what runs it, its on_box says nothing more: not waited for.)
            return;
        }
        let _ = t.thread.join();
    }

    /// settle_end COND JSON SENT: the tool's answer as a line (or JSON) on stdout; 0, 124 or 1. COND
    /// names it in messages; SENT is what an action already did, said when the answer is not yes.
    pub fn end(&mut self, ctx: &Ctx, cond: &str, json: bool, sent: &[u8]) -> Res<i32> {
        self.end_with(&RealBox, ctx, cond, json, sent)
    }

    /// settle_end, the box (its life, its Hyprland's answers, its desktop after) read through SYS.
    fn end_with<S: BoxSys + ?Sized>(
        &mut self,
        sys: &S,
        ctx: &Ctx,
        cond: &str,
        json: bool,
        sent: &[u8],
    ) -> Res<i32> {
        let mut line = self.line.clone();
        let scr = line.strip_prefix(b"ready ").unwrap_or(&line).to_vec();
        let answer = shell::Re::new(r"^(satisfied|unsatisfied|unknown)\ ");
        let is_answer = |l: &[u8]| answer.as_ref().is_some_and(|r| r.is_match(l));
        // (#591: the box lent to the user while an input's --wait waits: it gives way)
        let mut lent = false;
        if line.starts_with(b"ready") {
            line.clear();
            let mut part = Vec::new();
            let mut used = crate::whose::Waiting::start(ctx);
            if let Some(tool) = self.tool.as_mut() {
                loop {
                    match tool.lines.read(Duration::from_secs(1)) {
                        Got::Line(l) => {
                            line = cat!(part, l);
                            part.clear();
                            if is_answer(&line) {
                                break;
                            }
                            let sep: &[u8] = if self.err.is_empty() { b"" } else { b"; " };
                            self.err = cat!(self.err, sep, line);
                            line.clear();
                            continue;
                        }
                        Got::Timeout(p) => {
                            part.extend(p);
                            line.clear();
                            // (an input's wait only: `wait` and `run -d --wait` are reads)
                            if !sent.is_empty() && crate::lend::is_lent(&ctx.d) {
                                lent = true;
                                break;
                            }
                        }
                        // EOF: the tool is gone without an answer.
                        Got::Eof(_) => {
                            line.clear();
                            break;
                        }
                    }
                    // Waiting is using the box (idle expiry, finding 59).
                    used.tick(ctx);
                }
            }
        }
        // Every wait in the tool has a deadline (finding 181), but this one does not depend on that
        // (#124): one still running 2 s after it answered is killed, with what runs it.
        self.finish_tool();
        if lent {
            crate::exit::code("lent");
            return Err(crate::exit::refuse_rc(
                crate::lend::LENT_RC,
                cat!(
                    sent,
                    "; then the user took over box '",
                    ctx.name,
                    "' before the screen settled, so this wait gave way (omabox wait released waits for them to give it back; look again after)"
                ),
            ));
        }
        if let Some(first) = self.first_t0 {
            line = shift_times(&line, self.t0 - first);
        }
        let w = shell::read_fields(&line, 3);
        let (mut res, mut reason) = (w[0].clone(), w[1].clone());
        let mut f: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
        for kv in shell::words(&w[2]) {
            let i = kv.iter().position(|&c| c == b'=');
            let (k, v) = match i {
                Some(i) => (kv[..i].to_vec(), kv[i + 1..].to_vec()),
                None => (kv.clone(), kv.clone()),
            };
            if let Some(e) = f.iter_mut().find(|e| e.0 == k) {
                e.1 = v;
            } else {
                f.push((k, v));
            }
        }
        let get = |k: &str| -> Vec<u8> {
            f.iter()
                .find(|e| e.0 == k.as_bytes())
                .map(|e| e.1.clone())
                .unwrap_or_default()
        };
        // `${f[K]:--}`
        let dash = |k: &str| -> Vec<u8> {
            let v = get(k);
            if v.is_empty() { b"-".to_vec() } else { v }
        };
        if res.is_empty() {
            res = b"unknown".to_vec();
            reason = b"lost".to_vec();
        }
        let n = &ctx.name;
        let err_part = if self.err.is_empty() {
            Vec::new()
        } else {
            cat!(" (", self.err, ")")
        };
        if res == b"unknown" {
            reason = match reason.as_slice() {
                b"not-rendered" => {
                    // A hidden interactive box is drawn (finding 90) unless it is older than that
                    // or confirm-close replaced its window; a headless box always draws: no frame
                    // is a Hyprland that stopped answering (#124).
                    let m = BoxMeta::load(&ctx.d);
                    if !m.interactive() {
                        if hypr_answers_with(sys, ctx, "2")? {
                            cat!("box '", n, "' sent no frame")
                        } else {
                            hung_text_with(sys, ctx, "")?
                        }
                    } else if !m.drawn_hidden {
                        cat!(
                            "box '",
                            n,
                            "' not rendered: an older omabox started it, and it is not drawn while hidden (it needs a restart: ask the user; never switch their workspace or focus)"
                        )
                    } else if ctx.at("run/omabox.reopened").is_file() {
                        cat!(
                            "box '",
                            n,
                            "' not rendered: its window was replaced (confirm-close) and is not drawn while hidden (ask the user; never switch their workspace or focus)"
                        )
                    } else if let Some(why) = special_shown_text(ctx, &m.workspace) {
                        cat!(
                            "box '",
                            n,
                            "' sent no frame (",
                            ws_text(&m.workspace),
                            "): ",
                            why,
                            " (try again later or ask the user; never switch their workspace or focus)"
                        )
                    } else {
                        cat!(
                            "box '",
                            n,
                            "' sent no frame (",
                            ws_text(&m.workspace),
                            "; ask the user; never switch their workspace or focus)"
                        )
                    }
                }
                b"hung" => hung_text_with(sys, ctx, "10 s")?,
                b"refused" => cat!("box '", n, "' refused a screen capture", err_part),
                b"off-screen" => cat!("the region watched is not on the screen of box '", n, "'"),
                _ => {
                    // Its compositor gone: the box is (being) taken down.
                    let gone = mono_ms() - self.t0;
                    let end = after(2);
                    while sys.box_alive(ctx)? && !past(end) {
                        crate::sig::sleep(Duration::from_millis(200));
                    }
                    if !sys.box_alive(ctx)? {
                        cat!("box '", n, "' went down after ", ms_s(gone.to_string()))
                    } else if !hypr_answers_with(sys, ctx, "2")? {
                        hung_text_with(sys, ctx, "")?
                    } else {
                        cat!("lost the box's screen", err_part)
                    }
                }
            };
        }
        let geo = if dash("change") == b"-" {
            Vec::new()
        } else {
            xywh_words(&get("change"))
        };
        let ign = if dash("ignored") == b"-" {
            Vec::new()
        } else {
            let why = crate::num::awk_v(&get("why"));
            let w: &[u8] = match why.as_slice() {
                b"caret" => b"caret?",
                b"mask" => b"--ignore",
                _ => &why,
            };
            // (awk's fields: each one alone)
            let ig = get("ignored");
            let line = ig.split(|&c| c == b'\n').next().unwrap_or_default();
            let fl: Vec<&[u8]> = line.split(|&c| c == b',').collect();
            let g = |i: usize| fl.get(i).copied().unwrap_or_default();
            cat!(g(2), "x", g(3), " at ", g(0), ",", g(1), ": ", w)
        };
        let ign_semi = if ign.is_empty() {
            Vec::new()
        } else {
            cat!("; ignored ", ign)
        };
        let mut msg: Vec<u8> = match (res.as_slice(), reason.as_slice()) {
            (b"satisfied", b"changed") => cat!("changed after ", ms_s(get("last")), " at ", geo),
            (b"satisfied", b"still" | b"settled") => {
                let word: &[u8] = if reason == b"still" {
                    b"still"
                } else {
                    b"settled"
                };
                let mut m = cat!(word, " after ", ms_s(get("t")));
                if geo.is_empty() {
                    m = cat!(m, " (no change", ign_semi, ")");
                } else {
                    m = cat!(
                        m,
                        " (last change ",
                        ms_s(get("last")),
                        " at ",
                        geo,
                        ign_semi,
                        ")"
                    );
                }
                m
            }
            (b"unsatisfied", b"nothing") => {
                let i = if ign.is_empty() {
                    Vec::new()
                } else {
                    cat!(" (ignored ", ign, ")")
                };
                cat!("nothing changed in ", ms_s(get("t")), i)
            }
            (b"unsatisfied", b"changing") => {
                let mut m = cat!(
                    "still changing after ",
                    ms_s(get("t")),
                    " (last change ",
                    ms_s(get("last")),
                    " at ",
                    geo,
                    ")"
                );
                // Kept from its answer by one small part of the screen (at most a quarter of what
                // was watched: `ready WxH area=N`, finding 231): an animation there is --ignore'd by
                // name (#131).
                let la = dash("late");
                // (`-le "$area"`: test's reading of N; the product, arithmetic's. A number that is
                // none ends the command, said: finding 448, where bash's arithmetic refused an 08.)
                let mut area: Option<Vec<u8>> = None;
                if let Some(re) = shell::Re::new("^([0-9]+)x([0-9]+)( area=([0-9]+))?$") {
                    if let Some(c) = re.captures(&scr, false) {
                        let g = |i: usize| c.get(i).copied().flatten().map(|(a, b)| &scr[a..b]);
                        area = Some(match g(4) {
                            Some(a) => a.to_vec(),
                            None => {
                                let (w, h) = (g(1).unwrap_or_default(), g(2).unwrap_or_default());
                                let w = read(ctx, "the still tool's size", w)?;
                                let h = read(ctx, "the still tool's size", h)?;
                                w.saturating_mul(h).to_string().into_bytes()
                            }
                        });
                    }
                }
                if la != b"-" {
                    if let Some(area) = area {
                        let [_, _, lw, lh] = csv4(&la);
                        let w = read(ctx, "the still tool's late part", &lw)?;
                        let h = read(ctx, "the still tool's late part", &lh)?;
                        let small = shell::test_int(&area)
                            .is_some_and(|a| 4i64.saturating_mul(w).saturating_mul(h) <= a);
                        if small {
                            // (in the window's own coordinates when the --ignore given was, F8)
                            let (ox, oy) = self
                                .origin
                                .clone()
                                .unwrap_or((b"0".to_vec(), b"0".to_vec()));
                            let lo = xywh_less(&la, &ox, &oy);
                            let laz = xywh_words(&la);
                            let t = read(ctx, "the still tool's time", &get("t"))?;
                            let half = ms_s((t / 2).to_string());
                            if self.origin.is_some() {
                                m = cat!(
                                    m,
                                    "; from ",
                                    half,
                                    " on it changed only at ",
                                    laz,
                                    " (the window's ",
                                    lo,
                                    "): --ignore \"",
                                    lo,
                                    "\" if that is an animation"
                                );
                            } else {
                                m = cat!(
                                    m,
                                    "; from ",
                                    half,
                                    " on it changed only at ",
                                    laz,
                                    ": --ignore \"",
                                    laz,
                                    "\" if that is an animation"
                                );
                            }
                        }
                    }
                }
                // (#640: a playing video never settles, whatever is left out)
                match self.facts {
                    "keys" => cat!(
                        m,
                        "; does it never stop (a video)? --after 1s: a fixed pause in place of this wait, -s 1s: one between keys"
                    ),
                    "click" => cat!(
                        m,
                        "; does it never stop (a video)? --after 1s: a fixed pause in place of this wait"
                    ),
                    _ => m,
                }
            }
            _ => reason.clone(),
        };
        // run -d --wait (#297, finding 404): a screen that settled after the job had died settled
        // on something else: unsatisfied, so run -d says the job's end and its log as for a 124.
        if res == b"satisfied" && self.facts == "run" && job_failed(ctx, &self.fpid) {
            res = b"unsatisfied".to_vec();
            msg = cat!(msg, "; the command had ended by then: not its screen");
        }
        // A splash (#661), or another window's closing (#670): none of the app's is open. Not the app
        // drawn: on to its next window, and that one held still. None in a few seconds: answered, and said.
        if res == b"satisfied"
            && self.facts == "run"
            && let Some(why) = self.undrawn(ctx, sys)
        {
            let first = *self.first_t0.get_or_insert(self.t0);
            let left = u64::try_from(self.timeout_ms() - (mono_ms() - first)).unwrap_or(0);
            let end = Instant::now() + NEXT_WINDOW.min(Duration::from_millis(left));
            let next = || !past(end) && !crate::jobs::job_over(ctx, &self.fpid).is_some();
            let mut came = false;
            while !came && next() {
                crate::sig::sleep(Duration::from_millis(100));
                came = opened_now(&self.before, &sys.desk_snap(ctx));
            }
            let limit = self.timeout_ms() - (mono_ms() - first);
            if came && limit > 500 {
                let (before, tree) = (self.before.clone(), self.tree_before.take());
                let mut tool = vec![b"still".to_vec()];
                tool.extend(self.args.iter().cloned());
                tool.extend([b"--timeout".to_vec(), limit.to_string().into_bytes()]);
                self.finish_tool();
                self.begin(ctx, &tool)?;
                self.snap_take();
                (self.before, self.tree_before) = (before, tree);
                return self.end_with(sys, ctx, cond, json, sent);
            }
            if !came && job_failed(ctx, &self.fpid) {
                res = b"unsatisfied".to_vec();
                msg = cat!(msg, "; the command had ended by then: not its screen");
            } else if !came && why == Undrawn::Splash {
                msg = cat!(
                    msg,
                    "; its window closed again and none is open (a splash, or an app gone to the tray): omabox wait window CLASS, or omabox windows"
                );
            } else if !came && crate::jobs::job_over(ctx, &self.fpid).is_none() {
                msg = cat!(
                    msg,
                    "; that may be only another window's closing: none of the command's has opened yet: omabox wait window CLASS, or omabox windows"
                );
            }
        }
        // Hyprland's not-responding dialog up (#487, finding 784): a screen held still by an app that
        // answers no ping is not settled, nor is the dialog's coming a change of its own: unsatisfied,
        // said; a 124 says it too.
        // (the hangs looked for, as --json's not_responding; None: not looked for)
        let mut nr: Option<Vec<crate::anr::Hang>> = None;
        if res != b"unknown"
            && let Some(addrs) = &self.anr
        {
            let a = (!addrs.is_empty()).then_some(addrs.as_slice());
            let hs = crate::anr::of_windows(crate::anr::hangs(ctx), a);
            if !hs.is_empty() {
                let w = crate::anr::words(&hs);
                msg = if res == b"satisfied" {
                    cat!(msg, "; but ", w)
                } else {
                    cat!(msg, "; ", w)
                };
                res = b"unsatisfied".to_vec();
            }
            nr = Some(hs);
        }
        // --expect tree TEXT (#319): a screen that settled on something else is a 124 too; read
        // until --timeout (from the watch's start), once at least.
        let (mut exp, mut missed) = (Vec::new(), false);
        if !self.expect.is_empty() {
            let mut met: &str = "null";
            let mut said = Vec::new();
            if res == b"satisfied" {
                let tmo = self
                    .args
                    .windows(2)
                    .rev()
                    .find(|a| a[0] == b"--timeout")
                    .and_then(|a| shell::dec(&a[1]))
                    .unwrap_or(10_000);
                let w = crate::treewait::TreeWant {
                    text: self.expect.clone(),
                    sels: self.expect_sels.clone(),
                    layer: self.expect_layer.clone(),
                };
                let q = quoted(&self.expect);
                match crate::treewait::expect(ctx, &w, tmo - (mono_ms() - self.t0)) {
                    Ok((true, l)) => {
                        msg = cat!(msg, "; the tree holds ", q, ": ", l);
                        (met, said) = ("true", l);
                    }
                    Ok((false, why)) => {
                        res = b"unsatisfied".to_vec();
                        msg = cat!(msg, "; but the tree does not hold ", q, " (", why, ")");
                        (met, said, missed) = ("false", why, true);
                    }
                    Err(_) => {
                        res = b"unknown".to_vec();
                        msg = cat!(msg, "; but the tree could not be read for ", q);
                    }
                }
            }
            exp = Args::new(&["-nc"])
                .kv("--arg", "t", &self.expect)
                .kv("--argjson", "m", met)
                .kv("--arg", "d", &said)
                .arg(r#"{tree: $t, met: $m, detail: (if $d == "" then null else $d end)}"#)
                .run(None, jq::Err::Inherit)
                .text();
        }
        // --tree (#288): the window's tree again, after --expect's reads; not on unknown.
        let (mut tree_part, mut tree_lines, mut tree_js) = (Vec::new(), Vec::new(), Vec::new());
        if self.tree && res != b"unknown" {
            let tmo = self
                .args
                .windows(2)
                .rev()
                .find(|a| a[0] == b"--timeout")
                .and_then(|a| shell::dec(&a[1]))
                .unwrap_or(10_000);
            (tree_part, tree_lines, tree_js) = self.tree_end(ctx, self.t0 + tmo);
        }
        // An action's --wait (#274): what changed on the desktop since just before the input; on a
        // 124, where the input went first. Not on unknown (the box may be hung).
        let (mut changes, mut target, mut evs) =
            (b"null".to_vec(), b"null".to_vec(), b"null".to_vec());
        // (run -d --wait, #546: the open window a command that ended at once handed off to)
        let mut handoff = b"null".to_vec();
        self.looked = false;
        if !self.facts.is_empty() {
            self.snap_take();
            if res != b"unknown" && !self.before.is_empty() {
                let (mut tg, mut tt, mut lw) = (Vec::new(), Vec::new(), Vec::new());
                let after = sys.desk_snap(ctx);
                // An app Hyprland holds as not responding (#487, finding 784): said, from the
                // snapshot's clients; the wait's answer stays what it was (the hang is not waited out).
                if self.anr.is_none() {
                    nr = Some(crate::anr::of_action(ctx, &after, &self.expect_sels));
                }
                let fx = desk_facts(&self.before, &after);
                let e = jq::jq(&["-c", ".events"], Some(&self.before), jq::Err::Null);
                evs = if e.ok() { e.text() } else { b"null".to_vec() };
                if res == b"unsatisfied" || json {
                    tg = match self.facts {
                        "run" => {
                            if self.fpid.is_empty() || after.is_empty() {
                                Vec::new()
                            } else {
                                desk_target_with(Target::Run(&self.fpid), &after, || {
                                    sys.kb_layers(ctx)
                                })
                            }
                        }
                        "keys" => {
                            desk_target_with(Target::Keys, &self.before, || sys.kb_layers(ctx))
                        }
                        a => desk_target_with(Target::At(a, &self.fxy), &self.before, || {
                            sys.kb_layers(ctx)
                        }),
                    };
                    if !tg.is_empty() {
                        target = jq::jq(&["-c", "del(.text)"], Some(&tg), jq::Err::Inherit).text();
                        // (run -d's own window is said as opened, among the changes)
                        let k = jq::jq(&["-r", ".kind"], Some(&tg), jq::Err::Inherit);
                        let tk = if k.ok() { k.text() } else { Vec::new() };
                        if !(self.facts == "run" && tk == b"window") {
                            let t = jq::jq(&["-r", ".text"], Some(&tg), jq::Err::Inherit);
                            tt = if t.ok() { t.text() } else { Vec::new() };
                        }
                    }
                }
                if !fx.is_empty() {
                    changes = jq::jq(&["-c", ".changes"], Some(&fx), jq::Err::Inherit).text();
                    lw = jq::jq(&["-r", ".line"], Some(&fx), jq::Err::Inherit).text();
                }
                // A command that ended with 0, no window of its own opened, and an open window
                // focused or retitled meanwhile (#546): a single-instance app's launcher, which
                // handed the request to the window it already had. Said as that.
                if self.facts == "run"
                    && res == b"satisfied"
                    && !fx.is_empty()
                    && crate::jobs::job_over(ctx, &self.fpid).as_deref() == Some(b"0")
                {
                    let w = jq::jq(&["-c", crate::jqprog::HANDOFF_JQ], Some(&fx), jq::Err::Null);
                    let w = if w.ok() { w.text() } else { Vec::new() };
                    if !w.is_empty() && w != b"null" {
                        let n = jq::jq(
                            &["-r", r#""\(.class // "a window") (\(.address))""#],
                            Some(&w),
                            jq::Err::Null,
                        )
                        .text();
                        lw = cat!(
                            if lw.is_empty() { &b""[..] } else { &lw[..] },
                            if lw.is_empty() { &b""[..] } else { &b"; "[..] },
                            "the command ended (status 0) and handed off to an open window: ",
                            n
                        );
                        handoff = w;
                    }
                }
                if res == b"unsatisfied" {
                    if !tt.is_empty() {
                        msg = cat!(msg, "; ", tt);
                    }
                    if !fx.is_empty() {
                        let l: &[u8] = if lw.is_empty() {
                            b"no window, layer or focus changed"
                        } else {
                            &lw
                        };
                        msg = cat!(msg, "; ", l);
                    }
                    if !tt.is_empty() && !fx.is_empty() {
                        self.looked = true;
                    }
                    // (#663: the input's own window held by a dialog of its app)
                    if reason == b"nothing" {
                        let d = held_by_dialog(&tg, &after);
                        if !d.is_empty() {
                            msg = cat!(msg, "; ", d);
                        }
                    }
                } else if !lw.is_empty() {
                    msg = cat!(msg, "; ", lw);
                }
            }
        }
        // (no snapshot before the input: the box's clients read for it alone)
        if !self.facts.is_empty() && self.anr.is_none() && nr.is_none() && res != b"unknown" {
            nr = Some(crate::anr::of_action(ctx, b"", &self.expect_sels));
        }
        // (an action's: wait still and change said theirs above, as why they are not satisfied)
        if self.anr.is_none()
            && let Some(hs) = nr.as_ref().filter(|h| !h.is_empty())
        {
            let w = crate::anr::words(hs);
            msg = if res == b"satisfied" {
                cat!(msg, "; but ", w)
            } else {
                cat!(msg, "; ", w)
            };
        }
        if !tree_part.is_empty() {
            msg = cat!(msg, "; ", tree_part);
        }
        let nr_js = match &nr {
            Some(hs) => crate::anr::json(hs).to_string(),
            None => "null".to_owned(),
        };
        self.said = Some((res.clone(), reason.clone(), msg.clone()));
        self.changed_at.clone_from(&geo);
        // What an action did when the answer is not yes, and every note, before the answer or in its
        // line: the last lines are what a caller that keeps only those reads (#685).
        // A spot the tool took for a blinker (#307): the wait went on without it, said.
        if dash("blink") != b"-" {
            let more = dec(&get("blinks")).unwrap_or(1).saturating_sub(1);
            let more = match more {
                0 => Vec::new(),
                1 => b", and 1 more place that did".to_vec(),
                n => cat!(", and ", n.to_string(), " more places that did"),
            };
            say(cat!(
                xywh_words(&get("blink")),
                " kept coming back to how it looked: left out as a blinker",
                more,
                " (a blinking or pulsing dot, a looping spinner; --strict counts it)"
            ));
        }
        // run -d's app and NVIDIA's Vulkan: a window that came, settled or still drawing (#655); none
        // (#643).
        if self.facts == "run" && res != b"unknown" {
            for n in crate::jobs::cpu_notes(ctx, Some(&self.fpid)) {
                say(cat!("note: ", n));
            }
            if res == b"unsatisfied"
                && let Some(n) = crate::jobs::vulkan_note(ctx, Some(&self.fpid))
            {
                say(n);
            }
        }
        // (run -d's, while its command runs: its end, said by run -d after this, is the answer else)
        let sent: &[u8] = if self.facts == "run"
            && !self.fpid.is_empty()
            && crate::jobs::job_over(ctx, &self.fpid).is_none()
        {
            b"the command was started"
        } else {
            sent
        };
        if res != b"satisfied" && !sent.is_empty() {
            self.told = true;
            let missed_only = res == b"unsatisfied" && missed;
            if res == b"unsatisfied" && !missed && reason == b"nothing" {
                self.start_tip(ctx);
            }
            if json {
                if missed_only {
                    say(cat!(
                        sent,
                        " all the same (the screen settled; 124 is about the tree): look before sending anything again"
                    ));
                } else {
                    let rc = if res == b"unsatisfied" { 124 } else { 1 };
                    settle_sent(rc, sent, self.looked);
                }
            } else if res == b"unsatisfied" {
                let look: &[u8] = if missed_only || self.looked {
                    b": look before "
                } else {
                    b": take a shot (omabox shot) before "
                };
                let again: &[u8] = if self.facts == "run" {
                    b"starting it again"
                } else {
                    b"sending again"
                };
                msg = cat!(msg, "; ", sent, look, again);
            } else {
                msg = cat!(
                    msg,
                    "; ",
                    sent,
                    " before the screen could be watched to the end"
                );
            }
        }
        if !self.quiet && json {
            let r = Args::new(&["-nc"])
                .kv("--arg", "res", &res)
                .kv("--arg", "cond", cond)
                .kv("--arg", "msg", &msg)
                .kv("--arg", "t", get("t"))
                .kv("--arg", "first", get("first"))
                .kv("--arg", "last", get("last"))
                .kv("--arg", "ch", dash("change"))
                .kv("--arg", "ig", dash("ignored"))
                .kv("--arg", "why", dash("why"))
                .kv("--arg", "frames", get("frames"))
                .kv("--arg", "late", dash("late"))
                .kv("--arg", "blink", dash("blink"))
                .kv("--arg", "blinks", get("blinks"))
                .kv("--arg", "facts", self.facts)
                .kv("--argjson", "changes", &changes)
                .kv("--argjson", "target", &target)
                .kv("--argjson", "evs", &evs)
                .kv("--arg", "exp", &exp)
                .kv("--arg", "treed", &tree_js)
                .kv("--argjson", "nr", &nr_js)
                .kv("--argjson", "handoff", &handoff)
                // (run -d --wait --json: its job's pid, which run -d prints alone otherwise, #429)
                .kv(
                    "--arg",
                    "job",
                    if self.facts == "run" {
                        &self.fpid[..]
                    } else {
                        b""
                    },
                )
                .arg(crate::jqprog::SETTLE_JSON_JQ)
                .run(None, jq::Err::Inherit);
            // (a write that fails is not settle_end's end: its status is the answer's)
            let _ = out(&r.out);
        } else if !self.quiet {
            let _ = out(cat!(res, ": ", msg, "\n", tree_lines));
        }
        Ok(match res.as_slice() {
            b"satisfied" => 0,
            b"unsatisfied" => 124,
            _ => 1,
        })
    }
}

impl Settle {
    /// A dialog that took longer than --start to open came 0.15 s after the 124 (#535): said once per
    /// box, and only where --start was the limit (a --timeout as short or shorter was the caller's own).
    fn start_tip(&self, ctx: &Ctx) {
        let ms = |o: &[u8], d: u64| {
            self.args
                .windows(2)
                .rev()
                .find(|w| w[0] == o)
                .and_then(|w| String::from_utf8_lossy(&w[1]).parse::<u64>().ok())
                .unwrap_or(d)
        };
        // (run -d waits 5 s unless told: its default is not in args)
        let default = if self.facts == "run" { 5000 } else { 2000 };
        let start = ms(b"--start", default);
        // (at 5 s or more, --start 5s is no advice)
        if start >= 5000 || start >= ms(b"--timeout", 10_000) {
            return;
        }
        let noted = std::fs::File::create_new(ctx.at("noted-start"));
        if noted.is_err_and(|e| e.kind() == std::io::ErrorKind::AlreadyExists) {
            return;
        }
        say(format!(
            "tip, said once per box: a window slow to open (a file chooser) can come after --start ({}s unless given); --start 5s waits longer for it",
            default / 1000
        ));
    }
}

/// TEXT as a line quotes it: in "double" quotes, or 'single' ones when it holds a double one.
pub fn quoted(text: &[u8]) -> Vec<u8> {
    if text.contains(&b'"') {
        cat!("'", text, "'")
    } else {
        cat!("\"", text, "\"")
    }
}

/// settle_sent RC SENT: what an action did when the answer was not yes.
pub fn settle_sent(rc: i32, sent: &[u8], looked: bool) {
    match rc {
        0 => {}
        // (#274: where the input went, and that nothing on the desktop moved, already said)
        124 => {
            if looked {
                say(cat!(
                    sent,
                    " all the same (124 is about the screen): look before sending anything again"
                ));
            } else {
                say(cat!(
                    sent,
                    " all the same (124 is about the screen): take a shot (omabox shot) before sending anything again"
                ));
            }
        }
        _ => say(cat!(sent, " before the screen could be watched to the end")),
    }
}

/// A thread that may write to a pipe whose reader is gone gets EPIPE, not the process's SIGPIPE.
fn block_sigpipe() {
    // SAFETY: a signal set of our own, for this thread's mask only.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGPIPE);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
    }
}

/// A watch as settle_begin leaves it, for a test: its first line LINE read already, the tool's
/// output OUT, the thread that runs it and the pid it records.
#[cfg(test)]
impl Settle {
    fn given(line: &[u8], out: OwnedFd, thread: JoinHandle<()>, pid: Arc<AtomicI32>) -> Settle {
        Settle {
            line: line.to_vec(),
            t0: mono_ms(),
            tool: Some(Tool {
                input: None,
                lines: Lines::new(out),
                thread,
                pid,
            }),
            ..Settle::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// poll's bound is the clock's: tries slower than EVERY still end it at FOR_ (and the last
    /// try), where a count of tries would have gone on; an answer ends it at once; an error too.
    #[test]
    fn poll_keeps_its_stated_bound() {
        let t = Instant::now();
        let mut tries = 0;
        let r = poll(
            Duration::from_millis(10),
            Duration::from_millis(200),
            || {
                tries += 1;
                crate::sig::sleep(Duration::from_millis(60));
                None::<()>
            },
        );
        let took = t.elapsed();
        assert!(r.is_none(), "never answered");
        assert!(
            took >= Duration::from_millis(200) && took < Duration::from_millis(400),
            "...out at 200 ms and one try ({took:?}, {tries} tries)"
        );
        assert!((3..=5).contains(&tries), "...{tries} tries of 70 ms");
        let mut n = 0;
        let r = poll(Duration::from_millis(1), Duration::from_secs(5), || {
            n += 1;
            (n == 3).then_some(n)
        });
        assert_eq!(r, Some(3), "the third try answers");
        let t = Instant::now();
        assert_eq!(
            poll(Duration::from_secs(1), Duration::ZERO, || None::<()>),
            None,
            "no time: one try"
        );
        assert!(t.elapsed() < Duration::from_millis(100), "...and no sleep");
        let mut n = 0;
        let r: Result<Option<()>, &str> =
            try_poll(Duration::from_millis(1), Duration::from_secs(5), || {
                n += 1;
                if n == 2 { Err("broke") } else { Ok(None) }
            });
        assert_eq!((r, n), (Err("broke"), 2), "an error ends it");
    }

    /// #377: kill_tree ends a child of ours and what is under it, and leaves a pid that is no child
    /// of ours (as one reaped and taken since it was stored would be).
    /// (#[ignore]: it starts and kills processes; test/run.sh's unit tier runs it.)
    #[test]
    #[ignore = "starts processes: run by test/run.sh (cargo test -- --ignored)"]
    fn kill_tree_ends_only_our_children() {
        let mut sh = std::process::Command::new("sh")
            .args(["-c", "sleep 300 & echo $!; wait"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        std::io::BufRead::read_line(
            &mut std::io::BufReader::new(sh.stdout.take().unwrap()),
            &mut line,
        )
        .unwrap();
        let gc = line.trim().as_bytes().to_vec();
        let running = |p: &[u8]| procfs::running(p);
        kill_tree(&gc);
        crate::sig::sleep(Duration::from_millis(200));
        let left = running(&gc);
        kill_tree(sh.id().to_string().as_bytes());
        let _ = sh.wait();
        let end = Instant::now() + Duration::from_secs(3);
        while running(&gc) && Instant::now() < end {
            crate::sig::sleep(Duration::from_millis(20));
        }
        let ended = !running(&gc);
        assert!(left, "a pid that is no child of ours: left");
        assert!(ended, "...our child's tree: ended, its child too");
    }

    #[test]
    fn geometry() {
        assert_eq!(
            geom_parse(b"10,20 30x40").map(|g| geom_csv(&g)),
            Some(b"10,20,30,40".to_vec())
        );
        assert_eq!(
            geom_parse(b"-1,2,3,4").map(|g| geom_csv(&g)),
            Some(b"-1,2,3,4".to_vec())
        );
        assert_eq!(geom_parse(b"1,2 0x4"), None);
        assert_eq!(geom_parse(b"1,2 3x4 "), None);
        // (as read, in grim's form: #384)
        assert_eq!(
            geom_parse(b"00,-010 300,200").map(|g| geom_text(&g)),
            Some(b"0,-10 300x200".to_vec())
        );
        assert_eq!(rects_meet(b"0,0,10,10", b"5,5,10,10"), Some(true));
        assert_eq!(rects_meet(b"0,0,10,10", b"10,0,10,10"), Some(false));
        // (decimal: finding 448; bash read 010 as 8 and refused 08)
        assert_eq!(rects_meet(b"08,0,10,10", b"0,0,1,1"), Some(false));
        assert_eq!(rects_meet(b"010,0,1,1", b"8,0,1,1"), Some(false));
        assert_eq!(rects_meet(b"010,0,1,1", b"10,0,1,1"), Some(true));
        assert_eq!(rects_meet(b"x,0,1,1", b"10,0,1,1"), None);
        assert_eq!(geom_parse(b"99999999999999999999,0 1x1"), None);
        assert_eq!(cursor_rect(b"100 200"), Some(b"84,184,64,64".to_vec()));
        assert_eq!(cursor_rect(b"-5 3"), Some(b"-21,-13,64,64".to_vec()));
    }

    // t_unit_wait's -g, geom_clip, durations and the cursor's rectangle.
    #[test]
    fn wait_values_as_bash() {
        let g = |v: &str| {
            geom_parse(v.as_bytes()).map(|g| g.map(|x| String::from_utf8(x).unwrap()).join(" "))
        };
        assert_eq!(g("1,2 30x40").as_deref(), Some("1 2 30 40"), "-g X,Y WxH");
        assert_eq!(g("1,2,30,40").as_deref(), Some("1 2 30 40"), "-g X,Y,W,H");
        assert_eq!(g("-1,2 30,40").as_deref(), Some("-1 2 30 40"), "-g X,Y W,H");
        assert_eq!(g("1,2 0x4"), None, "-g junk refused");
        let clip = |r: [i64; 4], lw: i64, lh: i64| {
            crate::shots::geom_clip(r, lw, lh).map(|(r, cut)| {
                format!(
                    "{} {} {} {}\t{}",
                    r[0],
                    r[1],
                    r[2],
                    r[3],
                    String::from_utf8(cut).unwrap()
                )
            })
        };
        assert_eq!(
            clip([10, 20, 30, 40], 100, 100).as_deref(),
            Some("10 20 30 40\t"),
            "geom_clip: inside, nothing cut"
        );
        assert_eq!(
            clip([1380, 40, 480, 330], 1854, 1056).as_deref(),
            Some("1380 40 474 330\t6 px past the right edge"),
            "geom_clip: 6 px past the right edge"
        );
        assert_eq!(
            clip([-5, -3, 120, 60], 100, 50).as_deref(),
            Some(
                "0 0 100 50\t5 px past the left edge, 3 px past the top edge, 15 px past the right edge, 7 px past the bottom edge"
            ),
            "geom_clip: every edge"
        );
        assert_eq!(
            clip([100, 0, 10, 10], 100, 50),
            None,
            "geom_clip: nothing inside (right of it)"
        );
        assert_eq!(
            clip([0, -10, 10, 10], 100, 50),
            None,
            "geom_clip: nothing inside (above it)"
        );
        let ms = |v: &str| crate::num::ms_duration(v.as_bytes());
        assert_eq!(ms("300ms"), Some(300), "300ms");
        assert_eq!(ms("1.5s"), Some(1500), "1.5s");
        assert_eq!(ms("2m"), Some(120_000), "2m");
        assert_eq!(ms("10"), Some(10_000), "a bare number is seconds");
        assert_eq!(ms("0"), None, "0 refused");
        assert_eq!(ms("2h"), Some(7_200_000), "2h (#273: hours too)");
        assert_eq!(ms("2d"), None, "junk refused");
        assert_eq!(
            ms("2"),
            Some(2000),
            "drag --hold: a bare number is seconds (t_unit_cli's)"
        );
        assert_eq!(
            cursor_rect(b"960 540"),
            Some(b"944,524,64,64".to_vec()),
            "the cursor's rectangle"
        );
    }

    // t_unit_config's ws_text: a special workspace says how it shows and hides.
    #[test]
    fn ws_text_as_bash() {
        let t: Vec<String> = ["special:omabox", "special:scratchpad", "9"]
            .iter()
            .map(|w| String::from_utf8(ws_text(w.as_bytes())).unwrap())
            .collect();
        assert_eq!(
            t.join("|"),
            "special workspace omabox, which the bar widget's Show opens and a workspace switch hides|the scratchpad (SUPER+S shows it)|workspace 9"
        );
    }

    // finding 922: the special workspace the desktop shows that is not the box's, by name.
    #[test]
    fn other_special_shown() {
        let m = |a: &str, b: &str| {
            format!(
                r#"[{{"name": "DP-1", "specialWorkspace": {{"id": 0, "name": "{a}"}}}}, {{"name": "DP-2", "specialWorkspace": {{"id": -98, "name": "{b}"}}}}]"#
            )
            .into_bytes()
        };
        let own = b"special:omabox";
        assert_eq!(other_special(&m("", ""), own), None, "none shown");
        assert_eq!(
            other_special(&m("special:omabox", ""), own),
            None,
            "the box's own"
        );
        assert_eq!(
            other_special(&m("", "special:scratchpad"), own).as_deref(),
            Some(&b"scratchpad"[..]),
            "another, on any monitor"
        );
        assert_eq!(other_special(b"not json", own), None, "unreadable: nothing");
    }

    #[test]
    fn options_as_settle_opt() {
        let c = Ctx::new(b"run", b"/x".to_vec());
        let mut s = Settle::default();
        let w = |v: &[&str]| v.iter().map(|a| a.as_bytes().to_vec()).collect::<Vec<_>>();
        s.opt(&c, &w(&["--timeout", "2s"])).ok();
        assert_eq!(s.took, 2);
        s.opt(&c, &w(&["--wait"])).ok();
        assert_eq!((s.took, s.wait), (1, true));
        s.opt(&c, &w(&["-g", "1,2 3x4"])).ok();
        s.opt(&c, &w(&["--other"])).ok();
        assert_eq!(s.took, 0);
        assert_eq!(s.args, w(&["--timeout", "2000", "--region", "1,2,3,4"]));
        assert!(s.in_window(&c, b"10", b"20").is_ok());
        assert_eq!(s.args[3], b"11,22,3,4");
        assert_eq!(ws_text(b"3"), b"workspace 3");
        assert_eq!(
            ws_text(b"special:scratchpad"),
            b"the scratchpad (SUPER+S shows it)"
        );
    }

    /// t_unit_json's settle_in_window (F8, #287): -g's and --ignore's regions (--region, --mask)
    /// moved by the window's place, the cursor's --ignore and the rest kept, the origin kept; and
    /// settle_opts_check given a --window marks it, none does not.
    #[test]
    fn in_window_and_opts_check_as_bash() {
        let c = Ctx::new(b"wait", b"/x".to_vec());
        let w = |v: &[&str]| v.iter().map(|a| a.as_bytes().to_vec()).collect::<Vec<_>>();
        let mut s = Settle {
            args: w(&[
                "--region",
                "10,5,9,9",
                "--mask",
                "1,1,2,2",
                "--quiet",
                "300",
                "--ignore",
                "5,5,64,64",
                "--strict",
            ]),
            ..Settle::default()
        };
        assert!(s.in_window(&c, b"100", b"50").is_ok());
        assert_eq!(
            s.args,
            w(&[
                "--region",
                "110,55,9,9",
                "--mask",
                "101,51,2,2",
                "--quiet",
                "300",
                "--ignore",
                "5,5,64,64",
                "--strict",
            ])
        );
        assert_eq!(s.origin, Some((b"100".to_vec(), b"50".to_vec())));
        let mut s = Settle {
            wait: true,
            ..Settle::default()
        };
        assert!(s.opts_check(&c, 1).is_ok());
        let a = s.window;
        s.window = false;
        assert!(s.opts_check(&c, 0).is_ok());
        assert_eq!((a, s.window), (true, false));
    }

    /// The box as bash's stubs had it: up (box_alive), its Hyprland not answering (hyprctl's 6) with
    /// no process to name, the desktop after AFTER, no layer holding the keyboard (kb_layers).
    struct Stub {
        after: Vec<u8>,
    }

    impl BoxSys for Stub {
        fn box_alive(&self, _: &Ctx) -> Res<bool> {
            Ok(true)
        }
        fn box_pids(&self, _: &Ctx) -> Vec<Vec<u8>> {
            Vec::new()
        }
        fn on_box_io(&self, _: &Ctx, _: &[Vec<u8>], _: Out, _: ErrTo) -> crate::exec::Ran {
            crate::exec::Ran {
                rc: 6,
                out: Vec::new(),
                refused: false,
                gone_said: false,
            }
        }
        fn desk_snap(&self, _: &Ctx) -> Vec<u8> {
            self.after.clone()
        }
        fn kb_layers(&self, _: &Ctx) -> Vec<u8> {
            Vec::new()
        }
    }

    fn sctx() -> Ctx {
        let mut c = Ctx::new(b"wait", shell::bytes(&std::env::temp_dir()).to_vec());
        c.parsed();
        c.name = b"u".to_vec();
        c.d = b"/nonexistent".to_vec();
        c
    }

    /// The tool's output: PARTS written one after the other, PAUSE apart, then its end (EOF).
    fn tool_says(parts: &[&str], pause: Duration) -> OwnedFd {
        let (r, w) = pipe().unwrap();
        let parts: Vec<String> = parts.iter().map(|p| (*p).to_string()).collect();
        std::thread::spawn(move || {
            let mut f = std::fs::File::from(w);
            for (i, p) in parts.iter().enumerate() {
                if i > 0 {
                    crate::sig::sleep(pause);
                }
                let _ = std::io::Write::write_all(&mut f, p.as_bytes());
            }
        });
        r
    }

    /// settle_end COND JSON "" on a watch whose first line is LINE and whose tool then says PARTS:
    /// what it printed and said, then "rc N".
    fn ended(st: &mut Settle, sys: &Stub, cond: &str, json: bool, sent: &[u8]) -> String {
        let ctx = sctx();
        let (rc, said) = crate::exit::heard_all(|| st.end_with(sys, &ctx, cond, json, sent));
        format!("{said}rc {}", rc.unwrap())
    }

    fn watch(line: &str, parts: &[&str], pause: Duration) -> Settle {
        Settle::given(
            line.as_bytes(),
            tool_says(parts, pause),
            std::thread::spawn(|| {}),
            Arc::new(AtomicI32::new(0)),
        )
    }

    // t_unit_settle_read (finding 217, #310): an answer, or a ready line, split across a read's
    // second keeps every part, a space included.
    #[test]
    fn split_answers_read_whole() {
        let none = Stub { after: Vec::new() };
        let rest = "t=2002 first=2 last=1970 change=27,31,7,10 ignored=- why=- late=- frames=42\n";
        let mut st = watch(
            "ready 1920x1080",
            &["u", &format!("nsatisfied changing {rest}")],
            Duration::from_millis(1500),
        );
        let out = ended(&mut st, &none, "still", false, b"");
        assert!(
            out.starts_with("unsatisfied: still changing after 2.00s"),
            "an answer split across a read timeout is read whole: {out}"
        );
        assert!(out.ends_with("rc 124"), "...124: {out}");
        let mut st = watch(
            "ready 1920x1080",
            &["unsatisfied changing ", rest],
            Duration::from_millis(1500),
        );
        let out = ended(&mut st, &none, "still", false, b"");
        assert!(
            out.starts_with("unsatisfied: still changing after 2.00s"),
            "an answer split at a space keeps it (#310): {out}"
        );
        for (parts, what) in [
            (
                ["r", "eady 1920x1080\n"],
                "settle_begin: a ready line split across a read timeout too",
            ),
            (
                ["ready ", "1920x1080\n"],
                "settle_begin: a ready line split at a space too",
            ),
        ] {
            let mut st = watch("", &parts, Duration::from_millis(1500));
            st.first_line(after(12));
            assert_eq!(
                (st.line.as_slice(), st.err.as_slice()),
                (&b"ready 1920x1080"[..], &b""[..]),
                "{what}"
            );
        }
    }

    // t_unit_wait's (#131, #162, finding 231): the 124's hint names a small region that kept
    // changing late as an --ignore; not a large one, nor over a quarter of what several monitors
    // cover.
    #[test]
    fn hint_as_bash() {
        let none = Stub { after: Vec::new() };
        let hint = |ready: &str, answer: &str| {
            let mut st = watch(ready, &[&format!("{answer}\n")], Duration::ZERO);
            ended(&mut st, &none, "still", false, b"")
        };
        assert_eq!(
            hint(
                "ready 1920x1080",
                "unsatisfied changing t=10000 first=10 last=9990 change=28,90,14,900 ignored=- why=- late=27,81,15,918 frames=500"
            ),
            "unsatisfied: still changing after 10.00s (last change 9.99s at 28,90 14x900); from 5.00s on it changed only at 27,81 15x918: --ignore \"27,81 15x918\" if that is an animation\nrc 124",
            "a 124 still changing in one small region: named as an --ignore"
        );
        assert_eq!(
            hint(
                "ready 1920x1080",
                "unsatisfied changing t=10000 first=10 last=9990 change=0,0,1920,1080 ignored=- why=- late=0,0,1000,1080 frames=500"
            ),
            "unsatisfied: still changing after 10.00s (last change 9.99s at 0,0 1920x1080)\nrc 124",
            "...over a quarter of the screen: no hint"
        );
        assert_eq!(
            hint(
                "ready 3000x2370 area=3240000",
                "unsatisfied changing t=10000 first=10 last=9990 change=1920,450,1080,900 ignored=- why=- late=1920,450,1080,900 frames=500"
            ),
            "unsatisfied: still changing after 10.00s (last change 9.99s at 1920,450 1080x900)\nrc 124",
            "...several monitors: a quarter of their own area (area=), not of the box around them"
        );
        // #640: what goes in place of the wait, for the commands that take it.
        let by = |facts: &'static str| {
            let mut st = watch(
                "ready 1920x1080",
                &[
                    "unsatisfied changing t=10000 first=10 last=9990 change=0,0,1920,1080 ignored=- why=- late=- frames=500\n",
                ],
                Duration::ZERO,
            );
            st.facts = facts;
            ended(&mut st, &none, "settle", false, b"")
        };
        let (k, c) = (by("keys"), by("click"));
        assert!(k.contains("--after 1s") && k.contains("-s 1s"), "{k}");
        assert!(c.contains("--after 1s") && !c.contains("-s 1s"), "{c}");
        assert!(!by("scroll").contains("--after"), "scroll has none");
    }

    // t_unit_wait (#307): a spot the tool took for a blinker is said on stderr (the last one, and how
    // many more), its ignored change named a blinker; JSON has it as `blinking`, null when none.
    #[test]
    fn blinker_said() {
        let none = Stub { after: Vec::new() };
        let end = |answer: &str, json: bool| {
            let mut st = watch("ready 1920x1080", &[&format!("{answer}\n")], Duration::ZERO);
            ended(&mut st, &none, "still", json, b"")
        };
        let one = "satisfied still t=2100 first=40 last=1790 change=1706,59,6,6 ignored=1706,59,6,6 why=blinker late=- blink=1706,59,6,6 blinks=1 frames=60";
        assert_eq!(
            end(one, false),
            "omabox: 1706,59 6x6 kept coming back to how it looked: left out as a blinker (a blinking or pulsing dot, a looping spinner; --strict counts it)\nsatisfied: still after 2.10s (last change 1.79s at 1706,59 6x6; ignored 6x6 at 1706,59: blinker)\nrc 0",
            "a blinker: named in the line, said on stderr"
        );
        let three = one.replace("blinks=1", "blinks=3");
        assert!(
            end(&three, false)
                .contains("left out as a blinker, and 2 more places that did (a blinking"),
            "...several: how many more"
        );
        let js = end(one, true);
        assert_eq!(
            jqv(&js, "[.blinking, .ignored.why]"),
            r#"[{"x":1706,"y":59,"w":6,"h":6,"places":1},"blinker"]"#,
            "...--json: blinking, with how many places"
        );
        let plain = "satisfied still t=400 first=- last=- change=- ignored=- why=- late=- frames=9";
        assert_eq!(
            (end(plain, false), jqv(&end(plain, true), ".blinking")),
            (
                "satisfied: still after 0.40s (no change)\nrc 0".to_string(),
                "null".to_string()
            ),
            "...none (or an older tool's line): nothing said, null"
        );
    }

    // t_unit_wait (#124, finding 181): a tool that never ends (and never answered) is killed after
    // 2 s, with what runs it; a box whose Hyprland does not answer either is said so.
    #[test]
    #[ignore = "starts a process: run by test/run.sh (cargo test -- --ignored)"]
    fn a_tool_that_never_ends_is_killed() {
        let none = Stub { after: Vec::new() };
        let (r, w) = pipe().unwrap();
        drop(w);
        let mut child = std::process::Command::new("sleep")
            .arg("300")
            .spawn()
            .unwrap();
        let pid = Arc::new(AtomicI32::new(i32::try_from(child.id()).unwrap()));
        let cpid = child.id();
        let thread = std::thread::spawn(move || {
            let _ = child.wait();
        });
        let mut st = Settle::given(b"", r, thread, pid);
        let t0 = Instant::now();
        let out = ended(&mut st, &none, "still", false, b"");
        let s = t0.elapsed().as_secs();
        assert_eq!(
            out.lines().next().unwrap_or_default(),
            "unknown: box 'u': its Hyprland did not answer (hung? omabox log -b u; omabox down u)",
            "settle_end: a tool that never ends is not waited for (#124)"
        );
        let gone = !std::path::Path::new(&format!("/proc/{cpid}")).exists();
        assert_eq!(
            (
                out.lines().last().unwrap_or_default(),
                (2..=6).contains(&s),
                gone
            ),
            ("rc 1", true, true),
            "...exit 1 within seconds ({s} s), the tool killed"
        );
    }

    /// wf_snap JQ: the base snapshot of t_unit_wait_facts (foot "K" focused on workspace 1, the bar
    /// drawn, the launcher mapped at 1x1) changed by JQ.
    fn wf_snap(m: &str) -> Vec<u8> {
        let base = r#"{events: 100,
    clients: [{address: "0xa", mapped: true, hidden: false, class: "foot", title: "K", pid: 40, workspace: {id: 1, name: "1"},
      at: [0, 0], size: [960, 1080], floating: false, fullscreen: 0}],
    layers: {"HEADLESS-2": {levels: {"0": [{address: "0x1", namespace: "omarchy-background", x: 0, y: 0, w: 1920, h: 1080}], "1": [],
      "2": [{address: "0x2", namespace: "omarchy-bar", x: 0, y: 1046, w: 1920, h: 34}],
      "3": [{address: "0x3", namespace: "omarchy-menu", x: 0, y: 0, w: 1, h: 1}]}}},
    active: {address: "0xa", class: "foot", title: "K", workspace: {id: 1, name: "1"}},
    workspace: {id: 1, name: "1"},
    monitors: [{id: 0, activeWorkspace: {id: 1}, specialWorkspace: {id: 0}}]}"#;
        let r = jq::jq(
            &["-c", "-n", &format!("{base} | {m}")],
            None,
            jq::Err::Inherit,
        );
        assert!(r.ok());
        r.text()
    }

    fn jqv(js: &str, prog: &str) -> String {
        // (what was said on stderr comes before the document)
        let line = js
            .lines()
            .find(|l| !l.starts_with("omabox: "))
            .unwrap_or_default();
        String::from_utf8_lossy(
            &jq::jq(&["-c", prog], Some(line.as_bytes()), jq::Err::Inherit).text(),
        )
        .into_owned()
    }

    // #670: the events log's closings by their time, read from its end.
    #[test]
    fn a_closing_just_before() {
        let log = b"1000.100 openwindow>>a,1,foot,foot\n1000.900 closewindow>>a\n1001.000 activewindow>>,\n";
        assert!(closed_since(log, 1_000_900), "at that moment");
        assert!(!closed_since(log, 1_000_901), "...before it: too old");
        assert!(
            closed_since(&cat!(log, "1001.2"), 1_000_000),
            "...a line cut short: passed over"
        );
        assert!(!closed_since(
            b"1000.100 openwindow>>closewindow>>,1,a,b\n",
            0
        ));
        assert!(!closed_since(b"", 0));
    }

    // #670: what is a program's own come up: a new window, or a layer of one that had none.
    #[test]
    fn opened_window_or_layer() {
        let b = wf_snap(r#".layers[].levels[][].pid = 7"#);
        let o = |m: &str| opened_now(&b, &wf_snap(&format!(".layers[].levels[][].pid = 7 | {m}")));
        assert!(!o("."));
        assert!(o(r#".clients += [.clients[0] | .address = "0xb"]"#));
        assert!(
            o(r#".clients[0].pid = 41"#),
            "at the address of the one just closed: another"
        );
        let f = desk_facts(
            &b,
            &wf_snap(r#".clients[0].pid = 41 | .clients[0].title = "N""#),
        );
        assert_eq!(
            jqv(&String::from_utf8_lossy(&f), ".line"),
            r#""window opened, focused: foot \"N\"; window closed: foot \"K\"""#,
            "...and said as one opened, not a new title"
        );
        let l = |ns: &str, pid: u32, w: u32| {
            format!(
                r#".layers["HEADLESS-2"].levels["3"] += [{{address: "0x9", namespace: "{ns}", pid: {pid}, w: {w}, h: 50}}]"#
            )
        };
        assert!(o(&l("x", 8, 50)), "a new program's layer");
        assert!(o(&l("omarchy-bar", 8, 50)), "...by any name");
        assert!(!o(&l("x", 8, 1)), "...not drawn yet: not");
        assert!(o(&l("x", 7, 50)), "one the running shell opened for it");
        assert!(
            o(r#".layers["HEADLESS-2"].levels["3"][0] += {w: 600, h: 480}"#),
            "...its menu, mapped at 1x1 before"
        );
        assert!(!o(&l("omarchy-bar", 7, 50)), "...one more of its bar: not");
        for ns in [
            "omarchy-notifications",
            "omarchy-osd",
            "swaync-Notification-window",
        ] {
            assert!(!o(&l(ns, 7, 50)), "a toast is nobody's: {ns}");
            assert!(!o(&l(ns, 8, 50)), "...a notification daemon's own: {ns}");
        }
    }

    // t_unit_wait_facts (#274): settle_end with the facts. The line keeps its start, the facts after
    // it; JSON adds changes, target and events_since; the exit code is the screen's.
    #[test]
    fn facts_as_bash() {
        let menu = r#".layers["HEADLESS-2"].levels["3"] = [{address: "0x4", namespace: "omarchy-menu", x: 660, y: 300, w: 600, h: 480}]"#;
        let zen = r#"{address: "0xb", mapped: true, hidden: false, class: "zenity", title: "Save as", pid: 41, workspace: {id: 1, name: "1"},
    at: [960, 0], size: [960, 1080], floating: false, fullscreen: 0}"#;
        let s = wf_snap(&format!(
            ".clients += [{zen} | .floating = true | .at = [800, 400] | .size = [300, 200]]"
        ));
        let yes = "satisfied settled t=540 first=10 last=240 change=660,300,600,480 ignored=- why=- frames=30";
        let nothing =
            "unsatisfied nothing t=2000 first=- last=- change=- ignored=- why=- frames=60";
        let se = |answer: &str, facts: &'static str, before: &[u8], after: &[u8], json: bool| {
            let mut st = watch("ready 1920x1080", &[&format!("{answer}\n")], Duration::ZERO);
            st.facts = facts;
            st.fxy = b"900 450".to_vec();
            st.before = before.to_vec();
            let sys = Stub {
                after: after.to_vec(),
            };
            ended(&mut st, &sys, "settle", json, b"the keys were sent")
        };
        assert_eq!(
            se(yes, "keys", &wf_snap("."), &wf_snap(menu), false),
            "satisfied: settled after 0.54s (last change 0.24s at 660,300 600x480); layer omarchy-menu opened\nrc 0",
            "settle_end: the facts after the screen's words"
        );
        assert_eq!(
            se(nothing, "keys", &s, &s, false),
            "omabox: tip, said once per box: a window slow to open (a file chooser) can come after --start (2s unless given); --start 5s waits longer for it\nunsatisfied: nothing changed in 2.00s; the keys went to foot \"K\" (focused); no window, layer or focus changed; the keys were sent: look before sending again\nrc 124",
            "...a 124: where the keys went, and that nothing moved; look before sending again"
        );
        assert_eq!(
            se(nothing, "click", &s, b"", false),
            "omabox: tip, said once per box: a window slow to open (a file chooser) can come after --start (2s unless given); --start 5s waits longer for it\nunsatisfied: nothing changed in 2.00s; the click at 900,450 was on zenity \"Save as\" (its 100,50); the keys were sent: take a shot (omabox shot) before sending again\nrc 124",
            "...the desktop not read after: where the click went, nothing claimed; a shot as before"
        );
        // (run -d's own --start is 5 s: the tip only for a shorter one the caller gave, #685)
        let run = |args: &[&[u8]]| {
            let mut st = watch(
                "ready 1920x1080",
                &[&format!("{nothing}\n")],
                Duration::ZERO,
            );
            st.facts = "run";
            st.args = args.iter().map(|a| a.to_vec()).collect();
            let sys = Stub { after: Vec::new() };
            ended(&mut st, &sys, "settle", false, b"the command was started")
        };
        assert!(
            run(&[]).starts_with("unsatisfied: "),
            "run -d --wait: no tip"
        );
        assert!(
            run(&[b"--start", b"1000"]).starts_with("omabox: tip, said once per box: a window slow to open (a file chooser) can come after --start (5s unless given); --start 5s"),
            "...but with a --start under 5 s, its own default said"
        );
        assert_eq!(
            se(yes, "keys", b"", &s, false),
            "satisfied: settled after 0.54s (last change 0.24s at 660,300 600x480)\nrc 0",
            "...nor before: the line as it was"
        );
        let out = se(yes, "keys", &wf_snap("."), &wf_snap(menu), true);
        assert_eq!(
            jqv(&out, "keys_unsorted | join(\" \")"),
            "\"result condition message elapsed first_change last_change change late_changes ignored frames blinking changes target events_since not_responding delivered retry\"",
            "--json: today's fields, then changes, target, events_since and not_responding (#487), delivered and retry (#547)"
        );
        assert_eq!(
            jqv(&out, "[.delivered, .retry]"),
            r#"["verified","unsafe"]"#,
            "...an action seen to land: verified, and never safe to send again (#547)"
        );
        assert_eq!(
            jqv(
                &out,
                "[.changes, .target.kind, .target.window.class, .events_since]"
            ),
            r#"[[{"kind":"layer_opened","namespace":"omarchy-menu","at":{"x":660,"y":300,"w":600,"h":480}}],"window","foot",100]"#,
            "...their values"
        );
        assert_eq!(
            jqv(&out, ".message"),
            "\"settled after 0.54s (last change 0.24s at 660,300 600x480); layer omarchy-menu opened\"",
            "...the message has the facts too"
        );
        let out = se(yes, "keys", &s, b"", true);
        assert_eq!(
            jqv(&out, ".changes"),
            "null",
            "...changes null when the desktop could not be read after"
        );
        let out = se(yes, "", &s, &wf_snap(menu), true);
        assert_eq!(
            jqv(&out, "keys_unsorted | join(\" \")"),
            "\"result condition message elapsed first_change last_change change late_changes ignored frames blinking\"",
            "...wait (no action): today's fields only"
        );
        let out = se(nothing, "click", &wf_snap("."), &wf_snap("."), true);
        assert_eq!(
            jqv(&out, "[.result, .delivered, .retry]"),
            r#"["unsatisfied","sent","unsafe"]"#,
            "...an action whose change was not seen: sent, not verified, unsafe to send again (#547)"
        );
        assert!(
            out.starts_with("omabox: ")
                && out.lines().rev().nth(1).is_some_and(|l| l.starts_with('{')),
            "...said on stderr before the document, which is last (#685): {out}"
        );
        let out = se(
            "unknown lost t=2000 first=- last=- change=- ignored=- why=- frames=60",
            "keys",
            &s,
            &s,
            false,
        );
        assert_eq!(
            out,
            "unknown: box 'u': its Hyprland did not answer (hung? omabox log -b u; omabox down u); the keys were sent before the screen could be watched to the end\nrc 1",
            "...unknown: one line too (#685)"
        );
        let out = se(yes, "run", &wf_snap("."), &wf_snap("."), true);
        assert_eq!(
            jqv(&out, "has(\"delivered\")"),
            "false",
            "...run -d --wait sends no input: no delivered"
        );
    }
}
