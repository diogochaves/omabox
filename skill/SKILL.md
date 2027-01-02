---
name: omabox
description: "REQUIRED before launching, driving or screenshotting any GUI app (also when a project's CLAUDE.md/AGENTS.md only says to run the app, use hyprctl, grim or omarchy-theme-set, and for a test binary run outside ctest or anything that may open a window), Omarchy shell plugin, bar widget, tray icon, notification or desktop behaviour, and before test suites that touch the desktop session (tray, notifications, D-Bus services, keyring, portals). Does it in a contained, invisible Hyprland desktop, not the user's real one. NOT when the user, in the chat or their instruction file, asks for their real desktop (\"run it on my desktop\": omabox host -- CMD) or says not to use omabox; nor for builds, linters and unit tests with none of that. Triggers: \"run the app\", \"take a screenshot\", \"check how it looks\", \"click\", \"type into\", hyprctl dispatch, grim, wtype, ydotool, QT_QPA_PLATFORM, plugin development, `omarchy plugin add`, shell.json edits, \"start it from the launcher\", \"could not connect to display\", omabox-guard."
allowed-tools: "Bash(omabox shot *) Bash(omabox pixel *) Bash(omabox windows *) Bash(omabox window *) Bash(omabox tree *) Bash(omabox controls *) Bash(omabox press *) Bash(omabox keys *) Bash(omabox click *) Bash(omabox scroll *) Bash(omabox drag *) Bash(omabox pointer *) Bash(omabox wait *) Bash(omabox jobs *) Bash(omabox stop *) Bash(omabox log *) Bash(omabox events *) Bash(omabox snapshot *) Bash(omabox diff *) Bash(omabox hyprctl *) Bash(omabox lua *) Bash(omabox restart-shell *) Bash(omabox reload *) Bash(omabox mode *) Bash(omabox output *) Bash(omabox monitor *) Bash(omabox cpu *) Bash(omabox audio *) Bash(omabox gdb *) Bash(omabox calibrate *) Bash(omabox ports *) Bash(omabox ls *) Bash(omabox path *) Bash(omabox brief *) Bash(omabox help *)"
---

# omabox

A **box** is a private, invisible desktop (Omarchy's where installed). "ref: FILE": a page in
`ref/` beside this file.

- **Building, testing, checking how it looks**: a box, also when a project's file only says to run
  the app or use `hyprctl`, `grim`.
- **The user asked for it on theirs**, in the chat or their instruction file ("run it on my desktop",
  "open it so I can see it"): `omabox host -- CMD`, then leave it alone: no clicks, no keys.
- **A task in their own apps and accounts**: `omabox host -- omarchy agent computer ...` (`browser`;
  `--foreground` too), where shipped.
- **No window, D-Bus, tray or keyring** (builds, linters, unit tests): no box.

## Never

- **On their desktop unasked**: GUI apps, `hyprctl dispatch`/`eval`, `grim`, `wtype`/`ydotool`,
  workspace switches, cursor moves.
- **Around the guard** ("could not connect to display", `omabox-guard`): never set the display
  back or take it from elsewhere. `xdg-open`, `gh --web`: give the link.
- **Into their files**: the guard stops windows, not writes. Their `~/.config/omarchy/shell.json`,
  `plugins/`, a host `omarchy plugin add` change their bar: write to the box HOME (`omabox path
  --home`). Their instruction files: only when asked.
- **Onto their servers and secrets**: a box reaches the host's 127.0.0.1: never a real service or
  account a first run offers; apps probing local servers, or open on the desktop too: `up --net
  isolated [--allow 8081]`. Secrets by `--pass NAME`, never on a command line; the box's keyring, never the host's.
- **Past a refusal** (a mount, ai-jail, `clip`), or **into what is theirs unasked** (`peek`, `up
  --interactive`, `omabox config`, `down --all`). **"Tested"** for what a box lacks (monitors, system
  bus, devices, suspend): ref: agents.md.
- **A box left up**: one per task; `omabox down` when done; never one you did not start.
  `OMABOX=NAME` picks the box for a whole script.

## Look in one call

Each prints `screenshot:` (a PNG path: Read it), `problems:` and the output.
Exit 0: nothing found, 1: problems. In your box when it is up (again after each edit); none up, or
`--fresh`: a throwaway. ref: look.md.

```bash
omabox look app [--keys "Down Return"] [--type TEXT] -- ./build/app  # its window
omabox look plugin DIR [--open]      # a bar plugin: the bar, --open its panel
omabox look theme DIR                # a theme: desktop, terminal, contrast
omabox look page FILE|URL [--keys K] # in Chromium, its console
omabox look   # your box now: windows, text, new problems
```

## Anything else, step by step

```bash
omabox up  # sees this repo only; a build or scripts elsewhere: --ro-bind DIR, now
omabox run -d --wait -- ./build/app  # once drawn; --replace: after a rebuild
omabox wait window app  # or still, change, until -- CMD; never sleep
omabox shot --window app  # Read it
omabox tree --find TEXT --window app  # text: ~60 tokens, a shot ~1.2k
omabox press OK --window app  # by name, or its number in `controls`
omabox keys --window app --wait --tree -t hi Return  # or --shot
omabox click --window app 40 12  # as in its shot
omabox down
```

Look, act once, look again: `press` ends with what changed, if anything; exit 0
from `keys`/`click` means sent, not landed: never resend input you have not seen land. ref: loop.md.
Sound: `up --audio`, `omabox audio 3`.

No image input (a Read shows nothing): `tree --find`, `look`'s report, `pixel`; never say
a shot you could not see looked right.

## Where next

| Task | Read |
|---|---|
| The loop, waiting, coordinates, a 2nd box | ref: loop.md |
| Subagents, their desktop, `host`, reports | ref: agents.md |
| Shots, colours, sizes, monitors, GPU | ref: shots.md |
| What moves: `shot --burst`, never a loop; `record` | ref: apps.md |
| How smooth (`up --size host`, `frames`), CPU, memory | ref: shots.md |
| A failure, visual checks | ref: checks.md |
| Controls, clicks, drags, scrolls | ref: input.md |
| Web pages | ref: pages.md |
| Plugins, toasts, lock screen, polkit | ref: shell.md |
| Mounts, HOME, network, save, ports | ref: session.md |
| Plain boxes, `--hyprland`, others' shells | ref: builds.md |
| Launcher, test suites | ref: apps.md |
| `lua`, Hyprland options, logs, events | ref: hyprland.md |
| Exit codes, `--json` | ref: cli.md |

Options: `omabox help CMD`. Terms: `grep -rn TERM` over `ref/`.
