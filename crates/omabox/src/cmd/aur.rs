//! `omabox aur build NAME [--reviewed COMMIT]` and `omabox aur ls` (#558, findings 900-902): an AUR
//! package built inside a box, never on the host (SECURITY.md S11), offered to `up --pkg aur/NAME`.
//! Without `--reviewed` the recipe is fetched and shown (its path, the commit, its sources and what
//! it needs) and nothing is built: reading it is the caller's. With the commit it showed, that commit
//! is built: its files copied out of git, its sources fetched by omabox, makepkg run as the box's
//! user in a plain box with no network, the package copied out with a record of what built it.

use crate::aur::{self, Built, Src, SrcInfo};
use crate::cat;
use crate::exit::{Ctx, Exit, Res, out, say};
use crate::shell;
use serde_json::{Map, Value};

const USAGE: &str = "aur: build NAME [--reviewed COMMIT] | ls [--json] (an AUR package built in a box, for up --pkg aur/NAME)";

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    match args.first().map(Vec::as_slice) {
        Some(b"build") => build(ctx, &args[1..]),
        Some(b"ls" | b"list") => ls(ctx, &args[1..]),
        Some(w) if w.starts_with(b"-") => Err(crate::args::unknown_opt(ctx, "aur", w)),
        Some(w) => Err(ctx.usage_die(cat!("aur: no command '", w, "': ", USAGE))),
        None => Err(ctx.usage_die(USAGE)),
    }
}

/// What every `aur` refuses: inside ai-jail, as root, off Arch.
fn here(ctx: &Ctx) -> Res<()> {
    if crate::jail::in_jail() {
        return Err(ctx.die(
            "aur: not for an agent inside ai-jail: it fetches recipes and sources over the host's network into your cache",
        ));
    }
    if crate::procfs::uid() == 0 {
        return Err(ctx.die(
            "aur: refused as root: the recipe is built as a box's user, and its cache is yours",
        ));
    }
    if crate::pkg::not_here().is_some() {
        return Err(ctx.die(
            "aur: Arch only: the build's dependencies come from pacman's repositories (up --pkg), and this machine has no pacman (or no keyring in /etc/pacman.d/gnupg)",
        ));
    }
    Ok(())
}

fn ls(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let mut json = false;
    for a in args {
        match a.as_slice() {
            b"--json" => json = true,
            w if w.starts_with(b"-") => return Err(crate::args::unknown_opt(ctx, "aur ls", w)),
            _ => return Err(ctx.usage_die(cat!("aur ls: takes no word but --json, got ", a))),
        }
    }
    ctx.parsed();
    let all = aur::all_built();
    if json {
        let v: Vec<Value> = all
            .iter()
            .map(|b| {
                let s = crate::json::bytes;
                let mut m = Map::new();
                m.insert("name".into(), s(&b.name));
                m.insert("pkg".into(), s(&cat!("aur/", b.name)));
                m.insert("version".into(), s(&b.version));
                m.insert("pkgbase".into(), s(&b.pkgbase));
                m.insert("commit".into(), s(&b.commit));
                m.insert("built".into(), s(&b.built));
                m.insert(
                    "file".into(),
                    s(&cat!(aur::built_dir(&b.name), "/", b.file)),
                );
                m.insert("signed".into(), Value::Bool(false));
                Value::Object(m)
            })
            .collect();
        return out(cat!(crate::json::compact(&Value::Array(v)), "\n"));
    }
    if all.is_empty() {
        say("aur: omabox has built no AUR package (omabox aur build NAME)");
        return Ok(());
    }
    let mut t = Vec::new();
    for b in &all {
        t.extend_from_slice(&cat!(
            "aur/",
            b.name,
            " ",
            b.version,
            "  commit ",
            b.commit,
            "  built ",
            b.built,
            "  (omabox's build, unsigned)\n"
        ));
    }
    out(t)
}

fn build(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let mut name: Option<Vec<u8>> = None;
    let mut reviewed: Option<Vec<u8>> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_slice() {
            b"--reviewed" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(
                        ctx.usage_die("aur build: --reviewed takes the commit aur build showed")
                    );
                };
                if !aur::commit_ok(v) {
                    return Err(ctx.usage_die(cat!(
                        "aur build: --reviewed takes the whole commit aur build showed (40 hex digits), got ",
                        v
                    )));
                }
                reviewed = Some(v.clone());
                i += 1;
            }
            w if w.starts_with(b"-") => {
                return Err(crate::args::unknown_opt(ctx, "aur build", w));
            }
            w => {
                if name.is_some() {
                    return Err(ctx.usage_die("aur build: one package name"));
                }
                if !aur::name_ok(w) {
                    return Err(ctx.usage_die(cat!(
                        "aur build: an AUR package name is letters, digits and @._+- (not starting with - or .), got ",
                        w
                    )));
                }
                name = Some(w.to_vec());
            }
        }
        i += 1;
    }
    let Some(name) = name else {
        return Err(ctx.usage_die("aur build: which package? omabox aur build NAME"));
    };
    ctx.parsed();
    here(ctx)?;
    let root = aur::root();
    for d in [
        crate::pkg::cache(),
        root.clone(),
        cat!(root, "/git"),
        cat!(root, "/build"),
        cat!(root, "/built"),
    ] {
        crate::pkg::own_dir(&d).map_err(|e| ctx.die(cat!("aur: ", e)))?;
    }
    let dir = aur::git_dir(&name);
    let latest = fetch_recipe(ctx, &name, &dir, reviewed.is_some())?;
    let commit = reviewed.clone().unwrap_or_else(|| latest.clone());
    if reviewed.is_some() {
        let is_commit = aur::git_out(&dir, &[b"cat-file", b"-t", &commit])
            .is_ok_and(|t| t.trim_ascii() == b"commit");
        let ours = is_commit
            && aur::git_out(&dir, &[b"merge-base", b"--is-ancestor", &commit, &latest]).is_ok();
        if !ours {
            return Err(ctx.die(cat!(
                "aur build: ",
                commit,
                " is not a commit of ",
                name,
                "'s AUR repository (",
                aur::AUR,
                "/",
                name,
                ".git); run omabox aur build ",
                name,
                " to see the one to read"
            )));
        }
    }
    // (the files at the commit, as the AUR has them: what is read is what is built)
    aur::git_out(&dir, &[b"checkout", b"-q", b"-f", b"--detach", &commit])
        .and_then(|_| aur::git_out(&dir, &[b"clean", b"-q", b"-f", b"-d", b"-x"]))
        .map_err(|e| ctx.die(cat!("aur build: cannot check out ", commit, ": ", e)))?;
    let ls_tree = aur::git_out(&dir, &[b"ls-tree", b"-r", &commit])
        .map_err(|e| ctx.die(cat!("aur build: ", e)))?;
    aur::tree_ok(&ls_tree).map_err(|e| ctx.die(cat!("aur build: ", name, ": ", e)))?;
    let files: Vec<Vec<u8>> = ls_tree
        .split(|&c| c == b'\n')
        .filter_map(|l| {
            l.iter()
                .position(|&c| c == b'\t')
                .map(|i| l[i + 1..].to_vec())
        })
        .filter(|f| f.as_slice() != b".gitignore")
        .collect();
    let info = aur::git_out(&dir, &[b"show", &cat!(commit, ":.SRCINFO")]).map_err(|_| {
        ctx.die(cat!(
            "aur build: ",
            name,
            " at ",
            commit,
            " has no .SRCINFO: omabox reads a recipe's sources and dependencies from it, never by running its PKGBUILD"
        ))
    })?;
    let s = aur::parse_srcinfo(&info, std::env::consts::ARCH.as_bytes())
        .map_err(|e| ctx.die(cat!("aur build: ", name, ": ", e)))?;
    if s.pkgbase != name {
        return Err(ctx.die(cat!(
            "aur build: ",
            name,
            "'s .SRCINFO names the package base ",
            s.pkgbase
        )));
    }
    let srcs = aur::plan_sources(&s).map_err(|e| ctx.die(cat!("aur build: ", name, ": ", e)))?;
    let (from_repos, from_aur) = build_deps(ctx, &s)?;
    let date = aur::git_out(&dir, &[b"log", b"-1", b"--format=%cs", &commit])
        .map(|d| d.trim_ascii().to_vec())
        .unwrap_or_default();
    let aur_words: Vec<Vec<u8>> = from_aur.iter().map(|b| cat!("aur/", b)).collect();
    for l in aur::review_text(&aur::Review {
        s: &s,
        dir: &dir,
        commit: &commit,
        date: &date,
        files: &files,
        srcs: &srcs,
        from_repos: &from_repos,
        from_aur: &aur_words,
    }) {
        say(l);
    }
    if !s.validpgpkeys.is_empty() {
        return Err(ctx.die(cat!(
            "aur build: ",
            name,
            "'s sources are signed (validpgpkeys ",
            s.validpgpkeys.join(&b" "[..]),
            "): omabox does not fetch those keys into the build box yet, and never skips the check"
        )));
    }
    match aur::gate(reviewed.as_deref(), &commit, &latest, &s) {
        Ok(notes) => notes.into_iter().for_each(say),
        Err(lines) => {
            lines.into_iter().for_each(say);
            return Err(Exit(1));
        }
    }
    let job = Job {
        name: &name,
        dir: &dir,
        commit: &commit,
        srcs: &srcs,
        s: &s,
        from_repos: &from_repos,
        from_aur: &from_aur,
    };
    let incoming = aur::build_dir(&name);
    let r = in_box(ctx, &job, &incoming);
    let built = match r {
        Ok(Some(list)) => list,
        Ok(None) => {
            crate::pkg::rm_tree(&incoming);
            return Err(Exit(1));
        }
        Err(e) => {
            crate::pkg::rm_tree(&incoming);
            return Err(e);
        }
    };
    let mut done = Vec::new();
    for (file, pkginfo) in built {
        done.push(keep(ctx, &s, &commit, &file, &pkginfo)?);
    }
    crate::pkg::rm_tree(&incoming);
    for b in &done {
        say(cat!(
            "built aur/",
            b.name,
            " ",
            b.version,
            " from the AUR at ",
            b.commit,
            " (omabox's own build, unsigned): ",
            aur::built_dir(&b.name),
            "/",
            b.file
        ));
    }
    let words: Vec<Vec<u8>> = done.iter().map(|b| cat!("aur/", b.name)).collect();
    say(cat!(
        "lay it into a box: omabox up --pkg ",
        words.join(&b","[..])
    ));
    Ok(())
}

/// NAME's AUR repository cloned into DIR, or fetched again: the AUR's newest commit. A fetch that
/// fails when the clone is there is said (QUIET_OK: the commit asked for may be in it already).
fn fetch_recipe(ctx: &Ctx, name: &[u8], dir: &[u8], quiet_ok: bool) -> Res<Vec<u8>> {
    let url = cat!(aur::AUR, "/", name, ".git");
    let have = shell::path(&cat!(dir, "/.git")).is_dir();
    if have {
        if let Err(e) = aur::git_out(dir, &[b"fetch", b"-q", b"origin"]) {
            let line = cat!(
                "aur: cannot fetch ",
                url,
                " again (",
                e,
                "): using the clone in the cache"
            );
            if !quiet_ok {
                return Err(ctx.die(line));
            }
            say(cat!("note: ", line));
        }
    } else {
        let part = cat!(dir, ".part");
        crate::pkg::rm_tree(&part);
        let mut c = aur::git();
        c.args(["clone", "-q", "--"])
            .arg(shell::path(&url))
            .arg(shell::path(&part))
            .stdout(std::process::Stdio::null());
        let r = crate::sig::run_stderr(c);
        if !matches!(r, Ok((0, _))) {
            crate::pkg::rm_tree(&part);
            let why = match r {
                Ok((_, e)) => String::from_utf8_lossy(&e)
                    .lines()
                    .rfind(|l| !l.trim().is_empty())
                    .unwrap_or("git failed")
                    .to_string(),
                Err(e) => e.to_string(),
            };
            return Err(ctx.die(cat!("aur: cannot clone ", url, ": ", why)));
        }
        std::fs::rename(shell::path(&part), shell::path(dir))
            .map_err(|e| ctx.die(cat!("aur: cannot keep the clone: ", e.to_string())))?;
    }
    // (an AUR name with no package clones as an empty repository)
    for r in [
        &b"refs/remotes/origin/master"[..],
        b"refs/remotes/origin/HEAD",
    ] {
        if let Ok(c) = aur::git_out(
            dir,
            &[b"rev-parse", b"-q", b"--verify", &cat!(r, "^{commit}")],
        ) {
            let c = c.trim_ascii().to_vec();
            if aur::commit_ok(&c) {
                return Ok(c);
            }
        }
    }
    crate::pkg::rm_tree(dir);
    Err(ctx.die(cat!(
        "aur: the AUR has no package base ",
        name,
        " (",
        url,
        " is empty)"
    )))
}

/// What the build needs that the host lacks (base-devel too, as makepkg assumes it): the names taken
/// from the repositories with --pkg, and the AUR packages omabox built that provide the rest.
/// Refused, naming them, when some are in no repository and omabox has built none of them.
/// Repository names and omabox's AUR builds, for --pkg.
type Deps = (Vec<Vec<u8>>, Vec<Vec<u8>>);

fn build_deps(ctx: &Ctx, s: &SrcInfo) -> Res<Deps> {
    let mut needs = s.build_needs();
    needs.push(b"base-devel".to_vec());
    let lacks = aur::host_lacks(&needs).map_err(|e| ctx.die(cat!("aur build: ", e)))?;
    let built = aur::all_built();
    let (mut repos, mut from_aur): (Vec<Vec<u8>>, Vec<Vec<u8>>) = (Vec::new(), Vec::new());
    for d in &lacks {
        if let Some(b) = built.iter().find(|b| b.provides_dep(d)) {
            if !from_aur.contains(&b.name) {
                from_aur.push(b.name.clone());
            }
            continue;
        }
        let n = aur::dep_name(d).to_vec();
        if !repos.contains(&n) {
            repos.push(n);
        }
    }
    let none = aur::in_no_repo(&repos).map_err(|e| ctx.die(cat!("aur build: ", e)))?;
    if !none.is_empty() {
        return Err(ctx.die(cat!(
            "aur build: ",
            s.pkgbase,
            " needs ",
            none.join(&b", "[..]),
            ", in none of pacman's repositories and not built by omabox: build each first, its own recipe read (omabox aur build NAME), then ",
            s.pkgbase,
            " again"
        )));
    }
    Ok((repos, from_aur))
}

/// A package the box made: its file copied into the cache, and its .PKGINFO.
type Made = (Vec<u8>, Vec<u8>);

/// One build: the recipe at a commit, its sources, what goes over the build box's /usr.
struct Job<'a> {
    name: &'a [u8],
    dir: &'a [u8],
    commit: &'a [u8],
    srcs: &'a [Src],
    s: &'a SrcInfo,
    from_repos: &'a [Vec<u8>],
    from_aur: &'a [Vec<u8>],
}

/// The build folder BD (in the box's HOME, made here): the recipe's files at the commit (git
/// archive, no .git) and every source fetched by omabox (a file with curl, a git repository as
/// makepkg clones it), never by the recipe.
fn prepare(ctx: &Ctx, j: &Job, bd: &[u8]) -> Res<()> {
    let (dir, commit, srcs) = (j.dir, j.commit, j.srcs);
    // (a folder of its own, made now: nothing in the box made it, or a link there, first)
    std::fs::create_dir(shell::path(bd))
        .map_err(|e| ctx.die(cat!("aur build: cannot make ", bd, ": ", e.to_string())))?;
    let fail = |e: Vec<u8>| ctx.die(cat!("aur build: ", e));
    let tar = cat!(
        aur::root(),
        "/build/.",
        j.name,
        "-",
        std::process::id().to_string(),
        ".tar"
    );
    aur::git_out(dir, &[b"archive", b"--format=tar", b"-o", &tar, commit]).map_err(fail)?;
    let list = crate::pkg::bsdtar(&[b"-tf", &tar]);
    let r = list.and_then(|l| {
        crate::pkg::members_ok(&l)?;
        crate::pkg::bsdtar(&[b"-xf", &tar, b"-C", bd, b"--no-same-owner"])
    });
    let _ = std::fs::remove_file(shell::path(&tar));
    r.map_err(fail)?;
    for src in srcs {
        match src {
            Src::Local(n) => {
                if !shell::path(&cat!(bd, "/", n)).is_file() {
                    return Err(fail(cat!(
                        "its source ",
                        n,
                        " is not in the recipe at ",
                        commit
                    )));
                }
            }
            Src::File { name: n, url } => {
                say(cat!("aur build: fetching ", url));
                fetch_file(url, &cat!(bd, "/", n))
                    .map_err(|e| fail(cat!("cannot fetch ", url, ": ", e)))?;
            }
            Src::Git { name: n, url, .. } => {
                say(cat!("aur build: cloning ", url));
                let mut c = aur::git();
                c.args(["clone", "--mirror", "-q", "--"])
                    .arg(shell::path(url))
                    .arg(shell::path(&cat!(bd, "/", n)))
                    .stdout(std::process::Stdio::null());
                match crate::sig::run_stderr(c) {
                    Ok((0, _)) => {}
                    Ok((_, e)) => {
                        let last = String::from_utf8_lossy(&e)
                            .lines()
                            .rfind(|l| !l.trim().is_empty())
                            .unwrap_or("git failed")
                            .to_string();
                        return Err(fail(cat!("cannot clone ", url, ": ", last)));
                    }
                    Err(e) => return Err(fail(cat!("cannot run git: ", e.to_string()))),
                }
            }
        }
    }
    Ok(())
}

/// `curl` URL to OUT, https or http, redirects to https only (a `.part` renamed when whole).
fn fetch_file(url: &[u8], out: &[u8]) -> Result<(), Vec<u8>> {
    let part = cat!(out, ".part");
    let mut c = crate::sig::command("curl");
    c.args([
        "-qfsSL",
        "--proto",
        "=https,http",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "20",
        "--retry",
        "2",
        "-o",
    ])
    .arg(shell::path(&part))
    .arg("--")
    .arg(shell::path(url))
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null());
    match crate::sig::run_stderr(c) {
        Ok((0, _)) => std::fs::rename(shell::path(&part), shell::path(out))
            .map_err(|e| e.to_string().into_bytes()),
        Ok((_, e)) => {
            let _ = std::fs::remove_file(shell::path(&part));
            Err(String::from_utf8_lossy(&e)
                .lines()
                .rfind(|l| !l.trim().is_empty())
                .unwrap_or("curl failed")
                .trim_start_matches("curl: ")
                .as_bytes()
                .to_vec())
        }
        Err(e) => Err(cat!("cannot run curl: ", e.to_string())),
    }
}

/// A box name for NAME's build: aur-NAME-PID, in a box name's letters.
fn box_name(name: &[u8]) -> Vec<u8> {
    let safe: Vec<u8> = name
        .iter()
        .map(|&c| {
            if c.is_ascii_alphanumeric() || b"._-".contains(&c) {
                c
            } else {
                b'-'
            }
        })
        .take(24)
        .collect();
    cat!("aur-", safe, "-", std::process::id().to_string())
}

/// The build in a box of its own: plain, no shell, no network, the dependencies over its /usr; the
/// recipe and its sources written into its HOME (prepare), makepkg run there as its user; the
/// packages it made copied out of its HOME into INCOMING before it goes down. Ok(None): the build
/// failed (said).
fn in_box(ctx: &mut Ctx, j: &Job, incoming: &[u8]) -> Res<Option<Vec<Made>>> {
    let bx = box_name(j.name);
    crate::select::select_box(ctx, &bx)?;
    let guard = crate::sig::Teardown::new(ctx.name.clone());
    let r = in_box_steps(ctx, j, incoming);
    guard.finish();
    r
}

fn in_box_steps(ctx: &mut Ctx, j: &Job, incoming: &[u8]) -> Res<Option<Vec<Made>>> {
    let me = std::process::id().to_string();
    let mut pkgs: Vec<Vec<u8>> = j.from_repos.to_vec();
    pkgs.extend(j.from_aur.iter().map(|n| cat!("aur/", n)));
    // (from a folder in no repository: up mounts nothing of the caller's checkout)
    let cwd = cat!(aur::root(), "/build");
    let mut up = crate::sig::omabox_cmd();
    up.arg("up")
        .arg(shell::path(&ctx.name))
        .args([
            "--desktop",
            "plain",
            "--no-shell",
            "--net",
            "isolated",
            "--no-seed",
            "fonts",
            "--idle",
            "0",
            "--owner",
        ])
        .arg(&me);
    if !pkgs.is_empty() {
        up.arg("--pkg").arg(shell::path(&pkgs.join(&b","[..])));
    }
    up.current_dir(shell::path(&cwd))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null());
    let rc = crate::sig::teardown_forwarding(|| crate::sig::run_status(up)).unwrap_or(1);
    if rc != 0 {
        return Err(ctx.die(
            "aur build: the build box did not start (its up said why, above); nothing was built",
        ));
    }
    // (its HOME on the host: $HOMES/NAME/home, which <box dir>/home links to; a real folder of yours)
    let home = cat!(crate::paths::homes(), "/", ctx.name, "/home");
    let own = |m: std::fs::Metadata| {
        use std::os::unix::fs::MetadataExt;
        m.is_dir() && m.uid() == crate::procfs::uid()
    };
    if !std::fs::symlink_metadata(shell::path(&home)).is_ok_and(own) {
        return Err(ctx.die(cat!("aur build: the box's HOME ", home, " is not a folder")));
    }
    prepare(ctx, j, &cat!(home, "/build"))?;
    say(cat!(
        "aur build: makepkg in box '",
        ctx.name,
        "' (no network, as its user, nice 10)"
    ));
    let script = "set -e; cd \"$HOME/build\"; mkdir -p \"$HOME/out\"; \
        export PKGDEST=\"$HOME/out\" SRCDEST=\"$HOME/build\" PKGEXT=.pkg.tar.zst; \
        exec nice -n 10 makepkg --nodeps --holdver --noconfirm --noprogressbar";
    let mut run = crate::sig::omabox_cmd();
    run.arg("run")
        .arg("-b")
        .arg(shell::path(&ctx.name))
        .args(["--", "sh", "-c", script])
        .current_dir(shell::path(&cwd))
        .stdin(std::process::Stdio::null());
    let rc = crate::sig::teardown_forwarding(|| crate::sig::run_status(run)).unwrap_or(1);
    if rc != 0 {
        say(cat!(
            "aur build: makepkg failed in the box (status ",
            rc.to_string(),
            "): nothing was kept"
        ));
        return Ok(None);
    }
    collect(ctx, incoming, j.s).map(Some)
}

/// The packages the box made for S's names, out of its HOME's out/ (regular files only, read through
/// no link), each copied into DEST (the cache's, made afresh); with its .PKGINFO, which must name one
/// of S's packages.
fn collect(ctx: &Ctx, dest: &[u8], s: &SrcInfo) -> Res<Vec<Made>> {
    use std::os::unix::fs::OpenOptionsExt;
    let outd = cat!(crate::paths::homes(), "/", ctx.name, "/home/out");
    crate::pkg::rm_tree(dest);
    crate::pkg::own_dir(dest).map_err(|e| ctx.die(cat!("aur: ", e)))?;
    let mut got = Vec::new();
    for f in shell::glob(&shell::path(&outd), false) {
        let p = cat!(outd, "/", f);
        let regular = std::fs::symlink_metadata(shell::path(&p)).is_ok_and(|m| m.is_file());
        if !regular || !f.ends_with(b".pkg.tar.zst") || f.starts_with(b".") {
            continue;
        }
        let copy = cat!(dest, "/", f);
        let r = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(shell::path(&p))
            .and_then(|mut i| {
                let mut o = std::fs::File::create(shell::path(&copy))?;
                std::io::copy(&mut i, &mut o)
            });
        if let Err(e) = r {
            return Err(ctx.die(cat!(
                "aur build: cannot copy ",
                f,
                " out of the box: ",
                e.to_string()
            )));
        }
        let list = crate::pkg::bsdtar(&[b"-tf", &copy])
            .map_err(|e| ctx.die(cat!("aur build: ", f, ": ", e)))?;
        crate::pkg::members_ok(&list).map_err(|e| ctx.die(cat!("aur build: ", f, ": ", e)))?;
        let info = crate::pkg::bsdtar(&[b"-xOf", &copy, b".PKGINFO"])
            .map_err(|e| ctx.die(cat!("aur build: ", f, ": ", e)))?;
        let pn = aur::pkginfo_values(&info, b"pkgname");
        if pn.len() == 1 && s.pkgnames.contains(&pn[0]) && f.starts_with(&cat!(pn[0], "-")) {
            got.push((copy, info));
        }
    }
    if got.is_empty() {
        return Err(ctx.die(cat!(
            "aur build: makepkg ended well but the box's ~/out has no package of ",
            s.pkgnames.join(&b", "[..])
        )));
    }
    Ok(got)
}

/// FILE (copied out of the box) kept as omabox's build of its package: in built/NAME, its record
/// beside it naming the commit and that it is unsigned; an older build of it removed.
fn keep(ctx: &Ctx, s: &SrcInfo, commit: &[u8], file: &[u8], info: &[u8]) -> Res<Built> {
    let one = |k: &[u8]| {
        aur::pkginfo_values(info, k)
            .into_iter()
            .next()
            .unwrap_or_default()
    };
    let fname = file.rsplit(|&c| c == b'/').next().unwrap_or(file).to_vec();
    let b = Built {
        name: one(b"pkgname"),
        pkgbase: s.pkgbase.clone(),
        version: one(b"pkgver"),
        commit: commit.to_vec(),
        file: fname.clone(),
        sha256: crate::pkg::sha256(file),
        built: now(),
        provides: aur::pkginfo_values(info, b"provides"),
        depends: aur::pkginfo_values(info, b"depend"),
    };
    let text = b.text();
    if Built::parse(&text).as_ref() != Some(&b) {
        return Err(ctx.die(cat!(
            "aur build: the package's .PKGINFO says ",
            b.name,
            " ",
            b.version,
            ", which omabox cannot record"
        )));
    }
    let d = aur::built_dir(&b.name);
    crate::pkg::own_dir(&d).map_err(|e| ctx.die(cat!("aur: ", e)))?;
    for old in shell::glob(&shell::path(&d), false) {
        let _ = std::fs::remove_file(shell::path(&cat!(d, "/", old)));
    }
    let to = cat!(d, "/", fname);
    std::fs::rename(shell::path(file), shell::path(&to))
        .or_else(|_| std::fs::copy(shell::path(file), shell::path(&to)).map(|_| ()))
        .map_err(|e| ctx.die(cat!("aur build: cannot keep ", fname, ": ", e.to_string())))?;
    let rec = cat!(d, "/record");
    std::fs::write(shell::path(&cat!(rec, ".part")), &text)
        .and_then(|()| std::fs::rename(shell::path(&cat!(rec, ".part")), shell::path(&rec)))
        .map_err(|e| ctx.die(cat!("aur build: cannot write its record: ", e.to_string())))?;
    Ok(b)
}

/// Now, as `date '+%Y-%m-%d %H:%M'`.
fn now() -> Vec<u8> {
    let mut c = crate::sig::command("date");
    c.arg("+%Y-%m-%d %H:%M").stdin(std::process::Stdio::null());
    crate::sig::run_output(c)
        .ok()
        .map(|(_, o)| o.trim_ascii().to_vec())
        .unwrap_or_default()
}
