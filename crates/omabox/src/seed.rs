//! The box HOME, seeded from the user's look through an allow list (#324 wave 5a, #355 S2):
//! seed_home and what it calls.
//!
//! What seed_home may read of the user's HOME is one table, SEED_ALLOW: a host path to copy is a
//! `Src`, and a Src is made only from that table (`Look::src`), from --seed's SRC (`Src::asked`, the
//! user's own ask, checked by seed_spec), inside desk_files' walk (--desk-shell: its deny-list and
//! content check), or inside deskcopy's walk (a desk box, #321: refuse_src on every link it follows,
//! desk_box_name_refused, and the content check on each copy). A --from save is copied by up itself, before this. Every write into the box HOME
//! is at a `Dest`: a path relative to it with no `..`, its links cleared first (home_unlink, finding
//! 168). The git identity is the one thing read that is no file: two values of `git config --global`.

use crate::cat;
use crate::exit::{Ctx, Exit, Res, say};
use crate::jail::in_jail;
use crate::repo::{readlink_e, readlink_f, refuse_src, refuse_src_look};
use crate::shell;
use crate::shelljson;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Stdio;

/// Where an allowed source is looked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Base {
    /// The user's HOME.
    Home,
    /// desk_dir: ~/.config/omarchy, or the suite's fake desk (OMABOX_DESK_CONFIG).
    Desk,
    /// desk_home: HOME, or the suite's fake desk's (OMABOX_DESK_HOME): its fonts.
    DeskHome,
    /// /etc/skel: the HOME a new Omarchy user starts with (finding 69).
    Skel,
    /// The box's Omarchy: --omarchy's tree, else /usr/share/omarchy.
    Omarchy,
}

/// One thing seed_home may read: BASE/REL, a `*` in REL standing for one name that is not hidden
/// (a leading `*` for the start of one: `*xdg-terminals.list`), "." for BASE itself.
pub struct Allowed {
    pub base: Base,
    pub rel: &'static str,
    /// What it is, in words: the table's own documentation (its test reads it).
    #[cfg_attr(not(test), allow(dead_code))]
    pub what: &'static str,
}

const fn a(base: Base, rel: &'static str, what: &'static str) -> Allowed {
    Allowed { base, rel, what }
}

/// Everything of the user's look a box HOME is seeded from (finding 69), none of it secret: never
/// ~/.config/omarchy wholesale (api-keys.env lives there, hooks/ are the user's scripts).
pub const SEED_ALLOW: &[Allowed] = &[
    a(Base::Skel, ".", "a new Omarchy user's HOME"),
    a(
        Base::Omarchy,
        "config/omarchy/shell.json",
        "Omarchy's own bar (--stock-bar)",
    ),
    a(
        Base::Omarchy,
        "applications/*",
        "Omarchy's desktop entries, without /etc/skel",
    ),
    a(Base::Desk, "shell.json", "the desk's bar"),
    a(Base::Desk, "shell.toml", "the desk's bar sizes and fonts"),
    a(Base::Desk, "extensions", "the plugins' settings (#231)"),
    a(
        Base::Home,
        ".local/state/omarchy/current/theme",
        "the current theme",
    ),
    a(
        Base::Home,
        ".local/state/omarchy/current/theme.name",
        "its name",
    ),
    a(
        Base::Home,
        ".config/omarchy/backgrounds/*/*",
        "the user's own wallpapers for a theme (#184)",
    ),
    a(
        Base::Home,
        ".config/foot",
        "foot's config (the theme's colours)",
    ),
    a(Base::Home, ".config/alacritty", "alacritty's config"),
    a(Base::Home, ".config/ghostty", "ghostty's config"),
    a(Base::Home, ".config/kitty", "kitty's config"),
    a(
        Base::Home,
        ".config/*xdg-terminals.list",
        "the terminal choice",
    ),
    a(
        Base::Home,
        ".config/omarchy/branding",
        "About's text and logo",
    ),
    a(
        Base::Home,
        ".config/omarchy/themes/*",
        "the user's themes (the theme picker)",
    ),
    a(
        Base::Home,
        ".local/state/omarchy/toggles/hypr",
        "Hyprland toggles",
    ),
    a(
        Base::DeskHome,
        ".local/share/fonts",
        "the desk's fonts, mounted (#261)",
    ),
    a(Base::DeskHome, ".fonts", "the desk's fonts, mounted (#261)"),
];

/// A host path seed_home may copy (or mount: the fonts) into a box: see the module's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Src(Vec<u8>);

impl Src {
    /// --seed's SRC (seed_spec's: resolved and checked), the user's own ask; nothing else.
    pub fn asked(path: Vec<u8>) -> Src {
        Src(path)
    }

    /// A file desk_walk took (--desk-shell): past its name and content checks.
    fn desk_file(path: Vec<u8>) -> Src {
        Src(path)
    }

    /// A file deskcopy's walk took (a desk box, #321): resolved, past refuse_src and its name check;
    /// its content checked once copied (copy_file_in's caller).
    pub(crate) fn desk_box(path: Vec<u8>) -> Src {
        Src(path)
    }

    pub fn path(&self) -> &[u8] {
        &self.0
    }
}

/// The roots of SEED_ALLOW's bases for one up: where each is looked for.
pub struct Look<'a> {
    /// --omarchy's tree, or empty for /usr/share/omarchy.
    pub omarchy: &'a [u8],
}

impl Look<'_> {
    fn root(&self, b: Base) -> Vec<u8> {
        match b {
            Base::Home => shell::env_or_empty("HOME"),
            Base::Desk => desk_dir(),
            Base::DeskHome => desk_home(),
            Base::Skel => b"/etc/skel".to_vec(),
            Base::Omarchy => omarchy_or(self.omarchy),
        }
    }

    /// BASE/REL when SEED_ALLOW has it, else None.
    pub fn src(&self, base: Base, rel: &[u8]) -> Option<Src> {
        let e = SEED_ALLOW
            .iter()
            .find(|e| e.base == base && allowed(e.rel.as_bytes(), rel))?;
        let root = self.root(e.base);
        Some(Src(if rel == b"." {
            root
        } else {
            cat!(root, "/", rel)
        }))
    }
}

/// Whether REL is what PATTERN (an entry's rel) allows: part for part, no empty, `.` or `..` one.
fn allowed(pattern: &[u8], rel: &[u8]) -> bool {
    if pattern == b"." || rel == b"." {
        return pattern == rel;
    }
    let ps: Vec<&[u8]> = pattern.split(|&c| c == b'/').collect();
    let rs: Vec<&[u8]> = rel.split(|&c| c == b'/').collect();
    ps.len() == rs.len()
        && ps.iter().zip(&rs).all(|(pat, r)| {
            if r.is_empty() || *r == b"." || *r == b".." {
                return false;
            }
            match pat.strip_prefix(b"*") {
                Some(end) => r[0] != b'.' && r.ends_with(end),
                None => pat == r,
            }
        })
}

/// A path in the box HOME: relative, no `..` (home_unlink refused one: "no .. in a HOME path").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dest(Vec<u8>);

impl Dest {
    pub fn new(rel: &[u8]) -> Option<Dest> {
        let ok = !rel.is_empty()
            && rel[0] != b'/'
            && rel.split(|&c| c == b'/').all(|c| c != b"..")
            && rel
                .split(|&c| c == b'/')
                .any(|c| !c.is_empty() && c != b".");
        ok.then(|| Dest(rel.to_vec()))
    }

    /// One of omabox's own fixed paths.
    fn of(rel: &str) -> Dest {
        debug_assert!(Dest::new(rel.as_bytes()).is_some());
        Dest(rel.as_bytes().to_vec())
    }

    /// DEST/NAME (a name from a folder's listing, a plugin's id or a theme's).
    fn join(&self, name: &[u8]) -> Option<Dest> {
        Dest::new(&cat!(self.0, "/", name))
    }

    pub fn rel(&self) -> &[u8] {
        &self.0
    }

    /// HOME/DEST on the host.
    fn on(&self, h: &[u8]) -> Vec<u8> {
        cat!(h, "/", self.0)
    }
}

/// What seed_home reads of up's state, as cmd_up has it by then.
#[derive(Default)]
pub struct SeedPlan {
    /// FROM: the box starts from a save (its HOME copied in already): no /etc/skel.
    pub from: bool,
    /// STOCK_BAR (--stock-bar, or --clean without --keep bar): Omarchy's shell.json, no shell.toml.
    pub stock_bar: bool,
    /// NO_SHELL (--no-shell): no bar in the box, so nothing said of where it came from (#715).
    pub no_shell: bool,
    /// DESK_SHELL (--desk-shell, #206), DESK (desk_config's folder, resolved), DESK_SHOWN (how it is
    /// said) and DESK_IDS (the desk's plugins in PLUGINS).
    pub desk_shell: bool,
    pub desk: Vec<u8>,
    pub desk_shown: Vec<u8>,
    pub desk_ids: Vec<Vec<u8>>,
    /// PLUGINS: (id, dir) each, the --plugin ones then the desk's.
    pub plugins: Vec<(Vec<u8>, Vec<u8>)>,
    /// LINKED_PLUGINS: the ids the box sees at their own path (finding 241): linked, not mounted.
    pub linked: Vec<Vec<u8>>,
    /// MOUNTS: what the box mounts, (source, destination) each (--ro-bind's with the repo, then
    /// --overlay's): the link pass keeps a link to what the box has at that same path (finding 756).
    pub mounts: Vec<(Vec<u8>, Vec<u8>)>,
    /// THEME (--theme, named as omarchy-theme-set names it) and THEME_DIRS (--theme-dir's, resolved).
    pub theme: Vec<u8>,
    pub theme_dirs: Vec<Vec<u8>>,
    /// NO_SEED: --no-seed's list, comma-separated (#231).
    pub no_seed: Vec<u8>,
    /// STOCK (--stock, #265, or --clean): a new Omarchy user's HOME, nothing of the desk's look.
    pub stock: bool,
    /// CLEAN (--clean, #252) and CLEAN_KEEP, comma-separated.
    pub clean: bool,
    pub clean_keep: Vec<u8>,
    /// --omarchy's tree, or empty for /usr/share/omarchy.
    pub omarchy: Vec<u8>,
    /// --desktop plain (#247): nothing of Omarchy's (seed_plain).
    pub plain: bool,
    /// --desktop desk (#321): the user's desktop copied in (deskcopy::copy), on a plain base.
    pub desk_box: bool,
    /// SHELL_CMD (`up --shell CMD`): a desk box's copy brings the shell it names (#321 step 2).
    pub shell_cmd: Vec<u8>,
    /// QUICKSHELL (`up --quickshell`): its build is the box's `qs` and `quickshell` (finding 701).
    pub quickshell: bool,
    /// The box's HOME inside it (#321): /home/sbx, or a desk box's at the user's HOME path; empty
    /// for /home/sbx. Where a link seeded in the HOME leads, as the box sees it.
    pub home: Vec<u8>,
}

impl SeedPlan {
    /// The box's HOME inside it: HOME, or /home/sbx.
    pub fn box_home(&self) -> &[u8] {
        if self.home.is_empty() {
            crate::boxes::SBX_HOME.as_bytes()
        } else {
            &self.home
        }
    }

    fn no_seed(&self, what: &str) -> bool {
        self.no_seed
            .split(|&c| c == b',')
            .any(|w| w == what.as_bytes())
    }

    /// clean_has WHAT.
    pub fn clean_has(&self, what: &str) -> bool {
        self.clean_keep
            .split(|&c| c == b',')
            .any(|w| w == what.as_bytes())
    }

    /// No name of the user's in the box (#570): up's Up::neutral.
    pub fn neutral(&self) -> bool {
        (self.clean || self.stock) && !self.clean_has("identity")
    }
}

fn listed(list: &[Vec<u8>], id: &[u8]) -> bool {
    list.iter().any(|x| x == id)
}

fn omarchy_or(o: &[u8]) -> Vec<u8> {
    if o.is_empty() {
        b"/usr/share/omarchy".to_vec()
    } else {
        o.to_vec()
    }
}

fn p(v: &[u8]) -> PathBuf {
    shell::path(v)
}

fn is_link(v: &[u8]) -> bool {
    p(v).is_symlink()
}

/// `[ -e P ] || [ -L P ]`.
fn there(v: &[u8]) -> bool {
    std::fs::symlink_metadata(p(v)).is_ok()
}

/// `rm -rf -- P`: what is there, never what a link leads to.
fn rm_rf(v: &[u8]) -> std::io::Result<()> {
    match std::fs::symlink_metadata(p(v)) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(p(v)),
        Ok(_) => std::fs::remove_file(p(v)),
        Err(_) => Ok(()),
    }
}

/// `rm -f -- P` (a folder left).
fn rm_f(v: &[u8]) -> std::io::Result<()> {
    match std::fs::symlink_metadata(p(v)) {
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => std::fs::remove_file(p(v)),
        Err(_) => Ok(()),
    }
}

/// What bash's `set -e` ended up on (a mkdir, rm or ln that failed), in omabox's words.
fn failed(ctx: &Ctx, what: &[u8], e: &std::io::Error) -> Exit {
    ctx.die(cat!(
        "up: could not ",
        what,
        " in the box HOME: ",
        crate::shots::why(e)
    ))
}

/// `mkdir -p -- P`.
fn mkdir_p(ctx: &Ctx, v: &[u8]) -> Res<()> {
    std::fs::create_dir_all(p(v)).map_err(|e| failed(ctx, &cat!("make ", v), &e))
}

/// `cat > F`: F written whole.
fn write(ctx: &Ctx, f: &[u8], v: &[u8]) -> Res<()> {
    std::fs::write(p(f), v).map_err(|e| failed(ctx, &cat!("write ", f), &e))
}

/// `mv -- A B`.
fn mv(ctx: &Ctx, a: &[u8], b: &[u8]) -> Res<()> {
    std::fs::rename(p(a), p(b)).map_err(|e| failed(ctx, &cat!("move ", a, " to ", b), &e))
}

/// A child's status that ended bash's `set -e` there (its words said by it).
fn status_end(rc: i32) -> Exit {
    Exit(u8::try_from(rc).unwrap_or(1))
}

/// `cp ARGS...`'s status, its words dropped (`2>/dev/null`) or the caller's.
fn cp(args: &[&[u8]], quiet: bool) -> i32 {
    let mut c = crate::sig::command("cp");
    c.args(args.iter().map(|a| p(a))).stdin(Stdio::null());
    if quiet {
        c.stderr(Stdio::null());
    }
    crate::sig::run_status(c).unwrap_or(127)
}

/// `cp SRC DIR/ 2>/dev/null || true`: a file into a folder, a failure let be.
fn cp_into(src: &Src, dir: &[u8]) {
    cp(&[src.path(), &cat!(dir, "/")], true);
}

/// `grep ARGS...`'s status, quiet, in the C locale (omabox's own patterns in ASCII, finding 445).
fn grep(args: &[&[u8]]) -> i32 {
    let mut c = crate::sig::command("grep");
    c.args(args.iter().map(|a| p(a)))
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::sig::run_status(c).unwrap_or(2)
}

/// Where the producing tar of a pipe runs.
enum Cwd<'a> {
    Path(&'a [u8]),
    /// A folder held open (seed_copy_in, finding 257), run from by fchdir.
    Held(&'a OwnedFd),
}

/// The child runs from the folder FD holds.
fn from_held(c: &mut std::process::Command, fd: &OwnedFd) {
    let raw = fd.as_raw_fd();
    // SAFETY: fchdir is async-signal-safe; RAW stays open for the whole spawn (the caller holds
    // it), and only the child's cwd changes.
    unsafe {
        c.pre_exec(move || {
            if libc::fchdir(raw) == 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error())
            }
        });
    }
}

/// `(cd CWD && tar CREATE...) | tar -C TO XFLAG -`: pipefail's status (the last that failed). QUIET:
/// both tars' words dropped.
fn tar_pipe(cwd: Cwd, create: &[&[u8]], to: &[u8], xflag: &str, quiet: bool) -> i32 {
    let mut c = crate::sig::command("tar");
    c.args(create.iter().map(|a| p(a)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    if quiet {
        c.stderr(Stdio::null());
    }
    match cwd {
        Cwd::Path(d) => {
            c.current_dir(p(d));
        }
        Cwd::Held(fd) => from_held(&mut c, fd),
    }
    let Ok(mut prod) = c.spawn() else {
        return 1;
    };
    let mut x = crate::sig::command("tar");
    x.arg("-C").arg(p(to)).arg(xflag).arg("-");
    match prod.stdout.take() {
        Some(o) => x.stdin(Stdio::from(o)),
        None => x.stdin(Stdio::null()),
    };
    if quiet {
        x.stderr(Stdio::null());
    }
    let rx = crate::sig::run_status(x).unwrap_or(127);
    let rc = prod.wait().map_or(1, |s| crate::exec::status(s).0);
    if rx != 0 { rx } else { rc }
}

/// The folder at PATH held open, when `cd PATH && pwd -P` is PATH itself (finding 257: a part of it
/// swapped for a link since it was checked is not followed).
fn held_dir(path: &[u8]) -> Option<OwnedFd> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY)
        .open(p(path))
        .ok()?;
    let fd = OwnedFd::from(f);
    let at = std::fs::read_link(format!("/proc/self/fd/{}", fd.as_raw_fd())).ok()?;
    (shell::bytes(&at) == path).then_some(fd)
}

/// home_unlink HOME DEST: a link or FIFO at HOME/DEST, or at any folder on the way, removed (the
/// entry itself, never what it points at), so what is then written at HOME/DEST lands in HOME
/// (finding 168). Each part looked at only once those above it are real folders.
pub fn home_unlink(ctx: &Ctx, h: &[u8], d: &Dest) -> Res<()> {
    let mut at = h.to_vec();
    for part in d.0.split(|&c| c == b'/') {
        if part.is_empty() || part == b"." {
            continue;
        }
        at = cat!(at, "/", part);
        if let Ok(m) = std::fs::symlink_metadata(p(&at)) {
            if m.file_type().is_symlink() || m.file_type().is_fifo() {
                std::fs::remove_file(p(&at)).map_err(|e| failed(ctx, &cat!("remove ", at), &e))?;
            }
        }
        if !p(&at).is_dir() {
            break;
        }
    }
    Ok(())
}

/// home_link HOME DEST TARGET: a link at HOME/DEST to TARGET (a path as the box sees it), in place of
/// whatever is there; links on the way cleared first (finding 168), parents made.
pub fn home_link(ctx: &Ctx, h: &[u8], d: &Dest, target: &[u8]) -> Res<()> {
    home_unlink(ctx, h, d)?;
    let at = d.on(h);
    if let Some(parent) = p(&at).parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| failed(ctx, &cat!("make the folder of ", at), &e))?;
    }
    rm_rf(&at).map_err(|e| failed(ctx, &cat!("remove ", at), &e))?;
    std::os::unix::fs::symlink(p(target), p(&at)).map_err(|e| failed(ctx, &cat!("link ", at), &e))
}

/// desk_dir: the desk's Omarchy config folder the bar and extensions come from (#231):
/// OMABOX_DESK_CONFIG, the suite's fake desk, never a jailed caller's; else ~/.config/omarchy.
pub fn desk_dir() -> Vec<u8> {
    match shell::env("OMABOX_DESK_CONFIG") {
        Some(d) if !d.is_empty() && !in_jail() => d,
        _ => cat!(shell::env_or_empty("HOME"), "/.config/omarchy"),
    }
}

/// desk_home: the desk's HOME whose font folders seed_fonts mounts (#261): OMABOX_DESK_HOME, the
/// suite's fake desk, never a jailed caller's; else HOME.
pub fn desk_home() -> Vec<u8> {
    match shell::env("OMABOX_DESK_HOME") {
        Some(d) if !d.is_empty() && !in_jail() => d,
        _ => shell::env_or_empty("HOME"),
    }
}

/// seed_copy SRC HOME DEST: one of the user's folders into the box HOME. The folder may be a link
/// (dotfiles); a link inside it stays a link only where it leads into the box HOME or to what you
/// cannot write (/usr/share/omarchy): one into your HOME, or to a file you can write, is a copy of
/// that file or is gone (home_links_out, #448, finding 714; finding 74's links to host paths).
/// No hidden files or node_modules, nothing refuse_src keeps out but the look (`look`). DEST is
/// cleared of links first (finding 168); a link a save left inside where the copy writes is replaced,
/// not followed (GNU tar's way at a folder it makes, and at a file). SKIP: paths in the folder (as
/// `NAME/...` from its top) left out besides.
pub fn seed_copy(ctx: &Ctx, src: &Src, h: &[u8], d: &Dest, skip: &[Vec<u8>]) -> Res<()> {
    let Some(s) = readlink_f(src.path()).filter(|s| p(s).is_dir()) else {
        return Ok(());
    };
    if refuse_src_look(&s).is_some() {
        return Ok(());
    }
    home_unlink(ctx, h, d)?;
    let to = d.on(h);
    mkdir_p(ctx, &to)?;
    // (`set -- *`: its entries but the hidden ones; none, nothing to copy)
    let names = shell::glob(&p(&s), false);
    if names.is_empty() {
        return Ok(());
    }
    let mut args: Vec<Vec<u8>> = [
        "--exclude=.[!.]*",
        "--exclude=node_modules",
        "--exclude=api-keys.env",
    ]
    .iter()
    .map(|a| a.as_bytes().to_vec())
    .collect();
    if !skip.is_empty() {
        args.push(b"--anchored".to_vec());
        args.push(b"--no-wildcards".to_vec());
        args.extend(skip.iter().map(|k| cat!("--exclude=", k)));
    }
    args.extend([b"-cf".to_vec(), b"-".to_vec(), b"--".to_vec()]);
    args.extend(names);
    let a: Vec<&[u8]> = args.iter().map(Vec::as_slice).collect();
    // (`|| true`: what tar could not copy stays out, unsaid)
    tar_pipe(Cwd::Path(&s), &a, &to, "-xf", true);
    home_links_out(ctx, h, d)
}

/// seed_copy_look SRC HOME DEST: seed_copy for the look's folders (terminal configs, branding, themes,
/// the current theme, toggles), each regular file put through the content check first, as
/// extensions/ is (finding 458, 798): one that holds what looks like a key, token or password, or
/// another file over 1 MiB (not looked into), stays on the desk, said by its path; a picture or a
/// video is copied unread. The copy is checked again after (a file rewritten since it was read,
/// finding 752).
pub fn seed_copy_look(ctx: &Ctx, src: &Src, h: &[u8], d: &Dest) -> Res<()> {
    let mut held = content_held_back(src.path(), LINK_FILE_MAX, true);
    let skip: Vec<Vec<u8>> = held.iter().map(|(r, _)| r.clone()).collect();
    seed_copy(ctx, src, h, d, &skip)?;
    for (r, why) in content_held_back(&d.on(h), LINK_FILE_MAX, true) {
        let f = cat!(d.on(h), "/", r);
        std::fs::remove_file(p(&f)).map_err(|e| failed(ctx, &cat!("remove ", f), &e))?;
        if !held.iter().any(|(x, _)| *x == r) {
            held.push((r, why));
        }
    }
    held.sort();
    for (r, why) in &held {
        say(cat!("up: not seeded: ~/", d.rel(), "/", r, " (", why, ")"));
    }
    Ok(())
}

/// Whether FILE is a picture (deskcopy::is_image) or a video (MP4/MOV's `ftyp`, WebM/Matroska's
/// EBML header) by its first bytes: what a theme's backgrounds hold, copied unread.
fn look_media(file: &[u8]) -> bool {
    use std::io::Read;
    if crate::deskcopy::is_image(file) {
        return true;
    }
    let mut b = [0u8; 8];
    let n = std::fs::File::open(p(file))
        .and_then(|mut x| x.read(&mut b))
        .unwrap_or(0);
    let b = &b[..n];
    (b.len() == 8 && &b[4..8] == b"ftyp") || b.starts_with(b"\x1a\x45\xdf\xa3")
}

/// What home_links_out copied and left out in one up (#448): seed_home resets it and says what was left
/// out once.
struct LinkPass {
    files: u64,
    bytes: u64,
    left_out: Vec<(Vec<u8>, Vec<u8>)>,
    /// where a walk stopped short (finding 752), and why
    cut: Option<(Vec<u8>, Vec<u8>)>,
    /// the box's mounts and its linked plugins, (id, dir) each (SeedPlan's), for
    /// homelinks::View::with_mounts
    mounts: Vec<(Vec<u8>, Vec<u8>)>,
    plugins: Vec<(Vec<u8>, Vec<u8>)>,
}

static LINK_PASS: std::sync::Mutex<LinkPass> = std::sync::Mutex::new(LinkPass {
    files: 0,
    bytes: 0,
    left_out: Vec::new(),
    cut: None,
    mounts: Vec::new(),
    plugins: Vec::new(),
});

/// home_links_out's caps: a picture, any other file, and all it copies in one up (deskcopy's IMAGES, and
/// its per-file cap for the rest).
const LINK_IMAGE_MAX: u64 = 32 << 20;
const LINK_FILE_MAX: u64 = 1 << 20;
const LINK_FILES: u64 = 64;
const LINK_BYTES: u64 = 128 << 20;

fn link_pass() -> std::sync::MutexGuard<'static, LinkPass> {
    LINK_PASS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// home_links_out H D (#448, finding 714): each link seed_copy brought into D (a folder of the box HOME
/// H) that leads out of the box HOME (homelinks::View::judge): into your HOME or a folder that holds
/// it, to a file you can write, to what you can write among your session's live sockets and secrets,
/// or through /proc. On the host, `omabox path --home` hands that folder to an agent's own file tools,
/// and an edit through such a link wrote there; in the box it mostly dangled (only the repo up runs
/// from is mounted). One to a file becomes a copy of it when deskcopy would copy that file (a regular
/// one, refuse_src and no secret's name on its way, a picture up to 32 MiB or another file up to 1 MiB
/// holding nothing that looks like a key; 64 files and 128 MiB in one up), else it is removed and
/// seed_home says so. A link into the box HOME, to what you cannot write (/usr/share/omarchy's), to a
/// device (/dev/null) or to a folder you can write elsewhere (/mnt/data/x) stays (finding 756).
fn home_links_out(ctx: &Ctx, h: &[u8], d: &Dest) -> Res<()> {
    home_links_under(ctx, h, d.rel())
}

/// home_links_out over REL in the box HOME H (empty: all of it, for a save restored there). A link is
/// judged by where the host resolves it (homelinks, finding 752, 756), never by its target's text; a
/// loop leads nowhere and stays. When the walk stops short (homelinks' caps), seed_home says where.
fn home_links_under(ctx: &Ctx, h: &[u8], rel: &[u8]) -> Res<()> {
    use crate::homelinks::Lead;
    let user = shell::env_or_empty("HOME");
    let Some(view) = crate::homelinks::View::new(h, &user) else {
        // (a box HOME that is there but cannot be resolved, a RAM one whose holder is gone among
        // them: never left unchecked, #520)
        let home = crate::bwrap::lexical(&user);
        if !user.is_empty() && home != b"/" && std::fs::symlink_metadata(shell::path(h)).is_ok() {
            return Err(ctx.die(cat!(
                "up: could not resolve the box HOME (",
                h,
                ") to check its links out of it"
            )));
        }
        return Ok(());
    };
    let (mounts, plugins) = {
        let lp = link_pass();
        (lp.mounts.clone(), lp.plugins.clone())
    };
    let view = view.with_mounts(mounts, plugins);
    // (each judged against the HOME as it is before any is taken out: `a -> r/home/USER/x` stays out
    // after `r -> /` is gone)
    let mut out: Vec<(Vec<u8>, crate::homelinks::Out, Option<Vec<u8>>)> = Vec::new();
    let cut =
        crate::homelinks::walk_links::<()>(&view.own, rel, crate::homelinks::UP_CAPS, |r, _| {
            let Some(o) = view.judge(r) else {
                return Ok(());
            };
            let t = std::fs::canonicalize(p(&cat!(view.own, "/", r)))
                .ok()
                .map(|t| shell::bytes(&t).to_vec());
            out.push((r.to_vec(), o, t));
            Ok(())
        })
        .unwrap_or(None);
    for (r, o, t) in out {
        let r = r.as_slice();
        let e = cat!(view.own, "/", r);
        let what = o.what();
        let why = match (&o.lead, &t) {
            (Lead::Live(_) | Lead::Proc, _) => Some(what.clone()),
            (_, None) => Some(cat!(what, ": nothing is there")),
            (_, Some(t)) => link_copy_why(t, &view.home, &view.home_r).map(|w| cat!(what, ": ", w)),
        };
        let Some(dest) = Dest::new(r) else {
            continue;
        };
        if why.is_none()
            && let Some(t) = &t
            && copy_file_in(ctx, h, &Src::desk_box(t.clone()), &dest)?
        {
            // (the copy is checked as the desk copy checks its own: no window between the check
            // and the copy, finding 701)
            let to = dest.on(h);
            let image = crate::deskcopy::is_image(&to);
            let max = if image { LINK_IMAGE_MAX } else { LINK_FILE_MAX };
            let real = std::fs::metadata(p(&to)).map_or(u64::MAX, |m| m.len());
            let refused = if image {
                None
            } else {
                desk_content_refused(&to)
            };
            let after = match refused {
                Some(w) => Some(cat!(what, ": ", w)),
                None if real > max => Some(cat!(what, ": over ", (max >> 20).to_string(), " MiB")),
                None => None,
            };
            let Some(after) = after else {
                let mut lp = link_pass();
                lp.files += 1;
                lp.bytes += real;
                continue;
            };
            std::fs::remove_file(p(&to))
                .map_err(|er| failed(ctx, &cat!("remove the copy ", to), &er))?;
            link_pass().left_out.push((r.to_vec(), after));
            continue;
        }
        // (copy_file_in may have taken the link already)
        if std::fs::symlink_metadata(p(&e)).is_ok() {
            std::fs::remove_file(p(&e))
                .map_err(|er| failed(ctx, &cat!("remove the link ", e), &er))?;
        }
        let why = why.unwrap_or_else(|| cat!(what, ": it could not be copied"));
        link_pass().left_out.push((r.to_vec(), why));
    }
    if let Some(c) = cut {
        link_pass().cut.get_or_insert((c.rel, c.why));
    }
    Ok(())
}

/// Why home_links_out does not copy T (a link's target, resolved): what deskcopy would not follow or
/// copy, or the caps; said after the link's own "it leads to T (...)".
fn link_copy_why(t: &[u8], home: &[u8], home_r: &[u8]) -> Option<Vec<u8>> {
    let Ok(m) = std::fs::metadata(p(t)) else {
        return Some(b"it could not be read".to_vec());
    };
    if !m.is_file() {
        return Some(b"not a file".to_vec());
    }
    if let Some(w) = crate::deskcopy::follow_why(home, home_r, t, t) {
        let pre = cat!("it leads to ", t, ": ");
        return Some(
            w.strip_prefix(pre.as_slice())
                .map_or(w.clone(), <[u8]>::to_vec),
        );
    }
    let image = crate::deskcopy::is_image(t);
    let max = if image { LINK_IMAGE_MAX } else { LINK_FILE_MAX };
    if m.len() > max {
        return Some(cat!("over ", (max >> 20).to_string(), " MiB"));
    }
    {
        let lp = link_pass();
        if lp.files >= LINK_FILES || lp.bytes + m.len() > LINK_BYTES {
            return Some(cat!(
                "past what one up copies (",
                LINK_FILES.to_string(),
                " files, ",
                (LINK_BYTES >> 20).to_string(),
                " MiB)"
            ));
        }
    }
    if !image && let Some(w) = desk_content_refused(t) {
        return Some(w.as_bytes().to_vec());
    }
    None
}

/// What home_links_out left out in this up, said once (#448): the first by its path in the box
/// HOME, and how many more.
fn home_links_note() {
    let (left, cut) = {
        let mut lp = link_pass();
        (std::mem::take(&mut lp.left_out), lp.cut.take())
    };
    // (finding 752: a walk cut short is said, not passed over)
    if let Some((at, why)) = cut {
        say(cat!(
            "up: note: the check for links out of the box HOME stopped at ~/",
            at,
            " (",
            why,
            "): links past it were not checked. `omabox path --home` warns of those into your HOME it finds"
        ));
    }
    let Some((first, why)) = left.first() else {
        return;
    };
    let more = if left.len() > 1 {
        cat!(" (", (left.len() - 1).to_string(), " more like it)")
    } else {
        Vec::new()
    };
    say(cat!(
        "up: note: ~/",
        first,
        " is a link out of the box HOME and is left out: ",
        why,
        more,
        ". On the host an agent editing through such a link would write where it leads"
    ));
}

/// seed_theme: the user's current theme, by seed_copy (finding 171: its links stay links). A save's
/// goes first, or the copy would merge with it.
fn seed_theme(ctx: &Ctx, look: &Look, h: &[u8]) -> Res<()> {
    let d = Dest::of(".local/state/omarchy/current/theme");
    let Some(src) = look.src(Base::Home, d.rel()) else {
        return Err(ctx.die("up: the current theme is not on seed_home's list"));
    };
    seed_theme_from(ctx, &src, h)
}

/// seed_theme with SRC the current theme's folder.
fn seed_theme_from(ctx: &Ctx, src: &Src, h: &[u8]) -> Res<()> {
    let d = Dest::of(".local/state/omarchy/current/theme");
    home_unlink(ctx, h, &d)?;
    let dst = d.on(h);
    rm_rf(&dst).map_err(|e| failed(ctx, &cat!("remove ", dst), &e))?;
    seed_copy_look(ctx, src, h, &d)?;
    let copied = std::fs::read_dir(p(&dst)).is_ok_and(|mut r| r.next().is_some());
    if !copied {
        return Err(ctx.die(cat!(
            "could not copy your current theme (",
            src.path(),
            ") into the box HOME (",
            dst,
            ")"
        )));
    }
    Ok(())
}

const PICS: [&str; 6] = [".jpg", ".jpeg", ".png", ".gif", ".bmp", ".webp"];

/// Whether NAME is a wallpaper's, as omarchy-theme-set and omarchy-theme-bg-next pick them: not
/// hidden, jpg, jpeg, png, gif, bmp or webp in any case (ASCII, finding 445).
fn wallpaper_name(n: &[u8]) -> bool {
    let l = n.to_ascii_lowercase();
    n.first().is_some_and(|&c| c != b'.')
        && PICS
            .iter()
            .any(|e| l.len() > e.len() && l.ends_with(e.as_bytes()))
}

/// seed_backgrounds THEME HOME [FIRST]: the user's own wallpapers for THEME
/// (~/.config/omarchy/backgrounds/THEME) into the box HOME at the same place (#184). Regular files
/// named as a wallpaper, none a link, each up to 64 MiB and 256 MiB in all, FIRST before the rest;
/// backgrounds/ and the folder are not followed when they are links. A save's folder goes first.
/// The names copied, in byte order where bash's glob had the locale's (finding 446).
pub fn seed_backgrounds(
    ctx: &Ctx,
    look: &Look,
    theme: &[u8],
    h: &[u8],
    first: &[u8],
) -> Res<Vec<Vec<u8>>> {
    let mut names = Vec::new();
    if !shell::re_match("^[a-zA-Z0-9][a-zA-Z0-9._-]*$", theme) {
        return Ok(names);
    }
    let Some(d) = Dest::new(&cat!(".config/omarchy/backgrounds/", theme)) else {
        return Ok(names);
    };
    let src = cat!(shell::env_or_empty("HOME"), "/.config/omarchy/backgrounds");
    let dst = d.on(h);
    home_unlink(ctx, h, &d)?;
    rm_rf(&dst).map_err(|e| failed(ctx, &cat!("remove ", dst), &e))?;
    let folder = cat!(src, "/", theme);
    if is_link(&src) || is_link(&folder) || !p(&folder).is_dir() {
        return Ok(names);
    }
    mkdir_p(ctx, &dst)?;
    let mut list: Vec<Vec<u8>> = Vec::new();
    if !first.is_empty() {
        list.push(first.to_vec());
    }
    list.extend(shell::glob(&p(&folder), false));
    let mut total: u64 = 0;
    for n in list {
        let Ok(m) = std::fs::symlink_metadata(p(&cat!(folder, "/", n))) else {
            continue;
        };
        let to = cat!(dst, "/", n);
        if !m.is_file() || there(&to) || !wallpaper_name(&n) {
            continue;
        }
        let Some(s) = look.src(Base::Home, &cat!(d.rel(), "/", n)) else {
            continue;
        };
        let size = m.len();
        if size > 64 << 20 || total + size > 256 << 20 {
            continue;
        }
        // -P: a file swapped for a link since the check is copied as that link (dangling in the box).
        if cp(&[b"-P", b"--reflink=auto", b"--", s.path(), &to], true) != 0 {
            continue;
        }
        total += size;
        names.push(n);
    }
    Ok(names)
}

/// box_background HOME THEME BG SBX: the box's current/background link (#184) for the desk's link
/// BG on theme THEME, as omarchy-theme-set would have made it in the box: to the box's copy of the
/// theme or of the user's folder for it (SBX: the box's HOME inside it, #321), never a host path;
/// else the first background the box has (by byte order where bash's sort had the locale's, finding
/// 446); no link on the desk, none in the box.
pub fn box_background(
    ctx: &Ctx,
    look: &Look,
    h: &[u8],
    t: &[u8],
    bg: &[u8],
    sbx: &[u8],
) -> Res<()> {
    let home = shell::env_or_empty("HOME");
    let cur = ".local/state/omarchy/current";
    let oc = cat!(home, "/.config/omarchy");
    let o = readlink_f(&oc).unwrap_or(oc);
    let mut n: Vec<u8> = Vec::new();
    if !t.is_empty() {
        for pre in [
            cat!(home, "/.config/omarchy/backgrounds/", t, "/"),
            cat!(o, "/backgrounds/", t, "/"),
        ] {
            if let Some(rest) = bg.strip_prefix(pre.as_slice()) {
                if !rest.contains(&b'/') {
                    n = rest.to_vec();
                    break;
                }
            }
        }
    }
    let names = if t.is_empty() {
        Vec::new()
    } else {
        seed_backgrounds(ctx, look, t, h, &n)?
    };
    let link = cat!(h, "/", cur, "/background");
    let rm = |ctx: &Ctx| rm_f(&link).map_err(|e| failed(ctx, &cat!("remove ", link), &e));
    if bg.is_empty() {
        return rm(ctx);
    }
    // (`${BG#*/current/theme/}`, when BG has it)
    let theme_part = |b: &[u8]| -> Option<Vec<u8>> {
        let k = b"/current/theme/";
        let i = b.windows(k.len()).position(|w| w == k)?;
        Some(b[i + k.len()..].to_vec())
    };
    let mut to: Vec<u8> = Vec::new();
    if !n.is_empty() && names.contains(&n) {
        to = cat!(".config/omarchy/backgrounds/", t, "/", n);
    } else if let Some(rest) = theme_part(bg).filter(|r| there(&cat!(h, "/", cur, "/theme/", r))) {
        to = cat!(cur, "/theme/", rest);
    } else {
        // (find's: regular files, no links, hidden ones too, a wallpaper's ending in any case)
        let mut found: Vec<Vec<u8>> = Vec::new();
        let mut starts: Vec<Vec<u8>> = Vec::new();
        if !t.is_empty() {
            starts.push(cat!(".config/omarchy/backgrounds/", t, "/"));
        }
        starts.push(cat!(cur, "/theme/backgrounds/"));
        for s in starts {
            let Ok(rd) = std::fs::read_dir(p(&cat!(h, "/", s))) else {
                continue;
            };
            for e in rd.flatten() {
                let name = shell::bytes(std::path::Path::new(&e.file_name())).to_vec();
                let l = name.to_ascii_lowercase();
                let pic = PICS.iter().any(|x| l.ends_with(x.as_bytes()));
                if pic && e.file_type().is_ok_and(|f| f.is_file()) {
                    found.push(cat!(s, name));
                }
            }
        }
        found.sort();
        if let Some(f) = found.first() {
            to = f.clone();
        }
    }
    if to.is_empty() {
        return rm(ctx);
    }
    // (ln -sfn: the link replaced; at a real folder, made inside it, as ln does)
    let at = if p(&link).is_dir() && !is_link(&link) {
        cat!(link, "/", shell::basename(&to))
    } else {
        link.clone()
    };
    rm_f(&at).map_err(|e| failed(ctx, &cat!("remove ", at), &e))?;
    let to = link_target(h, &at, sbx, &to);
    std::os::unix::fs::symlink(p(&to), p(&at)).map_err(|e| failed(ctx, &cat!("link ", at), &e))
}

/// What a link omabox makes at AT (on the host, in the box HOME H) to REL (a path in the box HOME)
/// holds: SBX/REL, the path the box sees, in a box whose HOME is /home/sbx; in a desk box, whose
/// HOME is at the user's own HOME path (#321), REL relative to AT's folder (`../` up to the HOME),
/// so that on the host the link leads into the box's folder, never into the user's real HOME (an
/// agent following it from `path --home` would edit real files; finding 710).
pub fn link_target(h: &[u8], at: &[u8], sbx: &[u8], rel: &[u8]) -> Vec<u8> {
    let under = crate::paths::under(at, h).filter(|r| !r.is_empty());
    match under {
        Some(r) if sbx != crate::boxes::SBX_HOME.as_bytes() => {
            let ups = r
                .split(|&c| c == b'/')
                .filter(|x| !x.is_empty())
                .count()
                .saturating_sub(1);
            cat!("../".repeat(ups), rel)
        }
        _ => cat!(sbx, "/", rel),
    }
}

/// `git -C DIR rev-parse ARGS...`: its answer, or None.
fn git_rev_parse(dir: &[u8], args: &[&str]) -> Option<Vec<u8>> {
    let mut c = crate::sig::command("git");
    c.arg("-C").arg(p(dir)).arg("rev-parse").args(args);
    c.stdin(Stdio::null()).stderr(Stdio::null());
    match crate::sig::run_output(c) {
        Ok((0, out)) => Some(shell::strip_nl(&out)),
        _ => None,
    }
}

/// theme_snapshot_note THEME_DIR TOP (#170): a theme seed_home copied from a link into TOP (the repo
/// up runs from) or into another checkout of it is a snapshot, made now; --theme-dir gives a live one.
pub fn theme_snapshot_note(dir: &[u8], top: &[u8]) {
    let link = dir.strip_suffix(b"/").unwrap_or(dir);
    if !is_link(link) || top.is_empty() {
        return;
    }
    let Some(t) = readlink_f(link) else { return };
    let name = shell::basename(link);
    if crate::paths::below(&t, top) {
        say(cat!(
            "note: theme ",
            name,
            " is a copy of ",
            t,
            " made now: edits after this do not reach the box. up --theme-dir ",
            t,
            " gives a live one"
        ));
        return;
    }
    // Another checkout: git is asked only outside ai-jail (repo_top's reason: a jail's .git/config
    // runs here).
    if in_jail() {
        return;
    }
    let common = ["--path-format=absolute", "--git-common-dir"];
    let (Some(tc), Some(cc)) = (git_rev_parse(&t, &common), git_rev_parse(top, &common)) else {
        return;
    };
    if tc != cc {
        return;
    }
    let Some(ttop) = git_rev_parse(&t, &["--show-toplevel"]) else {
        return;
    };
    let inner = crate::paths::under(&t, &ttop)
        .filter(|r| !r.is_empty())
        .unwrap_or(&t);
    let mine = cat!(top, "/", inner);
    let own = if p(&mine).is_dir() {
        mine
    } else {
        b"DIR".to_vec()
    };
    say(cat!(
        "note: theme ",
        name,
        " is a copy of ",
        t,
        ", in another checkout (",
        ttop,
        "), not this one (",
        top,
        "), made now. up --theme-dir ",
        own,
        " gives a live one"
    ));
}

/// `sed 's/[][\.*^$+?(){}|/]/\\&/g'`: a name as a regex of itself.
fn re_escape(n: &[u8]) -> Vec<u8> {
    let mut o = Vec::new();
    for &c in n {
        if b"[]\\.*^$+?(){}|/".contains(&c) {
            o.push(b'\\');
        }
        o.push(c);
    }
    o
}

/// Whether seed_copy leaves the entry named N out, so the content check need not read it: at the
/// top, every hidden name (`set -- *` gives tar none); below, what tar's excludes take, `.[!.]*`
/// (a dot then anything but a dot: `..x` is copied), node_modules and api-keys.env.
fn seed_copy_leaves_out(n: &[u8], top: bool) -> bool {
    let hidden = if top {
        n.starts_with(b".")
    } else {
        n.len() >= 2 && n[0] == b'.' && n[1] != b'.'
    };
    hidden || n == b"node_modules" || n == b"api-keys.env"
}

/// The largest file of the desk's extensions/ extensions_held_back looks into (and so seeds).
const EXTENSION_FILE_MAX: u64 = 8 << 20;

/// What of the desk's extensions/ (SRC) stays out of the box by what it holds (finding 458): each
/// regular file seed_copy would copy (no hidden name, no node_modules or api-keys.env on its way; a
/// link is copied as the link, its target never read) that desk_content_refused refuses, as
/// (`NAME/...` from its top, why). seed_copy's SKIP takes the paths. 4096 files at most are looked at;
/// past that the rest are held back too (a plugin's settings are a handful). A file over
/// EXTENSION_FILE_MAX is held back unread: grep -z holds a whole file as one record (finding 758).
fn extensions_held_back(src: &[u8]) -> Vec<(Vec<u8>, &'static str)> {
    content_held_back(src, EXTENSION_FILE_MAX, false)
}

/// extensions_held_back's walk, with FILE_MAX the largest file looked into; MEDIA: a picture or a
/// video (look_media) is copied unread, whatever its size (a theme's wallpapers and intros).
fn content_held_back(src: &[u8], file_max: u64, media: bool) -> Vec<(Vec<u8>, &'static str)> {
    const MAX: usize = 4096;
    let Some(root) = readlink_f(src).filter(|r| p(r).is_dir()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = 0usize;
    let mut todo: Vec<Vec<u8>> = vec![Vec::new()];
    while let Some(rel) = todo.pop() {
        let dir = if rel.is_empty() {
            root.clone()
        } else {
            cat!(root, "/", rel)
        };
        let Ok(rd) = std::fs::read_dir(p(&dir)) else {
            continue;
        };
        let mut names: Vec<Vec<u8>> = rd
            .flatten()
            .map(|e| std::os::unix::ffi::OsStringExt::into_vec(e.file_name()))
            .collect();
        names.sort();
        for n in names {
            if seed_copy_leaves_out(&n, rel.is_empty()) {
                continue;
            }
            let r = if rel.is_empty() {
                n.clone()
            } else {
                cat!(rel, "/", n)
            };
            let full = cat!(root, "/", r);
            let Ok(m) = std::fs::symlink_metadata(p(&full)) else {
                continue;
            };
            if m.file_type().is_dir() {
                todo.push(r);
            } else if m.file_type().is_file() {
                seen += 1;
                let why = if seen > MAX {
                    Some("past the 4096 files looked at")
                } else if media && look_media(&full) {
                    None
                } else if m.len() > file_max {
                    // (the two caps it is called with: the look's and extensions/')
                    Some(if file_max == EXTENSION_FILE_MAX {
                        "over 8 MiB, not looked into"
                    } else {
                        "over 1 MiB, not looked into"
                    })
                } else {
                    desk_content_refused(&full)
                };
                if let Some(why) = why {
                    out.push((r, why));
                }
            }
        }
    }
    out.sort();
    out
}

/// seed_extensions HOME: the desk's extensions/ (plugins' settings) into the box HOME, unless
/// --no-seed extensions. Each of its files a --plugin's files name ("extensions/NAME") is said (#231):
/// that plugin's settings in the box are the desk's. Not a --desk-shell plugin's (that box is the
/// desk as it is).
pub fn seed_extensions(ctx: &Ctx, look: &Look, plan: &SeedPlan, h: &[u8]) -> Res<()> {
    if plan.no_seed("extensions") {
        return Ok(());
    }
    let Some(src) = look.src(Base::Desk, b"extensions") else {
        return Ok(());
    };
    let d = Dest::of(".config/omarchy/extensions");
    // (what looks like a key, token or password stays on the desk, said by its name: finding 458)
    let mut held = extensions_held_back(src.path());
    let skip: Vec<Vec<u8>> = held.iter().map(|(r, _)| r.clone()).collect();
    seed_copy(ctx, &src, h, &d, &skip)?;
    // (and the copy, as the desk copy checks its own: a file rewritten since it was read, finding 752)
    for (r, why) in extensions_held_back(&d.on(h)) {
        let f = cat!(d.on(h), "/", r);
        std::fs::remove_file(p(&f)).map_err(|e| failed(ctx, &cat!("remove ", f), &e))?;
        if !held.iter().any(|(x, _)| *x == r) {
            held.push((r, why));
        }
    }
    let held_shown = if src.path()
        == cat!(shell::env_or_empty("HOME"), "/.config/omarchy/extensions").as_slice()
    {
        b"your desk".to_vec()
    } else {
        src.path()
            .strip_suffix(b"/extensions")
            .unwrap_or(src.path())
            .to_vec()
    };
    for (r, why) in &held {
        say(cat!(
            "up: not seeded: extensions/",
            r,
            " from ",
            held_shown,
            " (",
            why,
            ")"
        ));
    }
    let Some(s) = readlink_f(src.path()).filter(|s| p(s).is_dir()) else {
        return Ok(());
    };
    if refuse_src_look(&s).is_some() {
        return Ok(());
    }
    let home_ext = cat!(shell::env_or_empty("HOME"), "/.config/omarchy/extensions");
    let shown = if src.path() == home_ext.as_slice() {
        b"your desk".to_vec()
    } else {
        let s = src.path();
        s.strip_suffix(b"/extensions").unwrap_or(s).to_vec()
    };
    for n in shell::glob(&p(&s), false) {
        if n == b"node_modules" || n == b"api-keys.env" {
            continue; // (seed_copy leaves them out)
        }
        if !there(&cat!(d.on(h), "/", n)) {
            continue;
        }
        let pat = cat!("extensions/", re_escape(&n), "([^A-Za-z0-9_.-]|$)");
        let mut ids: Vec<&[u8]> = Vec::new();
        for (id, dir) in &plan.plugins {
            if listed(&plan.desk_ids, id) {
                continue;
            }
            let rc = grep(&[
                b"-rqsIE",
                b"--exclude-dir=.git",
                b"--exclude-dir=node_modules",
                b"-e",
                &pat,
                b"--",
                &cat!(dir, "/"),
            ]);
            if rc == 0 {
                ids.push(id);
            }
        }
        let Some(first) = ids.first() else { continue };
        let line = if ids.len() == 1 {
            cat!("plugin ", first, " reads it")
        } else {
            cat!("plugins ", ids.join(&b' '), " read it")
        };
        say(cat!(
            "up: seeded extensions/",
            n,
            " from ",
            shown,
            ": ",
            line,
            " (--no-seed extensions starts without it)"
        ));
    }
    Ok(())
}

/// seed_fonts HOME (#261, finding 380): the desk's user fonts, ~/.local/share/fonts and ~/.fonts,
/// each to be mounted read-only at the same place in the box HOME (there from the box's first
/// process, so fontconfig finds them). Not with --no-seed fonts, nor in a --stock box (a --clean one
/// too) unless --keep fonts. Said: what goes in, what does not and why, and the links in them that
/// lead out of them (nowhere in the box). DESK_FONTS: (the folder resolved, its place in the box
/// HOME) each.
pub fn seed_fonts(ctx: &Ctx, plan: &SeedPlan, h: &[u8]) -> Res<Vec<(Vec<u8>, Vec<u8>)>> {
    let mut fonts = Vec::new();
    if plan.no_seed("fonts") || (plan.stock || plan.clean) && !plan.clean_has("fonts") {
        return Ok(fonts);
    }
    let look = Look {
        omarchy: &plan.omarchy,
    };
    let dh = desk_home();
    let home = shell::env_or_empty("HOME");
    let mut mounted: Vec<Vec<u8>> = Vec::new();
    for rel in [".local/share/fonts", ".fonts"] {
        let Some(src) = look.src(Base::DeskHome, rel.as_bytes()) else {
            continue;
        };
        let src = src.path().to_vec();
        let shown = if dh == home {
            cat!("~/", rel)
        } else {
            src.clone()
        };
        if !there(&src) {
            continue;
        }
        let Some(r) = readlink_e(&src).filter(|r| p(r).is_dir()) else {
            say(cat!(
                "up: not mounting ",
                shown,
                ": not a folder (or a link to none)"
            ));
            continue;
        };
        if let Some(why) = refuse_src(&src) {
            say(cat!("up: not mounting ", shown, ": ", why));
            continue;
        }
        let d = Dest::of(rel);
        home_unlink(ctx, h, &d)?;
        if std::fs::read_dir(p(&d.on(h))).is_ok_and(|mut e| e.next().is_some()) {
            say(cat!(
                "up: not mounting ",
                shown,
                ": the box HOME has a ",
                rel,
                " of its own (the save's or a --seed's), which it keeps"
            ));
            continue;
        }
        mkdir_p(ctx, &d.on(h))?;
        fonts.push((r.clone(), rel.as_bytes().to_vec()));
        mounted.push(shown.clone());
        let (mut n, mut first) = (0usize, Vec::new());
        links_out(&r, &r, &mut n, &mut first);
        if n != 1 {
            first.extend_from_slice(b", ...");
        }
        if n > 0 {
            say(cat!(
                "up: ",
                n.to_string(),
                " link(s) in ",
                shown,
                " lead out of it, so they lead nowhere in the box (",
                first,
                ")"
            ));
        }
    }
    if !mounted.is_empty() {
        say(cat!(
            "up: your desk's fonts are in the box, read-only: ",
            mounted.join(&b' '),
            " (--no-seed fonts starts without them)"
        ));
    }
    Ok(fonts)
}

/// The links under DIR (find -type l, in find's order: each folder's entries as read, a folder
/// walked where it is met) that lead out of ROOT and not into /usr: how many, and the first as
/// "REL -> TARGET". A link broken on the desk too is left out.
fn links_out(root: &[u8], dir: &[u8], n: &mut usize, first: &mut Vec<u8>) {
    let Ok(rd) = std::fs::read_dir(p(dir)) else {
        return;
    };
    for e in rd.flatten() {
        let l = cat!(dir, "/", shell::bytes(std::path::Path::new(&e.file_name())));
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            let Some(t) = readlink_e(&l) else { continue };
            if crate::paths::at_or_under(&t, root) || crate::paths::at_or_under(&t, b"/usr") {
                continue;
            }
            *n += 1;
            if first.is_empty() {
                let rel = crate::paths::under(&l, root)
                    .filter(|r| !r.is_empty())
                    .unwrap_or(&l);
                *first = cat!(rel, " -> ", t);
            }
        } else if ft.is_dir() {
            links_out(root, &l, n, first);
        }
    }
}

/// A file's lines as grep and sed read them (the last one need not end in a newline).
fn text_lines(t: &[u8]) -> Vec<&[u8]> {
    let mut v: Vec<&[u8]> = t.split(|&c| c == b'\n').collect();
    if t.ends_with(b"\n") || t.is_empty() {
        v.pop();
    }
    v
}

/// bar_seed_note DESK KEEP NOTIFY PAGERS (#250): what up says when the box's bar is the desk's
/// and not --stock-bar's: its layout, when the desk's shell.json made fit has another `bar` than
/// Omarchy's made fit the same way, and its shell.toml, when that sets anything, by its tables.
/// Names only, never a value.
pub fn bar_seed_note(desk: &[u8], omarchy: &[u8], keep: &[u8], notify: bool, pagers: &[u8]) {
    let stock = cat!(omarchy_or(omarchy), "/config/omarchy/shell.json");
    let mut what: Vec<Vec<u8>> = Vec::new();
    let dj = cat!(desk, "/shell.json");
    if p(&dj).is_file() && p(&stock).is_file() {
        let bar = |f: &[u8]| -> Vec<u8> {
            let Ok(input) = std::fs::read(p(f)) else {
                return Vec::new();
            };
            let r = shelljson::shell_json_filter(keep, notify, pagers, &input);
            if !r.ok() {
                return Vec::new();
            }
            let b = crate::jq::tool(
                "jq",
                &[b"-cS".as_slice(), b".bar // null"],
                Some(&r.out),
                crate::jq::Err::Null,
            );
            if b.ok() { b.text() } else { Vec::new() }
        };
        let (mine, theirs) = (bar(&dj), bar(&stock));
        if !mine.is_empty() && mine != b"null" && mine != theirs {
            what.push(b"shell.json layout".to_vec());
        }
    }
    let toml = cat!(desk, "/shell.toml");
    if let Some(t) = std::fs::read(p(&toml)).ok().filter(|_| p(&toml).is_file()) {
        let lines = text_lines(&t);
        if lines
            .iter()
            .any(|l| !shell::re_match("^[[:space:]]*(#.*)?$", l))
        {
            let mut tables: Vec<Vec<u8>> = Vec::new();
            for l in &lines {
                if let Some(name) = shell::re_group(
                    r"^[[:space:]]*\[+[[:space:]]*([A-Za-z0-9_.-]+)[[:space:]]*\]+",
                    l,
                    1,
                ) {
                    let t = cat!("[", name, "]");
                    if !tables.contains(&t) {
                        tables.push(t);
                    }
                }
            }
            let mut w = b"shell.toml".to_vec();
            if !tables.is_empty() {
                w = cat!(w, " ", tables.join(&b", "[..]));
            }
            what.push(w);
        }
    }
    let Some(w0) = what.first() else { return };
    let shown = if desk == cat!(shell::env_or_empty("HOME"), "/.config/omarchy").as_slice() {
        b"your desk".to_vec()
    } else {
        desk.to_vec()
    };
    let more = what.get(1).map(|w| cat!(" and ", w)).unwrap_or_default();
    say(cat!(
        "up: seeded the bar from ",
        shown,
        ": its ",
        w0,
        more,
        " (--stock-bar starts from Omarchy's default)"
    ));
}

/// Credential files by exact name (lowercase), kept out whatever they hold when read: their formats
/// can keep a password or token under a name the content check does not know (npm's `_auth`, a
/// `.netrc`'s `password` with no `=`), finding 748.
const SECRET_FILES: &[&str] = &[
    ".netrc",
    ".pgpass",
    ".npmrc",
    ".pypirc",
    ".vault-token",
    "rclone.conf",
    "credentials.toml",
];

/// Why a file with a secret's name stays out (desk_name_refused, desk_box_name_refused).
pub const SECRET_NAME: &str = "a secret's name";

/// A name holding a byte below 0x20 (a newline, a tab): the desk walks report what they copied and
/// skipped in `copied REL` / `skipped REL<TAB>WHY` lines read back, which such a name would forge
/// (#526).
fn control_refused(name: &[u8]) -> Option<&'static str> {
    name.iter()
        .any(|&c| c < 0x20)
        .then_some("a control character in its name")
}

/// V for one field of a walk's report line: each byte below 0x20 written `?` (a skipped name or a
/// link's target never breaks its line, #526).
pub fn one_line(v: &[u8]) -> Vec<u8> {
    v.iter().map(|&c| if c < 0x20 { b'?' } else { c }).collect()
}

/// desk_name_refused NAME: why a desk file or folder stays out of a box by its name, or None: a
/// secret's, a git dir (its config can hold credentials), a backup. Lowered as Unicode where the
/// name is UTF-8 (`${1,,}` in a UTF-8 locale: the Kelvin sign is a `k`), else as ASCII.
pub fn desk_name_refused(name: &[u8]) -> Option<&'static str> {
    if let Some(why) = control_refused(name) {
        return Some(why);
    }
    let n: Vec<u8> = match std::str::from_utf8(name) {
        Ok(s) => s.to_lowercase().into_bytes(),
        Err(_) => name.to_ascii_lowercase(),
    };
    let has = |x: &&str| crate::exit::contains(&n, x.as_bytes());
    let ends = |x: &&str| n.ends_with(x.as_bytes());
    let starts = |x: &&str| n.starts_with(x.as_bytes());
    let secret = n == b"api-keys.env"
        || ends(&".env")
        || starts(&".env.")
        || [
            "key",
            "token",
            "secret",
            "credential",
            "passw",
            "auth",
            "cookie",
            "session",
            "private",
        ]
        .iter()
        .any(has)
        || [".pem", ".p12", ".pfx", ".gpg", ".asc", ".kdbx", ".age"]
            .iter()
            .any(ends)
        || ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"]
            .iter()
            .any(starts)
        || SECRET_FILES.iter().any(|x| n == x.as_bytes());
    if secret {
        return Some(SECRET_NAME);
    }
    if n == b".git" {
        return Some("a git dir (its config can hold credentials)");
    }
    // (`*.bak[-._0-9]*`)
    let bak_more = n
        .windows(5)
        .any(|w| w.starts_with(b".bak") && (w[4].is_ascii_digit() || b"-._".contains(&w[4])));
    if bak_more || [".bak", "~", ".swp", ".orig", ".old"].iter().any(ends) {
        return Some("a backup");
    }
    None
}

/// desk_box_name_refused NAME (#321 step 2): desk_name_refused for a desk box's copy, looser where a
/// desktop's own files need it: a bare `key`, `session` or `auth` in a name is no secret's
/// (keybinds.lua, DankMaterialShell's session.json), and every file it lets in still has its content
/// checked. A secret's exact names, its endings (.pem .p12 .pfx .gpg .asc .kdbx .key .env), `id_*`,
/// token, secret, credential, passw, cookie, private and api[-_]key stay out, as do a repo's
/// metadata dir and backups.
pub fn desk_box_name_refused(name: &[u8]) -> Option<&'static str> {
    if let Some(why) = control_refused(name) {
        return Some(why);
    }
    let n: Vec<u8> = match std::str::from_utf8(name) {
        Ok(s) => s.to_lowercase().into_bytes(),
        Err(_) => name.to_ascii_lowercase(),
    };
    let has = |x: &&str| crate::exit::contains(&n, x.as_bytes());
    let ends = |x: &&str| n.ends_with(x.as_bytes());
    let secret = ["api-keys.env", "authorized_keys", "known_hosts"]
        .iter()
        .chain(SECRET_FILES)
        .any(|x| n == x.as_bytes())
        || n.starts_with(b".env.")
        || n.starts_with(b"id_")
        || [
            "token",
            "secret",
            "credential",
            "passw",
            "cookie",
            "private",
            "api_key",
            "api-key",
            "apikey",
        ]
        .iter()
        .any(has)
        || [
            ".env", ".pem", ".p12", ".pfx", ".gpg", ".asc", ".kdbx", ".key", ".age",
        ]
        .iter()
        .any(ends);
    if secret {
        return Some(SECRET_NAME);
    }
    match desk_name_refused(name) {
        Some(w) if w != SECRET_NAME => Some(w),
        _ => None,
    }
}

/// What desk_content_refused greps for, over the whole file at once (`grep -z`: a call whose value is
/// on the next line matches, finding 756): a key, token, secret, password or credential given a value
/// (the key ends in the word, or in it and `_ID`, `_2` or `_V2`; `_PASS`/`_PW` names; the value 6+
/// characters: finding 320) after `:` or `=` on its line, a Lua table's `["NAME"] = "VALUE"`, or set as
/// an environment variable by Hyprland's `hl.env("NAME", "VALUE")` (or a `setenv("NAME", "VALUE")`,
/// over lines) and `env = NAME,VALUE` (a name ending in KEY, TOKEN, SECRET, PASSWORD, CREDENTIALS,
/// AUTH, PASS or PW, with those suffixes: finding 748; a bare `,` after the word is a list's, not a
/// value's), an ini's line `pass = VALUE` (rclone), a bearer token, a private key, a URL holding a
/// password (`scheme://user:pass@`, `scheme://:pass@`) or a key as its user (`https://KEY@host`,
/// Sentry's), or a token-shaped string (GitHub, GitLab, Slack, OpenAI and Anthropic, AWS, Google,
/// Hugging Face, Groq, xAI, Stripe, npm, Grafana, Perplexity, Replicate, Tavily, a JWT). With `-z` a
/// line's end is a newline, which `[[:blank:]]` never matches and `[[:space:]]` does.
macro_rules! secret_rest {
    () => {
        concat!(
            r#"|(hl\.env|setenv|putenv)[[:space:]]*\([[:space:]]*["'][A-Za-z0-9_.-]*(key|token|secret|passw(or)?d|credentials?|auth|[_.-](pass|pw))(_(id|[0-9]+|v[0-9]+))?["'][[:space:]]*,[[:space:]]*["']?[^"',[:space:]]{6,}"#,
            r#"|\[[[:blank:]]*["'][A-Za-z0-9_.-]*(key|token|secret|passw(or)?d|credentials?|auth|[_.-](pass|pw))(_(id|[0-9]+|v[0-9]+))?["'][[:blank:]]*\][[:blank:]]*=[[:blank:]]*["'][^"',[:space:]]{6,}"#,
            r#"|(^|[[:space:]])env[[:blank:]]*=[[:blank:]]*[A-Za-z0-9_.-]*(key|token|secret|passw(or)?d|credentials?|auth|[_.-](pass|pw))(_(id|[0-9]+|v[0-9]+))?[[:blank:]]*,[[:blank:]]*["']?[^"',[:space:]]{6,}"#,
            r#"|(^|[^[:print:][:blank:]])[[:blank:]]*pass[[:blank:]]*=[[:blank:]]*[A-Za-z0-9_-]{6,}[[:blank:]]*([^[:print:][:blank:]]|$)"#,
            r#"|bearer[[:blank:]]+[A-Za-z0-9._-]{16,}"#,
            r#"|-----BEGIN [A-Z ]*PRIVATE KEY"#,
            r#"|(^|[^A-Za-z0-9])(ghp|gho|ghs|ghu|ghr|github_pat|glpat|xox[abpr]|sk|sk-ant)[-_][A-Za-z0-9_-]{16,}"#,
            r#"|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{35}"#,
            r#"|(^|[^A-Za-z0-9])(hf_[A-Za-z0-9]{30,}|gsk_[A-Za-z0-9]{20,}|xai-[A-Za-z0-9]{20,}|npm_[A-Za-z0-9]{30,}|[rs]k_live_[A-Za-z0-9]{16,}|glsa_[A-Za-z0-9_]{20,}|pplx-[A-Za-z0-9]{20,}|r8_[A-Za-z0-9]{20,}|tvly-[A-Za-z0-9-]{20,})"#,
            r#"|(^|[^A-Za-z0-9_-])eyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\."#,
            r#"|[a-z][a-z0-9+.-]*://[A-Za-z0-9._%+~-]*:[^]/[:space:]@"'()[{}|*?^$\]+@"#,
            r#"|[a-z][a-z0-9+.-]*://[A-Za-z0-9_-]{16,}@"#,
        )
    };
}
const SECRET_ERE: &str = concat!(
    r#"(api[_-]?key|(secret[_-]?)?access[_-]?key|secret([_-]?key)?|token|passw(or)?d|credentials?|authorization|[_-](pass|pw))(_(id|[0-9]+|v[0-9]+))?["']?\]?[[:blank:]]*[:=][[:blank:]]*["']?[^"',[:space:]]{6,}"#,
    secret_rest!(),
);

/// SECRET_ERE for a program's own source (#628): the same, but its first form, a word given a value,
/// only where the value is one quoted run of 16 or more characters, as a key is written. In code
/// `password: field.text` is a binding and `"Password": "Senha:"` a text; a short password written into a
/// source file is what this lets by.
const SOURCE_ERE: &str = concat!(
    r#"(api[_-]?key|(secret[_-]?)?access[_-]?key|secret([_-]?key)?|token|passw(or)?d|credentials?|authorization|[_-](pass|pw))(_(id|[0-9]+|v[0-9]+))?["']?\]?[[:blank:]]*[:=][[:blank:]]*["'][A-Za-z0-9_+/=.~-]{16,}["']"#,
    secret_rest!(),
);

/// desk_content_refused FILE: why a desk file stays out of a box by what it holds, or None; one that
/// cannot be read stays out too. Nothing of what matched is said. grep runs it as bash's does
/// (`LC_ALL=C grep -aqizE`): the same regex engine, so the same answer.
pub fn desk_content_refused(file: &[u8]) -> Option<&'static str> {
    content_refused_by(SECRET_ERE, file)
}

/// desk_content_refused for a file source_file takes.
pub fn source_content_refused(file: &[u8]) -> Option<&'static str> {
    content_refused_by(SOURCE_ERE, file)
}

/// Whether the file R (its path from the program's folder) is a program's own source, for a shell whose
/// folder is a Quickshell config (#628): QML, JavaScript or a shader by its ending, or a translation, a
/// .json in a folder named for them. Its name is then no reason to leave it out (PasswordChars.qml,
/// id_ID.json), and what it holds is judged by source_content_refused.
pub fn source_file(r: &[u8]) -> bool {
    let l = r.to_ascii_lowercase();
    let ends = |x: &&str| l.ends_with(x.as_bytes());
    if [".qml", ".js", ".mjs", ".frag", ".vert"].iter().any(ends) {
        return true;
    }
    let mut up = l.rsplit(|&c| c == b'/').skip(1);
    l.ends_with(b".json")
        && up.any(|d| {
            [
                "translations",
                "i18n",
                "locale",
                "locales",
                "lang",
                "languages",
            ]
            .iter()
            .any(|n| d == n.as_bytes())
        })
}

fn content_refused_by(ere: &str, file: &[u8]) -> Option<&'static str> {
    match grep(&[b"-aqizE", b"--", ere.as_bytes(), file]) {
        0 => Some("it holds what looks like a key, token or password"),
        1 => None,
        _ => Some("it could not be read"),
    }
}

/// desk_files' walk: its caps and what it says.
struct DeskWalk<'a> {
    ctx: &'a Ctx,
    root: Vec<u8>,
    h: Option<&'a [u8]>,
    total: u64,
    count: u64,
    out: Vec<u8>,
}

impl DeskWalk<'_> {
    fn skipped(&mut self, r: &[u8], why: &[u8]) {
        self.out
            .extend(cat!("skipped ", one_line(r), "\t", one_line(why), "\n"));
    }

    /// The entries of DESK/REL: `*`, then `.[!.]*`, then `..?*`, each in byte order (finding 446).
    fn walk(&mut self, rel: &[u8], depth: u32) -> Res<()> {
        let dir = if rel.is_empty() {
            self.root.clone()
        } else {
            cat!(self.root, "/", rel)
        };
        let mut all: Vec<Vec<u8>> = std::fs::read_dir(p(&dir))
            .map(|rd| {
                rd.flatten()
                    .map(|e| shell::bytes(std::path::Path::new(&e.file_name())).to_vec())
                    .collect()
            })
            .unwrap_or_default();
        all.sort();
        all.sort_by_key(|n| match n.as_slice() {
            [b'.', b'.', ..] => 2,
            [b'.', ..] => 1,
            _ => 0,
        });
        for name in all {
            self.entry(rel, &dir, &name, depth)?;
        }
        Ok(())
    }

    fn entry(&mut self, rel: &[u8], dir: &[u8], name: &[u8], depth: u32) -> Res<()> {
        let e = cat!(dir, "/", name);
        let mut r = if rel.is_empty() {
            name.to_vec()
        } else {
            cat!(rel, "/", name)
        };
        if rel.is_empty() {
            match name {
                b"shell.json" | b"plugins" | b"themes" | b"backgrounds" | b"branding"
                | b"extensions" => return Ok(()),
                b"hooks" => {
                    self.skipped(b"hooks/", b"your scripts (Omarchy runs them on its events)");
                    return Ok(());
                }
                _ => {}
            }
        }
        if let Some(why) = desk_name_refused(name) {
            if !is_link(&e) && p(&e).is_dir() {
                r.push(b'/');
            }
            self.skipped(&r, why.as_bytes());
            return Ok(());
        }
        let mut t = e.clone();
        if is_link(&e) {
            let Some(to) = readlink_e(&e) else {
                self.skipped(&r, b"a link that leads nowhere");
                return Ok(());
            };
            let Some(trel) = crate::paths::under(&to, &self.root).filter(|r| !r.is_empty()) else {
                self.skipped(&r, b"a link out of the folder (not followed)");
                return Ok(());
            };
            if p(&to).is_dir() {
                self.skipped(&r, b"a link to a folder (not followed)");
                return Ok(());
            }
            let top = trel.split(|&c| c == b'/').next().unwrap_or_default();
            let mut why: Vec<u8> = Vec::new();
            let seeded: [&[u8]; 6] = [
                b"hooks",
                b"plugins",
                b"themes",
                b"backgrounds",
                b"branding",
                b"extensions",
            ];
            if seeded.contains(&top) {
                why = cat!("a link into ", top, "/");
            }
            // (`IFS=/ read -ra`: the parts up to a newline)
            let line = trel.split(|&c| c == b'\n').next().unwrap_or_default();
            for seg in line.split(|&c| c == b'/') {
                if !why.is_empty() {
                    break;
                }
                if let Some(w) = desk_name_refused(seg) {
                    why = cat!("a link to ", trel, ": ", w);
                }
            }
            if !why.is_empty() {
                self.skipped(&r, &why);
                return Ok(());
            }
            t = to.clone();
        }
        if p(&t).is_dir() {
            if depth >= 8 {
                self.skipped(&cat!(r, "/"), b"more than 8 folders deep");
            } else {
                self.walk(&r, depth + 1)?;
            }
            return Ok(());
        }
        let Some(m) = std::fs::metadata(p(&t)).ok().filter(|m| m.is_file()) else {
            self.skipped(&r, b"not a regular file");
            return Ok(());
        };
        let size = m.len();
        if size > 1_048_576 {
            self.skipped(&r, b"over 1 MiB");
            return Ok(());
        }
        if self.total + size > 16_777_216 || self.count >= 1000 {
            self.skipped(&r, b"over the cap of 16 MiB and 1000 files in all");
            return Ok(());
        }
        if let Some(why) = desk_content_refused(&t) {
            self.skipped(&r, why.as_bytes());
            return Ok(());
        }
        if let Some(h) = self.h {
            let src = Src::desk_file(t);
            let copied = match Dest::new(&cat!(".config/omarchy/", r)) {
                Some(d) => {
                    home_unlink(self.ctx, h, &d)?;
                    let to = d.on(h);
                    p(&to)
                        .parent()
                        .is_some_and(|d| std::fs::create_dir_all(d).is_ok())
                        && rm_rf(&to).is_ok()
                        && cp(
                            &[b"--preserve=mode,timestamps", b"--", src.path(), &to],
                            false,
                        ) == 0
                }
                None => false,
            };
            if !copied {
                self.skipped(&r, b"it could not be copied");
                return Ok(());
            }
        }
        self.total += size;
        self.count += 1;
        self.out.extend(cat!("copied ", r, "\n"));
        Ok(())
    }
}

/// desk_files DESK [HOME] (#206): the desk's other Omarchy config files (what its plugins read beside
/// shell.json), copied into HOME's ~/.config/omarchy at the same place; without HOME only listed. A
/// deny-list: what seed_home makes is left to it, hooks/ never goes in, nor a secret by its name (a
/// folder's for all in it) or what it holds. Regular files only, each up to 1 MiB, 16 MiB and 1000
/// files in all, 8 folders deep; a link followed only to a file inside DESK, its target's path
/// checked as its own. "copied REL" and "skipped REL<TAB>WHY" lines, as `$(...)` has them.
pub fn desk_files(ctx: &Ctx, desk: &[u8], h: Option<&[u8]>) -> Res<Vec<u8>> {
    let mut w = DeskWalk {
        ctx,
        root: desk.to_vec(),
        h,
        total: 0,
        count: 0,
        out: Vec::new(),
    };
    w.walk(b"", 0)?;
    Ok(shell::strip_nl(&w.out))
}

/// A plugin's or theme's folder in the box HOME a --seed must not land on (#199): seed_blocked's.
pub struct Place {
    /// Its path in the box HOME (.config/omarchy/plugins/ID, .config/omarchy/themes/NAME).
    pub at: Vec<u8>,
    /// "plugin" or "theme".
    pub kind: &'static str,
    /// The plugin's id or the theme's name.
    pub name: Vec<u8>,
}

/// seed_blocked SRC REL PLACES (#199): the place a --seed of SRC at REL would write over, and how:
/// "in" (REL at or below it) or "over" (REL above it: a file, which replaces the folder holding it,
/// or a folder holding that path). Nothing of where SRC leads is said (a jailed caller's: finding
/// 257). JAIL_PATH (jail_path) follows a jailed caller's folders only inside its jail's.
pub fn seed_blocked<'a>(
    src: &[u8],
    rel: &[u8],
    places: &'a [Place],
    jail_path: &dyn Fn(&[u8]) -> Option<Vec<u8>>,
) -> Option<(&'a Place, &'static str)> {
    for x in places {
        if crate::paths::at_or_under(rel, &x.at) {
            return Some((x, "in"));
        }
        let Some(below) = crate::paths::under(&x.at, rel).filter(|r| !r.is_empty()) else {
            continue;
        };
        let mut q = cat!(src, "/", below);
        if in_jail() {
            // (`$(jail_path "${q%/*}")/${q##*/}`: the last part not followed)
            let i = q.iter().rposition(|&c| c == b'/').unwrap_or(0);
            let (dir, base) = (q[..i].to_vec(), q[i + 1..].to_vec());
            q = jail_path(&dir).map_or_else(Vec::new, |d| cat!(d, "/", base));
        }
        if !p(src).is_dir() || q.is_empty() || there(&q) {
            return Some((x, "over"));
        }
    }
    None
}

/// seed_copy_in SRC DEST: --seed's SRC into the box HOME at DEST, replacing what seed_home put there;
/// links on the way cleared first (finding 168). A folder's contents go into DEST, whose links are
/// never written through (finding 228: tar replaces a link at a folder it makes and unlinks one at a
/// file). Read from inside SRC (its folder, for a file) held open and checked to be the path checked
/// when the option was read (finding 257): a part swapped for a link since is not followed. Its links
/// then go through home_links_out's pass (finding 752).
pub fn seed_copy_in(ctx: &Ctx, h: &[u8], src: &Src, d: &Dest) -> Res<()> {
    home_unlink(ctx, h, d)?;
    let to = d.on(h);
    if let Some(parent) = p(&to).parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| failed(ctx, &cat!("make the folder of ", to), &e))?;
    }
    let s = src.path();
    let ok = if p(s).is_dir() {
        std::fs::create_dir_all(p(&to)).is_ok()
            && held_dir(s).is_some_and(|fd| {
                tar_pipe(Cwd::Held(&fd), &[b"-cf", b"-", b"."], &to, "-xpf", false) == 0
            })
    } else {
        let (dir, base) = match s.iter().rposition(|&c| c == b'/') {
            Some(0) => (b"/".to_vec(), s[1..].to_vec()),
            Some(i) => (s[..i].to_vec(), s[i + 1..].to_vec()),
            None => (b".".to_vec(), s.to_vec()),
        };
        rm_rf(&to).is_ok()
            && held_dir(&dir).is_some_and(|fd| {
                let inside = cat!("/proc/self/fd/", fd.as_raw_fd().to_string(), "/", base);
                !is_link(&inside) && cp_in(&fd, &base, &to) == 0
            })
    };
    if !ok {
        return Err(ctx.die(cat!(
            "--seed: could not copy ",
            s,
            " to ~/",
            d.rel(),
            " in the box (gone, or not what it was when checked)"
        )));
    }
    // (a folder's links came as they were: the same pass as seed_copy's, said at once; finding 752)
    let r = home_links_under(ctx, h, d.rel());
    home_links_note();
    r
}

/// `cp -a --reflink=auto -- NAME TO`, run from the folder FD holds.
fn cp_in(fd: &OwnedFd, name: &[u8], to: &[u8]) -> i32 {
    let mut c = crate::sig::command("cp");
    c.args(["-a", "--reflink=auto", "--"])
        .arg(p(name))
        .arg(p(to))
        .stdin(Stdio::null());
    from_held(&mut c, fd);
    crate::sig::run_status(c).unwrap_or(127)
}

/// copy_file_in HOME SRC DEST (#321 step 2): one regular file, SRC (a resolved path: no link in it),
/// into the box HOME at DEST as a file of its own; links on the way cleared first (finding 168).
/// Read from its folder held open and checked to be that path (finding 257), the file itself no link
/// there: a part swapped for one since it was resolved is not followed. False (nothing left at DEST)
/// when it could not be copied, or what landed is no regular file.
pub(crate) fn copy_file_in(ctx: &Ctx, h: &[u8], src: &Src, d: &Dest) -> Res<bool> {
    home_unlink(ctx, h, d)?;
    let to = d.on(h);
    if let Some(parent) = p(&to).parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| failed(ctx, &cat!("make the folder of ", to), &e))?;
    }
    rm_rf(&to).map_err(|e| failed(ctx, &cat!("remove ", to), &e))?;
    let s = src.path();
    let Some(i) = s.iter().rposition(|&c| c == b'/') else {
        return Ok(false);
    };
    let dir = if i == 0 {
        b"/".to_vec()
    } else {
        s[..i].to_vec()
    };
    let base = &s[i + 1..];
    let regular = |f: &[u8]| std::fs::symlink_metadata(p(f)).is_ok_and(|m| m.is_file());
    let ok = !base.is_empty()
        && held_dir(&dir).is_some_and(|fd| {
            let inside = cat!("/proc/self/fd/", fd.as_raw_fd().to_string(), "/", base);
            regular(&inside) && cp_in(&fd, base, &to) == 0
        })
        && regular(&to);
    if !ok {
        let _ = rm_rf(&to);
    }
    Ok(ok)
}

/// The plugins' ids as `printf '%s\n' ... | cut -f1 | jq -R . | jq -s .` has them: none is one empty
/// id, `[""]`.
fn ids_json(plan: &SeedPlan) -> Vec<u8> {
    if plan.plugins.is_empty() {
        return b"[\"\"]".to_vec();
    }
    let ids: Vec<String> = plan
        .plugins
        .iter()
        .map(|(id, _)| crate::json::quote(&String::from_utf8_lossy(id)))
        .collect();
    format!("[{}]", ids.join(",")).into_bytes()
}

const EMPTY_SHELL: &[u8] = b"{\"version\":1,\"idle\":{\"screensaver\":1000000,\"lock\":1000000}}\n";

/// `base64 -d`.
fn base64_decode(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        Some(u32::from(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        }))
    };
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let Some(v) = val(c) else { continue };
        acc = (acc << 6 | v) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).unwrap_or(0));
        }
    }
    out
}

/// Git's identity only (finding 48): never the rest of the user's git config (credential helpers,
/// tokens in URLs). From /, so a broken repo here cannot fail it. A box with no name of the user's
/// (SeedPlan::neutral, #570) gets git_neutral's instead, so a commit in it still works.
fn seed_git(h: &[u8], neutral: bool) -> Res<()> {
    for (key, own) in ["user.name", "user.email"].into_iter().zip(git_neutral()) {
        let v = if neutral {
            own
        } else {
            let mut c = crate::sig::command("git");
            c.args(["-C", "/", "config", "--global", key])
                .stdin(Stdio::null())
                .stderr(Stdio::null());
            let Ok((0, v)) = crate::sig::run_output(c) else {
                continue;
            };
            v
        };
        let mut c = crate::sig::command("git");
        c.args(["-C", "/", "config", "--file"])
            .arg(p(&cat!(h, "/.gitconfig")))
            .arg(key)
            .arg(p(&shell::strip_nl(&v)))
            .stdin(Stdio::null());
        let rc = crate::sig::run_status(c).unwrap_or(127);
        if rc != 0 {
            return Err(status_end(rc));
        }
    }
    Ok(())
}

/// A neutral box's git name and email (#570): CLEAN_USER, CLEAN_USER@CLEAN_HOST.
fn git_neutral() -> [Vec<u8>; 2] {
    [
        crate::upspec::CLEAN_USER.as_bytes().to_vec(),
        cat!(crate::upspec::CLEAN_USER, "@", crate::upspec::CLEAN_HOST),
    ]
}

/// A plain box's HOME (#247): nothing of Omarchy's (no /etc/skel, bar, theme, terminal configs,
/// branding or toggles): the session bus's service dir and git's name and email, as every box has
/// them. A save's (--from) stays as it was, but for those.
fn seed_plain(ctx: &Ctx, plan: &SeedPlan, h: &[u8]) -> Res<Vec<u8>> {
    for rel in [
        ".local/share/dbus-1/services",
        ".gitconfig",
        ".gitconfig.lock",
    ] {
        home_unlink(ctx, h, &Dest::of(rel))?;
    }
    mkdir_p(ctx, &cat!(h, "/.local/share/dbus-1/services"))?;
    seed_git(h, plan.neutral())?;
    Ok(Vec::new())
}

/// seed_home: the box's fake HOME, H (`$D/home`): the user's Omarchy look, no secrets. /etc/skel
/// first (a new user's HOME but nvim's plugins and the XDG autostart entries; not over a save's),
/// then the bar (the user's shell.json with only the built-in widgets and the mounted plugins, each
/// placed where its manifest says; --stock-bar: Omarchy's; --desk-shell: the desk's as it is), the
/// theme, terminal configs, branding, extensions, themes, toggles, git's name and email. Idle held
/// off (no screensaver or lock without real input: finding 10). DESK_FILES: what --desk-shell
/// copied and skipped, for box.json.
pub fn seed_home(ctx: &Ctx, plan: &SeedPlan, h: &[u8]) -> Res<Vec<u8>> {
    *link_pass() = LinkPass {
        files: 0,
        bytes: 0,
        left_out: Vec::new(),
        cut: None,
        mounts: plan.mounts.clone(),
        plugins: plan
            .plugins
            .iter()
            .filter(|(id, _)| plan.linked.contains(id))
            .cloned()
            .collect(),
    };
    // A save made before #448, or with a link planted in it, may hold links into your HOME: the same
    // pass over all of it, whatever box it is restored in (finding 752: an Omarchy box's save in a
    // desk box too; omabox's own links in a desk HOME are relative, finding 710, and stay).
    let r = if plan.from {
        home_links_under(ctx, h, b"").and_then(|()| seed_home_look(ctx, plan, h))
    } else {
        seed_home_look(ctx, plan, h)
    };
    home_links_note();
    r
}

/// seed_home's work; seed_home says what home_links_out left out after it.
fn seed_home_look(ctx: &Ctx, plan: &SeedPlan, h: &[u8]) -> Res<Vec<u8>> {
    if plan.plain {
        let out = seed_plain(ctx, plan, h)?;
        // A desk box (#321 step 2): the user's desktop, before --seed's (which win).
        if plan.desk_box {
            return crate::deskcopy::copy(ctx, plan, h);
        }
        return Ok(out);
    }
    let look = Look {
        omarchy: &plan.omarchy,
    };
    let home = shell::env_or_empty("HOME");
    let state = cat!(home, "/.local/state/omarchy/current");
    let omarchy = omarchy_or(&plan.omarchy);
    if !plan.from && p(b"/etc/skel/.config/omarchy").is_dir() {
        if let Some(skel) = look.src(Base::Skel, b".") {
            let rc = tar_pipe(
                Cwd::Path(skel.path()),
                &[
                    b"--exclude=./.local/share/nvim",
                    b"--exclude=./.config/autostart",
                    b"-cf",
                    b"-",
                    b".",
                ],
                h,
                "-xf",
                false,
            );
            if rc != 0 {
                return Err(status_end(rc));
            }
        }
    }
    // Every path written below is cleared of links first (a save's, finding 168).
    for rel in [
        ".config/omarchy/plugins",
        ".config/omabox",
        ".local/state/omarchy/indicators",
        ".local/share/dbus-1/services",
        ".config/omarchy/shell.toml",
        ".config/omarchy/shell.json",
        ".config/omarchy/shell.json.new",
        ".local/state/omarchy/current/theme",
        ".local/state/omarchy/current/theme.name",
        ".local/state/omarchy/current/background",
        ".local/state/omarchy/toggles",
        ".local/share/applications",
        ".gitconfig",
        ".gitconfig.lock",
    ] {
        home_unlink(ctx, h, &Dest::of(rel))?;
    }
    for rel in [
        ".config/omarchy/plugins",
        ".config/omabox",
        ".local/state/omarchy/current",
        ".local/state/omarchy/indicators",
    ] {
        mkdir_p(ctx, &cat!(h, "/", rel))?;
    }
    // Each --plugin the box sees at its own path: a link to it (finding 241). A save's links go
    // first: one to a plugin not asked for would load it, a mount onto a link would follow it.
    let plugins = Dest::of(".config/omarchy/plugins");
    if let Ok(rd) = std::fs::read_dir(p(&plugins.on(h))) {
        for e in rd.flatten() {
            if e.file_type().is_ok_and(|t| t.is_symlink()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    for (id, dir) in &plan.plugins {
        if listed(&plan.linked, id) {
            if let Some(d) = plugins.join(id) {
                home_link(ctx, h, &d, dir)?;
            }
        }
    }
    // (the bus watches only the service dirs there when it starts: finding 87)
    mkdir_p(ctx, &cat!(h, "/.local/share/dbus-1/services"))?;
    let oc = cat!(h, "/.config/omarchy");
    let shell_json = if plan.stock_bar {
        let sj = cat!(omarchy, "/config/omarchy/shell.json");
        if !p(&sj).is_file() {
            return Err(ctx.die(cat!("--stock-bar: no ", sj, " in this Omarchy")));
        }
        let t = cat!(oc, "/shell.toml");
        rm_f(&t).map_err(|e| failed(ctx, &cat!("remove ", t), &e))?;
        look.src(Base::Omarchy, b"config/omarchy/shell.json")
    } else {
        if let Some(toml) = look.src(Base::Desk, b"shell.toml") {
            cp_into(&toml, &oc);
        }
        look.src(Base::Desk, b"shell.json")
    };
    let ids = ids_json(plan);
    // A user who swapped the built-in notifications for a plugin has them off: back on unless a
    // mounted plugin serves them itself.
    let mut notify = true;
    for (_, dir) in &plan.plugins {
        if grep(&[b"-rqs", b"--include=*.qml", b"NotificationServer", dir]) == 0 {
            notify = false;
        }
    }
    let dirs: Vec<Vec<u8>> = plan.plugins.iter().map(|(_, d)| d.clone()).collect();
    let pw = shelljson::workspace_widgets(&dirs);
    let pagers = if pw.ok() { pw.out } else { b"[]".to_vec() };
    let sjf = cat!(oc, "/shell.json");
    if plan.desk_shell {
        // (--desk-shell, #206: the desk's as it is, every plugin of it where the desk has it)
        let r = shelljson::desk_shell_json(&ids, &cat!(plan.desk, "/shell.json"));
        write(ctx, &sjf, &r.out)?;
        if !r.ok() {
            say(cat!(
                "--desk-shell: no shell.json in ",
                plan.desk,
                " (or not JSON): the box's shell starts from an empty one"
            ));
            write(ctx, &sjf, EMPTY_SHELL)?;
        }
    } else {
        // (one not there: bash said its redirection's own error, the Rust half nothing)
        match shell_json.and_then(|s| std::fs::read(p(s.path())).ok()) {
            Some(i) => {
                let r = shelljson::shell_json_filter(&ids, notify, &pagers, &i);
                write(ctx, &sjf, &r.out)?;
                if !r.ok() {
                    write(ctx, &sjf, EMPTY_SHELL)?;
                }
            }
            None => write(ctx, &sjf, EMPTY_SHELL)?,
        }
        if !plan.stock_bar && !plan.no_shell {
            bar_seed_note(&desk_dir(), &plan.omarchy, &ids, notify, &pagers);
        }
    }
    let new = cat!(oc, "/shell.json.new");
    for (id, dir) in &plan.plugins {
        if listed(&plan.desk_ids, id) {
            continue;
        }
        let m = cat!(dir, "/manifest.json");
        let k = crate::jq::Args::new(&["-c", ".kinds // []"])
            .arg(&m)
            .run_file(crate::jq::Err::Inherit);
        if !k.ok() {
            return Err(status_end(k.rc));
        }
        let sec = crate::jq::Args::new(&["-r", ".barWidget.defaultSection // \"\""])
            .arg(&m)
            .run_file(crate::jq::Err::Inherit)
            .text();
        let section = shelljson::widget_section(&sec);
        let cur = std::fs::read(p(&sjf)).map_err(|e| failed(ctx, &cat!("read ", sjf), &e))?;
        let r = shelljson::place_plugin(id, &section, &k.text(), &ids, &cur);
        write(ctx, &new, &r.out)?;
        if !r.ok() {
            return Err(status_end(r.rc));
        }
        mv(ctx, &new, &sjf)?;
    }
    // --clean (#252, finding 357): the clock frozen, the sentinel wallpaper's file, no toasts.
    if plan.clean {
        if !plan.clean_has("clock") {
            let r = shelljson::clean_clock(&sjf);
            write(ctx, &new, &r.out)?;
            if !r.ok() {
                return Err(
                    ctx.die("up --clean: could not freeze the clock in the box's shell.json")
                );
            }
            mv(ctx, &new, &sjf)?;
        }
        if !plan.clean_has("bar") {
            let r = shelljson::clean_bar(&sjf);
            write(ctx, &new, &r.out)?;
            if !r.ok() {
                return Err(
                    ctx.die("up --clean: could not make the bar opaque in the box's shell.json")
                );
            }
            mv(ctx, &new, &sjf)?;
        }
        if !plan.clean_has("wallpaper") {
            // (a save's link there cleared first, not written through: finding 168; bash wrote
            // through it)
            let d = Dest::of(".config/omabox/clean-wallpaper.png");
            home_unlink(ctx, h, &d)?;
            write(
                ctx,
                &d.on(h),
                &base64_decode(crate::upspec::CLEAN_WALLPAPER_PNG),
            )?;
        }
    }
    // Omarchy 4.5 keeps its notifications (#293, finding 419): a stock box (a clean one too) starts
    // with none, a --from save's too.
    if plan.stock {
        let d = Dest::of(".local/state/omarchy/notifications");
        home_unlink(ctx, h, &d)?;
        rm_rf(&d.on(h)).map_err(|e| failed(ctx, &cat!("remove ", d.on(h)), &e))?;
    }
    // The theme: the user's current one, or with --theme NAME none of it (finding 245: the box's
    // session runs omarchy-theme-set NAME), the user's own wallpapers for it in either case; in a
    // stock box (#265, finding 613) the theme's own.
    let cur = cat!(h, "/.local/state/omarchy/current");
    if !plan.theme.is_empty() {
        for f in ["theme", "theme.name", "background"] {
            let x = cat!(cur, "/", f);
            rm_rf(&x).map_err(|e| failed(ctx, &cat!("remove ", x), &e))?;
        }
        if !plan.stock {
            seed_backgrounds(ctx, &look, &plan.theme, h, b"")?;
        }
    } else {
        seed_theme(ctx, &look, h)?;
        if let Some(n) = look.src(Base::Home, b".local/state/omarchy/current/theme.name") {
            cp_into(&n, &cur);
        }
        let id = std::fs::read(p(&cat!(state, "/theme.name")))
            .map(|t| t.split(|&c| c == b'\n').next().unwrap_or_default().to_vec())
            .unwrap_or_default();
        let bg = std::fs::read_link(p(&cat!(state, "/background")))
            .map(|b| shell::bytes(&b).to_vec())
            .unwrap_or_default();
        box_background(ctx, &look, h, &id, &bg, plan.box_home())?;
    }
    // The rest of the look (finding 69): terminal configs and choice, branding, extensions, themes,
    // toggles. None of it in a stock box (#265, finding 613): /etc/skel's, as a new user has them.
    if !plan.stock {
        for t in ["foot", "alacritty", "ghostty", "kitty"] {
            let d = Dest::of(&format!(".config/{t}"));
            if let Some(s) = look.src(Base::Home, d.rel()) {
                seed_copy_look(ctx, &s, h, &d)?;
            }
        }
        let cfg = cat!(home, "/.config");
        for n in shell::glob(&p(&cfg), false) {
            if !n.ends_with(b"xdg-terminals.list") {
                continue;
            }
            let rel = cat!(".config/", n);
            let (Some(s), Some(d)) = (look.src(Base::Home, &rel), Dest::new(&rel)) else {
                continue;
            };
            if !p(s.path()).exists() {
                continue;
            }
            home_unlink(ctx, h, &d)?;
            cp_into(&s, &cat!(h, "/.config"));
        }
        let d = Dest::of(".config/omarchy/branding");
        if let Some(s) = look.src(Base::Home, d.rel()) {
            seed_copy_look(ctx, &s, h, &d)?;
        }
        seed_extensions(ctx, &look, plan, h)?;
    }
    // Each theme on its own: one linked in from where it is developed is copied now (said, #170);
    // one --theme-dir names is a link to its folder at its own path in the box: live. A stock box
    // has only the one --theme names, when it is yours and not Omarchy's (yours of Omarchy's name
    // would change Omarchy's look).
    let top = crate::repo::repo_top().unwrap_or_default();
    let live: Vec<Vec<u8>> = plan.theme_dirs.iter().map(|t| shell::basename(t)).collect();
    let themes = cat!(home, "/.config/omarchy/themes");
    let tdest = Dest::of(".config/omarchy/themes");
    for id in shell::glob(&p(&themes), true) {
        if live.contains(&id) {
            continue;
        }
        if plan.stock && (id != plan.theme || p(&cat!(omarchy, "/themes/", id)).is_dir()) {
            continue;
        }
        let (Some(s), Some(d)) = (
            look.src(Base::Home, &cat!(tdest.rel(), "/", id)),
            tdest.join(&id),
        ) else {
            continue;
        };
        seed_copy_look(ctx, &s, h, &d)?;
        // One installed from git is someone else's code to omarchy-theme-set (a .git dir, the theme
        // no link): an empty one gives the box's Omarchy the desk's answer (#184).
        let dir = cat!(themes, "/", id);
        if !is_link(&dir) && p(&cat!(dir, "/.git")).is_dir() {
            mkdir_p(ctx, &cat!(d.on(h), "/.git"))?;
        }
        theme_snapshot_note(&cat!(dir, "/"), &top);
    }
    for td in &plan.theme_dirs {
        if let Some(d) = tdest.join(&shell::basename(td)) {
            home_link(ctx, h, &d, td)?;
        }
    }
    mkdir_p(ctx, &cat!(h, "/.local/state/omarchy/toggles"))?;
    let d = Dest::of(".local/state/omarchy/toggles/hypr");
    if !plan.stock
        && let Some(s) = look.src(Base::Home, d.rel())
    {
        seed_copy_look(ctx, &s, h, &d)?;
    }
    // Without /etc/skel (an older Omarchy), at least the desktop entries: foot's X-TerminalArgAppId
    // makes xdg-terminal-exec pass --app-id, which Omarchy's window rules match.
    let apps = cat!(h, "/.local/share/applications");
    let oapps = cat!(omarchy, "/applications");
    if !p(&apps).is_dir() && p(&oapps).is_dir() {
        mkdir_p(ctx, &apps)?;
        for n in shell::glob(&p(&oapps), false) {
            if !n.ends_with(b".desktop") {
                continue;
            }
            if let Some(s) = look.src(Base::Omarchy, &cat!("applications/", n)) {
                cp_into(&s, &apps);
            }
        }
    }
    seed_git(h, plan.neutral())?;
    // --desk-shell (#206): the desk's other config files, last, and said.
    if !plan.desk_shell {
        return Ok(Vec::new());
    }
    let out = desk_files(ctx, &plan.desk, Some(h))?;
    let mut copied: Vec<&[u8]> = Vec::new();
    let mut skipped: Vec<(&[u8], &[u8])> = Vec::new();
    for line in out.split(|&c| c == b'\n') {
        if let Some(r) = line.strip_prefix(b"copied ") {
            copied.push(r);
        } else if let Some(s) = line.strip_prefix(b"skipped ") {
            let i = s.iter().position(|&c| c == b'\t').unwrap_or(s.len());
            skipped.push((&s[..i], s.get(i + 1..).unwrap_or(s)));
        }
    }
    if let Some(m) = desk_skipped_note(&plan.desk_shown, &skipped) {
        say(m);
    }
    let list = if copied.is_empty() {
        Vec::new()
    } else {
        cat!(": ", copied.join(&b' '))
    };
    say(cat!(
        "--desk-shell: ",
        plan.desk_ids.len().to_string(),
        " plugins of ",
        plan.desk_shown,
        "/plugins, its shell.json (idle held off), and ",
        copied.len().to_string(),
        " files copied into the box's ~/.config/omarchy",
        list
    ));
    Ok(out)
}

/// --desk-shell's files left out, (path, why) each, as one line (#493: it was one each, 28 on a
/// desk with its backups, on every up): each reason once, in the order first met, with its file
/// when it left out one and their number when more. box.json's desk_shell.skipped has each.
fn desk_skipped_note(desk: &[u8], skipped: &[(&[u8], &[u8])]) -> Option<Vec<u8>> {
    let mut by: Vec<(&[u8], Vec<&[u8]>)> = Vec::new();
    for (path, why) in skipped {
        match by.iter_mut().find(|(w, _)| w == why) {
            Some((_, l)) => l.push(path),
            None => by.push((why, vec![path])),
        }
    }
    let parts: Vec<Vec<u8>> = by
        .iter()
        .map(|(why, l)| match l.as_slice() {
            [one] => cat!(why, ": ", one),
            _ => cat!(why, ": ", l.len().to_string()),
        })
        .collect();
    let n = skipped.len();
    (n > 0).then(|| {
        cat!(
            "--desk-shell: ",
            n.to_string(),
            if n == 1 { " file of " } else { " files of " },
            desk,
            " not copied (",
            parts.join(&b"; "[..]),
            ")",
            if by.iter().any(|(_, l)| l.len() > 1) {
                ": box.json's desk_shell.skipped names each"
            } else {
                ""
            }
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #493: what --desk-shell left out is one line, a reason once with its file or its count.
    #[test]
    fn desk_skipped_one_line() {
        assert_eq!(desk_skipped_note(b"~/d", &[]), None);
        assert_eq!(
            desk_skipped_note(b"~/d", &[(b"api-keys.env", b"a secret's name")]).unwrap(),
            b"--desk-shell: 1 file of ~/d not copied (a secret's name: api-keys.env)"
        );
        assert_eq!(
            desk_skipped_note(
                b"~/d",
                &[
                    (b"a.bak", b"a backup"),
                    (b"api-keys.env", b"a secret's name"),
                    (b"b.bak", b"a backup"),
                ]
            )
            .unwrap(),
            b"--desk-shell: 3 files of ~/d not copied (a backup: 2; a secret's name: api-keys.env): box.json's desk_shell.skipped names each"
        );
    }

    /// t_unit_theme_dir's and t_unit_plugin_link's home_link cases (finding 241): a link in place of
    /// what is at REL (seed_home's copy, a save's dir); a link on the way cleared, never followed.
    #[test]
    fn home_links_as_bash() {
        // (finding 710: what omabox's own links in a desk box HOME hold is relative, so on the host
        // they lead into the box's folder; a /home/sbx box's stay absolute, the box's path)
        let h = b"/c/omabox/b/home";
        let at = b"/c/omabox/b/home/.local/state/omarchy/current/background";
        assert_eq!(
            link_target(h, at, b"/home/u", b".config/omarchy/backgrounds/t/a.png"),
            b"../../../../.config/omarchy/backgrounds/t/a.png"
        );
        assert_eq!(
            link_target(h, b"/c/omabox/b/home/top", b"/home/u", b"x/y"),
            b"x/y"
        );
        assert_eq!(
            link_target(h, at, b"/home/sbx", b"Pictures/a.png"),
            b"/home/sbx/Pictures/a.png"
        );
        let d = sc_tmp("hl");
        let c = sc_cx();
        let h = format!("{d}/home");
        sc_mk(&format!("{h}/.config/omarchy/themes/x"));
        sc_put(&format!("{h}/.config/omarchy/themes/x/colors.toml"), "copy");
        sc_mk(&format!("{d}/repo/themes/x"));
        let t = format!("{d}/repo/themes/x");
        home_link(
            &c,
            h.as_bytes(),
            &sc_dest(".config/omarchy/themes/x"),
            t.as_bytes(),
        )
        .unwrap();
        assert_eq!(
            std::fs::read_link(format!("{h}/.config/omarchy/themes/x"))
                .unwrap()
                .to_str(),
            Some(t.as_str()),
            "home_link: a link in place of the copy"
        );
        sc_mk(&format!("{d}/victim"));
        sc_mk(&format!("{d}/h2"));
        sc_ln(&format!("{d}/victim"), &format!("{d}/h2/.config"));
        home_link(
            &c,
            format!("{d}/h2").as_bytes(),
            &sc_dest(".config/omarchy/themes/x"),
            t.as_bytes(),
        )
        .unwrap();
        assert!(
            std::path::Path::new(&format!("{d}/h2/.config")).is_dir()
                && !sc_is_ln(&format!("{d}/h2/.config"))
                && sc_is_ln(&format!("{d}/h2/.config/omarchy/themes/x")),
            "...a link on the way cleared: a real dir now"
        );
        assert!(
            sc_listing(&format!("{d}/victim")).is_empty(),
            "...nothing written through it"
        );
        // (t_unit_plugin_link's: a save's dir at REL, then ~/.config a link to elsewhere)
        let p = format!("{d}/repo/sub/plug");
        sc_mk(&p);
        sc_mk(&format!("{d}/h/.config/omarchy/plugins/x"));
        sc_put(&format!("{d}/h/.config/omarchy/plugins/x/f"), "old");
        let hh = format!("{d}/h");
        home_link(
            &c,
            hh.as_bytes(),
            &sc_dest(".config/omarchy/plugins/x"),
            p.as_bytes(),
        )
        .unwrap();
        assert_eq!(
            std::fs::read_link(format!("{hh}/.config/omarchy/plugins/x"))
                .unwrap()
                .to_str(),
            Some(p.as_str()),
            "home_link: a link to TARGET in place of a dir"
        );
        std::fs::remove_dir_all(format!("{hh}/.config")).unwrap();
        sc_mk(&format!("{d}/out/cfg"));
        sc_ln(&format!("{d}/out/cfg"), &format!("{hh}/.config"));
        home_link(
            &c,
            hh.as_bytes(),
            &sc_dest(".config/omarchy/plugins/y"),
            p.as_bytes(),
        )
        .unwrap();
        assert!(
            std::path::Path::new(&format!("{hh}/.config/omarchy/plugins")).is_dir()
                && !sc_is_ln(&format!("{hh}/.config")),
            "...a link on the way is replaced by a dir"
        );
        assert!(
            sc_listing(&format!("{d}/out/cfg")).is_empty(),
            "...and nothing written where it led"
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    // --- t_unit_seed_copy's cases (#324 wave 6-suite): seed_copy, home_unlink, seed_theme and
    // seed_copy_in on a tempdir fixture (tar and cp: the recipe's base tools) ---

    fn sc_tmp(n: &str) -> String {
        let d = std::env::temp_dir().join(format!("omabox-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // (physical: seed_copy_in checks the path it reads)
        std::fs::canonicalize(&d)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string()
    }
    fn sc_mk(p: &str) {
        std::fs::create_dir_all(p).unwrap();
    }
    fn sc_put(p: &str, t: &str) {
        std::fs::write(p, format!("{t}\n")).unwrap();
    }
    fn sc_ln(target: &str, at: &str) {
        std::os::unix::fs::symlink(target, at).unwrap();
    }
    fn sc_read(p: &str) -> String {
        std::fs::read_to_string(p)
            .unwrap_or_default()
            .trim_end()
            .to_string()
    }
    fn sc_is_ln(p: &str) -> bool {
        std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
    }
    fn sc_there(p: &str) -> bool {
        std::fs::symlink_metadata(p).is_ok()
    }
    /// `grep -rqs WORD DIR`: a file under DIR (links not followed) holding WORD.
    fn sc_holds(dir: &str, word: &str) -> bool {
        fn walk(d: &std::path::Path, w: &str) -> bool {
            std::fs::read_dir(d)
                .into_iter()
                .flatten()
                .flatten()
                .any(|e| {
                    let t = e.file_type().unwrap();
                    if t.is_dir() {
                        walk(&e.path(), w)
                    } else if t.is_file() {
                        std::fs::read_to_string(e.path()).is_ok_and(|c| c.contains(w))
                    } else {
                        false
                    }
                })
        }
        walk(std::path::Path::new(dir), word)
    }
    /// `find DIR -mindepth 1 -printf '%P\n' | sort`.
    fn sc_listing(dir: &str) -> Vec<String> {
        fn walk(root: &std::path::Path, d: &std::path::Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                out.push(p.strip_prefix(root).unwrap().to_str().unwrap().to_string());
                if e.file_type().unwrap().is_dir() {
                    walk(root, &p, out);
                }
            }
        }
        let mut v = Vec::new();
        walk(std::path::Path::new(dir), std::path::Path::new(dir), &mut v);
        v.sort();
        v
    }
    fn sc_cx() -> Ctx {
        let mut c = Ctx::new(b"up", b"/nonexistent".to_vec());
        c.parsed();
        c
    }
    fn sc_src(p: &str) -> Src {
        Src::asked(p.as_bytes().to_vec())
    }
    fn sc_dest(r: &str) -> Dest {
        Dest::new(r.as_bytes()).unwrap()
    }

    #[test]
    fn seed_copies_as_bash() {
        let _l = LINK_TESTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !crate::exec::tools_or_skip("seed_copies_as_bash", &["tar"]) {
            return;
        }
        let s = sc_tmp("seed");
        let c = sc_cx();
        let h = |x: &str| format!("{s}/{x}");
        for d in ["repo/.git", "term", "out"] {
            sc_mk(&h(d));
        }
        sc_put(&h("api-keys.env"), "secret");
        sc_put(&h("repo/.env"), "token");
        sc_put(&h("repo/.git/config"), "url");
        sc_put(&h("repo/colors.toml"), "colors");
        sc_put(&h("term/foot.ini"), "conf");
        sc_ln(&h("api-keys.env"), &h("term/keys"));
        sc_ln(&h("repo"), &h("theme"));
        let out = h("out");
        seed_copy(
            &c,
            &sc_src(&h("theme")),
            out.as_bytes(),
            &sc_dest("theme"),
            &[],
        )
        .unwrap();
        seed_copy(
            &c,
            &sc_src(&h("term")),
            out.as_bytes(),
            &sc_dest("term"),
            &[],
        )
        .unwrap();
        assert_eq!(
            sc_read(&h("out/theme/colors.toml")),
            "colors",
            "a linked dir is copied"
        );
        assert!(
            !sc_there(&h("out/theme/.env")),
            "...without its hidden files"
        );
        assert!(!sc_there(&h("out/theme/.git")), "...or .git");
        // (#448: a link to a file you can write is a copy or gone; this one leads to a secret's name)
        assert!(
            !sc_there(&h("out/term/keys")),
            "a link inside to a secret: gone"
        );
        assert!(
            !sc_holds(&out, "secret"),
            "...nothing of its target in the box HOME"
        );

        // finding 168: links where seed_home writes, never followed.
        let o = h("host");
        for d in ["host/cfg/x", "h2/.local/a", "h3/c", "h4/d"] {
            sc_mk(&h(d));
        }
        sc_put(&h("host/file"), "host");
        sc_ln(&format!("{o}/cfg"), &h("h2/.config"));
        sc_ln("../../../host/cfg", &h("h2/.local/a/b"));
        sc_ln(&format!("{o}/none"), &h("h2/leaf"));
        assert!(
            std::process::Command::new("mkfifo")
                .arg(h("h2/fifo"))
                .status()
                .unwrap()
                .success()
        );
        sc_ln(&format!("{o}/file"), &h("h3/c/f"));
        sc_ln(&format!("{o}/cfg"), &h("h4/d/term"));
        for r in [".config/omarchy/shell.json", ".local/a/b/c", "leaf", "fifo"] {
            home_unlink(&c, h("h2").as_bytes(), &sc_dest(r)).unwrap();
        }
        let left = sc_listing(&h("h2")).into_iter().any(|x| {
            let m = std::fs::symlink_metadata(h(&format!("h2/{x}"))).unwrap();
            m.file_type().is_symlink() || m.file_type().is_fifo()
        });
        assert!(!left, "home_unlink: no link or FIFO left on the paths");
        home_unlink(&c, h("h3").as_bytes(), &sc_dest("c/f")).unwrap();
        assert!(!sc_there(&h("h3/c/f")), "...a link at the file itself goes");
        assert_eq!(sc_read(&h("host/file")), "host", "...its target untouched");
        seed_copy(
            &c,
            &sc_src(&h("term")),
            h("h4").as_bytes(),
            &sc_dest("d/term"),
            &[],
        )
        .unwrap();
        sc_mk(&h("h4/e/term/x"));
        sc_ln(&format!("{o}/file"), &h("h4/e/term/foot.ini"));
        sc_ln("../../../../host/cfg", &h("h4/e/term/x/y"));
        sc_mk(&h("term/x/y"));
        sc_put(&h("term/x/y/z"), "deep");
        seed_copy(
            &c,
            &sc_src(&h("term")),
            h("h4").as_bytes(),
            &sc_dest("e/term"),
            &[],
        )
        .unwrap();
        assert!(
            std::path::Path::new(&h("h4/d/term/foot.ini")).is_file() && !sc_is_ln(&h("h4/d/term")),
            "seed_copy into a linked dir: a real dir now"
        );
        assert!(
            !sc_is_ln(&h("h4/e/term/foot.ini"))
                && std::path::Path::new(&h("h4/e/term/foot.ini")).is_file()
                && std::path::Path::new(&h("h4/e/term/x/y/z")).is_file(),
            "...over links inside it: real files and dirs"
        );
        assert_eq!(
            sc_listing(&o),
            ["cfg", "cfg/x", "file"],
            "...nothing written outside the HOME"
        );
        assert_eq!(sc_read(&h("host/file")), "host");

        // finding 171: the current theme keeps the theme's links; a save's theme replaced.
        let th = h("state/theme");
        let cur = ".local/state/omarchy/current";
        sc_mk(&format!("{th}/backgrounds"));
        sc_mk(&h(&format!("h5/{cur}")));
        sc_put(&format!("{th}/colors.toml"), "colors");
        sc_put(&format!("{th}/backgrounds/1.jpg"), "bg");
        sc_ln(&h("api-keys.env"), &format!("{th}/keys.toml"));
        sc_ln(&h("none"), &format!("{th}/backgrounds/2.jpg"));
        sc_ln(&format!("{o}/cfg"), &h(&format!("h5/{cur}/theme")));
        assert!(
            seed_theme_from(&c, &sc_src(&th), h("h5").as_bytes()).is_ok(),
            "seed_theme: a theme with a link to a secret and a dangling link"
        );
        let t5 = h(&format!("h5/{cur}/theme"));
        assert_eq!(
            [
                sc_read(&format!("{t5}/colors.toml")),
                sc_read(&format!("{t5}/backgrounds/1.jpg"))
            ],
            ["colors", "bg"]
        );
        assert!(
            !sc_there(&format!("{t5}/keys.toml")),
            "...its link to a secret gone (#448)"
        );
        assert!(
            !sc_holds(&h("h5"), "secret"),
            "...nothing of their targets in the box HOME"
        );
        assert_eq!(
            sc_listing(&format!("{o}/cfg")),
            ["x"],
            "...a save's theme replaced"
        );
        sc_mk(&h("empty"));
        let (r, said) =
            crate::exit::heard(|| seed_theme_from(&c, &sc_src(&h("empty")), h("h5").as_bytes()));
        assert!(r.is_err(), "...nothing to copy: refused");
        assert_eq!(
            said.matches("could not copy your current theme").count(),
            1,
            "...up says so: {said}"
        );

        // finding 228: --seed's folder over links in DEST: replaced, never written through.
        let v = h("victim");
        let sd = h("sd");
        for d in [
            "victim/dir",
            "sd/A",
            "sd/B/d",
            "sd/B/e",
            "b1/home",
            "b2/home",
            "b3/home/.cfg/sub",
            "b4/home",
        ] {
            sc_mk(&h(d));
        }
        sc_put(&format!("{v}/file"), "victim");
        sc_put(&format!("{v}/dir/g"), "victim");
        sc_ln(&format!("{v}/file"), &format!("{sd}/A/f"));
        sc_ln(&format!("{v}/dir"), &format!("{sd}/A/d"));
        sc_ln("../../../victim/dir", &format!("{sd}/A/e"));
        for f in ["B/f", "B/d/g", "B/e/h"] {
            sc_put(&format!("{sd}/{f}"), "seeded");
        }
        let seed_in = |b: &str, xs: &[String]| -> bool {
            let hh = format!("{s}/{b}/home");
            xs.iter()
                .all(|x| seed_copy_in(&c, hh.as_bytes(), &sc_src(x), &sc_dest(".cfg")).is_ok())
        };
        // (the words of a refused one, as `2>&1` had them)
        let seed_said = |b: &str, xs: &[String]| -> String {
            let (ok, said) = crate::exit::heard(|| seed_in(b, xs));
            assert!(!ok, "{b}: refused");
            said
        };
        assert!(
            seed_in("b1", &[format!("{sd}/A"), format!("{sd}/B")]),
            "seed: a folder over a folder's links"
        );
        let b1 = h("b1/home/.cfg");
        assert_eq!(
            [
                sc_read(&format!("{b1}/f")),
                sc_read(&format!("{b1}/d/g")),
                sc_read(&format!("{b1}/e/h"))
            ],
            ["seeded", "seeded", "seeded"]
        );
        assert!(
            !sc_is_ln(&format!("{b1}/f"))
                && !sc_is_ln(&format!("{b1}/d"))
                && !sc_is_ln(&format!("{b1}/e"))
        );
        sc_mk(&format!("{sd}/A2"));
        sc_ln(&format!("{v}/file"), &format!("{sd}/A2/f"));
        assert!(
            seed_in("b2", &[format!("{sd}/B"), format!("{sd}/A2")]),
            "seed: the other order"
        );
        assert!(
            !sc_is_ln(&h("b2/home/.cfg/f")) && sc_read(&h("b2/home/.cfg/f")) == "victim",
            "...the link's file (one you can write) copied in its place by the link pass (finding 752)"
        );
        assert_eq!(
            sc_read(&format!("{v}/file")),
            "victim",
            "...the file untouched"
        );
        let said = seed_said("b4", &[format!("{sd}/B"), format!("{sd}/A")]);
        assert!(
            said.contains("could not copy"),
            "...a link where a dir is: refused, as cp did: {said}"
        );
        sc_ln(&format!("{v}/file"), &h("b3/home/.cfg/f"));
        sc_ln(&format!("{v}/dir"), &h("b3/home/.cfg/sub/d"));
        sc_mk(&format!("{sd}/C/sub/d"));
        sc_put(&format!("{sd}/C/sub/d/g"), "seeded");
        std::fs::copy(format!("{sd}/B/f"), format!("{sd}/C/f")).unwrap();
        sc_put(&h("b3/home/.cfg/kept"), "own");
        assert!(
            seed_in("b3", &[format!("{sd}/C")]),
            "seed: a save's links under DEST"
        );
        assert_eq!(sc_listing(&v), ["dir", "dir/g", "file"]);
        assert_eq!(
            [
                sc_read(&format!("{v}/file")),
                sc_read(&format!("{v}/dir/g"))
            ],
            ["victim", "victim"]
        );
        assert_eq!(
            [
                sc_read(&h("b3/home/.cfg/kept")),
                sc_read(&h("b3/home/.cfg/f"))
            ],
            ["own", "seeded"],
            "...merged with what DEST had (finding 229)"
        );

        // finding 257: SRC swapped for a link out before the copy: refused, nothing copied.
        for d in ["sd/D", "b5/home", "b6/home", "b7/home"] {
            sc_mk(&h(d));
        }
        std::fs::remove_dir_all(format!("{sd}/D")).unwrap();
        sc_ln(&format!("{v}/dir"), &format!("{sd}/D"));
        let said = seed_said("b5", &[format!("{sd}/D")]);
        assert!(
            said.contains("not what it was when checked"),
            "seed: a folder swapped for a link since checked: refused: {said}"
        );
        assert!(!sc_there(&h("b5/home/.cfg/g")));
        sc_ln(&v, &format!("{sd}/P"));
        let said = seed_said("b6", &[format!("{sd}/P/file")]);
        assert!(
            said.contains("not what it was when checked"),
            "...a file's folder swapped: refused: {said}"
        );
        assert!(!sc_there(&h("b6/home/.cfg")));
        sc_ln(&format!("{v}/file"), &format!("{sd}/E"));
        let said = seed_said("b7", &[format!("{sd}/E")]);
        assert!(
            said.contains("not what it was when checked"),
            "...a file swapped for a link: refused: {said}"
        );
        assert!(!sc_there(&h("b7/home/.cfg")));
        assert_eq!(
            [
                sc_read(&format!("{v}/file")),
                sc_read(&format!("{v}/dir/g"))
            ],
            ["victim", "victim"]
        );
        std::fs::remove_dir_all(&s).unwrap();
    }

    /// #448, finding 714: seed_copy's links that lead to a file you can write: a picture or a plain
    /// file copied in, a secret's gone (said once by seed_home); one inside the copy, to a file you
    /// cannot write, or to a folder you can write outside your HOME (finding 756), kept.
    #[test]
    fn seed_copy_links_out() {
        if !crate::exec::tools_or_skip("seed_copy_links_out", &["tar", "grep"]) {
            return;
        }
        let _l = LINK_TESTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let s = sc_tmp("links-out");
        let c = sc_cx();
        let h = |x: &str| format!("{s}/{x}");
        for d in ["pics", "theme/backgrounds", "out"] {
            sc_mk(&h(d));
        }
        std::fs::write(h("pics/w.png"), b"\x89PNG\r\n\x1a\nrest").unwrap();
        sc_put(&h("pics/notes.txt"), "plain words");
        sc_put(&h("pics/creds.txt"), "password = hunter22");
        sc_put(&h("theme/colors.toml"), "colors");
        sc_ln(&h("pics/w.png"), &h("theme/backgrounds/1.png"));
        sc_ln(&h("pics/notes.txt"), &h("theme/notes.txt"));
        sc_ln(&h("pics/creds.txt"), &h("theme/creds.txt"));
        sc_ln(&h("pics"), &h("theme/pics"));
        sc_ln("../colors.toml", &h("theme/backgrounds/colors"));
        sc_ln("/etc/os-release", &h("theme/os"));
        *link_pass() = LinkPass {
            files: 0,
            bytes: 0,
            left_out: Vec::new(),
            cut: None,
            mounts: Vec::new(),
            plugins: Vec::new(),
        };
        seed_copy(
            &c,
            &sc_src(&h("theme")),
            h("out").as_bytes(),
            &sc_dest("t"),
            &[],
        )
        .unwrap();
        let t = |x: &str| h(&format!("out/t/{x}"));
        assert!(!sc_is_ln(&t("backgrounds/1.png")), "a picture: a copy");
        assert_eq!(
            std::fs::read(t("backgrounds/1.png")).unwrap(),
            b"\x89PNG\r\n\x1a\nrest"
        );
        assert!(!sc_is_ln(&t("notes.txt")), "a plain file: a copy");
        assert_eq!(sc_read(&t("notes.txt")), "plain words");
        assert!(
            !sc_there(&t("creds.txt")),
            "one that looks like a password: gone"
        );
        // (finding 756: a folder you can write outside your HOME stays, as /dev/null does; one in
        // your HOME goes, home_links_by_resolution)
        if !s.starts_with(&format!(
            "{}/",
            String::from_utf8_lossy(&shell::env_or_empty("HOME"))
        )) {
            assert!(sc_is_ln(&t("pics")), "a folder elsewhere: kept");
        }
        assert!(
            sc_is_ln(&t("backgrounds/colors")),
            "one inside the copy: kept"
        );
        if std::fs::metadata("/etc/os-release").is_ok()
            && unsafe { libc::access(c"/etc/os-release".as_ptr(), libc::W_OK) } != 0
        {
            assert!(sc_is_ln(&t("os")), "one to a file you cannot write: kept");
        }
        let (_, said) = crate::exit::heard(home_links_note);
        // (the unit tests share up's one list: another test's links may be in it too)
        assert!(
            said.contains("is a link out of the box HOME and is left out")
                && said.contains("~/t/creds.txt "),
            "{said}"
        );
        assert_eq!(
            sc_read(&h("pics/notes.txt")),
            "plain words",
            "...its targets untouched"
        );
        std::fs::remove_dir_all(&s).unwrap();
    }

    /// (the link pass's tests share up's one list)
    static LINK_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Finding 752: a restored HOME's link to `/`, one through it by a relative target that reads as
    /// inside the box HOME, and a dangling one into your HOME go; a relative chain inside and a loop
    /// stay; a walk cut short is said. A --seed folder's links get the same pass.
    #[test]
    fn home_links_by_resolution() {
        if !crate::exec::tools_or_skip("home_links_by_resolution", &["tar"]) {
            return;
        }
        let _l = LINK_TESTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let s = sc_tmp("links-resolve");
        let c = sc_cx();
        let h = |x: &str| format!("{s}/{x}");
        let home = shell::env_or_empty("HOME");
        let home = String::from_utf8_lossy(&home).into_owned();
        let none = format!("{home}/.omabox-test-none-{}", std::process::id());
        sc_mk(&h("box/x/y"));
        sc_ln("/", &h("box/r"));
        // (named after r: judged before r is taken out)
        sc_ln(&format!("r{none}"), &h("box/z"));
        sc_ln(&none, &h("box/x/abs"));
        sc_ln("y/../y", &h("box/x/in"));
        sc_ln("x/in", &h("box/chain"));
        sc_ln("loop2", &h("box/loop1"));
        sc_ln("loop1", &h("box/loop2"));
        *link_pass() = LinkPass {
            files: 0,
            bytes: 0,
            left_out: Vec::new(),
            cut: None,
            mounts: Vec::new(),
            plugins: Vec::new(),
        };
        home_links_under(&c, h("box").as_bytes(), b"").unwrap();
        assert!(!sc_there(&h("box/r")), "a link to /: gone");
        assert!(!sc_there(&h("box/z")), "through r -> /: gone");
        assert!(!sc_there(&h("box/x/abs")), "dangling into your HOME: gone");
        assert!(sc_is_ln(&h("box/chain")), "a chain inside: kept");
        assert!(sc_is_ln(&h("box/loop1")), "a loop: kept");
        link_pass().cut = Some((b"code/app".to_vec(), b"after 200000 entries".to_vec()));
        let (_, said) = crate::exit::heard(home_links_note);
        assert!(
            said.contains("stopped at ~/code/app (after 200000 entries)")
                && said.contains("is a link out of the box HOME and is left out"),
            "{said}"
        );
        // --seed of a folder holding such links
        sc_mk(&h("src/conf"));
        sc_put(&h("src/conf/ok"), "fine");
        sc_ln(&none, &h("src/conf/creds"));
        sc_ln("/", &h("src/root"));
        seed_copy_in(
            &c,
            h("box").as_bytes(),
            &sc_src(&h("src")),
            &sc_dest("proj"),
        )
        .unwrap();
        assert!(
            !sc_there(&h("box/proj/conf/creds")),
            "--seed: into your HOME, gone"
        );
        assert!(!sc_there(&h("box/proj/root")), "--seed: to /, gone");
        assert_eq!(sc_read(&h("box/proj/conf/ok")), "fine");
        assert!(sc_is_ln(&h("src/root")), "...the source untouched");
        // Finding 756: a --seed folder's links to /dev/null and to a folder you can write outside
        // your HOME stay as they were, and nothing is said of them.
        sc_mk(&h("data/sets"));
        sc_mk(&h("src2/logs"));
        sc_ln("/dev/null", &h("src2/logs/debug.log"));
        sc_ln(&h("data/sets"), &h("src2/data"));
        let _ = std::mem::take(&mut link_pass().left_out);
        seed_copy_in(&c, h("box").as_bytes(), &sc_src(&h("src2")), &sc_dest("ml")).unwrap();
        assert!(sc_is_ln(&h("box/ml/logs/debug.log")), "-> /dev/null: kept");
        // (a temp dir in your HOME makes that folder one in your HOME)
        assert!(
            sc_is_ln(&h("box/ml/data")) || s.starts_with(&format!("{home}/")),
            "-> a writable folder: kept"
        );
        assert!(
            link_pass().left_out.is_empty(),
            "{:?}",
            link_pass().left_out
        );
        // (and a note says what is true of the link: `/` holds your HOME, not "into" it)
        link_pass().left_out = vec![(
            b"r".to_vec(),
            b"it leads to / (a folder that holds your HOME): not a file".to_vec(),
        )];
        let (_, said) = crate::exit::heard(home_links_note);
        assert!(!said.contains("no link into your HOME"), "{said}");
        std::fs::remove_dir_all(&s).unwrap();
    }

    #[test]
    fn content_check_covers_what_tar_copies() {
        assert!(seed_copy_leaves_out(b".git", false));
        assert!(seed_copy_leaves_out(b".x", true));
        assert!(
            !seed_copy_leaves_out(b"..cfg", false),
            "tar's .[!.]* copies it"
        );
        assert!(
            seed_copy_leaves_out(b"..cfg", true),
            "the top's glob gives tar none"
        );
        assert!(seed_copy_leaves_out(b"node_modules", false));
        assert!(!seed_copy_leaves_out(b"settings.json", false));
    }

    #[test]
    fn every_allowed_source_says_what_it_is() {
        assert!(
            SEED_ALLOW
                .iter()
                .all(|a| !a.what.is_empty() && !a.rel.is_empty())
        );
    }

    fn tmp(tag: &str) -> Vec<u8> {
        let d = std::env::temp_dir().join(format!("omabox-seed-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::create_dir_all(&d);
        shell::bytes(&d).to_vec()
    }

    fn put(f: &[u8], text: &str) {
        if let Some(par) = p(f).parent() {
            std::fs::create_dir_all(par).unwrap();
        }
        std::fs::write(p(f), text).unwrap();
    }

    #[test]
    fn secrets_are_never_a_source() {
        let look = Look { omarchy: b"" };
        for rel in [
            ".ssh",
            ".ssh/id_ed25519",
            ".config/omarchy/api-keys.env",
            ".config/omarchy/hooks",
            ".config/omarchy/hooks/post-update",
            ".config/omarchy",
            ".config/omarchy/themes/../hooks",
            ".config/omarchy/themes/.hidden",
            ".config/omarchy/themes",
            ".config/omarchy/backgrounds/x/../../hooks",
            ".gitconfig",
            ".git-credentials",
            ".local/share/keyrings",
            ".config/gh/hosts.yml",
            ".config/foot/../gh",
            ".",
            "",
        ] {
            for b in [Base::Home, Base::Desk, Base::DeskHome] {
                assert!(look.src(b, rel.as_bytes()).is_none(), "{b:?} {rel}");
            }
        }
        assert!(look.src(Base::Home, b".config/foot").is_some());
        assert!(
            look.src(Base::Home, b".config/omarchy/themes/nord")
                .is_some()
        );
        assert!(
            look.src(Base::Home, b".config/x-xdg-terminals.list")
                .is_some()
        );
        assert!(
            look.src(Base::Home, b".config/.xdg-terminals.list")
                .is_none()
        );
        assert!(look.src(Base::Desk, b"extensions").is_some());
        assert!(look.src(Base::Desk, b"api-keys.env").is_none());
        assert!(look.src(Base::Desk, b"hooks").is_none());
        assert!(look.src(Base::Skel, b".").is_some());
    }

    #[test]
    fn dests() {
        assert!(Dest::new(b"a/b").is_some());
        assert!(Dest::new(b"a/../b").is_none());
        assert!(Dest::new(b"..").is_none());
        assert!(Dest::new(b"/etc").is_none());
        assert!(Dest::new(b"").is_none());
        assert!(Dest::new(b"./.").is_none());
    }

    #[test]
    fn names_refused() {
        for n in [
            "api-keys.env",
            "x.env",
            ".env.local",
            "MyKey.json",
            "github_TOKEN",
            "a.pem",
            "id_rsa.pub",
            ".netrc",
            ".NPMRC",
            ".pypirc",
            "rclone.conf",
            ".vault-token",
            "credentials.toml",
            "secrets.age",
            "monkey",
            "\u{212a}ey",
        ] {
            assert_eq!(
                desk_name_refused(n.as_bytes()),
                Some("a secret's name"),
                "{n}"
            );
        }
        assert_eq!(
            desk_name_refused(b".git"),
            Some("a git dir (its config can hold credentials)")
        );
        // (a newline or a tab would forge a line of the walks' report, #526)
        for n in ["a\nb", "a\tb", "x\u{1b}[31m", "\r"] {
            for f in [desk_name_refused, desk_box_name_refused] {
                assert_eq!(
                    f(n.as_bytes()),
                    Some("a control character in its name"),
                    "{n:?}"
                );
            }
        }
        assert_eq!(desk_box_name_refused("été ~x".as_bytes()), None);
        assert_eq!(one_line(b"a\nb\tc\x7f"), b"a?b?c\x7f");
        for n in [
            "shell.json.bak",
            "x.bak-1",
            "x.bak.2",
            "a~",
            "b.swp",
            "c.orig",
            "d.old",
        ] {
            assert_eq!(desk_name_refused(n.as_bytes()), Some("a backup"), "{n}");
        }
        for n in ["profiles", "layout.json", "x.bakery"] {
            assert_eq!(desk_name_refused(n.as_bytes()), None, "{n}");
        }
    }

    #[test]
    fn content_refused() {
        if !crate::exec::tools_or_skip("content_refused", &["grep"]) {
            return;
        }
        let d = tmp("content");
        let f = cat!(d, "/f");
        for (text, bad) in [
            ("{\"apiToken\": \"abcdef123\"}", true),
            ("password = hunter22", true),
            ("x ghp_aaaaaaaaaaaaaaaaaaaa", true),
            ("AKIAABCDEFGHIJKLMNOP", true),
            ("{\"maxTokens\": 4}", false),
            ("{\"tokenizer\": \"x\"}", false),
            ("plain", false),
            // Hyprland's env forms (finding 748): Lua and hyprlang, with and without spaces.
            (
                r#"hl.env("GEMINI_API_KEY", "AIzaSyD3xampleExampleExample0000000")"#,
                true,
            ),
            (r#"hl.env("API_KEY","xyzxyzxyzxyz")"#, true),
            (r#"hl.env("HF_TOKEN", "abcdefghijkl")"#, true),
            ("env = OPENAI_API_KEY,abcdefgh", true),
            ("env = GITHUB_TOKEN, abcdefgh", true),
            ("hl.env('MY_SECRET', 'abcdefgh')", true),
            // Token shapes, alone on a line.
            ("x = AIzaSyD3xampleExampleExample00000000000", true),
            ("x hf_abcdefghijklmnopqrstuvwxyz0123", true),
            ("x gsk_abcdefghijklmnopqrstuvwxyz0123", true),
            ("x xai-abcdefghijklmnopqrstuvwxyz0123", true),
            ("x sk_live_abcdefghijklmnop", true),
            ("x rk_live_abcdefghijklmnop", true),
            ("x npm_abcdefghijklmnopqrstuvwxyz0123456", true),
            ("x glsa_abcdefghijklmnopqrstuvwxyz_0123", true),
            // A URL with a password; rclone's ini.
            (r#"url = "https://user:hunter2hunter2@host/x""#, true),
            ("remote = sftp://me:pw@host", true),
            ("pass = abcdefghijk", true),
            // Ordinary desktop lines stay in.
            (r#"hl.env("XCURSOR_SIZE", "24")"#, false),
            (
                r#"hl.env("SSH_AUTH_SOCK", "/run/user/1000/ssh-agent.socket")"#,
                false,
            ),
            (
                r#"hl.env("PASSWORD_STORE_DIR", "/home/u/.password-store")"#,
                false,
            ),
            (r#"hl.env("TOKENIZERS_PARALLELISM", "false")"#, false),
            ("env = GDK_SCALE,2", false),
            ("env = HYPRCURSOR_THEME,Bibata-Modern", false),
            ("token_count = 12", false),
            ("bypass = something-long", false),
            ("passthrough = enabled-always", false),
            (r#"url = "https://example.com/a@b""#, false),
            ("git clone ssh://git@github.com:22/x", false),
            ("https://host:8080/path", false),
            ("x = AIzaShort", false),
            ("leaf_abcdefghijklmnopqrstuvwxyz0123456", false),
            ("npm-check-updates-and-more", false),
            // A comma after the word outside an env setting is a list's or prose's.
            (r#"fields = { "token", "password" }"#, false),
            (
                r#"{"label":"1Password","disabled":"omarchy-pkg-present 1password"}"#,
                false,
            ),
            ("asks for a token, installs the unit", false),
            ("  pass = !!(a && b)", false),
            ("  pass = computeTheThing(x)", false),
            (r#"re = r"(ssh://)?([^:]+:[^@]+@)""#, false),
            (r#"os.setenv("ANTHROPIC_KEY", "abcdefghij")"#, true),
            // Finding 756: a call over lines, names with a suffix after the word, PASS/PW names,
            // Lua's bracket keys, AWS's secret, a key as a URL's user or with no user, JWTs and more
            // providers' shapes.
            (
                "hl.env(\n  \"MISTRAL_API_KEY\",\n  \"Zq8xLmP2vB7nK4tR9wE1yU6i\"\n)",
                true,
            ),
            ("hl.env(\"HF_TOKEN\",\n\t'abcdef123456')", true),
            (r#"hl.env("ACCESS_KEY_ID", "abcdef123456")"#, true),
            ("env = OPENAI_API_KEY_2,abcdef123456", true),
            (r#"hl.env("ELEVENLABS_KEY_V2", "abcdef123456")"#, true),
            ("api_key_2 = abcdef123456", true),
            (r#"hl.env("DB_PASS", "abcdef123456")"#, true),
            ("env = DB_PASS,abcdef123456", true),
            (r#"hl.env("API_PW", "abcdef123456")"#, true),
            ("export DB_PASS=abcdef123456", true),
            (
                r#"  ["MISTRAL_API_KEY"] = "Zq8xLmP2vB7nK4tR9wE1yU6i","#,
                true,
            ),
            (r#"  ["OPENAI_KEY"] = "Zq8xLmP2vB7nK4tR9wE1yU6i","#, true),
            (
                "AWS_SECRET_ACCESS_KEY=wJalrXUtnFEMIK7MDENGbPxRfiCYEXAMPLEKEY",
                true,
            ),
            ("aws_access_key_id = abcdef123456", true),
            (
                "dsn = https://0123456789abcdef0123456789abcdef@o1.ingest.sentry.io/1",
                true,
            ),
            ("url = https://:hunter2hunter2@host/x", true),
            (
                "t = eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.sig",
                true,
            ),
            ("x pplx-abcdefghijklmnopqrstuvwxyz", true),
            ("x r8_abcdefghijklmnopqrstuvwxyz", true),
            ("x tvly-abcdefghijklmnopqrstuvwxyz", true),
            ("[remote]\npass = abcdefghijk\nuser = me", true),
            // ...and what stays in: near misses of the new forms.
            ("token_type = bearer", false),
            ("render_pass = 2", false),
            ("bypass_cache = something-long", false),
            ("hl.env(\n  \"XCURSOR_SIZE\",\n  \"24\"\n)", false),
            ("token:\n  colors: something-long", false),
            ("  pass = abcdefghijk(x)", false),
            ("ssh://git@github.com/x", false),
            ("https://user@example.com/x", false),
            (r#"  ["XCURSOR_THEME"] = "Bibata-Modern","#, false),
            ("eyJustAWord.eyJ", false),
        ] {
            put(&f, text);
            assert_eq!(desk_content_refused(&f).is_some(), bad, "{text}");
        }
        assert_eq!(
            desk_content_refused(&cat!(d, "/none")),
            Some("it could not be read")
        );
        let _ = std::fs::remove_dir_all(p(&d));
    }

    #[test]
    fn unlink_clears_links_on_the_way() {
        let d = tmp("unlink");
        let h = cat!(d, "/h");
        let out = cat!(d, "/out");
        std::fs::create_dir_all(p(&cat!(h, "/a"))).unwrap();
        std::fs::create_dir_all(p(&out)).unwrap();
        std::os::unix::fs::symlink(p(&out), p(&cat!(h, "/a/b"))).unwrap();
        let ctx = Ctx::new(b"up", b"/x".to_vec());
        assert!(home_unlink(&ctx, &h, &Dest::of("a/b/c")).is_ok());
        assert!(!there(&cat!(h, "/a/b")));
        assert!(p(&out).is_dir());
        assert!(home_link(&ctx, &h, &Dest::of("a/b/c"), b"/t").is_ok());
        assert_eq!(
            std::fs::read_link(p(&cat!(h, "/a/b/c"))).unwrap(),
            PathBuf::from("/t")
        );
        let _ = std::fs::remove_dir_all(p(&d));
    }

    #[test]
    fn blocked() {
        let places = vec![
            Place {
                at: b".config/omarchy/plugins/x".to_vec(),
                kind: "plugin",
                name: b"x".to_vec(),
            },
            Place {
                at: b".config/omarchy/themes/t".to_vec(),
                kind: "theme",
                name: b"t".to_vec(),
            },
        ];
        let none = |_: &[u8]| None;
        let how = |r: Option<(&Place, &'static str)>| r.map(|(x, h)| (x.kind, h));
        let r = seed_blocked(b"/s", b".config/omarchy/plugins/x/f", &places, &none);
        assert_eq!(how(r), Some(("plugin", "in")));
        // A file above one: over; a folder without that path: not; one with it: over.
        let d = tmp("blocked");
        put(&cat!(d, "/f"), "");
        let r = seed_blocked(&cat!(d, "/f"), b".config/omarchy", &places, &none);
        assert_eq!(how(r), Some(("plugin", "over")));
        assert!(seed_blocked(&d, b".config/omarchy", &places, &none).is_none());
        std::fs::create_dir_all(p(&cat!(d, "/themes/t"))).unwrap();
        let r = seed_blocked(&d, b".config/omarchy", &places, &none);
        assert_eq!(how(r), Some(("theme", "over")));
        assert!(seed_blocked(&d, b".config/other", &places, &none).is_none());
        let _ = std::fs::remove_dir_all(p(&d));
    }

    #[test]
    fn wallpapers_and_base64() {
        assert!(wallpaper_name(b"a.PNG"));
        assert!(!wallpaper_name(b".a.png"));
        assert!(!wallpaper_name(b".png"));
        assert!(!wallpaper_name(b"a.txt"));
        let png = base64_decode(crate::upspec::CLEAN_WALLPAPER_PNG);
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(base64_decode("aGk="), b"hi");
    }

    #[test]
    fn desk_walk_lists() {
        if !crate::exec::tools_or_skip("desk_walk_lists", &["grep"]) {
            return;
        }
        let d = tmp("desk");
        let ctx = Ctx::new(b"up", b"/x".to_vec());
        for f in [
            "prof/a.json",
            "hooks/x",
            "shell.json",
            "api-keys.env",
            "ok.json",
            ".hid",
        ] {
            put(&cat!(d, "/", f), "{}");
        }
        put(&cat!(d, "/notes.txt"), "token: abcdefgh");
        std::os::unix::fs::symlink("/etc/passwd", p(&cat!(d, "/out"))).unwrap();
        let h = cat!(d, "-home");
        let out = desk_files(&ctx, &d, Some(&h)).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&out),
            "skipped api-keys.env\ta secret's name\n\
             skipped hooks/\tyour scripts (Omarchy runs them on its events)\n\
             skipped notes.txt\tit holds what looks like a key, token or password\n\
             copied ok.json\n\
             skipped out\ta link out of the folder (not followed)\n\
             copied prof/a.json\n\
             copied .hid"
        );
        assert!(p(&cat!(h, "/.config/omarchy/prof/a.json")).is_file());
        let _ = std::fs::remove_dir_all(p(&d));
        let _ = std::fs::remove_dir_all(p(&h));
    }

    #[test]
    fn copies_keep_links_and_leave_hidden_out() {
        let _l = LINK_TESTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !crate::exec::tools_or_skip("copies_keep_links_and_leave_hidden_out", &["tar"]) {
            return;
        }
        let d = tmp("copy");
        let src = cat!(d, "/src");
        put(&cat!(src, "/a/b.conf"), "x");
        put(&cat!(src, "/.hidden"), "x");
        put(&cat!(src, "/a/api-keys.env"), "x");
        std::os::unix::fs::symlink("/etc/passwd", p(&cat!(src, "/l"))).unwrap();
        let h = cat!(d, "/h");
        std::fs::create_dir_all(p(&h)).unwrap();
        let ctx = Ctx::new(b"up", b"/x".to_vec());
        let s = Src::asked(src.clone());
        assert!(seed_copy(&ctx, &s, &h, &Dest::of("c"), &[b"a/b.conf".to_vec()]).is_ok());
        assert!(!there(&cat!(h, "/c/a/b.conf")));
        assert!(seed_copy(&ctx, &s, &h, &Dest::of("c"), &[]).is_ok());
        assert!(p(&cat!(h, "/c/a/b.conf")).is_file());
        assert!(!there(&cat!(h, "/c/.hidden")));
        assert!(!there(&cat!(h, "/c/a/api-keys.env")));
        assert!(is_link(&cat!(h, "/c/l")));
        assert!(seed_copy_in(&ctx, &h, &s, &Dest::of("in")).is_ok());
        assert!(there(&cat!(h, "/in/.hidden")));
        let f = Src::asked(cat!(src, "/a/b.conf"));
        assert!(seed_copy_in(&ctx, &h, &f, &Dest::of("one/f")).is_ok());
        assert!(p(&cat!(h, "/one/f")).is_file());
        let _ = std::fs::remove_dir_all(p(&d));
    }

    /// `VAR=... helper` in the suite: env's view on this thread (HOME, the desk), no jail.
    fn sc_env<T>(vars: &[(&str, &str)], f: impl FnOnce() -> T) -> T {
        let mut v: Vec<(&str, Option<&str>)> = vars.iter().map(|(k, x)| (*k, Some(*x))).collect();
        v.push(("OMABOX_JAIL", None));
        shell::with_env(&v, f)
    }

    /// The files (not folders) under DIR, as `find DIR ! -type d`, sorted.
    fn sc_files(dir: &str) -> Vec<String> {
        sc_listing(dir)
            .into_iter()
            .filter(|f| {
                !std::path::Path::new(&format!("{dir}/{f}")).is_dir()
                    || sc_is_ln(&format!("{dir}/{f}"))
            })
            .collect()
    }

    /// t_unit_desk_backgrounds (#184): seed_backgrounds copies images only, none a link, none too
    /// big, a linked folder not at all, a save's link there replaced; box_background leads the box's
    /// link to the box's copy of the desk's background, a theme's or the user's, never a host path.
    #[test]
    fn backgrounds_as_bash() {
        let s = sc_tmp("ub");
        let (fh, h, o) = (format!("{s}/fh"), format!("{s}/h"), format!("{s}/victim"));
        let cur = ".local/state/omarchy/current";
        for d in [
            &format!("{fh}/dot/omarchy/backgrounds/t"),
            &format!("{fh}/.config"),
            &format!("{h}/{cur}/theme/backgrounds"),
            &o,
        ] {
            sc_mk(d);
        }
        sc_ln("../dot/omarchy", &format!("{fh}/.config/omarchy")); // dotfiles: ~/.config/omarchy a link
        let u = format!("{fh}/.config/omarchy/backgrounds/t");
        sc_put(&format!("{o}/key"), "secret");
        for (f, t) in [
            ("a.jpg", "a"),
            ("c.PNG", "c"),
            ("notes.txt", "n"),
            (".hidden.png", "x"),
        ] {
            sc_put(&format!("{u}/{f}"), t);
        }
        sc_ln(&format!("{o}/key"), &format!("{u}/link.jpg"));
        std::fs::File::create(format!("{u}/huge.webp"))
            .unwrap()
            .set_len(65 << 20)
            .unwrap();
        sc_put(&format!("{h}/{cur}/theme/backgrounds/1-theme.jpg"), "t");
        let c = sc_cx();
        let look = Look { omarchy: b"" };
        let bb = |t: &str, bg: &str| -> String {
            sc_env(&[("HOME", &fh)], || {
                box_background(
                    &c,
                    &look,
                    h.as_bytes(),
                    t.as_bytes(),
                    bg.as_bytes(),
                    b"/home/sbx",
                )
            })
            .unwrap();
            std::fs::read_link(format!("{h}/{cur}/background"))
                .map_or("none".to_string(), |l| l.to_str().unwrap().to_string())
        };
        let mine = |n: &str| format!("/home/sbx/.config/omarchy/backgrounds/t/{n}");
        let theirs = format!("/home/sbx/{cur}/theme/backgrounds/1-theme.jpg");
        let bt = format!("{h}/.config/omarchy/backgrounds/t");
        assert_eq!(
            bb("t", &format!("{u}/a.jpg")),
            mine("a.jpg"),
            "a background of the user's: the link leads to the box's copy"
        );
        assert_eq!(
            sc_listing(&bt),
            ["a.jpg", "c.PNG"],
            "...images only, none a link, hidden or over 64 MiB"
        );
        assert!(
            !sc_holds(&h, "secret"),
            "...nothing of a link's target in the box HOME"
        );
        assert_eq!(
            bb("t", &format!("{fh}/dot/omarchy/backgrounds/t/c.PNG")),
            mine("c.PNG"),
            "...named by the folder ~/.config/omarchy leads to"
        );
        assert_eq!(
            bb("t", &format!("/home/x/{cur}/theme/backgrounds/1-theme.jpg")),
            theirs,
            "a background of the theme's: its copy in the box's theme"
        );
        assert_eq!(
            bb("t", "/home/x/Pictures/p.png"),
            mine("a.jpg"),
            "one from anywhere else: the first the box has, as omarchy-theme-set picks"
        );
        assert_eq!(
            bb("t", &format!("{u}/link.jpg")),
            mine("a.jpg"),
            "...one of the user's not copied (a link): the same"
        );
        assert_eq!(
            bb("other", "/home/x/Pictures/p.png"),
            theirs,
            "...no user folder: the theme's first"
        );
        assert_eq!(bb("t", ""), "none", "no link on the desk: none in the box");
        std::fs::remove_dir_all(&bt).unwrap();
        sc_ln(&o, &bt);
        assert_eq!(
            bb("t", &format!("{u}/a.jpg")),
            mine("a.jpg"),
            "a save's link at the folder: replaced"
        );
        assert_eq!(sc_listing(&o), ["key"], "...its target untouched");
        assert!(
            std::path::Path::new(&bt).is_dir() && !sc_is_ln(&bt),
            "...a real folder now"
        );
        std::fs::rename(
            format!("{fh}/dot/omarchy/backgrounds/t"),
            format!("{s}/real-t"),
        )
        .unwrap();
        sc_ln(&format!("{s}/real-t"), &u);
        assert_eq!(
            bb("t", &format!("{u}/a.jpg")),
            theirs,
            "the user's folder a link: not followed"
        );
        assert!(!sc_there(&format!("{bt}/a.jpg")), "...nothing copied");
        let names = sc_env(&[("HOME", &fh)], || {
            seed_backgrounds(&c, &look, b"../t", h.as_bytes(), b"")
        })
        .unwrap();
        assert!(names.is_empty(), "a theme name with a slash: nothing");
        std::fs::remove_dir_all(&s).unwrap();
    }

    /// t_unit_desk_shell's copy (#206): desk_files with a HOME copies what it lists, and only that,
    /// as files; the suite checks the list itself through the probe (desk_files DESK, the same lines).
    #[test]
    fn desk_files_copy_as_bash() {
        if !crate::exec::tools_or_skip("desk_files_copy_as_bash", &["grep"]) {
            return;
        }
        let d = sc_tmp("desk");
        let k = format!("{d}/desk");
        for x in ["plugins", "profiles/deep", "my-secrets", "hooks", ".git"] {
            sc_mk(&format!("{k}/{x}"));
        }
        for (f, t) in [
            ("shell.json", "{\"version\": 1}"),
            ("shell.json.bak-1", "{}"),
            ("hostfix.json", "{\"widgets\": [\"a\", \"b\"]}"),
            ("profiles/one.json", "{\"name\": \"one\"}"),
            ("profiles/deep/two.json", "{\"name\": \"two\"}"),
            ("api-keys.env", "OPENAI_API_KEY=planted"),
            ("foo.token", "planted"),
            (".env", "X=planted"),
            ("id_ed25519", "planted"),
            ("my-secrets/x.json", "{\"x\": 1}"),
            (
                "creds.json",
                "{\n  \"user\": \"me\",\n  \"apiToken\": \"planted\"\n}",
            ),
            ("hooks/post.sh", "#!/bin/sh\necho planted"),
            (".git/config", "[remote \"o\"] url = https://planted@x"),
        ] {
            sc_put(&format!("{k}/{f}"), t);
        }
        sc_put(&format!("{d}/outside.json"), "{\"outside\": \"planted\"}");
        sc_ln(&format!("{d}/outside.json"), &format!("{k}/out.json"));
        sc_ln("hostfix.json", &format!("{k}/alias.json"));
        sc_ln("api-keys.env", &format!("{k}/sneaky.json"));
        sc_ln("profiles", &format!("{k}/linkdir"));
        sc_ln("nowhere.json", &format!("{k}/dangling.json"));
        std::fs::write(format!("{k}/big.json"), vec![0u8; 2 << 20]).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(format!("{k}/pipe"))
                .status()
                .unwrap()
                .success()
        );
        let h = format!("{d}/home");
        sc_mk(&h);
        let c = sc_cx();
        let said = desk_files(&c, k.as_bytes(), None).unwrap();
        let out = desk_files(&c, k.as_bytes(), Some(h.as_bytes())).unwrap();
        assert_eq!(out, said, "with a HOME: the lines said without one");
        let copied: Vec<&[u8]> = out
            .split(|&b| b == b'\n')
            .filter_map(|l| l.strip_prefix(b"copied ".as_slice()))
            .collect();
        assert_eq!(copied.len(), 4, "{}", String::from_utf8_lossy(&out));
        assert_eq!(
            sc_files(&h),
            [
                ".config/omarchy/alias.json",
                ".config/omarchy/hostfix.json",
                ".config/omarchy/profiles/deep/two.json",
                ".config/omarchy/profiles/one.json"
            ],
            "the box HOME has only what was copied"
        );
        assert!(
            sc_files(&h).iter().all(|f| !sc_is_ln(&format!("{h}/{f}"))),
            "...as files (no link)"
        );
        assert_eq!(
            sc_read(&format!("{h}/.config/omarchy/alias.json")),
            "{\"widgets\": [\"a\", \"b\"]}",
            "...the content as the desk's"
        );
        assert!(!sc_holds(&h, "planted"), "...nothing planted in it");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Finding 758: a big file in extensions/ is held back unread (grep -z would hold it whole), said
    /// so; one at the cap is still looked into.
    #[test]
    fn extensions_big_file_held_back() {
        if !crate::exec::tools_or_skip("extensions_big_file_held_back", &["grep"]) {
            return;
        }
        let d = sc_tmp("extbig");
        let e = format!("{d}/extensions");
        sc_mk(&format!("{e}/p"));
        sc_put(&format!("{e}/p/ok.json"), "{\"x\": 1}");
        let f = std::fs::File::create(format!("{e}/p/big.json")).unwrap();
        f.set_len(EXTENSION_FILE_MAX + 1).unwrap();
        let f = std::fs::File::create(format!("{e}/p/at.json")).unwrap();
        f.set_len(EXTENSION_FILE_MAX).unwrap();
        let held = extensions_held_back(e.as_bytes());
        assert_eq!(
            held,
            vec![(b"p/big.json".to_vec(), "over 8 MiB, not looked into")]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Finding 798: the look's folders go through the content check: a kitty.conf that sets a key for
    /// its shells, and a text file over 1 MiB, stay on the desk; the rest, a picture and a video of any
    /// size among it, is copied.
    #[test]
    fn look_copy_holds_keys_back() {
        if !crate::exec::tools_or_skip("look_copy_holds_keys_back", &["tar", "grep"]) {
            return;
        }
        let c = sc_cx();
        let d = sc_tmp("lookkeys");
        let k = format!("{d}/kitty");
        sc_mk(&format!("{k}/themes"));
        sc_put(
            &format!("{k}/kitty.conf"),
            "font_size 11\nenv OPENAI_API_KEY=sk-abcdefghijklmnopqrstuvwx\n",
        );
        sc_put(&format!("{k}/themes/dark.conf"), "background #000000\n");
        let f = std::fs::File::create(format!("{k}/big.conf")).unwrap();
        f.set_len(LINK_FILE_MAX + 1).unwrap();
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.resize((LINK_FILE_MAX + 1) as usize, b'x');
        std::fs::write(format!("{k}/wall.png"), &png).unwrap();
        let mut mp4 = b"\0\0\0\x20ftypisom".to_vec();
        mp4.resize((LINK_FILE_MAX + 1) as usize, b'x');
        std::fs::write(format!("{k}/intro.mp4"), &mp4).unwrap();
        let h = format!("{d}/home");
        sc_mk(&h);
        seed_copy_look(&c, &sc_src(&k), h.as_bytes(), &sc_dest(".config/kitty")).unwrap();
        let t = |x: &str| format!("{h}/.config/kitty/{x}");
        assert!(
            !sc_there(&t("kitty.conf")),
            "a config holding a key: not seeded"
        );
        assert!(
            !sc_holds(&h, "sk-abcdefghijklmnop"),
            "...nothing of it in the box HOME"
        );
        assert!(
            !sc_there(&t("big.conf")),
            "a text file over 1 MiB: not seeded"
        );
        assert_eq!(sc_read(&t("themes/dark.conf")), "background #000000");
        assert!(sc_there(&t("wall.png")), "a picture over 1 MiB: copied");
        assert!(sc_there(&t("intro.mp4")), "a video over 1 MiB: copied");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// t_unit_no_seed (#231): the desk's extensions/ in the box HOME, without its hidden files; each
    /// file or folder a --plugin's code names there said once, with every plugin that reads it; a
    /// --desk-shell plugin's copied unsaid; --no-seed extensions: nothing.
    #[test]
    fn extensions_as_bash() {
        if !crate::exec::tools_or_skip("extensions_as_bash", &["tar", "grep"]) {
            return;
        }
        let d = sc_tmp("ext");
        let e = format!("{d}/desk/extensions");
        sc_mk(&format!("{e}/tx-scripts"));
        for (f, t) in [
            ("tx-wheel.json", "{\"enabled\": false}"),
            ("other.json", "{\"other\": 1}"),
            ("tx-wheel", "bare"),
            (".hidden.json", "{\"hidden\": 1}"),
            ("tx-scripts/x", "echo hi"),
        ] {
            sc_put(&format!("{e}/{f}"), t);
        }
        for n in ["pa", "pb", "pc"] {
            sc_mk(&format!("{d}/{n}"));
            sc_put(
                &format!("{d}/{n}/manifest.json"),
                &format!("{{\"id\": \"tx.{n}\"}}"),
            );
        }
        sc_put(
            &format!("{d}/pa/bindings.lua"),
            "local f = config .. \"/omarchy/extensions/tx-wheel.json\"\nlocal s = \"/omarchy/extensions/tx-scripts/\"",
        );
        sc_put(
            &format!("{d}/pb/Settings.qml"),
            "path: Quickshell.env(\"HOME\") + \"/.config/omarchy/extensions/tx-wheel.json\"",
        );
        let c = sc_cx();
        let look = Look { omarchy: b"" };
        let se = |h: &str, desk_ids: &[&str], no_seed: &str, plugins: &[&str]| -> String {
            let plan = SeedPlan {
                desk_ids: desk_ids.iter().map(|i| i.as_bytes().to_vec()).collect(),
                no_seed: no_seed.as_bytes().to_vec(),
                plugins: plugins
                    .iter()
                    .map(|n| {
                        (
                            format!("tx.{n}").into_bytes(),
                            format!("{d}/{n}").into_bytes(),
                        )
                    })
                    .collect(),
                ..SeedPlan::default()
            };
            sc_mk(h);
            let (r, said) = crate::exit::heard(|| {
                sc_env(
                    &[
                        ("OMABOX_DESK_CONFIG", &format!("{d}/desk")),
                        ("HOME", &format!("{d}/fh")),
                    ],
                    || seed_extensions(&c, &look, &plan, h.as_bytes()),
                )
            });
            r.unwrap();
            said
        };
        let out = se(&format!("{d}/home"), &[], "", &["pa", "pb", "pc"]);
        let seeded: Vec<&str> = out.lines().filter(|l| l.contains("seeded")).collect();
        assert!(seeded.contains(&format!("omabox: up: seeded extensions/tx-wheel.json from {d}/desk: plugins tx.pa tx.pb read it (--no-seed extensions starts without it)").as_str()), "a file two --plugins name: said once, with both: {out}");
        assert!(
            out.contains(&format!(
                "seeded extensions/tx-scripts from {d}/desk: plugin tx.pa reads it"
            )),
            "...a folder one names: {out}"
        );
        assert_eq!(
            seeded.len(),
            2,
            "...nothing else: not a file no plugin names, nor one whose name only starts another's: {out}"
        );
        let x = format!("{d}/home/.config/omarchy/extensions");
        assert_eq!(
            sc_files(&x),
            ["other.json", "tx-scripts/x", "tx-wheel", "tx-wheel.json"],
            "the box HOME has the desk's extensions, without its hidden files"
        );
        assert_eq!(
            sc_read(&format!("{x}/tx-wheel.json")),
            "{\"enabled\": false}",
            "...as the desk has them"
        );
        let out = se(
            &format!("{d}/home2"),
            &["tx.pa", "tx.pb"],
            "",
            &["pa", "pb"],
        );
        assert!(
            !out.contains("seeded"),
            "a --desk-shell plugin's: copied, unsaid (that box says the desk as a whole): {out}"
        );
        assert!(
            sc_there(&format!(
                "{d}/home2/.config/omarchy/extensions/tx-wheel.json"
            )),
            "...still copied"
        );
        assert_eq!(
            se(&format!("{d}/home3"), &[], "extensions", &["pa"]),
            "",
            "--no-seed extensions: nothing copied, nothing said"
        );
        assert!(
            !sc_there(&format!("{d}/home3/.config/omarchy/extensions")),
            "...no extensions folder made"
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A plain box's HOME (#247): git's name and email and the bus's service dir, nothing of the
    /// user's Omarchy look (no skel, bar, theme, terminal configs), whatever the desk has.
    #[test]
    fn plain_home_has_no_omarchy() {
        let _l = LINK_TESTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !crate::exec::tools_or_skip("plain_home_has_no_omarchy", &["git"]) {
            return;
        }
        let d = sc_tmp("plain");
        let fh = format!("{d}/fh");
        for x in [
            ".config/omarchy/branding",
            ".config/foot",
            ".local/state/omarchy/current/theme",
        ] {
            sc_mk(&format!("{fh}/{x}"));
        }
        sc_put(&format!("{fh}/.config/foot/foot.ini"), "[main]");
        sc_put(&format!("{fh}/.config/omarchy/shell.json"), "{}");
        let h = format!("{d}/home");
        sc_mk(&h);
        let plan = SeedPlan {
            plain: true,
            ..SeedPlan::default()
        };
        let c = sc_cx();
        let r = sc_env(
            &[
                ("HOME", &fh),
                ("XDG_CONFIG_HOME", &format!("{fh}/.config")),
                ("OMABOX_DESK_CONFIG", &format!("{fh}/.config/omarchy")),
            ],
            || seed_home(&c, &plan, h.as_bytes()),
        );
        assert!(r.unwrap().is_empty(), "no desk files");
        // (git runs with the real environment, not the test's: whichever identity it has, and
        // only that: t_no_git_identity checks it in a box)
        let files = sc_files(&h);
        assert!(
            files.is_empty() || files == [".gitconfig"],
            "only git's identity: {files:?}"
        );
        let g = sc_read(&format!("{h}/.gitconfig"));
        assert!(
            g.lines().all(|l| l.trim().is_empty()
                || l == "[user]"
                || l.trim_start().starts_with("name = ")
                || l.trim_start().starts_with("email = ")),
            "...never the rest: {g}"
        );
        assert!(
            std::path::Path::new(&format!("{h}/.local/share/dbus-1/services")).is_dir(),
            "the bus's service dir"
        );
        for x in [".config/omarchy", ".local/state/omarchy", ".config/foot"] {
            assert!(!sc_there(&format!("{h}/{x}")), "no {x}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// #570: a neutral box (clean or stock, no --keep identity) gets git's name and email as
    /// user@omabox, whatever the user's are; --keep identity, or a box neither, does not.
    #[test]
    fn neutral_git_identity() {
        if !crate::exec::tools_or_skip("neutral_git_identity", &["git"]) {
            return;
        }
        let d = sc_tmp("neutral-git");
        let h = format!("{d}/home");
        sc_mk(&h);
        seed_git(h.as_bytes(), true).unwrap();
        let g = sc_read(&format!("{h}/.gitconfig"));
        let l: Vec<&str> = g.lines().map(str::trim).collect();
        assert_eq!(l, ["[user]", "name = user", "email = user@omabox"], "{g}");
        let plan = |stock, clean, keep: &str| SeedPlan {
            stock,
            clean,
            clean_keep: keep.as_bytes().to_vec(),
            ..SeedPlan::default()
        };
        assert!(plan(true, false, "").neutral(), "stock");
        assert!(
            plan(false, true, "fonts").neutral(),
            "clean (a plain one: stock unset)"
        );
        assert!(
            !plan(true, true, "wallpaper,identity").neutral(),
            "--keep identity"
        );
        assert!(!plan(false, false, "").neutral(), "a box neither");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// t_unit_desk_fonts (#261): the desk's font folders (OMABOX_DESK_HOME, a fake desk HOME) for a
    /// read-only mount at their place in the box HOME, said; a link out of them said; the box HOME's
    /// own folder kept; a refused or missing folder said; --no-seed fonts and --clean leave them out.
    #[test]
    fn fonts_as_bash() {
        let d = sc_tmp("fonts");
        for x in [
            "desk/.local/share/fonts/fam",
            "desk/.fonts",
            "elsewhere",
            "fh/.ssh",
            "desk2",
            "desk3",
        ] {
            sc_mk(&format!("{d}/{x}"));
        }
        sc_put(&format!("{d}/desk/.local/share/fonts/fam/a.ttf"), "x");
        sc_put(&format!("{d}/elsewhere/b.ttf"), "y");
        sc_put(&format!("{d}/desk/.fonts/c.otf"), "z");
        let f = format!("{d}/desk/.local/share/fonts");
        sc_ln(&format!("{d}/elsewhere/b.ttf"), &format!("{f}/out.ttf"));
        sc_ln("fam/a.ttf", &format!("{f}/in.ttf"));
        sc_ln("/usr/share/fonts", &format!("{f}/sys"));
        sc_ln(&format!("{d}/gone.ttf"), &format!("{f}/broken.ttf"));
        sc_ln(&format!("{d}/fh/.ssh"), &format!("{d}/desk2/.fonts"));
        sc_put(&format!("{d}/desk3/.fonts"), "no");
        let c = sc_cx();
        // sf DESK HOME NO_SEED CLEAN CLEAN_KEEP: what seed_fonts says, and its mounts (SRC<TAB>REL)
        let sf = |desk: &str,
                  h: &str,
                  no_seed: &str,
                  clean: bool,
                  keep: &str|
         -> (String, Vec<String>) {
            let plan = SeedPlan {
                no_seed: no_seed.as_bytes().to_vec(),
                // (--clean is --stock plus its freezes: up sets both)
                stock: clean,
                clean,
                clean_keep: keep.as_bytes().to_vec(),
                ..SeedPlan::default()
            };
            let (r, said) = crate::exit::heard(|| {
                sc_env(
                    &[
                        ("OMABOX_DESK_HOME", &format!("{d}/{desk}")),
                        ("HOME", &format!("{d}/fh")),
                    ],
                    || seed_fonts(&c, &plan, format!("{d}/{h}").as_bytes()),
                )
            });
            let m = r
                .unwrap()
                .iter()
                .map(|(s, r)| {
                    format!(
                        "{}\t{}",
                        String::from_utf8_lossy(s),
                        String::from_utf8_lossy(r)
                    )
                })
                .collect();
            (said, m)
        };
        let r = d.clone(); // (sc_tmp's path is physical: readlink -f's)
        let (said, m) = sf("desk", "h1", "", false, "");
        assert!(said.contains(&format!("omabox: up: your desk's fonts are in the box, read-only: {f} {d}/desk/.fonts (--no-seed fonts starts without them)")), "both folders, read-only, said, with the way out: {said}");
        assert_eq!(
            m,
            [
                format!("{r}/desk/.local/share/fonts\t.local/share/fonts"),
                format!("{r}/desk/.fonts\t.fonts")
            ],
            "...each mounted from where it is, at its place in the box HOME"
        );
        assert!(
            std::path::Path::new(&format!("{d}/h1/.local/share/fonts")).is_dir()
                && std::path::Path::new(&format!("{d}/h1/.fonts")).is_dir(),
            "...their mount points made"
        );
        assert_eq!(
            said.lines()
                .filter(|l| l.contains("link(s)"))
                .collect::<Vec<_>>(),
            [format!(
                "omabox: up: 1 link(s) in {f} lead out of it, so they lead nowhere in the box (out.ttf -> {d}/elsewhere/b.ttf)"
            )],
            "a link out of them said (one inside, one into /usr and a broken one are not)"
        );
        assert_eq!(
            sf("desk", "h2", "fonts", false, ""),
            (String::new(), vec![]),
            "--no-seed fonts: nothing, nothing said"
        );
        assert_eq!(
            sf("desk", "h2", "extensions,fonts", false, ""),
            (String::new(), vec![]),
            "...nor with extensions beside it"
        );
        assert_eq!(
            sf("desk", "h2", "", true, ""),
            (String::new(), vec![]),
            "--stock (--clean too): nothing, nothing said"
        );
        assert!(
            sf("desk", "h3", "", true, "clock,fonts")
                .0
                .contains(&format!("read-only: {f} {d}/desk/.fonts")),
            "--clean --keep fonts: both"
        );
        sc_mk(&format!("{d}/h4/.local/share/fonts/mine"));
        let (said, m) = sf("desk", "h4", "", false, "");
        assert!(said.contains(&format!("not mounting {f}: the box HOME has a .local/share/fonts of its own (the save's or a --seed's), which it keeps")), "the box HOME's own folder (a save's, a --seed's): kept, said: {said}");
        assert_eq!(
            m,
            [format!("{r}/desk/.fonts\t.fonts")],
            "...the other still mounted"
        );
        assert!(
            std::path::Path::new(&format!("{d}/h4/.local/share/fonts/mine")).is_dir(),
            "...its own left as it was"
        );
        sc_mk(&format!("{d}/h5/.local/share"));
        sc_mk(&format!("{d}/h5x"));
        sc_ln(&format!("{d}/h5x"), &format!("{d}/h5/.local/share/fonts"));
        let (_, m) = sf("desk", "h5", "", false, "");
        let h5 = format!("{d}/h5/.local/share/fonts");
        assert!(
            std::path::Path::new(&h5).is_dir() && !sc_is_ln(&h5),
            "a link there (a save's): replaced by a folder, not mounted through"
        );
        assert!(
            m.contains(&format!("{r}/desk/.local/share/fonts\t.local/share/fonts")),
            "...and the desk's mounted there"
        );
        let (said, m) = sf("desk2", "h6", "", false, "");
        assert!(
            said.contains(&format!("omabox: up: not mounting {d}/desk2/.fonts: ")),
            "a folder refuse_src refuses (a link to a secret store): said, not mounted: {said}"
        );
        assert!(m.is_empty(), "...nothing to mount");
        assert_eq!(
            sf("desk3", "h7", "", false, "").0,
            format!(
                "omabox: up: not mounting {d}/desk3/.fonts: not a folder (or a link to none)\n"
            ),
            "not a folder: said"
        );
        assert_eq!(
            sf("elsewhere", "h8", "", false, ""),
            (String::new(), vec![]),
            "none on the desk: nothing said"
        );
        std::fs::remove_dir_all(&d).unwrap();
    }
}
