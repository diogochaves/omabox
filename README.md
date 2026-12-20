<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/omabox-lockup-dark.svg">
    <img alt="omabox" src="assets/omabox-lockup-light.svg" height="72">
  </picture>
</p>

> omabox is a command-line tool for Linux with Hyprland. It gives each coding agent a whole desktop of
> its own, called a **box**, where the agent runs, clicks and screenshots what it is building. The
> agent checks its own work, and nothing appears on your screen unless you ask.

**Website: [omabox.app](https://omabox.app)**

[![Website](https://img.shields.io/badge/website-omabox.app-blue)](https://omabox.app)
[![Release](https://img.shields.io/github/v/release/diogochaves/omabox)](https://github.com/diogochaves/omabox/releases/latest)
[![Rust](https://img.shields.io/badge/rust-1.85+-blue)](Cargo.toml)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

https://github.com/user-attachments/assets/8dca4735-140e-472a-9bb8-b05412a4649a

## What omabox is

A **box** is a real Hyprland desktop running on your machine, on a private screen with its own
pointer, keyboard and session bus. An agent drives it the way you drive yours: it starts apps,
clicks, types, takes screenshots, reads what is on screen, records video. Nothing of it reaches
your screen, your cursor, your focus or your notifications. When you want to see one, `omabox peek`
shows any box live, and `omabox up --interactive` gives you a box as a window you drive yourself.

A box is one of three desktops:

- **Omarchy's own**, on Omarchy: its Hyprland config and shell (bar, menu, tray, notifications),
  with your theme, bar layout and terminal settings.
- **A plain one**, on any distribution with Hyprland 0.56 or later: Hyprland on a small config of
  omabox's (its defaults, your keyboard layout, a terminal on SUPER+RETURN), with no bar unless
  you give it your own shell (`--shell 'dms run'`).
- **A copy of yours** (`--desktop desk`): your Hyprland config, your shell and your wallpaper,
  copied into a box.

Each agent session gets a box of its own, named after its repo (or worktree) and session, the way
you give each agent a worktree. It is up in 3-6 s, uses about 500-600 MB (a plain one: 1-3 s, under
250 MB), and goes down when its agent exits. Four agents test four apps at once while you keep
working.

<p><img src="docs/media/boxes.webp" alt="Your desktop: your notes in an editor, the agent's terminal listing four boxes with omabox ls, and the bar widget's panel listing the same four boxes with peek, screenshot and down buttons" width="800"></p>

## What you can use it for

Anything your agent builds that has a screen. An agent that can see what it built gets the
interface right; one that can't says "done" when the code compiled.

- **A desktop app** (GTK, Qt, Tauri, Electron, a TUI). The agent launches the build, clicks through
  the change and shows you the result. *"Add a dark-mode toggle and show me it works."*
- **A web app or a game.** It opens the page in a real Chromium in the box, with real frames, and
  reads the page's errors. *"The canvas flickers when I resize. Find out why."*
- **A shell, a plugin, a theme.** A Quickshell or Waybar config, an Omarchy bar plugin, a theme:
  loaded in a bar that isn't yours, in every theme if you like. *"Check my theme. Is every label
  readable?"*
- **Your own desktop.** The agent tries a keybind, a layout or a rice change on a copy of your
  setup and shows you, while you keep working in yours. *"Try the new bar layout on my setup first."*
- **Tests that touch the desktop.** `omabox run -- ctest` starts a throwaway box, mounts your repo
  as a discarded overlay, runs the tests (tray, notifications, D-Bus, keyring) and tears the box
  down.
- **Demos, screenshots and docs.** Agents film demos (with sound nobody hears), take 4K
  screenshots, and test on monitors you don't have.
- **Hyprland and Omarchy themselves.** A box runs a Hyprland build or an Omarchy checkout of
  yours, never installed.

<p><img src="docs/media/monitors.webp" alt="One box with three monitors: the Omarchy menu on a 1920x1080, an app on a 2560x1440 at scale 1.6 below it, and hyprctl monitors on a portrait 1080x1920 beside them" width="800"></p>

Each use, with what to ask and the commands the agent runs: [omabox.app/uses](https://omabox.app/uses).

## How it works

1. **Install it once.** One command, about three minutes ([Install](#install)). It builds omabox
   and gives a skill to Claude Code, Codex, OpenCode, pi and Hermes. Your projects don't change.
2. **Ask as you always do.** When a task needs a screen, the agent starts a box by itself. When a
   project's own instructions say "run the app", "screenshot with grim" or "run ctest", the agent
   does exactly that, in a box. An opt-in [guard](#the-agent-guard) makes a slip fail instead of
   landing on your screen.
3. **It checks its work, then shows you.** It runs what it built in the box, looks, fixes and looks
   again. The box is gone when the agent exits.

Looking is cheap. `omabox look app -- ./build/app` opens the app in a box and returns its
screenshot and the errors it logged, in one call. `omabox tree` reads an app's controls as text,
about 60 tokens where a screenshot costs about 1.2k (a 1920x1080 screen at `--fit 1280`), and
`omabox press Save` presses one by name and says what that changed. And an
agent scripts a visual pass once; every later build runs it in a clean box and gets "same", or the
regions that changed and the button that moved, by how many pixels.

<p><img src="docs/media/check-report.webp" alt="A check report: 1 of 1 changed, tree: moved +0,+6 button Save, the baseline beside this run with the Save button 6 pixels lower" width="480"></p>

Scripts can rely on it too: exit codes and `--json` fields stay, or only grow, within 1.x. See
[Stability](#stability).

## What it isn't

omabox is **not** a sandbox. It keeps an agent's windows off your desktop; it does not fence the
agent in. A box shares your kernel, your GPU and, by default, your network, and commands the agent
runs on your host are not boxed. To limit what the agent itself can read, write and reach, pair
omabox with [ai-jail](#with-ai-jail): a jailed agent then tests in boxes of its own. For code you
do not trust at all, use a VM. Trying someone else's shell or rice in a box: what a box does and
does not block for that is in [docs/trying-a-shell.md](docs/trying-a-shell.md).

## Install

You need **Hyprland 0.56 or later** with its Lua config (0.57.2 is tested) and a GPU
render node: AMD and Intel iGPUs and NVIDIA RTX cards are tested. Where it runs:

- **Omarchy 4.5 or later** (4.6 is tested): boxes are Omarchy's desktop. Omarchy
  4.0 runs no Omarchy box since 1.8.0, a month after 4.5 reached Omarchy's stable channel
  ([#312](https://github.com/diogochaves/omabox/issues/312)): `up` says so, and `omarchy update`
  brings 4.5; plain boxes (`--desktop plain`) still run there.
- **Arch without Omarchy, Fedora 45, Debian sid, openSUSE Tumbleweed**: boxes are plain. Each is
  tested in a VM of its own, `install.sh` through to real boxes, and plain Arch runs the whole test
  suite, on a virtual GPU and on a real NVIDIA card handed to the VM ([#247](https://github.com/diogochaves/omabox/issues/247)). Fedora has Hyprland only from a
  COPR (pm4rcin/Hyprland, 0.57.2, checked in its VM for every release); Debian sid's Hyprland 0.57.0 drops every GPU app in a box (fixed in
  0.57.1: `omabox doctor` warns). `install.sh` checks your distribution's packages under their own
  names; on Arch it installs what is missing (sudo), elsewhere it prints the command that does
  (`sudo apt install …`, `sudo dnf install …`, `sudo zypper install …`) and stops: run it, then
  `./install.sh` again. There is no package for Arch without Omarchy yet: install from a clone or a
  release tarball, as below.
- **Not yet**: NixOS (a box looks for its programs in `/usr/bin`). Ubuntu 26.04 LTS, Alpine and Void
  ship no Hyprland with the Lua config.

Which versions omabox supports follows two floors that move on their own:

- **Omarchy**: the release on Omarchy's stable channel. When a new one reaches stable, the one
  before it keeps working for one more month with a `deprecated:` line, and the first omabox
  release after that month drops it.
- **Hyprland**, everywhere (with or without Omarchy): the oldest Hyprland that a supported Omarchy
  or Arch's `extra` repository still ships, and never older than 0.56 (the Lua config). The floor
  rises only when keeping the older version costs something, and never past what either ships.
  Other distributions are tested as listed above; `omabox doctor` warns about known-bad builds.

```bash
git clone https://github.com/diogochaves/omabox && cd omabox
./install.sh                            # packages (or the command that installs them), omabox, links
./install.sh --check                    # the same, then start a box, screenshot it, tear it down
```

`install.sh` builds omabox (Rust) and a private copy of aquamarine with the fixes boxes need (your
system's is not touched), then runs `omabox setup`: it links `~/.local/bin/omabox`, the agent skill
for Claude Code, Codex, OpenCode, pi and Hermes, and, on Omarchy, the bar widget, and asks whether
to put the widget in your bar and to turn on the [agent guard](#the-agent-guard). **Update** with
`git pull && ./install.sh`, after a Hyprland upgrade too. **Remove** with `omabox down --all &&
omabox setup --remove`, then delete the clone. Every step, upgrading from 0.x and what is left
behind: [docs/install.md](docs/install.md). A box that will not start: `omabox doctor` says what
this machine lacks and the line that installs it, changing nothing (`--smoke` starts a box too).

## Quick start

```bash
omabox up                                 # a hidden desktop for this repo; returns once it is ready
omabox run -d --wait -- ./build/myapp     # launch your app in it, detached, once its window is up
omabox shot                               # a screenshot of the box; prints the PNG's path
omabox peek                               # watch it live, in a view-only window on workspace 9
omabox down                               # end it
```

That is the loop an agent runs, through the skill, without being told. Tests that touch the desktop
are one line: `omabox run -- ctest --test-dir build --output-on-failure`.

Without Omarchy the same `omabox up` starts a plain box, and says so; `--shell CMD` makes a shell of
yours its bar. On Omarchy, `--desktop plain` (with or without `--shell`) is a box with nothing of
Omarchy's:

```bash
omabox up --shell 'dms run'               # a plain box, its bar your shell's ('qs -p DIR' too)
omabox up --desktop plain                 # on Omarchy: for an app that must not depend on it
```

Every command, plain boxes, testing a shell plugin, a Hyprland build or an Omarchy checkout, several
monitors: [docs/usage.md](docs/usage.md). `omabox help` lists every command, `omabox help --all` every flag.

## Seeing a box yourself

- **`omabox peek`**: a live, view-only window of any box, opened on workspace 9 without focus. The
  agent never notices; a ring shows where it clicks and the keys it types.
- **`omabox up --interactive`**: a box as a window you drive with your own keyboard and mouse.
  SUPER+ALT+ESCAPE sends SUPER keys to the box instead of your desktop.
- **The bar widget** (in Omarchy's bar) lists every box, with Peek, Screenshot and Down, and starts
  a new interactive box.

<p><img src="docs/media/interactive.webp" alt="An interactive box as a window on your desktop, the app running in it, next to the agent's terminal rebuilding and replacing the app" width="800"></p>

<p><img src="docs/media/peeks.webp" alt="Four peek windows in a grid, each a live view of an agent's box: the same app in three themes, one with its Add torrent dialog open" width="800"></p>

The clipboard, keys-to-box, the widget's settings and keys: [docs/seeing-a-box.md](docs/seeing-a-box.md).

## Agents

`install.sh` installs the `omabox` skill where each agent looks for skills (where Omarchy puts its
own), so Claude
Code, Codex, OpenCode, pi and Hermes load it when a task involves a GUI app, a screenshot, a shell
plugin or desktop-touching tests. Projects need no changes: when a project's own instructions say
"run the app", "screenshot with grim", "use hyprctl" or "run ctest", the skill has the agent do
exactly that in a box.

To make it a rule rather than the agent's judgement, add a line to your agent's global instructions
(`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.config/opencode/AGENTS.md`, ...):

> Never launch, screenshot or drive GUI apps on my desktop, and never run tests that touch the desktop
> session there. Use omabox (see the omabox skill).
### The agent guard

The skill is advice: an agent that does not think of `./build/tests/tst_x` as GUI work still opens
its windows on your desktop, because its shell holds your real display. The guard (opt-in; Claude
Code and Codex, or any agent through `guard exec`) makes that fail instead: agents' shells get a
display that does not exist, so a stray window, `hyprctl` or `grim` fails with an error the skill
explains, Omarchy's theme, wallpaper and font commands are refused by name, and a link an agent
opens is refused instead of landing in your browser. `install.sh` asks (yes by default); it never
turns the guard on by itself.

```bash
omabox guard on               # every installed agent (or: on claude | on codex)
omabox guard off              # take it out again
omabox host -- CMD            # from a guarded shell: one command on your real desktop, when you asked for it
omabox guard exec -- AGENT    # any other agent: start it under the guard
```

It stops accidents, not an agent that sets the variables back on purpose, processes the agent starts
outside its shell (a headed browser MCP opens on your desktop), writes to the files your shell
watches, Omarchy's commands that only write your files (`omarchy-theme-install`), a uinput tool
named by its path, or anything over the session bus. Codex gets the variables only: for its
stand-ins too, start it with `omabox guard exec -- codex`. What it sets for each agent, and the full
list:
[docs/guard.md](docs/guard.md).

## With ai-jail

[ai-jail](https://github.com/akitaonrails/ai-jail) ([aijail.io](https://aijail.io)), by Fabio
Akita, fences the agent in: bubblewrap, Landlock and seccomp on Linux, `sandbox-exec` on macOS, so
your home, keys and cloud credentials are out of reach. ai-jail answers what the agent can touch,
omabox where it draws, and they stack: an agent inside ai-jail drives boxes of its own through
omabox's broker, with no change to ai-jail.

```bash
omabox broker on   # a systemd user socket; prints the ro_maps to add to ai-jail's config.toml
ai-jail claude     # then, as usual: omabox up, shot, keys, click work inside the jail
```

The broker keeps a jail's boxes to what the jail has: no network when the jail has none, only the
jail's own project mounted, and only the boxes that jail started, which go down when it exits. A
jailed agent cannot use `omabox host`, `peek`, interactive boxes or `guard`. Running a build you do
not trust with a box's screen as its only display, and the details: [docs/ai-jail.md](docs/ai-jail.md).

Tested with ai-jail 3.3.0 and omabox 1.4 on Linux, and before that with ai-jail 2.2.1, 2.6.2,
2.8.1, 2.10.0 and 2.12.0.

## What a box can and cannot touch

- **Your files**: the repo you run `omabox up` from, **read-only** at the same path (from a git
  worktree or submodule, its git dir in the main checkout's `.git` too, so git works there; inside
  ai-jail, a worktree's when the jail has that `.git` as a folder of its own, as `ai-jail --worktree`
  maps it), plus the dirs
  in `~/.config/omabox/ro-bind` (one per line) or `--ro-bind`; mise's toolchains (so `omabox run`
  finds node, python, uv as on the host), the `--plugin` and `--theme-dir` dirs, your fonts
  (`~/.local/share/fonts`, `~/.fonts`, at the same place in the box HOME; not in a `--clean` box,
  `--no-seed fonts` leaves them out) and your git `user.name` and `user.email`. Nothing else of your
  HOME. Refused whatever you pass: anything that
  is or contains HOME, `~/.config/omarchy` or `/tmp`, anything inside `~/.config/omarchy` but
  `plugins/` and `themes/` (`api-keys.env`, your hooks), the secret stores (`~/.ssh`, `~/.gnupg`, keyrings,
  `~/.password-store`, `~/.aws`, `~/.kube`, `~/.docker`, `~/.netrc`, `~/.git-credentials`, gh's,
  gcloud's, azure's and 1Password's `op` config; the coding agents' own, `~/.claude`, `~/.codex`, OpenCode's,
  pi's, Hermes' and Gemini's; the browsers' profiles of every channel (`~/.mozilla`, Chromium's, Chrome's,
  Brave's, Vivaldi's, Edge's, Opera's, `~/.pki`); editors' (`~/.config/Code*`, VSCodium's, Cursor's),
  Copilot CLI's and Grok's, Telegram's session, KDE's wallet, Shopify CLI's and wrangler's stores, shell
  histories, Omarchy's clipboard history, GitHub dashboard, AI usage and notifications
  (`~/.local/state/omarchy`), and any store moved by `GNUPGHOME`, `PASSWORD_STORE_DIR`,
  `DOCKER_CONFIG`, `CARGO_HOME`, `KUBECONFIG` or AWS's file variables), omabox's own saves and box HOMEs
  (`~/.local/share/omabox`, `~/.cache/omabox`), your runtime dir, `/run`, `/dev`, `/proc`, `/sys`.
- **Its HOME** is fake, seeded with your theme and shell settings (on Omarchy) and nothing secret
  (no API keys, keyrings or tokens; each file of the look is checked for what looks like a key, and one
  that does stays out, said), and `omabox down` deletes it with whatever a plugin or app
  changed there.
- **Its session**: a private session bus, its own accessibility (AT-SPI) bus and a throwaway keyring
  (secrets stored and read without prompts), no system bus, no real input devices, no audio unless `--audio` (then its own PipeWire, a
  speaker nobody hears and a silent mic; never your audio server or `/dev/snd`), no Xwayland unless `--xwayland`.
  `/usr`, `/etc` and `/sys` are read-only, with no `sudo`, pacman or polkit, so nothing in a box can
  install packages, system config or rules. Your host's processes are not visible from it.
- **Your seat**: a box never gets `/dev/dri/card*`, `/dev/input`, seatd, the system bus or your real
  `$XDG_RUNTIME_DIR`: that is what keeps its Hyprland off your real screens. An interactive box
  holds one already-open connection to your compositor, never its socket, so nothing inside can open
  windows on your desktop. Keys go the other way: what you type into its window, the box reads.
- **The network**: every box has one of its own. By default (`--net connected`) it reaches the
  internet, your LAN and your host's servers, and you reach its servers; with `--net isolated` it has
  only a loopback and the host ports you `--allow` (`omabox up --net isolated --allow 8081,8082`),
  and any `--addr` you give it on that loopback ([docs/network.md](docs/network.md)).
  `--net host`, only when you ask for it by name, is your host's network itself, for a tool that
  scans the real LAN (pasta answers for every address on a connected box's subnet): the box keeps
  its own seat, session bus and HOME, but its servers take your host's real ports (colliding with
  your services and other host boxes; nothing is forwarded), it sees your real interfaces (VPN,
  Docker bridges), its ARP and ICMP reach your LAN, and no port you protect is kept from it (so it
  does not start while you protect one). Not for code you do not trust; no `--xwayland` there.
  What reaches outside (API calls, uploads, changes to a server) is real, and `down` does not undo it.
- **Not a security boundary**: a box shares your kernel and GPU (a runaway app can load or hang it)
  and, by default, your network. Commands you run on the host, a project's `sudo ./setup` or
  `omabox host -- CMD`, are not boxed. For code you do not trust, use `--net isolated` at least,
  [ai-jail](#with-ai-jail), or a VM. [SECURITY.md](SECURITY.md) lists each rule that keeps a box
  off your desktop, where it is enforced and the test that proves it.

Some things still need your real machine: your real data and services, desktop integration outside a
session (.desktop files, URL handlers, autostart; systemd user units only in a `--systemd` box, and
never with journald or logind), real monitors (their modes, HDR, VRR, a real hotplug), idle and
suspend, a real password at the lock screen, and final release acceptance.

Ports, `localhost` across the boundary, more addresses on a loopback, Tailscale, `--ro-bind`,
`--seed` and the other mounts: [docs/network.md](docs/network.md). What is untested or works
differently in a box: [docs/limitations.md](docs/limitations.md).

## Stability

omabox is used mostly by agents, which read its warnings; a script or CI reads `--json` and exit
codes, and watches stderr for `deprecated:`. From 1.0, within 1.x:

- **Kept, or changed only by addition:** exit codes (0 done or yes, 1 failed or no, 2 called wrongly,
  124 not in time; `check run`'s 3 and 4; `run`'s 125 for its own failures, its command's status
  otherwise: `omabox help exit-codes`), and `--json`'s field names, types and meaning (fields may be
  added: read the ones you need by name; `skill/ref/cli.md`, "JSON", lists them).
- **Changed only after a warning:** commands (`brief` and the aliases help documents among them),
  options, arguments, `config` keys and `OMABOX_*` variables. The new form comes first; the old one
  keeps working for one minor release, with `omabox: deprecated: OLD: write NEW` on stderr and a
  CHANGELOG line under "Deprecated"; then it is refused with a line naming the new one, never read
  another way. `OMABOX_STRICT=1` refuses it at once (exit 2), for CI.
- A save made by a 1.x starts with any later 1.x (`up --from`). A `check` baseline approved by a 1.x
  compares with any later 1.x, or is refused ("approve again"), never compared wrongly. [What a box
  cannot touch](#what-a-box-can-and-cannot-touch) only gets stricter.

Not covered: the wording of messages and tables; help and skill text; defaults and heuristics (each
change gets a CHANGELOG line, and no timeout gets shorter in 1.x); the pixels of the images omabox
draws; what other programs report through omabox, as they report it (`hyprctl`, `lua`, Hyprland's
own fields in `windows --json`, `events`, `tree`'s roles); a box's inside (its HOME, config and
logs); and internal or undocumented forms, such as a box's name given to `peek`, `reload` or
`restart-shell` without `-b`.

## Docs

- [omabox.app](https://omabox.app): [install](https://omabox.app/install),
  [what agents use boxes for](https://omabox.app/uses), [testing your app](https://omabox.app/develop),
  [Omarchy in a box](https://omabox.app/omarchy), [how it works](https://omabox.app/how-it-works),
  [every command](https://omabox.app/commands).
- In this repo: [install](docs/install.md), [using omabox](docs/usage.md),
  [seeing a box yourself](docs/seeing-a-box.md), [the agent guard](docs/guard.md),
  [with ai-jail](docs/ai-jail.md), [network and mounts](docs/network.md),
  [how it works](docs/architecture.md), [known limitations](docs/limitations.md).
- `omabox help` lists every command, `omabox help --all` every flag; `omabox help CMD --long` one
  command in full; `omabox help exit-codes` the exit codes.
- [SECURITY.md](SECURITY.md): the rules that keep a box off your desktop, where each is enforced
  and the test that proves it; how to report a hole.
- [CHANGELOG.md](CHANGELOG.md): what changed in each version.
- [CONTRIBUTING.md](CONTRIBUTING.md): how to send a fix, and what a bug report needs.
  Contributions are welcome, and so are people trying it on other NVIDIA models, other GPUs,
  multi-monitor desks, a fresh Omarchy install, or a distribution with Hyprland 0.56+ not listed
  above.
- [NOTES.md](NOTES.md): design notes, findings (cited in the code as "finding N") and dead ends.
- [UPSTREAM.md](UPSTREAM.md): what omabox carries until upstream releases land, and what to drop
  then.

## License

MIT: see [LICENSE](LICENSE).

<sub>omabox is an independent community project, not affiliated with or endorsed by Omarchy.</sub>
