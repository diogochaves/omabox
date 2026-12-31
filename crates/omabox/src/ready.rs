//! up, from its launch to a box ready (#324 wave 5a): the waits for Hyprland, the shell and its bar, a
//! start that died, the owner gone. As bin/omabox's ready_timeout, wait_hyprland, wait_ready,
//! bar_settle, shell_crash and shell_watch, died_starting, starting_ok and up_owner_check (with
//! teardown.rs's kill_box, kill_reapers, rm_box), box_held, more_screens and client_render_check.
//! The teardown and the HOME sweep are teardown.rs's; box_json is cmd/ls.rs's (#530 design-5).

use crate::boxes::{BoxSys, RealBox, box_home_file, box_home_read, run_read};
use crate::boxmeta::BoxMeta;
use crate::cat;
use crate::exec::{ErrTo, ExecOpts, Out, Redir, box_exec, on_box, pipe, read_all};
use crate::exit::{Ctx, Exit, Res, muted, say};
use crate::jq::{self, Args};
use crate::mon::w;
use crate::settle::{after, mono_ms, past};
use crate::shell::{self, strip_nl};
use crate::shellnote::{shell_crash_dirs, shell_pid, shell_running_with};
use crate::teardown::{kill_reapers, owner_alive};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::time::{Duration, Instant};

/// A replacement bar owns its layers and may ignore the stock layout, tray included (#631).
const BAR_JQ: &str = r#"if (.bar.id // "") | IN("", "omarchy.bar") | not then "replacement"
    elif [.bar.layout[][]? | if type == "object" then .id else . end] | index("omarchy.tray") then "tray"
    else "stock" end"#;
/// On shells before desktopReady, listPlugins marks the active bar enabled.
const ACTIVE_BAR_JQ: &str =
    r#"any(.[]; .enabled and .id != "omarchy.bar" and (.kinds | index("bar")))"#;
/// intro_cover: Omarchy 4.5's start-up cover on the Overlay level (#291, finding 415).
const INTRO_COVER_JQ: &str = r#"first(.[].levels["3"][]? | select(.namespace == "omarchy-background") | "\(.x),\(.y) \(.w)x\(.h)")"#;
/// shell_adopt: the pid of the shell another start brought up (finding 248).
const ADOPT_JQ: &str = "first(.[].pid) // empty";
/// A layer drawn (not a hidden 1x1 nor an empty one, as LAYER_AT_JQ has it) in `hyprctl -j layers`'
/// answer, whatever its namespace, of one of the shell's processes ($pids, the box's numbering:
/// Hyprland's `pid` is its client's): a plain box's shell (`up --shell CMD`, #247, #438) is up. $pids
/// null (a shell.sh that wrote no slot): any process's. Its namespace.
const SHELL_LAYER_JQ: &str = r#"first(.. | objects | select(has("namespace") and .w > 1 and .h > 1
      and ($pids == null or (.pid as $p | any($pids[]; . == $p))))
    | .namespace) // empty"#;
/// Every namespace the shell's processes ($pids) drew a layer in, a line each, sorted.
const SHELL_LAYERS_JQ: &str = r#"[.. | objects | select(has("namespace") and .w > 1 and .h > 1
      and ($pids == null or (.pid as $p | any($pids[]; . == $p)))) | .namespace] | unique | .[]"#;
/// `qs list --all -j`'s instances of this start of the shell: one of its processes ($pids, #438),
/// or, with no slot ($pids null), its own pid ($shell, shell.sh's, which CMD's exec keeps) or one
/// started after its mark ($mark; all the box's numbering). The folders of their configs, one a line
/// (#247: a plain box's shell's, as its crash reports name them).
const SHELL_CONFIGS_JQ: &str = r#".[]? | select(if $pids != null then (.pid as $p | any($pids[]; . == $p))
      else (.pid // 0) > $mark or .pid == $shell end)
    | .config_path // empty | sub("/[^/]*$"; "")"#;
/// shell_adopt's write of that pid where shell.sh keeps it, in the box.
const ADOPT_SH: &str =
    r#"f=$XDG_RUNTIME_DIR/omabox-shell.pid; echo "$1" > "$f.new" && mv -f "$f.new" "$f""#;
/// shell_configs_note's write, in the box as ADOPT_SH's (S7: the box's runtime dir is the box's to
/// change, so the host writes nothing there itself).
const CONFIGS_SH: &str = r#"f=$XDG_RUNTIME_DIR/omabox-shell.configs; printf '%s' "$1" > "$f.new" && mv -f "$f.new" "$f""#;
/// more_screens (#308).
const MORE_SCREENS_JQ: &str = r#"[.[] | select((.disabled | not) and .name != $main)
    | " + \(.width)x\(.height)@\(.refreshRate * 100 | round / 100)" + ((.scale * 100 | round / 100) as $s
      | if $s == 1 then "" else ",scale=\($s)" end)] | join("")"#;
/// egl_render's awk: the OpenGL ES profile's renderer, else the first one named (#204, finding 290).
const EGL_AWK: &str = r#"/^OpenGL ES profile renderer: / { sub(/^[^:]*: /, ""); es = $0 }
    /renderer: / && first == "" { first = $0; sub(/^[^:]*: /, "", first) }
    END { print (es != "" ? es : first) }"#;
/// egl_render's record.
const EGL_JQ: &str = r#"{renderer: $r, software: ($r | test("llvmpipe|softpipe|swrast|software rasterizer|lavapipe"; "i"))}"#;
const CLIENT_RENDER_JQ: &str = ".client_render = $r";
const RENDER_DRIVER_JQ: &str = ".render.driver // empty";
/// soft_note: the renderer, when it is software.
const SOFT_JQ: &str = "select(.software == true) | .renderer";

/// UP_OWNER: a throwaway box's `omabox run` (`up --owner`), its pid and start time as box.json has
/// them (an empty start: a box.json from before owner_start, the pid alone to go by).
pub struct Owner {
    pub pid: Vec<u8>,
    pub start: Vec<u8>,
}

/// What up's waits share from the launch on: the owner it goes with, whether a jailed caller's covers
/// were made (#210: died_starting's hint), the crash folders before the shell started (SHELL_BEFORE:
/// up sets it once the HOME is seeded, from shell_crash_dirs) and when the bar came (BAR_AT, mono_ms,
/// set by wait_ready: finding 450, where bash read the wall clock). BEFORE_END drops up's own undo
/// (bash's `trap - EXIT`): up_owner_check calls it before it ends the box itself. AQ_UNFIXED: what
/// the box's aquamarine lacks and how to get it (Aq's lacks and howto), when it lacks #415's fix
/// (#406: wait_hyprland's timeout names it); empty when it has it.
pub struct Ready<'a> {
    pub owner: Option<Owner>,
    pub covers: bool,
    pub shell_before: Vec<u8>,
    pub bar_at: i64,
    pub before_end: &'a dyn Fn(),
    pub aq_unfixed: Vec<u8>,
}

/// ready_timeout (#273): $OMABOX_READY_TIMEOUT, a duration (30s, 2m; a bare number is seconds), as
/// whole seconds, rounded up. up asks it before any box starts, so a bad value is said then.
pub fn ready_timeout(ctx: &Ctx) -> Res<u64> {
    let raw = crate::paths::ready_timeout_raw();
    let Some(ms) = crate::num::ms_duration(&raw) else {
        return Err(ctx.die(cat!(
            "OMABOX_READY_TIMEOUT takes a duration, like 30s or 2m (a bare number is seconds), got ",
            raw
        )));
    };
    Ok(u64::try_from(ms.saturating_add(999) / 1000).unwrap_or(0))
}

fn poll() {
    crate::sig::sleep(Duration::from_millis(100));
}

/// starting_ok: where up waits on its box, one that died, or a throwaway's whose `omabox run` is
/// gone, ends it now.
pub fn starting_ok(ctx: &Ctx, r: &Ready) -> Res<()> {
    starting_ok_with(&RealBox, ctx, r)
}

fn starting_ok_with<S: BoxSys + ?Sized>(sys: &S, ctx: &Ctx, r: &Ready) -> Res<()> {
    if !sys.box_alive(ctx)? {
        return Err(died_starting(ctx, r.covers));
    }
    up_owner_check_with(sys, ctx, r.owner.as_ref(), r.before_end)
}

/// up_owner_check (#222): a throwaway box's up whose `omabox run` is gone (killed outright while up
/// waited on the box) ends the box itself, as the reaper's down would; one whose PID 1 will not go
/// stays, dead, for the reaper. BEFORE_END first (up's undo dropped: bash's `trap - EXIT`), and
/// SIGPIPE ignored (`trap '' PIPE`): the run read this up's stderr, and a write to it could end this
/// process. Said last. Err(1) when it ended the up.
pub fn up_owner_check(ctx: &Ctx, owner: Option<&Owner>, before_end: &dyn Fn()) -> Res<()> {
    up_owner_check_with(&RealBox, ctx, owner, before_end)
}

fn up_owner_check_with<S: BoxSys + ?Sized>(
    sys: &S,
    ctx: &Ctx,
    owner: Option<&Owner>,
    before_end: &dyn Fn(),
) -> Res<()> {
    let Some(o) = owner else { return Ok(()) };
    if owner_alive(&o.pid, &o.start) {
        return Ok(());
    }
    before_end();
    // SAFETY: SIGPIPE's disposition set to ignored; no handler of ours is replaced.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
    let mut left = "";
    if muted(|| sys.kill_box(ctx)) {
        kill_reapers(ctx);
        sys.rm_box(ctx);
        let _ = std::fs::remove_file(ctx.in_boxes(cat!(".lock-", ctx.name)));
    } else {
        left = " (left, dead, to its reaper)";
    }
    say(cat!(
        "box '",
        ctx.name,
        "': its omabox run (",
        o.pid,
        ") is gone: not starting it",
        left
    ));
    Err(Exit(1))
}

/// box_held PID (#210): the box's PID 1 is blocked reading fd 4, the box's go pipe: bwrap's
/// --block-fd, which it reaches only once every mount is made.
pub fn box_held(ctx: &Ctx, pid: &[u8]) -> bool {
    let fd4 = std::fs::read_link(shell::path(&cat!("/proc/", pid, "/fd/4")));
    if !fd4.is_ok_and(|l| shell::bytes(&l) == cat!(ctx.d, "/go").as_slice()) {
        return false;
    }
    let (Ok(wc), Ok(sc)) = (
        std::fs::read(shell::path(&cat!("/proc/", pid, "/wchan"))),
        std::fs::read(shell::path(&cat!("/proc/", pid, "/syscall"))),
    ) else {
        return false;
    };
    crate::exit::contains(&strip_nl(&wc), b"pipe_read")
        && crate::exit::contains(&strip_nl(&sc), b" 0x4 ")
}

/// What a VM's render node needs for a box (install.sh says the same, finding 538).
pub(crate) const VIRGL_HINT: &[u8] = b"in a VM, virtio-gpu with virgl (QEMU's virtio-vga-gl, libvirt's accel3d with an OpenGL display)";

/// render_why (#396, finding 568): why a headless box's labwc could not render on its GPU, from the
/// head of its log, else empty. wlroots refuses a render node whose EGL device is software (a VM's
/// virtio-gpu without virgl: "Software rendering detected"), or finds no EGL on it ("Could not
/// initialize EGL", from its GLES2 renderer); either way labwc goes on with pixman, which offers no
/// dmabuf, and the box's Hyprland aborts (CBackend::create() failed!), its line only in labwc.log.
fn render_why(ctx: &Ctx) -> Vec<u8> {
    let Some(log) = box_home_read(&ctx.d, "labwc.log", 256 * 1024) else {
        return Vec::new();
    };
    let crate::boxmeta::Render { node, driver, .. } = crate::boxmeta::BoxMeta::load(&ctx.d).render;
    if !crate::exit::contains(&log, b"Software rendering detected")
        && !crate::exit::contains(&log, b"Could not initialize EGL")
    {
        return Vec::new();
    }
    let other = if driver.is_empty() {
        Vec::new()
    } else {
        crate::shots::other_gpu(&driver)
    };
    render_why_from(&log, &node, &driver, &other)
}

/// render_why on labwc's LOG, the box's render NODE and its DRIVER, and OTHER as other_gpu gives it
/// (`renderD129 nvidia`, or empty): what to say, or empty when LOG says neither failure.
fn render_why_from(log: &[u8], node: &[u8], driver: &[u8], other: &[u8]) -> Vec<u8> {
    let node: &[u8] = if node.is_empty() {
        b"its render node"
    } else {
        node
    };
    let lines = || log.split(|&c| c == b'\n');
    let mut m = if lines().any(|l| crate::exit::contains(l, b"Software rendering detected")) {
        cat!(
            "a box needs GPU rendering: ",
            node,
            " renders in software only (no 3D acceleration)"
        )
    } else if lines().any(|l| {
        crate::exit::contains(l, b"[render/gles2/")
            && crate::exit::contains(l, b"Could not initialize EGL")
    }) {
        // EGL's own reason: the first `message: "..."` of an [EGL] line.
        let egl = lines()
            .filter(|l| crate::exit::contains(l, b"[EGL]"))
            .find_map(|l| {
                let i = l.windows(10).position(|w| w == b"message: \"")? + 10;
                let t = &l[i..];
                let j = t.iter().rposition(|&c| c == b'"')?;
                Some(shell::cut_line(&t[..j], 200).to_vec())
            })
            .filter(|s| !s.is_empty());
        let mut m = cat!("a box needs GPU rendering: labwc found no EGL on ", node);
        if let Some(e) = egl {
            m.extend(cat!(" (EGL: ", e, ")"));
        }
        m
    } else {
        return Vec::new();
    };
    if driver == b"virtio_gpu" {
        m.extend(cat!("; ", VIRGL_HINT));
    }
    if !other.is_empty() {
        let n = other.split(|&c| c == b' ').next().unwrap_or_default();
        m.extend(cat!(
            "; a box on another GPU: OMABOX_RENDER_NODE=/dev/dri/",
            n,
            " omabox up --new (",
            n,
            " is ",
            after_space(other),
            ")"
        ));
    }
    m
}

/// What a failed up points at when nothing it read says why (#698). doctor --smoke's own up is told
/// of the releases alone.
pub const SMOKE_HINT: &str = "omabox doctor --smoke checks this machine and starts a test box; ";

/// Where to go on when up cannot say why the box did not start: a program newer than this omabox
/// (passt 2026_12_23, #654) looks like this, and a newer omabox is then the way out.
pub fn way_on() -> Vec<u8> {
    cat!(
        "; ",
        SMOKE_HINT,
        "this is omabox ",
        crate::cmd::version::version_text(),
        ", newer releases: ",
        crate::newer::PAGE
    )
}

/// died_starting COVERS: a box that ended while up waited for it, said with why its labwc could not
/// render when it logged that (#396), else Hyprland's last line when it logged one (finding 95),
/// else why share/session.sh ended it (finding 245), else bwrap's own refusal (a jailed caller's
/// cover, COVERS: #210).
pub fn died_starting(ctx: &Ctx, covers: bool) -> Exit {
    let mut why = Vec::new();
    let render = render_why(ctx);
    let last = box_home_file(&ctx.d, "hyprland.log")
        .map(|f| crate::boxes::tail_file(f, crate::boxes::READ_CAP))
        .map(|t| last_line(&t))
        .unwrap_or_default();
    let boxlog = std::fs::read(ctx.at("box.log")).unwrap_or_default();
    let sess = boxlog
        .split(|&c| c == b'\n')
        .find(|l| l.starts_with(b"session.sh: ") && !l.starts_with(b"session.sh: Hyprland "))
        .map(|l| shell::cut_line(l, 200))
        .filter(|s| !s.is_empty());
    let bw = boxlog
        .split(|&c| c == b'\n')
        .find(|l| l.starts_with(b"bwrap: "))
        .map(|l| shell::cut_line(l, 300))
        .filter(|s| !s.is_empty());
    if !render.is_empty() {
        why = cat!(" (", render, ")");
    } else if !last.is_empty() {
        why = cat!(" (Hyprland: ", last, ")");
    } else if let Some(s) = sess {
        why = cat!(" (", s.strip_prefix(b"session.sh: ").unwrap_or(s), ")");
    } else if let Some(s) = bw {
        why = cat!(" (", s, ")");
        if covers {
            why.extend_from_slice(
                b"; if the jail renamed a folder holding a path it hides meanwhile, try again",
            );
        }
    }
    let hint = if why.is_empty() { way_on() } else { Vec::new() };
    ctx.die(cat!(
        "box '",
        ctx.name,
        "' died while starting",
        why,
        "; logs: ",
        ctx.d,
        "/home/*.log ",
        ctx.d,
        "/box.log",
        hint
    ))
}

/// `grep -v '^[[:space:]]*$' | tail -n 1 | sed 's/^[[:space:]]*//'`: the last line that is not blank,
/// its leading blanks off.
fn last_line(t: &[u8]) -> Vec<u8> {
    let sp = |c: &u8| matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
    t.split(|&c| c == b'\n')
        .rfind(|l| !l.iter().all(sp))
        .map(|l| {
            let i = l.iter().position(|c| !sp(c)).unwrap_or(l.len());
            l[i..].to_vec()
        })
        .unwrap_or_default()
}

/// wait_hyprland: until the box's Hyprland is up (share/hyprland.lua writes omabox.env once it is).
pub fn wait_hyprland(ctx: &Ctx, r: &Ready) -> Res<()> {
    wait_hyprland_with(&RealBox, ctx, r)
}

fn wait_hyprland_with<S: BoxSys + ?Sized>(sys: &S, ctx: &Ctx, r: &Ready) -> Res<()> {
    let t = ready_timeout(ctx)?;
    let deadline = after(t);
    while !ctx
        .at("run/omabox.env")
        .metadata()
        .is_ok_and(|m| m.len() > 0)
    {
        starting_ok_with(sys, ctx, r)?;
        if past(deadline) {
            let why = not_up_why(render_why(ctx), &r.aq_unfixed, || starting_monitors(ctx));
            return Err(ctx.die(cat!(
                "Hyprland not up after ",
                t.to_string(),
                "s",
                why,
                "; logs: ",
                ctx.d,
                "/home/*.log"
            )));
        }
        poll();
    }
    Ok(())
}

/// What wait_hyprland's timeout adds after "Hyprland not up after Ns": why labwc could not render
/// (RENDER), when it logged that; else, for a box whose aquamarine lacks #415's fix (AQ_UNFIXED, as
/// Ready has it), a Wayland output of its Hyprland that never got a size (MONITORS: `hyprctl -j
/// monitors all`, asked only then), which is that race (#406): the size of the box's window came
/// before aquamarine made its output, and was lost; else nothing.
fn not_up_why(
    render: Vec<u8>,
    aq_unfixed: &[u8],
    monitors: impl FnOnce() -> Option<Vec<u8>>,
) -> Vec<u8> {
    if !render.is_empty() {
        return cat!(" (", render, ")");
    }
    if aq_unfixed.is_empty() {
        return Vec::new();
    }
    match monitors().as_deref().and_then(unsized_output) {
        Some(m) => cat!(
            ": its output ",
            m,
            " never got a size, as can happen without ",
            aq_unfixed
        ),
        None => Vec::new(),
    }
}

/// A Wayland output (an interactive box's window, a labwc screen's) at 0x0 in MONITORS, `hyprctl -j
/// monitors all`'s answer: its name.
fn unsized_output(mons: &[u8]) -> Option<Vec<u8>> {
    let (vals, _) = crate::json::values(mons);
    let num = |m: &serde_json::Value, k: &str| m.get(k).and_then(serde_json::Value::as_i64);
    vals.iter()
        .filter_map(serde_json::Value::as_array)
        .flatten()
        .find_map(|m| {
            let n = m.get("name")?.as_str()?;
            (n.starts_with("WAYLAND-") && num(m, "width") == Some(0) && num(m, "height") == Some(0))
                .then(|| n.as_bytes().to_vec())
        })
}

/// The box's Hyprland's monitors (`hyprctl -j monitors all`) while up still waits for it, before its
/// omabox.env names its instance: the one folder in the box's runtime dir's hypr/, a tame name, not
/// a link (the box writes that dir). None when there is no single one, or no answer in 3 s.
fn starting_monitors(ctx: &Ctx) -> Option<Vec<u8>> {
    let h = ctx.at("run/hypr");
    if h.is_symlink() {
        return None;
    }
    let mut names = std::fs::read_dir(&h)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.file_name().as_bytes().to_vec());
    let sig = names.next()?;
    if names.next().is_some() || !shell::re_match("^[A-Za-z0-9_.-]+$", &sig) {
        return None;
    }
    let r = crate::exec::on_box_starting(
        ctx,
        &sig,
        &w(&[b"timeout", b"3", b"hyprctl", b"-j", b"monitors", b"all"]),
        Out::Capture(Some(1 << 20)),
        ErrTo::Null,
    );
    (r.rc == 0 && !r.refused).then_some(r.out)
}

/// `on_box hyprctl -j layers [2>/dev/null]`: the box's layers, as hyprctl answered (or nothing).
fn layers(ctx: &Ctx, err: ErrTo) -> crate::exec::Ran {
    on_box(
        ctx,
        &w(&[b"hyprctl", b"-j", b"layers"]),
        false,
        Out::Capture(None),
        err,
    )
}

/// `... | layer_at NS`: where layer NS is drawn in LAYERS, or empty; and jq's status.
fn layer_at(lays: &[u8], ns: &str, err: jq::Err) -> jq::Ran {
    Args::new(&["-r", "--arg", "n", ns])
        .arg(crate::jqprog::LAYER_AT_JQ)
        .run(Some(lays), err)
}

/// `box_sys ARGV... >/dev/null 2>&1` (or captured): its status and output (None: the box was not
/// there to run it in).
fn box_sys_rc(ctx: &mut Ctx, argv: &[&[u8]]) -> Option<(i32, Vec<u8>)> {
    crate::layer::box_sys_out(ctx, &w(argv))
}

/// `$(box_exec ARGV... 2>/dev/null [</dev/null] | head -c LIMIT)`: its status and its output, raw
/// (None: refused, the box gone).
fn box_exec_out(
    ctx: &mut Ctx,
    argv: &[Vec<u8>],
    stdin_null: bool,
    limit: Option<usize>,
) -> Option<(i32, Vec<u8>)> {
    let (r, wr) = pipe().ok()?;
    let reader = std::thread::spawn(move || read_all(r, limit));
    let rc = {
        let _e = Redir::null(2);
        box_exec(
            ctx,
            argv,
            ExecOpts {
                stdin_null,
                stdout: Some(wr.as_raw_fd()),
                ..ExecOpts::default()
            },
        )
    };
    drop(wr);
    let out = reader.join().unwrap_or_default();
    rc.ok().map(|rc| (rc, out))
}

/// Omarchy 4.6 waits for the selected bar to load and, when it reports it, draw. On 4.5
/// check for an active replacement: a ping alone can succeed while plugins are still loading.
fn replacement_ready(ctx: &mut Ctx) -> bool {
    match crate::omshell::ipc(ctx, &[b"shell", b"desktopReady"]) {
        Ok(answer) => answer == b"true",
        Err(_) => crate::plugins::list_plugins(ctx).is_some_and(|list| {
            Args::new(&["-e", ACTIVE_BAR_JQ])
                .run(Some(&list), jq::Err::Null)
                .ok()
        }),
    }
}

/// wait_ready WANT_SHELL: Hyprland up, an NVIDIA box's screen at its size, then (WANT_SHELL) the bar
/// on screen with the tray watcher when its layout has a tray, the start-up cover gone, the
/// notification server, and a headless box's bar holding still. Sets R.bar_at.
pub fn wait_ready(ctx: &mut Ctx, r: &mut Ready, want_shell: bool) -> Res<()> {
    let t = ready_timeout(ctx)?;
    let deadline = after(t);
    wait_hyprland(ctx, r)?;
    let m = BoxMeta::load(&ctx.d);
    if m.wayland_screen {
        // labwc's initial xdg configure can replace the requested mode with 1280x720. Reapply it
        // after Hyprland starts, when the parent headless output already has the requested size.
        let size = &m.size;
        let lua = cat!(
            "hl.monitor({ output = 'WAYLAND-1', mode = '",
            size,
            "', position = '0x0', scale = ",
            m.scale_or_1(),
            " })"
        );
        let e = on_box(
            ctx,
            &w(&[b"hyprctl", b"eval", &lua]),
            false,
            Out::Null,
            ErrTo::Inherit,
        )
        .or_exit()?;
        if e.rc != 0 {
            return Err(ctx.die(cat!("could not set the NVIDIA box screen to ", size)));
        }
        loop {
            let screen = muted(|| crate::screen::box_screen(ctx)).unwrap_or_default();
            if after_space(&screen) == size.as_slice() {
                break;
            }
            starting_ok(ctx, r)?;
            if past(deadline) {
                return Err(ctx.die(cat!(
                    "NVIDIA box screen stayed at ",
                    after_space(&screen),
                    ", asked for ",
                    size
                )));
            }
            poll();
        }
    }
    if !want_shell {
        return Ok(());
    }
    // A plain box's shell (`up --shell CMD`, #247): up once one of its processes (#438: CMD's slot,
    // what a launcher left) has drawn a layer, whatever its namespace; Omarchy's bar, tray, cover and
    // notification waits are not its.
    // A desk box's (#321 step 4, finding 703) is the same slot, filled by what its user's config
    // started (share/desk-shell.lua), which is known once Hyprland is up: the config started none
    // omabox knows (and up had no guess) fails here at once; nothing said at all (a config that never
    // ran desk-shell.lua), or a shell whose program is not installed (`missing`, finding 701), is a
    // desk with no shell, as a plain box without --shell.
    if crate::boxes::slot_shell(&ctx.d) {
        let desk = BoxMeta::load(&ctx.d).shell_cmd.is_empty();
        if desk && run_read(&ctx.d, crate::shellnote::DESK_SHELL_CMD).is_none() {
            use crate::shellnote::{DeskSlot, desk_slot};
            if desk_slot(ctx) == DeskSlot::None {
                return Err(ctx.die(cat!(
                    "your desktop's config started no shell omabox knows (see ",
                    ctx.d,
                    "/home/autostart.log): up --shell CMD names one, --no-shell runs none"
                )));
            }
            return Ok(());
        }
        let cmd = crate::shellnote::slot_cmd(ctx);
        loop {
            let l = layers(ctx, ErrTo::Null);
            let pids = pids_json(crate::shellnote::shell_pids_with(&RealBox, ctx));
            if !Args::new(&["-r", "--argjson", "pids"])
                .arg(&pids)
                .arg(SHELL_LAYER_JQ)
                .run(Some(&l.out), jq::Err::Null)
                .text()
                .is_empty()
            {
                break;
            }
            starting_ok(ctx, r)?;
            if let Some(how) = shell_crash(ctx, r, shell_pid(ctx).as_deref()) {
                let m = shell_crash_text(ctx, "while", &how);
                return Err(ctx.die(m.strip_prefix(b"warning: ").unwrap_or(&m)));
            }
            if past(deadline) {
                return Err(ctx.die(cat!(
                    "the shell (",
                    crate::term::plain_cap(&cmd, 120),
                    ") drew no layer in ",
                    t.to_string(),
                    "s; see ",
                    ctx.d,
                    "/home/shell.log"
                )));
            }
            poll();
        }
        profile_layer(ctx, r, deadline)?;
        r.bar_at = mono_ms();
        shell_configs_note(ctx);
        return Ok(());
    }
    let bar_kind = box_home_read(&ctx.d, ".config/omarchy/shell.json", crate::boxes::READ_CAP)
        .map(|t| {
            Args::new(&["-r", BAR_JQ])
                .run(Some(&t), jq::Err::Null)
                .text()
        })
        .unwrap_or_default();
    loop {
        let bar = layer_at(&layers(ctx, ErrTo::Null).out, "omarchy-bar", jq::Err::Null).text();
        if bar.is_empty() && bar_kind == b"replacement" && replacement_ready(ctx) {
            break;
        }
        if !bar.is_empty()
            && (bar_kind != b"tray"
                || box_sys_rc(
                    ctx,
                    &[
                        b"/usr/bin/busctl",
                        b"--user",
                        b"status",
                        b"org.kde.StatusNotifierWatcher",
                    ],
                )
                .is_some_and(|(rc, _)| rc == 0))
        {
            break;
        }
        starting_ok(ctx, r)?;
        // A shell that crashed (or quit) on its way up: said now, with its report, not after
        // READY_TIMEOUT.
        if let Some(how) = shell_crash(ctx, r, shell_pid(ctx).as_deref()) {
            let m = shell_crash_text(ctx, "while", &how);
            return Err(ctx.die(m.strip_prefix(b"warning: ").unwrap_or(&m)));
        }
        if past(deadline) {
            return Err(ctx.die(cat!(
                "shell not ready after ",
                t.to_string(),
                "s; see ",
                ctx.d,
                "/home/shell.log"
            )));
        }
        poll();
    }
    r.bar_at = mono_ms();
    // Omarchy 4.5's boot-intro cover (#291, finding 415): black over every screen, the bar too, until
    // the shell has its wallpaper. share/shell.sh marks the box's start so the shell never maps it;
    // one up all the same is waited out, 12 s at most (the shell lifts it by 10 s), then said.
    let cd = after(12);
    loop {
        let l = layers(ctx, ErrTo::Null);
        if !Args::new(&["-er", INTRO_COVER_JQ])
            .run(Some(&l.out), jq::Err::Inherit)
            .ok()
        {
            break;
        }
        starting_ok(ctx, r)?;
        if past(cd) || past(deadline) {
            say(cat!(
                "the shell's start-up cover (black, omarchy-background) is still up; see ",
                ctx.d,
                "/home/shell.log"
            ));
            break;
        }
        poll();
    }
    // The notification server (finding 42), which registers up to ~3 s after the bar: a
    // `notify-send` right after `up` failed with ServiceUnknown (finding 62). A warning, not a
    // failed box. (NameHasOwner: `busctl status` exits 0 for a name nobody owns yet.)
    let nd = after(5);
    loop {
        let o = box_sys_rc(
            ctx,
            &[
                b"/usr/bin/busctl",
                b"--user",
                b"call",
                b"org.freedesktop.DBus",
                b"/org/freedesktop/DBus",
                b"org.freedesktop.DBus",
                b"NameHasOwner",
                b"s",
                b"org.freedesktop.Notifications",
            ],
        )
        .map(|(_, o)| o)
        .unwrap_or_default();
        if strip_nl(&o[..o.len().min(64)]) == b"b true" {
            break;
        }
        starting_ok(ctx, r)?;
        if past(nd) {
            say(cat!(
                "no notification server on the box's bus yet; see ",
                ctx.d,
                "/home/shell.log"
            ));
            break;
        }
        poll();
    }
    // The bar's pixels holding still (3 identical captures), so the first shot shows a finished bar.
    // Not for interactive boxes: they are for the user's eyes, and a hidden one draws only at the
    // host's render_unfocused_fps.
    if BoxMeta::load(&ctx.d).interactive() {
        return Ok(());
    }
    // (bash's `local geom; geom=$(on_box ... | layer_at ...)` under set -e and pipefail: a failure
    // of either ends up with its status)
    let l = layers(ctx, ErrTo::Inherit).or_exit()?;
    let g = layer_at(&l.out, "omarchy-bar", jq::Err::Inherit);
    let rc = if g.rc != 0 { g.rc } else { l.rc };
    if rc != 0 {
        return Err(Exit(u8::try_from(rc).unwrap_or(1)));
    }
    // A replacement has no stock rectangle to capture. If Omarchy fell back to its own
    // bar, keep the usual pixel check.
    let geom = g.text();
    if geom.is_empty() && bar_kind == b"replacement" {
        return Ok(());
    }
    bar_settle(ctx, r, &geom, deadline)
}

/// The slot's shell drew a layer; when its profile names the layer that shows it is up (`layer`,
/// #559), that one too, 3 s more at most: a shell that draws its wallpaper before its bar is up once
/// its bar is. Not drawn by then, the box is up all the same, and up says the namespaces it did draw:
/// a bar its config renames (a Waybar bar's `"name"` is its namespace) is the one `wait layer`,
/// `tree --layer` and `shot --layer` take.
fn profile_layer(ctx: &Ctx, r: &Ready, deadline: Instant) -> Res<()> {
    let Some(p) = crate::deskshell::slot_profile(ctx) else {
        return Ok(());
    };
    if p.layer.is_empty() {
        return Ok(());
    }
    let grace = after(3);
    let mut drawn: Vec<Vec<u8>>;
    loop {
        let l = layers(ctx, ErrTo::Null);
        let pids = pids_json(crate::shellnote::shell_pids_with(&RealBox, ctx));
        drawn = Args::new(&["-r", "--argjson", "pids"])
            .arg(&pids)
            .arg(SHELL_LAYERS_JQ)
            .run(Some(&l.out), jq::Err::Null)
            .text()
            .split(|&c| c == b'\n')
            .filter(|n| !n.is_empty())
            .map(<[u8]>::to_vec)
            .collect();
        if drawn.iter().any(|n| p.layer.contains(n)) {
            return Ok(());
        }
        if past(grace) || past(deadline) {
            break;
        }
        starting_ok(ctx, r)?;
        poll();
    }
    let shown: Vec<Vec<u8>> = drawn
        .iter()
        .map(|n| crate::term::plain_cap(n, 64))
        .collect();
    say(cat!(
        "box '",
        ctx.name,
        "': its shell's layers are ",
        shown.join(&b", "[..]),
        ", not ",
        p.layer.join(&b", "[..]),
        " (the ",
        p.name,
        " profile's): a bar its config renames? Those are the names wait layer and tree --layer take"
    ));
    Ok(())
}

/// `${S#* }`: what follows S's first space (S itself when it has none).
fn after_space(s: &[u8]) -> &[u8] {
    match s.iter().position(|&c| c == b' ') {
        Some(i) => &s[i + 1..],
        None => s,
    }
}

/// bar_settle GEOM DEADLINE: until the bar's pixels at GEOM hold still (3 identical captures), or
/// DEADLINE. A box gone meanwhile is said at once (#157, finding 216). A missed frame starts the
/// count again. (The frames themselves are compared, where bash compared their md5sums.)
pub fn bar_settle(ctx: &Ctx, r: &Ready, geom: &[u8], deadline: Instant) -> Res<()> {
    bar_settle_with(&RealBox, ctx, r, geom, deadline)
}

fn bar_settle_with<S: BoxSys + ?Sized>(
    sys: &S,
    ctx: &Ctx,
    r: &Ready,
    geom: &[u8],
    deadline: Instant,
) -> Res<()> {
    let (mut last, mut same): (Option<Vec<u8>>, u32) = (None, 0);
    while same < 3 && !past(deadline) {
        starting_ok_with(sys, ctx, r)?;
        let g = sys.on_box(ctx, &w(&[b"timeout", b"2", b"grim", b"-g", geom, b"-"]));
        if g.rc != 0 {
            same = 0;
            last = None;
            poll();
            continue;
        }
        if last.as_ref() == Some(&g.out) {
            same += 1;
        } else {
            same = 0;
            last = Some(g.out);
        }
        poll();
    }
    Ok(())
}

/// shell_crash [PID]: the shell crashed or quit as it starts (#126, finding 183): "crashed REPORT",
/// "crashed -" or "exited"; None while it has not. A duplicate of a shell another start brought up
/// meanwhile (finding 248) is adopted, said, and is no failed start.
pub fn shell_crash(ctx: &Ctx, r: &Ready, pid: Option<&[u8]>) -> Option<Vec<u8>> {
    shell_crash_with(&RealBox, ctx, r, pid)
}

fn shell_crash_with<S: BoxSys + ?Sized>(
    sys: &S,
    ctx: &Ctx,
    r: &Ready,
    pid: Option<&[u8]>,
) -> Option<Vec<u8>> {
    if let Some(c) = shell_crash_report(ctx, &r.shell_before) {
        return Some(c);
    }
    // (A plain box's shell, #438: gone once nothing of its slot is left either, CMD a launcher that
    // started it and left.)
    let gone = || {
        pid.is_some_and(|p| !p.is_empty() && !shell_running_with(sys, ctx, p))
            && crate::shellnote::shell_slot(ctx)
                .is_none_or(|s| crate::shellnote::shell_slot_pids_with(sys, ctx, &s).is_empty())
    };
    if !shell_crash_logged(ctx) && !gone() {
        return None;
    }
    if !shell_crash_logged(ctx)
        && let Some(p) = shell_adopt_with(sys, ctx)
    {
        say(cat!(
            "box '",
            ctx.name,
            "': another start of the shell came first; that one (pid ",
            p,
            ") is up, started after the old one was stopped: the box's shell now"
        ));
        return None;
    }
    // The crash handler, another process, writes the report just after the shell's pid goes and its
    // log line. A second for it.
    for _ in 0..10 {
        poll();
        if let Some(c) = shell_crash_report(ctx, &r.shell_before) {
            return Some(c);
        }
    }
    Some(if shell_crash_logged(ctx) {
        b"crashed -".to_vec()
    } else {
        b"exited".to_vec()
    })
}

/// shell_crash_report BEFORE: a new report folder since BEFORE (SHELL_BEFORE), the last one in byte
/// order (bash's sort and comm: the locale's collation, finding 446), as "crashed REPORT" ("crashed
/// -" for a name not plain). Not one of a process older than this start (its pid at most
/// omabox-shell.mark, finding 255); a box whose shell.sh writes no mark counts every report.
pub fn shell_crash_report(ctx: &Ctx, before: &[u8]) -> Option<Vec<u8>> {
    let mark = run_read(&ctx.d, "omabox-shell.mark")
        .map(|m| strip_nl(&m))
        .filter(|m| shell::is_num(m))
        .and_then(|m| shell::dec(&m))
        .unwrap_or(0);
    let mut kept = None;
    for rep in new_lines(before, &shell_crash_dirs(ctx)) {
        if mark > 0
            && plain(&rep)
            && let Some(t) = box_home_read(
                &ctx.d,
                &String::from_utf8_lossy(&cat!(".cache/quickshell/crashes/", rep, "/report.txt")),
                crate::boxes::READ_CAP,
            )
        {
            let c = crashed_pid(&t).unwrap_or_default();
            if !c.is_empty() && shell::dec(&c).is_some_and(|c| c <= mark) {
                continue;
            }
        }
        kept = Some(rep);
    }
    let new = kept?;
    Some(if plain(&new) {
        cat!(
            "crashed ",
            ctx.d,
            "/home/.cache/quickshell/crashes/",
            new,
            "/report.txt"
        )
    } else {
        b"crashed -".to_vec()
    })
}

/// `^[A-Za-z0-9_.-]+$`, ASCII (finding 445).
fn plain(v: &[u8]) -> bool {
    !v.is_empty()
        && v.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'))
}

/// `comm -13 <(sort <<<"$OLD") <(sort <<<"$NOW")`: NOW's lines that OLD has not (once for each one
/// more than OLD has), in byte order.
fn new_lines(old: &[u8], now: &[u8]) -> Vec<Vec<u8>> {
    let lines = |v: &[u8]| -> Vec<Vec<u8>> {
        let mut l: Vec<Vec<u8>> = strip_nl(v)
            .split(|&c| c == b'\n')
            .map(<[u8]>::to_vec)
            .filter(|l| !l.is_empty())
            .collect();
        l.sort();
        l
    };
    let (mut o, n) = (lines(old), lines(now));
    let mut out = Vec::new();
    for x in n {
        if let Some(i) = o.iter().position(|y| *y == x) {
            o.remove(i);
        } else {
            out.push(x);
        }
    }
    out
}

/// A report's first `Crashed process ID: N` line's N (all digits, maybe none).
fn crashed_pid(t: &[u8]) -> Option<Vec<u8>> {
    t.split(|&c| c == b'\n').find_map(|l| {
        let n = l.strip_prefix(b"Crashed process ID: ")?;
        n.iter().all(u8::is_ascii_digit).then(|| n.to_vec())
    })
}

/// shell_crash_logged: shell.log says "Quickshell has crashed".
pub fn shell_crash_logged(ctx: &Ctx) -> bool {
    box_home_file(&ctx.d, "shell.log")
        .map(|f| crate::boxes::tail_file(f, crate::boxes::READ_CAP))
        .is_some_and(|t| crate::exit::contains(&t, b"Quickshell has crashed"))
}

/// shell_configs_note (#247): a plain box's shell, once it has drawn: the Quickshell configs it runs
/// (SHELL_CONFIGS_JQ's instances), kept in the box's runtime dir, so a crash report of one is the
/// shell's (shellnote's crash_reports; crash-dialog.sh closes its dialog). A shell that is no
/// Quickshell (or no `qs list` to ask) keeps none: its crash is seen by its pid going.
fn shell_configs_note(ctx: &Ctx) {
    let mark = run_read(&ctx.d, "omabox-shell.mark")
        .map(|m| strip_nl(&m))
        .filter(|m| shell::is_num(m))
        .unwrap_or_else(|| b"0".to_vec());
    let pid = shell_pid(ctx).unwrap_or_else(|| b"0".to_vec());
    let pids = pids_json(crate::shellnote::shell_pids_with(&RealBox, ctx));
    let qs = crate::shellnote::box_qs(ctx);
    let l = RealBox.on_box(ctx, &w(&[&qs, b"list", b"--all", b"-j"]));
    let dirs = if l.rc == 0 {
        let j = Args::new(&["-r", "--argjson", "mark"])
            .arg(&mark)
            .kv("--argjson", "shell", &pid)
            .kv("--argjson", "pids", &pids)
            .arg(SHELL_CONFIGS_JQ)
            .run(Some(&l.out), jq::Err::Null);
        if j.ok() { j.out } else { Vec::new() }
    } else {
        Vec::new()
    };
    let _ = RealBox.on_box(
        ctx,
        &w(&[b"sh", b"-c", CONFIGS_SH.as_bytes(), b"sh", &dirs]),
    );
}

/// A plain box's shell's processes (shellnote's shell_pids) as jq's `$pids`: `[1,2]`, or `null`
/// with no slot.
fn pids_json(pids: Option<Vec<Vec<u8>>>) -> Vec<u8> {
    match pids {
        None => b"null".to_vec(),
        Some(v) => {
            let n: Vec<String> = v
                .iter()
                .filter_map(|p| shell::dec(p))
                .map(|n| n.to_string())
                .collect();
            format!("[{}]", n.join(",")).into_bytes()
        }
    }
}

/// shell_adopt (finding 248): this start's shell exited at once as a duplicate of one that something
/// else started after shell.sh stopped the old one, and that one is up: its pid goes where shell.sh
/// keeps the shell's, written in the box, and is returned. Not a plain box's shell (#247): its
/// command is its own, not Omarchy's config; nor a desk box's (#321), its config's.
fn shell_adopt_with<S: BoxSys + ?Sized>(sys: &S, ctx: &Ctx) -> Option<Vec<u8>> {
    if crate::boxes::slot_shell(&ctx.d) {
        return None;
    }
    let t = crate::boxes::tail_file(box_home_file(&ctx.d, "shell.log")?, crate::boxes::READ_CAP);
    if !crate::exit::contains(&t, b"An instance of this configuration is already running") {
        return None;
    }
    let tree = BoxMeta::load(&ctx.d).omarchy;
    let cfg = cat!(
        if tree.is_empty() {
            b"/usr/share/omarchy".as_slice()
        } else {
            &tree
        },
        "/shell"
    );
    let qs = crate::shellnote::box_qs(ctx);
    let l = sys.on_box(
        ctx,
        &w(&[&qs, b"list", b"-j", b"-p", &cfg, b"--any-display"]),
    );
    let p = if l.rc == 0 {
        let j = jq::jq(&["-r", ADOPT_JQ], Some(&l.out), jq::Err::Null);
        if j.ok() { j.text() } else { Vec::new() }
    } else {
        Vec::new()
    };
    if !shell::is_num(&p) || !shell_running_with(sys, ctx, &p) {
        return None;
    }
    let wr = sys.on_box_io(
        ctx,
        &w(&[b"sh", b"-c", ADOPT_SH.as_bytes(), b"sh", &p]),
        Out::Inherit,
        ErrTo::Inherit,
    );
    (wr.rc == 0).then_some(p)
}

/// shell_crash_text WHEN HOW: shell_crash's answer in words. A box on a Quickshell build (finding
/// 358) says which.
pub fn shell_crash_text(ctx: &Ctx, when: &str, how: &[u8]) -> Vec<u8> {
    crash_text(&ctx.name, &BoxMeta::load(&ctx.d).quickshell, when, how)
}

fn crash_text(name: &[u8], qs: &[u8], when: &str, how: &[u8]) -> Vec<u8> {
    let qs = if qs.is_empty() {
        Vec::new()
    } else {
        cat!(" on the Quickshell build ", qs)
    };
    let log = cat!("omabox log -b ", name, " shell");
    if how == b"crashed -" {
        cat!(
            "warning: the shell crashed",
            qs,
            " ",
            when,
            " starting (",
            log,
            ")"
        )
    } else if let Some(rep) = how.strip_prefix(b"crashed ") {
        cat!(
            "warning: the shell crashed",
            qs,
            " ",
            when,
            " starting (report: ",
            rep,
            "; ",
            log,
            ")"
        )
    } else {
        cat!(
            "warning: the shell exited",
            qs,
            " ",
            when,
            " starting (",
            log,
            ")"
        )
    }
}

/// shell_watch: once its bar is on screen, the shell watched until 2 s after the bar came
/// (R.bar_at), as a crash there went unsaid (#126). The warning, when it went.
pub fn shell_watch(ctx: &Ctx, r: &Ready) -> Option<Vec<u8>> {
    loop {
        if let Some(how) = shell_crash(ctx, r, shell_pid(ctx).as_deref()) {
            return Some(shell_crash_text(ctx, "after", &how));
        }
        if mono_ms() >= r.bar_at.saturating_add(2000) {
            return None;
        }
        poll();
    }
}

/// more_screens MAIN (#308): the box's other monitors as up's line has the main one, each after
/// " + "; empty when it has none.
pub fn more_screens(ctx: &Ctx, main: &[u8]) -> Vec<u8> {
    let Ok(m) = crate::hypr::hypr_json(ctx, &["monitors"]) else {
        return Vec::new();
    };
    Args::new(&["-r", "--arg", "main"])
        .arg(main)
        .arg(MORE_SCREENS_JQ)
        .run(Some(&m), jq::Err::Null)
        .text()
}

/// client_render_check (#204, finding 290): eglinfo in the box's session as an app gets it, its
/// verdict kept in box.json's client_render for `ls` and `gpu`, and said once when it is software.
/// No eglinfo or no renderer named: nothing kept, nothing said.
pub fn client_render_check(ctx: &mut Ctx) -> Res<()> {
    let argv = w(&[
        b"/usr/bin/timeout",
        b"-k",
        b"1",
        b"5",
        b"/usr/bin/eglinfo",
        b"-B",
        b"-p",
        b"wayland",
    ]);
    let out = box_exec_out(ctx, &argv, true, Some(65_536))
        .map(|(_, o)| o)
        .unwrap_or_default();
    client_render_from(ctx, &out, None)
}

/// client_render_check on eglinfo's output OUT (empty: none ran), OTHER as soft_note takes it: a
/// #[test] gives both, where the suite stubbed box_exec and other_gpu.
fn client_render_from(ctx: &Ctx, out: &[u8], other: Option<&[u8]>) -> Res<()> {
    let rec = egl_render(&shell::subst(out));
    if rec.is_empty() {
        return Ok(());
    }
    let bj = ctx.at("box.json");
    crate::boxes::edit_box_json(ctx, |bj| {
        let j = Args::new(&["--argjson", "r"])
            .arg(&rec)
            .arg(CLIENT_RENDER_JQ)
            .arg(shell::bytes(bj))
            .run_file(jq::Err::Inherit);
        j.ok().then_some(j.out)
    });
    let driver = Args::new(&["-r", RENDER_DRIVER_JQ])
        .arg(shell::bytes(&bj))
        .run_file(jq::Err::Inherit)
        .text();
    let note = soft_note(&rec, &driver, other);
    if !note.is_empty() {
        say(cat!("box '", ctx.name, "': ", note));
    }
    Ok(())
}

/// egl_render: eglinfo's output as client_render's record, or empty when it names no renderer.
pub fn egl_render(out: &[u8]) -> Vec<u8> {
    let r = jq::awk(&[EGL_AWK], Some(out), jq::Err::Null).text();
    if r.is_empty() {
        return Vec::new();
    }
    Args::new(&["-nc", "--arg", "r"])
        .arg(&r)
        .arg(EGL_JQ)
        .run(None, jq::Err::Null)
        .text()
}

/// soft_note RECORD DRIVER [OTHER]: what up says once when RECORD is software, empty else. DRIVER:
/// the box's GPU's ("" for an interactive box); OTHER as other_gpu gives it, looked up when None.
pub fn soft_note(rec: &[u8], driver: &[u8], other: Option<&[u8]>) -> Vec<u8> {
    let r = jq::jq(&["-r", SOFT_JQ], Some(rec), jq::Err::Null);
    let r = if r.ok() { r.text() } else { Vec::new() };
    if r.is_empty() {
        return Vec::new();
    }
    let why: &[u8] = if driver == b"nvidia" {
        b" (NVIDIA's EGL did not initialise in it, so Mesa fell back to software)"
    } else {
        b""
    };
    let cut = match r.windows(2).position(|x| x == b" (") {
        Some(i) => &r[..i],
        None => &r[..],
    };
    let mut m = cat!(
        "its apps render on ",
        cut,
        ", in software",
        why,
        ": CPU and frame cost measured in it are software rendering's, and omabox gpu counts none of their drawing; "
    );
    if driver.is_empty() {
        m.extend_from_slice(b"compare against a baseline measured in this same box");
        return m;
    }
    let other = match other {
        Some(o) => o.to_vec(),
        None => crate::shots::other_gpu(driver),
    };
    if other.is_empty() {
        m.extend_from_slice(
            b"this machine has no other GPU: compare against a baseline measured in this same box",
        );
    } else {
        let n = other.split(|&c| c == b' ').next().unwrap_or_default();
        m.extend(cat!(
            "for GPU rendering, a box on another GPU: OMABOX_RENDER_NODE=/dev/dri/",
            n,
            " omabox up --new (",
            n,
            " is ",
            after_space(&other),
            ")"
        ));
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::boxes::BoxPid;
    use crate::teardown::{kill_box_with, signal_ok};
    use std::sync::Mutex;

    // #406: "Hyprland not up" names aquamarine's race (and setup --aquamarine) only when the box's
    // aquamarine lacks #415's fix and its Hyprland shows it, a Wayland output at 0x0; its monitors are
    // asked only then. Otherwise the message is as before: labwc's reason, or nothing.
    #[test]
    fn not_up_names_the_aquamarine_race() {
        let stuck =
            br#"[{"id": 0, "name": "WAYLAND-1", "width": 0, "height": 0, "availableModes": []}]"#;
        let sized = br#"[{"id": 0, "name": "WAYLAND-1", "width": 1920, "height": 1080}]"#;
        let headless = br#"[{"id": 0, "name": "HEADLESS-2", "width": 0, "height": 0}]"#;
        let lacks = b"aquamarine's fix (#415), which the system's aquamarine 0.15.1 lacks: omabox setup --aquamarine";
        let why = |render: &str, aq: &[u8], mons: Option<&[u8]>| {
            let asked = std::cell::Cell::new(false);
            let w = not_up_why(render.as_bytes().to_vec(), aq, || {
                asked.set(true);
                mons.map(<[u8]>::to_vec)
            });
            (String::from_utf8(w).unwrap(), asked.get())
        };
        assert_eq!(
            why("", lacks, Some(stuck)),
            (
                ": its output WAYLAND-1 never got a size, as can happen without aquamarine's fix (#415), which the system's aquamarine 0.15.1 lacks: omabox setup --aquamarine".to_string(),
                true
            ),
            "unfixed, an output at 0x0: the race, named, with what to run"
        );
        assert_eq!(
            why("", lacks, Some(sized)),
            (String::new(), true),
            "...an output with its size: as before"
        );
        assert_eq!(
            why("", lacks, Some(headless)),
            (String::new(), true),
            "...a headless output at 0x0 is no window: as before"
        );
        assert_eq!(
            why("", lacks, None),
            (String::new(), true),
            "...no answer from its Hyprland: as before"
        );
        assert_eq!(
            why("", b"", Some(stuck)),
            (String::new(), false),
            "the fix: as before, its monitors not asked"
        );
        assert_eq!(
            why("labwc: no GPU", lacks, Some(stuck)),
            (" (labwc: no GPU)".to_string(), false),
            "labwc's reason first, as before"
        );
        assert_eq!(unsized_output(b"not json"), None, "garbage: none");
    }

    // #247, #438: a plain box's shell is up once a layer of one of its processes is drawn (not a
    // hidden 1x1 one, nor an empty one; with no slot known, anyone's), and its Quickshell configs are
    // its processes' (with no slot: its own pid's and those started after its mark).
    #[test]
    fn plain_shell_layer_and_configs() {
        let drawn = |l: &str, pids: &str| {
            String::from_utf8(
                Args::new(&["-r", "--argjson", "pids", pids, SHELL_LAYER_JQ])
                    .run(Some(l.as_bytes()), jq::Err::Inherit)
                    .text(),
            )
            .unwrap()
        };
        assert_eq!(
            drawn(r#"{"HEADLESS-2":{"levels":{"0":[],"3":[]}}}"#, "null"),
            "",
            "no layer"
        );
        assert_eq!(
            drawn(
                r#"{"HEADLESS-2":{"levels":{"3":[{"namespace":"menu","x":0,"y":0,"w":1,"h":1,"pid":40},{"namespace":"osd","w":0,"h":0,"pid":40}]}}}"#,
                "[40]"
            ),
            "",
            "...a hidden 1x1 one and an empty one are none"
        );
        let bar = r#"{"HEADLESS-2":{"levels":{"2":[{"namespace":"dms:bar","x":0,"y":0,"w":1920,"h":64,"pid":107}]}}}"#;
        assert_eq!(
            drawn(bar, "[79,107]"),
            "dms:bar",
            "...a drawn one of the shell's is"
        );
        assert_eq!(
            drawn(bar, "[79]"),
            "",
            "...one of another process is not the shell's (#438)"
        );
        assert_eq!(drawn(bar, "[]"), "", "...nor with none of the shell's left");
        assert_eq!(drawn(bar, "null"), "dms:bar", "...no slot known: anyone's");
        assert_eq!(pids_json(None), b"null");
        assert_eq!(
            pids_json(Some(vec![b"79".to_vec(), b"0107".to_vec(), b"x".to_vec()])),
            b"[79,107]",
            "pids_json: numbers, as JSON has them"
        );
        let cfgs = |l: &str, mark: &str, shell: &str, pids: &str| {
            String::from_utf8(
                Args::new(&["-r", "--argjson", "mark", mark, "--argjson", "shell", shell])
                    .kv("--argjson", "pids", pids)
                    .arg(SHELL_CONFIGS_JQ)
                    .run(Some(l.as_bytes()), jq::Err::Inherit)
                    .out,
            )
            .unwrap()
        };
        let list = r#"[{"config_path":"/a/bar/shell.qml","pid":79},{"config_path":"/old/x.qml","pid":50},
            {"config_path":"/run/user/1000/dms/84f/shell.qml","pid":107},{"pid":120}]"#;
        assert_eq!(
            cfgs(list, "86", "79", "null"),
            "/a/bar\n/run/user/1000/dms/84f\n",
            "no slot: the shell's own pid (below its mark) and what came after the mark; not an older one"
        );
        assert_eq!(cfgs("[]", "86", "79", "null"), "", "...none running: none");
        assert_eq!(
            cfgs(list, "86", "79", "[107,120]"),
            "/run/user/1000/dms/84f\n",
            "a slot (#438): its processes' only (CMD a launcher gone, a qs of the user's after the mark not)"
        );
    }

    // wait layer (finding 146; t_unit_wait's): a hidden menu mapped at 1x1 is not the menu.
    #[test]
    fn layer_at_as_bash() {
        let lj = r#"{"HEADLESS-1":{"levels":{"2":[{"namespace":"omarchy-bar","x":0,"y":0,"w":1920,"h":34}],
    "3":[{"namespace":"omarchy-menu","x":0,"y":0,"w":1,"h":1},{"namespace":"omarchy-osd","x":0,"y":0,"w":0,"h":0}]}}}"#;
        let at = |l: &str, ns: &str| {
            String::from_utf8(layer_at(l.as_bytes(), ns, jq::Err::Inherit).text()).unwrap()
        };
        assert_eq!(
            at(lj, "omarchy-bar"),
            "0,0 1920x34",
            "wait layer: a drawn layer is there"
        );
        assert_eq!(at(lj, "omarchy-menu"), "", "...a hidden 1x1 one is not");
        assert_eq!(at(lj, "omarchy-osd"), "", "...nor an empty one");
        let both = lj.replace(
            r#""w":1,"h":1}"#,
            r#""w":1,"h":1},{"namespace":"omarchy-menu","x":660,"y":300,"w":600,"h":480}"#,
        );
        assert_eq!(
            at(&both, "omarchy-menu"),
            "660,300 600x480",
            "...the drawn one when both are mapped"
        );
    }

    /// bash's stubs for up's waits: box_alive's answer, on_box failing (no frame), kill_box's
    /// answer, rm_box saying it ran; box_pid and box_pasta given (kill_box's own test).
    #[derive(Default)]
    struct Fake {
        alive: bool,
        killed: bool,
        pids: Option<(Vec<u8>, Vec<u8>)>,
        log: Mutex<Vec<String>>,
    }

    impl BoxSys for Fake {
        fn box_alive(&self, _: &Ctx) -> Res<bool> {
            Ok(self.alive)
        }
        fn on_box(&self, _: &Ctx, _: &[Vec<u8>]) -> crate::exec::Ran {
            crate::exec::Ran {
                rc: 1,
                out: Vec::new(),
                refused: false,
                gone_said: false,
            }
        }
        fn kill_box(&self, ctx: &Ctx) -> bool {
            if self.pids.is_some() {
                return kill_box_with(self, ctx);
            }
            self.killed
        }
        fn rm_box(&self, _: &Ctx) {
            self.log.lock().unwrap().push("removed".into());
        }
        fn box_pid(&self, d: &[u8]) -> BoxPid {
            match &self.pids {
                Some((one, _)) => BoxPid::Pid(one.clone()),
                None => crate::boxes::box_pid(d),
            }
        }
        fn box_pasta(&self, d: &[u8]) -> Option<Vec<u8>> {
            match &self.pids {
                Some((_, pasta)) => Some(pasta.clone()),
                None => crate::boxes::box_pasta(d),
            }
        }
    }

    fn uctx(tag: &str) -> Ctx {
        let b = std::env::temp_dir().join(format!("omabox-ready-{tag}-{}", std::process::id()));
        let b = shell::bytes(&b).to_vec();
        let mut c = Ctx::new(b"up", b.clone());
        c.parsed();
        c.name = b"u".to_vec();
        c.d = cat!(b, "/uo");
        c
    }

    fn ready(owner: Option<Owner>) -> Ready<'static> {
        Ready {
            owner,
            covers: false,
            shell_before: Vec::new(),
            bar_at: 0,
            before_end: &|| {},
            aq_unfixed: Vec::new(),
        }
    }

    /// t_unit_up_owner_gone (#222): an up whose `omabox run` is gone stops at once, says so and
    /// removes the box; one whose PID 1 will not go leaves it, dead, to the reaper; one whose run is
    /// still there goes on.
    #[test]
    fn up_stops_when_its_run_is_gone() {
        let me = std::process::id().to_string().into_bytes();
        let gone = || {
            Some(Owner {
                pid: me.clone(),
                start: b"not-its-start".to_vec(),
            })
        };
        let line = format!(
            "omabox: box 'u': its omabox run ({}) is gone: not starting it",
            std::process::id()
        );
        let ctx = uctx("og");
        let f = Fake {
            alive: true,
            killed: true,
            ..Fake::default()
        };
        let t0 = Instant::now();
        let (r, said) = crate::exit::heard(|| {
            bar_settle_with(
                &f,
                &ctx,
                &ready(gone()),
                b"0,0 10x10",
                Instant::now() + Duration::from_secs(15),
            )
        });
        assert_eq!(r, Err(Exit(1)), "an up whose run is gone stops: exit 1");
        assert_eq!(said, format!("{line}\n"), "...said");
        assert_eq!(*f.log.lock().unwrap(), ["removed"], "...the box removed");
        assert!(
            t0.elapsed() <= Duration::from_secs(3),
            "...at once, not at the deadline"
        );
        let f = Fake {
            alive: true,
            killed: false,
            ..Fake::default()
        };
        let (r, said) = crate::exit::heard(|| wait_hyprland_with(&f, &ctx, &ready(gone())));
        assert_eq!(
            (r, said),
            (
                Err(Exit(1)),
                format!("{line} (left, dead, to its reaper)\n")
            ),
            "...a PID 1 that will not go: the dead box left to the reaper"
        );
        assert!(f.log.lock().unwrap().is_empty());
        let mine = Owner {
            pid: me.clone(),
            start: crate::procfs::proc_start(&me).unwrap(),
        };
        let f = Fake {
            alive: true,
            ..Fake::default()
        };
        let r = bar_settle_with(
            &f,
            &ctx,
            &ready(Some(mine)),
            b"0,0 10x10",
            Instant::now() + Duration::from_secs(1),
        );
        assert_eq!(r, Ok(()), "...its run still there: up goes on");
    }

    /// t_unit_up_dies_late (#157, finding 216): bar_settle on a box that died says so at once.
    #[test]
    fn bar_settle_on_a_dead_box() {
        let ctx = uctx("dl");
        let t0 = Instant::now();
        let (r, said) = crate::exit::heard(|| {
            bar_settle_with(
                &Fake::default(),
                &ctx,
                &ready(None),
                b"0,0 10x10",
                Instant::now() + Duration::from_secs(15),
            )
        });
        assert_eq!(r, Err(Exit(1)), "bar_settle on a dead box: exit 1");
        assert!(
            said.contains("box 'u' died while starting"),
            "...said: died while starting: {said}"
        );
        assert!(
            t0.elapsed() <= Duration::from_secs(3),
            "...at once, not at the deadline"
        );
    }

    /// labwc's log on a render node that renders in software only (#396: a VM's virtio-gpu without
    /// virgl; these lines from a box whose Mesa GBM was forced to software): wlroots refuses the
    /// software EGL device, labwc goes on with pixman, and the box's Hyprland aborts.
    const LABWC_SOFT: &[u8] = b"00:00:00.167 [ERROR] [render/egl.c:334] Software rendering detected, please use the WLR_RENDERER_ALLOW_SOFTWARE environment variable to proceed\n00:00:00.167 [ERROR] [render/egl.c:611] Failed to initialize EGL context\n00:00:00.167 [ERROR] [render/gles2/renderer.c:499] Could not initialize EGL\nWelcome to Hyprland!\nterminate called after throwing an instance of 'std::runtime_error'\n  what():  CBackend::create() failed!\n00:00:00.237 [ERROR] [../labwc/src/server.c:207] spawned child 60 terminated with signal 6 (Aborted)\n";
    /// ...and as an EGL that does not initialise on the node does (Mesa's EGL alone on an NVIDIA
    /// GPU, whose GBM is NVIDIA's).
    const LABWC_NO_EGL: &[u8] = b"00:00:00.150 [ERROR] [EGL] command: eglInitialize, error: EGL_NOT_INITIALIZED (0x3001), message: \"DRI2: gbm device using incorrect/incompatible backend\"\n00:00:00.150 [ERROR] [EGL] command: eglInitialize, error: EGL_NOT_INITIALIZED (0x3001), message: \"eglInitialize\"\n00:00:00.150 [ERROR] [render/egl.c:269] Failed to initialize EGL\n00:00:00.150 [ERROR] [render/gles2/renderer.c:499] Could not initialize EGL\n00:00:00.189 [ERROR] [render/vulkan/renderer.c:2608] Could not match drm and vulkan device\n  what():  CBackend::create() failed!\n";

    /// t_unit_up_software (#396, finding 568): a box that died because its labwc could not render
    /// says so, with the node, not only "died while starting".
    #[test]
    fn died_starting_says_a_software_render_node() {
        let ctx = uctx("sw");
        let home = cat!(ctx.d, "/home");
        std::fs::create_dir_all(shell::path(&home)).unwrap();
        std::fs::write(shell::path(&cat!(home, "/labwc.log")), LABWC_SOFT).unwrap();
        std::fs::write(
            ctx.at("box.json"),
            r#"{"render":{"node":"/dev/dri/renderD128","driver":"virtio_gpu"}}"#,
        )
        .unwrap();
        let (e, said) = crate::exit::heard(|| died_starting(&ctx, false));
        assert_eq!(e, Exit(1));
        let want = "omabox: box 'u' died while starting (a box needs GPU rendering: /dev/dri/renderD128 renders in software only (no 3D acceleration); in a VM, virtio-gpu with virgl (QEMU's virtio-vga-gl, libvirt's accel3d with an OpenGL display)";
        assert!(said.starts_with(want), "the reason and the node: {said}");
        assert!(
            said.ends_with(&format!(
                "); logs: {d}/home/*.log {d}/box.log\n",
                d = String::from_utf8_lossy(&ctx.d)
            )),
            "...and the logs, as before: {said}"
        );
        // No labwc.log (an interactive box) or none of the two lines: said as before.
        std::fs::write(shell::path(&cat!(home, "/labwc.log")), b"hl\n").unwrap();
        let (_, said) = crate::exit::heard(|| died_starting(&ctx, false));
        assert!(
            said.starts_with("omabox: box 'u' died while starting; logs: "),
            "{said}"
        );
        // ...and then, with no cause to name, the way on, in the same line (#698).
        let v = String::from_utf8(crate::cmd::version::version_text()).unwrap();
        assert!(
            said.ends_with(&format!(
                "/box.log; omabox doctor --smoke checks this machine and starts a test box; this is omabox {v}, newer releases: https://github.com/diogochaves/omabox/releases\n"
            )) && said.lines().count() == 1,
            "...no cause: --smoke, the version and the releases: {said}"
        );
        let _ = std::fs::remove_dir_all(shell::path(&ctx.d));
    }

    /// t_unit_up_software: render_why's words for each log, node and other GPU.
    #[test]
    fn render_why_cases() {
        let s = |v: Vec<u8>| String::from_utf8(v).unwrap();
        assert_eq!(
            s(render_why_from(
                LABWC_SOFT,
                b"/dev/dri/renderD128",
                b"virtio_gpu",
                b""
            )),
            format!(
                "a box needs GPU rendering: /dev/dri/renderD128 renders in software only (no 3D acceleration); {}",
                String::from_utf8_lossy(VIRGL_HINT)
            ),
            "virtio-gpu without virgl, no other GPU"
        );
        assert_eq!(
            s(render_why_from(
                LABWC_SOFT,
                b"/dev/dri/renderD128",
                b"virtio_gpu",
                b"renderD129 nvidia"
            )),
            format!(
                "a box needs GPU rendering: /dev/dri/renderD128 renders in software only (no 3D acceleration); {}; a box on another GPU: OMABOX_RENDER_NODE=/dev/dri/renderD129 omabox up --new (renderD129 is nvidia)",
                String::from_utf8_lossy(VIRGL_HINT)
            ),
            "...beside a real GPU: that one named"
        );
        assert_eq!(
            s(render_why_from(
                LABWC_NO_EGL,
                b"/dev/dri/renderD128",
                b"amdgpu",
                b""
            )),
            "a box needs GPU rendering: labwc found no EGL on /dev/dri/renderD128 (EGL: DRI2: gbm device using incorrect/incompatible backend)",
            "no EGL on the node: EGL's first reason, no VM hint on a real GPU"
        );
        assert_eq!(
            s(render_why_from(
                b"00:00:00.141 [ERROR] [render/egl.c:208] EGL_EXT_platform_base not supported\n00:00:00.141 [ERROR] [render/gles2/renderer.c:499] Could not initialize EGL\n",
                b"",
                b"",
                b""
            )),
            "a box needs GPU rendering: labwc found no EGL on its render node",
            "...no EGL at all (t_up_software's): no EGL message; no node in box.json"
        );
        assert_eq!(
            s(render_why_from(
                b"[ERROR] [types/wlr_linux_dmabuf_v1.c:1130] Failed to get backend DRM FD\n",
                b"/dev/dri/renderD128",
                b"amdgpu",
                b""
            )),
            "",
            "a box that renders: nothing"
        );
    }

    /// t_unit_kill_box: kill_box runs every step, PID 1 and pasta killed, then waited for.
    /// (#[ignore]: it starts and kills processes; test/run.sh's unit tier runs it.)
    #[test]
    #[ignore = "starts processes: run by test/run.sh (cargo test -- --ignored)"]
    fn kill_box_ends_pid1_and_pasta() {
        // (children of a shell that exits: init reaps them, as it reaps a box's)
        let o = std::process::Command::new("sh")
            .args([
                "-c",
                "sleep 300 >/dev/null 2>&1 & a=$!; sleep 300 >/dev/null 2>&1 & echo \"$a $!\"",
            ])
            .output()
            .unwrap();
        let o = String::from_utf8(o.stdout).unwrap();
        let (one, pasta) = o.trim().split_once(' ').unwrap();
        let f = Fake {
            pids: Some((one.as_bytes().to_vec(), pasta.as_bytes().to_vec())),
            ..Fake::default()
        };
        let ctx = uctx("kb");
        let alive = |p: &str| signal_ok(p.as_bytes(), 0);
        assert!(alive(one) && alive(pasta));
        assert!(f.kill_box(&ctx), "kill_box runs to its end");
        assert!(!alive(one), "...PID 1 gone");
        let end = Instant::now() + Duration::from_secs(5);
        while alive(pasta) && Instant::now() < end {
            crate::sig::sleep(Duration::from_millis(50));
        }
        assert!(!alive(pasta), "...pasta gone");
    }

    /// t_unit_omarchy45's intro_cover cases: an Overlay omarchy-background layer's geometry; the
    /// wallpaper alone (Background level) is no cover. jq is the recipe's dependency.
    #[test]
    fn intro_cover_as_bash() {
        let cover = |layers: &str| {
            let r = crate::jq::jq(
                &["-er", INTRO_COVER_JQ],
                Some(layers.as_bytes()),
                crate::jq::Err::Null,
            );
            (r.rc, String::from_utf8(r.text()).unwrap())
        };
        assert_eq!(
            cover(
                r#"{"M":{"levels":{"0":[{"namespace":"omarchy-background","x":0,"y":0,"w":800,"h":600}],"3":[{"namespace":"omarchy-background","x":0,"y":0,"w":800,"h":600}]}}}"#
            ),
            (0, "0,0 800x600".to_string())
        );
        assert_ne!(
            cover(r#"{"M":{"levels":{"0":[{"namespace":"omarchy-background","x":0,"y":0,"w":800,"h":600}],"3":[{"namespace":"omarchy-notifications"}]}}}"#).0,
            0
        );
    }

    #[test]
    fn crash_words() {
        assert_eq!(
            crash_text(b"b", b"", "while", b"crashed -"),
            b"warning: the shell crashed while starting (omabox log -b b shell)"
        );
        assert_eq!(
            crash_text(b"b", b"/q/qs", "after", b"crashed /d/report.txt"),
            b"warning: the shell crashed on the Quickshell build /q/qs after starting (report: /d/report.txt; omabox log -b b shell)"
        );
        assert_eq!(
            crash_text(b"b", b"", "while", b"exited"),
            b"warning: the shell exited while starting (omabox log -b b shell)"
        );
        // (t_unit_shell_crash's three)
        assert_eq!(
            crash_text(b"u", b"", "after", b"crashed /r/report.txt"),
            b"warning: the shell crashed after starting (report: /r/report.txt; omabox log -b u shell)"
        );
        assert_eq!(
            crash_text(b"u", b"", "while", b"crashed -"),
            b"warning: the shell crashed while starting (omabox log -b u shell)"
        );
        assert_eq!(
            crash_text(b"u", b"", "after", b"exited"),
            b"warning: the shell exited after starting (omabox log -b u shell)"
        );
    }

    /// t_unit_shell_crash's stand-in box: what /proc/PID/stat says in it (STAT, "" for no such
    /// process); with LIST, `quickshell list` answers it, pid 77 is up, and the adopt's write puts
    /// its pid where shell.sh keeps it (finding 248).
    struct ShellBox {
        stat: &'static str,
        list: Option<&'static str>,
    }

    impl BoxSys for ShellBox {
        fn on_box_io(
            &self,
            ctx: &Ctx,
            args: &[Vec<u8>],
            _: crate::exec::Out,
            _: crate::exec::ErrTo,
        ) -> crate::exec::Ran {
            let ran = |rc: i32, out: &[u8]| crate::exec::Ran {
                rc,
                out: out.to_vec(),
                refused: false,
                gone_said: false,
            };
            let a = |i: usize| args.get(i).map_or(&b""[..], |v| v.as_slice());
            let Some(list) = self.list else {
                return if self.stat.is_empty() {
                    ran(1, b"")
                } else {
                    ran(0, &cat!(self.stat, "\n"))
                };
            };
            match (a(0), a(1)) {
                (b"/usr/bin/quickshell", b"list") => ran(0, &cat!(list, "\n")),
                (b"cat", b"/proc/77/stat") => ran(0, b"77 (quickshell) S 1\n"),
                (b"sh", b"-c") => {
                    std::fs::write(
                        shell::path(&cat!(ctx.d, "/run/omabox-shell.pid")),
                        cat!(a(4), "\n"),
                    )
                    .unwrap();
                    ran(0, b"")
                }
                _ => ran(1, b""),
            }
        }
    }

    // t_unit_shell_crash (#126, findings 183, 248, 255, 258; #303): shell_pid's file, and how up
    // tells a shell that crashed as it started.
    #[test]
    #[ignore = "runs awk: run by test/run.sh (cargo test -- --ignored)"]
    fn shell_crash_as_bash() {
        let mut ctx = uctx("shcrash");
        let d = std::path::PathBuf::from(std::ffi::OsStr::from_bytes(&ctx.d)).to_path_buf();
        let _ = std::fs::remove_dir_all(&d);
        let cr = d.join("home/.cache/quickshell/crashes");
        std::fs::create_dir_all(cr.join("old")).unwrap();
        std::fs::create_dir_all(d.join("run")).unwrap();
        std::fs::write(d.join("home/shell.log"), "").unwrap();
        std::fs::write(d.join("run/omabox-shell.pid"), "42\n").unwrap();
        ctx.name = b"u".to_vec();
        let pidf = d.join("run/omabox-shell.pid");
        assert_eq!(
            shell_pid(&ctx),
            Some(b"42".to_vec()),
            "shell_pid: the file's number"
        );
        std::fs::rename(&pidf, d.join("run/pid.real")).unwrap();
        std::os::unix::fs::symlink(d.join("run/pid.real"), &pidf).unwrap();
        assert_eq!(shell_pid(&ctx), None, "...a link to it: nothing");
        std::fs::remove_file(&pidf).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&pidf)
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(
            shell_pid(&ctx),
            None,
            "...a FIFO: nothing, at once (not hung)"
        );
        std::fs::remove_file(&pidf).unwrap();
        std::fs::rename(d.join("run/pid.real"), &pidf).unwrap();
        let r = Ready {
            owner: None,
            covers: false,
            shell_before: b"old".to_vec(),
            bar_at: 0,
            before_end: &|| {},
            aq_unfixed: Vec::new(),
        };
        let sc = |stat: &'static str| {
            let sys = ShellBox { stat, list: None };
            let (c, said) =
                crate::exit::heard(|| shell_crash_with(&sys, &ctx, &r, shell_pid(&ctx).as_deref()));
            (c.map(|c| String::from_utf8_lossy(&c).into_owned()), said)
        };
        let s1 = "42 (quickshell) S 1";
        assert_eq!(
            sc(s1).0,
            None,
            "no new report, no crash line, the shell running: no crash"
        );
        // (#303: a folder counts once its report names the box shell's config; another Quickshell's
        // does not.)
        let cp = "Config Path: /usr/share/omarchy/shell/shell.qml\n";
        let q = cr.join("q1k4dmt");
        std::fs::create_dir(&q).unwrap();
        assert_eq!(
            sc(s1).0,
            None,
            "a report folder not written yet: no crash yet"
        );
        std::fs::write(q.join("report.txt"), "Config Path: /tmp/qt/shell.qml\n").unwrap();
        assert_eq!(sc(s1).0, None, "...another Quickshell's: no crash (#303)");
        std::fs::write(q.join("report.txt"), cp).unwrap();
        assert_eq!(
            sc(s1).0,
            Some(format!("crashed {}/report.txt", q.display())),
            "a new report folder: crashed, its report named"
        );
        std::fs::remove_dir_all(&q).unwrap();
        let ab = cr.join("a b");
        std::fs::create_dir(&ab).unwrap();
        std::fs::write(ab.join("report.txt"), cp).unwrap();
        assert_eq!(
            sc(s1).0.as_deref(),
            Some("crashed -"),
            "a folder named oddly (the box names it): crashed, no path"
        );
        std::fs::remove_dir_all(&ab).unwrap();
        std::fs::write(
            d.join("home/shell.log"),
            " ERROR: Quickshell has crashed under pid 43\n",
        )
        .unwrap();
        assert_eq!(
            sc(s1).0.as_deref(),
            Some("crashed -"),
            "only the log's crash line: crashed"
        );
        std::fs::write(d.join("home/shell.log"), "").unwrap();
        assert_eq!(sc("").0.as_deref(), Some("exited"), "its pid gone: exited");
        assert_eq!(
            sc("42 (quickshell) Z 1").0.as_deref(),
            Some("exited"),
            "...or a zombie"
        );
        assert_eq!(
            sc(s1).0,
            None,
            "the report folders before a restart are not a crash"
        );
        // finding 255: a report of a process older than this start (its pid below shell.sh's mark)
        // is an old shell's, stopped as it loaded, not this start's crash.
        let m = cr.join("m1");
        std::fs::create_dir(&m).unwrap();
        std::fs::write(
            m.join("report.txt"),
            format!("Signal: Segmentation fault (11)\nCrashed process ID: 30\n{cp}"),
        )
        .unwrap();
        std::fs::write(d.join("run/omabox-shell.mark"), "40\n").unwrap();
        assert_eq!(
            sc(s1).0,
            None,
            "a report of a process older than this start (below shell.sh's mark): no crash (finding 255)"
        );
        std::fs::write(
            m.join("report.txt"),
            format!("Crashed process ID: 41\n{cp}"),
        )
        .unwrap();
        let mrep = Some(format!("crashed {}/report.txt", m.display()));
        assert_eq!(sc(s1).0, mrep, "...one of this start's (above it): crashed");
        std::fs::remove_file(d.join("run/omabox-shell.mark")).unwrap();
        std::fs::write(
            m.join("report.txt"),
            format!("Crashed process ID: 30\n{cp}"),
        )
        .unwrap();
        assert_eq!(
            sc(s1).0,
            mrep,
            "...no mark (a box an older omabox started): every report counts, as before"
        );
        std::fs::remove_dir_all(&m).unwrap();
        // finding 248: its pid gone as a duplicate of a shell another start brought up meanwhile.
        let dup = |list: &'static str| {
            let sys = ShellBox {
                stat: "",
                list: Some(list),
            };
            let (c, said) =
                crate::exit::heard(|| shell_crash_with(&sys, &ctx, &r, shell_pid(&ctx).as_deref()));
            (c.map(|c| String::from_utf8_lossy(&c).into_owned()), said)
        };
        std::fs::write(
            d.join("home/shell.log"),
            "An instance of this configuration is already running.\n",
        )
        .unwrap();
        assert_eq!(
            dup("[]").0.as_deref(),
            Some("exited"),
            "a duplicate, no shell of its config up: exited"
        );
        assert_eq!(
            dup(r#"[{"pid": 77}]"#),
            (None, "omabox: box 'u': another start of the shell came first; that one (pid 77) is up, started after the old one was stopped: the box's shell now\n".to_string()),
            "...one up (#192): no failure, it is the box's shell now"
        );
        assert_eq!(
            std::fs::read(&pidf).unwrap(),
            b"77\n",
            "...its pid recorded where shell.sh keeps it"
        );
        std::fs::write(&pidf, "42\n").unwrap();
        assert_eq!(
            dup(r#"[{"pid": 78}]"#).0.as_deref(),
            Some("exited"),
            "...not one whose pid is gone too"
        );
        std::fs::write(d.join("home/shell.log"), "").unwrap();
        assert_eq!(
            dup(r#"[{"pid": 77}]"#).0.as_deref(),
            Some("exited"),
            "no duplicate line: exited, whatever runs"
        );
        let _ = std::fs::remove_dir_all(shell::path(&ctx.boxes));
    }

    #[test]
    fn new_reports_in_byte_order() {
        assert_eq!(
            new_lines(b"a\nb", b"b\nc\nB\na"),
            vec![b"B".to_vec(), b"c".to_vec()]
        );
        assert_eq!(new_lines(b"", b""), Vec::<Vec<u8>>::new());
        assert_eq!(new_lines(b"", b"x\n"), vec![b"x".to_vec()]);
        assert_eq!(
            crashed_pid(b"a\nCrashed process ID: 42\n"),
            Some(b"42".to_vec())
        );
        assert_eq!(crashed_pid(b"Crashed process ID: 4x\n"), None);
        assert_eq!(crashed_pid(b"Crashed process ID: \n"), Some(Vec::new()));
    }

    #[test]
    fn lines_and_names() {
        assert_eq!(last_line(b"a\n  b \n \t\n"), b"b ");
        assert_eq!(last_line(b"\n\n"), b"");
        assert!(plain(b"x_1.y-z"));
        assert!(!plain(b"x y"));
        assert!(!plain(b""));
        assert_eq!(after_space(b"HEADLESS-2 1920x1080@60"), b"1920x1080@60");
        assert_eq!(after_space(b"x"), b"x");
    }

    #[test]
    fn software_said() {
        let rec = br#"{"renderer":"llvmpipe (LLVM 19, 256 bits)","software":true}"#;
        assert_eq!(
            soft_note(rec, b"", None),
            b"its apps render on llvmpipe, in software: CPU and frame cost measured in it are software rendering's, and omabox gpu counts none of their drawing; compare against a baseline measured in this same box".to_vec()
        );
        let n = soft_note(rec, b"nvidia", Some(b"renderD128 amdgpu"));
        assert!(n.ends_with(
            b"OMABOX_RENDER_NODE=/dev/dri/renderD128 omabox up --new (renderD128 is amdgpu)"
        ));
        assert!(crate::exit::contains(&n, b"so Mesa fell back to software)"));
        let n = soft_note(rec, b"amdgpu", Some(b""));
        assert!(n.ends_with(
            b"this machine has no other GPU: compare against a baseline measured in this same box"
        ));
        assert!(soft_note(br#"{"renderer":"AMD","software":false}"#, b"", None).is_empty());
        if !crate::exec::tools_or_skip("software_said's egl_render", &["awk"]) {
            return;
        }
        assert_eq!(
            egl_render(
                b"x\nOpenGL core profile renderer: AMD R\nOpenGL ES profile renderer: AMD ES\n"
            ),
            br#"{"renderer":"AMD ES","software":false}"#
        );
        assert_eq!(egl_render(b"nothing\n"), b"");
    }

    /// t_unit_gpu's client_render_check (#204, finding 290), box_exec's output and other_gpu given:
    /// llvmpipe in an NVIDIA box said once, kept in box.json; no eglinfo (no output) neither.
    /// (#[ignore]: its eglinfo verdict is awk's, which differs on CI; test/run.sh's unit tier runs it.)
    #[test]
    #[ignore = "runs awk: run by test/run.sh (cargo test -- --ignored)"]
    fn client_render_as_bash() {
        let ctx = uctx("crc");
        let _ = std::fs::remove_dir_all(shell::path(&ctx.boxes));
        std::fs::create_dir_all(shell::path(&ctx.d)).unwrap();
        let bj = cat!(ctx.d, "/box.json");
        std::fs::write(shell::path(&bj), r#"{"render":{"driver":"nvidia"}}"#).unwrap();
        let eg_nv = b"MESA-EGL: warning: egl: failed to create dri2 screen\nWayland platform:\nEGL vendor string: Mesa Project\nOpenGL core profile renderer: llvmpipe (LLVM 22.1.8, 256 bits)\nOpenGL ES profile vendor: Mesa\nOpenGL ES profile renderer: llvmpipe (LLVM 22.1.8, 256 bits)\nOpenGL ES profile version: OpenGL ES 3.2 Mesa 26.2.2\n";
        let mut c = ctx.clone();
        c.name = b"pb".to_vec();
        let (r, said) =
            crate::exit::heard(|| client_render_from(&c, eg_nv, Some(b"renderD128 amdgpu")));
        assert!(r.is_ok());
        assert!(
            said.starts_with("omabox: box 'pb': its apps render on llvmpipe, in software"),
            "{said}"
        );
        assert_eq!(
            said.matches("its apps render").count(),
            1,
            "said once: {said}"
        );
        let kept = jq::jq(
            &["-c", ".client_render"],
            Some(&std::fs::read(shell::path(&bj)).unwrap()),
            jq::Err::Null,
        )
        .text();
        assert_eq!(
            kept,
            br#"{"renderer":"llvmpipe (LLVM 22.1.8, 256 bits)","software":true}"#
        );
        // no eglinfo (127: no output): nothing said, nothing kept
        std::fs::write(shell::path(&bj), r#"{"render":{"driver":"nvidia"}}"#).unwrap();
        let (r, said) =
            crate::exit::heard(|| client_render_from(&c, b"", Some(b"renderD128 amdgpu")));
        assert!(r.is_ok());
        assert_eq!(said, "");
        let kept = jq::jq(
            &["-c", ".client_render"],
            Some(&std::fs::read(shell::path(&bj)).unwrap()),
            jq::Err::Null,
        )
        .text();
        assert_eq!(kept, b"null");
        let _ = std::fs::remove_dir_all(shell::path(&ctx.boxes));
    }
}
