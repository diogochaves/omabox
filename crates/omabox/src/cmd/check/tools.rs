//! Check's tools: magick, share/check.py, and the shell's ways with words, lines and files.

use super::*;

// --- tools ------------------------------------------------------------------------------------------

pub(super) fn w<A: AsRef<[u8]>>(v: &[A]) -> Vec<Vec<u8>> {
    v.iter().map(|s| s.as_ref().to_vec()).collect()
}

/// CHECK_PY: the checkout's share/check.py (a #[test]'s binary has no checkout: the source tree's).
fn check_py() -> Vec<u8> {
    #[cfg(test)]
    return concat!(env!("CARGO_MANIFEST_DIR"), "/../../share/check.py")
        .as_bytes()
        .to_vec();
    #[cfg(not(test))]
    shell::bytes(&crate::root().join("share/check.py")).to_vec()
}

/// `magick ARGS... 2>/dev/null`: its status and stdout. Every file in ARGS goes as `png_arg`'s.
pub(super) fn magick(args: &[Vec<u8>]) -> jq::Ran {
    jq::tool("magick", args, None, jq::Err::Null)
}

/// `$(magick identify -format FMT FILE 2>/dev/null)`.
pub(super) fn identify(fmt: &str, f: &[u8]) -> Option<Vec<u8>> {
    let r = magick(&w(&[
        b"identify".as_slice(),
        b"-format",
        fmt.as_bytes(),
        &png_arg(f),
    ]));
    r.ok().then(|| r.text())
}

/// `/usr/bin/python3 -I $CHECK_PY ARGS...`, INPUT its stdin as given (None: the caller's), its
/// stderr the caller's (or none).
pub(super) fn py(args: &[Vec<u8>], input: Option<&[u8]>, err_null: bool) -> jq::Ran {
    let mut a = vec![b"-I".to_vec(), check_py()];
    a.extend(args.iter().cloned());
    let mut c = crate::sig::command("/usr/bin/python3");
    c.args(a.iter().map(|x| OsStr::from_bytes(x)));
    c.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::inherit()
    });
    c.stdout(Stdio::piped());
    c.stderr(if err_null {
        Stdio::null()
    } else {
        Stdio::inherit()
    });
    // (a foreground child, sig::run_child: fed, read, its end recorded)
    let ran = crate::sig::run_child(c, false, |child| {
        let feeder = match (input, child.stdin.take()) {
            (Some(i), Some(si)) => Some(crate::exec::feed(si.into(), i.to_vec())),
            _ => None,
        };
        let out = child
            .stdout
            .take()
            .map(|s| crate::exec::read_all(s.into(), None))
            .unwrap_or_default();
        if let Some(f) = feeder {
            let _ = f.join();
        }
        out
    });
    match ran {
        Ok((out, (rc, _))) => jq::Ran { rc, out },
        Err(e) => {
            let (rc, said) = py_not_run(&e);
            if !err_null {
                let _ = std::io::stderr().write_all(&said);
            }
            jq::Ran {
                rc,
                out: Vec::new(),
            }
        }
    }
}

/// Why /usr/bin/python3 did not start, in omabox's words, and the shell's code for it: 127 not there,
/// 126 there but not runnable (finding 441's rule; bash said "/usr/bin/python3: No such file or
/// directory" whatever the cause).
pub(super) fn py_not_run(e: &std::io::Error) -> (i32, Vec<u8>) {
    let code = e.raw_os_error().unwrap_or(libc::EIO);
    // SAFETY: strerror's string for a valid errno, read at once.
    let why = unsafe {
        std::ffi::CStr::from_ptr(libc::strerror(code))
            .to_string_lossy()
            .into_owned()
    };
    let rc = if code == libc::ENOENT { 127 } else { 126 };
    (
        rc,
        cat!("omabox: check: cannot run /usr/bin/python3: ", why, "\n"),
    )
}

/// `<<<"$V"`: V and a newline.
pub(super) fn here(v: &[u8]) -> Vec<u8> {
    cat!(v, "\n")
}

/// `$(grep -v '^specks ' <<<"$RES" || true)` and `$(sed -n 's/^specks //p' <<<"$RES")`.
pub(super) fn split_specks(res: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let (mut regs, mut sp): (Vec<&[u8]>, Vec<&[u8]>) = (Vec::new(), Vec::new());
    for l in res.split(|&c| c == b'\n') {
        match l.strip_prefix(b"specks ") {
            Some(s) => sp.push(s),
            None => regs.push(l),
        }
    }
    (strip_nl(&regs.join(&b'\n')), strip_nl(&sp.join(&b'\n')))
}

/// `${V% *}`: V less its last space and what follows (V when it has none).
pub(super) fn pct_sp(v: &[u8]) -> &[u8] {
    v.iter().rposition(|&c| c == b' ').map_or(v, |i| &v[..i])
}

/// `${V##* }`: what follows V's last space (V when it has none).
pub(super) fn hash2_sp(v: &[u8]) -> &[u8] {
    v.iter()
        .rposition(|&c| c == b' ')
        .map_or(v, |i| &v[i + 1..])
}

/// `${V#* }`: what follows V's first space (V when it has none).
pub(super) fn hash_sp(v: &[u8]) -> &[u8] {
    v.iter().position(|&c| c == b' ').map_or(v, |i| &v[i + 1..])
}

/// Lines of V as `while IFS= read -r l; ... done <<<"$V"` reads them (one empty line for an empty V).
pub(super) fn lines(v: &[u8]) -> Vec<&[u8]> {
    v.split(|&c| c == b'\n').collect()
}

/// A file's lines as `while read ... done < FILE` reads them: a last line without its newline too;
/// none when the file cannot be read.
pub(super) fn file_lines(p: &[u8]) -> Vec<Vec<u8>> {
    let Ok(d) = std::fs::read(shell::path(p)) else {
        return Vec::new();
    };
    let mut v: Vec<Vec<u8>> = d.split(|&c| c == b'\n').map(<[u8]>::to_vec).collect();
    if v.last().is_some_and(Vec::is_empty) {
        v.pop();
    }
    v
}

/// `grep -q RE FILE` for an RE that is a fixed start of a line.
pub(super) fn has_line_starting(p: &[u8], lead: &[u8]) -> bool {
    file_lines(p).iter().any(|l| l.starts_with(lead))
}

/// `$(grep -c '^LEAD' FILE || true)`.
pub(super) fn count_starting(p: &[u8], lead: &[u8]) -> usize {
    file_lines(p).iter().filter(|l| l.starts_with(lead)).count()
}

/// The sum of WORDS (decimal, 0 for an empty one); None, said, at the first that is no number
/// (finding 448: bash's arithmetic ended there in its own words, at an 08).
pub(super) fn arith(words: &[&[u8]]) -> Option<i64> {
    let mut t = 0i64;
    for v in words {
        if v.is_empty() {
            continue;
        }
        match dec(v) {
            Some(n) => t = t.saturating_add(n),
            None => {
                crate::exit::say(cat!("check: cannot read '", v, "' as a number"));
                return None;
            }
        }
    }
    Some(t)
}

/// A word as a number, 0 for one that is none (the callers' numbers are checked before).
pub(super) fn ai(v: &[u8]) -> i64 {
    dec(v).unwrap_or(0)
}

/// A region line's "X,Y WxH", as its four numbers (`^(-?[0-9]+),(-?[0-9]+)\ ([0-9]+)x([0-9]+)`).
pub(super) fn region_of(r: &[u8]) -> Option<[Vec<u8>; 4]> {
    let re = shell::Re::new(r"^(-?[0-9]+),(-?[0-9]+) ([0-9]+)x([0-9]+)")?;
    let m = re.captures(r, false)?;
    let g = |i: usize| {
        m.get(i)
            .copied()
            .flatten()
            .map(|(a, b)| r[a..b].to_vec())
            .unwrap_or_default()
    };
    Some([g(1), g(2), g(3), g(4)])
}

/// check_mask_of: a region line's "X Y W H", for a mask.
pub(super) fn mask_of(r: &[u8]) -> Option<Vec<u8>> {
    region_of(r).map(|[x, y, w, h]| cat!(x, " ", y, " ", w, " ", h))
}

/// `${M// /$'\t'}`.
pub(super) fn tabs(m: &[u8]) -> Vec<u8> {
    m.iter()
        .map(|&c| if c == b' ' { b'\t' } else { c })
        .collect()
}

/// `printf '%s\n' LINE >> FILE` (its failure bash's redirection line, unsaid here).
pub(super) fn append(p: &[u8], data: &[u8]) {
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(shell::path(p))
    {
        let _ = f.write_all(data);
    }
}

pub(super) fn rm(p: &[u8]) {
    let _ = std::fs::remove_file(shell::path(p));
}

/// A step that failed: WHY said, and the command ended, 2 (check's for its own failures; bash's set
/// -e ended it with the step's status, mostly 1, check's "changed": finding 442).
pub(super) fn failed(ctx: &Ctx, why: Vec<u8>) -> Exit {
    say(cat!("check: ", why));
    ctx.refused()
}

/// `mkdir -p DIR`, or why not said and the command ended (failed).
pub(super) fn mkdirs(ctx: &Ctx, d: &[u8]) -> Res<()> {
    std::fs::create_dir_all(shell::path(d))
        .map_err(|e| failed(ctx, cat!("cannot make ", d, ": ", crate::shots::why(&e))))
}

/// `cp -- SRC TO`, TO a file's path, or why not said and the command ended (failed).
pub(super) fn copy(ctx: &Ctx, src: &[u8], to: &[u8]) -> Res<()> {
    std::fs::copy(shell::path(src), shell::path(to))
        .map(|_| ())
        .map_err(|e| {
            failed(
                ctx,
                cat!("cannot copy ", src, " to ", to, ": ", crate::shots::why(&e)),
            )
        })
}

/// `: > FILE` / `CMD > FILE`: the file written, or its failure said and the command ended, 2 (check's
/// for its own failures; bash's set -e ended it 1, check's "changed", with its redirection line
/// alone: findings 441, 442).
pub(super) fn put(p: &[u8], data: &[u8]) -> Res<()> {
    std::fs::write(shell::path(p), data).map_err(|e| {
        say(cat!("check: ", crate::shots::cant_write(p, &e)));
        Exit(2)
    })
}

pub(super) fn run_tool(name: &str, args: &[Vec<u8>]) -> i32 {
    let mut c = crate::sig::command(name);
    c.args(args.iter().map(|a| OsStr::from_bytes(a)));
    crate::sig::run_status(c).unwrap_or(127)
}

/// `cut -d' ' -f1,2 <<<"$REGIONS"`: each line's first two fields.
pub(super) fn cut12(v: &[u8]) -> Vec<Vec<u8>> {
    lines(v)
        .into_iter()
        .map(|l| {
            if !l.contains(&b' ') {
                return l.to_vec();
            }
            let mut f = l.splitn(3, |&c| c == b' ');
            let a = f.next().unwrap_or_default();
            let b = f.next().unwrap_or_default();
            cat!(a, " ", b)
        })
        .collect()
}

/// `sed -n 's/^tree //p' FILE > OUT`.
pub(super) fn tree_lines_to(src: &[u8], dst: &[u8]) {
    let mut o = Vec::new();
    for l in file_lines(src) {
        if let Some(t) = l.strip_prefix(b"tree ") {
            o.extend_from_slice(t);
            o.push(b'\n');
        }
    }
    let _ = std::fs::write(shell::path(dst), o);
}
