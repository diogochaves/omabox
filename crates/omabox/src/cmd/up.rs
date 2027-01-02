//! `omabox up [NAME] [OPTIONS]` (#324 wave 5a): start a box. Here the words are read and checked,
//! the name locked, and every refusal said before anything is made; cmd/up_box.rs makes the box. A
//! box that is up already is said as such (up_already), or refused when it lacks what was asked for.
//!
//! Rules held by construction (#355, SECURITY.md): the bwrap command is built by bwrap.rs (S1, S3,
//! S4), the network by net.rs (S5, S10), the HOME by seed.rs (S2), the host's Hyprland is acted on
//! only through host::HostSilent (S8, as everywhere: #366), and the started box's mounts are checked for the seat's paths
//! (up_box.rs's seat_check, S1).

use crate::args::{optarg, unknown_opt_hint};
use crate::boxes::{self, box_alive};
use crate::boxmeta::BoxMeta;
use crate::cat;
use crate::exit::{self, Ctx, Exit, Res, say};
use crate::install::{self, Aq};
use crate::jail::in_jail;
use crate::jailpath::{self, jail_path, jail_refuse};
use crate::json;
use crate::net::Ports;
use crate::paths::{dir_of, tilde};
use crate::procfs;
use crate::render::{self, RenderNode};
use crate::repo::{jail_root, norepo_note, readlink_f, refuse_src, repo_top};
use crate::shell;
use crate::upspec::{self, Desktop, SeedRefused, refuse_dest};
use std::time::Duration;

/// What `up --net host` says on stderr through the 1.4 release line (#313, finding 706).
pub const HOST_NOTE: &str = "note: --net host now shares the host's network namespace (before 1.4 it meant --net connected)";

const W_WHOLE: &str = "a folder this jail was given whole (its project, or one of its maps)";
const W_PLUGIN: &str = "a plugin's folder (with a manifest.json) this jail was given whole (its project, or one of its maps), nor inside one the box has";
const W_THEME: &str = "a folder in this jail's project nor one it was given whole";
const W_HYPR: &str = "in this jail's project nor in a folder it was given whole (or is not a Hyprland build's binary there)";
const W_QS: &str = "in this jail's project nor in a folder it was given whole (or is not a Quickshell build's binary there)";
const W_OMARCHY: &str =
    "in this jail's project nor a folder it was given whole (or is not an Omarchy tree there)";

/// The options up_already compares when given (finding 134).
const GIVEN: &[&str] = &[
    "size",
    "interactive",
    "plugin",
    "net",
    "allow",
    "addr",
    "from",
    "home-ram",
    "hyprland",
    "quickshell",
    "omarchy",
    "stock-bar",
    "desk-shell",
    "systemd",
    "audio",
    "polkit",
    "xwayland",
    "autoreload",
    "no-shell",
    "no-pointer",
    "dnd",
    "no-dock",
    "seed",
    "no-seed",
    "monitor",
    "theme-dir",
    "theme",
    "clean",
    "stock",
    "desktop",
    "shell",
    "pkg",
];

/// cmd_up's state: what the options set, then what up worked out from them.
#[derive(Default)]
pub struct Up {
    pub t0: Vec<u8>,
    pub name: Vec<u8>,
    pub json: bool,
    pub size: Vec<u8>,
    pub scale: Vec<u8>,
    pub ws: Vec<u8>,
    pub new: bool,
    pub confirm: Vec<u8>,
    pub confirm_from: &'static str,
    pub interactive: bool,
    pub plugin_args: Vec<Vec<u8>>,
    pub plugin_given: Vec<Vec<u8>>,
    pub overlays: Vec<Vec<u8>>,
    /// (src, dest) of each read-only mount, as robind_spec has them.
    pub robinds: Vec<(Vec<u8>, Vec<u8>)>,
    /// (src, rel) of each --seed.
    pub seeds: Vec<(Vec<u8>, Vec<u8>)>,
    pub no_seed: Vec<u8>,
    pub monitors: Vec<Vec<u8>>,
    pub theme_dirs: Vec<Vec<u8>>,
    pub theme_given: Vec<Vec<u8>>,
    pub theme: Vec<u8>,
    /// --theme was given (not --clean's default): only then does up check the named theme (#462).
    pub theme_asked: bool,
    pub net: Vec<u8>,
    pub net_set: bool,
    pub allow: Vec<u8>,
    pub allow_ports: Ports,
    /// protect-ports (S10), read once.
    pub protect: Ports,
    pub net_addrs: Vec<Vec<u8>>,
    /// --env KEY=VAL: (KEY, VAL), as bwrap's --setenv takes them.
    pub envs: Vec<(Vec<u8>, Vec<u8>)>,
    pub idle: Vec<u8>,
    pub idle_how: &'static str,
    pub idle_s: i64,
    pub from: Vec<u8>,
    pub from_dir: Vec<u8>,
    /// --home-ram SIZE (#520): the box's HOME a tmpfs of its own, capped at these bytes; 0: on disk.
    pub home_ram: u64,
    pub hyprland: Vec<u8>,
    /// --hyprland's (or OMABOX_HYPRLAND's): the binary is `hyprland`; a folder's libraries and
    /// hyprctl (#424).
    pub hypr: install::Hypr,
    pub hypr_given: Vec<u8>,
    pub hypr_bind: bool,
    pub quickshell: Vec<u8>,
    pub qs_given: Vec<u8>,
    pub qs_bind: bool,
    pub omarchy: Vec<u8>,
    pub omarchy_given: Vec<u8>,
    pub omarchy_bind: bool,
    pub owner: Vec<u8>,
    /// --scene FILE (#489): the windows the box starts with, read and checked before any box.
    pub scene: Option<crate::cmd::scene::Scene>,
    pub agent: Vec<u8>,
    pub stock_bar: bool,
    /// --stock (#265): a new Omarchy user's desktop; --clean sets it too (a stock box with freezes).
    pub stock: bool,
    pub clean: bool,
    pub clean_keep: Vec<u8>,
    pub clean_lang: Vec<u8>,
    pub clean_zone: Vec<u8>,
    pub desk_shell: bool,
    pub desk: Vec<u8>,
    pub desk_shown: Vec<u8>,
    pub desk_ids: Vec<u8>,
    pub systemd: bool,
    pub audio: bool,
    pub polkit: bool,
    pub xwayland: bool,
    pub autoreload: bool,
    pub shell: bool,
    /// --desktop's (#247), and the desktop the box gets (upspec::resolve_desktop, in checks).
    pub desktop_given: Option<Desktop>,
    pub desktop: Desktop,
    /// How it was chosen: --desktop, the config, or what the machine has (up says a plain one).
    pub chosen: upspec::Chosen,
    /// The box's HOME inside it (#321): a desk box's at the user's HOME path (upspec::desk_home),
    /// set in checks; empty for /home/sbx (box_home).
    pub home: Vec<u8>,
    /// A desk box's base (#321, finding 708): upspec::desk_base, set in checks.
    pub desk_base: upspec::DeskBase,
    /// What a desk box's copy of the desktop did (#321 step 2): deskcopy's lines read back, set
    /// once the HOME is seeded (box.json desk_copy, shell_guess, shell_from; OMABOX_DESK_SHELL).
    pub desk_copy: crate::deskcopy::Report,
    /// Each --seed as given, read with seed_spec once the box's HOME is known (the end of parse).
    pub seed_args: Vec<Vec<u8>>,
    /// `--pkg NAME...` (#557): the names, each once, as given; and what make laid in for them.
    pub pkg_names: Vec<Vec<u8>>,
    pub pkgs: Vec<crate::pkg::Laid>,
    /// The caches pacman's hooks would build for them (#575), built for the box, or None.
    pub pkg_caches: Option<crate::pkgcache::Caches>,
    /// `--shell CMD` (#247): a plain box's shell is CMD, run by share/shell.sh's slot.
    pub shell_cmd: Vec<u8>,
    pub nopointer: bool,
    /// --dnd, --no-dock (#309): Do Not Disturb on, the dock off, in the box's shell once it is up.
    pub dnd: bool,
    pub nodock: bool,
    /// The options given, for up_already.
    pub given: Vec<&'static str>,
    /// The host paths --ro-bind, --seed, --overlay and --theme-dir name, as named: (verb, path, prep).
    pub named: Vec<(&'static str, Vec<u8>, &'static str)>,
    /// Each plugin the box mounts or links.
    pub plugins: Vec<crate::plugins::Plugin>,
    /// The plugins linked to at their own path (finding 241), by id.
    pub linked: Vec<Vec<u8>>,
    /// What up mounts by itself (the repo, its git dirs): left out, said, where a named one is refused.
    pub auto: Vec<Vec<u8>>,
    /// --ro-bind's words for bwrap, checked: (src, dest).
    pub ro_args: Vec<(Vec<u8>, Vec<u8>)>,
    /// A jailed caller's covers (#210): what goes over a hidden path (from the box dir), and the
    /// folders jail_verify checks.
    pub covers: Vec<(jailpath::CoverKind, Vec<u8>)>,
    pub cover_srcs: Vec<Vec<u8>>,
    pub render: Option<RenderNode>,
    pub aq: Aq,
    /// The render node's VRAM, read at its choice and said after the box is up (#470).
    pub vram: Option<render::VramWatch>,
    /// --gpu (#691), render::ask_gpu's: a headless box's GPU by name.
    pub gpu: bool,
    /// The lock on the name (one up or down at a time) and up --new's on the choice of a name.
    pub lock: Option<crate::boxes::Lock>,
    pub newlock: Option<crate::boxes::Lock>,
}

impl Up {
    pub fn has(&self, opt: &str) -> bool {
        self.given.contains(&opt)
    }

    pub fn clean_has(&self, k: &str) -> bool {
        upspec::clean_has(&self.clean_keep, k)
    }

    /// No name of the user's in the box (#247, #570): a clean or stock box is CLEAN_USER on
    /// CLEAN_HOST (its hostname, USER and LOGNAME, its passwd and group entries, git's name and
    /// email), unless --keep identity.
    pub fn neutral(&self) -> bool {
        (self.clean || self.stock) && !self.clean_has("identity")
    }

    /// Plain, or desk on a plain base (#247, #321): Desktop::plain_like with this box's desk_base.
    pub fn plain_like(&self) -> bool {
        self.desktop.plain_like(self.desk_base)
    }

    /// The box's HOME inside it (#321): /home/sbx, or a desk box's at the user's HOME path.
    pub fn box_home(&self) -> &[u8] {
        if self.home.is_empty() {
            crate::boxes::SBX_HOME.as_bytes()
        } else {
            &self.home
        }
    }

    /// `${omarchy:-/usr/share/omarchy}`.
    pub fn tree(&self) -> Vec<u8> {
        if self.omarchy.is_empty() {
            b"/usr/share/omarchy".to_vec()
        } else {
            self.omarchy.clone()
        }
    }
}

/// `${V%%PAT*}`: what comes before PAT's first occurrence.
pub fn before<'a>(v: &'a [u8], pat: &[u8]) -> &'a [u8] {
    v.windows(pat.len())
        .position(|w| w == pat)
        .map_or(v, |i| &v[..i])
}

pub fn pid_self() -> Vec<u8> {
    std::process::id().to_string().into_bytes()
}

/// Who this up is, as a down that came while it was starting is told by: its pid and start. A
/// broker's is the jailed caller's (#404, finding 579): its call began before the broker made this
/// process, and a user's down between the two came while it was starting.
fn up_origin() -> (Vec<u8>, Vec<u8>) {
    match crate::broker_side::caller() {
        Some((pid, start)) => (pid.clone(), start.clone()),
        None => (pid_self(), procfs::self_start().unwrap_or_default()),
    }
}

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let mut u = Up {
        // (a down started after this asks for the box gone, even before it has a lock)
        t0: up_origin().1,
        size: b"1920x1080".to_vec(),
        net: b"connected".to_vec(),
        idle: shell::env("OMABOX_IDLE")
            .filter(|v| !v.is_empty())
            .unwrap_or(b"2h".to_vec()),
        idle_how: "OMABOX_IDLE=",
        hypr_bind: true,
        qs_bind: true,
        omarchy_bind: true,
        shell: true,
        confirm_from: "flag",
        ..Up::default()
    };
    if parse(ctx, args, &mut u)? {
        return Ok(());
    }
    // --scene (#489): on the box this up started, or on the one it found up (the same scene
    // again opens nothing twice). Nothing of it on stdout, which is up's own.
    let scene = u.scene.take();
    if checks(ctx, &mut u)? {
        crate::cmd::up_box::make(ctx, u)?;
    }
    let Some(scene) = scene else {
        return Ok(());
    };
    if crate::cmd::scene::apply(ctx, &scene, crate::cmd::scene::TIMEOUT_MS, None)? {
        return Ok(());
    }
    say(cat!(
        "up: box '",
        ctx.name,
        "' is up, its scene not as asked (again, once fixed: omabox scene -b ",
        shell::quote_q(&ctx.name),
        " FILE)"
    ));
    Err(Exit(1))
}

/// `--hyprland PATH` (or OMABOX_HYPRLAND's PATH) into U: a binary or a folder (install::hypr_target).
fn set_hyprland(ctx: &Ctx, u: &mut Up, val: &[u8], jailed: bool) -> Res<()> {
    let h = if jailed {
        jail_path(val)
            .and_then(|g| exit::muted(|| install::hypr_target(ctx, &g).ok()))
            .ok_or_else(|| jail_refuse(ctx, "--hyprland", val, W_HYPR))?
    } else {
        install::hypr_target(ctx, val)?
    };
    u.hyprland = h.bin.clone();
    u.hypr = h;
    u.hypr_given = val.to_vec();
    Ok(())
}

/// Reads the words into U: true for --help (said).
fn parse(ctx: &mut Ctx, args: &[Vec<u8>], u: &mut Up) -> Res<bool> {
    let jailed = in_jail();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let v = args.get(i + 1);
        let val = v.cloned().unwrap_or_default();
        if let Some(o) = a.strip_prefix(b"--")
            && let Some(g) = GIVEN.iter().find(|g| g.as_bytes() == o)
            && !u.given.contains(g)
        {
            u.given.push(g);
        }
        let mut takes = true;
        match a.as_slice() {
            b"-b" | b"--box" => {
                optarg(ctx, a, v)?;
                u.name = val;
            }
            b"--size" => {
                optarg(ctx, a, v)?;
                u.size = val;
            }
            b"--workspace" => {
                optarg(ctx, a, v)?;
                u.ws = crate::deskwin::ws_check(&val).ok_or_else(|| {
                    ctx.die(cat!(
                        "--workspace: 1-99, special (the scratchpad, SUPER+S) or special:NAME, got ",
                        val
                    ))
                })?;
            }
            b"--plugin" => {
                optarg(ctx, a, v)?;
                let g = if jailed {
                    jail_path(&val).ok_or_else(|| jail_refuse(ctx, "--plugin", &val, W_PLUGIN))?
                } else {
                    val.clone()
                };
                u.plugin_args.push(g);
                u.plugin_given.push(val);
            }
            b"--overlay" => {
                optarg(ctx, a, v)?;
                let g = if jailed {
                    jail_path(&val)
                        .filter(|g| shell::path(g).is_dir())
                        .and_then(|g| jail_root(&g))
                        .ok_or_else(|| jail_refuse(ctx, "--overlay", &val, W_WHOLE))?
                } else {
                    if !shell::path(&val).is_dir() {
                        return Err(ctx.die(cat!("--overlay: no such directory: ", val)));
                    }
                    readlink_f(&val).unwrap_or_default()
                };
                u.overlays.push(g);
                u.named.push(("overlay", val, "in"));
            }
            b"--ro-bind" => {
                optarg(ctx, a, v)?;
                let src_word = before(&val, b":/").to_vec();
                let Some(spec) = upspec::robind_spec(&val) else {
                    if jailed {
                        return Err(jail_refuse(ctx, "--ro-bind", &src_word, W_WHOLE));
                    }
                    return Err(ctx.die(cat!("--ro-bind: no such path: ", src_word)));
                };
                u.robinds.push(spec.clone());
                // (a link: at its own path too, as its folder in the box shows it, #531)
                if let Some(l) = upspec::robind_link_path(&val)
                    && l != spec.1
                {
                    u.robinds.push((spec.0, l));
                }
                u.named.push(("mount", tilde(&src_word), "into"));
            }
            b"--seed" => {
                optarg(ctx, a, v)?;
                u.seed_args.push(val.clone());
                u.named.push(("seed", tilde(before(&val, b":")), "into"));
            }
            b"--no-seed" => {
                optarg(ctx, a, v)?;
                u.no_seed = upspec::no_seed_spec(&val, &u.no_seed).map_err(|()| ctx.refused())?;
            }
            b"--monitor" => {
                optarg(ctx, a, v)?;
                if crate::mon::monitor_spec(&val).is_err() {
                    return Err(ctx.refused());
                }
                u.monitors.push(val);
            }
            b"--theme-dir" => {
                optarg(ctx, a, v)?;
                let g = if jailed {
                    jail_path(&val)
                        .filter(|g| shell::path(g).is_dir())
                        .and_then(|g| jailpath::jail_sees(&g))
                        .ok_or_else(|| jail_refuse(ctx, "--theme-dir", &val, W_THEME))?
                } else {
                    if !shell::path(&val).is_dir() {
                        return Err(ctx.die(cat!("--theme-dir: no such directory: ", val)));
                    }
                    readlink_f(&val).unwrap_or_default()
                };
                let base = base_of(&g);
                if base.starts_with(b".") {
                    return Err(ctx.die(cat!(
                        "--theme-dir: a theme's name (its dir's) cannot start with a dot: ",
                        val
                    )));
                }
                if u.theme_dirs.iter().any(|t| base_of(t) == base) {
                    return Err(ctx.die(cat!("--theme-dir: two themes named ", base)));
                }
                u.theme_dirs.push(g);
                u.named.push(("mount", tilde(&val), "into"));
                u.theme_given.push(val);
            }
            b"--theme" => {
                optarg(ctx, a, v)?;
                u.theme = val;
                u.theme_asked = true;
            }
            b"--net" => {
                optarg(ctx, a, v)?;
                u.net = val;
                u.net_set = true;
            }
            b"--allow" => {
                optarg(ctx, a, v)?;
                u.allow = val;
            }
            b"--addr" => {
                optarg(ctx, a, v)?;
                let g = upspec::box_addr(&val).ok_or_else(|| {
                    ctx.die(cat!(
                        "up: --addr takes an address in a documentation range, which no real host has (192.0.2.0/24, 198.51.100.0/24, 203.0.113.0/24 or 2001:db8::/32; one address, no /prefix), got ",
                        val
                    ))
                })?;
                u.net_addrs.push(g);
            }
            b"--env" => {
                optarg(ctx, a, v)?;
                if !shell::re_match("^[A-Za-z_][A-Za-z0-9_]*=", &val) {
                    return Err(ctx.die(cat!("up: --env wants KEY=VAL, got ", val)));
                }
                let k = before(&val, b"=").to_vec();
                if crate::cmd::run::env_reserved(&k) {
                    return Err(ctx.die(cat!(
                        "up: --env cannot set ",
                        k,
                        ": it is the box session's own"
                    )));
                }
                let vv = val[k.len() + 1..].to_vec();
                u.envs.push((k, vv));
            }
            b"--idle" => {
                optarg(ctx, a, v)?;
                u.idle = val;
                u.idle_how = "--idle ";
            }
            b"--from" => {
                optarg(ctx, a, v)?;
                u.from = val;
            }
            b"--home-ram" => {
                optarg(ctx, a, v)?;
                // (S9: the HOME would be the host's RAM, reached on the host only through its
                // holder's /proc path, which no jail's policy names)
                if jailed {
                    return Err(ctx.die(
                        "up: --home-ram is not for an agent inside ai-jail: the HOME would take the host's RAM, outside what the jail was given (leave it out: the box's HOME on disk)",
                    ));
                }
                u.home_ram = crate::homeram::parse_size(&val).ok_or_else(|| {
                    ctx.usage_die(cat!(
                        "up: --home-ram takes a size, a whole number with K, M, G or T (512M, 2G): not '",
                        val,
                        "'"
                    ))
                })?;
                // at least MIN; the RAM free now is asked only when a HOME is about to be made
                // (up_box::make): an up that finds its box up never asks (finding 820)
                if let Some(why) = crate::homeram::too_small(u.home_ram) {
                    return Err(ctx.die(why));
                }
            }
            b"--hyprland" => {
                optarg(ctx, a, v)?;
                set_hyprland(ctx, u, &val, jailed)?;
            }
            b"--gpu" => {
                optarg(ctx, a, v)?;
                if !render::ask_gpu(&val) {
                    return Err(ctx.usage_die(cat!(
                        "up: --gpu takes nvidia, amd, intel, a driver's name or a PCI slot (omabox config gpu lists them), got ",
                        val
                    )));
                }
                u.gpu = true;
            }
            b"--quickshell" => {
                optarg(ctx, a, v)?;
                u.quickshell = if jailed {
                    jail_path(&val)
                        .and_then(|g| exit::muted(|| install::qs_bin(ctx, &g).ok()))
                        .ok_or_else(|| jail_refuse(ctx, "--quickshell", &val, W_QS))?
                } else {
                    install::qs_bin(ctx, &val)?
                };
                u.qs_given = val;
            }
            b"--omarchy" => {
                optarg(ctx, a, v)?;
                u.omarchy = if jailed {
                    let view = jailpath::view();
                    jail_path(&val)
                        .and_then(|g| exit::muted(|| install::omarchy_tree(ctx, &g, view).ok()))
                        .ok_or_else(|| jail_refuse(ctx, "--omarchy", &val, W_OMARCHY))?
                } else {
                    install::omarchy_tree(ctx, &val, None)?
                };
                u.omarchy_given = val;
            }
            // #247: a box with nothing of Omarchy's.
            b"--desktop" => {
                optarg(ctx, a, v)?;
                u.desktop_given = Some(Desktop::parse(&val).ok_or_else(|| {
                    ctx.usage_die(cat!("up: --desktop is ", upspec::DESKTOPS, ", got ", val))
                })?);
            }
            // #247: a plain box's shell, any of them (`dms run`, `qs -p DIR`).
            b"--shell" => {
                optarg(ctx, a, v)?;
                if val.iter().all(u8::is_ascii_whitespace) {
                    return Err(
                        ctx.usage_die("up: --shell takes the command that starts the shell")
                    );
                }
                u.shell_cmd = val;
            }
            // internal: `run`'s throwaway box goes when this pid does
            b"--owner" => {
                optarg(ctx, a, v)?;
                if !shell::re_match("^[1-9][0-9]*$", &val) {
                    return Err(ctx.die(cat!("up: --owner is a pid, got ", val)));
                }
                u.owner = val;
            }
            b"--scene" => {
                optarg(ctx, a, v)?;
                u.scene = Some(crate::cmd::scene::load(ctx, "up: --scene", &val)?);
            }
            // #557: repository packages over the box's /usr, never installed (Arch only).
            b"--pkg" => {
                optarg(ctx, a, v)?;
                if jailed {
                    return Err(ctx.die(
                        "up: --pkg is not for an agent inside ai-jail: it fetches packages over the host's network into your cache, outside what the jail was given",
                    ));
                }
                crate::pkg::names_spec(&val, &mut u.pkg_names).map_err(|e| ctx.usage_die(e))?;
                if let Some(why) = crate::pkg::not_here() {
                    return Err(ctx.die(why));
                }
            }
            b"--keep" => {
                optarg(ctx, a, v)?;
                u.clean_keep = upspec::clean_keep(&val).map_err(|()| ctx.refused())?;
            }
            _ => {
                takes = false;
                match a.as_slice() {
                    b"--json" => u.json = true,
                    b"--new" => u.new = true,
                    b"--confirm-close" => u.confirm = b"on".to_vec(),
                    b"--no-confirm-close" => u.confirm = b"off".to_vec(),
                    b"--interactive" => u.interactive = true,
                    // (#273, #287) -i is ignore-case in log and events: refused since 1.0.
                    b"-i" => {
                        return Err(ctx.usage_die(
                            "up -i is refused since 1.0: write up --interactive (-i is ignore-case in log and events)",
                        ));
                    }
                    b"--stock-bar" => u.stock_bar = true,
                    b"--clean" => u.clean = true,
                    b"--stock" => u.stock = true,
                    // The desk's config is outside any jail, and its files are the user's (#206).
                    b"--desk-shell" => {
                        if jailed {
                            ctx.parsed();
                            return Err(ctx.die(
                                "up: --desk-shell mirrors your desktop's shell config, not for an agent inside ai-jail",
                            ));
                        }
                        u.desk_shell = true;
                    }
                    b"--systemd" => u.systemd = true,
                    b"--audio" => u.audio = true,
                    b"--polkit" => u.polkit = true,
                    b"--xwayland" => u.xwayland = true,
                    b"--autoreload" => u.autoreload = true,
                    b"--no-shell" => u.shell = false,
                    b"--no-pointer" => u.nopointer = true,
                    b"--dnd" => u.dnd = true,
                    b"--no-dock" => u.nodock = true,
                    b"-h" | b"--help" => {
                        crate::args::usage("up")?;
                        return Ok(true);
                    }
                    _ if a.starts_with(b"-") => {
                        return Err(unknown_opt_hint(ctx, "up", a, up_opt_hint(a)));
                    }
                    _ => {
                        if !u.name.is_empty() {
                            return Err(ctx.die(cat!(
                                "up: one box name, got ",
                                u.name,
                                " and ",
                                a
                            )));
                        }
                        u.name = a.clone();
                    }
                }
            }
        }
        i += if takes { 2 } else { 1 };
    }
    // OMABOX_HYPRLAND=PATH: --hyprland's default, for every box this environment starts (a suite run
    // on another Hyprland, #424). A --hyprland on the line wins.
    if u.hypr_given.is_empty()
        && let Some(v) = shell::env("OMABOX_HYPRLAND").filter(|v| !v.is_empty())
    {
        set_hyprland(ctx, u, &v, jailed)?;
    }
    // --seed's DEST is in the box HOME (~/x, or the HOME's path): a desk box's (#321) is the user's
    // HOME path, known once --desktop is read (the config never makes a box a desk one).
    let seed_home = if u.desktop_given == Some(Desktop::Desk) {
        let h = shell::env_or_empty("HOME");
        upspec::desk_home(&h).unwrap_or(h)
    } else {
        crate::boxes::SBX_HOME.as_bytes().to_vec()
    };
    for val in std::mem::take(&mut u.seed_args) {
        match upspec::seed_spec(&val, &seed_home) {
            Ok(spec) => u.seeds.push(spec),
            Err(e) => {
                if e == SeedRefused::Jail {
                    ctx.parsed();
                }
                return Err(ctx.refused());
            }
        }
    }
    Ok(false)
}

/// `${G##*/}`.
fn base_of(g: &[u8]) -> Vec<u8> {
    match g.iter().rposition(|&c| c == b'/') {
        Some(i) => g[i + 1..].to_vec(),
        None => g.to_vec(),
    }
}

/// What a plain box (#247) cannot have: each option that needs Omarchy's tree, its shell or the
/// user's Omarchy look, refused as given, saying why the box is plain. --clean is the generic part
/// of it there (no bar or clock of Omarchy's to freeze: --keep bar and clock refused).
fn plain_refusals(ctx: &Ctx, u: &Up) -> Res<()> {
    let keeps = |w| u.clean && upspec::clean_has(&u.clean_keep, w);
    for (opt, given) in [
        ("--plugin", !u.plugin_args.is_empty()),
        ("--theme", !u.theme.is_empty()),
        ("--theme-dir", !u.theme_dirs.is_empty()),
        ("--stock-bar", u.stock_bar),
        ("--stock", u.stock),
        ("--keep bar", keeps("bar")),
        ("--keep clock", keeps("clock")),
        ("--desk-shell", u.desk_shell),
        ("--omarchy", !u.omarchy.is_empty()),
        ("--dnd", u.dnd),
        ("--no-dock", u.nodock),
    ] {
        if given {
            return Err(ctx.usage_die(cat!(
                "up: ",
                opt,
                " needs Omarchy, and ",
                upspec::plain_why(u.desktop, u.chosen)
            )));
        }
    }
    Ok(())
}

/// What a desk box (#321) cannot have: a jailed caller's (S9) yet, --desk-shell (part of it), --clean,
/// --net host (#313).
/// The refusal, and whether it is a usage one (2), or None.
fn desk_refusal(u: &Up, jailed: bool) -> Option<(&'static str, bool)> {
    if jailed {
        return Some((
            "up: --desktop desk is not for an agent inside ai-jail: the box's HOME is at your HOME's path, and the jail's hidden paths are not hidden there yet",
            false,
        ));
    }
    if u.desk_shell {
        return Some((
            "up: --desk-shell is part of --desktop desk: a desk box brings your desk, its shell with it (on Omarchy's base, your plugins and shell.json)",
            true,
        ));
    }
    if u.clean {
        return Some((
            "up: --clean is not for a desk box: its HOME is at your HOME's path, which carries your login name",
            true,
        ));
    }
    // --net host (#313) shares your network namespace, and with it your session's abstract sockets;
    // a desk box runs your own config and shell at your HOME's path, whose programs would name the
    // same ones (finding 706). Not both until that is looked at.
    if u.net == b"host" {
        return Some((
            "up: --net host is not for a desk box: it runs your own config and shell at your HOME's path, and on your network namespace they would reach your session's abstract sockets (--net connected or isolated)",
            true,
        ));
    }
    None
}

/// The user's Hyprland config, as their Hyprland reads it ($XDG_CONFIG_HOME, when absolute, else
/// ~/.config; hypr/hyprland.lua): its path, and its text (None when it cannot be read).
fn user_hypr_lua() -> (Vec<u8>, Option<Vec<u8>>) {
    let x = shell::env_or_empty("XDG_CONFIG_HOME");
    let dir = if x.starts_with(b"/") {
        x
    } else {
        cat!(shell::env_or_empty("HOME"), "/.config")
    };
    let f = cat!(dir, "/hypr/hyprland.lua");
    let text = std::fs::read(shell::path(&f)).ok();
    (f, text)
}

fn desk_refusals(ctx: &Ctx, u: &Up, jailed: bool) -> Res<()> {
    match desk_refusal(u, jailed) {
        Some((why, true)) => Err(ctx.usage_die(why)),
        Some((why, false)) => Err(ctx.die(why)),
        None => Ok(()),
    }
}

/// What `up --from SAVE` says when the save's box had its HOME at another path than this box's
/// (#321): FD, the save's save.json (no `home`: /home/sbx, a save from before it); HOME, this box's.
fn from_home_note(save: &[u8], fd: &[u8], home: &[u8]) -> Option<Vec<u8>> {
    let (h, _) = json::field(&shell::path(fd), "home");
    let theirs = if crate::boxes::clean_abs(&h) {
        h
    } else {
        crate::boxes::SBX_HOME.as_bytes().to_vec()
    };
    (theirs != home).then(|| {
        cat!(
            "note: save '",
            save,
            "' was made in a box whose HOME was ",
            theirs,
            ", this one's is ",
            home,
            ": what in it names the old path may not be found"
        )
    })
}

/// --desktop plain and --shell CMD (#247): what needs Omarchy refused on a plain box; its shell is
/// CMD's, or none. --shell only there (an Omarchy box runs Omarchy's shell), and not with --no-shell.
/// --quickshell is the build CMD finds as `qs` and `quickshell` on the session's PATH, so it needs
/// a --shell on a plain box.
fn plain_shell(ctx: &Ctx, u: &mut Up) -> Res<()> {
    if !u.shell_cmd.is_empty() {
        if !u.plain_like() {
            return Err(ctx.usage_die(
                "up: --shell needs --desktop plain: an Omarchy box runs Omarchy's shell",
            ));
        }
        if !u.shell {
            return Err(ctx.usage_die("up: --shell runs a shell, and --no-shell starts none"));
        }
    }
    if !u.plain_like() {
        return Ok(());
    }
    plain_refusals(ctx, u)?;
    // A desk box (#321 step 4, finding 703) has the shell its user's config starts, in the slot
    // (share/desk-shell.lua), unless --no-shell; --shell CMD runs another in its place, and
    // --quickshell is the build either finds as `qs`.
    if u.desktop == Desktop::Desk {
        return Ok(());
    }
    if u.shell_cmd.is_empty() {
        if !u.quickshell.is_empty() {
            return Err(ctx.usage_die(
                "up: --quickshell runs the box's shell, and --desktop plain has none without --shell CMD",
            ));
        }
        u.shell = false;
    }
    Ok(())
}

/// Everything cmd_up checks before it makes anything: false when the box is up already (said).
/// The check_* before the lock refuse and probe and leave nothing behind (but --new's name lock);
/// the box's own lock is taken here, and what is decided under it (the jail's box, a down that
/// came, the box up already) stays here, before check_needs and the mounts.
fn checks(ctx: &mut Ctx, u: &mut Up) -> Res<bool> {
    let jailed = in_jail();
    check_desktop(ctx, u, jailed)?;
    check_mounts(ctx, u, jailed)?;
    check_name(ctx, u)?;
    check_jail(ctx, u, jailed)?;
    check_shell(ctx, u)?;
    check_binds(ctx, u)?;
    check_settings(ctx, u)?;
    check_net(ctx, u)?;
    check_save(ctx, u)?;
    if !check_host(ctx, u, jailed)? {
        return Ok(false);
    }
    check_render(ctx, u)?;
    // One `up` or `down` per name at a time.
    let _ = std::fs::create_dir_all(shell::path(&ctx.boxes));
    u.lock = boxes::lock_file(
        &ctx.in_boxes(cat!(".lock-", ctx.name)),
        Duration::from_secs(60),
    );
    if u.lock.is_none() {
        return Err(ctx.die(cat!(
            "box '",
            ctx.name,
            "' is busy (another up or down); try again"
        )));
    }
    // A jailed caller's box is checked again under the lock: select_box passed a name whose up (the
    // user's, or another jail's) had not written its box.json yet; that up has finished since, and
    // its box is not this caller's to be told about.
    if crate::jail::in_jail()
        && ctx.at("box.json").is_file()
        && BoxMeta::load(&ctx.d).jail != crate::jail::jail_id()
    {
        return Err(ctx.die(cat!(
            "box '",
            ctx.name,
            "' is not this jail's: an agent inside ai-jail drives only the boxes it started"
        )));
    }
    // A down started since this up was, before it held the lock, found no box and left its start
    // (finding 147): the box it asked to have gone is this one. A jailed down's (its jail on a
    // second line) only for an up of that jail: a jail does not cancel the user's up.
    let mpath = ctx.in_boxes(cat!(".down-", ctx.name));
    let dmark = std::fs::read(&mpath).unwrap_or_default();
    let (dline, djail) = down_marker(&dmark);
    let mine = djail.is_none_or(|j| crate::jail::in_jail() && j == crate::jail::jail_id());
    // (a broker's caller's pid is one of this process's pid namespace: SO_PEERCRED's, as the kernel
    // hands it to the listener; it was made before this process, so its made_us holds for it too)
    let me = UpSelf {
        pid: num(&up_origin().0).unwrap_or_else(|| i64::from(std::process::id())),
        pidns: procfs::pidns(b"self"),
        call_us: num(&crate::call_us()),
        pid_max: procfs::pid_max(),
        made_us: crate::made_us(),
        timens: procfs::timens(),
    };
    if let (true, Some(d), Some(t0)) = (mine, DownLine::read(&dline), num(&u.t0))
        && down_came(&d, t0, &me)
    {
        return Err(ctx.die(cat!(
            "up: cancelled: omabox down ",
            ctx.name,
            " came while it was starting"
        )));
    }
    // No down can come first here (this holds the lock): only a box that just died starts again.
    if box_alive(ctx)? && boxes::take_over(ctx, true)? {
        up_already(ctx, u)?;
        return Ok(false);
    }
    check_needs(ctx, u)?;
    mounts(ctx, u)?;
    Ok(true)
}

/// The desktop and its base (#247, #321), --stock and --clean, and their refusals.
fn check_desktop(ctx: &Ctx, u: &mut Up, jailed: bool) -> Res<()> {
    // --desktop plain (#247): Omarchy's tree is hidden in the box, so what needs it is refused, and
    // the box has no shell unless --shell names one. An Omarchy box runs Omarchy's own.
    // Without --desktop: the config's (omabox config desktop), else Omarchy's where it is installed
    // and plain where it is not, by the test doctor and setup use (install::omarchy_at), so the three
    // agree. An Omarchy box on a machine without Omarchy is refused: its config would load nothing.
    let conf = upspec::conf_desktop(&crate::conf::get(b"desktop"));
    let here = install::omarchy_at(b"/");
    (u.desktop, u.chosen) =
        upspec::resolve_desktop(u.desktop_given, !u.omarchy.is_empty(), conf, here);
    // --desktop desk (#321): a plain box whose HOME, still a fake one of its own, sits at the user's
    // HOME path. Not for a jailed caller yet (S9: the jail's hidden paths are not hidden in it), nor
    // with --desk-shell (the desk's shell comes later) or --clean (a HOME path carries the login).
    // Its base (finding 708), fixed here and kept in box.json: Omarchy's where your desk is
    // Omarchy's (the machine has it and your Hyprland config loads it), else plain. On Omarchy's
    // base (finding 702) the box is an Omarchy box running your config (share/desk.lua), its shell
    // Omarchy's with your desk's plugins and shell.json: --desk-shell's copy (#206), implied when
    // your Omarchy config folder is there.
    if u.desktop == Desktop::Desk {
        desk_refusals(ctx, u, jailed)?;
        u.home = upspec::desk_home(&shell::env_or_empty("HOME"))
            .map_err(|why| ctx.die(cat!("up: --desktop desk: ", why)))?;
        let (_, text) = user_hypr_lua();
        u.desk_base = upspec::desk_base(here, text.as_deref());
        if u.desk_base == upspec::DeskBase::Omarchy {
            let d = shell::env("OMABOX_DESK_CONFIG")
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| cat!(shell::env_or_empty("HOME"), "/.config/omarchy"));
            u.desk_shell = shell::path(&d).is_dir();
        }
    } else if u.desk_shell {
        say("note: --desk-shell is now part of --desktop desk (your Omarchy, mods and all)");
    }
    if u.desktop == Desktop::Omarchy && !here && u.omarchy.is_empty() {
        return Err(ctx.die(cat!(
            "up: an Omarchy box needs Omarchy, and this machine has none (no /usr/share/omarchy/default/hypr/bootstrap.lua",
            if u.chosen == upspec::Chosen::Config {
                "; omabox config desktop says omarchy"
            } else {
                ""
            },
            "): --desktop plain, or --omarchy DIR for a checkout of it"
        )));
    }
    // #312: Omarchy before 4.5 (the host's, or --omarchy's tree) runs no Omarchy box since the first
    // release after 2026-12-04. A desk box on Omarchy's base runs the host's too.
    if !u.plain_like()
        && let Some(what) = install::omarchy_before_45(&u.omarchy)
    {
        return Err(ctx.die(cat!(
            "up: ",
            crate::exit::omarchy_too_old(&what, u.omarchy.is_empty())
        )));
    }
    // A desk box's own refusals (#321 step 5), once its HOME and base are known.
    if u.desktop == Desktop::Desk {
        crate::deskguard::checks(ctx, u, jailed)?;
    }
    plain_shell(ctx, u)?;
    // --stock (#265, finding 613): Omarchy as a new user sees it. Omarchy's own bar on CLEAN_THEME
    // with its own wallpaper, English in UTC (finding 363), none of the desk's look (seed_home); the
    // clock, pointer, network and animations as in any box. --clean (#252, finding 357) is --stock
    // plus the freezes, a desktop where only what is tested moves: a sentinel wallpaper, the clock
    // frozen, no pointer, no network, animations off; --keep takes any of them back (and the bar, the
    // locale, the fonts), --theme and --net choose their own.
    // A plain box's --clean (#247) is the generic part: no stock bar or theme (Omarchy's), its own
    // sentinel (plain.lua's background colour), the locale, pointer, network, animations, fonts and
    // identity as on any clean box.
    if u.clean && !u.plain_like() {
        u.stock = true;
    }
    if u.clean && u.plain_like() && !u.clean_has("locale") {
        u.clean_lang = upspec::clean_locale().as_bytes().to_vec();
        u.clean_zone = upspec::CLEAN_TZ.as_bytes().to_vec();
    }
    if u.stock {
        if u.desk_shell {
            return Err(ctx.die(if u.clean {
                "up: --clean or --desk-shell, not both (--clean starts from Omarchy's bar; --keep bar keeps yours)"
            } else {
                "up: --stock or --desk-shell, not both (--stock is a new user's desktop, --desk-shell yours)"
            }));
        }
        if !u.clean_has("bar") {
            u.stock_bar = true;
        }
        if u.theme.is_empty() {
            u.theme = upspec::CLEAN_THEME.as_bytes().to_vec();
        }
        if !u.clean_has("locale") {
            u.clean_lang = upspec::clean_locale().as_bytes().to_vec();
            u.clean_zone = upspec::CLEAN_TZ.as_bytes().to_vec();
        }
    }
    if u.clean {
        if !u.clean_has("pointer") {
            u.nopointer = true;
        }
        if !u.net_set {
            u.net = b"isolated".to_vec();
        }
    } else if u.stock && u.clean_keep == b"identity" {
        // (#570: a stock box is a showcase's, so it has no name of yours either; --keep identity,
        // the one --keep it takes, gives yours back)
    } else if !u.clean_keep.is_empty() {
        return Err(ctx.die(
            "up: --keep goes with --clean (what of the clean desktop to keep as it is), and --keep identity with --stock too",
        ));
    }
    Ok(())
}

/// --plugin and --desk-shell's plugins, a jailed caller's --hyprland, --quickshell and --omarchy,
/// and --theme.
fn check_mounts(ctx: &Ctx, u: &mut Up, jailed: bool) -> Res<()> {
    // A plugin that cannot be mounted (not there, or a manifest id that is not a name: finding 175)
    // is refused before any lock or box dir is made. A jailed caller's (finding 99): a folder of the
    // jail's, whole, or one inside a folder the box has (finding 241), its manifest.json followed
    // only inside the jail's folders (#198); refused as written, however it fails.
    for (i, p) in u.plugin_args.clone().iter().enumerate() {
        if jailed {
            let ok = jail_path(&cat!(p, "/manifest.json"))
                .is_some_and(|m| shell::path(&m).is_file())
                && (jail_root(p).is_some() || upspec::own_path_visible(p, &u.robinds, &u.overlays));
            let r = if ok {
                crate::plugins::resolve_plugin(ctx, p, &jailpath::jail_read, true).ok()
            } else {
                None
            };
            match r {
                Some(pl) => u.plugins.push(pl),
                None => {
                    let given = u.plugin_given.get(i).cloned().unwrap_or_default();
                    return Err(jail_refuse(ctx, "--plugin", &given, W_PLUGIN));
                }
            }
        } else {
            u.plugins.push(crate::plugins::resolve_plugin(
                ctx,
                p,
                &jailpath::jail_read,
                false,
            )?);
        }
    }
    // --desk-shell (#206): every plugin of the desk's too, after the --plugin ones (which win for an
    // id both have); its shell.json and other files go in with seed_home.
    if u.desk_shell {
        if u.stock_bar {
            return Err(ctx.die("up: --desk-shell or --stock-bar, not both"));
        }
        // (the desk's config: not the command line's)
        u.desk = crate::plugins::desk_config(ctx)?;
        u.desk_shown = if shell::env("OMABOX_DESK_CONFIG").is_none_or(|v| v.is_empty()) {
            b"~/.config/omarchy".to_vec()
        } else {
            u.desk.clone()
        };
        for p in crate::plugins::desk_plugins(&u.desk, &u.plugins) {
            u.desk_ids.extend_from_slice(&cat!(p.id, " "));
            u.plugins.push(p);
        }
    }
    // A jailed caller's --hyprland and --omarchy, checked before anything reads in them: mounted as
    // --ro-bind's are, one of the jail's folders whole; a build inside the jail's project needs no
    // mount of its own (the project is in the box, and the path resolves there).
    if jailed {
        let in_top = |p: &[u8]| {
            repo_top().is_some_and(|top| {
                jail_root(&top).is_some()
                    && jailpath::jail_sees(p).is_some()
                    && crate::paths::below(p, &top)
            })
        };
        if !u.hyprland.is_empty() && jail_root(&u.hypr.root).is_none() {
            if !in_top(&u.hyprland) {
                return Err(jail_refuse(ctx, "--hyprland", &u.hypr_given, W_HYPR));
            }
            u.hypr_bind = false;
        }
        if !u.quickshell.is_empty() && jail_root(&dir_of(&u.quickshell)).is_none() {
            if !in_top(&u.quickshell) {
                return Err(jail_refuse(ctx, "--quickshell", &u.qs_given, W_QS));
            }
            u.qs_bind = false;
        }
        if !u.omarchy.is_empty() && jail_root(&u.omarchy).is_none() {
            if !in_top(&u.omarchy) {
                return Err(jail_refuse(ctx, "--omarchy", &u.omarchy_given, W_OMARCHY));
            }
            u.omarchy_bind = false;
        }
    }
    // --theme NAME (finding 245): a theme there is, named as omarchy-theme-set names it.
    if !u.theme.is_empty() {
        u.theme = crate::plugins::theme_named(ctx, &u.theme, &u.tree(), &u.theme_dirs, &jail_path)?;
    }
    Ok(())
}

/// The box's name (--new's pick, the session's box) and the agent it goes with.
fn check_name(ctx: &mut Ctx, u: &mut Up) -> Res<()> {
    if u.new {
        // A name no box has (finding 73): box-1, box-2, ... The choice holds a lock until the box's
        // dir exists, so two at once never pick the same one. Printed on stdout.
        if !u.name.is_empty() {
            return Err(ctx.die(cat!(
                "up: --new picks the name itself, got ",
                u.name,
                " too"
            )));
        }
        let _ = std::fs::create_dir_all(shell::path(&ctx.boxes));
        u.newlock = boxes::lock_file(&ctx.in_boxes(".lock-new"), Duration::from_secs(60));
        if u.newlock.is_none() {
            ctx.parsed();
            return Err(ctx.die("another up --new is still choosing a name; try again"));
        }
        let mut n = 1u64;
        while std::fs::symlink_metadata(ctx.in_boxes(cat!("box-", n.to_string()))).is_ok() {
            n += 1;
        }
        u.name = cat!("box-", n.to_string());
    }
    crate::select::select_box(ctx, &u.name)?;
    if u.name.is_empty() {
        upspec::up_session_note(ctx);
    }
    // The box an agent session gets by default goes when the agent does (finding 93), or when idle.
    // Not an interactive box, a throwaway, or any box while OMABOX is set.
    if !u.interactive && u.owner.is_empty() && crate::select::session_box(ctx) {
        u.agent = crate::select::agent_proc()
            .map(|(p, s)| cat!(p, " ", s))
            .unwrap_or_default();
    }
    Ok(())
}

/// What a box is not for an agent inside ai-jail, and its jail's network.
fn check_jail(ctx: &Ctx, u: &mut Up, jailed: bool) -> Res<()> {
    // A jailed agent's box goes with its jail, and sees no more than the jail does (finding 99).
    if jailed {
        if u.interactive {
            return Err(ctx.die(
                "up: a window on the user's desktop is not for an agent inside ai-jail (headless boxes only)",
            ));
        }
        if u.owner.is_empty() {
            u.agent = crate::jail::jail_id();
        }
        // Saves are the user's (finding 100).
        if !u.from.is_empty() {
            return Err(ctx.die(
                "up: saves are the user's (keyring secrets, apps signed in), not for an agent inside ai-jail",
            ));
        }
        // The host's network namespace (#313, finding 706): its abstract sockets and every port, which
        // no jail's policy names; refused even to a jail with a network.
        if u.net == b"host" {
            return Err(ctx.die(
                "up: --net host shares your network namespace, not for an agent inside ai-jail (--net connected or isolated)",
            ));
        }
        if crate::jail::get_raw("net") != b"true" {
            if u.net_set && u.net != b"isolated" {
                return Err(ctx.die(
                    "up: this jail has no network, so its boxes have none either (--net isolated, the default here)",
                ));
            }
            if !u.allow.is_empty() {
                return Err(ctx.die(
                    "up: this jail has no network, so its boxes reach no host port (no --allow)",
                ));
            }
            u.net = b"isolated".to_vec();
        }
    }
    Ok(())
}

/// Seeds onto the box, and what is asked of the box's shell (--dnd, --no-dock).
fn check_shell(ctx: &Ctx, u: &Up) -> Res<()> {
    seeds_onto(ctx, u)?;
    // --dnd, --no-dock (#309): asked of the box's shell once it is up, so refused before it starts
    // when there is none to ask, or its Omarchy has none of it.
    for (on, opt) in [(u.dnd, "--dnd"), (u.nodock, "--no-dock")] {
        if on && !u.shell {
            return Err(ctx.usage_die(cat!(
                "up: ",
                opt,
                " asks the box's shell, and --no-shell starts none"
            )));
        }
    }
    if u.dnd && !crate::omshell::tree_has_dnd(&u.tree()) {
        return Err(ctx.die(cat!(
            "up: --dnd: the Omarchy at ",
            u.tree(),
            " has no Do Not Disturb to set (its notifications answer no setDnd)"
        )));
    }
    if u.nodock && !crate::omshell::tree_has_dock(&u.tree()) {
        return Err(ctx.die(cat!(
            "up: --no-dock: the Omarchy at ",
            u.tree(),
            " has no dock (Omarchy 4.5 brought it)"
        )));
    }
    Ok(())
}

/// --hyprland's, --quickshell's and --omarchy's folders, read-only at their own paths.
fn check_binds(ctx: &Ctx, u: &mut Up) -> Res<()> {
    // --hyprland (finding 116): the build's folder, read-only at its own path, refused as --ro-bind's
    // are. Not one under /usr: the box has it.
    // A --hyprland folder (#424) is mounted whole: its libraries and hyprctl with the binary.
    let hypr_dir = if u.hypr.root.is_empty() {
        dir_of(&u.hyprland)
    } else {
        u.hypr.root.clone()
    };
    for (bin, d, bind, opt) in [
        (u.hyprland.clone(), hypr_dir, u.hypr_bind, "--hyprland"),
        (
            u.quickshell.clone(),
            dir_of(&u.quickshell),
            u.qs_bind,
            "--quickshell",
        ),
    ] {
        if opt == "--quickshell" && !u.quickshell.is_empty() && !u.shell {
            return Err(
                ctx.usage_die("up: --quickshell runs the box's shell, and --no-shell starts none")
            );
        }
        if bin.is_empty() || !bind || d.starts_with(b"/usr/") {
            continue;
        }
        let what = if d == dir_of(&bin) {
            "the binary's folder"
        } else {
            "the folder given"
        };
        if let Some(why) = refuse_src(&d) {
            return Err(ctx.die(cat!(
                "up: ",
                opt,
                ": refusing to mount ",
                d,
                " (",
                what,
                ") into a box: ",
                why,
                "; put the build in a folder of its own"
            )));
        }
        if let Some(why) = refuse_dest(&d, u.box_home()) {
            return Err(ctx.die(cat!(
                "up: ",
                opt,
                ": refusing to mount ",
                d,
                " (",
                what,
                ") at its own path in a box: ",
                why
            )));
        }
        u.robinds.push((d.clone(), d));
    }
    // --omarchy (finding 135): the tree, read-only at its own path.
    if !u.omarchy.is_empty() && u.omarchy_bind {
        u.robinds.push((u.omarchy.clone(), u.omarchy.clone()));
    }
    Ok(())
}

/// Size and scale, idle, the host's config, the ready timeout, and the interactive settings.
fn check_settings(ctx: &Ctx, u: &mut Up) -> Res<()> {
    // (bash's `read -r size scale < <(split_scale ...)` said the refusal and went on with no size,
    // which parse_mode refused again: one refusal here, finding 456)
    (u.size, u.scale) = crate::mon::split_scale(ctx, "--size", &u.size)?;
    if u.interactive && u.scale != b"1" {
        return Err(ctx.die(
            "up: an interactive box's screen is its window, at your desktop's scale: --size takes no scale there",
        ));
    }
    u.size = crate::mon::parse_mode(ctx, &u.size)?;
    u.idle_s = match upspec::idle_duration(&u.idle, u.idle_how) {
        Ok(s) => s,
        Err(2) => return Err(Exit(ctx.die_rc.unwrap_or(2))),
        Err(_) => {
            return Err(ctx.die(cat!(
                "up: ",
                u.idle_how.trim_end(),
                " takes a duration like 30m, 2h or 90s, or 0 (never), got ",
                u.idle
            )));
        }
    };
    if u.interactive {
        u.idle_s = 0;
    }
    // A host whose Hyprland reads a .conf config (#422): refused before anything is made, as the
    // passthrough's eval would be after the box's dir was (a dead box left).
    if u.interactive && crate::host::host_config(ctx).is_some_and(|p| p != b"lua") {
        return Err(ctx.die(cat!("up: ", crate::host::CONF_HOST, crate::host::NEEDS_LUA)));
    }
    // (a bad $OMABOX_READY_TIMEOUT is said now, before any box starts)
    crate::ready::ready_timeout(ctx)?;
    if !u.interactive && !(u.ws.is_empty() && u.confirm.is_empty()) {
        return Err(ctx.die(
            "up: --workspace and --confirm-close are for --interactive (peek takes --workspace)",
        ));
    }
    // Settings (finding 70): the flags, else ~/.config/omabox/config.
    u.confirm_from = "flag";
    if u.ws.is_empty() {
        u.ws = crate::conf::workspace();
    }
    if u.interactive {
        crate::cmd::peek::ws_note(&u.ws);
    }
    if u.confirm.is_empty() {
        u.confirm = confirm_conf();
        u.confirm_from = "config";
    }
    Ok(())
}

/// --net, --allow, --addr and the protected ports.
fn check_net(ctx: &Ctx, u: &mut Up) -> Res<()> {
    // host (#313, finding 706): the host's network namespace, asked for by name only (no config key
    // picks it). It was connected's old name until 1.4.0 (finding 89).
    match u.net.as_slice() {
        b"connected" | b"isolated" | b"host" => {}
        _ => {
            return Err(ctx.die("up: --net is connected (the default), isolated or host"));
        }
    }
    if u.net == b"host" {
        // An X server's abstract socket is the network namespace's: the box's Xwayland would be the
        // host's :N, and host X11 apps would open in the box (finding 89).
        if u.xwayland {
            return Err(ctx.die(
                "up: --net host takes no --xwayland: its X server would listen on your network namespace's abstract X11 socket, and your X11 apps would open in the box (finding 89)",
            ));
        }
        if !u.allow.is_empty() {
            return Err(ctx.die(
                "up: --net host takes no --allow: the box has every port of the host's (--allow is --net isolated's)",
            ));
        }
    }
    if !u.allow.is_empty() && u.net != b"isolated" {
        return Err(ctx.die("up: --allow needs --net isolated"));
    }
    // --addr (#229): only on an isolated box's loopback, which no other network shares.
    if !u.net_addrs.is_empty() && u.net != b"isolated" {
        return Err(ctx.die("up: --addr needs --net isolated"));
    }
    u.net_addrs.sort();
    u.net_addrs.dedup();
    if u.net == b"connected" && std::path::Path::new("/opt/omabox/share/session.sh").is_file() {
        u.net = b"none".to_vec();
    }
    if !u.allow.is_empty() && !shell::re_match("^[0-9]+(,[0-9]+)*$", &u.allow) {
        return Err(ctx.die("up: --allow takes ports: 8081,8082"));
    }
    u.allow_ports = Ports::parse(&u.allow).map_err(|()| {
        ctx.die(cat!(
            "up: --allow takes ports from 1 to 65535, got ",
            u.allow
        ))
    })?;
    u.allow = u.allow_ports.csv();
    // Protected ports (#355, S10): never an isolated box's --allow either.
    u.protect = crate::net::conf_protect(ctx)?;
    let protect = u.protect.clone();
    // ...nor does a host box start while one is protected (#313): no rule keeps it off a port.
    if u.net == b"host" && !protect.is_empty() {
        return Err(ctx.die(cat!(
            "up: --net host: protect-ports in ~/.config/omabox/config protects ",
            protect.csv(),
            ", and a box on your network reaches every port (--net connected keeps them off)"
        )));
    }
    // The name meant connected until 1.4.0 (finding 89): a script still passing it for that gets the
    // host's network now, so it is told on every up that gets past --net host's own refusals (stderr;
    // --json's stdout untouched).
    if u.net == b"host" {
        say(HOST_NOTE);
    }
    if let Some(p) = u
        .allow_ports
        .ports()
        .iter()
        .find(|p| protect.ports().contains(p))
    {
        return Err(ctx.die(cat!(
            "up: --allow ",
            p.to_string(),
            ": a protected port (protect-ports in ~/.config/omabox/config), which no box reaches"
        )));
    }
    Ok(())
}

/// --from: the save's dir, and what it was made on.
fn check_save(ctx: &Ctx, u: &mut Up) -> Res<()> {
    // The save's dir, resolved once (finding 163).
    if !u.from.is_empty() {
        u.from_dir = upspec::save_dir(ctx, &u.from)?;
        let fd = cat!(u.from_dir, "/save.json");
        for (key, what, theirs) in [
            ("hyprland", "was made in a box on ", "this one runs "),
            (
                "quickshell",
                "was made in a box whose shell ran ",
                "this one's runs ",
            ),
        ] {
            let saved_on = json::field(&shell::path(&fd), key).0;
            let (ours, none) = if key == "hyprland" {
                (&u.hyprland, "the installed Hyprland")
            } else {
                (&u.quickshell, "the installed Quickshell")
            };
            if saved_on != *ours {
                let s = |v: &[u8]| {
                    if v.is_empty() {
                        none.as_bytes().to_vec()
                    } else {
                        v.to_vec()
                    }
                };
                say(cat!(
                    "note: save '",
                    u.from,
                    "' ",
                    what,
                    s(&saved_on),
                    ", ",
                    theirs,
                    s(ours)
                ));
            }
        }
        // Its HOME's path in the box (#321): a save from before it was /home/sbx's. Said, not
        // refused: what in it names the old path (a desk's settings) may not be found.
        if let Some(note) = from_home_note(&u.from, &fd, u.box_home()) {
            say(note);
        }
    }
    Ok(())
}

/// The host's side of a box's start: no_new_privs, pasta, ip, nft, namespaces, tun. False when
/// the box is up already (said): found without the lock, as a no_new_privs caller cannot start one.
fn check_host(ctx: &mut Ctx, u: &mut Up, jailed: bool) -> Res<bool> {
    // Nor does a box behind pasta start from a process with no_new_privs: bwrap cannot write its uid
    // map there (finding 89). A connected box falls back to none; an isolated one is refused. A box
    // that is up already is still found up (without the lock below). A host box has no pasta (#313).
    if !matches!(u.net.as_slice(), b"none" | b"host") && !u.interactive && no_new_privs() {
        if box_alive(ctx)? {
            up_already(ctx, u)?;
            return Ok(false);
        }
        if u.net != b"connected" {
            return Err(ctx.die(
                "an isolated box cannot start from a no_new_privs process like this one (an agent's sandbox, a systemd unit with NoNewPrivileges=, a box's own session): its bwrap cannot write the uid map behind pasta",
            ));
        }
        u.net = b"none".to_vec();
        say(cat!(
            "box '",
            ctx.name,
            "' has no network: pasta's cannot start from a no_new_privs process like this one (an agent's sandbox, a systemd unit with NoNewPrivileges=); it has only a loopback of its own"
        ));
    }
    // Every top-level box's network is pasta's (finding 89). Before check_install.
    if !crate::exec::executable_on_path(b"pasta") {
        return Err(ctx.die("a box's network needs pasta: sudo pacman -S passt"));
    }
    if !u.net_addrs.is_empty() && !crate::exec::executable_on_path(b"ip") {
        return Err(ctx.die("up: --addr needs ip: sudo pacman -S iproute2"));
    }
    // A protected port's rule is nft's (#355), which the box's start runs from the system's folders,
    // never the caller's PATH (#364, #439): one only on the caller's would leave it "bwrap did not
    // start" after 10 s.
    if u.net == b"connected"
        && !u.protect.is_empty()
        && let Err(why) = crate::exec::nft()
    {
        return Err(ctx.die(cat!(
            "up: protect-ports (~/.config/omabox/config) needs nft in ",
            crate::exec::nft_dirs_said(),
            " (where a box's start looks for it, never your PATH) to keep a box off them: ",
            crate::exec::nft_fix(&why)
        )));
    }
    // A sandbox that refuses new namespaces (ai-jail's seccomp filter) cannot start a box.
    if !jailed && !unshare_ok() {
        return Err(ctx.die(
            "cannot start a box here: this sandbox refuses new namespaces. Inside ai-jail, omabox goes through the broker: run 'omabox broker on' outside the jail and add the ro_maps it prints to ai-jail's config",
        ));
    }
    if u.net == b"connected" && !is_char("/dev/net/tun") {
        return Err(ctx.die(
            "a box's network needs /dev/net/tun (the tun kernel module); --net isolated does without, and has no internet",
        ));
    }
    Ok(true)
}

/// The render node and its VRAM, the install (aquamarine), --quickshell's build, the user's
/// Omarchy theme, and what needs aquamarine's fix (--monitor, --confirm-close).
fn check_render(ctx: &Ctx, u: &mut Up) -> Res<()> {
    // The render node, resolved once, before anything is made (finding 163).
    if u.gpu && u.interactive {
        return Err(ctx.usage_die(
            "up: --gpu is a headless box's: an interactive one renders on the GPU your desktop's compositor uses",
        ));
    }
    let render = render::render_node(ctx)?;
    // A node that renders in software only, which nobody asked for (#396, finding 637): said now,
    // not after a box died starting on it.
    if render::software_refused(&render) {
        let node = render.as_bytes();
        let name = node.rsplit(|&c| c == b'/').next().unwrap_or_default();
        return Err(ctx.die(cat!(
            "a box needs GPU rendering: ",
            name,
            " (",
            crate::gpu::render_driver(node),
            ") renders in software only (no 3D acceleration), and no other render node here does; ",
            crate::ready::VIRGL_HINT,
            " (OMABOX_RENDER_NODE=",
            node,
            " to try it anyway)"
        )));
    }
    // Its VRAM (#470): read now, said once the box is up; a warning only, never another GPU.
    if !u.interactive {
        u.vram = Some(render::VramWatch::start(&render));
    }
    u.aq = install::check_install(
        ctx,
        &render,
        (!u.hyprland.is_empty()).then_some(u.hyprland.as_slice()),
        &u.hypr.lib,
    )?;
    if !u.quickshell.is_empty() {
        install::qs_check(ctx, &u.quickshell)?;
    }
    // A box starts from the user's Omarchy look, which Omarchy makes at their first login (finding
    // 130). Said before anything is made. With --theme the box starts on that one instead.
    let home = shell::env_or_empty("HOME");
    if !u.plain_like()
        && u.theme.is_empty()
        && !shell::path(&cat!(home, "/.local/state/omarchy/current/theme")).is_dir()
    {
        return Err(ctx.die(cat!(
            "Omarchy has not set a theme for you yet (",
            home,
            "/.local/state/omarchy/current/theme), and a box starts from your Omarchy look: log into Omarchy once, or set one: ",
            crate::guard::theme_set_here(),
            " (or up --theme NAME)"
        )));
    }
    // More monitors (#122): an interactive box's are windows (#123), which need aquamarine's fix and
    // omabox's build (each window a class of its own, kept off your workspace: finding 429).
    if !u.monitors.is_empty() && u.interactive {
        if !u.aq.fixed {
            return Err(ctx.die(cat!(
                "up: --monitor on an interactive box opens a window per monitor, which needs ",
                u.aq.lacks(),
                ": ",
                u.aq.howto()
            )));
        }
        if !crate::exit::contains(&u.aq.ver, b"+appid") {
            return Err(ctx.die(cat!(
                "up: --monitor on an interactive box needs omabox's aquamarine build, which gives each monitor's window a class of its own to keep it off your workspace (boxes use ",
                u.aq.desc(),
                "): omabox setup --aquamarine"
            )));
        }
    }
    // What needs aquamarine's fix (finding 125): a headless box on an NVIDIA render node and
    // confirm-close asked for on `up` (from the settings it is turned off for the box, below).
    if !u.aq.fixed {
        if !u.interactive {
            install::nvidia_needs_fix_in(ctx, &u.aq, &render, b"/")?;
        }
        if u.confirm_from != "config" && u.confirm == b"on" {
            return Err(ctx.die(cat!(
                "--confirm-close (the window it opens again) needs ",
                u.aq.lacks(),
                ": ",
                u.aq.howto()
            )));
        }
    }
    u.render = Some(render);
    Ok(())
}

/// Under the lock: what --systemd, --audio and --polkit need, and the plugins' folders.
fn check_needs(ctx: &Ctx, u: &Up) -> Res<()> {
    if u.systemd && !user_manager_ok() {
        return Err(ctx.die(
            "--systemd needs your systemd user manager (systemctl --user) to delegate the box a cgroup",
        ));
    }
    if u.audio
        && let Err(missing) = install::audio_packages()
    {
        return Err(ctx.die(cat!(
            "up --audio needs ",
            missing,
            " (sudo pacman -S pipewire wireplumber pipewire-pulse libpulse)"
        )));
    }
    if u.polkit
        && let Err(missing) = install::polkit_ready()
    {
        return Err(ctx.die(cat!("up --polkit needs ", missing)));
    }
    for p in &u.plugins {
        if let Some(why) = refuse_src(&p.dir) {
            return Err(ctx.die(cat!(
                ctx.label(),
                "refusing to mount plugin ",
                p.dir,
                " into a box: ",
                why
            )));
        }
    }
    Ok(())
}

/// A down marker's first line (down.rs's down_mark): its start in clock ticks, then, from a Rust
/// down (finding 513), the pid its pid namespace made last as it wrote the marker, that namespace
/// and its CALL_US, and (#404) CLOCK_BOOTTIME in µs as it wrote the marker and the time namespace
/// that was read in. A marker of its start alone (bash's down, before 1.0) reads with the rest None.
#[derive(Debug, Default, PartialEq)]
struct DownLine {
    dt: i64,
    last_pid: Option<i64>,
    pidns: Option<Vec<u8>>,
    call_us: Option<i64>,
    boot_us: Option<i64>,
    timens: Option<Vec<u8>>,
}

impl DownLine {
    /// None when its start is not a number (`[[ $dt =~ ^[0-9]+$ ]]`).
    fn read(line: &[u8]) -> Option<DownLine> {
        let w = shell::words(line);
        let dt = num(w.first()?)?;
        let field = |i: usize| w.get(i).filter(|v| v.as_slice() != b"-");
        Some(DownLine {
            dt,
            last_pid: field(1).and_then(|v| num(v)),
            pidns: field(2).cloned(),
            call_us: field(3).and_then(|v| num(v)),
            boot_us: field(4).and_then(|v| num(v)),
            timens: field(5).cloned(),
        })
    }
}

/// This up, as down_came compares it with a down: its pid, pid namespace and CALL_US, where its
/// namespace's pids wrap, and when it was made at the latest (CLOCK_BOOTTIME, µs, procfs::made_us)
/// in which time namespace.
struct UpSelf {
    pid: i64,
    pidns: Option<Vec<u8>>,
    call_us: Option<i64>,
    pid_max: i64,
    made_us: Option<i64>,
    timens: Option<Vec<u8>>,
}

/// Whether the down whose marker is D came while an up started at tick T0 was starting (finding
/// 147). Starts are clock ticks (10 ms): a later one came, an earlier one did not. In a tie, the
/// down came only if it was not over when this up began (finding 506): this up's pid was made by the
/// time the down wrote its marker, at or below the last pid made then, in the same pid namespace
/// (pids are made in order; taken round pid_max, where they wrap, as the two are 10 ms apart at most).
/// That is the order itself, where the times compared before were each taken a while after a
/// process began: an up started first but slower to its first line than a whole down (a few ms) was
/// taken for one started after it, and `up B & down B` left the box up 14 times in 15 (finding
/// 513, #380). A down of another pid namespace (one run in a container of its own: a jailed
/// caller's commands run in the broker's, the user's) has pids of another order: this up came
/// first if it was made, at the latest (procfs::made_us), by the time on CLOCK_BOOTTIME the down
/// wrote its marker at, read in the same time namespace (#404; the calls' times compared before
/// were the fault above, and a wall-clock step could flip them). Without those, the calls' times;
/// with none of them (a marker of its start alone, which no omabox since 1.0 writes), it came: the
/// up is cancelled rather than a box left up.
fn down_came(d: &DownLine, t0: i64, me: &UpSelf) -> bool {
    match d.dt.cmp(&t0) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => {
            if let (Some(last), Some(dns), Some(ns)) = (d.last_pid, &d.pidns, &me.pidns)
                && dns == ns
            {
                let max = me.pid_max.max(2);
                return (last - me.pid).rem_euclid(max) < max / 2;
            }
            if let (Some(db), Some(dtn), Some(made), Some(tn)) =
                (d.boot_us, &d.timens, me.made_us, &me.timens)
                && dtn == tn
            {
                return made <= db;
            }
            match (d.call_us, me.call_us) {
                (Some(dc), Some(c)) => dc >= c,
                _ => true,
            }
        }
    }
}

/// A `.down-NAME` marker: the down's start, and the jail of a jailed caller's down (its second line).
fn down_marker(v: &[u8]) -> (Vec<u8>, Option<Vec<u8>>) {
    let t = shell::strip_nl(v);
    match t.iter().position(|&c| c == b'\n') {
        Some(i) => (t[..i].to_vec(), Some(t[i + 1..].to_vec())),
        None => (t, None),
    }
}

/// `[[ $dt =~ ^[0-9]+$ ]]` and its value.
fn num(v: &[u8]) -> Option<i64> {
    if v.is_empty() || !v.iter().all(u8::is_ascii_digit) {
        return None;
    }
    shell::dec(v)
}

/// conf_get confirm-close: on or off (on|true|yes|1, off|false|no|0), off by default.
pub fn confirm_conf() -> Vec<u8> {
    crate::conf::conf_get(
        "confirm-close",
        |v| match v {
            b"on" | b"true" | b"yes" | b"1" => Some(b"on".to_vec()),
            b"off" | b"false" | b"no" | b"0" => Some(b"off".to_vec()),
            _ => None,
        },
        b"off",
    )
}

/// `grep -q '^NoNewPrivs:[[:space:]]*1$' /proc/self/status`.
pub(crate) fn no_new_privs() -> bool {
    procfs::status(b"self", "NoNewPrivs", 2).is_some_and(|v| v == b"1")
}

/// `unshare -U true`: whether this process may make a user namespace (a child tries; nothing of
/// this process changes).
pub(crate) fn unshare_ok() -> bool {
    let mut c = crate::sig::command("unshare");
    c.args(["-U", "true"])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    crate::sig::run_status(c).is_ok_and(|rc| rc == 0)
}

pub(crate) fn is_char(p: &str) -> bool {
    use std::os::unix::fs::FileTypeExt;
    std::fs::metadata(p).is_ok_and(|m| m.file_type().is_char_device())
}

/// `systemctl --user is-system-running` exits 0, or says degraded.
fn user_manager_ok() -> bool {
    let mut c = crate::sig::command("systemctl");
    c.args(["--user", "is-system-running"])
        .stdin(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::null());
    match crate::sig::run_output(c) {
        Ok((0, _)) => true,
        Ok((_, out)) => shell::strip_nl(&out) == b"degraded",
        Err(_) => false,
    }
}

/// A --seed onto a --plugin's or --theme-dir's folder in the box HOME (#199): refused before
/// anything is made, naming the plugin or theme and DEST as the box HOME has it.
fn seeds_onto(ctx: &Ctx, u: &Up) -> Res<()> {
    if u.seeds.is_empty() {
        return Ok(());
    }
    let mut onto: Vec<crate::seed::Place> = Vec::new();
    for p in &u.plugins {
        onto.push(crate::seed::Place {
            at: cat!(".config/omarchy/plugins/", p.id),
            kind: "plugin",
            name: p.id.clone(),
        });
    }
    for g in &u.theme_dirs {
        let b = base_of(g);
        onto.push(crate::seed::Place {
            at: cat!(".config/omarchy/themes/", b),
            kind: "theme",
            name: b,
        });
    }
    for (src, rel) in &u.seeds {
        let Some((place, how)) = crate::seed::seed_blocked(src, rel, &onto, &jail_path) else {
            continue;
        };
        let (at, kind, what, inside) = (&place.at, place.kind, &place.name, how == "in");
        let opt = if kind == "theme" {
            "--theme-dir"
        } else {
            "--plugin"
        };
        let how = if inside {
            cat!("is inside ", kind, " ", what, " (", opt, ")")
        } else {
            cat!(
                "would write over ",
                kind,
                " ",
                what,
                " (",
                opt,
                ", ~/",
                at,
                ")"
            )
        };
        let tail = if kind == "theme" {
            ""
        } else {
            " (or go under its mount, unseen)"
        };
        return Err(ctx.die(cat!(
            "--seed ~/",
            rel,
            " ",
            how,
            ": the box has the ",
            kind,
            " from its folder, and the seed would replace it with a folder holding only what is seeded",
            tail,
            ". Write the file in the ",
            kind,
            "'s folder instead, or seed outside it"
        )));
    }
    Ok(())
}

/// Host code, read-only (at the same path unless DIR:DEST): the repo `up` runs from, its git dirs,
/// mise's toolchains, ~/.config/omabox/ro-bind, --ro-bind, --theme-dir. Checked before anything is
/// created: what the user named is refused loudly, what omabox adds by itself is skipped, said.
fn mounts(ctx: &Ctx, u: &mut Up) -> Res<()> {
    let jailed = in_jail();
    let home = shell::env_or_empty("HOME");
    if let Some(top) = repo_top() {
        u.auto.push(top.clone());
        // (a desk box's HOME is at the user's HOME path, #321: a repo that is that HOME, or holds
        // it, or is one of omabox's own files in it, is left out, said, as it cannot be mounted)
        let desk_why = || {
            (!u.home.is_empty())
                .then(|| refuse_dest(&top, &u.home))
                .flatten()
        };
        if let Some(why) = refuse_src(&top).or_else(desk_why) {
            say(cat!("not mounting the repo ", top, ": ", why));
        } else {
            u.robinds.insert(0, (top.clone(), top.clone()));
            // A linked worktree's git dir (finding 250), before the repo: mounted after, one that held
            // it would hide it.
            for gd in install::repo_git_dirs(&top, jailpath::view()) {
                if let Some(why) = refuse_src(&gd).or_else(|| refuse_dest(&gd, u.box_home())) {
                    say(cat!(
                        "not mounting ",
                        gd,
                        ", the git dir of ",
                        top,
                        ": ",
                        why
                    ));
                } else {
                    u.robinds.insert(0, (gd.clone(), gd.clone()));
                    u.auto.push(gd);
                }
            }
        }
    } else if let Some(n) = norepo_note("up") {
        say(n);
    }
    // Language toolchains mise installed: interpreters and compilers, no secrets (finding 47). A
    // jailed caller's: holding nothing the jail hides, where nothing hidden can move to (#210).
    let mise = cat!(
        shell::env("MISE_DATA_DIR")
            .filter(|v| !v.is_empty())
            .unwrap_or(cat!(home, "/.local/share/mise")),
        "/installs"
    );
    if shell::path(&mise).is_dir()
        && let Some(mi) = readlink_f(&mise)
    {
        let hidden = jailed
            && !(jailpath::jail_sees(&mi).is_some()
                && !jailpath::jail_masked(&mi)
                && !jailpath::jail_deep(&mi));
        if !hidden {
            u.robinds.push((mi.clone(), mi));
        }
    }
    let conf = cat!(home, "/.config/omabox/ro-bind");
    if shell::path(&conf).is_file() && !jailed {
        let text = std::fs::read(shell::path(&conf)).unwrap_or_default();
        for raw in shell_lines(&text) {
            let Some(line) = robind_line(&raw) else {
                continue;
            };
            if let Some(spec) = upspec::robind_spec(&line) {
                if let Some(l) = upspec::robind_link_path(&line)
                    && l != spec.1
                {
                    u.robinds.push((spec.0.clone(), l));
                }
                u.robinds.push(spec);
                u.named.push(("mount", tilde(before(&line, b":/")), "into"));
            } else {
                say(cat!(conf, ": skipping ", line, " (no such path)"));
            }
        }
    }
    // --theme-dir (#170): the dir, at its own path in the box, which seed_home links into the box
    // HOME's themes/: the repo has it there already, or a same-path mount.
    for (i, g) in u.theme_dirs.clone().iter().enumerate() {
        if upspec::own_path_visible(g, &u.robinds, &u.overlays) {
            continue;
        }
        if jailed && jail_root(g).is_none() {
            let given = u.theme_given.get(i).cloned().unwrap_or_default();
            return Err(jail_refuse(ctx, "--theme-dir", &given, W_THEME));
        }
        u.robinds.push((g.clone(), g.clone()));
    }
    // A path as named, too (finding 228): one inside ~/.config/omarchy or a secret store is refused
    // even when it is a link to somewhere that would be fine.
    for (verb, g, prep) in &u.named {
        if let Some(why) = refuse_src(g) {
            return Err(ctx.die(cat!(
                "refusing to ",
                verb,
                " ",
                g,
                " ",
                prep,
                " a box: ",
                why
            )));
        }
    }
    // A jailed caller's folders go in with what the jail hides in them hidden again (#210).
    for (src, dest) in u.robinds.clone() {
        if let Some(why) = refuse_src(&src) {
            return Err(ctx.die(cat!(
                ctx.label(),
                "refusing to mount ",
                src,
                " into a box: ",
                why
            )));
        }
        if let Some(why) = refuse_dest(&dest, u.box_home()) {
            return Err(ctx.die(cat!(
                ctx.label(),
                "refusing to mount ",
                src,
                " at ",
                dest,
                " in a box: ",
                why
            )));
        }
        if jailed {
            match jailpath::jail_cover(&src, &dest) {
                Some(c) => {
                    if let Some(s) = c.src {
                        u.cover_srcs.push(s);
                    }
                    u.covers.extend(c.binds);
                }
                None => {
                    let why = "this jail hides paths in it, and the box hides them too only with /usr/bin/python3 (package python) to check it does";
                    // What up mounts by itself is left out, said; what the caller named is refused.
                    if u.auto.contains(&src) {
                        say(cat!("not mounting ", src, ": ", why));
                        continue;
                    }
                    return Err(ctx.die(cat!(
                        ctx.label(),
                        "refusing to mount ",
                        src,
                        " into a box: ",
                        why
                    )));
                }
            }
        }
        u.ro_args.push((src, dest));
    }
    // A plugin the box sees at its own path anyway is linked to it from the box HOME (finding 241).
    for p in &u.plugins {
        if upspec::own_path_visible(&p.dir, &u.robinds, &u.overlays) {
            u.linked.push(p.id.clone());
        }
    }
    for (src, _) in &u.seeds {
        if let Some(why) = refuse_src(src) {
            return Err(ctx.die(cat!("refusing to seed ", src, " into a box: ", why)));
        }
    }
    for p in &u.overlays {
        if let Some(why) = refuse_src(p).or_else(|| refuse_dest(p, u.box_home())) {
            return Err(ctx.die(cat!("refusing to overlay ", p, " in a box: ", why)));
        }
    }
    Ok(())
}

/// `while IFS= read -r line || [ -n "$line" ]`: the lines of TEXT, a last one without a newline too.
fn shell_lines(text: &[u8]) -> Vec<Vec<u8>> {
    let mut v: Vec<Vec<u8>> = text.split(|&c| c == b'\n').map(<[u8]>::to_vec).collect();
    if text.ends_with(b"\n") || text.is_empty() {
        v.pop();
    }
    v
}

/// One line of ~/.config/omabox/ro-bind: comments (the whole line, or after a blank) off, blanks
/// around it trimmed; None for none left.
fn robind_line(raw: &[u8]) -> Option<Vec<u8>> {
    let blank =
        |c: u8| c == b' ' || c == b'\t' || c == b'\n' || c == 0x0b || c == 0x0c || c == b'\r';
    // `${line%%[[:space:]]#*}`: from the first blank followed by a # on
    let mut line = raw.to_vec();
    if let Some(i) = line.windows(2).position(|w| blank(w[0]) && w[1] == b'#') {
        line.truncate(i);
    }
    if line.starts_with(b"#") {
        return None;
    }
    let s = line.iter().position(|&c| !blank(c)).unwrap_or(line.len());
    let e = line.iter().rposition(|&c| !blank(c)).map_or(s, |i| i + 1);
    let t = line[s..e.max(s)].to_vec();
    (!t.is_empty()).then_some(t)
}

/// box.json's `identity` (#570), and for a box made before it what its --clean said.
const IDENTITY_JQ: &str = r#".identity // (if .clean != null and ((.clean.keep // []) | index("identity")) == null then "user@omabox" else "your" end)"#;

/// What `up` says of a box that is up already, which counts as use. The options given that the box
/// does not have are refused (finding 134); only those given. Mounts, --env and --idle are not
/// compared.
pub fn up_already(ctx: &mut Ctx, u: &Up) -> Res<()> {
    crate::whose::mark_used(ctx);
    crate::cmd::reap::ensure(ctx);
    // (#309: asked of its shell; a box with none, or a shell that does not answer, is not on)
    let dnd_off = u.has("dnd")
        && crate::omshell::ipc(ctx, &[b"notifications", b"isDnd"]).as_deref()
            != Ok(b"on".as_slice());
    let dock_on =
        u.has("no-dock") && crate::omshell::dock_enabled(ctx) && BoxMeta::load(&ctx.d).shell;
    let ctx: &Ctx = ctx;
    let d = &ctx.d;
    let m = BoxMeta::load(d);
    let or = |v: Vec<u8>, none: &str| {
        if v.is_empty() {
            none.as_bytes().to_vec()
        } else {
            v
        }
    };
    let jqr = |prog: &str| -> Vec<u8> {
        crate::jq::Args::new(&["-r", prog])
            .arg(cat!(d, "/box.json"))
            .run_file(crate::jq::Err::Null)
            .text()
    };
    let jqc = |prog: &str| -> Vec<u8> {
        crate::jq::Args::new(&["-c", prog])
            .arg(cat!(d, "/box.json"))
            .run_file(crate::jq::Err::Null)
            .text()
    };
    let list_json = |v: &[Vec<u8>]| -> Vec<u8> {
        // (`printf '%s\n' ... | jq -R . | jq -sc .`: an empty list is [""])
        let items: Vec<String> = if v.is_empty() {
            vec![json::quote("")]
        } else {
            v.iter()
                .map(|x| json::quote(&String::from_utf8_lossy(x)))
                .collect()
        };
        format!("[{}]", items.join(",")).into_bytes()
    };

    let mut diff: Vec<Vec<u8>> = Vec::new();
    if u.has("interactive") && !m.interactive() {
        diff.push(cat!("--interactive (it is ", m.mode, ")"));
    }
    // (an NVIDIA box asked for 60 Hz has the rate it runs at, #636; one from before has 60)
    let same_size =
        m.size == u.size || m.wayland_screen && m.size == crate::mon::labwc_mode(&u.size);
    if u.has("size") && !u.interactive && !(same_size && m.scale_or_1() == u.scale) {
        diff.push(cat!(
            "--size ",
            crate::mon::size_text(&u.size, &u.scale),
            " (it is ",
            crate::mon::size_text(&m.size, m.scale_or_1()),
            ")"
        ));
    }
    if u.has("net") {
        let theirs = &m.net;
        if matches!(u.net.as_slice(), b"isolated" | b"host") {
            if *theirs != u.net {
                diff.push(cat!("--net ", u.net, " (it is ", theirs, ")"));
            }
        } else if matches!(theirs.as_slice(), b"isolated" | b"host") {
            diff.push(cat!("--net connected (it is ", theirs, ")"));
        }
    }
    if u.has("home-ram") {
        let theirs = crate::homeram::usage(&ctx.name, &ctx.d).map(|(s, _)| s);
        if theirs != Some(u.home_ram) {
            diff.push(cat!(
                "--home-ram ",
                crate::homeram::human(u.home_ram),
                " (its HOME is ",
                match theirs {
                    Some(s) => cat!(crate::homeram::human(s), " of RAM"),
                    None => b"on disk".to_vec(),
                },
                ")"
            ));
        }
    }
    if u.has("allow") {
        let theirs = Ports::parse(&m.allow).map(|p| p.csv()).unwrap_or_default();
        if theirs != u.allow {
            diff.push(cat!(
                "--allow ",
                u.allow,
                " (it allows ",
                or(m.allow.clone(), "none"),
                ")"
            ));
        }
    }
    if u.has("addr") && list_json(&u.net_addrs) != jqc(".addrs // []") {
        diff.push(cat!(
            "--addr ",
            u.net_addrs.join(&b' '),
            " (it has ",
            jqr(r#".addrs // [] | if length == 0 then "none" else join(" ") end"#),
            ")"
        ));
    }
    if u.has("systemd") && !m.systemd {
        diff.push(b"--systemd (it has no user manager)".to_vec());
    }
    if u.has("audio") && !m.audio {
        diff.push(b"--audio (it has no audio)".to_vec());
    }
    if u.has("polkit") && !m.polkit {
        diff.push(b"--polkit (it has no polkit)".to_vec());
    }
    if u.has("stock-bar") && m.bar != b"stock" {
        diff.push(b"--stock-bar (it has your bar)".to_vec());
    }
    // (a clean box is a stock one too)
    if u.has("stock") && jqr(".stock // (.clean != null)") != b"true" {
        diff.push(b"--stock (it has your look)".to_vec());
    }
    // (#570: a stock box's names, which --keep identity keeps; a clean one's go with its --keep)
    if u.has("stock") && !u.has("clean") && jqr(".stock // (.clean != null)") == b"true" {
        let theirs = jqr(IDENTITY_JQ);
        let want = upspec::identity_rec(u.neutral());
        if theirs != want {
            diff.push(if u.neutral() {
                cat!("--stock (it has ", theirs, " names)")
            } else {
                cat!("--keep identity (it is ", theirs, ")")
            });
        }
    }
    if u.has("clean") {
        if jqr(".clean != null") != b"true" {
            diff.push(b"--clean (it is not clean)".to_vec());
        } else if jqr(r#".clean.keep | join(",")"#) != u.clean_keep {
            diff.push(cat!(
                "--keep ",
                or(u.clean_keep.clone(), "nothing"),
                " (it keeps ",
                jqr(r#".clean.keep | if length == 0 then "nothing" else join(",") end"#),
                ")"
            ));
        }
    }
    if u.has("desk-shell") && m.bar != b"desk" {
        let has = if m.bar == b"stock" {
            "the stock bar"
        } else {
            "your bar with only its own plugins"
        };
        diff.push(cat!("--desk-shell (it has ", has, ")"));
    }
    if u.has("xwayland") && !m.xwayland {
        diff.push(b"--xwayland (it has none)".to_vec());
    }
    if u.has("autoreload") && !m.autoreload {
        diff.push(b"--autoreload (its autoreload is off)".to_vec());
    }
    if u.has("no-pointer") {
        let hidden = std::fs::read(ctx.at("pointer"))
            .is_ok_and(|t| t.split(|&c| c == b'\n').any(|l| l == b"hidden"));
        if !hidden {
            diff.push(b"--no-pointer (its pointer shows: omabox pointer hide)".to_vec());
        }
    }
    if dnd_off {
        diff.push(b"--dnd (its Do Not Disturb is off: omabox dnd on)".to_vec());
    }
    if dock_on {
        diff.push(b"--no-dock (its dock is on: omabox dock off)".to_vec());
    }
    if u.has("no-shell") && jqr(".shell | tostring") != b"false" {
        diff.push(b"--no-shell (it has the shell)".to_vec());
    }
    let desktop = Desktop::of_box(&m.desktop);
    if u.has("desktop") && desktop != u.desktop {
        diff.push(cat!(
            "--desktop ",
            u.desktop.name(),
            " (it runs ",
            desktop.name(),
            ")"
        ));
    }
    // --pkg (#557): laid in only when a box starts; the same names (in any order) are no difference.
    if u.has("pkg") {
        let theirs = jqr(r#"(.pkg_asked // []) | sort | join(",")"#);
        let mut mine = u.pkg_names.clone();
        mine.sort();
        let mine = mine.join(&b',');
        if theirs.trim_ascii() != mine.as_slice() {
            diff.push(cat!(
                "--pkg ",
                mine,
                " (it has ",
                or(theirs.trim_ascii().to_vec(), "none"),
                ")"
            ));
        }
    }
    if u.has("shell") && m.shell_cmd != u.shell_cmd {
        // (a desk box's, #321 step 4: what its slot runs from its config, when it runs one)
        let desk_cmd = if Desktop::of_box(&m.desktop) == Desktop::Desk {
            crate::shellnote::slot_cmd(ctx)
        } else {
            Vec::new()
        };
        let theirs = if !m.shell_cmd.is_empty() {
            m.shell_cmd.clone()
        } else if !desk_cmd.is_empty() {
            cat!(crate::term::plain_cap(&desk_cmd, 200), ", from your config")
        } else if crate::boxes::plain_like(&ctx.d) {
            b"none".to_vec()
        } else {
            b"Omarchy's".to_vec()
        };
        diff.push(cat!(
            "--shell ",
            u.shell_cmd,
            " (its shell is ",
            theirs,
            ")"
        ));
    }
    if u.has("omarchy") && m.omarchy != u.omarchy {
        diff.push(cat!(
            "--omarchy ",
            u.tree(),
            " (it runs ",
            or(m.omarchy.clone(), "/usr/share/omarchy"),
            ")"
        ));
    }
    if u.has("hyprland") && m.hyprland != u.hyprland {
        diff.push(cat!(
            "--hyprland ",
            u.hyprland,
            " (it runs ",
            or(m.hyprland.clone(), "the installed one"),
            ")"
        ));
    }
    if u.gpu {
        let n = render::render_node(ctx)?;
        let has = jqr(".render.node // empty");
        if has != n.as_bytes() {
            diff.push(cat!(
                "--gpu (it renders on ",
                jqr(r#".render | "\(.driver) \(.pci)""#),
                ")"
            ));
        }
    }
    if u.has("quickshell") && m.quickshell != u.quickshell {
        diff.push(cat!(
            "--quickshell ",
            u.quickshell,
            " (its shell runs ",
            or(m.quickshell.clone(), "the installed one"),
            ")"
        ));
    }
    if u.has("from") && m.from != u.from {
        diff.push(cat!(
            "--from ",
            u.from,
            " (it started from ",
            or(m.from.clone(), "no save"),
            ")"
        ));
    }
    if u.has("monitor") && list_json(&u.monitors) != jqc(".monitor_specs // []") {
        diff.push(cat!(
            "--monitor (it has ",
            jqr(r#".monitor_specs // [] | if length == 0 then "none" else join(", ") end"#),
            ")"
        ));
    }
    if u.has("seed") {
        let seeds: Vec<Vec<u8>> = u.seeds.iter().map(|(s, r)| cat!(s, "\t", r)).collect();
        if list_json(&seeds) != jqc(".seeds // []") {
            diff.push(b"--seed (files are seeded only when a box starts)".to_vec());
        }
    }
    if u.has("no-seed") && jqr(r#".no_seed // [] | join(",")"#) != u.no_seed {
        diff.push(cat!(
            "--no-seed ",
            u.no_seed,
            " (it started with ",
            jqr(
                r#".no_seed // [] | if length == 0 then "all of it" else "all but " + join(",") end"#
            ),
            "; files are seeded only when a box starts)"
        ));
    }
    if u.has("theme") && m.theme != u.theme {
        diff.push(cat!(
            "--theme ",
            u.theme,
            " (it started on ",
            or(m.theme.clone(), "your desktop's theme"),
            ")"
        ));
    }
    if u.has("theme-dir") && list_json(&u.theme_dirs) != jqc(".theme_dirs // []") {
        diff.push(cat!(
            "--theme-dir (it has ",
            jqr(r#".theme_dirs // [] | if length == 0 then "none" else join(", ") end"#),
            ")"
        ));
    }
    let ids = jqr(".plugins[]?");
    for p in &u.plugin_args {
        let id = crate::plugins::resolve_plugin(ctx, p, &jailpath::jail_read, false)
            .map(|p| p.id)
            .unwrap_or_default();
        if !ids.split(|&c| c == b'\n').any(|l| l == id.as_slice()) {
            // (#345: one can go into the box as it is)
            diff.push(cat!(
                "--plugin ",
                p,
                " (not mounted: omabox plugin add ",
                p,
                " -b ",
                ctx.name,
                " adds it)"
            ));
        }
    }
    if !diff.is_empty() {
        let list: Vec<Vec<u8>> = diff.iter().map(|x| cat!(" ", x)).collect();
        return Err(ctx.die(cat!(
            "box '",
            ctx.name,
            "' is already up, without what you asked for:",
            list.join(&b';'),
            ". omabox down ",
            ctx.name,
            " first, or omabox up --new for a box of your own"
        )));
    }
    say(cat!("box '", ctx.name, "' is already up"));
    if u.json {
        crate::exit::out(crate::cmd::ls::box_json(ctx, false, "", ""))?;
    }
    Ok(())
}

/// What an option up does not take was meant as, for the ones benchmark runs reached for (#478):
/// look's --fresh (a new box is `up --new`), a Hyprland config file (a box's Hyprland is set by
/// `omabox lua`). Nothing for the rest.
fn up_opt_hint(opt: &[u8]) -> &'static str {
    match opt.split(|&c| c == b'=').next().unwrap_or_default() {
        b"--fresh" => {
            "(--fresh is look's: omabox up --new starts another box under a free name; omabox down NAME, then omabox up NAME, starts it afresh)"
        }
        b"--config" | b"--hypr-config" | b"--hyprland-config" => {
            "(a box's Hyprland runs a Lua config of its own: once it is up, omabox lua 'hl.config({ general = { gaps_out = 40 } })' sets an option, read back with omabox hyprctl getoption general:gaps_out; omabox help lua)"
        }
        b"--name" => "(the name goes bare: omabox up NAME)",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #478: look's --fresh and a Hyprland config file, refused with what does it.
    #[test]
    fn unknown_options_meant_elsewhere() {
        assert!(up_opt_hint(b"--fresh").starts_with("(--fresh is look's: omabox up --new starts"));
        let c = up_opt_hint(b"--config=/tmp/gaps.conf");
        assert!(
            c.contains("omabox lua 'hl.config({ general = { gaps_out = 40 } })'"),
            "{c}"
        );
        assert_eq!(up_opt_hint(b"--config"), c);
        assert!(up_opt_hint(b"--name=demo").contains("omabox up NAME"));
        assert_eq!(up_opt_hint(b"--nope"), "");
    }

    // #321: a desk box is refused to a jailed caller (S9), with --desk-shell and with --clean;
    // anything else of a plain box's it may have.
    #[test]
    fn desk_refusals_each() {
        let u = |desk_shell, clean| Up {
            desk_shell,
            clean,
            ..Up::default()
        };
        assert_eq!(desk_refusal(&u(false, false), false), None);
        let (why, usage) = desk_refusal(&u(false, false), true).unwrap();
        assert!(why.contains("inside ai-jail") && !usage, "{why}");
        // (the jail first: whatever else was asked)
        assert_eq!(
            desk_refusal(&u(true, true), true),
            desk_refusal(&u(false, false), true)
        );
        let (why, usage) = desk_refusal(&u(true, false), false).unwrap();
        assert!(why.starts_with("up: --desk-shell ") && usage, "{why}");
        let (why, usage) = desk_refusal(&u(false, true), false).unwrap();
        assert!(why.starts_with("up: --clean ") && usage, "{why}");
        // (#313: the host's network namespace, its abstract sockets with it, is not a desk box's)
        let host = Up {
            net: b"host".to_vec(),
            ..Up::default()
        };
        let (why, usage) = desk_refusal(&host, false).unwrap();
        assert!(
            why.starts_with("up: --net host is not for a desk box") && usage,
            "{why}"
        );
        let connected = Up {
            net: b"connected".to_vec(),
            ..Up::default()
        };
        assert_eq!(desk_refusal(&connected, false), None);
        // The plain refusals' wording names the desktop asked for.
        assert_eq!(
            upspec::plain_why(Desktop::Desk, upspec::Chosen::Given),
            "--desktop desk has none of it"
        );
        assert_eq!(
            upspec::plain_why(Desktop::Plain, upspec::Chosen::Given),
            "--desktop plain has none of it"
        );
        // Up's HOME in the box: /home/sbx unless a desk one was set.
        assert_eq!(u(false, false).box_home(), b"/home/sbx");
        let mut d = u(false, false);
        d.home = b"/home/u".to_vec();
        assert_eq!(d.box_home(), b"/home/u");
    }

    // #321: up --from says when the save's HOME was at another path in its box; a save from before
    // save.json had `home` was /home/sbx's.
    #[test]
    fn from_home_notes() {
        let d = std::env::temp_dir().join(format!("omabox-fromhome-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let fd = crate::shell::bytes(&d.join("save.json")).to_vec();
        std::fs::write(d.join("save.json"), r#"{"box":"b"}"#).unwrap();
        assert_eq!(from_home_note(b"s", &fd, b"/home/sbx"), None);
        let n = from_home_note(b"s", &fd, b"/home/u").unwrap();
        assert_eq!(
            n,
            b"note: save 's' was made in a box whose HOME was /home/sbx, this one's is /home/u: what in it names the old path may not be found"
        );
        std::fs::write(d.join("save.json"), r#"{"box":"b","home":"/home/u"}"#).unwrap();
        assert_eq!(from_home_note(b"s", &fd, b"/home/u"), None);
        assert!(from_home_note(b"s", &fd, b"/home/sbx").is_some());
        // A value that is no clean path reads as /home/sbx.
        std::fs::write(d.join("save.json"), r#"{"home":"/home/../etc"}"#).unwrap();
        assert_eq!(from_home_note(b"s", &fd, b"/home/sbx"), None);
        // No save.json at all: /home/sbx's.
        std::fs::remove_file(d.join("save.json")).unwrap();
        assert_eq!(from_home_note(b"s", &fd, b"/home/sbx"), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_down_over_before_the_up_is_not_one_that_came() {
        let start_only = |dt| DownLine {
            dt,
            ..DownLine::default()
        };
        let me = |pid, call| UpSelf {
            pid,
            pidns: Some(b"pid:[1]".to_vec()),
            call_us: call,
            pid_max: 4_194_304,
            made_us: Some(5),
            timens: Some(b"time:[1]".to_vec()),
        };
        assert!(down_came(&start_only(11), 10, &me(500, None)));
        assert!(!down_came(&start_only(9), 10, &me(500, Some(1))));
        // (a tie with a marker of its start alone, which no omabox since 1.0 writes: it came, so
        // the up is cancelled rather than a box left up; never by when the file was written, a
        // wall-clock time a clock step could flip, #404)
        assert!(down_came(&start_only(10), 10, &me(500, Some(1000))));
        assert!(down_came(&start_only(10), 10, &me(500, None)));
    }

    /// Finding 513 (#380): in a tie, the order the pids were made in, whatever the clocks say.
    #[test]
    fn a_down_still_going_when_the_up_began_came() {
        let ours = |last| DownLine {
            dt: 10,
            last_pid: Some(last),
            pidns: Some(b"pid:[1]".to_vec()),
            call_us: Some(900),
            ..DownLine::default()
        };
        let me = |pid, ns: &[u8]| UpSelf {
            pid,
            pidns: Some(ns.to_vec()),
            call_us: Some(1000),
            pid_max: 4_194_304,
            made_us: Some(5),
            timens: Some(b"time:[1]".to_vec()),
        };
        // `up B & down B`: the up made first, slower to its first line than the whole down: it came
        // (its call and its marker both before the up's call, which said otherwise)
        assert!(down_came(&ours(510), 10, &me(500, b"pid:[1]")));
        assert!(down_came(&ours(500), 10, &me(500, b"pid:[1]")));
        // `down B; up B`: the up made after the down's marker: it did not
        assert!(!down_came(&ours(499), 10, &me(500, b"pid:[1]")));
        // pids that wrapped between the two
        assert!(down_came(&ours(3), 10, &me(4_194_300, b"pid:[1]")));
        assert!(!down_came(&ours(4_194_300), 10, &me(3, b"pid:[1]")));
        // another pid namespace's, from a down with no boot time: the calls' times, like with like
        assert!(!down_came(&ours(510), 10, &me(500, b"pid:[2]")));
        let later = DownLine {
            call_us: Some(1000),
            ..ours(510)
        };
        assert!(down_came(&later, 10, &me(500, b"pid:[2]")));
        // ticks still decide when they differ
        assert!(!down_came(
            &DownLine { dt: 9, ..ours(510) },
            10,
            &me(500, b"pid:[1]")
        ));
    }

    /// #404: a down of another pid namespace, in a tie, by CLOCK_BOOTTIME: when this up was made at
    /// the latest against when the down wrote its marker, whatever the calls' times say.
    #[test]
    fn a_down_of_another_pid_namespace_by_boot_time() {
        let theirs = |boot, tns: &[u8]| DownLine {
            dt: 10,
            last_pid: Some(3),
            pidns: Some(b"pid:[2]".to_vec()),
            call_us: Some(900),
            boot_us: Some(boot),
            timens: Some(tns.to_vec()),
        };
        let me = |made| UpSelf {
            pid: 500,
            pidns: Some(b"pid:[1]".to_vec()),
            call_us: Some(1000),
            pid_max: 4_194_304,
            made_us: made,
            timens: Some(b"time:[1]".to_vec()),
        };
        // an up made first, slower to its first line than the down to its marker: it came (the
        // calls' times, 900 before 1000, said it was over)
        assert!(down_came(&theirs(7000, b"time:[1]"), 10, &me(Some(6000))));
        assert!(down_came(&theirs(7000, b"time:[1]"), 10, &me(Some(7000))));
        // `down B; up B`: the up made after the marker: it did not
        assert!(!down_came(&theirs(7000, b"time:[1]"), 10, &me(Some(7001))));
        // another time namespace (another offset), or no made time: the calls' times
        assert!(!down_came(&theirs(7000, b"time:[2]"), 10, &me(Some(6000))));
        assert!(!down_came(&theirs(7000, b"time:[1]"), 10, &me(None)));
        // the same pid namespace still goes by the pids' order
        let same = DownLine {
            pidns: Some(b"pid:[1]".to_vec()),
            last_pid: Some(499),
            ..theirs(7000, b"time:[1]")
        };
        assert!(!down_came(&same, 10, &me(Some(6000))));
    }

    #[test]
    fn made_us_is_before_now_and_after_boot() {
        let made = crate::procfs::made_us().expect("CLOCK_BOOTTIME");
        let now = crate::procfs::boot_us().expect("CLOCK_BOOTTIME");
        assert!(made > 0 && made <= now, "{made} {now}");
    }

    #[test]
    fn down_lines() {
        assert_eq!(
            DownLine::read(b"123"),
            Some(DownLine {
                dt: 123,
                ..DownLine::default()
            })
        );
        assert_eq!(
            DownLine::read(b"123 456 pid:[4026531836] 1792884909460285"),
            Some(DownLine {
                dt: 123,
                last_pid: Some(456),
                pidns: Some(b"pid:[4026531836]".to_vec()),
                call_us: Some(1_792_884_909_460_285),
                ..DownLine::default()
            })
        );
        assert_eq!(
            DownLine::read(
                b"123 456 pid:[4026531836] 1792884909460285 640123456789 time:[4026531834]"
            ),
            Some(DownLine {
                dt: 123,
                last_pid: Some(456),
                pidns: Some(b"pid:[4026531836]".to_vec()),
                call_us: Some(1_792_884_909_460_285),
                boot_us: Some(640_123_456_789),
                timens: Some(b"time:[4026531834]".to_vec()),
            })
        );
        assert_eq!(
            DownLine::read(b"123 - - 77"),
            Some(DownLine {
                dt: 123,
                call_us: Some(77),
                ..DownLine::default()
            })
        );
        assert_eq!(DownLine::read(b""), None);
        assert_eq!(DownLine::read(b"x 1"), None);
    }

    #[test]
    fn down_markers() {
        assert_eq!(down_marker(b"123\n"), (b"123".to_vec(), None));
        assert_eq!(
            down_marker(b"123\nj 1\n"),
            (b"123".to_vec(), Some(b"j 1".to_vec()))
        );
        assert_eq!(down_marker(b""), (Vec::new(), None));
    }

    #[test]
    fn ro_bind_lines() {
        assert_eq!(
            robind_line(b"  ~/nas:/mnt/nas  # mine"),
            Some(b"~/nas:/mnt/nas".to_vec())
        );
        assert_eq!(robind_line(b"# all of it"), None);
        assert_eq!(robind_line(b"/a b"), Some(b"/a b".to_vec()));
        assert_eq!(robind_line(b"/a#b"), Some(b"/a#b".to_vec()));
        assert_eq!(robind_line(b"   "), None);
        assert_eq!(shell_lines(b"a\nb"), vec![b"a".to_vec(), b"b".to_vec()]);
        assert_eq!(shell_lines(b"a\n"), vec![b"a".to_vec()]);
    }

    #[test]
    fn paths() {
        assert_eq!(before(b"~/x:/y", b":/"), b"~/x");
        assert_eq!(dir_of(b"/a/b/Hyprland"), b"/a/b");
        assert_eq!(base_of(b"/a/theme"), b"theme");
    }
}
