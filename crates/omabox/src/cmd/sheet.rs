//! `omabox sheet A.png B.png... -o OUT [--cols N] [--fit N]` (#668, #692): PNGs already taken put side by side on one contact
//! sheet, each named under it: one picture to read in place of several (an app at several sizes, in
//! several themes or languages, a flow's steps). No box needed. look --shots' sheet is made here too.

use crate::args::{Argv, unknown_opt};
use crate::cat;
use crate::cmd::shot::on_path;
use crate::exit::{Ctx, Exit, Res, out, say};
use crate::shell;
use crate::shots::{OutFile, label_text, magick_label, open_regular, png_arg, png_size, two_files};
use std::ffi::OsStr;
use std::io::{Read, Seek};
use std::os::unix::ffi::OsStrExt;

/// The most pictures on a sheet, as record's --frames.
const MOST: usize = 100;

/// The largest picture read, in bytes.
const MAX_FILE: i64 = 256 << 20;

/// The longest side, in pixels, of a sheet that a model still reads whole: pictures are made wider than
/// their least up to it (#692).
const WHOLE: i64 = 2000;

/// The row the names take under each row of pictures (16 pt, one line), with a pixel or two over.
const NAMES: i64 = 24;

/// How wide the pictures of a sheet are, at most (none is ever enlarged).
#[derive(Clone, Copy)]
pub enum Wide {
    /// That many pixels.
    Px(i64),
    /// As wide as a sheet read whole (WHOLE) leaves them, at least that many pixels.
    Read(i64),
    /// As wide as a sheet of at most that many pixels a side leaves them (0: their own width).
    Fit(i64),
}

/// The pictures a row of a sheet of N when none was asked for: full rows before long ones, MOST at most.
pub fn cols_for(n: usize, most: usize) -> usize {
    match n {
        0..=3 => n.max(1),
        4 => 2,
        5 | 6 | 9 => 3,
        7 | 8 => 4,
        _ => most,
    }
}

/// `--cols`' value, for CMD.
pub fn cols_arg(ctx: &Ctx, cmd: &str, v: &[u8]) -> Res<usize> {
    shell::re_match("^[1-9][0-9]{0,2}$", v)
        .then(|| shell::dec(v))
        .flatten()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|&n| n <= MOST)
        .ok_or_else(|| {
            ctx.die(cat!(
                cmd,
                format!(": --cols takes the pictures a row, 1-{MOST} (1: one under another), got "),
                v
            ))
        })
}

/// The width to montage pictures of SIZES at, COLS a row with GAP px around each, for WIDE. None: no
/// room for them in the --fit asked.
pub fn width(sizes: &[(i64, i64)], cols: usize, gap: i64, wide: Wide) -> Option<i64> {
    let cols = i64::try_from(cols).unwrap_or(1).max(1);
    let rows = (i64::try_from(sizes.len()).unwrap_or(1) + cols - 1) / cols;
    let own = sizes.iter().map(|s| s.0).max().unwrap_or(1).max(1);
    // (every cell is as high as the tallest picture made)
    let fits = |w: i64, side: i64| {
        let high = sizes
            .iter()
            .map(|&(pw, ph)| (ph * w.min(pw) + pw.max(1) - 1) / pw.max(1))
            .max()
            .unwrap_or(0);
        cols * (w + 2 * gap) <= side && rows * (high + 2 * gap + NAMES) <= side
    };
    let widest = |side: i64, top: i64| {
        let (mut lo, mut hi) = (0, top);
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            if fits(mid, side) {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    };
    match wide {
        Wide::Px(w) => Some(w),
        Wide::Read(least) => Some(widest(WHOLE, own).max(least)),
        Wide::Fit(0) => Some(own),
        Wide::Fit(side) => Some(widest(side, own)).filter(|&w| w >= 16),
    }
}

/// A picture for a sheet: its name as the caller gave it, itself open, the words under it.
pub struct Picture {
    pub name: Vec<u8>,
    pub file: std::fs::File,
    pub label: Vec<u8>,
}

/// A sheet made: its path, resolved, and its size in pixels.
pub struct Sheet {
    pub path: Vec<u8>,
    pub size: (i64, i64),
}

/// A contact sheet of PICTURES (COLS a row, each at most WIDE, its label under it) at OUT:
/// each one's bytes copied into a folder of omabox's own and montaged there by magick as PNGs
/// (`png:`, no coder taken from a name), and the sheet put at OUT in its folder held, made and
/// renamed there: never through a link at OUT or OUT.part, never over a file that is not an image
/// (finding 749). Err: the words for why there is none.
pub fn make(pictures: Vec<Picture>, cols: usize, wide: Wide, out: &[u8]) -> Result<Sheet, Vec<u8>> {
    let to = OutFile::at(out, true)?;
    let magick = || b"ImageMagick's magick montage".to_vec();
    let Some((tmp, _gone)) = crate::trap::made(|| {
        let (_, tmp) = shell::mktemp_args(&[b"-d"]).ok()?;
        let t = tmp.clone();
        let g = crate::trap::on_exit(move || {
            let _ = std::fs::remove_dir_all(shell::path(&t));
        });
        Some((tmp, g))
    }) else {
        return Err(magick());
    };
    let copy = |n: usize| cat!(tmp, "/", (n + 1).to_string(), ".png");
    let mut c = crate::sig::command("magick");
    c.arg("montage");
    let font = crate::grid::font("sans");
    if !font.is_empty() {
        c.arg("-font").arg(OsStr::from_bytes(&font));
    }
    let (mut names, mut sizes) = (Vec::new(), Vec::new());
    for (n, mut p) in pictures.into_iter().enumerate() {
        let mut head = [0u8; 8];
        if p.file.read_exact(&mut head).is_err() || head != *b"\x89PNG\r\n\x1a\n" {
            return Err(cat!(p.name, " is not a PNG"));
        }
        let most = u64::try_from(MAX_FILE).unwrap_or(0);
        p.file
            .rewind()
            .and_then(|()| std::fs::File::create_new(shell::path(&copy(n))))
            .and_then(|mut dst| std::io::copy(&mut p.file.take(most), &mut dst))
            .map_err(|e| cat!("cannot copy ", p.name, ": ", crate::shots::why(&e)))?;
        // (before its picture: magick puts a label only on what it reads after it, #672)
        c.arg("-label")
            .arg(OsStr::from_bytes(&magick_label(&p.label)))
            .arg(OsStr::from_bytes(&png_arg(&copy(n))));
        sizes.extend(png_size(&copy(n)));
        names.push(p.name);
    }
    let Some(w) = width(&sizes, cols, 4, wide) else {
        return Err(no_room(names.len(), wide));
    };
    let made = cat!(tmp, "/sheet.png");
    c.args(["-tile", &format!("{cols}x")])
        .args(["-geometry", &format!("{w}x>+4+4"), "-pointsize", "16"])
        .args(["-background", "white", "-alpha", "off", "-depth", "8"])
        .arg(OsStr::from_bytes(&png_arg(&made)))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null());
    let (rc, err) = crate::sig::run_stderr(c).map_err(|_| magick())?;
    if rc != 0 {
        // (magick names the copy it stopped at: said as the caller's picture)
        let at = |n: usize| {
            let f = copy(n);
            err.split(|&c| c == b'\n')
                .any(|l| crate::exit::contains(l, b" @ error/") && crate::exit::contains(l, &f))
        };
        return Err(match names.iter().enumerate().find(|(n, _)| at(*n)) {
            Some((_, name)) => cat!(name, " is damaged: magick cannot read it whole"),
            None => magick(),
        });
    }
    let mut f = open_regular(&made).ok_or_else(magick)?;
    let size = png_size(&made).ok_or_else(magick)?;
    to.put(&mut f)?;
    Ok(Sheet {
        path: to.path(),
        size,
    })
}

/// Why there is no sheet of N pictures in the --fit asked.
fn no_room(n: usize, wide: Wide) -> Vec<u8> {
    let side = if let Wide::Fit(s) = wide { s } else { WHOLE };
    format!("--fit {side} leaves no room for {n} pictures: a larger one, or other --cols")
        .into_bytes()
}

/// The words under each of FILES: its place in the row, and its name, or its path where another has
/// that name too (`dark/home.png`, `light/home.png`). The place, so that a name in a script the font
/// has not (drawn as nothing) still leaves something to go by.
fn labels(files: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let names: Vec<_> = files.iter().map(|f| shell::basename(f)).collect();
    files
        .iter()
        .zip(&names)
        .enumerate()
        .map(|(n, (f, name))| {
            let twice = names.iter().filter(|x| *x == name).count() > 1;
            let text = label_text(if twice { f } else { name });
            cat!((n + 1).to_string(), ": ", text)
        })
        .collect()
}

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let (mut files, mut to): (Vec<Vec<u8>>, Vec<u8>) = (Vec::new(), Vec::new());
    let (mut cols, mut wide) = (None, Wide::Read(480));
    let mut argv = Argv::new(args);
    while let Some(a) = argv.word() {
        match a.as_slice() {
            b"-o" | b"--output" => {
                let v = argv.value(ctx, a)?;
                two_files(ctx, "sheet -o", &to, v)?;
                to.clone_from(v);
            }
            b"--cols" => cols = Some(cols_arg(ctx, "sheet", argv.value(ctx, a)?)?),
            b"--fit" => {
                let v = crate::cmd::shot::fit_arg(ctx, "sheet", argv.value(ctx, a)?)?;
                wide = Wide::Fit(shell::dec(&v).unwrap_or(0));
            }
            b"-b" | b"--box" => {
                say("sheet takes no -b: it is not about one box");
                return Err(Exit(2));
            }
            b"--" => {
                files.extend_from_slice(argv.rest());
                break;
            }
            w if w.starts_with(b"-") => return Err(unknown_opt(ctx, "sheet", a)),
            _ => files.push(a.clone()),
        }
    }
    if files.is_empty() {
        return Err(
            ctx.die("sheet: the PNGs to put on it, like: omabox sheet a.png b.png -o all.png")
        );
    }
    if files.len() > MOST {
        return Err(ctx.die(format!("sheet: {MOST} PNGs at most, got {}", files.len())));
    }
    if to.is_empty() {
        return Err(ctx.die("sheet: -o OUT.png, where the sheet goes"));
    }
    ctx.parsed();
    if !on_path("magick") {
        return Err(
            ctx.die("sheet needs ImageMagick's magick (package imagemagick, part of Omarchy)")
        );
    }
    let die = |m: Vec<u8>| ctx.die(cat!("sheet: ", m));
    let over = std::fs::metadata(shell::path(&to)).ok();
    let mut pictures = Vec::new();
    for (name, label) in files.iter().zip(labels(&files)) {
        // (read as record sheet's video is: through no link a box could have planted)
        let (file, _, _) = super::record_sheet::open_video(name, i64::MAX).map_err(die)?;
        let m = file
            .metadata()
            .map_err(|e| die(cat!("cannot read ", name, ": ", crate::shots::why(&e))))?;
        if i64::try_from(m.len()).unwrap_or(i64::MAX) > MAX_FILE {
            return Err(die(cat!(name, " is over 256 MiB")));
        }
        use std::os::unix::fs::MetadataExt;
        if over
            .as_ref()
            .is_some_and(|o| o.dev() == m.dev() && o.ino() == m.ino())
        {
            return Err(die(cat!(
                "-o ",
                to,
                " is one of the pictures: the sheet would replace it (name a new path)"
            )));
        }
        pictures.push(Picture {
            name: name.clone(),
            file,
            label,
        });
    }
    let n = files.len();
    let cols = cols.unwrap_or(cols_for(n, 4)).min(n);
    let sheet = make(pictures, cols, wide, &to).map_err(die)?;
    let (w, h) = sheet.size;
    say(format!(
        "sheet: {n} picture{}, {cols} a row, {w}x{h}",
        if n == 1 { "" } else { "s" }
    ));
    out(cat!(sheet.path, "\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn few_pictures_are_wide_and_the_sheet_read_whole() {
        let w = |n: usize, s, cols, wide| width(&vec![s; n], cols, 4, wide);
        let win = (1600, 1040);
        // The sides of the sheet they make.
        let side = |n: usize, s: (i64, i64), cols: usize, w: i64| {
            let rows = n.div_ceil(cols) as i64;
            (cols as i64 * (w + 8)).max(rows * (s.1 * w.min(s.0) / s.0 + 8 + NAMES))
        };
        assert_eq!(w(2, win, 2, Wide::Read(480)), Some(992));
        assert_eq!(w(1, win, 1, Wide::Read(480)), Some(1600), "never enlarged");
        let six = w(6, win, 3, Wide::Read(480)).unwrap();
        assert_eq!(six, 658);
        let stacked = w(2, win, 1, Wide::Read(480)).unwrap();
        assert!(
            (1480..=1500).contains(&stacked),
            "its height bound: {stacked}"
        );
        assert!(side(2, win, 1, stacked) <= 2000);
        assert_eq!(
            w(100, win, 4, Wide::Read(480)),
            Some(480),
            "no less than before"
        );
        assert_eq!(w(2, win, 2, Wide::Fit(1000)), Some(492));
        assert!(side(6, win, 1, w(6, win, 1, Wide::Fit(1000)).unwrap()) <= 1000);
        assert_eq!(w(2, win, 2, Wide::Fit(0)), Some(1600));
        assert_eq!(w(100, win, 1, Wide::Fit(500)), None);
        assert_eq!(w(3, win, 3, Wide::Px(480)), Some(480));
        let cols: Vec<_> = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
            .map(|n| cols_for(n, 4))
            .into();
        assert_eq!(cols, [1, 2, 3, 2, 3, 3, 4, 4, 3, 4]);
    }

    #[test]
    fn labels_say_which_picture() {
        let l = |f: &[&str]| {
            labels(&f.iter().map(|x| x.as_bytes().to_vec()).collect::<Vec<_>>())
                .into_iter()
                .map(|x| String::from_utf8(x).unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(l(&["/x/a.png", "b.png"]), ["1: a", "2: b"]);
        assert_eq!(
            l(&["dark/home.png", "light/home.png", "x/b.png"]),
            ["1: dark/home", "2: light/home", "3: b"]
        );
    }
}
