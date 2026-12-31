# Trying someone else's shell in a box

A shell or a rice someone published can run in a box without being installed: on a desktop that is
not yours, with its packages laid over the box's `/usr` only, and you look at it with `omabox shot`
or `omabox peek`. This page is about that one use. For developing apps and plugins, see
[usage.md](usage.md).

omabox is still **not a sandbox** ([what a box can touch](what-a-box-can-touch.md) says why). What follows is what a box
happens to block for this use, and, just as plainly, what it does not.

## A shell in the repositories

On Arch, `--pkg` brings the package and what it needs that you lack; nothing is installed (an agent inside
ai-jail cannot use it). Each box is plain (nothing of Omarchy's) and has no network unless you open it:

| Shell | Command |
|---|---|
| Dux Shell | `omabox up try --desktop plain --net isolated --pkg dux-shell,matugen --shell 'dms run'` |
| Noctalia | `omabox up try --desktop plain --net isolated --pkg noctalia --shell noctalia` |
| Waybar | `omabox up try --desktop plain --net isolated --pkg waybar --shell waybar` |

```sh
omabox shot -b try
omabox down try
```

A box has a fresh HOME, so the shell starts on its defaults. To start it on a config, copy one in:
`--seed DIR:.config/waybar`.

These three ran as written on 2026-12-30 (Dux 2.1.2, Noctalia 5.6.0, Waybar 0.16.0).

## A shell in the AUR

omabox builds it in a box with no network, never on your system:

```sh
omabox aur build NAME                     # shows the recipe, builds nothing
omabox aur build NAME --reviewed COMMIT   # once you have read its PKGBUILD
omabox up try --desktop plain --net isolated --pkg aur/NAME --shell CMD
```

A package it needs that is in the AUR too is built first, the same way, and named in `--pkg` as well:
`--pkg aur/NAME,aur/OTHER`. omabox says which are missing, and a build ends with the whole `--pkg`.

A recipe that downloads more while it builds fails there: the build box has no network, on purpose.

**Caelestia** 2.7.0 (the AUR's on 2026-12-30) is one of those: the build of its `caelestia-lib` clones a
repository. (2.6.0, which had no `caelestia-lib`, built and ran from the AUR's older commits.) Where
Caelestia is installed, this runs it:

```sh
omabox up try --desktop plain --net isolated --shell 'caelestia shell -d'
```

Where it is not, build it in a folder and run it from there with a script named `caelestia`, as below.

## A shell in a folder

A Quickshell config runs from where it is. This works on any distribution:

```sh
omabox up try --desktop plain --net isolated --ro-bind DIR --shell 'qs -p DIR'
```

`--ro-bind` shows the box a folder, read-only; one inside the repo you start from is there already.
Add another for each build or helper the shell needs, and `--seed SRC:DEST` for fonts or starting
files. When it needs programs or libraries from the folder too, make CMD a script there that sets
`PATH`, `LD_LIBRARY_PATH` and `QML_IMPORT_PATH`, then starts the shell.

omabox knows a shell by its command's name, not by what is in the folder. For one it has a profile for
([below](#shells-omabox-knows)), name the script as the shell's own command:

```sh
omabox up try --desktop plain --net isolated --ro-bind DIR --shell DIR/caelestia
```

Under another name (`DIR/start.sh`) the box does nothing for that shell: no state folder, and its own
idle lock can lock the box, which no password opens. `qs -p DIR` keeps the box from going idle, but
makes no state folder: add `--seed EMPTY:.local/state/caelestia`, EMPTY being an empty folder.

Never run a shell's install script: those write to your real `~/.config` and use `sudo`.

## Shells omabox knows

omabox has a profile for Dux Shell, Caelestia, Noctalia, Waybar and end-4's dots, and picks it from the command. `up`
names it, with the versions it was checked on: `its shell: noctalia (noctalia profile, checked on
5.6.0, 5.8.0)`. With it, a plain box:

- makes the state folder the shell expects at its first start;
- turns off the shell's own lock where the profile can, as no password unlocks it in a box, and its
  idle timeouts in a config you seeded;
- keeps the box from going idle, so the shell does not blank or lock it.

`up` says each file it changed, always the box's own. Any other shell runs too, without these; so does
one of these started by a script with another name ([a shell in a folder](#a-shell-in-a-folder)). No
`its shell:` line from `up` means no profile.

If you use the shell yourself, `omabox up --desktop desk` starts a copy of your own desktop with it
([usage](usage.md#a-copy-of-your-own-desktop)).

## What a box blocks, and why

Seen in a trial of Caelestia (caelestia-dots/shell `f80a9807`) from a folder:

| What the shell or its helpers tried | What stops it in a box |
|---|---|
| Suspend, hibernate, logout and power-off over logind; its idle chain ends in `SuspendThenHibernate` | No system bus in a box (`SECURITY.md`, S1) |
| Escape codes written to every `/dev/pts/*`; `ddcutil` on `/dev/i2c-*` (the real monitor's brightness) | A fresh `/dev`: none of your terminals or devices |
| `killall -USR2 btop htop cava` | The box's own pid namespace (S5): it sees only its own processes |
| `sudo -n` into `/etc` (browser policies) | `no_new_privs`: nothing in a box can gain privileges |
| Theming that rewrites about 15 other apps' configs (GTK, htop, fuzzel, cava...) | The fake HOME (S2): those configs are the box's, gone with it |

## What a box does not block

- **The network**, unless you pass `--net isolated`. Caelestia geolocates by IP over plain HTTP at
  every start.
- **The shared kernel and GPU.** A box is processes on your machine, not a VM.
- **Code you did not read.** A shell's QML can start any process. Read it first, or run the agent
  and its boxes under [ai-jail](ai-jail.md). For code you do not trust at all, use a
  VM.
- **Its install script.** Never run it, in a box or out of one.

## Two things the trial showed

- **A box is always a first run.** Each box starts with a fresh HOME, so it meets the bugs a real
  user meets only once. Caelestia's colour scheme changes did not apply because its state folder did
  not exist when the shell started; its profile makes that folder now, when `up` names the caelestia
  profile. When something "never updates" in a shell without its profile, look for a folder or file it
  expects at start, and `--seed` it.
- **Edge gestures.** Caelestia's sidebar opens on a drag that starts on the last pixels of the right
  edge. `drag --glide 700ms` from there sometimes missed it; `drag --steps 40 --hold 300ms` from the
  same edge opened it. A plain box does not load the shell's own Hyprland config, so its keybinds are
  not there either: find where its panels open in its code.
