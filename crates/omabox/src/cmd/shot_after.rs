//! `--shot [FILE]` and `--after DURATION` of `keys`, `click` and `press` (#640): a shot, as `shot` takes
//! it, of the window the input went to (#681; the screen where the command named none), once the input settled (as --wait waits); --after is a fixed pause in place of
//! that wait, for a window that never stops changing (a video), and alone a pause before returning.

use crate::args::optarg;
use crate::cat;
use crate::exit::{Ctx, Res, say};
use crate::num::ms_duration;
use crate::settle::Settle;
use crate::win::{box_windows, jq_r};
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
    /// --fit N beside it, as shot's.
    fit: Vec<u8>,
    /// -g beside it, as given: the picture's part too, in the coordinates the wait takes it in.
    geom: Vec<u8>,
    of: Of,
}

/// What the shot is of.
#[derive(Default)]
enum Of {
    #[default]
    Screen,
    /// A window, by its address.
    Window(Vec<u8>),
    /// A layer, as --layer named it.
    Layer(Vec<u8>),
}

impl ShotAfter {
    pub fn new(cmd: &'static str) -> ShotAfter {
        ShotAfter {
            cmd,
            shot: None,
            pause: None,
            fit: Vec::new(),
            geom: Vec::new(),
            of: Of::Screen,
        }
    }

    /// ARGS' first word, `--shot`, `--after` or `--fit`, read with its value: how many words it took.
    pub fn opt(&mut self, ctx: &Ctx, args: &[Vec<u8>]) -> Res<usize> {
        let v = args.get(1);
        if args[0] == b"--shot" {
            let file = v.filter(|v| is_file(v)).cloned();
            let took = 1 + usize::from(file.is_some());
            self.shot = Some(file.unwrap_or_default());
            return Ok(took);
        }
        optarg(ctx, &args[0], v)?;
        if args[0] == b"--fit" {
            self.fit = crate::cmd::shot::fit_arg(ctx, self.cmd, &args[1])?;
            return Ok(2);
        }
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

    /// The command's -g, G as given (empty: none), to the picture too (#681). Beside --after it has no
    /// wait to narrow: taken out of ST, where opts_check would refuse it.
    pub fn region(&mut self, g: &[u8], st: &mut Settle) {
        if self.shot.is_none() || g.is_empty() {
            return;
        }
        self.geom = g.to_vec();
        if self.pauses()
            && let Some(i) = st.args.iter().position(|a| a == b"--region")
        {
            st.args.drain(i..i + 2);
        }
    }

    /// The shot is of the window at ADDRESS, the one the input goes to (#681).
    pub fn of_window(&mut self, address: Vec<u8>) {
        self.of = Of::Window(address);
    }

    /// The shot is of the layer SEL, as --layer named it.
    pub fn of_layer(&mut self, sel: &[u8]) {
        self.of = Of::Layer(sel.to_vec());
    }

    /// Whether --shot was given.
    pub fn shoots(&self) -> bool {
        self.shot.is_some()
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
            if !self.fit.is_empty() {
                return Err(ctx.die(cat!(self.cmd, ": --fit goes with --shot")));
            }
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

    /// shot's words for what the picture is of and how big. A window or a layer the input closed is no
    /// more to be had: the screen whole, said, since the input worked and its picture was asked for.
    fn aim(&self, ctx: &Ctx) -> Vec<Vec<u8>> {
        let gone = |what: &str, a: &[u8]| {
            say(cat!(
                self.cmd,
                ": ",
                what,
                " ",
                a,
                " is gone after the input: the shot is the whole screen"
            ));
        };
        let mut w = Vec::new();
        let mut geom = !self.geom.is_empty();
        match &self.of {
            Of::Screen => {}
            Of::Window(a) => {
                let wins = box_windows(ctx, None).unwrap_or_default();
                let all = jq_r(".[].address", &wins);
                if all.split(|&c| c == b'\n').any(|x| x == a.as_slice()) {
                    w.extend([b"--window".to_vec(), a.clone()]);
                } else {
                    gone("window", a);
                    geom = false;
                }
            }
            // (its -g is the screen's coordinates, as the wait's: shot takes that alone)
            Of::Layer(_) if geom => {}
            Of::Layer(l) => {
                let there = crate::exit::muted(|| {
                    crate::hypr::hypr_json(ctx, &["layers"])
                        .and_then(|lys| crate::layer::layer_select(ctx, &lys, l))
                        .is_ok()
                });
                if there {
                    w.extend([b"--layer".to_vec(), l.clone()]);
                } else {
                    gone("layer", l);
                }
            }
        }
        if geom {
            w.extend([b"-g".to_vec(), self.geom.clone()]);
        }
        if !self.fit.is_empty() {
            w.extend([b"--fit".to_vec(), self.fit.clone()]);
        }
        w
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
        words.extend(self.aim(ctx));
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
