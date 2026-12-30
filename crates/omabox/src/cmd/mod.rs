//! The commands ported from bin/omabox, one module each.

pub mod ask;
pub mod audio;
pub mod aur;
pub mod brief;
pub mod broker;
pub mod calibrate;
pub mod check;
pub mod click;
pub mod clip;
pub mod config;
pub mod controls;
pub mod cpu;
pub mod dnd;
pub mod dock;
pub mod doctor;
pub mod down;
pub mod drag;
pub mod env;
pub mod events;
pub mod find;
pub mod frames;
pub mod gdb;
pub mod gpu;
pub mod guard;
pub mod host;
pub mod hyprctl;
pub mod jobs;
pub mod keys;
pub mod keys_to_box;
pub mod log;
pub mod look;
pub mod ls;
pub mod lua;
pub mod mode;
pub mod monitor;
pub mod output;
pub mod path;
pub mod peek;
pub mod pid;
pub mod pixel;
pub mod plugin;
pub mod pointer;
pub mod polkit;
pub mod ports;
pub mod press;
pub mod reap;
pub mod record;
pub mod record_frames;
pub mod record_sheet;
pub mod record_stop;
pub mod reload;
pub mod restart_shell;
pub mod run;
pub mod save;
pub mod scene;
pub mod setup;
pub mod sheet;
pub mod shot;
pub mod shot_after;
pub mod snapshot;
pub mod tray;
pub mod tree;
pub mod up;
pub mod up_box;
pub mod version;
pub mod wait;
pub mod wait_log;
pub mod which;
pub mod window;
pub mod windows;

/// What runs a command: its words read and done, as main calls it.
pub type Run = fn(&mut crate::exit::Ctx, &[Vec<u8>]) -> crate::exit::Res<()>;

/// The function that runs the command called NAME (an alias too); None for one omabox does not
/// have here (main's own `_` commands).
pub fn by_name(name: &str) -> Option<Run> {
    match name {
        "path" => Some(path::run),
        "env" => Some(env::run),
        "which" => Some(which::run),
        "pid" => Some(pid::run),
        "hyprctl" => Some(hyprctl::run),
        "lua" => Some(lua::run),
        "run" => Some(run::run),
        "log" | "logs" => Some(log::run),
        "look" => Some(look::run),
        "events" => Some(events::run),
        "wait" => Some(wait::run),
        "windows" => Some(windows::run),
        "window" => Some(window::run),
        "scene" => Some(scene::run),
        "jobs" => Some(jobs::run),
        "stop" => Some(jobs::stop),
        "tray" => Some(tray::run),
        "tree" => Some(tree::run),
        "controls" => Some(controls::run),
        "press" => Some(press::run),
        "ask" => Some(ask::run),
        "find" => Some(find::run),
        "pixel" => Some(pixel::run),
        "keys" => Some(keys::run),
        "click" => Some(click::run),
        "scroll" => Some(click::scroll),
        "pointer" => Some(pointer::run),
        "drag" => Some(drag::run),
        "shot" | "screenshot" => Some(shot::run),
        "sheet" => Some(sheet::run),
        "calibrate" => Some(calibrate::run),
        "keys-to-box" => Some(keys_to_box::run),
        "dnd" => Some(dnd::run),
        "dock" => Some(dock::run),
        "monitor" => Some(monitor::run),
        "plugin" => Some(plugin::run),
        "output" => Some(output::run),
        "mode" => Some(mode::run),
        "gpu" => Some(gpu::run),
        "frames" => Some(frames::run),
        "cpu" => Some(cpu::run),
        "audio" => Some(audio::run),
        "polkit" => Some(polkit::run),
        "ports" => Some(ports::run),
        "clip" => Some(clip::run),
        "peek" => Some(peek::run),
        "gdb" => Some(gdb::run),
        "check" => Some(check::run),
        "record" => Some(record::run),
        "up" => Some(up::run),
        "down" => Some(down::run),
        "_reap" => Some(reap::run),
        "ls" | "list" | "status" => Some(ls::run),
        "save" => Some(save::save),
        "saves" => Some(save::saves),
        "snapshot" => Some(snapshot::snapshot),
        "diff" => Some(snapshot::diff),
        "version" | "-V" | "--version" => Some(version::run),
        "config" => Some(config::run),
        "brief" => Some(brief::run),
        "host" => Some(host::run),
        "broker" => Some(broker::run),
        "guard" => Some(guard::run),
        "setup" => Some(setup::run),
        "aur" => Some(aur::run),
        "doctor" => Some(doctor::run),
        "reload" => Some(reload::run),
        "restart-shell" => Some(restart_shell::run),
        "help" | "-h" | "--help" => Some(|_, a| crate::help::run(a)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::by_name;
    use crate::exit::Ctx;

    /// Two words no command takes, after the option tried: a parser that read the option reaches
    /// one of them and refuses it as an unknown option before it does anything. Which one says how
    /// it read the option: FIRST refused, it took no value; SECOND, it took FIRST as its value.
    const FIRST: &str = "--zz-first";
    const SECOND: &str = "--zz-second";

    /// The words each command's options are read after: its subcommands or kinds, each with its own
    /// parser (an option passes when one of them takes it). None: the command's own words only.
    fn leads(cmd: &str) -> &'static [&'static [&'static str]] {
        match cmd {
            "check" => &[&["run"], &["point"], &["diff"], &["wants"]],
            "look" => &[&[], &["app"], &["plugin"], &["theme"], &["page"]],
            "aur" => &[&["build"], &["ls"]],
            _ => &[&[]],
        }
    }

    /// Commands whose words, from the first one that is not an option of omabox's, are another
    /// program's (eq_split's `front`) or that refuse before they read any (clip, for an agent): no
    /// unknown option is ever said, so the probe cannot tell what they took.
    const UNSEEN: &[&str] = &["pointer", "hyprctl", "clip"];

    fn said(cmd: &str, boxes: &str, words: &[&str]) -> String {
        let run = by_name(cmd).unwrap_or_else(|| panic!("no command {cmd}"));
        let mut ctx = Ctx::new(cmd.as_bytes(), boxes.as_bytes().to_vec());
        let w: Vec<Vec<u8>> = words.iter().map(|a| a.as_bytes().to_vec()).collect();
        let vars = [
            ("OMABOX_BROKER_PEER", None),
            ("OMABOX_JAIL", None),
            ("OMABOX", None),
        ];
        let (_, s) = crate::exit::heard(|| crate::shell::with_env(&vars, || run(&mut ctx, &w)));
        s
    }

    /// Whether a refusal (said lines) is an unknown option W's.
    fn unknown(said: &str, w: &str) -> bool {
        said.contains(&format!("unknown option {w} "))
            || said.contains(&format!("unknown option {w}\n"))
    }

    /// design-10 (#530): each command's parser takes each option its table (args::cmd_opts) lists,
    /// as the table says (`=` with a value, ` ` with none), so `--opt=V`, which the front splits by
    /// the table, and `--opt V` both work. Each parser runs on `[LEAD.., OPT, FIRST, SECOND]` with a
    /// runtime dir that has no boxes: it refuses one of the two words as an unknown option (or a
    /// value, or something else about OPT) before it acts. t_unit_cli_opts checks the table against
    /// help; this checks it against the parser.
    #[test]
    fn each_parser_takes_its_tables_options() {
        let d = std::env::temp_dir().join(format!("omabox-opts-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let b = d.to_str().unwrap();
        let mut bad = Vec::new();
        let mut n = 0;
        for c in crate::args::cmd_opts_keys() {
            if UNSEEN.contains(&c) {
                continue;
            }
            let t = crate::args::cmd_opts(c.as_bytes()).unwrap();
            for lead in leads(c) {
                let w: Vec<&str> = lead.iter().copied().chain([FIRST]).collect();
                let s = said(c, b, &w);
                assert!(
                    unknown(&s, FIRST),
                    "{c} {lead:?} {FIRST}: the parser never reads it: {s}"
                );
            }
            for o in t.split_ascii_whitespace() {
                let (opt, kind) = match o.strip_suffix(['=', '?']) {
                    Some(x) => (x, &o[o.len() - 1..]),
                    None => (o, " "),
                };
                n += 1;
                let mut why = String::new();
                let ok = leads(c).iter().any(|lead| {
                    let w: Vec<&str> = lead.iter().copied().chain([opt, FIRST, SECOND]).collect();
                    let s = said(c, b, &w);
                    why = if unknown(&s, opt) {
                        "unknown".to_string()
                    } else if kind == "=" && unknown(&s, FIRST) {
                        "takes no value".to_string()
                    } else if kind == " " && !unknown(&s, FIRST) && s.contains(FIRST) {
                        // (SECOND refused, or FIRST refused as its value)
                        "takes a value".to_string()
                    } else {
                        return true;
                    };
                    why = format!("{why}: {}", s.trim_end());
                    false
                });
                if !ok {
                    bad.push(format!("{c} {o} ({why})"));
                }
            }
        }
        assert!(n > 500, "{n} options tried");
        assert!(
            bad.is_empty(),
            "the parser disagrees with its table:\n{}",
            bad.join("\n")
        );
    }
}
