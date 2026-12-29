//! `--shot [FILE]` and `--after DURATION` of `keys`, `click` and `press` (#640): a shot of the screen,
//! as `shot` takes it, once the input settled (as --wait waits); --after is a fixed pause in place of
//! that wait, for a window that never stops changing (a video), and alone a pause before returning.

use crate::args::optarg;
use crate::cat;
use crate::exit::{Ctx, Res, say};
use crate::num::ms_duration;
use std::time::Duration;

/// Whether W, the word after `--shot`, is its FILE: a name ending in .png. The commands' own words (a
/// key, X, a control's name) go beside it, so no other word is taken for one.
pub fn is_file(w: &[u8]) -> bool {
    w.len() > 4 && w[w.len() - 4..].eq_ignore_ascii_case(b".png")
}

pub struct ShotAfter {
    cmd: &'static str,
    /// --shot, its FILE empty when none was given (shot names it).
    shot: Option<Vec<u8>>,
    pause: Option<Duration>,
}

impl ShotAfter {
    pub fn new(cmd: &'static str) -> ShotAfter {
        ShotAfter {
            cmd,
            shot: None,
            pause: None,
        }
    }

    /// ARGS' first word, `--shot` or `--after`, read with its value: how many words it took.
    pub fn opt(&mut self, ctx: &Ctx, args: &[Vec<u8>]) -> Res<usize> {
        let v = args.get(1);
        if args[0] == b"--shot" {
            let file = v.filter(|v| is_file(v)).cloned();
            let took = 1 + usize::from(file.is_some());
            self.shot = Some(file.unwrap_or_default());
            return Ok(took);
        }
        optarg(ctx, &args[0], v)?;
        match ms_duration(&args[1]).filter(|&ms| ms <= 60_000) {
            Some(ms) => self.pause = Some(Duration::from_millis(ms.unsigned_abs())),
            None => {
                return Err(ctx.die(cat!(
                    self.cmd,
                    ": --after takes a duration up to 60s, like 300ms or 2s (a bare number is seconds), got ",
                    args[1]
                )));
            }
        }
        Ok(2)
    }

    /// Whether --after was given.
    pub fn pauses(&self) -> bool {
        self.pause.is_some()
    }

    /// Whether the screen is to be let settle first, --wait given or not: --shot without --after.
    pub fn settles(&self) -> bool {
        self.shot.is_some() && self.pause.is_none()
    }

    /// The options against --wait (WAIT) and --json, before anything is sent.
    pub fn check(&self, ctx: &mut Ctx, wait: bool, json: bool) -> Res<()> {
        if wait && self.pauses() {
            return Err(ctx.die(cat!(
                self.cmd,
                ": --after or --wait, not both (--after is a fixed pause in place of the wait)"
            )));
        }
        if self.shot.is_none() {
            return Ok(());
        }
        if json {
            return Err(ctx.die(cat!(
                self.cmd,
                ": --shot or --json, not both (omabox shot --json after it)"
            )));
        }
        if crate::jail::in_jail() {
            ctx.parsed();
            return Err(ctx.die(cat!(
                self.cmd,
                ": --shot is not for an agent inside ai-jail yet: omabox shot after it"
            )));
        }
        Ok(())
    }

    /// A FILE that cannot be written, refused before anything is sent (the box selected).
    pub fn writable(&self, ctx: &Ctx) -> Res<()> {
        match &self.shot {
            Some(f) if !f.is_empty() => crate::shots::shot_path(ctx, f).map(drop),
            _ => Ok(()),
        }
    }

    /// --after's pause, when there is one.
    pub fn pause(&self) {
        if let Some(d) = self.pause {
            crate::sig::sleep(d);
        }
    }

    /// The shot, when asked for: its path on stdout, as `shot` says it.
    pub fn take(&self, ctx: &Ctx) -> Res<()> {
        let Some(file) = &self.shot else {
            return Ok(());
        };
        let mut words = vec![b"-b".to_vec(), ctx.name.clone()];
        if !file.is_empty() {
            words.extend([b"-o".to_vec(), file.clone()]);
        }
        crate::cmd::shot::run(&mut ctx.clone(), &words).inspect_err(|_| {
            say(cat!(
                self.cmd,
                ": the shot failed, but the input was sent: do not send it again, look with omabox shot"
            ));
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exit::Exit;

    fn w(a: &[&str]) -> Vec<Vec<u8>> {
        a.iter().map(|s| s.as_bytes().to_vec()).collect()
    }

    #[test]
    fn the_file_only_when_named_as_one() {
        let c = Ctx::new(b"keys", b"/x".to_vec());
        let shot = |a: &[&str]| {
            let mut s = ShotAfter::new("keys");
            let took = s.opt(&c, &w(a)).unwrap();
            (took, String::from_utf8(s.shot.unwrap()).unwrap())
        };
        assert_eq!(
            shot(&["--shot", "a/b.png", "Return"]),
            (2, "a/b.png".into())
        );
        assert_eq!(shot(&["--shot", "X.PNG"]), (2, "X.PNG".into()));
        for own in ["Return", "100", "Save", "--window", ".png"] {
            assert_eq!(shot(&["--shot", own]), (1, String::new()), "{own}");
        }
        assert_eq!(shot(&["--shot"]), (1, String::new()));
    }

    #[test]
    fn after_a_duration_and_not_with_wait() {
        let mut c = Ctx::new(b"click", b"/x".to_vec());
        let mut s = ShotAfter::new("click");
        for bad in ["soon", "61s", "0"] {
            let (r, said) = crate::exit::heard(|| s.opt(&c, &w(&["--after", bad])));
            assert_eq!(r, Err(Exit(2)), "{bad}");
            assert!(
                said.contains("--after takes a duration up to 60s"),
                "{said}"
            );
        }
        assert_eq!(s.opt(&c, &w(&["--shot"])), Ok(1));
        assert!(s.settles(), "--shot alone waits as --wait");
        assert_eq!(s.opt(&c, &w(&["--after", "1.5s"])), Ok(2));
        assert_eq!(s.pause, Some(Duration::from_millis(1500)));
        assert!(!s.settles());
        assert_eq!(s.check(&mut c, false, false), Ok(()));
        let (r, said) = crate::exit::heard(|| s.check(&mut c, true, false));
        assert_eq!(r, Err(Exit(2)));
        assert!(
            said.contains("click: --after or --wait, not both"),
            "{said}"
        );
        let (r, _) = crate::exit::heard(|| s.check(&mut c, false, true));
        assert_eq!(r, Err(Exit(2)), "--shot with --json");
    }
}
