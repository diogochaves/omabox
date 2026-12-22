//! A headless box lent to the user (#591, finding 925): `omabox peek --take` opens a peek window
//! whose own pointer and keys go into the box (tools/peek --take). While it is lent, box.json's
//! `lent` says since when, and the agent's input (keys, click, scroll, drag, pointer, window, and
//! every helper that drives the box's keyboard or pointer) is refused with LENT_RC; reads go on, and
//! a running `--wait` gives way. The lend is the lock file `<box dir>/lend`, which peek holds
//! (flock, LOCK_EX) for as long as it runs: a lock no one holds after peek took it is a box given
//! back, however peek ended (its key, its window closed, --timeout, a crash, a kill). The first call
//! on the box after that clears the box's clipboard (fail closed: until that works, the agent's
//! input stays refused), drops the record and says once that the user had the box.
//!
//! The box cannot reach its dir, so it can neither forge nor end a lend; the agent can (it is the
//! user's account), and this is a guard against the agent and the user typing at once, not a fence.

use crate::cat;
use crate::exit::{Ctx, Exit, Res, say};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

/// The exit code of an input refused while the box is lent (EX_TEMPFAIL: try again later; no other
/// omabox code, and no command of the box's own status is passed through by these commands).
pub const LENT_RC: u8 = 75;

/// The lock file in the box dir that peek --take holds.
pub const LOCK: &str = "lend";

/// How long a lend recorded and not yet taken counts as lent: peek starting. Its worst case is about
/// 42 s (2 s of lock retries, three box roundtrips of up to 10 s each, 10 s for the box's first frame);
/// peek --take waits as long before it gives up, and a peek still starting then is ended (abandon)
/// and does not open its window (it checks the lock is still its own first).
pub const STARTING_S: i64 = 45;

/// The commands that are input: refused while lent, at need_box (nothing sent yet).
const INPUT_CMDS: [&[u8]; 7] = [
    b"keys", b"click", b"press", b"scroll", b"drag", b"pointer", b"window",
];

#[derive(Debug, PartialEq, Eq)]
pub enum Lend {
    /// Not lent.
    None,
    /// Lent since (epoch seconds), peek holding it (or starting).
    Lent(i64),
    /// Given back, its return not done yet: a lend that began (epoch seconds) and whose peek is gone.
    Returned(i64),
}

fn now_s() -> i64 {
    crate::settle::now_ms() / 1000
}

/// box.json's `lent.since`, when the box is lent or given back and not yet taken back.
fn since(d: &[u8]) -> Option<i64> {
    let text = std::fs::read(crate::boxes::at(d, "box.json")).ok()?;
    let (vals, _) = crate::json::values(&text);
    vals.first()?.get("lent")?.get("since")?.as_i64()
}

/// The box's lend now.
pub fn state(d: &[u8]) -> Lend {
    match since(d) {
        Some(s) => state_of(d, s, now_s()),
        None => Lend::None,
    }
}

/// The lend recorded SINCE, at NOW: lent while peek holds its lock, or while it may still be
/// starting; given back once its lock is free after peek wrote "taken" in it, or never was taken.
fn state_of(d: &[u8], since: i64, now: i64) -> Lend {
    let starting = || {
        if now - since < STARTING_S {
            Lend::Lent(since)
        } else {
            Lend::Returned(since)
        }
    };
    let Ok(f) = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(crate::boxes::at(d, LOCK))
    else {
        return starting();
    };
    // SAFETY: flock on a descriptor this function owns.
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) } != 0 {
        return Lend::Lent(since);
    }
    let text = std::fs::read(crate::boxes::at(d, LOCK)).unwrap_or_default();
    drop(f);
    if text.starts_with(b"taken ") {
        Lend::Returned(since)
    } else {
        starting()
    }
}

/// Whether the box is lent now (a running --wait gives way).
pub fn is_lent(d: &[u8]) -> bool {
    matches!(state(d), Lend::Lent(_))
}

fn ago(since: i64) -> Vec<u8> {
    crate::num::ms_s(((now_s() - since).max(0) * 1000).to_string()).into_bytes()
}

/// An input refused: the box is lent (said, LENT_RC; its code `lent`).
fn refusal(ctx: &Ctx, since: i64) -> Exit {
    crate::exit::code("lent");
    crate::exit::refuse_rc(
        LENT_RC,
        cat!(
            "box '",
            ctx.name,
            "' is lent to the user (for ",
            ago(since),
            "): its keys and pointer are theirs until they give it back; shot, tree and windows still work (omabox wait released waits for it)"
        ),
    )
}

/// Before anything drives the box's keyboard or pointer: refused while it is lent.
pub fn refuse_input(ctx: &Ctx) -> Res<()> {
    if ctx.d.is_empty() {
        return Ok(());
    }
    match settled(ctx)? {
        Lend::Lent(since) => Err(refusal(ctx, since)),
        _ => Ok(()),
    }
}

/// need_box's part, for every command on a box that is up: an input command refused while lent;
/// a box given back taken back (whatever the command: the box changed under the agent, and its
/// clipboard must be cleared before anything can read it).
pub fn on_call(ctx: &Ctx) -> Res<()> {
    match settled(ctx)? {
        Lend::Lent(since) if INPUT_CMDS.contains(&ctx.main_cmd.as_slice()) => {
            Err(refusal(ctx, since))
        }
        _ => Ok(()),
    }
}

/// The box's lend once one given back is taken back: read again after that, since the user may
/// have taken the box again while this waited for another call's return (#613). A return whose
/// record stayed (box.json not written, said) is not tried twice.
fn settled(ctx: &Ctx) -> Res<Lend> {
    let mut tried = None;
    loop {
        match state(&ctx.d) {
            Lend::Returned(since) if tried != Some(since) => {
                take_back(ctx)?;
                tried = Some(since);
            }
            s => return Ok(s),
        }
    }
}

/// The box given back, taken back: its clipboard and primary selection cleared, then what was copied
/// during the lend dropped from its shell's clipboard history (lendhist: the shell restarted only
/// when that history gained an entry), fail closed (not done, the record stays, and the call ends
/// with LENT_RC saying why), then the record dropped and the agent told once (the call that dropped
/// it says so; another at the same time waits for it, then says nothing).
fn take_back(ctx: &Ctx) -> Res<()> {
    // One return at a time (a shell restart takes seconds): another call waits for it, then finds it
    // done; one that cannot have it in 60 s is refused as a failed return is.
    let Some(_guard) = return_lock(&ctx.d) else {
        return Err(return_refusal(
            ctx,
            b"another call is still taking it back".to_vec(),
        ));
    };
    // (read again: another call's return done meanwhile, or, after that, the box lent again, whose
    // record and lock are not this return's to drop, #613)
    let Lend::Returned(since) = state(&ctx.d) else {
        return Ok(());
    };
    let clear_both = || -> Result<(), Vec<u8>> {
        for primary in [false, true] {
            clear_clipboard(ctx, primary).map_err(|why| {
                cat!(
                    "its ",
                    if primary {
                        "primary selection"
                    } else {
                        "clipboard"
                    },
                    " could not be cleared (",
                    why,
                    ")"
                )
            })?;
        }
        Ok(())
    };
    if let Err(why) = clear_both() {
        return Err(return_refusal(ctx, why));
    }
    // What was copied during the lend, dropped from the shell's clipboard history (lendhist).
    let restarted = match crate::lendhist::on_return(ctx, &history_rec(&ctx.d), &clear_both) {
        Ok(r) => r,
        Err(why) => {
            return Err(return_refusal(
                ctx,
                cat!(
                    "what was copied during the lend could not be dropped from its clipboard history (",
                    why,
                    ")"
                ),
            ));
        }
    };
    let written = crate::boxes::edit_box_json(ctx, |bj| {
        let text = std::fs::read(bj).ok()?;
        let (vals, ok) = crate::json::values(&text);
        if !ok
            || vals
                .first()
                .and_then(|v| v.get("lent")?.get("since")?.as_i64())
                != Some(since)
        {
            return None;
        }
        let mut out = String::new();
        for mut v in vals {
            if !crate::json::set(&mut v, vec![("lent", serde_json::Value::Null)]) {
                return None;
            }
            out.push_str(&crate::json::pretty(&v));
            out.push('\n');
        }
        Some(out.into_bytes())
    });
    if written {
        let _ = std::fs::remove_file(crate::boxes::at(&ctx.d, LOCK));
        crate::lendhist::forget(&ctx.d);
        say(given_back_note(&ctx.name, &ago(since), restarted));
    }
    Ok(())
}

/// A return that failed (WHY): the record stays, and every call on the box is refused with LENT_RC
/// until one works (every call, not only input: a read such as run could read what the user copied).
fn return_refusal(ctx: &Ctx, why: Vec<u8>) -> Exit {
    crate::exit::code("lent");
    crate::exit::refuse_rc(
        LENT_RC,
        cat!(
            "box '",
            ctx.name,
            "' was given back by the user, but ",
            why,
            ": every call on it is refused until that is done, reads too (try again; omabox down ",
            ctx.name,
            " ends the box)"
        ),
    )
}

/// The return's own lock (`<box dir>/lend-return`, flock LOCK_EX), had within 60 s, or None.
fn return_lock(d: &[u8]) -> Option<std::fs::File> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(crate::boxes::at(d, "lend-return"))
        .ok()?;
    let deadline = crate::settle::mono_ms().saturating_add(60_000);
    // SAFETY: flock on a descriptor this function owns.
    while unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        if crate::settle::mono_ms() >= deadline {
            return None;
        }
        crate::sig::sleep(std::time::Duration::from_millis(100));
    }
    Some(f)
}

/// box.json's `lent.history`: what the lend's start found of the box's clipboard history ("none",
/// "kept" in the box dir, "unread"); a record without it (an older omabox's) is "unread".
fn history_rec(d: &[u8]) -> String {
    std::fs::read(crate::boxes::at(d, "box.json"))
        .ok()
        .and_then(|t| {
            let (vals, _) = crate::json::values(&t);
            Some(
                vals.first()?
                    .get("lent")?
                    .get("history")?
                    .as_str()?
                    .to_string(),
            )
        })
        .unwrap_or_else(|| "unread".to_string())
}

/// The once-said line of a box taken back (RESTARTED: its shell restarted to drop what was copied
/// during the lend from its clipboard history).
fn given_back_note(name: &[u8], ago: &[u8], restarted: bool) -> Vec<u8> {
    cat!(
        "note: the user took over box '",
        name,
        "' (lent ",
        ago,
        " ago) and gave it back: what you saw before may have changed, and its clipboard and primary selection were cleared",
        if restarted {
            "; its shell was restarted, to drop what was copied while it was lent from its clipboard history"
        } else {
            ""
        },
        "; look again (omabox shot) before sending input"
    )
}

/// `wl-copy [--primary] --clear` in the box, at most 5 s: Ok, or why not.
fn clear_clipboard(ctx: &Ctx, primary: bool) -> Result<(), Vec<u8>> {
    let mut argv: Vec<Vec<u8>> = vec![
        b"/usr/bin/timeout".to_vec(),
        b"5".to_vec(),
        b"/usr/bin/wl-copy".to_vec(),
    ];
    if primary {
        argv.push(b"--primary".to_vec());
    }
    argv.push(b"--clear".to_vec());
    let null = crate::exec::dev_null(true).ok();
    let mut c = ctx.clone();
    let rc = {
        let _e = crate::exec::Redir::null(2);
        crate::exec::box_exec(
            &mut c,
            &argv,
            crate::exec::ExecOpts {
                sys: true,
                stdin_null: true,
                stdout: null.as_ref().map(AsRawFd::as_raw_fd),
                ..crate::exec::ExecOpts::default()
            },
        )
    };
    match rc {
        Ok(0) => Ok(()),
        Ok(n) => Err(cat!("wl-copy --clear: status ", n.to_string())),
        Err(Exit(n)) => Err(cat!("could not run wl-copy in it: ", n.to_string())),
    }
}

/// Record a lend starting now (peek --take, before peek runs): its lock file made empty (0600, never
/// through a link), box.json's `lent` = {since, output, timeout}. False, said, when either fails.
/// Under the return's lock: a return drops its record first and its lock file after, which would be
/// this lend's by then (#613).
pub fn begin(ctx: &Ctx, output: &[u8], timeout_s: Option<i64>) -> bool {
    let Some(_guard) = return_lock(&ctx.d) else {
        say(cat!(
            "peek: another call is still taking box '",
            ctx.name,
            "' back from its last lend (try again)"
        ));
        return false;
    };
    let lock = crate::boxes::at(&ctx.d, LOCK);
    if let Err(e) = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&lock)
    {
        say(cat!(
            "peek: ",
            crate::shots::cant_write(crate::shell::bytes(&lock), &e)
        ));
        return false;
    }
    // (the box's clipboard history as it is now, for the return to drop what the lend adds)
    let history = crate::lendhist::snapshot(&ctx.d);
    let rec = serde_json::json!({
        "since": now_s(),
        "output": String::from_utf8_lossy(output),
        "timeout": timeout_s,
        "history": history,
    });
    if crate::boxes::set_box_json(ctx, vec![("lent", rec)]) {
        return true;
    }
    say(cat!(
        "peek: could not record the lend in box '",
        ctx.name,
        "''s box.json"
    ));
    let _ = std::fs::remove_file(&lock);
    crate::lendhist::forget(&ctx.d);
    false
}

/// A lend that never began (peek did not come up in time): its lock file unlinked first (a peek
/// still starting sees its lock is no longer the box's and does not open its window), its record
/// dropped, and that peek ended (TERM: it lets go of anything held in the box and exits), nothing said.
pub fn abandon(ctx: &Ctx) {
    let _ = std::fs::remove_file(crate::boxes::at(&ctx.d, LOCK));
    crate::boxes::set_box_json(ctx, vec![("lent", serde_json::Value::Null)]);
    crate::lendhist::forget(&ctx.d);
    for pid in take_pids(ctx) {
        // SAFETY: kill on a pid read from /proc just now, a peek of this box's with --take.
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
}

/// The pids of this box's peek windows started with --take.
fn take_pids(ctx: &Ctx) -> Vec<libc::pid_t> {
    crate::marks::peek_pids(ctx)
        .into_iter()
        .filter_map(|p| {
            let pid: libc::pid_t = std::str::from_utf8(&p).ok()?.parse().ok()?;
            let cl = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
            cl.windows(8).any(|w| w == b"\0--take\0").then_some(pid)
        })
        .collect()
}

/// Whether some process holds the lock (peek, from its start to its end).
pub fn held(d: &[u8]) -> bool {
    let Ok(f) = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(crate::boxes::at(d, LOCK))
    else {
        return false;
    };
    // SAFETY: flock on a descriptor this function owns.
    unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) != 0 }
}

/// Whether peek has taken the lend (its lock held, the file saying so).
pub fn taken(d: &[u8]) -> bool {
    taken_file(d) && is_lent(d)
}

/// Whether the lock file says peek took the lend (held or not now).
pub fn taken_file(d: &[u8]) -> bool {
    std::fs::read(crate::boxes::at(d, LOCK)).is_ok_and(|t| t.starts_with(b"taken "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> Vec<u8> {
        let d = std::env::temp_dir().join(format!("omabox-lend-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        crate::shell::bytes(&d).to_vec()
    }

    // t_unit_lend (#591): what a reader makes of the record and the lock: not lent; lent while peek
    // holds the lock, or is starting; given back once the lock is free after "taken", or a start
    // that never came; and the record read from box.json.
    #[test]
    fn states() {
        let d = dir("states");
        let lock = crate::boxes::at(&d, LOCK);
        assert_eq!(state(&d), Lend::None, "no box.json: not lent");
        std::fs::write(crate::boxes::at(&d, "box.json"), b"{\"mode\":\"x\"}\n").unwrap();
        assert_eq!(state(&d), Lend::None, "no lent key: not lent");
        std::fs::write(crate::boxes::at(&d, "box.json"), b"{\"lent\":null}\n").unwrap();
        assert_eq!(state(&d), Lend::None, "lent null (taken back): not lent");
        assert_eq!(
            state_of(&d, 1000, 1005),
            Lend::Lent(1000),
            "recorded, no lock file yet, 5 s on: peek starting, lent"
        );
        assert_eq!(
            state_of(&d, 1000, 1000 + STARTING_S),
            Lend::Returned(1000),
            "...past its start: never taken, given back"
        );
        std::fs::write(&lock, b"").unwrap();
        assert_eq!(
            state_of(&d, 1000, 1001),
            Lend::Lent(1000),
            "an empty lock file, free: still starting"
        );
        let held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&lock)
            .unwrap();
        assert_eq!(unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX) }, 0);
        std::fs::write(&lock, b"taken 42\n").unwrap();
        assert_eq!(
            state_of(&d, 1000, 99_999),
            Lend::Lent(1000),
            "the lock held (peek running): lent, however long"
        );
        assert!(super::held(&d) && taken_file(&d), "held, and says taken");
        // (unlocked, not only closed: a program another test starts at this moment holds a copy of every
        // descriptor until its exec, and with it this lock)
        assert_eq!(unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_UN) }, 0);
        drop(held);
        assert!(
            !super::held(&d),
            "let go of: not held (a start that failed, or a return)"
        );
        assert_eq!(
            state_of(&d, 1000, 1001),
            Lend::Returned(1000),
            "the lock free after taken: given back, at once"
        );
        std::fs::write(
            crate::boxes::at(&d, "box.json"),
            b"{\"lent\":{\"since\":1000,\"output\":\"HEADLESS-2\",\"timeout\":null}}\n",
        )
        .unwrap();
        assert_eq!(
            state(&d),
            Lend::Returned(1000),
            "the record read from box.json"
        );
        assert!(!is_lent(&d));
        assert!(!taken(&d), "...not taken: no peek holds it");
        let _ = std::fs::remove_dir_all(crate::shell::path(&d));
    }

    // #591: an input command refused while lent: LENT_RC, its code, the way to wait for it, and
    // "(nothing sent)" for keys, click, scroll and drag; a read goes on; the note said once.
    #[test]
    fn refusals_and_note() {
        let d = dir("refuse");
        let since = now_s() - 3;
        std::fs::write(
            crate::boxes::at(&d, "box.json"),
            format!("{{\"lent\":{{\"since\":{since}}}}}\n"),
        )
        .unwrap();
        for cmd in INPUT_CMDS {
            let mut ctx = Ctx::new(cmd, b"/x".to_vec());
            ctx.parsed();
            ctx.name = b"b1".to_vec();
            ctx.d = d.clone();
            let (r, said) = crate::exit::heard(|| on_call(&ctx));
            assert_eq!(
                r,
                Err(Exit(LENT_RC)),
                "{} refused while lent",
                String::from_utf8_lossy(cmd)
            );
            assert!(
                said.starts_with("omabox: box 'b1' is lent to the user (for 3")
                    && said.contains("(omabox wait released waits for it)"),
                "...said so: {said}"
            );
        }
        for cmd in [&b"shot"[..], b"tree", b"windows", b"run", b"wait"] {
            let mut ctx = Ctx::new(cmd, b"/x".to_vec());
            ctx.d = d.clone();
            assert_eq!(
                on_call(&ctx),
                Ok(()),
                "{} goes on while lent",
                String::from_utf8_lossy(cmd)
            );
        }
        let ctx = {
            let mut c = Ctx::new(b"shot", b"/x".to_vec());
            c.d = d.clone();
            c
        };
        let (r, said) = crate::exit::heard(|| refuse_input(&ctx));
        assert_eq!(
            r,
            Err(Exit(LENT_RC)),
            "a helper's input (look, scene, check) refused too"
        );
        assert!(said.contains("is lent to the user"), "{said}");
        assert_eq!(
            String::from_utf8(given_back_note(b"b1", b"12.00s", false)).unwrap(),
            "note: the user took over box 'b1' (lent 12.00s ago) and gave it back: what you saw before may have changed, and its clipboard and primary selection were cleared; look again (omabox shot) before sending input"
        );
        assert_eq!(LENT_RC, 75, "EX_TEMPFAIL, in help exit-codes");
        let _ = std::fs::remove_dir_all(crate::shell::path(&d));
    }
}
