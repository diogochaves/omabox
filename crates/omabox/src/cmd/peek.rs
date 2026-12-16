//! `omabox peek [-b NAME] [--fps N] [--workspace WS] [--monitor NAME] [--focus]`: a live, view-only
//! window of a headless box on the user's workspace 9 (or the configured one, finding 70), opened
//! without focus by the host Hyprland's exec rules: frames copied out of the box (tools/peek),
//! nothing sent in. --focus (the bar widget's click: the user asked) then brings it forward, and for
//! an interactive box its own window; nothing is focused unasked. The host's Lua gets checked,
//! tame values only (finding 63).
//!
//! `--take [--timeout DURATION]` (#591, finding 925): the box lent to the user. The window's own
//! keys and pointer go into the box (tools/peek --take), and the agent's input is refused until the
//! user gives it back (lend.rs): Ctrl+Shift+Escape in the window, closing it, or --timeout.

use crate::args::{optarg, unknown_opt};
use crate::boxes::{BoxPid, box_env, box_pid, need_box};
use crate::boxmeta::BoxMeta;
use crate::cat;
use crate::deskwin::ws_check;
use crate::exit::{Ctx, Res, say};
use crate::host::{HostAsked, HostSilent, Query, host_query, host_session_die, lua_str};
use crate::hypr::hypr_json;
use crate::jq::{self, Args};
use crate::marks::peek_pid;
use crate::screen::main_screen;
use crate::select::select_box;
use crate::settle::ws_text;
use crate::shell::{self, strip_nl};
use std::os::unix::fs::OpenOptionsExt;

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    // (an INT, TERM or HUP stops it once its foreground step is over: trap.rs)
    crate::trap::stop_on_signals();
    let (mut name, mut fps, mut focus, mut ws, mut monitor) =
        (Vec::new(), Vec::new(), false, Vec::new(), Vec::new());
    let (mut take, mut timeout) = (false, None::<Vec<u8>>);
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
            b"--fps" => {
                optarg(ctx, a, v)?;
                fps = args[i + 1].clone();
                i += 1;
            }
            b"--workspace" => {
                optarg(ctx, a, v)?;
                let w = &args[i + 1];
                ws = ws_check(w).ok_or_else(|| {
                    ctx.die(cat!(
                        "--workspace: 1-99, special (the scratchpad, SUPER+S) or special:NAME, got ",
                        w
                    ))
                })?;
                i += 1;
            }
            b"--focus" => focus = true,
            b"--take" => take = true,
            b"--timeout" => {
                optarg(ctx, a, v)?;
                timeout = Some(args[i + 1].clone());
                i += 1;
            }
            b"--monitor" => {
                optarg(ctx, a, v)?;
                let m = &args[i + 1];
                if !shell::re_match("^[A-Za-z0-9_-]{1,32}$", m) {
                    return Err(ctx.die(cat!(
                        "peek: --monitor takes a monitor's name (omabox monitor list), got ",
                        m
                    )));
                }
                monitor = m.clone();
                i += 1;
            }
            w if w.starts_with(b"-") => return Err(unknown_opt(ctx, "peek", a)),
            w => {
                if !name.is_empty() {
                    return Err(ctx.die(cat!("peek: one box name, got ", name, " and ", w)));
                }
                name = w.to_vec();
            }
        }
        i += 1;
    }
    if fps.is_empty() {
        // (lent, the user points through it: smoother than a view's 10)
        fps = if take { b"30".to_vec() } else { b"10".to_vec() };
    }
    if !shell::re_match("^[1-9][0-9]?$", &fps) {
        return Err(ctx.die(cat!("peek: --fps is 1 to 99, got ", fps)));
    }
    let take_s = match &timeout {
        None => None,
        Some(_) if !take => {
            return Err(
                ctx.die("peek: --timeout goes with --take (how long the box is lent at most)")
            );
        }
        Some(t) => match crate::num::ms_duration(t) {
            Some(ms) if (1..=86_400_000).contains(&ms) => Some((ms + 999) / 1000),
            _ => {
                return Err(ctx.die(cat!(
                    "peek: --timeout takes a duration up to 24h: 90s, 10m, 1h (got ",
                    t,
                    ")"
                )));
            }
        },
    };
    select_box(ctx, &name)?;
    need_box(ctx)?;
    if take && BoxMeta::load(&ctx.d).interactive() {
        return Err(ctx.die(cat!(
            "peek: box '",
            ctx.name,
            "' is interactive: it is a window of its own on your desktop already, nothing to lend (use it there)"
        )));
    }
    if take && let crate::lend::Lend::Lent(_) = crate::lend::state(&ctx.d) {
        crate::exit::code("lent");
        return Err(ctx.die(cat!(
            "peek: box '",
            ctx.name,
            "' is lent already (its peek window takes your input; ctrl+shift+esc there gives it back)"
        )));
    }
    // The return clears the box's clipboard, fail closed (#591): without wl-copy in the box (the
    // host's /usr) every call on it would be refused once the lend ends, so no lend at all.
    if take && !crate::exec::executable(b"/usr/bin/wl-copy") {
        return Err(ctx.die(
            "peek --take: /usr/bin/wl-copy is missing (install wl-clipboard): giving the box back clears its clipboard with it, so it cannot be lent without",
        ));
    }
    // (--focus: the user asked for a change on their desktop, S8's exception: HostAsked)
    let asked = if focus {
        Some(HostAsked::user_asked(ctx)?)
    } else {
        host_session_die(ctx)?;
        None
    };
    if BoxMeta::load(&ctx.d).interactive() {
        // omabox-wlfd connects and execs bwrap, so the host sees the window as the outer bwrap's.
        if let Some(asked) = &asked {
            let pid = match box_pid(&ctx.d) {
                BoxPid::Pid(p) => crate::procfs::proc_ppid(&p).unwrap_or_default(),
                _ => Vec::new(),
            };
            return focus_pid(ctx, asked, &pid);
        }
        say(cat!(
            "box '",
            ctx.name,
            "' is interactive: it is already a window on ",
            ws_text(&BoxMeta::load(&ctx.d).workspace)
        ));
        return Ok(());
    }
    // The screen it shows (#122): the main one, or --monitor's; one peek window each.
    let mons = strip_nl(&hypr_json(ctx, &["monitors"])?);
    let r = jq::jq(
        &["-r", &format!("{}.name // empty", main_screen(ctx))],
        Some(&mons),
        jq::Err::Inherit,
    );
    if !r.ok() {
        return Err(crate::exit::Exit(u8::try_from(r.rc).unwrap_or(1)));
    }
    let mut output = r.text();
    if !monitor.is_empty() {
        let has = Args::new(&["-e"])
            .kv("--arg", "n", &monitor)
            .arg("any(.[]; .name == $n and (.disabled | not))")
            .run(Some(&mons), jq::Err::Inherit)
            .ok();
        if !has {
            let names = jq::jq(
                &["-r", r#"map(.name) | join(", ")"#],
                Some(&mons),
                jq::Err::Inherit,
            )
            .text();
            return Err(ctx.die(cat!(
                "peek: box '",
                ctx.name,
                "' has no monitor ",
                monitor,
                " (",
                names,
                ")"
            )));
        }
        if monitor == output {
            monitor.clear();
        }
    }
    if !monitor.is_empty() {
        output = monitor.clone();
    }
    if !shell::re_match("^[A-Za-z0-9_-]+$", &output) {
        return Err(ctx.die(cat!(
            "peek: box '",
            ctx.name,
            "' reports no usable output (",
            output,
            ")"
        )));
    }
    if let Some(pid) = peek_pid(ctx, Some(&output)) {
        if take {
            return Err(ctx.die(cat!(
                "peek: box '",
                ctx.name,
                "' has a peek window already, view only (close it with SUPER+W, then omabox peek --take)"
            )));
        }
        if let Some(asked) = &asked {
            return focus_pid(ctx, asked, &pid);
        }
        let of = if monitor.is_empty() {
            Vec::new()
        } else {
            cat!(" of ", monitor)
        };
        say(cat!("box '", ctx.name, "' already has a peek window", of));
        return Ok(());
    }
    if ws.is_empty() {
        ws = crate::conf::workspace();
    }
    ws_note(&ws);
    let peek = crate::root().join("tools/peek/omabox-peek");
    let peek = shell::bytes(&peek).to_vec();
    if !crate::exec::executable(&peek) {
        return Err(ctx.die(cat!("peek: missing ", peek, ": run install.sh")));
    }
    // peek runs on the host (it is a window there) and connects to the box's socket. The box's
    // runtime dir is the box's to write, and peek connects some time after this check: it gets
    // env's hard link in the box dir, the socket's inode itself, never the path in the runtime dir,
    // where the box could put a link to the host's own socket after a look (findings 63, 751;
    // tools/peek also checks every frame it is sent).
    let Some(wd) = box_env(&ctx.d, "WAYLAND_DISPLAY") else {
        return Err(ctx.die(cat!("peek: box '", ctx.name, "' has no WAYLAND_DISPLAY")));
    };
    let sock = super::env::socket_link(&ctx.d, &wd).map_err(|_| {
        ctx.die(cat!(
            "peek: ",
            ctx.d,
            "/run/",
            wd,
            " is not the box's Wayland socket"
        ))
    })?;
    // A marks file (finding 85) only we can read; peek reads what is added to it. Fresh for the
    // box's first peek window, shared by the others (#164: made anew, the windows open lost it).
    let marks = ctx.at("marks");
    if peek_pid(ctx, None).is_none() {
        let _ = std::fs::remove_file(&marks);
    }
    if !marks.is_file() {
        if let Err(e) = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&marks)
        {
            // (said in omabox's words, 1: finding 441)
            return Err(ctx.die(cat!(
                "peek: ",
                crate::shots::cant_write(shell::bytes(&marks), &e)
            )));
        }
    }
    // --take: the lend recorded before peek runs (its lock file empty until peek holds it).
    let lock = ctx.at(crate::lend::LOCK);
    if take && !crate::lend::begin(ctx, &output, take_s) {
        return Err(ctx.refused());
    }
    let marker = peek_marker(ctx);
    let env = if marker.is_empty() {
        Vec::new()
    } else {
        cat!("env ", marker, " ")
    };
    let mon_t = if monitor.is_empty() {
        Vec::new()
    } else {
        cat!(" · ", monitor)
    };
    // Launched by the host Hyprland: its exec rules put exactly this window on that workspace,
    // unfocused.
    let cmd = cat!(
        env,
        lua_str(ctx, &peek),
        " --box ",
        lua_str(ctx, &sock),
        " --output ",
        output,
        " --fps ",
        fps,
        " --title \"omabox peek: ",
        ctx.name,
        mon_t,
        "\" --marks ",
        lua_str(ctx, shell::bytes(&marks))
    );
    let cmd = if take {
        let t = take_s
            .map(|s| cat!(" --timeout ", s.to_string()))
            .unwrap_or_default();
        cat!(cmd, " --take ", lua_str(ctx, shell::bytes(&lock)), t)
    } else {
        cmd
    };
    if let Err(e) = HostSilent::new(ctx).exec_peek(&cmd, &ws) {
        if take {
            crate::lend::abandon(ctx);
        }
        return Err(e);
    }
    if take {
        return lent(ctx, &ws, take_s, asked.as_ref(), &output);
    }
    say(cat!(
        "peek at box '",
        ctx.name,
        "' on ",
        ws_text(&ws),
        " (view only; close it with SUPER+W, or it goes with the box)"
    ));
    let Some(asked) = asked else {
        return Ok(());
    };
    // (5 s on the monotonic clock: settle::after)
    let deadline = crate::settle::after(5);
    let pid = loop {
        if let Some(pid) = peek_pid(ctx, Some(&output)) {
            let (rc, cl) = host_query(ctx, Query::Clients, false);
            let seen = Args::new(&["-e"])
                .kv("--argjson", "p", &pid)
                .arg("any(.pid == $p)")
                .run(Some(&shell::strip_nl(&cl)), jq::Err::Inherit)
                .ok();
            if rc == 0 && seen {
                break pid;
            }
        }
        if crate::settle::past(deadline) {
            return Err(ctx.die(cat!(
                "peek: its window did not come up on your desktop in 5 s, so nothing was focused (omabox peek -b ",
                ctx.name,
                " without --focus opens it on ",
                ws_text(&ws),
                "; omabox ls: is the box up?)"
            )));
        }
        crate::trap::sleep(b"0.05");
    };
    focus_pid(ctx, &asked, &pid)
}

/// peek --take's end: the lend taken by its window (peek writes "taken" in the lock it holds), said
/// with where the window is and how to give the box back; its window focused with --focus. A peek
/// that never took it leaves no lend behind: one that held the lock and let go of it without taking
/// it (it failed), or one not up in lend::STARTING_S (its worst-case start), ended by abandon.
fn lent(
    ctx: &Ctx,
    ws: &[u8],
    take_s: Option<i64>,
    asked: Option<&HostAsked>,
    output: &[u8],
) -> Res<()> {
    let mut seen_held = false;
    let up = crate::settle::poll(
        std::time::Duration::from_millis(100),
        std::time::Duration::from_secs(crate::lend::STARTING_S.unsigned_abs()),
        || {
            if crate::lend::taken(&ctx.d) {
                return Some(true);
            }
            if crate::lend::held(&ctx.d) {
                seen_held = true;
                return None;
            }
            // (held, then let go of without "taken": peek ended before its window; the file read
            // once more, for a peek that took it and ended between the two looks)
            (seen_held && !crate::lend::taken_file(&ctx.d)).then_some(false)
        },
    );
    if up != Some(true) {
        crate::lend::abandon(ctx);
        let why: &[u8] = if up.is_some() {
            b"its window ended before it came up"
        } else {
            b"its window did not come up on your desktop in time"
        };
        return Err(ctx.die(cat!(
            "peek --take: ",
            why,
            ", so box '",
            ctx.name,
            "' is not lent (omabox ls: is the box up? omabox peek -b ",
            ctx.name,
            " opens a view of it)"
        )));
    }
    let until = take_s
        .map(|s| {
            cat!(
                ", or ",
                crate::num::ms_s((s * 1000).to_string()),
                " from now"
            )
        })
        .unwrap_or_default();
    say(cat!(
        "box '",
        ctx.name,
        "' is lent to you on ",
        ws_text(ws),
        ": its peek window's keys and pointer go into the box, and the agent's input is refused; ctrl+shift+esc in it, or closing it, gives the box back",
        until
    ));
    let Some(asked) = asked else {
        return Ok(());
    };
    match peek_pid(ctx, Some(output)) {
        Some(pid) => focus_pid(ctx, asked, &pid),
        None => focus_pid(ctx, asked, b""),
    }
}

/// ws_note WS: one line when WS is the scratchpad on an Omarchy whose scratchpad is its Quake
/// console (4.5: default/hypr/qconsole.lua, told by the host's tree, never its version; #292,
/// finding 423).
pub fn ws_note(ws: &[u8]) {
    if ws != b"special:scratchpad" {
        return;
    }
    let om = shell::env("OMARCHY_PATH")
        .filter(|v| !v.is_empty())
        .unwrap_or(b"/usr/share/omarchy".to_vec());
    if shell::path(&cat!(om, "/default/hypr/qconsole.lua")).is_file() {
        say(
            "note: on this Omarchy the scratchpad is its Quake console: a half-height panel that starts the default agent when it opens empty; special:omabox gives box windows a special workspace of their own, full size",
        );
    }
}

/// Who asked for a peek window, for its process's environment (finding 121), where the suite's
/// leak detector reads it: OMABOX_SUITE=ID for a command the suite ran, OMABOX_PEEK_BY=you for
/// `omabox peek` itself; nothing else.
fn peek_marker(ctx: &Ctx) -> Vec<u8> {
    let suite = shell::env_or_empty("OMABOX_SUITE");
    if !suite.is_empty() {
        if shell::re_match("^[A-Za-z0-9_-]{1,32}$", &suite) {
            return cat!("OMABOX_SUITE=", suite);
        }
        return Vec::new();
    }
    if ctx.main_cmd == b"peek" {
        return b"OMABOX_PEEK_BY=you".to_vec();
    }
    Vec::new()
}

/// focus_pid PID: a host window focused by its pid (Hyprland switches to its workspace), on the
/// user's request (--focus: ASKED).
fn focus_pid(ctx: &Ctx, asked: &HostAsked, pid: &[u8]) -> Res<()> {
    if !shell::is_num(pid) {
        let lead = if ctx.main_cmd.is_empty() {
            Vec::new()
        } else {
            cat!(ctx.main_cmd, ": ")
        };
        return Err(ctx.die(cat!(
            lead,
            "no window to focus (the box's window is gone? omabox ls)"
        )));
    }
    asked.focus_pid(ctx, pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// t_unit_leak_scan's peek_marker (finding 121): a command the suite ran; `omabox peek` by you;
    /// any other command none; an OMABOX_SUITE that is not a tame word none.
    #[test]
    fn peek_marker_as_bash() {
        let mut ctx = Ctx::new(b"peek", b"/x".to_vec());
        let m = |ctx: &Ctx, suite: Option<&str>| {
            shell::with_env(&[("OMABOX_SUITE", suite)], || {
                String::from_utf8(peek_marker(ctx)).unwrap()
            })
        };
        assert_eq!(m(&ctx, Some("t9")), "OMABOX_SUITE=t9");
        assert_eq!(m(&ctx, None), "OMABOX_PEEK_BY=you");
        assert_eq!(m(&ctx, Some("t1' x")), "");
        ctx.main_cmd = b"up".to_vec();
        assert_eq!(m(&ctx, None), "");
    }
}
