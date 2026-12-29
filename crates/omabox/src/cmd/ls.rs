//! `omabox ls` (`list`, `status`): the boxes, a line each with what goes under it, or `--json` for the bar
//! widget (plugin/): one array, a single pass, with peek state. Anything else is refused (#236): a
//! -b or an unknown flag dropped here gave a script the table where it asked for JSON. Boxes in byte
//! order, the same in every locale (finding 446; bash's glob followed the locale's collation).
//! box_json, one box's line of that JSON (`up --json` prints it too), and box_orphan are here since
//! #530 design-5 (from ready.rs, as they were).

use crate::args::{unexpected, unknown_opt_hint};
use crate::boxes::{box_home_read, box_state, list_names, stray_names};
use crate::boxmeta::BoxMeta;
use crate::cat;
use crate::cmd::save::pad;
use crate::exit::{Ctx, Exit, Res, out, say};
use crate::jq::{self, Args};
use crate::mon::size_text;
use crate::select::select_box;
use crate::shell;
use crate::shellnote::shell_crashes;
use crate::teardown::owner_alive;

/// ls's per-box programs on box.json, each as bash's omabox had it.
const MONITORS_JQ: &str = ".monitors // [] | length";
const PLUGINS_JQ: &str = r#".plugins | join(",")"#;
const ADDRS_JQ: &str = r#".addrs // [] | join(" ")"#;
const RENDER_JQ: &str = ".render // empty | select($many or .fallback)";
const SOFT_APPS_JQ: &str = r#".client_render // empty | select(.software == true) | "  apps: \(.renderer | sub(" \\(.*"; "")), in software (cost measured here is software rendering'"'"'s)""#;
/// box_orphan (#220).
const ORPHAN_JQ: &str = r#"select(.mode == "headless" and (.idle // 0) == 0 and .owner == null and .agent == null
    and .starter.pid != null and .starter.start != null and (.starter.terminal | not)) | "\(.starter.pid) \(.starter.start)""#;
/// box_json: one box as `ls --json` lists it.
const BOX_JSON_JQ: &str = r#"{name: $name, mode, size, scale: (.scale // 1), created, plugins, net: (.net // "host"),
      allowed: (.allow // "" | split(",") | map(select(. != "") | tonumber)), addrs: (.addrs // []), idle: (.idle // 0),
      dir: (.dir // null), session: (.session // null), agent_id: (.agent_id // null),
      plugin_status: ((.plugin_status // {}) as $s | (.plugin_via // {}) as $v
        | reduce (.plugins // [])[] as $i ($s; .[$i] = ((.[$i] // {}) + {via: ($v[$i] // "mounted")}))), bar: (.bar // "user"), systemd: (.systemd // false), audio: (.audio // false), polkit: (.polkit // false), autoreload: (.autoreload // false), desktop: (.desktop // "omarchy"), shell_cmd: (.shell_cmd // (if $slot != "" then $slot else null end)), hyprland: (.hyprland // null), omarchy: (.omarchy // null),
      hyprland_version: (.hyprland_version // null), quickshell: (.quickshell // null), quickshell_version: (.quickshell_version // null), aquamarine: (.aquamarine // null), render: (.render // null),
      client_render: (.client_render // null),
      monitors: (.monitors // null),
      omarchy_version: (.omarchy_version // null), theme: (if $theme != "" then $theme else null end),
      starter: (.starter // null)} + (if .desk_shell then {desk_shell} else {} end) + (if .no_seed then {no_seed} else {} end) + (if .desktop == "desk" then {shell_from: (if .shell_cmd then "up --shell" elif $from != "" then $from else null end)} else {} end) + {desk_fonts: (.desk_fonts // [])} + {clean: (.clean // null), stock: (.stock // (.clean != null))} + {state: $state, hung: $hung, peeking: $peeking, keys_to_box: $keys, shell_state: $sh, shell_crashes: $crashes, orphan: $orphan} + (if $home_ram != null then {home_ram: $home_ram} else {} end) + (if .pkgs then {pkgs} else {} end)"#;
/// box_json's answer for a box.json jq cannot read.
const BOX_JSON_BARE_JQ: &str = "{name: $name, state: $state, hung: false, plugins: [], peeking: false, keys_to_box: false, orphan: false}";

/// What hung_boxes found of each box up: its Hyprland not answering within 1 s (#125, finding
/// 182), its shell hung (shell_hung, #209), or its Hyprland gone (crashed, exited, going: finding
/// 350).
#[derive(Default)]
struct Hung {
    hypr: Vec<Vec<u8>>,
    shell: Vec<Vec<u8>>,
    gone: Vec<(Vec<u8>, String)>,
}

impl Hung {
    fn hypr(&self, n: &[u8]) -> bool {
        self.hypr.iter().any(|x| x == n)
    }
    fn shell_word(&self, n: &[u8]) -> &'static str {
        if self.shell.iter().any(|x| x == n) {
            "hung"
        } else {
            "ok"
        }
    }
    fn gone(&self, n: &[u8]) -> &str {
        self.gone
            .iter()
            .find(|(x, _)| x == n)
            .map_or("", |(_, w)| w.as_str())
    }
}

/// hung_boxes: every box up (with its omabox.env: one still starting is not asked) asked at once, so
/// `ls` takes 1 s at most for them (3 s with a hung shell).
fn hung_boxes(ctx: &Ctx) -> Hung {
    let mut asks = Vec::new();
    for n in list_names(ctx, false) {
        let mut c = ctx.clone();
        c.name = n.clone();
        c.d = cat!(ctx.boxes, "/", n);
        if box_state(&c.d) != "up" || !c.at("run/omabox.env").metadata().is_ok_and(|m| m.len() > 0)
        {
            continue;
        }
        asks.push(std::thread::spawn(move || ask_one(&c)));
    }
    let mut h = Hung::default();
    for a in asks {
        match a.join() {
            Ok((n, Some(Kind::Hypr))) => h.hypr.push(n),
            Ok((n, Some(Kind::Shell))) => h.shell.push(n),
            Ok((n, Some(Kind::Gone(w)))) => h.gone.push((n, w)),
            _ => {}
        }
    }
    h
}

enum Kind {
    Hypr,
    Shell,
    Gone(String),
}

fn ask_one(c: &Ctx) -> (Vec<u8>, Option<Kind>) {
    use crate::shellnote::{shell_hung, shell_live_pid};
    let k = crate::exit::muted(|| {
        if crate::hypr::hypr_answers_in(c, "1").unwrap_or(false) {
            let hung =
                BoxMeta::load(&c.d).shell && shell_live_pid(c).is_some_and(|p| shell_hung(c, &p));
            hung.then_some(Kind::Shell)
        } else if let Some(w) = crate::hypr::hypr_gone(c) {
            Some(Kind::Gone(w))
        } else {
            Some(Kind::Hypr)
        }
    });
    (c.name.clone(), k)
}

pub fn run(ctx: &mut Ctx, args: &[Vec<u8>]) -> Res<()> {
    let cmd = String::from_utf8_lossy(&ctx.main_cmd).into_owned();
    let hint = format!("(omabox {cmd} [--json])");
    let mut as_json = false;
    for a in args {
        match a.as_slice() {
            b"--json" => as_json = true,
            b"-b" | b"--box" => {
                say(cat!(cmd, " takes no -b: it is not about one box"));
                return Err(Exit(2));
            }
            _ if a.starts_with(b"-") => return Err(unknown_opt_hint(ctx, &cmd, a, &hint)),
            _ => return Err(unexpected(ctx, cmd.as_bytes(), a, &hint)),
        }
    }
    ctx.parsed();
    // (a dir no box can be named is left out, said: #371; bash's hung_boxes ended `ls` at it, exit 2)
    for n in stray_names(ctx) {
        say(cat!(
            cmd,
            ": '",
            n,
            "' in ",
            ctx.boxes,
            " is no box's folder (no box can be named so): left out"
        ));
    }
    let hung = hung_boxes(ctx);
    if as_json {
        return json(ctx, &hung);
    }
    table(ctx, &hung)
}

/// --json: box_json of each box, as one array (`| jq -s -c .`: box_json's lines are jq's own, so
/// they are joined as they are).
fn json(ctx: &mut Ctx, hung: &Hung) -> Res<()> {
    let mut lines: Vec<Vec<u8>> = Vec::new();
    for n in list_names(ctx, false) {
        select_box(ctx, &n)?;
        let j = box_json(ctx, hung.hypr(&n), hung.shell_word(&n), hung.gone(&n));
        lines.extend(
            j.split(|&c| c == b'\n')
                .filter(|l| !l.is_empty())
                .map(<[u8]>::to_vec),
        );
    }
    out(cat!("[", lines.join(&b','), "]\n"))
}

/// Where a desk box's shell came from (#321 step 4), after its command in `ls`: ` (up --shell)`,
/// ` (from your config)`, ` (guessed: NAME, from WHAT)` (box.json shell_guess and shell_from, what
/// up found); nothing for another box, or one that has not said.
fn desk_shell_from(ctx: &Ctx, m: &BoxMeta) -> Vec<u8> {
    use crate::shellnote::{DeskSlot, desk_slot};
    use crate::upspec::Desktop;
    if Desktop::of_box(&m.desktop) != Desktop::Desk {
        return Vec::new();
    }
    if !m.shell_cmd.is_empty() {
        return b" (up --shell)".to_vec();
    }
    match desk_slot(ctx) {
        DeskSlot::Config => b" (from your config)".to_vec(),
        DeskSlot::Guess => {
            let (guess, from) = (&m.shell_guess, &m.shell_from);
            cat!(
                " (guessed",
                if guess.is_empty() { "" } else { ": " },
                crate::term::plain_cap(guess, 64),
                if from.is_empty() { "" } else { ", from " },
                crate::term::plain_cap(from, 120),
                ")"
            )
        }
        _ => Vec::new(),
    }
}

fn row(cols: [&[u8]; 8]) -> Vec<u8> {
    let w = [24, 11, 16, 7, 14, 9, 9];
    let mut o = Vec::new();
    for (c, n) in cols.iter().zip(w) {
        o.extend(pad(c, n));
        o.push(b' ');
    }
    o.extend_from_slice(cols[7]);
    o.push(b'\n');
    o
}

/// `jq -r PROG box.json 2>/dev/null` as `$(...)`, and whether jq succeeded.
fn jq_box(ctx: &Ctx, prog: &str) -> (Vec<u8>, bool) {
    let r = Args::new(&["-r", prog])
        .arg(cat!(ctx.d, "/box.json"))
        .run_file(jq::Err::Null);
    (r.text(), r.ok())
}

/// The table. IDLE: minutes since the box was last used, of its limit (it goes down when they
/// meet). SHELL (#147): running, hung, restarting or gone, and its crashes since up (+N); - for none
/// or a box not up.
fn table(ctx: &mut Ctx, hung: &Hung) -> Res<()> {
    out(row([
        b"NAME", b"MODE", b"SIZE", b"STATE", b"SHELL", b"NET", b"IDLE", b"PLUGINS",
    ]))?;
    let many = crate::render::render_nodes().len() >= 2;
    let me = crate::whose::me();
    let mut orphans: Vec<Vec<u8>> = Vec::new();
    for n in list_names(ctx, false) {
        select_box(ctx, &n)?;
        // A box going down while this lists them has no box.json any more: left out, not the end
        // of the list.
        let mut state = box_state(&ctx.d).to_string();
        if state == "up" && hung.hypr(&n) {
            state = "hung".into();
        }
        let gw = hung.gone(&n);
        if state == "up" && !gw.is_empty() {
            state = gw.to_string();
        }
        let m = BoxMeta::load(&ctx.d);
        if !m.read {
            continue;
        }
        let idle = &m.idle;
        let limit = if idle.is_empty() {
            Some(0)
        } else {
            shell::test_int(idle)
        };
        // (stat -c %Y: the file's own time, a link not followed)
        let used = ctx
            .at("used")
            .symlink_metadata()
            .ok()
            .and_then(|m| m.modified().ok());
        let idle_col: Vec<u8> = match (limit, used) {
            (Some(l), Some(u)) if l > 0 => {
                let now = std::time::SystemTime::now();
                let secs = |t: std::time::SystemTime| match t.duration_since(std::time::UNIX_EPOCH)
                {
                    Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
                    Err(e) => -i64::try_from(e.duration().as_secs()).unwrap_or(i64::MAX),
                };
                let m = secs(now).saturating_sub(secs(u)) / 60;
                format!("{m}m/{}", crate::num::human_duration(l)).into_bytes()
            }
            _ if (state == "up" || state == "hung") && box_orphan(ctx) => {
                orphans.push(ctx.name.clone());
                b"orphan".to_vec()
            }
            _ => b"never".to_vec(),
        };
        let mut sh = b"-".to_vec();
        if state == "up" && m.shell {
            sh = crate::shellnote::shell_state_given(ctx, hung.shell_word(&n))
                .as_bytes()
                .to_vec();
            let c = crate::shellnote::shell_crashes(ctx);
            if c != 0 {
                sh.extend(format!("+{c}").bytes());
            }
        }
        let nm = match jq_box(ctx, MONITORS_JQ) {
            (v, true) => v,
            _ => b"0".to_vec(),
        };
        let size =
            if shell::test_int(if nm.is_empty() { b"0" } else { &nm }).is_some_and(|m| m <= 1) {
                size_text(&m.size, m.scale_or_1())
            } else {
                cat!(nm, " monitors")
            };
        out(row([
            &ctx.name,
            &m.mode,
            &size,
            state.as_bytes(),
            &sh,
            &m.net,
            &idle_col,
            &jq_box(ctx, PLUGINS_JQ).0,
        ]))?;
        // Its --addr addresses (#229), under its line: an isolated box with more than a loopback.
        let (al, ok) = jq_box(ctx, ADDRS_JQ);
        if ok && !al.is_empty() {
            out(cat!("  addresses: ", al, " (on its loopback)\n"))?;
        }
        // A RAM HOME (#520), under its line: what it holds of its cap (a HOME on disk says nothing).
        if let Some((size, used)) = crate::homeram::usage(&ctx.name, &ctx.d) {
            let line = match used {
                Some(u) => cat!(
                    "  home: RAM, ",
                    crate::homeram::human(u),
                    " of ",
                    crate::homeram::human(size),
                    " used, gone on down (",
                    crate::homeram::home(&ctx.name),
                    ")\n"
                ),
                None => cat!(
                    "  home: RAM (its holder is gone; omabox down ",
                    ctx.name,
                    " clears it)\n"
                ),
            };
            out(line)?;
        }
        // A box whose desktop is not Omarchy's (#247), under its line: an Omarchy box's rows as before.
        let desktop = &m.desktop;
        if crate::upspec::Desktop::of_box(desktop) != crate::upspec::Desktop::Omarchy {
            // ...with its shell's command (`up --shell CMD`), one line, control characters shown; a
            // desk box's (#321 step 4) what its slot runs, and where it came from.
            let cmd = crate::shellnote::slot_cmd(ctx);
            let shell = if cmd.is_empty() {
                Vec::new()
            } else {
                let one: Vec<u8> = cmd
                    .iter()
                    .map(|&c| if c == b'\n' { b' ' } else { c })
                    .collect();
                cat!(
                    ", shell: ",
                    crate::term::plain_cap(&one, 200),
                    desk_shell_from(ctx, &m)
                )
            };
            out(cat!("  desktop: ", desktop, shell, "\n"))?;
        }
        // A box on a Hyprland build of its own (finding 116), and one whose shell runs a Quickshell
        // build (finding 358), under its line: never taken for a stock one.
        for (b, v, label) in [
            (&m.hyprland, &m.hyprland_version, "Hyprland"),
            (&m.quickshell, &m.quickshell_version, "Quickshell"),
        ] {
            if !b.is_empty() {
                let v = if v.is_empty() {
                    Vec::new()
                } else {
                    cat!(" (", v, ")")
                };
                out(cat!("  ", label, ": ", b, v, "\n"))?;
            }
        }
        // keys-to-box (finding 117), when on: SUPER keys follow focus into it.
        if ctx.at("keys-to-box").is_file() {
            out(
                "  keys-to-box: on (SUPER keys go to it while its window has focus and the pointer)\n",
            )?;
        }
        // Its GPU (#118), on a machine with more than one, or when it is a fallback (finding 237).
        let r = Args::new(&["-c"])
            .kv("--argjson", "many", if many { "true" } else { "false" })
            .arg(RENDER_JQ)
            .arg(cat!(ctx.d, "/box.json"))
            .run_file(jq::Err::Null);
        let rt = if r.ok() { r.text() } else { Vec::new() };
        if !rt.is_empty() {
            let l = jq::jq(
                &["-r", crate::jqprog::RENDER_LINE_JQ],
                Some(&rt),
                jq::Err::Inherit,
            );
            out(cat!("  ", l.out))?;
            if !l.ok() {
                out("\n")?;
            }
        }
        // Apps on a software renderer (#204, up's probe): their cost is not the GPU's.
        let soft = soft_apps_prog();
        let s = Args::new(&["-r", &soft])
            .arg(cat!(ctx.d, "/box.json"))
            .run_file(jq::Err::Null);
        out(&s.out)?;
        // Who started it and who used it last (#295), last under it.
        if let Some(l) = crate::whose::ls_line(&ctx.d, &me) {
            out(l)?;
        }
    }
    // Orphans (#220), on stderr: what the IDLE column's word means, and what takes them down.
    if !orphans.is_empty() {
        say(cat!(
            "orphan: ",
            orphans.join(&b' '),
            " (no idle limit, and what started it is gone; nothing takes it down by itself: omabox down --orphans does)"
        ));
    }
    Ok(())
}

/// SOFT_APPS_JQ as jq gets it: the shell's `'"'"'` is a quote.
fn soft_apps_prog() -> String {
    SOFT_APPS_JQ.replace(r#"'"'"'"#, "'")
}

/// box_theme: the box's theme name (its theme.name's first line), empty when the file is not one to
/// read or the name not a plain one (finding 159).
pub fn box_theme(ctx: &Ctx) -> Vec<u8> {
    box_home_read(&ctx.d, ".local/state/omarchy/current/theme.name", 4096)
        .map(|t| theme_line(&t))
        .unwrap_or_default()
}

/// `IFS= read -r -n 65` then `^[A-Za-z0-9 ._-]{1,64}$` (ASCII, finding 445): the first line's name.
fn theme_line(t: &[u8]) -> Vec<u8> {
    // (read drops NUL bytes; -n 65 stops after 65 characters, past what a name may be)
    let l: Vec<u8> = t
        .split(|&c| c == b'\n')
        .next()
        .unwrap_or_default()
        .iter()
        .copied()
        .filter(|&c| c != 0)
        .take(65)
        .collect();
    let ok = (1..=64).contains(&l.len())
        && l.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b' ' | b'.' | b'_' | b'-'));
    if ok { l } else { Vec::new() }
}

/// box_orphan (#220): the selected box, up, is headless with no idle limit and no owner or agent,
/// started by a process up recorded (not a person at a terminal) that is gone.
pub fn box_orphan(ctx: &Ctx) -> bool {
    let s = Args::new(&["-r", ORPHAN_JQ])
        .arg(cat!(ctx.d, "/box.json"))
        .run_file(jq::Err::Null);
    let s = s.text();
    if s.is_empty() {
        return false;
    }
    let (pid, start) = match s.iter().position(|&c| c == b' ') {
        Some(i) => (&s[..i], &s[i + 1..]),
        None => (&s[..], &s[..]),
    };
    !owner_alive(pid, start)
}

/// box_json [HUNG [SHELL [GONE]]]: the selected box as one line of JSON, as `ls --json` lists it and
/// `up --json` prints it (its newline too). HUNG: hung_boxes named it; SHELL: shell_state's hung or
/// ok when asked already ("" asks); GONE: a Hyprland gone (crashed, exited, going: finding 350), its
/// state.
pub fn box_json(ctx: &Ctx, hung: bool, shell_given: &str, gone: &str) -> Vec<u8> {
    let mut state = box_state(&ctx.d).to_string();
    let mut hung = hung;
    if !gone.is_empty() && state == "up" {
        state = gone.to_string();
        hung = false;
    }
    let peeking = crate::marks::peek_open(ctx);
    let keys = ctx.at("keys-to-box").is_file();
    let theme = box_theme(ctx);
    let (sh, crashes) = if state == "up" {
        (
            crate::shellnote::shell_state_given(ctx, shell_given),
            shell_crashes(ctx),
        )
    } else {
        ("none", 0)
    };
    let orphan = state == "up" && box_orphan(ctx);
    // A desk box's slot (#321, finding 709): its shell_cmd is what the slot runs (the box's own file,
    // shown as `ls` shows it), and shell_from where it came from: config, guess or none.
    let m = crate::boxmeta::BoxMeta::load(&ctx.d);
    let (slot, from) = if m.shell_cmd.is_empty() && crate::boxes::slot_shell_of(&m) {
        use crate::shellnote::{DeskSlot, desk_slot};
        let from = match desk_slot(ctx) {
            DeskSlot::Config => "config",
            DeskSlot::Guess => "guess",
            DeskSlot::None | DeskSlot::Missing => "none",
            DeskSlot::Unsaid => "",
        };
        (crate::shellnote::slot_cmd(ctx), from)
    } else {
        (Vec::new(), "")
    };
    let tf = |b: bool| if b { "true" } else { "false" };
    // A RAM HOME (#520): its cap, what it holds (null when its tmpfs cannot be reached) and where.
    let home_ram = match crate::homeram::usage(&ctx.name, &ctx.d) {
        Some((size, used)) => serde_json::json!({
            "size": size,
            "used": used,
            "path": String::from_utf8_lossy(&crate::homeram::home(&ctx.name)),
        })
        .to_string(),
        None => "null".to_string(),
    };
    let j = Args::new(&["-c"])
        .kv("--argjson", "home_ram", home_ram)
        .kv("--arg", "name", &ctx.name)
        .kv("--arg", "slot", &slot)
        .kv("--arg", "from", from)
        .kv("--arg", "state", &state)
        .kv("--argjson", "peeking", tf(peeking))
        .kv("--argjson", "keys", tf(keys))
        .kv("--arg", "theme", &theme)
        .kv("--argjson", "hung", tf(hung))
        .kv("--arg", "sh", sh)
        .kv("--argjson", "crashes", crashes.to_string())
        .kv("--argjson", "orphan", tf(orphan))
        .arg(BOX_JSON_JQ)
        .arg(cat!(ctx.d, "/box.json"))
        .run_file(jq::Err::Null);
    if j.ok() {
        return j.out;
    }
    Args::new(&["-nc"])
        .kv("--arg", "name", &ctx.name)
        .kv("--arg", "state", &state)
        .arg(BOX_JSON_BARE_JQ)
        .run(None, jq::Err::Inherit)
        .out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_box_json() {
        let ctx = Ctx {
            name: b"b".to_vec(),
            d: b"/nonexistent/omabox/b".to_vec(),
            ..Ctx::new(b"up", b"/nonexistent/omabox".to_vec())
        };
        assert_eq!(
            box_json(&ctx, false, "", ""),
            b"{\"name\":\"b\",\"state\":\"dead\",\"hung\":false,\"plugins\":[],\"peeking\":false,\"keys_to_box\":false,\"orphan\":false}\n"
        );
    }

    #[test]
    fn theme_names() {
        assert_eq!(theme_line(b"Tokyo Night\nx"), b"Tokyo Night");
        assert_eq!(theme_line(b"caf\xc3\xa9"), b"");
        assert_eq!(theme_line(&[b'a'; 65]), b"");
        assert_eq!(theme_line(&[b'a'; 64]), vec![b'a'; 64]);
        assert_eq!(theme_line(b"a\0b"), b"ab");
    }

    #[test]
    fn soft_apps_prog_whole() {
        assert!(soft_apps_prog().ends_with("rendering's)\""));
    }

    #[test]
    fn rows_padded_as_printf() {
        let r = row([
            b"b",
            b"headless",
            b"1x1",
            b"up",
            b"-",
            b"host",
            b"never",
            b"p,q",
        ]);
        assert_eq!(
            r,
            b"b                        headless    1x1              up      -              host      never     p,q\n"
        );
    }
}
