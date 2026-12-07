//! The commands ported from bin/omabox, one module each.

pub mod audio;
pub mod brief;
pub mod broker;
pub mod calibrate;
pub mod check;
pub mod click;
pub mod clip;
pub mod config;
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
pub mod shot;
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
        "find" => Some(find::run),
        "pixel" => Some(pixel::run),
        "keys" => Some(keys::run),
        "click" => Some(click::run),
        "scroll" => Some(click::scroll),
        "pointer" => Some(pointer::run),
        "drag" => Some(drag::run),
        "shot" | "screenshot" => Some(shot::run),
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
        "ls" | "list" => Some(ls::run),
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
        "doctor" => Some(doctor::run),
        "reload" => Some(reload::run),
        "restart-shell" => Some(restart_shell::run),
        "help" | "-h" | "--help" => Some(|_, a| crate::help::run(a)),
        _ => None,
    }
}

