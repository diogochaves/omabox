//! The box's Omarchy shell's Do Not Disturb and dock (#309, finding 611): what `dnd`, `dock`,
//! `up --dnd` and `up --no-dock` ask the box's own shell over its IPC (`omarchy-shell`, run inside
//! the box: never the host's shell), and whether the dock takes input where a window is.
//!
//! Do Not Disturb is the notifications service's `setDnd`/`isDnd` on Omarchy 4.0 and 4.5 alike. The
//! dock came with 4.5: a top layer `omarchy-dock` along a screen edge, mapped on every workspace,
//! shown (its icons taking input) only on a floating one with no fullscreen window; elsewhere its
//! input mask is empty. Floating is not a Hyprland layout: Omarchy keeps each workspace's mode in
//! `~/.local/state/omarchy/workspace-layouts/N.lua` (`mode = "floating"`), a default for the rest in
//! `default.lua`, as `omarchy-hyprland-workspace-layout-current` reads them.
//!
//! Omarchy 4.6 (#507) shows the dock on every workspace: gone only when shell.json's `dock.visibility`
//! is `off` or a fullscreen window covers it; tucked away (input only on a strip along its edge, until
//! the pointer reaches it) when that is `hidden`, a window is maximised, or (`first-app`, the default)
//! the workspace has a window; else shown, input on its icons. Told apart by its DockWindow.qml.

use crate::boxes::box_home_read;
use crate::boxmeta::BoxMeta;
use crate::cat;
use crate::exec::{ExecOpts, Redir, box_exec, pipe, read_all};
use crate::exit::{Ctx, Res};
use crate::jq::{self, Args};
use crate::shell::strip_nl;
use std::os::fd::AsRawFd;

/// The dock's layer namespace and plugin id on Omarchy 4.5.
pub const DOCK_NS: &str = "omarchy-dock";
pub const DOCK_ID: &str = "omarchy.dock";
/// The notifications' layer namespace (Omarchy 4.0 and 4.5).
pub const NOTIFICATIONS_NS: &str = "omarchy-notifications";

/// The Omarchy tree the box runs: its --omarchy DIR, else the installed one.
pub fn tree(ctx: &Ctx) -> Vec<u8> {
    let t = BoxMeta::load(&ctx.d).omarchy;
    if t.is_empty() {
        b"/usr/share/omarchy".to_vec()
    } else {
        t
    }
}

/// Whether the tree TREE has the dock (Omarchy 4.5 and later).
pub fn tree_has_dock(tree: &[u8]) -> bool {
    crate::shell::path(&cat!(tree, "/shell/plugins/dock/manifest.json")).is_file()
}

/// Whether the tree TREE's notifications answer `setDnd` (Omarchy 4.0 and later).
pub fn tree_has_dnd(tree: &[u8]) -> bool {
    std::fs::read(crate::shell::path(&cat!(
        tree,
        "/shell/plugins/notifications/Service.qml"
    )))
    .is_ok_and(|t| {
        let n: &[u8] = b"function setDnd(";
        t.windows(n.len()).any(|w| w == n)
    })
}

/// A box without Omarchy's shell (`up --no-shell`, or a plain box's, #247) has nothing to ask: CMD's
/// refusal.
pub fn need_shell(ctx: &Ctx, cmd: &str) -> Res<()> {
    plain_refuse(ctx, cmd, "it has no Omarchy shell to ask")?;
    if !BoxMeta::load(&ctx.d).shell {
        return Err(ctx.die(cat!(
            cmd,
            ": box '",
            ctx.name,
            "' runs no Omarchy shell (up --no-shell): it has no notifications nor dock"
        )));
    }
    Ok(())
}

/// A plain box (`up --desktop plain`, #247) has nothing of Omarchy's: CMD's refusal, saying WHAT it
/// lacks. Any other box: Ok.
pub fn plain_refuse(ctx: &Ctx, cmd: &str, what: &str) -> Res<()> {
    if crate::boxes::plain_like(&ctx.d) {
        return Err(ctx.die(cat!(
            cmd,
            ": box '",
            ctx.name,
            "' runs plain (up --desktop plain): ",
            what
        )));
    }
    Ok(())
}

/// `omarchy-shell TARGET METHOD ARG...` in the box, 5 s at most: Ok(its answer, one line) when it
/// answered, Err(what it said, or why it did not) when not.
pub fn ipc(ctx: &mut Ctx, words: &[&[u8]]) -> Result<Vec<u8>, Vec<u8>> {
    let mut argv: Vec<Vec<u8>> = vec![
        b"/usr/bin/sh".to_vec(),
        b"-c".to_vec(),
        b"exec timeout 5 omarchy-shell \"$@\" 2>&1".to_vec(),
        b"sh".to_vec(),
    ];
    argv.extend(words.iter().map(|w| w.to_vec()));
    let (r, wr) = pipe().map_err(|e| crate::shots::why(&e).into_bytes())?;
    let reader = std::thread::spawn(move || read_all(r, Some(65_536)));
    let rc = {
        let _e = Redir::null(2);
        box_exec(
            ctx,
            &argv,
            ExecOpts {
                stdin_null: true,
                stdout: Some(wr.as_raw_fd()),
                ..ExecOpts::default()
            },
        )
    };
    drop(wr);
    ipc_answer(rc.ok(), &reader.join().unwrap_or_default())
}

/// What ipc makes of omarchy-shell's status (None: the box went down) and what it said, plain: the
/// box's shell (or whatever answers in its place) says it, and it reaches the terminal (S7).
fn ipc_answer(rc: Option<i32>, said: &[u8]) -> Result<Vec<u8>, Vec<u8>> {
    let said = crate::term::plain(&strip_nl(said));
    match rc {
        Some(0) => Ok(said),
        Some(124) => Err(b"its shell did not answer in 5 s".to_vec()),
        Some(_) if said.is_empty() => Err(b"its shell did not answer".to_vec()),
        Some(_) => Err(said),
        None => Err(b"the box went down".to_vec()),
    }
}

/// CMD's refusal of a box whose Omarchy lacks what WHAT names (the dock before 4.5).
fn lacks(ctx: &Ctx, cmd: &str, what: &str, since: &str) -> crate::exit::Exit {
    ctx.die(cat!(
        cmd,
        ": box '",
        ctx.name,
        "' runs an Omarchy with no ",
        what,
        " (",
        tree(ctx),
        "; ",
        since,
        ")"
    ))
}

/// The box's shell can be asked about Do Not Disturb: it runs one, and its Omarchy has it.
pub fn need_dnd(ctx: &Ctx, cmd: &str) -> Res<()> {
    need_shell(ctx, cmd)?;
    if !tree_has_dnd(&tree(ctx)) {
        return Err(lacks(
            ctx,
            cmd,
            "Do Not Disturb to set",
            "its notifications answer no setDnd",
        ));
    }
    Ok(())
}

/// The box's shell can be asked about the dock: it runs one, and its Omarchy has a dock.
pub fn need_dock(ctx: &Ctx, cmd: &str) -> Res<()> {
    need_shell(ctx, cmd)?;
    if !tree_has_dock(&tree(ctx)) {
        return Err(lacks(ctx, cmd, "dock", "Omarchy 4.5 brought it"));
    }
    Ok(())
}

/// ipc's answer, or CMD's death with what the shell said.
fn ask(ctx: &mut Ctx, cmd: &str, words: &[&[u8]]) -> Res<Vec<u8>> {
    ipc(ctx, words).map_err(|why| {
        ctx.die(cat!(
            cmd,
            ": box '",
            ctx.name,
            "': omarchy-shell ",
            words.join(&b' '),
            ": ",
            why
        ))
    })
}

/// Whether Do Not Disturb is on in the box: "on" or "off", as its shell says.
pub fn dnd_state(ctx: &mut Ctx, cmd: &str) -> Res<Vec<u8>> {
    ask(ctx, cmd, &[b"notifications", b"isDnd"])
}

/// Do Not Disturb on or off in the box, checked by its shell's answer.
pub fn dnd_set(ctx: &mut Ctx, cmd: &str, on: bool) -> Res<()> {
    let want: &[u8] = if on { b"on" } else { b"off" };
    let got = ask(ctx, cmd, &[b"notifications", b"setDnd", want])?;
    if got != want {
        return Err(ctx.die(cat!(
            cmd,
            ": box '",
            ctx.name,
            "': its shell answered ",
            got,
            " to Do Not Disturb ",
            want
        )));
    }
    Ok(())
}

/// The toasts on the box's screen dismissed (into its history, as a click on each would): how
/// many there were, when its shell counts them (4.5).
pub fn toasts_clear(ctx: &mut Ctx, cmd: &str) -> Res<Option<i64>> {
    let n = ipc(ctx, &[b"notifications", b"count"])
        .ok()
        .and_then(|c| crate::shell::dec(&c));
    let got = ask(ctx, cmd, &[b"notifications", b"dismissAll"])?;
    if got != b"ok" {
        return Err(ctx.die(cat!(
            cmd,
            ": box '",
            ctx.name,
            "': its shell answered ",
            got,
            " to dismissAll"
        )));
    }
    Ok(n)
}

/// The dock's service on or off in the box (its shell.json's disabledPlugins, written by its own
/// shell), checked by its shell's answer.
pub fn dock_set(ctx: &mut Ctx, cmd: &str, on: bool) -> Res<()> {
    let v: &[u8] = if on { b"true" } else { b"false" };
    let got = ask(
        ctx,
        cmd,
        &[b"shell", b"setPluginEnabled", DOCK_ID.as_bytes(), v],
    )?;
    if got != b"ok" {
        return Err(ctx.die(cat!(
            cmd,
            ": box '",
            ctx.name,
            "': its shell answered ",
            got,
            " to turning the dock ",
            if on { "on" } else { "off" }
        )));
    }
    Ok(())
}

/// Whether the dock's service is enabled in the box, as its shell.json says (a disabled one is in
/// disabledPlugins; the shell enables a first-party service by default).
pub fn dock_enabled(ctx: &Ctx) -> bool {
    let Some(t) = box_home_read(&ctx.d, ".config/omarchy/shell.json", crate::boxes::READ_CAP)
    else {
        return true;
    };
    let r = Args::new(&["-e"])
        .kv("--arg", "id", DOCK_ID)
        .arg(r#"(.disabledPlugins // []) | index([$id]) | not"#)
        .run(Some(&t), jq::Err::Null);
    r.rc != 1
}

/// The mode Omarchy keeps for workspace ID in the box's HOME ("floating", "dwindle", ...), or
/// nothing when it keeps none (the workspace follows Hyprland's layout, never floating).
pub fn ws_mode(ctx: &Ctx, id: i64) -> Vec<u8> {
    let read = |f: &str, key: &str| -> Vec<u8> {
        let Some(text) = box_home_read(
            &ctx.d,
            &format!(".local/state/omarchy/workspace-layouts/{f}"),
            crate::boxes::READ_CAP,
        ) else {
            return Vec::new();
        };
        let lead = format!("{key} = \"");
        for l in text.split(|&c| c == b'\n') {
            if let Some(i) = l.windows(lead.len()).position(|w| w == lead.as_bytes()) {
                let rest = &l[i + lead.len()..];
                let n = rest.iter().take_while(|c| c.is_ascii_lowercase()).count();
                if rest.get(n) == Some(&b'"') && n > 0 {
                    return rest[..n].to_vec();
                }
            }
        }
        Vec::new()
    };
    if id < 1 {
        return Vec::new();
    }
    let own = read(&format!("{id}.lua"), "mode");
    if !own.is_empty() {
        return own;
    }
    read("default.lua", "default")
}

/// The tree TREE's dock is Omarchy 4.6's, on every workspace (#507): its DockWindow.qml has `present`.
pub fn dock_everywhere(tree: &[u8]) -> bool {
    std::fs::read(crate::shell::path(&cat!(
        tree,
        "/shell/plugins/dock/DockWindow.qml"
    )))
    .is_ok_and(|t| crate::exit::contains(&t, b"readonly property bool present:"))
}

/// The box's dock `visibility` as Omarchy 4.6's DockModel.normalizeVisibility makes it of its
/// shell.json: always, first-app, hidden or off; an old `autohide: true` is hidden; else first-app.
pub fn dock_visibility(ctx: &Ctx) -> Vec<u8> {
    let cfg = box_home_read(&ctx.d, ".config/omarchy/shell.json", crate::boxes::READ_CAP)
        .unwrap_or_default();
    let v = jq::jq(
        &[
            "-r",
            r#"(.dock // {} | objects) as $d | ($d.visibility // "" | tostring | ascii_downcase | ltrimstr(" ") | rtrimstr(" ")) as $v
            | if ($v | IN("always","first-app","hidden","off")) then $v elif $d.autohide == true then "hidden" else "first-app" end"#,
        ],
        Some(&cfg),
        jq::Err::Null,
    );
    let t = strip_nl(&v.text());
    if v.ok() && !t.is_empty() {
        t
    } else {
        b"first-app".to_vec()
    }
}

/// The monitors (by name) of MONITORS (`hyprctl -j monitors`) whose dock is hidden: their active
/// workspace is not floating, so the dock there takes no input. A fullscreen window hides it too,
/// which WIN_JQ already knows (it drops top layers behind one). On Omarchy 4.6 (#507) only a dock set
/// `off` takes none; a tucked one still takes input on its edge strip.
pub fn dock_hidden_on(ctx: &Ctx, monitors: &[u8]) -> Vec<Vec<u8>> {
    if dock_everywhere(&tree(ctx)) {
        if dock_visibility(ctx) != b"off" {
            return Vec::new();
        }
        let r = jq::jq(&["-r", ".[]?.name"], Some(monitors), jq::Err::Null);
        return r
            .text()
            .split(|&c| c == b'\n')
            .filter(|l| !l.is_empty())
            .map(<[u8]>::to_vec)
            .collect();
    }
    let r = jq::jq(
        &["-r", ".[]? | \"\\(.activeWorkspace.id // 0) \\(.name)\""],
        Some(monitors),
        jq::Err::Null,
    );
    let mut hidden = Vec::new();
    if !r.ok() {
        return hidden;
    }
    for l in r.text().split(|&c| c == b'\n') {
        let Some(i) = l.iter().position(|&c| c == b' ') else {
            continue;
        };
        let id = crate::shell::dec(&l[..i]).unwrap_or(0);
        if ws_mode(ctx, id) != b"floating" {
            hidden.push(l[i + 1..].to_vec());
        }
    }
    hidden
}

/// LAYERS (`hyprctl -j layers`) without the dock on the monitors HIDDEN names: there it takes no
/// input, so no window is under it. LAYERS as it is when jq cannot read it.
pub fn drop_docks(layers: &[u8], hidden: &[Vec<u8>]) -> Vec<u8> {
    if hidden.is_empty() {
        return layers.to_vec();
    }
    drop_layers(layers, DOCK_NS, Some(hidden))
}

/// LAYERS without the layers of namespace NS on the monitors ON names (on every one: None). LAYERS
/// as it is when jq cannot read it.
fn drop_layers(layers: &[u8], ns: &str, on: Option<&[Vec<u8>]>) -> Vec<u8> {
    let names: Vec<String> = on
        .unwrap_or_default()
        .iter()
        .map(|h| crate::json::quote(&String::from_utf8_lossy(h)))
        .collect();
    let r = Args::new(&["-c"])
        .kv("--argjson", "h", format!("[{}]", names.join(",")).as_bytes())
        .kv("--argjson", "all", if on.is_none() { "true" } else { "false" })
        .kv("--arg", "ns", ns)
        .arg(
            r#"if type != "object" then . else with_entries(
                 if ($all or (.key as $k | $h | index([$k]))) and (.value | type) == "object"
                    and (.value.levels | type) == "object"
                 then .value.levels |= map_values(if type == "array" then map(select(.namespace != $ns)) else . end)
                 else . end) end"#,
        )
        .run(Some(layers), jq::Err::Null);
    if r.ok() && !r.text().is_empty() {
        strip_nl(&r.text())
    } else {
        layers.to_vec()
    }
}

/// Whether the box's shell shows no toast: its notifications count none (#431). Omarchy 4.5 keeps
/// their layer mapped while idle, a column the screen's height with an empty input mask; its
/// `live.json` leaves out a transient toast, so the shell is asked. False when that cannot tell (no
/// Omarchy shell; 4.0's, which counts none: its layer goes with its last toast; no answer).
fn no_toasts(ctx: &Ctx) -> bool {
    if !BoxMeta::load(&ctx.d).shell {
        return false;
    }
    let mut c = ctx.clone();
    c.pass.clear();
    c.envkv.clear();
    ipc(&mut c, &[b"notifications", b"count"]).is_ok_and(|n| n == b"0")
}

/// Whether JSON (hyprctl's layers, or a snapshot holding them) names namespace NS.
fn has(json: &[u8], ns: &str) -> bool {
    let quoted = cat!("\"", ns, "\"");
    json.windows(quoted.len()).any(|w| w == quoted.as_slice())
}

/// Whether JSON lists the notifications layer while the box's shell shows no toast: that layer
/// takes no input then (#431). The shell asked only when the layer is there.
pub fn toasts_idle(ctx: &Ctx, json: &[u8]) -> bool {
    has(json, NOTIFICATIONS_NS) && no_toasts(ctx)
}

/// `hyprctl -j layers` for what a window's input meets (windows, click/scroll/drag/pointer
/// --window): a hidden dock taken out (#309), and the notifications while they show no toast
/// (#431). The monitors and the box's files are read only when a dock is there, the shell asked
/// only when the notifications are.
pub fn input_layers(ctx: &Ctx) -> Res<Vec<u8>> {
    let mut lys = strip_nl(&crate::hypr::hypr_json(ctx, &["layers"])?);
    if toasts_idle(ctx, &lys) {
        lys = drop_layers(&lys, NOTIFICATIONS_NS, None);
    }
    if !has(&lys, DOCK_NS) {
        return Ok(lys);
    }
    let m = strip_nl(&crate::hypr::hypr_json(ctx, &["monitors"])?);
    Ok(drop_docks(&lys, &dock_hidden_on(ctx, &m)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // What the box's shell says is the box's: plain on the terminal, answer or refusal (S7).
    #[test]
    fn ipc_answer_is_plain() {
        assert_eq!(ipc_answer(Some(0), b"on\n"), Ok(b"on".to_vec()));
        assert_eq!(
            ipc_answer(Some(0), b"\x1b]0;x\x07on"),
            Ok(b"?]0;x?on".to_vec())
        );
        assert_eq!(
            ipc_answer(Some(1), b"no \x1b[2Jway"),
            Err(b"no ?[2Jway".to_vec())
        );
        assert_eq!(ipc_answer(None, b""), Err(b"the box went down".to_vec()));
    }

    #[test]
    fn hidden_dock_dropped_from_its_monitor_only() {
        let l = br#"{"A":{"levels":{"0":[],"2":[{"namespace":"omarchy-dock","x":0},{"namespace":"other"}]}},"B":{"levels":{"2":[{"namespace":"omarchy-dock"}]}}}"#;
        let out = drop_docks(l, &[b"A".to_vec()]);
        let s = String::from_utf8(out).unwrap();
        assert_eq!(
            s,
            r#"{"A":{"levels":{"0":[],"2":[{"namespace":"other"}]}},"B":{"levels":{"2":[{"namespace":"omarchy-dock"}]}}}"#
        );
        assert_eq!(drop_docks(l, &[]), l.to_vec());
        // The notifications showing no toast: from every monitor (#431).
        let n = br#"{"A":{"levels":{"3":[{"namespace":"omarchy-notifications"},{"namespace":"osd"}]}},"B":{"levels":{"3":[{"namespace":"omarchy-notifications"}]}}}"#;
        assert_eq!(
            String::from_utf8(drop_layers(n, NOTIFICATIONS_NS, None)).unwrap(),
            r#"{"A":{"levels":{"3":[{"namespace":"osd"}]}},"B":{"levels":{"3":[]}}}"#
        );
        assert_eq!(
            drop_docks(b"not json", &[b"A".to_vec()]),
            b"not json".to_vec()
        );
    }
}
