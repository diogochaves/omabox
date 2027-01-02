# Installing omabox

What a machine needs, what `install.sh` does, updating and removing. Back to the
[README](../README.md).

## What you need

- **Hyprland 0.56 or later**. 0.57.2 is tested (Omarchy 4.6's); a
  box runs the installed one, or another version from a folder (`up --hyprland DIR`, `OMABOX_HYPRLAND`).
  Your own config can stay a `hyprland.conf`: an agent's box does not use it. Peek, interactive boxes,
  sending keys to a box and `--desktop desk` need yours in Lua (`hyprland.lua`).
- **Omarchy 4.5 or later** on Arch: boxes are Omarchy's desktop. Omarchy 4.0 runs no Omarchy box
  since 1.8.0, a month after 4.5 reached Omarchy's stable channel
  ([#312](https://github.com/diogochaves/omabox/issues/312)): `up` refuses it and `setup` says so;
  `omarchy update` brings 4.5, and plain boxes (`--desktop plain`) still run there.
- **Or another Linux with Hyprland 0.56+**
  ([#247](https://github.com/diogochaves/omabox/issues/247)): Arch without Omarchy, Fedora 45,
  Debian sid and openSUSE Tumbleweed are tested (`install.sh` and real boxes, each in a VM and all
  but Fedora in a container too, [below](#checking-other-distributions); plain Arch also runs the
  whole suite, on a virtual GPU and on a real NVIDIA card). From source, `install.sh` checks your
  distribution's packages under their own names and, if some are missing, prints the command that
  installs them (`sudo apt install …`, `sudo dnf install …`, `sudo zypper install …`) and stops: run
  it, then `./install.sh` again (on Arch without Omarchy it installs them itself, as on Omarchy).
  Fedora has Hyprland only from a COPR (pm4rcin/Hyprland, 0.57.2 for Fedora 45, checked in its VM
  for every release). Debian sid's Hyprland 0.57.0 disconnects every GPU app and shell in a box as
  it starts (a dmabuf bug fixed in 0.57.1; `omabox doctor` warns). On a machine with no one logged
  in on its screen (an SSH-only box host), the render node may be the `render` group's alone
  (Tumbleweed): `omabox doctor` says to join it. NixOS is not supported yet: a box looks for its
  programs in `/usr/bin` (`install.sh` says what it would need). Ubuntu 26.04 LTS, Alpine and Void
  ship no Hyprland with the Lua config. Without Omarchy, boxes are plain Hyprland (no Omarchy bar,
  theme or plugins; `--shell CMD` runs a shell of yours), `setup` links no bar widget, and `omabox
  doctor` says so as information, not failures. A plain box's SUPER+RETURN opens your terminal
  (foot, alacritty, kitty or ghostty; `install.sh` installs none), which needs a font (a desktop has
  one; the test containers get DejaVu).
- **A GPU render node** (`/dev/dri/renderD*`). Tested on AMD and Intel iGPUs, an NVIDIA RTX 4070
  SUPER (driver 615.71.09) and an RTX 5070 Ti (610.57.04, open kernel module). A headless box takes
  the first usable node, or the GPU `omabox config gpu` names (`omabox up --gpu NAME` for one box); an
  interactive box renders on the GPU your desktop renders on.
- For headless boxes on NVIDIA and for confirm-close: a fix in aquamarine (Hyprland's backend
  library), [PR #415](https://github.com/hyprwm/aquamarine/pull/415). Aquamarine 0.16.0 has it; an
  older one needs omabox's build (a system copy patched with it counts: omabox looks for the fix,
  not the version). Everything else runs on your system's aquamarine. `install.sh` builds one
  privately into `build/prefix` (`omabox setup --aquamarine`); your system's copy is not touched.
  That build also carries fixes of omabox's for interactive boxes: a key held when the box's window
  loses focus is released, in a monitor's window your pointer lands on that monitor and your cursor
  stays shown, and each monitor's window has a class of its own, which keeps it off your workspace
  (since 1.0; monitors on an interactive box need it). No system aquamarine has those, so `omabox
  setup --aquamarine` builds them even when yours has PR #415 (enough on its own for headless NVIDIA
  boxes and confirm-close, not for those). It builds the version your Hyprland links: aquamarine
  0.15.1 with the fix for Hyprland 0.56, 0.16.0 for Hyprland 0.57 (Arch, openSUSE), and 0.16.0 on
  Omarchy's own aquamarine patches for a Hyprland built against them (Omarchy 4.6). A build whose
  ABI does not match the aquamarine your Hyprland loads (one patched downstream under the same
  soname) is skipped: boxes run on the system's, and `setup --aquamarine` and `doctor` say no omabox
  build fits. For a Hyprland newer than this omabox knows, or when the build fails, `install.sh`
  goes on: boxes run on your system's aquamarine, and it says what interactive boxes go without.

### Which versions stay supported

Two floors, which move on their own:

- **Omarchy**: the release on Omarchy's stable channel. When a new one reaches stable, the one
  before it keeps working for one more month with a `deprecated:` line, and the first omabox
  release after that month drops it.
- **Hyprland**, everywhere (with or without Omarchy): the oldest Hyprland that a supported Omarchy
  or Arch's `extra` repository still ships, and never older than 0.56 (the first whose Lua config a
  box can use). The floor rises only when keeping the older version costs something, and never past what
  either ships. `omabox doctor` warns about known-bad builds.

## Install and update

### On Arch and Omarchy: the package

Each release since 1.17.0 has a ready package on [its page](https://github.com/diogochaves/omabox/releases/latest):
nothing to compile, no Rust. In an empty folder, with the version you want:

```bash
v=1.20.0; at=https://github.com/diogochaves/omabox/releases/download/v$v
curl -fLO $at/omabox-$v-1-x86_64.pkg.tar.zst -O $at/SHA256SUMS
sha256sum -c --ignore-missing SHA256SUMS                # must say OK
sudo pacman -U ./omabox-$v-1-x86_64.pkg.tar.zst         # and what it needs from your repositories
omabox setup                                            # as each user: the skill, the bar widget, the guard (asked)
omabox doctor --smoke                                   # what this machine still lacks, then a box, a shot, down
```

It has to be a file on your disk: `pacman -U https://...` fails, since pacman wants a signature for a
remote file and this package has none (its checksum is what you check). It is built in a container
from the release's tarball, with the libraries Omarchy's stable channel has, so it runs there and on
an Arch up to date. Programs only some commands need (`record`, `shot --changed`, a shell in a plain
box) are optional dependencies: `omabox doctor` names what is missing, with the line that installs it.

**Interactive boxes** work with your system's aquamarine; omabox's own fixes for them (above) are in a
build no package carries, as it has to match your Hyprland. `omabox setup --aquamarine` compiles it for
you into `~/.local/share/omabox` in a minute or two. It is the one thing that needs a compiler:
`sudo pacman -S --needed git cmake ninja hyprwayland-scanner base-devel` first (no Rust).

**Update.** No repository has the package, so neither `pacman -Syu` nor `omarchy update` brings the next
one, and omabox does not look for it by itself: look at the
[releases page](https://github.com/diogochaves/omabox/releases) now and then (on GitHub, Watch >
Custom > Releases tells you of each), security fixes included. Install the new package over the old
one with the commands above, and start your boxes again.

`omabox config update-check on` has `omabox doctor` say when a newer release is out, with these
commands for it. It is off until you turn it on: `doctor` then makes one request to omabox's releases
page on GitHub, at most once a day, which says nothing of you or your machine (as any request, it
comes from your address); with no network it says nothing.

**If a box will not start,** run `omabox doctor --smoke`: it says what is missing, then starts a box, as a machine
where nothing is missing can still start none. That happens when a program omabox runs on (passt, bubblewrap,
labwc) is newer than your omabox: 1.18.0 and earlier start no box with passt 2026_12_23, for one. If every check
passes and the box still dies, update omabox first.

**From a checkout to the package:** `omabox setup --remove` in the checkout, install the package, then
`omabox setup` (and `omabox setup --aquamarine` for the build above). If you forget the first, the package's `setup` points the skill and the widget at
itself, finds the checkout's `~/.local/bin/omabox` (which most PATHs find first) and offers to remove it;
`omabox guard on` then moves the guard. **Back to a checkout:** `omabox setup --remove`,
`sudo pacman -Rns omabox`, then `./install.sh` in the checkout.

### From source, on any distribution

```bash
git clone https://github.com/diogochaves/omabox && cd omabox
./install.sh                            # packages (on Arch, sudo only if some are missing; elsewhere the command to run), tools, omabox, aquamarine's fix, links
./install.sh --check                    # the same, then start a box, screenshot it, tear it down
```

A release's tarball (`omabox-X.Y.Z.tar.gz`, beside its `SHA256SUMS` on the releases page) unpacked
in a folder you keep installs the same way: `./install.sh` in it.

`install.sh` then runs `omabox setup`, which links `~/.local/bin/omabox`, the agent skill (wherever
Omarchy puts its own skills: `~/.agents`, `~/.claude`, `~/.codex`, `~/.pi/agent`, `~/.hermes`) and
the bar widget (on Omarchy), and asks whether to put the widget in your bar and to turn on the
[agent guard](guard.md) (or: `omarchy plugin enable chaves.omabox`, `omabox guard on`). Where
systemd's coredump socket is in use (systemd 262 on a fresh install), it also offers a filter for
Omarchy's crash watcher: a crash inside a box otherwise shows as a crash notification on your
desktop, since the socket records it whatever the box's core limit ([#441](https://github.com/diogochaves/omabox/issues/441)). The filter is a
drop-in for `omarchy-crash-watch.service` in `~/.config/systemd/user` that puts omabox's
`journalctl` first in the watcher's PATH; it passes every crash record on but those from a box
(their 1-byte core limit, `COREDUMP_RLIMIT=1`). Omarchy's script is not touched, and `omabox doctor`
says whether a box's crash would be announced. omabox is built
from Rust: `install.sh` installs Arch's `rust` (elsewhere it names your distribution's `cargo`) when there is no `cargo` (a rustup needs a default
toolchain), and the first build fetches its crates. **Update** with `git pull && ./install.sh` in one go
(until it has run, `bin/omabox` links to a binary not built yet);
run it after a Hyprland upgrade too: a private aquamarine whose soname Hyprland no longer links is
skipped for the system's (`omabox --version` says which one boxes use). After an upgrade the bar runs the old widget until the shell restarts; its panel says so. Boxes
already up keep the Hyprland config they started with: `omabox reload` gives one
the new one, or `down` and `up`.

### By hand, where `install.sh` does not know the packages

`install.sh` stops on a distribution it has no package list for. What it does after the packages, in a
checkout or an unpacked release:

```bash
for t in pointer keyboard wlfd peek still burst tree relay events notices transfer polkit fixture idlehold; do make -C tools/$t; done
make -C tools/qtext                     # optional: needs Qt 6 Quick's headers; without it tree and look plugin read a bar by accessibility only
cargo build --release --locked && install -Dm755 target/release/omabox build/omabox
bin/omabox setup --aquamarine           # optional: omabox's aquamarine build, for the Hyprland installed
bin/omabox setup                        # the links, the settings folder, the guard (asked)
bin/omabox doctor --smoke               # what is still missing, then a box, a shot, down
```

The package lists at the top of `install.sh` say what each part needs, under five distributions' names.

Upgrading from 0.x, step by step: [omabox.app/install](https://omabox.app/install).

## Checking other distributions

`test/distros.sh` runs `install.sh` on Arch without Omarchy, Debian sid and openSUSE Tumbleweed (or
the images you name), each in a throwaway rootless podman container, as a user of that container:
each command `install.sh` stops with is run as the container's root, then `install.sh` again until it
passes, then `omabox setup` and `omabox doctor`. With `--boxes` it then starts real boxes there:
foot and DejaVu installed (a plain box's SUPER+RETURN terminal, and a font for it; `install.sh` names
neither), a plain box with foot started, typed into and screenshotted, SUPER+RETURN, `down` leaving
nothing, and, where the distribution packages Quickshell, a plain box whose shell is a small
Quickshell bar.

```bash
test/distros.sh --boxes                                 # all three
test/distros.sh --boxes docker.io/library/debian:sid    # one
```

`--package FILE` installs a release's package with `pacman -U` instead of running `install.sh`, in a
clean Arch container with no Rust and no compiler; `--mirror https://stable-mirror.omarchy.org` with it
takes the system from what Omarchy's stable channel has.

```bash
test/distros.sh --boxes --package dist/omabox-1.20.0-1-x86_64.pkg.tar.zst
```

`test/distros-vm.sh [--suite] [--keep | --bare] [arch|fedora|tumbleweed|debian]` does the same in a throwaway
libvirt VM made from the distribution's official cloud image, where a container falls short: the
guest's own kernel and security module (SELinux on Fedora), a real sudo, and a user logged in on the
VM's screen (autologin into Hyprland on tty1), as a desktop user is. It installs HEAD as a release
tarball has it; `--suite` then runs the whole of `test/run.sh` there, from that desktop session.
Boxes in the guest need GPU acceleration: virgl on a host NVIDIA render node (QEMU crashes on exit
on an AMD one); its header says what else it needs. With `OMABOX_VM_GPU=<PCI address>` (a card
bound to vfio-pci) the guest gets that whole card instead and runs everything on its own driver
(arch only, with NVIDIA's open driver): plain Arch on a real NVIDIA GPU. Logs and shots go to
`~/.local/state/omabox/distros-vm/<distro>/` (`<distro>-gpu/` for the card's run).

Logs go to `~/.local/state/omabox/distros/<image>.log`, the boxes' shots (and a failed box's logs)
to `<image>/` beside it. A container gets what a box gets: the first render node and `/dev/net/tun`,
never a `/dev/dri/card*`, `/dev/input`, your runtime dir, the system bus or a display socket. Inside
it seccomp is off and `/proc` unmasked (bwrap and pasta need them, as on a host), and it has
`CAP_SYS_NICE` in its own user namespace (Debian's Hyprland carries it as a file capability).

## Remove

```bash
omabox down --all                          # every box
omabox setup --remove                      # guard and broker off, widget disabled, links removed
rm -rf ~/.config/omabox                    # settings
rm -rf ~/.cache/omabox ~/.local/state/omabox   # what omabox makes again, logs, check's reports
rm -rf ~/.local/share/omabox               # saves and recordings, if you made any: nothing makes these again
```

What those folders hold (the last three are under `XDG_CACHE_HOME`, `XDG_STATE_HOME` and `XDG_DATA_HOME`
when you set them):

| Folder | What is in it | Safe to delete |
|---|---|---|
| `~/.config/omabox` | `config` (your settings), and a file for each question of `setup` you said no to | yes: the defaults again, and `setup` asks again |
| `~/.cache/omabox` | each box's HOME while it is up (one a crash left stays), the log of HOMEs removed, the packages `up --pkg` unpacked (`.pkg`) | yes, with no box up |
| `~/.local/state/omabox` | `check/` (shots and reports of each `check run` without `-o`), `failed-runs/` (logs of the last 10 throwaway boxes that did not start), `latest-release` (`update-check`'s last answer), `install-check/` (a failed `install.sh --check`'s logs); in a checkout also what its tests keep | yes; copy a report you want first (approved baselines are where you put them, not here) |
| `~/.local/share/omabox` | `saves/` (`omabox save`), `records/` (videos of a jailed agent's box stopped from outside its jail); `aquamarine/` and `crash-watch/`, which `setup --remove` takes away | only if you want no save or video in it |

`setup` also makes the agents' skill folders (`~/.claude/skills`, `~/.agents/skills`) when they are missing;
they stay, empty if nothing else uses them: `rmdir` them if you like.

Shots and videos with no `-o` go to `/tmp` (`omabox-*`), and a box's own files to your runtime dir
(`/run/user/<uid>/omabox*`): both are gone after a reboot.

`omabox setup --remove` turns the guard off (if on), the ai-jail broker off (its lines in
`~/.config/ai-jail/config.toml` are yours to delete), disables the bar widget if it is on, and removes the links `setup` made (only
those that still point at this omabox), the crash watcher's filter and a per-user aquamarine build; it keeps your settings and
saves. Run it before you delete omabox: once it is gone there is no `guard off` left to
run. A guard left behind applies nothing in Claude Code and says so; in Codex its values stay, and
its hook says which lines of `~/.codex/config.toml` to delete.

Then `sudo pacman -Rns omabox` if you installed the package (each user's `setup --remove` first), or
delete the clone (its `build/` holds the aquamarine build). The guard leaves one backup of each
file it changed, its newest, next to it (`~/.claude/settings.json.bak-<time>`, and the same for
`~/.codex/config.toml` and `~/.codex/hooks.json`); `setup --remove` names them. A settings file the
guard had to make stays too, with nothing of omabox's in it. The packages `install.sh` added stay; it printed them as `missing:` if there were any
(`labwc`, `passt` and the build tools are the likely ones): `sudo pacman -Rns` those you do not use
(or your distribution's own remove command).
