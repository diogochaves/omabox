# omabox — instructions for agents

A contained, invisible Hyprland desktop ("box"), Omarchy's or plain, where agents launch, drive and
screenshot apps and shell plugins **without touching the user's real desktop**.

If `.local/AGENTS.md` exists, read it first: this checkout's private notes (git-ignored; its rules
add to the ones here).

Read first: the module you are changing, then look up the findings it cites in `NOTES.md` (finding 926 is
`grep -n '^926\.' NOTES.md`; search the file, never read it whole).
`bin/omabox` is the CLI: a tracked link to `build/omabox`, the binary built from `crates/omabox` (Rust, #324)
by `install.sh` and the suite (run `bin/omabox` or `build/omabox`; cargo's own `target/release/omabox` works too
since #459: the binary finds its checkout from where it is); `share/` runs inside the box, `tools/` holds the C helpers (pointer,
keyboard, wlfd, peek, still, relay, events, burst, tree, notices, polkit, idlehold; fixture, the suite's client that logs the input it gets), `install.sh` sets a machine up, `skill/` is the agent skill (linked for Claude
Code, Codex, OpenCode, pi and Hermes), `skill-feedback/` the opt-in `omabox-feedback` skill (`omabox setup --feedback-skill`), `plugin/` is the bar widget, `test/run.sh` is the regression
suite (run it in full before each commit; box tests run in parallel, `-j 1` one at a time to pin a
leak to one test; `test/run.sh unit` is the fast tier; a failure's evidence
is in `~/.local/state/omabox/test/`; a peek the user opens at its `t<pid>-*` boxes is noted and
skips the checks it holds up, but one opened by an omabox older than the suite fails it).
A linked worktree (`git worktree add`, no `build/`) or a fresh clone has a dangling `bin/omabox` until it is
built: the suite builds it (cargo, into `build/omabox`) and its `tools/*` with make (by hand: `cargo build
--release --locked` then `install -Dm755 target/release/omabox build/omabox`, `make -C tools/NAME`; never
`install.sh` there, which would link your omabox to the worktree),
and its boxes use the main checkout's `build/prefix` when it has none of its own (`omabox --version`
says which), else `omabox setup --aquamarine` builds one.
`test/mutants.sh` proves the security tests fail without their checks (`test/mutants.tsv`, #592):
before a release, not in the suite; a refactor that breaks one of its patches makes it again
(`test/mutants.sh --check` says which, in seconds).
`spike/` is the original record; the CLI supersedes it.

## Non-negotiables

The ones the program itself must hold are `SECURITY.md`'s rules (S1-S13), each with where it is
enforced and its test. A change that adds or weakens one updates its section there.

- **Never disturb the real desktop.** No focus changes, cursor warps, workspace switches or
  windows on the user's session unless the user asked for one (e.g. interactive mode). When you
  must touch the host Hyprland, open things `silent` on the configured workspace (`omabox config
  workspace`, 9 by default) and verify focus afterwards with `hyprctl -j activeworkspace` /
  `activewindow`.
- **Box safety invariant:** never bind `/dev/dri/card*`, `/dev/input`, `/run/seatd.sock`,
  `/run/dbus` (system bus) or the real `$XDG_RUNTIME_DIR` into a box. Hyprland tries DRM first;
  those binds are the only thing stopping it from grabbing the real seat.
- Box HOME is fake and seeded without secrets (never copy `~/.config/omarchy/api-keys.env`,
  keyrings, tokens). Host code is mounted read-only.
- Teardown = `kill -KILL` the namespace PID 1 as `box_pid` finds it: `<box dir>/pid` behind pasta,
  whose own pid namespace makes bwrap's `--info-fd` `child-pid` pasta's numbering (2); `child-pid`
  only for a nested connected box (`net: none`), which has no pasta. `down` kills the box's pasta
  too. SIGTERM does not work.
- Never touch the user's real local services (servers on host ports they did not name as test
  servers). Test against throwaway servers on ports of your own, or `--net isolated --allow PORTS`.
- Don't use `ydotool` or anything uinput-based: it would drive the real cursor. Don't use `wtype`
  either: Hyprland reads its keys as other keys (finding 13); `omabox keys` instead. Never run
  `tools/keyboard`, `tools/pointer` or `tools/still` from a host shell, not even to check how they
  parse arguments: that drives (or watches) the real desktop (it happened once). They refuse outside
  a box; test them through `omabox keys/click/pointer/wait` or the suite. `tools/peek` is a host
  window: only through `omabox peek` when the user asks, or inside a box pointed at that box (as
  `t_peek` does).
- Test input/UI changes in a box, or in a box standing in for the host (finding 26), never with
  real key presses on the user's desktop.
- `sudo` only when the user has explicitly allowed it in the session.

## Conventions

- Rust for the CLI (`crates/omabox`: `cargo fmt`, `cargo clippy --all-targets -D warnings`, its tests);
  C where a tool needs it (like `tools/pointer`); bash for `share/` (in the box), `install.sh`,
  `release.sh`, `docs/demo.sh` and `test/run.sh`: `set -euo pipefail`, shellcheck-clean.
- Under `set -e`, a `$(...)` that may fail goes in an assignment with `|| fallback`, never bare inside
  an argument, and the last command of an `&&` chain must be allowed to fail if it is not the point of
  the line.
- Small commits, imperative subject, body says why.
- A new finding in `NOTES.md` is a trap the code cannot show, a measurement or a rejected alternative,
  3 KB at most. What changed and why goes in the commit, and in `CHANGELOG.md` when users will see it.
  Keep the "Reproduce on a fresh Omarchy install" section runnable: it becomes `install.sh`.
- Report honestly what was verified in a real box vs. assumed.

## Developed against (2026-09-23; updated 2026-12-05)

Hyprland 0.57.2 (Lua config, `hyprctl eval`, dispatch syntax `hl.dsp.*`): the dev machine runs
Omarchy 4.6's build of it, linked against Omarchy's own aquamarine 0.16.0 (0.57's changes, findings
647-651 and 653). 1.0 to 1.6 ran on 0.56.2, with 0.57.1 (Arch's packages unpacked, `--hyprland
DIR` / `OMABOX_HYPRLAND`, finding 644) as the second Hyprland for a release; that build no longer
loads (libjxl), and nothing here runs 0.56 any more. aquamarine: omabox's builds by the soname
Hyprland links and the aquamarine it loads (`setup --aquamarine`, `install::AQ_SOURCES`, findings
655, 767): 0.15.1@7bb8bdf4 (`.so.14`, for 0.56), v0.16.0 (`.so.15`, for 0.57) and v0.16.0 on
Omarchy's patches (for a Hyprland built against them, #504), each with omabox's patches for
interactive boxes; a build whose ABI does not match is skipped (#503); everything else runs on the
system's. labwc 0.20.3 as parent compositor, quickshell 0.3.2. Distributions: Omarchy 4.6 on
the dev machine; Arch without Omarchy, Debian sid and openSUSE Tumbleweed in rootless podman
containers (`test/distros.sh --boxes`, findings 646, 657); NixOS not (a box runs its programs from
`/usr/bin`). The binary (since 2026-10-25): Rust 1.100 (edition 2024, `rust-version` 1.85).
