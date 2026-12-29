//! `omabox reload [-b NAME]` (#140): the box's copy of the config, from this omabox's share/,
//! reloaded once. Written in the box's mount namespace, as a new file renamed over the old: the
//! runtime dir is the box's to change, and a link it put there resolves inside the box.

use crate::args::name_arg;
use crate::boxes::{box_alive, box_home_file, box_home_read, need_box};
use crate::boxmeta::BoxMeta;
use crate::cat;
use crate::exec::{ErrTo, In, Out, on_box_io};
use crate::exit::{Ctx, Exit, Res, say};
use crate::homesnap::{HASH_MAX, Snap, content_hash};
use crate::hypr::{HYPR_LIMIT, hung_text, hypr_down_text, hypr_errors_note, hypr_lost};
use crate::select::select_box;

/// Written only when it differs: in an --autoreload box the write is a reload of its own. $1: the
/// copy's name in the runtime dir.
const WRITE_SH: &str = r#"cfg=$XDG_RUNTIME_DIR/$1; cat > "$cfg.new" &&
    if cmp -s "$cfg.new" "$cfg"; then rm -f "$cfg.new"; else mv -f "$cfg.new" "$cfg"; fi"#;

/// What share/hyprland.lua runs before itself (its desktop, and what desk.lua loads): share/F.lua each,
/// copied to the runtime dir as omabox-F.lua (start-hyprland.sh's list).
const DESKTOP_FILES: [&str; 6] = [
    "omarchy",
    "plain",
    "desk",
    "cmdline",
    "autostart",
    "desk-shell",
];

/// share/FILE written to the box's copy COPY: whether it was.
fn write_copy(ctx: &mut Ctx, file: &str, copy: &str) -> Res<bool> {
    let src = crate::root().join("share").join(file);
    Ok(match std::fs::File::open(&src) {
        Ok(f) => {
            on_box_io(
                ctx,
                &[
                    b"sh".to_vec(),
                    b"-c".to_vec(),
                    WRITE_SH.as_bytes().to_vec(),
                    b"sh".to_vec(),
                    copy.as_bytes().to_vec(),
                ],
                In::Fd(f.into()),
                Out::Inherit,
                ErrTo::Inherit,
                None,
            )
            .or_exit()?
            .rc == 0
        }
        Err(_) => false,
    })
}

/// The files of ~/.config/hypr stock Omarchy loads and a box does not (share/omarchy.lua, #246).
const UNLOADED: [&str; 3] = ["autostart", "hyprland", "monitors"];
/// The ones it does.
const LOADED: [&str; 3] = ["input", "bindings", "looknfeel"];

fn hypr_file(d: &[u8], stem: &str) -> Option<Vec<u8>> {
    box_home_read(d, &format!(".config/hypr/{stem}.lua"), HASH_MAX)
}

/// The content hash of each UNLOADED file in the HOME of box dir D, None for one that is not there.
pub fn unloaded_now(d: &[u8]) -> [Option<u64>; 3] {
    UNLOADED.map(|s| hypr_file(d, s).map(|t| content_hash(&t)))
}

/// Whether a line of TEXT that is no comment loads ~/.config/hypr's STEM.lua.
fn loads(text: &[u8], stem: &str) -> bool {
    let (module, file) = (format!("hypr.{stem}"), format!("hypr/{stem}.lua"));
    String::from_utf8_lossy(text)
        .lines()
        .any(|l| !l.trim_start().starts_with("--") && (l.contains(&module) || l.contains(&file)))
}

/// #633: the UNLOADED files that are not as BEFORE had them, in one line with where their lines go;
/// None when there is none. DESKTOP is box.json's: a desk box runs its own hyprland.lua, a plain one
/// nothing of ~/.config/hypr.
fn unloaded_text(d: &[u8], desktop: &[u8], before: [Option<u64>; 3]) -> Option<String> {
    if desktop == b"desk" {
        return None;
    }
    let plain = desktop == b"plain";
    let mut names = Vec::new();
    for ((s, was), now) in UNLOADED.iter().zip(before).zip(unloaded_now(d)) {
        let by_hand = || {
            LOADED
                .iter()
                .any(|l| hypr_file(d, l).is_some_and(|t| loads(&t, s)))
        };
        if now.is_some() && now != was && (plain || !by_hand()) {
            names.push(format!("{s}.lua"));
        }
    }
    let last = names.pop()?;
    let (list, is, its) = if names.is_empty() {
        (last.clone(), "is", "its")
    } else {
        (format!("{} and {last}", names.join(", ")), "are", "their")
    };
    if plain {
        return Some(format!(
            "note: ~/.config/hypr: {list} {is} never loaded in a plain box, nor is anything else there: omabox lua sets an option or a bind"
        ));
    }
    let screen = if last == "monitors.lua" {
        " (the box's screen is up --size's, --monitor's and omabox mode's)"
    } else {
        ""
    };
    Some(format!(
        "note: ~/.config/hypr: {list} {is} never loaded in a box: put {its} lines in bindings.lua there{screen}"
    ))
}

/// unloaded_text said, for `up --seed` (BEFORE: unloaded_now as it was before the seeds).
pub fn unloaded_note(d: &[u8], desktop: &[u8], before: [Option<u64>; 3]) {
    if let Some(t) = unloaded_text(d, desktop, before) {
        say(t);
    }
}

/// unloaded_note's line in ERR, the stderr of an `up`, from its `~/` on: for a command that runs an up
/// of its own and does not pass its stderr on (look, check run).
pub fn unloaded_said(err: &[u8]) -> Option<Vec<u8>> {
    err.split(|&c| c == b'\n')
        .filter_map(|l| l.strip_prefix(b"omabox: note: "))
        .find(|l| l.starts_with(b"~/.config/hypr: "))
        .map(<[u8]>::to_vec)
}

/// unloaded_now as S, up's record of the HOME of box dir D, has it. A file recorded without a hash
/// (the walk's HASH_TOTAL was spent before it) is compared as `diff` does, by size and mtime: the
/// same, it is as it was.
fn unloaded_in(d: &[u8], s: &Snap) -> [Option<u64>; 3] {
    use std::os::unix::fs::MetadataExt;
    UNLOADED.map(|f| {
        let rel = format!(".config/hypr/{f}.lua");
        let e = s.entries.get(rel.as_bytes())?;
        if e.hash.is_some() {
            return e.hash;
        }
        let m = box_home_file(d, &rel)?.metadata().ok()?;
        let mtime = m.mtime().saturating_mul(1_000_000_000) + m.mtime_nsec();
        if (m.len(), mtime) != (e.size, e.mtime) {
            return None;
        }
        hypr_file(d, f).map(|t| content_hash(&t))
    })
}

/// The same for a reload: BEFORE is up's own record of the HOME (`diff --seed`'s), so what up said
/// is not said again. A box with no whole record: nothing.
pub fn unloaded_since_up(ctx: &Ctx) {
    let Some(s) = super::snapshot::read_snap(ctx, super::snapshot::SEED).filter(|s| !s.cut) else {
        return;
    };
    let before = unloaded_in(&ctx.d, &s);
    unloaded_note(&ctx.d, &BoxMeta::load(&ctx.d).desktop, before);
}

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let name = name_arg(ctx, "reload", args)?;
    select_box(ctx, &name)?;
    need_box(ctx)?;
    let src = crate::root().join("share/hyprland.lua");
    let src_text = crate::shell::bytes(&src).to_vec();
    let n = ctx.name.clone();
    // The desktops hyprland.lua runs first (#247, #321), all of them, as start-hyprland.sh copies
    // them, so every copy is of one omabox by the time hyprland.lua's is: an `--autoreload` box
    // reloads at that write.
    let mut wrote = true;
    for f in DESKTOP_FILES {
        wrote = wrote && write_copy(ctx, &format!("{f}.lua"), &format!("omabox-{f}.lua"))?;
    }
    let wrote = wrote && write_copy(ctx, "hyprland.lua", "omabox-hyprland.lua")?;
    if !wrote {
        return Err(ctx.die(cat!(
            "reload: could not write the config copy in box '",
            n,
            "'"
        )));
    }
    let r = on_box_io(
        ctx,
        &[
            b"timeout".to_vec(),
            HYPR_LIMIT.as_bytes().to_vec(),
            b"hyprctl".to_vec(),
            b"reload".to_vec(),
        ],
        In::Inherit,
        Out::Null,
        ErrTo::Inherit,
        None,
    )
    .or_exit()?;
    if r.rc != 0 {
        if !box_alive(ctx)? {
            return Err(ctx.die(hypr_down_text(ctx)));
        }
        if r.rc == 124 {
            let t = hung_text(ctx, &format!("{HYPR_LIMIT} s"))?;
            return Err(ctx.die(t));
        }
        if let Some(lost) = hypr_lost(ctx)? {
            return Err(ctx.die(lost));
        }
        return Err(ctx.die(format!("reload: hyprctl reload failed (exit {})", r.rc)));
    }
    say(cat!(
        "box '",
        n,
        "': config reloaded from ",
        src_text,
        " (binds, rules and Lua state added since are gone)"
    ));
    unloaded_since_up(ctx);
    if !hypr_errors_note(ctx)? {
        return Err(Exit(1));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{DESKTOP_FILES, unloaded_in, unloaded_now, unloaded_said, unloaded_text};

    // #633: which files are said, by desktop, and when none is.
    #[test]
    fn unloaded_files_said() {
        let d = std::env::temp_dir().join(format!("omabox-unloaded-{}", std::process::id()));
        let hypr = d.join("home/.config/hypr");
        std::fs::create_dir_all(&hypr).unwrap();
        let put = |f: &str, t: &str| std::fs::write(hypr.join(f), t).unwrap();
        let db = crate::shell::bytes(&d).to_vec();
        let text = |desktop: &str, was| unloaded_text(&db, desktop.as_bytes(), was);
        put("hyprland.lua", "stock");
        put("bindings.lua", "-- see ~/.config/hypr/hyprland.lua\n");
        let was = unloaded_now(&db);
        put("bindings.lua", "-- see ~/.config/hypr/hyprland.lua\nmine\n");
        assert_eq!(text("omarchy", was), None, "bindings.lua is loaded");
        put("hyprland.lua", "stock, and mine");
        let one = "note: ~/.config/hypr: hyprland.lua is never loaded in a box: put its lines in bindings.lua there";
        assert_eq!(text("omarchy", was).unwrap(), one);
        assert_eq!(text("", was).unwrap(), one, "an old box.json: Omarchy's");
        assert_eq!(text("desk", was), None, "a desk box loads its own");
        let p = text("plain", was).unwrap();
        assert!(
            p.contains("in a plain box, nor") && !p.contains("bindings.lua"),
            "{p}"
        );
        put("autostart.lua", "x");
        put("monitors.lua", "x");
        assert_eq!(
            text("omarchy", was).unwrap(),
            "note: ~/.config/hypr: autostart.lua, hyprland.lua and monitors.lua are never loaded in a box: put their lines in bindings.lua there (the box's screen is up --size's, --monitor's and omabox mode's)"
        );
        // one that a loaded file loads itself
        put("hyprland.lua", "stock");
        std::fs::remove_file(hypr.join("monitors.lua")).unwrap();
        put("bindings.lua", "require(\"hypr.autostart\")\n");
        assert_eq!(text("omarchy", was), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    // up's record without the files' hashes (its budget spent on a large seed): untouched, nothing is
    // said; edited or new, it is.
    #[test]
    fn unloaded_files_recorded_without_a_hash() {
        let d = std::env::temp_dir().join(format!("omabox-unhashed-{}", std::process::id()));
        let hypr = d.join("home/.config/hypr");
        std::fs::create_dir_all(&hypr).unwrap();
        std::fs::write(hypr.join("autostart.lua"), "stock").unwrap();
        std::fs::write(hypr.join("hyprland.lua"), "stock").unwrap();
        let db = crate::shell::bytes(&d).to_vec();
        let mut s = crate::homesnap::walk(&crate::cat!(db, "/home")).unwrap();
        for e in s.entries.values_mut() {
            e.hash = None;
        }
        let text = || unloaded_text(&db, b"omarchy", unloaded_in(&db, &s));
        assert_eq!(text(), None);
        std::fs::write(hypr.join("hyprland.lua"), "stock, and mine").unwrap();
        assert!(text().unwrap().contains(": hyprland.lua is never"));
        std::fs::write(hypr.join("monitors.lua"), "x").unwrap();
        assert!(
            text()
                .unwrap()
                .contains(": hyprland.lua and monitors.lua are")
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    // The line as an up of look's or check run's own prints it, found among its others.
    #[test]
    fn unloaded_line_found_in_ups_stderr() {
        assert_eq!(
            unloaded_said(
                b"omabox: note: theme x: y\nomabox: note: ~/.config/hypr: a.lua is\nomabox: up\n"
            ),
            Some(b"~/.config/hypr: a.lua is".to_vec())
        );
        assert_eq!(unloaded_said(b"omabox: note: theme x: y\n"), None);
    }

    // reload writes the copies start-hyprland.sh makes (#321): one list, each file in share/.
    #[test]
    fn desktop_files_as_start_hyprland_copies_them() {
        let share = concat!(env!("CARGO_MANIFEST_DIR"), "/../../share");
        let sh = std::fs::read_to_string(format!("{share}/start-hyprland.sh")).unwrap();
        let line = sh
            .lines()
            .find_map(|l| l.strip_prefix("for f in ")?.strip_suffix("; do"))
            .expect("start-hyprland.sh's copy loop");
        assert_eq!(line.split(' ').collect::<Vec<_>>(), DESKTOP_FILES);
        for f in DESKTOP_FILES {
            assert!(
                std::path::Path::new(&format!("{share}/{f}.lua")).is_file(),
                "{f}"
            );
        }
    }
}
