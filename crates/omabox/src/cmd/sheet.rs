//! `omabox sheet A.png B.png... -o OUT` (#668): PNGs already taken put side by side on one contact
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

/// A contact sheet of PICTURES (COLS a row, each at most 480 px wide, its label under it) at OUT:
/// each one's bytes copied into a folder of omabox's own and montaged there by magick as PNGs
/// (`png:`, no coder taken from a name), and the sheet put at OUT in its folder held, made and
/// renamed there: never through a link at OUT or OUT.part, never over a file that is not an image
/// (finding 749). Err: the words for why there is none.
pub fn make(pictures: Vec<Picture>, cols: usize, out: &[u8]) -> Result<Sheet, Vec<u8>> {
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
    let mut names = Vec::new();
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
        names.push(p.name);
    }
    let made = cat!(tmp, "/sheet.png");
    c.args(["-tile", &format!("{cols}x")])
        .args(["-geometry", "480x>+4+4", "-pointsize", "16"])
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
    let mut argv = Argv::new(args);
    while let Some(a) = argv.word() {
        match a.as_slice() {
            b"-o" | b"--output" => {
                let v = argv.value(ctx, a)?;
                two_files(ctx, "sheet -o", &to, v)?;
                to.clone_from(v);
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
    let (n, cols) = (files.len(), files.len().min(4));
    let sheet = make(pictures, cols, &to).map_err(die)?;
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
