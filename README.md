<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/omabox-lockup-dark.svg">
    <img alt="omabox" src="assets/omabox-lockup-light.svg" height="72">
  </picture>
</p>

> omabox gives each coding agent a desktop of its own on your Linux machine, called a **box**. The agent
> runs, clicks and screenshots what it is building there. It checks its own work, and nothing appears on
> your screen unless you ask.

[![Website](https://img.shields.io/badge/website-omabox.app-blue)](https://omabox.app)
[![Release](https://img.shields.io/github/v/release/diogochaves/omabox)](https://github.com/diogochaves/omabox/releases/latest)
[![Rust](https://img.shields.io/badge/rust-1.85+-blue)](Cargo.toml)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

https://github.com/user-attachments/assets/8dca4735-140e-472a-9bb8-b05412a4649a

## Install

You need Hyprland 0.56 or later and a GPU. On **Arch and Omarchy**, download the package
(`omabox-…-x86_64.pkg.tar.zst`) and `SHA256SUMS` from the
[latest release](https://github.com/diogochaves/omabox/releases/latest) into an empty folder. There:

```bash
sha256sum -c --ignore-missing SHA256SUMS      # must say OK
sudo pacman -U ./omabox-*.pkg.tar.zst
omabox setup                                  # links the agent skill and the bar widget; asks about the guard
```

On **Fedora, Debian sid and openSUSE Tumbleweed**, build it:
`git clone https://github.com/diogochaves/omabox && cd omabox && ./install.sh`.

**Already have omabox?** No box starts with passt 2026_12_23 (Arch and Debian sid have it) on an omabox before
1.19.0: `up` says "died while starting". Update to fix it.

Supported systems, updating (no system update brings a new omabox, and it does not look for one unless you turn that on) and removing:
[docs/install.md](docs/install.md). If a box will not start: `omabox doctor --smoke` says what is
missing, then starts one to be sure.

## Try it

```bash
omabox look app -- foot       # or any app: opens it in a box, prints a screenshot's path and its errors
```

The box is gone when the command ends. After that, ask your agent as you always do: *"Add a dark-mode
toggle and show me it works."* The skill tells it to use a box when a task needs a screen (Claude Code,
Codex, OpenCode, pi, Hermes). Your projects don't change.

By hand, step by step:

```bash
omabox up                                 # a hidden desktop for this repo
omabox run -d --wait -- ./build/myapp     # your app in it, once its window is up
omabox press Save                         # a button by its name; prints what changed
omabox shot                               # a screenshot; prints the PNG's path
omabox peek                               # watch it live, in a view-only window
omabox down                               # end it
```

<p><img src="docs/media/boxes.webp" alt="Your desktop: your notes in an editor, the agent's terminal listing four boxes with omabox ls, and the bar widget's panel listing the same four boxes with peek, screenshot and down buttons" width="800"></p>

## What a box is

A real Hyprland desktop on a private screen, with its own pointer, keyboard, session bus and a
throwaway HOME. It is one of three desktops:

- **Omarchy's own**, on Omarchy: its config, bar, menu and notifications, with your theme.
- **A plain one**, on any distribution: Hyprland on a small config, and your shell if you name one
  (`--shell 'dms run'`).
- **A copy of yours** (`--desktop desk`): your Hyprland config, shell and wallpaper.

Each agent session gets its own box, as each gets its own git worktree. An Omarchy box is up in 3-6 s
and uses about 500-600 MB; a plain one takes 1-3 s and under 250 MB. It goes down when its agent exits.

People use boxes for:

- **apps, web pages and games**: run it, click through it, read its errors;
- **shells, bar plugins and themes**, loaded in a bar that isn't yours;
- **tests that touch the desktop**: `omabox run -- ctest` runs them in a throwaway box;
- **pull requests**: [from a PR's number to proof in the PR](docs/testing-a-pr.md);
- **changes to your own desktop**, tried on the copy first;
- **screenshots and videos**, on monitors you don't have;
- **Hyprland and Omarchy builds**, never installed.

What to ask for each, and what the agent runs: [omabox.app/uses](https://omabox.app/uses). Every
command: [docs/usage.md](docs/usage.md).

**On Omarchy:** its own `omarchy agent computer` (in development, not in 4.6.3) works in your apps, as
you, with your files. omabox tests what you build, in a throwaway HOME.

## Seeing a box yourself

`omabox peek` shows any box live, and the agent never notices. `omabox up --interactive` gives you a box
as a window you drive yourself. On Omarchy a bar widget lists every box.

`omabox peek --take` lends you the agent's box, for a password or a 2FA code you would not type in a chat:
your keys go in, and the agent's input is refused until you give the box back. The agent can ask for that with
`omabox ask`: a notification with one button that opens the box.
[More](docs/seeing-a-box.md).

## What a box can and cannot touch

- **Your screen, pointer, keyboard and notifications:** never, unless you ask to see a box. The one
  exception is `omabox ask`, a notification an agent can send you, with one button.
- **Your files:** it reads the repo you start it from, the folders you add, your fonts and mise's tools,
  and gets copies of your theme and terminal settings. The rest of your HOME is not there, and omabox
  refuses to mount places where secrets live (keys, browser profiles).
- **Your system:** read-only, with no `sudo` and no package manager.
- **Your network:** open by default: the internet, your LAN and your host's servers. `--net isolated`
  closes it.
- **What it changed:** `omabox down` deletes the box's HOME. It cannot undo what left the box, such as an
  API call.

The full list: [docs/what-a-box-can-touch.md](docs/what-a-box-can-touch.md).

## What it isn't

omabox is **not a sandbox** for hostile code. A box shares your kernel, your GPU and, by default, your
network. The commands an agent runs outside a box are not boxed at all. For code you do not trust, use a
VM. [SECURITY.md](SECURITY.md) has each rule a box keeps, and how to report a hole.

### The agent guard

The skill is advice; an agent can still forget it. The guard is optional and makes the slip fail: a
stray window, `hyprctl` or `grim` gets an error instead of your desktop. `omabox guard on` turns it on
for Claude Code and Codex. It stops accidents, not an agent that means to get around it.
[What it covers](docs/guard.md).

### With ai-jail

[ai-jail](https://github.com/akitaonrails/ai-jail), by Fabio Akita, limits what the agent itself can
read, write and reach. A jailed agent can still test in boxes of its own.
[How to set it up](docs/ai-jail.md).

## Stability

omabox is used mostly by agents, which read its warnings; a script or CI reads `--json` and exit
codes, and watches stderr for `deprecated:`. From 1.0, within 1.x:

- **Kept, or changed only by addition:** exit codes (0 done or yes, 1 failed or no, 2 called wrongly,
  124 not in time; 75 the box is lent to you; `press`'s 3; `check run`'s 3 and 4; `run`'s 125 for its own failures, its command's status
  otherwise: `omabox help exit-codes`), and `--json`'s field names, types and meaning (fields may be
  added: read the ones you need by name; `skill/ref/cli.md`, "JSON", lists them).
- **Changed only after a warning:** commands (`brief` and the aliases help documents among them),
  options, arguments, `config` keys and `OMABOX_*` variables. The new form comes first; the old one
  keeps working for one minor release, with `omabox: deprecated: OLD: write NEW` on stderr and a
  CHANGELOG line under "Deprecated"; then it is refused with a line naming the new one, never read
  another way. `OMABOX_STRICT=1` refuses it at once (exit 2), for CI.
- A save made by a 1.x starts with any later 1.x (`up --from`). A `check` baseline approved by a 1.x
  compares with any later 1.x, or is refused ("approve again"), never compared wrongly. [What a box
  cannot touch](docs/what-a-box-can-touch.md) only gets stricter.

Not covered: the wording of messages and tables; help and skill text; defaults and heuristics (each
change gets a CHANGELOG line, and no timeout gets shorter in 1.x); the pixels of the images omabox
draws; what other programs report through omabox, as they report it (`hyprctl`, `lua`, Hyprland's
own fields in `windows --json`, `events`, `tree`'s roles); a box's inside (its HOME, config and
logs); and internal or undocumented forms, such as a box's name given to `peek`, `reload` or
`restart-shell` without `-b`.

## Docs

- **Use it:** [install](docs/install.md), [every command](docs/usage.md),
  [testing a pull request](docs/testing-a-pr.md), [trying someone else's shell](docs/trying-a-shell.md),
  [seeing a box](docs/seeing-a-box.md), [network and mounts](docs/network.md),
  [known limitations](docs/limitations.md). `omabox help` lists the commands, `omabox help CMD --long`
  explains one.
- **Safety:** [what a box can touch](docs/what-a-box-can-touch.md), [the guard](docs/guard.md),
  [ai-jail](docs/ai-jail.md), [SECURITY.md](SECURITY.md).
- **Inside:** [how it works](docs/architecture.md), [NOTES.md](NOTES.md) (findings, to search),
  [UPSTREAM.md](UPSTREAM.md) (fixes carried until upstream releases them),
  [CHANGELOG.md](CHANGELOG.md).
- **Help out:** [CONTRIBUTING.md](CONTRIBUTING.md). Reports from GPUs, monitors and distributions not
  tested yet are welcome.
- **Website:** [omabox.app](https://omabox.app).

## License

MIT: see [LICENSE](LICENSE).

<sub>omabox is an independent community project, not affiliated with or endorsed by Omarchy.</sub>
