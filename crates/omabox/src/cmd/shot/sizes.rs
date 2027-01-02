//! shot --sizes WxH,WxH... (#675, finding 997): one window at several sizes, each set, waited for until
//! still and shot into a folder, --sheet all of them on one sheet; then the window as it was: its size,
//! its place, floating or in its tile, fullscreen, on every end of the command, a signal included.

use super::*;
use crate::cmd::scene::eval;
use crate::cmd::sheet::{Picture, Wide, cols_for, make};
use crate::cmd::window::{Act, apply, lua_head, parse_size, unmet};
use crate::settle::try_poll;
use serde_json::Value;
use std::sync::Mutex;

/// The most sizes of one call.
const MOST: usize = 24;

/// --sizes' value: WxH's with commas between, none twice (each names its file).
pub(super) fn sizes_arg(ctx: &Ctx, v: &[u8]) -> Res<Vec<(u32, u32)>> {
    let mut l: Vec<(u32, u32)> = Vec::new();
    for s in v.split(|&c| c == b',') {
        let Some(wh) = parse_size(s) else {
            return Err(ctx.die(cat!(
                "shot: --sizes takes WxH in layout pixels with commas between, like 1280x800,700x900, got ",
                v
            )));
        };
        if l.contains(&wh) {
            return Err(ctx.die(cat!("shot: --sizes names ", s, " twice")));
        }
        l.push(wh);
    }
    if l.len() > MOST {
        return Err(ctx.die(format!(
            "shot: --sizes takes {MOST} sizes at most, got {}",
            l.len()
        )));
    }
    Ok(l)
}

/// The window as it was before its sizes.
struct Was {
    addr: String,
    stable: Value,
    floating: bool,
    at: (i64, i64),
    size: (i64, i64),
    /// Hyprland's `fullscreen`: 0 none, 1 maximized, 2 fullscreen.
    full: i64,
    /// What its app is told of it, the same way.
    client: i64,
}

fn pair(c: &Value, k: &str) -> (i64, i64) {
    let n = |i: usize| c[k].get(i).and_then(Value::as_i64).unwrap_or(0);
    (n(0), n(1))
}

impl Was {
    fn of(c: &Value) -> Was {
        Was {
            addr: c["address"].as_str().unwrap_or_default().to_string(),
            stable: c["stableId"].clone(),
            floating: c["floating"].as_bool().unwrap_or(false),
            at: pair(c, "at"),
            size: pair(c, "size"),
            full: c["fullscreen"].as_i64().unwrap_or(0),
            client: c["fullscreenClient"].as_i64().unwrap_or(0),
        }
    }

    /// C is that window, in the state it was.
    fn again(&self, c: &Value) -> bool {
        let now = Was::of(c);
        (now.floating, now.at, now.size, now.full) == (self.floating, self.at, self.size, self.full)
    }

    /// The window among CS, when it is still there (an address is reused, a stableId never).
    fn find<'a>(&self, cs: &'a [Value]) -> Option<&'a Value> {
        cs.iter()
            .find(|c| c["address"] == self.addr.as_str() && c["stableId"] == self.stable)
    }

    /// The Lua that puts it back (its fullscreen apart): in its place and size, or tiled and swapped with PLACE, the window
    /// that kept its tile.
    fn back_lua(&self, place: Option<&str>) -> Vec<u8> {
        let mut l = lua_head(self.addr.as_bytes());
        let d = |x: String, what: &str| {
            format!("d(hl.dsp.window.{what}({{ {x} }}), 'hl.dsp.window.{what}')\n")
        };
        if self.floating {
            let ((x, y), (w, h)) = (self.at, self.size);
            l.extend(d(format!("window = w, x = {w}, y = {h}"), "resize").into_bytes());
            l.extend(d(format!("x = {x}, y = {y}, window = w"), "move").into_bytes());
        } else {
            l.extend(d("action = 'disable', window = w".into(), "float").into_bytes());
            if let Some(p) = place {
                l.extend(d(format!("window = w, target = 'address:{p}'"), "swap").into_bytes());
            }
        }
        l
    }
}

/// The Lua that gives the window at ADDR Hyprland's fullscreen states (MODE its own, CLIENT what its app is
/// told). Not `fullscreen`'s set: that takes every other window of the workspace out of its own.
fn full_lua(addr: &str, mode: i64, client: i64) -> Vec<u8> {
    cat!(
        lua_head(addr.as_bytes()),
        format!(
            "d(hl.dsp.window.fullscreen_state({{ internal = {mode}, client = {client}, window = w }}), 'hl.dsp.window.fullscreen_state')"
        )
    )
}

/// The window that keeps a tiled one's place (`omabox-burst place`): it ends when its stdin closes, so
/// with this omabox however that ends.
struct Place {
    addr: String,
    stdin: OwnedFd,
}

/// What the way back needs beside WAS: the placeholder, and the windows beside that were fullscreen or
/// maximized (a window opened under it, or swapped, takes it out of that).
#[derive(Default)]
struct Held {
    place: Option<Place>,
    full: Vec<Was>,
    /// The workspace's tiled windows as they were.
    tiles: Vec<Was>,
}

/// The two windows to swap so that one more of TILES is where it was, given CS; None: each is, or the
/// tiles are others now.
fn misplaced(tiles: &[Was], cs: &[Value]) -> Option<(String, String)> {
    let here = |c: &Value| (pair(c, "at"), pair(c, "size"));
    tiles.iter().find_map(|t| {
        let now = t.find(cs)?;
        if here(now) == (t.at, t.size) {
            return None;
        }
        let other = tiles
            .iter()
            .find(|o| o.addr != t.addr && o.find(cs).is_some_and(|c| here(c) == (t.at, t.size)))?;
        Some((t.addr.clone(), other.addr.clone()))
    })
}

fn clients(ctx: &Ctx) -> Res<Vec<Value>> {
    let v: Value = serde_json::from_slice(&hypr_json(ctx, &["clients"])?).unwrap_or(Value::Null);
    Ok(v.as_array().cloned().unwrap_or_default())
}

/// A placeholder opened on W's workspace and swapped into its tile; None where that cannot be (a box
/// started by an omabox without it, a Hyprland that refuses): W floats all the same, and its tile may
/// not be the one it goes back to.
fn hold_place(ctx: &Ctx, w: &Value) -> Res<Option<Place>> {
    let Ok((r, stdin)) = crate::exec::pipe() else {
        return Ok(None);
    };
    let title = format!("omabox-place-{}", std::process::id());
    let over = Arc::new(AtomicBool::new(false));
    let (c, t, o) = (ctx.clone(), title.clone(), over.clone());
    std::thread::spawn(move || {
        let a = [
            BOX_BURST.as_bytes().to_vec(),
            b"place".to_vec(),
            t.into_bytes(),
        ];
        crate::exec::on_box_bg(&c, &a, crate::exec::In::Fd(r), Out::Null, ErrTo::Null, None);
        o.store(true, Ordering::SeqCst);
    });
    let addr = try_poll(
        Duration::from_millis(30),
        Duration::from_secs(5),
        || -> Res<_> {
            if over.load(Ordering::SeqCst) {
                return Ok(Some(None));
            }
            Ok(clients(ctx)?
                .iter()
                .find(|c| c["title"] == title.as_str() && c["mapped"] == true)
                .map(|c| c["address"].as_str().map(str::to_string)))
        },
    )?
    .flatten();
    let Some(addr) = addr else {
        return Ok(None);
    };
    let ws = match w["workspace"]["id"].as_i64() {
        Some(n) if n > 0 => n.to_string(),
        _ => w["workspace"]["name"]
            .as_str()
            .unwrap_or_default()
            .replace(['\'', '\\'], ""),
    };
    let chunk = cat!(
        lua_head(addr.as_bytes()),
        format!(
            "d(hl.dsp.window.float({{ action = 'disable', window = w }}), 'hl.dsp.window.float')\nd(hl.dsp.window.move({{ workspace = '{ws}', follow = false, window = w }}), 'hl.dsp.window.move')\nd(hl.dsp.window.swap({{ window = w, target = 'address:{}' }}), 'hl.dsp.window.swap')",
            w["address"].as_str().unwrap_or_default()
        )
    );
    Ok(eval(ctx, chunk)?.is_ok().then_some(Place { addr, stdin }))
}

/// The window WAS put back, the placeholder gone, the focus on the window that had it. Nothing when the
/// window is no more.
fn put_back(ctx: &Ctx, was: &Was, held: Held, active: &[u8]) -> Res<()> {
    let Held { place, full, tiles } = held;
    let cs = clients(ctx)?;
    let there = was.find(&cs).is_some();
    let mut why = None;
    if there {
        why = eval(ctx, was.back_lua(place.as_ref().map(|p| p.addr.as_str())))?.err();
    }
    if let Some(Place { addr, stdin }) = place {
        drop(stdin);
        try_poll(
            Duration::from_millis(30),
            Duration::from_secs(3),
            || -> Res<_> {
                Ok((!clients(ctx)?.iter().any(|c| c["address"] == addr.as_str())).then_some(()))
            },
        )?;
    }
    // A layout that gives a new window the first place (master) moved the others round: swapped back.
    for _ in 0..tiles.len() {
        let Some((a, b)) = misplaced(&tiles, &clients(ctx)?) else {
            break;
        };
        let chunk = cat!(
            lua_head(a.as_bytes()),
            format!(
                "d(hl.dsp.window.swap({{ window = w, target = 'address:{b}' }}), 'hl.dsp.window.swap')"
            )
        );
        if eval(ctx, chunk)?.is_err() {
            break;
        }
    }
    // (before any is fullscreen again: a focus under one of those goes to it)
    crate::cmd::scene::refocus(ctx, active, &clients(ctx)?)?;
    for f in full.iter().chain(Some(was)) {
        if f.full != 0 && f.find(&clients(ctx)?).is_some() {
            why = eval(ctx, full_lua(&f.addr, f.full, f.client))?
                .err()
                .or(why);
        }
    }
    if !there {
        return Ok(());
    }
    let back = try_poll(
        Duration::from_millis(50),
        Duration::from_secs(2),
        || -> Res<_> {
            Ok(was
                .find(&clients(ctx)?)
                .is_none_or(|c| was.again(c))
                .then_some(()))
        },
    )?;
    if back.is_none() || why.is_some() {
        say(cat!(
            "shot --sizes: the window did not go back to where it was (",
            if was.floating { "floating" } else { "tiled" },
            format!(
                " at {},{} {}x{})",
                was.at.0, was.at.1, was.size.0, was.size.1
            ),
            why.map_or(Vec::new(), |w| cat!(": ", w))
        ));
    }
    Ok(())
}

/// The folder for the shots: -o's, made when missing, or a new one.
fn folder(ctx: &Ctx, out: &[u8]) -> Res<Vec<u8>> {
    if out.is_empty() {
        return new_folder(ctx, "sizes");
    }
    let p = shell::path(out);
    if p.exists() && !p.is_dir() {
        return Err(ctx.die(cat!(
            "shot --sizes: ",
            out,
            " is a file; -o names a folder for the shots"
        )));
    }
    if !crate::shots::mkdir_p(out) {
        return Err(ctx.die(cat!("shot --sizes: cannot make ", out)));
    }
    crate::shots::real_or_end(ctx, out)
}

/// shot --sizes: O as parse read it.
pub(super) fn sizes_run(ctx: &mut Ctx, o: &Opts) -> Res<()> {
    if in_jail() || !o.tofd.is_empty() {
        return Err(ctx.die(
            "shot --sizes: not for a jailed agent yet (its shots would each need a file of the jail's): omabox window --size, then shot, for each",
        ));
    }
    if o.sheet && !on_path("magick") {
        return Err(ctx.die(
            "shot: --sheet needs ImageMagick's magick (package imagemagick, part of Omarchy)",
        ));
    }
    select_box(ctx, &o.name)?;
    need_box(ctx)?;
    shell_note(ctx)?;
    // (it moves a window, as `window` does: not while the box is the user's)
    crate::lend::refuse_input(ctx)?;
    let w = win_select(ctx, &box_windows(ctx, None)?, &o.sels)?;
    crate::win::win_not_stopped(ctx, "shot", &w)?;
    let addr = jq_r(".address", &w);
    let cs = clients(ctx)?;
    let Some(c) = cs
        .iter()
        .find(|c| c["address"].as_str().map(str::as_bytes) == Some(addr.as_slice()))
    else {
        return Err(ctx.die(cat!(
            "shot --sizes: window ",
            win_desc(&w),
            " closed meanwhile"
        )));
    };
    if c["grouped"].as_array().is_some_and(|g| !g.is_empty()) {
        return Err(ctx.die(cat!(
            "shot --sizes: window ",
            win_desc(&w),
            " is in a group (tabs), which would take the sizes with it: take it out first"
        )));
    }
    let dir = folder(ctx, &o.out)?;
    let files: Vec<Vec<u8>> = o
        .sizes
        .iter()
        .map(|(w, h)| cat!(dir, format!("/{w}x{h}.png")))
        .collect();
    let sheet = cat!(dir, "/sheet.png");
    for f in files.iter().chain(o.sheet.then_some(&sheet)) {
        if let Some(m) = crate::shots::overwrite_refusal(f) {
            return Err(ctx.die(cat!("shot --sizes: ", m)));
        }
    }
    let was = Arc::new(Was::of(c));
    let active = jq_r(
        crate::jqprog::ACTIVE_ADDR_JQ,
        &hypr_json(ctx, &["activewindow"])?,
    );
    // The way back armed before anything changes; the placeholder opened and put in it as one step.
    let held: Arc<Mutex<Held>> = Arc::new(Mutex::new(Held::default()));
    let back = {
        let (c, was, held) = (ctx.clone(), was.clone(), held.clone());
        crate::trap::on_exit(move || {
            let h = held.lock().map(|mut h| std::mem::take(&mut *h));
            let _ = put_back(&c, &was, h.unwrap_or_default(), &active);
        })
    };
    if was.full != 0 {
        let act = if was.full == 1 {
            Act::Maximize(false)
        } else {
            Act::Fullscreen(false)
        };
        if let Some(m) = unmet(act, &apply(ctx, &w, &addr, act, true)?) {
            say(m);
            return Err(Exit(1));
        }
    }
    let beside: Vec<&Value> = cs
        .iter()
        .filter(|x| {
            x["address"] != c["address"]
                && x["workspace"]["id"] == c["workspace"]["id"]
                && x["mapped"] == true
        })
        .collect();
    if !was.floating && beside.iter().any(|x| x["floating"] == false) {
        let kept = crate::trap::made(|| -> Res<bool> {
            // (each in the way back before it is changed)
            for f in beside.iter().map(|x| Was::of(x)).filter(|f| f.full != 0) {
                let unset = full_lua(&f.addr, 0, 0);
                if let Ok(mut h) = held.lock() {
                    h.full.push(f);
                }
                let _ = eval(ctx, unset)?;
            }
            // The tiles, each window in its own now.
            let on =
                |x: &Value| x["workspace"]["id"] == c["workspace"]["id"] && x["floating"] == false;
            let tiles = clients(ctx)?
                .iter()
                .filter(|x| on(x))
                .map(Was::of)
                .collect();
            if let Ok(mut h) = held.lock() {
                h.tiles = tiles;
            }
            let p = hold_place(ctx, c)?;
            let kept = p.is_some();
            if let Ok(mut h) = held.lock() {
                h.place = p;
            }
            Ok(kept)
        })?;
        if !kept {
            say(
                "shot --sizes: nothing could keep the window's tile: the windows beside it may end in another order (a box started by an older omabox? down, then up again)",
            );
        }
    }
    let mut pictures = Vec::new();
    for (&(wd, ht), f) in o.sizes.iter().zip(&files) {
        let asked = format!("{wd}x{ht}");
        let at = |e: Exit| {
            let there = clients(ctx).map_or(true, |cs| was.find(&cs).is_some());
            say(cat!(
                "shot --sizes: stopped at ",
                asked,
                if there {
                    b"; the window goes back as it was".to_vec()
                } else {
                    cat!(
                        ": window ",
                        win_desc(&w),
                        " went away (its app's words: omabox log -b ",
                        ctx.name,
                        " run)"
                    )
                }
            ));
            e
        };
        let act = Act::Size(wd, ht);
        let now = apply(ctx, &w, &addr, act, true).map_err(at)?;
        if let Some(m) = unmet(act, &now) {
            say(m);
            return Err(at(Exit(1)));
        }
        let took = jq_r(crate::jqprog::WIN_SIZE_JQ, &now);
        let mut c = crate::sig::omabox_cmd();
        c.args(["wait", "-b"])
            .arg(std::ffi::OsStr::from_bytes(&ctx.name))
            .args(["--timeout", "5s", "still", "--window"])
            .arg(std::ffi::OsStr::from_bytes(&addr))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null());
        let moving = matches!(crate::sig::run_stderr(c), Ok((124, _)));
        let mut words: Vec<Vec<u8>> = vec![
            b"-b".to_vec(),
            ctx.name.clone(),
            b"--window".to_vec(),
            addr.clone(),
            b"-o".to_vec(),
            f.clone(),
        ];
        if o.fit_given {
            let fit = if o.fit.is_empty() {
                b"0".to_vec()
            } else {
                o.fit.clone()
            };
            words.extend([b"--fit".to_vec(), fit]);
        }
        run_as(&mut ctx.clone(), &words, true).map_err(at)?;
        out(cat!(f, " ", took, "\n"))?;
        let label = if took == asked.as_bytes() {
            took.clone()
        } else {
            say(cat!(
                "shot --sizes: asked for ",
                asked,
                ", the window took ",
                took,
                ": its app's smallest or largest size"
            ));
            cat!(took, " (asked ", asked, ")")
        };
        if moving {
            say(cat!(
                "shot --sizes: still changing after 5s at ",
                took,
                ": the shot is of a moving window"
            ));
        }
        pictures.push((f.clone(), label));
    }
    drop(back);
    if o.sheet {
        let mut l = Vec::new();
        for (f, label) in pictures {
            let file = crate::shots::open_regular(&f)
                .ok_or_else(|| ctx.die(cat!("shot --sizes: cannot read ", f)))?;
            l.push(Picture {
                name: f,
                file,
                label,
            });
        }
        let n = l.len();
        let cols = o.cols.unwrap_or(cols_for(n, 4)).min(n);
        let s = make(l, cols, Wide::Read(480), &sheet)
            .map_err(|m| ctx.die(cat!("shot --sizes: the sheet: ", m)))?;
        out(cat!(s.path, "\n"))?;
    }
    say(cat!(
        "window ",
        win_desc(&w),
        " at ",
        n(i64::try_from(o.sizes.len()).unwrap_or(0)),
        if o.sizes.len() == 1 {
            " size"
        } else {
            " sizes"
        },
        ", now back at ",
        format!("{}x{}", was.size.0, was.size.1),
        "; in ",
        dir
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sizes_read() {
        let c = Ctx::new(b"shot", b"/x".to_vec());
        assert_eq!(
            sizes_arg(&c, b"1280x800,7x9"),
            Ok(vec![(1280, 800), (7, 9)])
        );
        for bad in ["", "1280", "1280x800,", "0x5", "9x9,9x9", "9x9 8x8"] {
            let (r, _) = crate::exit::heard(|| sizes_arg(&c, bad.as_bytes()));
            assert_eq!(r, Err(Exit(2)), "{bad}");
        }
    }

    #[test]
    fn the_way_back() {
        let c = json!({"address": "0xa", "stableId": "7", "floating": true, "at": [5, 6], "size": [70, 80], "fullscreen": 0});
        let w = Was::of(&c);
        assert!(w.again(&c));
        let l = String::from_utf8(w.back_lua(None)).unwrap();
        assert!(l.contains("resize({ window = w, x = 70, y = 80 })"), "{l}");
        assert!(l.contains("move({ x = 5, y = 6, window = w })"), "{l}");
        assert!(!l.contains("float(") && !l.contains("fullscreen("), "{l}");
        let mut t = c.clone();
        (t["floating"], t["fullscreen"]) = (json!(false), json!(1));
        assert!(!w.again(&t));
        let l = String::from_utf8(Was::of(&t).back_lua(Some("0xb"))).unwrap();
        let at = |s: &str| l.find(s).unwrap_or_else(|| panic!("{s} in {l}"));
        assert!(
            at("float({ action = 'disable'") < at("swap({ window = w, target = 'address:0xb' })")
        );
        let reused = json!({"address": "0xa", "stableId": "8"});
        assert!(w.find(&[reused]).is_none());
    }

    #[test]
    fn tiles_moved_round() {
        let c = |a: &str, x: i64| json!({"address": a, "stableId": a, "floating": false, "at": [x, 0], "size": [9, 9], "fullscreen": 0});
        let was: Vec<Was> = [c("a", 0), c("b", 10), c("c", 20)]
            .iter()
            .map(Was::of)
            .collect();
        assert_eq!(misplaced(&was, &[c("a", 0), c("b", 10), c("c", 20)]), None);
        let pair = misplaced(&was, &[c("a", 10), c("b", 20), c("c", 0)]);
        assert_eq!(pair, Some(("a".into(), "c".into())));
        assert_eq!(
            misplaced(&was, &[c("a", 0), c("b", 11), c("c", 20)]),
            None,
            "other tiles"
        );
    }
}
