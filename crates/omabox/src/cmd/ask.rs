//! `omabox ask [-b NAME] [--wait] [--timeout DURATION] [--json] MESSAGE` (#598, finding 931, S13):
//! one notification on the person's desktop, named after the box, with one button that lends them
//! the box (`peek --take`). Without --wait it returns once the notification is up, a waiter of
//! omabox's own left to listen for the button; with --wait it listens itself and returns when the
//! lend that followed has ended (0), at the timeout (124) or when the person dismissed it (1).
//! Neither says the person did what was asked: the agent looks at the box after. The rules are
//! crate::ask's.

use crate::args::{optarg, unknown_opt};
use crate::ask::{self, End, Facts};
use crate::boxes::need_box;
use crate::boxmeta::BoxMeta;
use crate::cat;
use crate::exit::{Ctx, Exit, Res, out};
use crate::select::select_box;
use crate::shell;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::time::Duration;

struct Opts {
    name: Vec<u8>,
    text: Option<Vec<u8>>,
    wait: bool,
    timeout_ms: i64,
    json: bool,
}

fn parse(ctx: &Ctx, args: &[Vec<u8>]) -> Res<Opts> {
    let mut o = Opts {
        name: Vec::new(),
        text: None,
        wait: false,
        timeout_ms: ask::DEFAULT_TIMEOUT_MS,
        json: false,
    };
    let mut i = 0;
    let mut words_only = false;
    while i < args.len() {
        let a = &args[i];
        let v = args.get(i + 1);
        match a.as_slice() {
            b"--" if !words_only => words_only = true,
            b"-b" | b"--box" if !words_only => {
                optarg(ctx, a, v)?;
                o.name = args[i + 1].clone();
                i += 1;
            }
            b"--wait" if !words_only => o.wait = true,
            b"--json" if !words_only => o.json = true,
            b"--timeout" if !words_only => {
                optarg(ctx, a, v)?;
                let t = &args[i + 1];
                o.timeout_ms = crate::num::ms_duration(t)
                    .filter(|ms| (1..=ask::MAX_TIMEOUT_MS).contains(ms))
                    .ok_or_else(|| {
                        ctx.die(cat!(
                            "ask: --timeout takes a duration up to 24h: 90s, 10m, 1h (got ",
                            t,
                            ")"
                        ))
                    })?;
                i += 1;
            }
            w if w.starts_with(b"-") && w.len() > 1 && !words_only => {
                return Err(unknown_opt(ctx, "ask", a));
            }
            w => {
                if o.text.is_some() {
                    return Err(ctx.die(
                        "ask: one message, quoted as one word (omabox ask \"Please sign in to the test server\")",
                    ));
                }
                o.text = Some(w.to_vec());
            }
        }
        i += 1;
    }
    Ok(o)
}

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let o = parse(ctx, args)?;
    let Some(text) = o.text.clone() else {
        return Err(ctx.die(
            "ask: what to ask the user, one quoted word (omabox ask \"Please sign in to the test server\")",
        ));
    };
    if ask::clean(&text).is_empty() {
        return Err(ctx.die("ask: the message is empty once its control characters are taken out"));
    }
    let in_box = ask::inside_box() && shell::env_or_empty(ask::STAND_IN) != b"1";
    let early = Facts {
        in_box,
        jailed: !in_box && ask::jailed(),
        interactive: false,
        lent: false,
    };
    refuse(&early, &o.name)?;
    select_box(ctx, &o.name)?;
    need_box(ctx)?;
    let facts = Facts {
        in_box: false,
        jailed: false,
        interactive: BoxMeta::load(&ctx.d).interactive(),
        lent: crate::lend::is_lent(&ctx.d),
    };
    refuse(&facts, &ctx.name)?;
    if o.wait {
        return asked_and_waited(ctx, &o, &text);
    }
    let id = detach(ctx, &o, &text)?;
    let until = crate::num::ms_s(o.timeout_ms.to_string());
    if o.json {
        let j = serde_json::json!({
            "asked": true,
            "box": String::from_utf8_lossy(&ctx.name),
            "id": id,
            "timeout_secs": o.timeout_ms / 1000,
        });
        return out(format!("{j}\n"));
    }
    out(cat!(
        "asked: a notification on the user's desktop names box '",
        ctx.name,
        "'; its button lends them the box (",
        until,
        " to press it). It does not say they did what you asked: look at the box after (omabox ask --wait waits for the lend to end)\n"
    ))
}

fn refuse(f: &Facts, name: &[u8]) -> Res<()> {
    match ask::refusal(f, name) {
        Some((rc, code, m)) => {
            crate::exit::code(code);
            Err(crate::exit::refuse_rc(rc, m))
        }
        None => Ok(()),
    }
}

/// The waiter started (`setsid -f omabox _ask-wait NAME MS`, the message on its stdin, its stderr
/// the box dir's ask.log): its status line read (90 s at most: its calls and the box's ask lock),
/// the notification's id or its refusal. The message goes in cut at 64 KiB, what the waiter reads
/// (it is cut at 300 bytes anyway): a longer one would fill the pipe.
fn detach(ctx: &Ctx, o: &Opts, text: &[u8]) -> Res<u32> {
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(ctx.at("ask.log"))
        .map_err(|e| {
            ctx.die(cat!(
                "ask: cannot write ",
                ctx.d,
                "/ask.log: ",
                e.to_string()
            ))
        })?;
    let mut c = crate::sig::command("setsid");
    c.arg("-f")
        .arg(crate::self_bin())
        .arg("_ask-wait")
        .arg(shell::path(&ctx.name))
        .arg(o.timeout_ms.to_string())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(log);
    let mut child = c
        .spawn()
        .map_err(|e| ctx.die(cat!("ask: cannot start its waiter: ", e.to_string())))?;
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(&text[..text.len().min(ask::STDIN_CAP)]);
    }
    let mut so = child
        .stdout
        .take()
        .ok_or_else(|| ctx.die("ask: its waiter has no stdout"))?;
    let mut line = Vec::new();
    let deadline = crate::settle::mono_ms() + 90_000;
    let mut b = [0u8; 256];
    while !line.contains(&b'\n') && line.len() < 4096 {
        let left = deadline - crate::settle::mono_ms();
        if left <= 0
            || !crate::sig::readable_within(so.as_fd(), Duration::from_millis(left.unsigned_abs()))
        {
            break;
        }
        match so.read(&mut b) {
            Ok(0) | Err(_) => break,
            Ok(n) => line.extend_from_slice(&b[..n]),
        }
    }
    let _ = child.wait();
    match ask::parse_status(&line) {
        Some(Ok(id)) => Ok(id),
        Some(Err((code, m))) => {
            crate::exit::code(code_of(&code));
            Err(ctx.die(m))
        }
        None => Err(ctx.die(cat!(
            "ask: its waiter did not say whether it asked (see ",
            ctx.d,
            "/ask.log; omabox down ",
            ctx.name,
            " ends it)"
        ))),
    }
}

/// A refusal's code as the waiter said it, one of send's.
fn code_of(c: &str) -> &'static str {
    match c {
        "no_bus" => "no_bus",
        "no_server" => "no_server",
        "no_actions" => "no_actions",
        "busy" => "busy",
        "bus" => "bus",
        _ => "failed",
    }
}

/// `ask --wait`: this process sends the notification, listens for the button, starts the lend and
/// waits for its end (the box taken back as any call does: lend.rs), within --timeout.
fn asked_and_waited(ctx: &mut Ctx, o: &Opts, text: &[u8]) -> Res<()> {
    ask::catch_stops();
    let t0 = crate::settle::mono_ms();
    let deadline = t0.saturating_add(o.timeout_ms);
    let mut a = match ask::send(&ctx.name, &ctx.d, text) {
        Ok(a) => a,
        Err((code, m)) => {
            crate::exit::code(code);
            return Err(ctx.die(m));
        }
    };
    let id = a.id;
    let end = ask::watch(&ctx.d, &mut a, deadline);
    drop(a);
    let tmo = crate::num::ms_s(o.timeout_ms.to_string());
    let (rc, why, said): (u8, &str, Vec<u8>) = match end {
        End::Pressed => return lend_and_wait(ctx, o, id, deadline),
        End::Timeout => (
            124,
            "timeout",
            cat!("no answer in ", tmo, "; the notification was closed"),
        ),
        End::Closed(1) => (
            124,
            "expired",
            b"the notification server let it expire".to_vec(),
        ),
        End::Closed(2) => (
            1,
            "dismissed",
            b"the user dismissed the notification".to_vec(),
        ),
        End::Closed(_) => (
            1,
            "closed",
            b"the notification was closed without its button".to_vec(),
        ),
        End::ServerGone => (
            1,
            "server gone",
            b"the notification server went away".to_vec(),
        ),
        End::BoxGone => (1, "box gone", cat!("box '", ctx.name, "' went down")),
        End::Replaced => (
            1,
            "replaced",
            b"a later ask on the box took its place".to_vec(),
        ),
        End::Lost(e) => (1, "bus lost", cat!("the session bus: ", e)),
        End::Stopped(s) => {
            return Err(Exit(u8::try_from(128 + s).unwrap_or(1)));
        }
    };
    answer(ctx, o, id, false, None, why, &said)?;
    Err(Exit(rc))
}

/// The button was pressed: the lend started as the person would start it, then waited for until it
/// ends (taken back, said as any call says it), or the deadline.
fn lend_and_wait(ctx: &mut Ctx, o: &Opts, id: u32, deadline: i64) -> Res<()> {
    if let Err(e) = ask::start_lend(&ctx.name) {
        answer(
            ctx,
            o,
            id,
            false,
            None,
            "lend failed",
            &cat!(
                "the user pressed the button, but the lend did not start (",
                e,
                ")"
            ),
        )?;
        return Err(Exit(1));
    }
    let lent_at = crate::settle::mono_ms();
    loop {
        if !crate::lend::is_lent(&ctx.d) {
            break;
        }
        if let Some(s) = ask::stopped() {
            return Err(Exit(u8::try_from(128 + s).unwrap_or(1)));
        }
        if crate::settle::mono_ms() >= deadline {
            let held = crate::num::ms_s((crate::settle::mono_ms() - lent_at).to_string());
            answer(
                ctx,
                o,
                id,
                false,
                None,
                "still lent",
                &cat!(
                    "the user took box '",
                    ctx.name,
                    "' ",
                    held,
                    " ago and still has it (omabox wait released -b ",
                    ctx.name,
                    " waits for it)"
                ),
            )?;
            return Err(Exit(124));
        }
        crate::sig::sleep(Duration::from_millis(250));
    }
    // (taken down while lent: its record went with it, which is not a box given back, #607)
    if !ask::box_up(&ctx.d) {
        answer(
            ctx,
            o,
            id,
            false,
            None,
            "box gone",
            &cat!("box '", ctx.name, "' went down while the user had it"),
        )?;
        return Err(Exit(1));
    }
    let secs = (crate::settle::mono_ms() - lent_at) / 1000;
    // (the box taken back as the next call takes it: its clipboard cleared, the note said once)
    crate::lend::on_call(ctx)?;
    answer(
        ctx,
        o,
        id,
        true,
        Some(secs),
        "given back",
        &cat!(
            "the user took box '",
            ctx.name,
            "' and gave it back after ",
            secs.to_string(),
            "s"
        ),
    )
}

/// The --wait answer on stdout: text (`answered: ...` or `unanswered: ...`, and that it does not say
/// the person did it), or --json's {asked, box, id, answered, lent_secs, ended}.
fn answer(
    ctx: &Ctx,
    o: &Opts,
    id: u32,
    answered: bool,
    lent_secs: Option<i64>,
    why: &str,
    said: &[u8],
) -> Res<()> {
    if o.json {
        let j = serde_json::json!({
            "asked": true,
            "box": String::from_utf8_lossy(&ctx.name),
            "id": id,
            "answered": answered,
            "lent_secs": lent_secs,
            "ended": why,
        });
        return out(format!("{j}\n"));
    }
    if answered {
        return out(cat!(
            "answered: ",
            said,
            ". That does not say they did what you asked: look at the box (omabox shot -b ",
            ctx.name,
            ")\n"
        ));
    }
    out(cat!("unanswered: ", said, "\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &[&str]) -> Vec<Vec<u8>> {
        s.iter().map(|a| a.as_bytes().to_vec()).collect()
    }

    // #598: the words read: one message, --wait, --timeout's bounds, `--` before a message that
    // starts with a dash; a second message and an unknown option refused.
    #[test]
    fn words() {
        let mut ctx = Ctx::new(b"ask", b"/x".to_vec());
        ctx.parsed();
        let p = |a: &[&str]| crate::exit::muted(|| parse(&ctx, &w(a)));
        let o = p(&["-b", "b1", "Sign in", "--wait", "--timeout", "2s"])
            .ok()
            .unwrap();
        assert_eq!(
            (o.name.as_slice(), o.text.as_deref(), o.wait, o.timeout_ms),
            (&b"b1"[..], Some(&b"Sign in"[..]), true, 2000)
        );
        assert_eq!(p(&["x"]).ok().unwrap().timeout_ms, ask::DEFAULT_TIMEOUT_MS);
        assert_eq!(
            p(&["--", "-x"]).ok().unwrap().text.as_deref(),
            Some(&b"-x"[..])
        );
        assert!(p(&["a", "b"]).is_err(), "two messages");
        assert!(p(&["--timeout", "25h", "x"]).is_err(), "past 24h");
        assert!(p(&["--title", "x"]).is_err(), "no option sets the title");
        assert!(p(&["--icon", "x", "y"]).is_err(), "nor the icon");
    }
}
