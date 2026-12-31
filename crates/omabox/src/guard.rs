//! The agent guard (findings 65-67): agents' shell commands get a display that does not exist, so a
//! window, hyprctl or grim outside a box fails instead of reaching the desktop. What `guard on`
//! writes, byte for byte as bin/omabox's GUARD_* expand (share/guard/hook-version hashes it, and the
//! suite checks the stamps): Claude Code's SessionStart hook, Codex's marked config block and its hook.
//! See bin/omabox's comments on GUARD_ENV and GUARD_HOOK for what each part is for.

use crate::cat;
use crate::shell;

/// The guard's display and signature: a name with no socket behind it.
pub const GUARD: &str = "omabox-guard";

/// Whether PATH (as given) puts a guard's stand-ins first-come: a `*/share/guard` folder on it, as the
/// guard's hooks and `guard exec` do. There `omarchy-theme-set` by name is the guard's, which refuses.
pub fn guarded_path(path: &[u8]) -> bool {
    path.split(|&c| c == b':')
        .any(|d| d.ends_with(b"/share/guard") || d.ends_with(b"/share/guard/"))
}

/// The command that sets the user's first Omarchy theme, as doctor and up advise it (finding 130):
/// under the guard through `omabox host --`, since the guard's stand-in refuses it plain (round-2
/// review, finding 757).
pub fn theme_set_advice(guarded: bool) -> &'static str {
    if guarded {
        "omabox host -- omarchy-theme-set \"Tokyo Night\" (the guard refuses it plain; only when the user asked)"
    } else {
        "omarchy-theme-set \"Tokyo Night\""
    }
}

/// theme_set_advice for this process's PATH.
pub fn theme_set_here() -> &'static str {
    theme_set_advice(guarded_path(&shell::env_or_empty("PATH")))
}

/// What `guard on` adds to and takes from a JSON hooks file (Claude Code's settings, Codex's
/// hooks.json), as bin/omabox's GUARD_JQ; each use appends its own program. Ours are the hooks
/// whose command names the guard: the SessionStart one, and Claude Code's PreToolUse one on Bash
/// (#502, Guard::agent_hook), each taken out of its event alone.
pub const GUARD_JQ: &str = r#"def ours: (.command? // "") | contains($g);
  def strip1($e): if any(.hooks[$e][]?.hooks[]?; ours) then
      .hooks[$e] |= map(if any(.hooks[]?; ours) then (.hooks |= map(select(ours | not))) | select(.hooks != []) else . end)
      | if .hooks[$e] == [] then del(.hooks[$e]) else . end
      | if .hooks == {} then del(.hooks) else . end
    else . end;
  def strip: strip1("SessionStart") | strip1("PreToolUse");"#;
/// guard_hooks' state, on and off, after GUARD_JQ: on when the SessionStart hook is $c and the
/// PreToolUse one $p (none when $p is empty: Codex's).
pub const STATE_JQ: &str = r#"
        [.hooks.SessionStart[]?.hooks[]? | select(ours)] as $s | [.hooks.PreToolUse[]?.hooks[]? | select(ours)] as $t
        | if $s == [] and $t == [] then "off"
          elif $s != [] and all($s[]; .command == $c) and (if $p == "" then $t == [] else $t != [] and all($t[]; .command == $p) end) then "on"
          else "outdated" end"#;
pub const ON_JQ: &str = r#" strip | .hooks.SessionStart += [{hooks: [{type: "command", command: $c}]}]
        | if $p == "" then . else .hooks.PreToolUse += [{matcher: "Bash", hooks: [{type: "command", command: $p}]}] end"#;
pub const OFF_JQ: &str = " strip";
/// guard_claude's: the commands of our hooks, for the guard dirs they name.
pub const COMMANDS_JQ: &str = ".hooks.SessionStart[]?.hooks[]? | select(ours) | .command";

/// guard_codex's TOML editing, run by the system's python (#152): verbatim from bin/omabox.
pub const CODEX_PY: &str = include_str!("guard_codex.py");

/// The note when the installed omabox gives none: only what does not change, as it is in the hook.
const SHORT: &str = "omabox guard: shell commands here have no display (WAYLAND_DISPLAY=omabox-guard). GUI work goes through omabox (load the omabox skill). Never point WAYLAND_DISPLAY, DISPLAY or HYPRLAND_INSTANCE_SIGNATURE back at the real session.";
/// Claude Code's hook without a CLAUDE_ENV_FILE.
const OFF: &str = "omabox guard: NOT applied (no CLAUDE_ENV_FILE): shell commands here reach the real desktop; do GUI work in omabox anyway";
/// An outdated hook, to the agent and to the user.
const STALE: &str = "omabox guard: this hook is outdated (omabox changed it): tell the user to run omabox guard on to renew it";
const STALE_USER: &str = "omabox: your agent guard still works, but an update changed it.";
const RENEW: &str = "To renew it, run in a terminal: omabox guard on";

/// For Claude Code's user, once a session (ID): the installed SessionStart hook is one from before
/// #709, which tells only the agent that it is outdated. Said by the PreToolUse hook, already there
/// since #502, at the session's first omabox command.
pub fn old_hook_message(id: &str) -> Option<String> {
    let dir = shell::env("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| cat!(shell::env_or_empty("HOME"), "/.claude"));
    let text = std::fs::read(shell::path(&cat!(dir, "/settings.json"))).ok()?;
    if !old_hook(&text) || !first_time(id) {
        return None;
    }
    Some(format!("{STALE_USER} {RENEW} claude"))
}

/// Whether settings TEXT holds our SessionStart hook as 0.7.0 to 1.21 wrote it: it reads the stamp's file.
fn old_hook(text: &[u8]) -> bool {
    crate::exit::contains(text, b"/share/guard/hook-version'")
}

/// Whether session ID was not told yet, noting that it is now: a line in the runtime dir's
/// omabox-guard-told. Not told again when that file cannot be read or written (no nagging).
fn first_time(id: &str) -> bool {
    use std::io::{Read, Write};
    use std::os::unix::fs::OpenOptionsExt;
    let rt = shell::env_or_empty("XDG_RUNTIME_DIR");
    if rt.is_empty() || id.is_empty() || id.len() > 128 || id.contains('\n') {
        return false;
    }
    let Ok(mut f) = std::fs::File::options()
        .read(true)
        .append(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(shell::path(&cat!(rt, "/", GUARD, "-told")))
    else {
        return false;
    };
    let mut told = String::new();
    if Read::by_ref(&mut f)
        .take(1 << 20)
        .read_to_string(&mut told)
        .is_err()
    {
        return false;
    }
    !told.lines().any(|l| l == id) && f.write_all(format!("{id}\n").as_bytes()).is_ok()
}

/// `omabox _guard-note AGENT STAMP on|off`, run by the hooks at each session start (hook_text).
pub fn note_main(root: &[u8], args: &[Vec<u8>]) -> std::process::ExitCode {
    let done = Guard::new(root)
        .hook_text(args)
        .is_some_and(|t| std::io::Write::write_all(&mut std::io::stdout(), &t).is_ok());
    std::process::ExitCode::from(u8::from(!done))
}

/// The guard's paths and texts for the omabox at ROOT.
pub struct Guard {
    pub root: Vec<u8>,
    /// GUARD_PATH: share/guard, its xdg-open, quickshell, qs, omarchy-shell, hyprctl, omarchy-theme-set,
    /// omarchy-theme-bg-set, omarchy-theme-bg-next, omarchy-font-set, notify-send,
    /// omarchy-notification-send and omarchy stand-ins, and the uinput injectors' (ydotool, ydotoold,
    /// dotool, dotoolc, evemu-event, evemu-play).
    pub path: Vec<u8>,
}

impl Guard {
    pub fn new(root: &[u8]) -> Guard {
        Guard {
            root: root.to_vec(),
            path: cat!(root, "/share/guard"),
        }
    }

    /// GUARD_ENV: NAME=VALUE each.
    pub fn env(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        let xo = cat!(self.path, "/xdg-open");
        vec![
            (b"WAYLAND_DISPLAY".to_vec(), GUARD.as_bytes().to_vec()),
            (
                b"HYPRLAND_INSTANCE_SIGNATURE".to_vec(),
                GUARD.as_bytes().to_vec(),
            ),
            (b"DISPLAY".to_vec(), Vec::new()),
            (b"QT_QPA_PLATFORMTHEME".to_vec(), Vec::new()),
            (b"QT_FORCE_STDERR_LOGGING".to_vec(), b"1".to_vec()),
            (b"BROWSER".to_vec(), xo.clone()),
            (b"GH_BROWSER".to_vec(), xo),
        ]
    }

    /// `${GUARD_ENV[*]}`.
    pub fn env_words(&self) -> Vec<u8> {
        let w: Vec<Vec<u8>> = self.env().iter().map(|(k, v)| cat!(k, "=", v)).collect();
        w.join(&b' ')
    }

    /// GUARD_NOTE: what the hooks tell the agent.
    pub fn note() -> String {
        format!(
            "omabox guard: shell commands here have no display (WAYLAND_DISPLAY={GUARD}). Anything that may open a window (apps, test binaries run outside ctest), hyprctl, grim, quickshell/qs and keyring checks go through omabox (load the omabox skill). Opening a link or file there (xdg-open, gh --web) is refused too: give the user the link. Never point WAYLAND_DISPLAY, DISPLAY or HYPRLAND_INSTANCE_SIGNATURE back at the real session. The ! commands the user runs are under this guard too: never suggest one that touches their desktop; tell them to run it in their own terminal. Only when the user asked for their real desktop, in this task or in their instruction file, run that command with: omabox host -- CMD"
        )
    }

    /// GUARD_HERE: whether omabox is still there (this checkout's, or one on PATH: ai-jail's, #203).
    fn here(&self) -> Vec<u8> {
        cat!(
            "{ [ -x '",
            self.root,
            "/bin/omabox' ] || command -v omabox >/dev/null 2>&1; }"
        )
    }

    /// GUARD_MARK (#290): the empty file named after the guard's display in $XDG_RUNTIME_DIR. In a
    /// subshell: `:` is a special builtin, so where the folder is missing its redirection ended a POSIX
    /// sh there, the whole hook with it, no guard and no note (#709).
    pub fn mark() -> String {
        format!(
            r#"{{ [ -z "${{XDG_RUNTIME_DIR:-}}" ] || (: >> "$XDG_RUNTIME_DIR/{GUARD}"); }} 2>/dev/null"#
        )
    }

    /// `omabox _guard-note AGENT STAMP on|off`'s answer (#709): the note, or OFF. A hook whose STAMP is
    /// not this omabox's is outdated: the agent is told, and the user on their screen (`systemMessage`,
    /// which Claude Code and Codex both show), as an agent in the middle of a task may not pass it on.
    fn hook_text(&self, args: &[Vec<u8>]) -> Option<Vec<u8>> {
        let [agent, stamp, applied] = args else {
            return None;
        };
        let n = match agent.as_slice() {
            b"claude" => 1,
            b"codex" => 2,
            _ => return None,
        };
        let note = if applied == b"off" {
            OFF.to_string()
        } else {
            Self::note()
        };
        let now = self.stamp(n);
        // (no stamp there, as in ai-jail, where share/ is not mapped (#203): nothing to say)
        if now.is_empty() || now == *stamp {
            return Some(cat!(note, "\n"));
        }
        let on = if n == 1 { "claude" } else { "codex" };
        let v = serde_json::json!({
            "systemMessage": if applied == b"off" {
                format!("omabox: your agent guard is NOT applied in this session, and an update changed it. {RENEW} {on}")
            } else {
                format!("{STALE_USER} {RENEW} {on}")
            },
            "hookSpecificOutput": {
                "hookEventName": "SessionStart",
                "additionalContext": format!("{note}\n{STALE}"),
            },
        });
        Some(cat!(crate::json::compact(&v), "\n"))
    }

    fn gone(&self) -> Vec<u8> {
        cat!("omabox guard: omabox is gone (", self.root, "/bin/omabox)")
    }

    /// GUARD_STAMP's field N (1 Claude Code, 2 Codex), from share/guard/hook-version.
    fn stamp(&self, n: usize) -> Vec<u8> {
        let v = std::fs::read(shell::path(&cat!(self.path, "/hook-version"))).unwrap_or_default();
        let line = v.split(|&c| c == b'\n').next().unwrap_or_default();
        shell::words(line).get(n - 1).cloned().unwrap_or_default()
    }

    /// The end of both SessionStart hooks (#709): the note comes from the omabox that is installed
    /// (`_guard-note`), so its words are never in the agent's settings and change with an update.
    /// $a (`on`, or `off` when the guard could not be applied) is set before; an omabox that gives
    /// nothing (an older one, one that does not start) leaves SHORT, or OFF. N: 1 Claude Code, 2 Codex.
    fn tell(&self, n: usize) -> Vec<u8> {
        cat!(
            "c='",
            self.root,
            "/bin/omabox'; [ -x \"$c\" ] || c=omabox; o=$(\"$c\" _guard-note ",
            if n == 1 { "claude" } else { "codex" },
            " '",
            self.stamp(n),
            "' $a 2>/dev/null </dev/null) && [ -n \"$o\" ] || { o='",
            SHORT,
            "'; [ $a = on ] || o='",
            OFF,
            "'; }; printf '%s\\n' \"$o\""
        )
    }

    /// GUARD_HOOK: Claude Code's SessionStart hook.
    pub fn hook(&self) -> Vec<u8> {
        let gp = &self.path;
        cat!(
            "if ! ",
            self.here(),
            "; then echo '",
            self.gone(),
            ", so the guard is not applied: shell commands here reach the real desktop. Its SessionStart hook (the one naming ",
            GUARD,
            ") can go from settings.json'; else ",
            Self::mark(),
            "; if [ -n \"$CLAUDE_ENV_FILE\" ] && l='case :$PATH: in *:",
            gp,
            ":*) ;; *) PATH=\"",
            gp,
            ":$PATH\" ;; esac; export ",
            self.env_words(),
            " PATH; prlimit --pid $$ --core=1: 2>/dev/null || true' && { grep -qxF \"$l\" \"$CLAUDE_ENV_FILE\" 2>/dev/null || { o=$(grep -vF 'WAYLAND_DISPLAY=",
            GUARD,
            " ' \"$CLAUDE_ENV_FILE\" 2>/dev/null); { [ -z \"$o\" ] || printf '%s\\n' \"$o\"; printf '%s\\n' \"$l\"; } > \"$CLAUDE_ENV_FILE\"; }; }; then a=on; else a=off; fi; ",
            self.tell(1),
            "; fi"
        )
    }

    /// Claude Code's PreToolUse hook on Bash (#502): `omabox _agent-hook` marks each command that
    /// names omabox with the agent that runs it (whose::hook_output). Named after the guard in a
    /// comment, so `guard on|off` finds it; with omabox gone it does nothing (the shell's error and
    /// failure go nowhere, and a hook that prints nothing leaves the command as it was).
    pub fn agent_hook(&self) -> Vec<u8> {
        cat!(
            "'",
            self.root,
            "/bin/omabox' _agent-hook 2>/dev/null || true # ",
            GUARD,
            ": tells omabox which agent runs the command"
        )
    }

    /// GUARD_CODEX_HOOK: Codex's SessionStart hook.
    pub fn codex_hook(&self) -> Vec<u8> {
        cat!(
            "if ",
            self.here(),
            "; then ",
            Self::mark(),
            "; a=on; ",
            self.tell(2),
            "; else echo '",
            self.gone(),
            ", but Codex still applies its guard: shell commands here have no display (WAYLAND_DISPLAY=",
            GUARD,
            "). To end it, delete the lines from # >>> omabox guard to # <<< omabox guard in Codex config.toml, and this hook from its hooks.json'; fi"
        )
    }

    /// GUARD_CODEX: the marked block of Codex's config.toml.
    pub fn codex_block(&self) -> Vec<u8> {
        let mut b = b"# >>> omabox guard (`omabox guard off` removes this block)\n[shell_environment_policy.set]\n".to_vec();
        for (k, v) in self.env() {
            b.extend_from_slice(&cat!(k, " = \"", v, "\"\n"));
        }
        b.extend_from_slice(b"# <<< omabox guard");
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Finding 757: the first-theme advice is the one that runs where it is given.
    #[test]
    fn theme_advice_under_the_guard() {
        assert!(guarded_path(b"/co/share/guard:/usr/bin"));
        assert!(guarded_path(b"/usr/bin:/x/share/guard/"));
        assert!(!guarded_path(b"/usr/bin:/co/share/guards:/share/guardx"));
        assert!(!guarded_path(b""));
        assert_eq!(theme_set_advice(false), "omarchy-theme-set \"Tokyo Night\"");
        assert!(
            theme_set_advice(true).starts_with("omabox host -- omarchy-theme-set \"Tokyo Night\"")
        );
    }

    #[test]
    fn texts_as_bash_expands_them() {
        let g = Guard::new(b"/co");
        assert_eq!(
            Guard::mark(),
            r#"{ [ -z "${XDG_RUNTIME_DIR:-}" ] || (: >> "$XDG_RUNTIME_DIR/omabox-guard"); } 2>/dev/null"#
        );
        let block = String::from_utf8(g.codex_block()).unwrap_or_default();
        assert!(block.starts_with("# >>> omabox guard (`omabox guard off` removes this block)\n"));
        assert!(block.contains("\nDISPLAY = \"\"\n"));
        assert!(block.ends_with("GH_BROWSER = \"/co/share/guard/xdg-open\"\n# <<< omabox guard"));
        let hook = String::from_utf8(g.hook()).unwrap_or_default();
        assert!(hook.starts_with("if ! { [ -x '/co/bin/omabox' ] || command -v omabox"));
        assert!(hook.contains("export WAYLAND_DISPLAY=omabox-guard HYPRLAND_INSTANCE_SIGNATURE=omabox-guard DISPLAY= QT_QPA_PLATFORMTHEME= QT_FORCE_STDERR_LOGGING=1 BROWSER=/co/share/guard/xdg-open GH_BROWSER=/co/share/guard/xdg-open PATH;"));
        assert!(hook.ends_with("printf '%s\\n' \"$o\"; fi"));
        // #709: the note's words are not in the settings, so they can change without outdating a hook.
        let codex = String::from_utf8(g.codex_hook()).unwrap_or_default();
        for h in [&hook, &codex] {
            assert!(h.contains("_guard-note") && !h.contains(&Guard::note()));
        }
        assert!(!hook.contains('\n'));
    }
}
