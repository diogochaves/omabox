# How omabox works

The process tree of a box, what is mounted in it, how the host drives it, where it keeps its files,
and the repo's layout. Back to the [README](../README.md).

A number in parentheses is a finding of [NOTES.md](../NOTES.md), the reason a thing is as it is
(`grep -n '^89\.' NOTES.md`). This page was checked against the code on 2026-12-22, without starting a
box; what only a running box could show is marked *not rechecked*.

## The process tree

```
[systemd-run --user --scope]      --systemd only: a delegated cgroup the box's user manager owns (61)
└ [pasta]                         the box's own network: connected (default) or isolated (44, 45, 89);
  │                               none for --net host (706), nor for a connected box
  │                               started inside another box
  └ [wlfd]                        interactive only: one connection to your compositor, passed as an fd
    └ bwrap                       user, pid, ipc and uts namespaces; its init is the box's PID 1
      └ share/session.sh          the session: PATH, env, and in this order
        ├ share/journal.py        the journal's sockets, written to ~/journal.log
        ├ [systemd --user]        --systemd only; it then runs the session bus
        ├ dbus-daemon             the private session bus
        ├ omabox-notices          records what reaches the notification server (680)
        ├ omabox-transfer         the FileTransfer portal: files dragged or copied between apps (964)
        ├ gnome-keyring-daemon    a throwaway keyring
        ├ [pipewire, wireplumber] --audio only (and pipewire-pulse): a null sink, a silent mic
        ├ [omabox-polkit]         --polkit only, on a system bus of the box's own (627)
        └ labwc -S, headless      the invisible parent compositor, one output; ends with Hyprland
          └ Hyprland, nested      share/start-hyprland.sh, on a copy of share/hyprland.lua
            ├ omabox-events       the box's events, to ~/events.log (108)
            ├ keyboard, pointer   --hold: idle devices, so focus changes work (41); headless only
            ├ the shell           share/shell.sh: Omarchy's Quickshell, --shell CMD, or a desk box's own;
            │                     none with --no-shell or in a plain box without --shell
            └ your app            `omabox run`, or whatever the desktop starts
```

**The screen.** On AMD and Intel it is `HEADLESS-2`, an output Hyprland makes itself, and the
`WAYLAND-1` it starts with is disabled. On NVIDIA it is `WAYLAND-1`, a window on labwc, whose own
output is resized to `--size` (*not rechecked* on a card).

**Interactive boxes** leave labwc out: Hyprland nests in yours through the one connection `wlfd`
passes (`WAYLAND_SOCKET`), so no socket of your session is in the box. Your Hyprland launches it by an
exec rule, silent and without focus, on the configured workspace (9 by default). `WAYLAND-1` is its
screen.

**The desktop.** A box is Omarchy's or plain (`--desktop`; plain where Omarchy is not installed). The
same `share/hyprland.lua` runs in both: Omarchy's bootstrap, the box HOME's Hyprland modules and
toggles on Omarchy, `share/plain.lua` (Hyprland's defaults, your keyboard layout, a terminal and a
close bind) on plain, then what every box needs (645, 656). A plain box sees an empty
`/usr/share/omarchy`. A desk box (`--desktop desk`) brings a copy of your own Hyprland config and
shell (`share/desk.lua`), over a plain base or Omarchy's (708), with its fake HOME mounted at your
HOME's own path instead of `/home/sbx`, so settings that name files by absolute path find them (700).

## What is mounted

- `/usr`, `/etc` and `/sys` of the host, read-only; `/usr` and `/etc` under the packages of `up --pkg`,
  and `/etc` with a few files of the box's own where it needs them.
- The box's HOME, `/run/user/$UID`, `/tmp` and `/var/tmp`: its own, and all it can write.
- One GPU render node, with its NVIDIA render-side nodes on NVIDIA; an interactive box gets every
  render node (95). Never a card, `/dev/input`, the system bus or your runtime dir.
- The repo you started it from and each `--ro-bind`, read-only at their own paths, with the
  toolchains mise installed (47); `--overlay` folders, whose writes are thrown away; `--plugin`
  folders at `~/.config/omarchy/plugins/ID`; a `--hyprland`, `--quickshell` or `--omarchy` folder
  (116, 358, 135).
- omabox's own: `share/` at `/opt/omabox/share`, its tools at `/opt/omabox/bin`, and the aquamarine it
  built, when the box uses one, at `/opt/omabox/lib` (125).

`crates/omabox/src/bwrap.rs` is the only place `up` writes a mount (`plugin add` makes its own in a
running box, `latemount.rs`): each source and destination is checked there and by `refuse_src` and
`refuse_dest` (63). The rules it holds are S1 to S4 of [SECURITY.md](../SECURITY.md#the-rules).

## How the host drives a box

The `omabox` binary enters the box's namespaces itself (`enter.rs`: `setns` through a pidfd of the box's
PID 1, 490). There are two ways in (`exec.rs`):

- **omabox's own tools** (`on_box`: `hyprctl`, `grim`, the keyboard, the pointer, `still`, `tree`) join
  every namespace of the box but its pid one (307), its network included (936). So they see only
  the box's sockets, and nothing in the box can signal them. They run the host's programs by full path.
- **Your commands** (`box_exec`: `omabox run`) join all of them, with Hyprland's environment.

The keyboard, pointer and `still` refuse to run outside a box, where they would drive your real
desktop (177). `wtype` is not used: Hyprland reads its keys as other keys (13).

A box ends by a SIGKILL of its PID 1, which takes everything in its pid namespace, then its pasta. Behind
pasta, bwrap's `child-pid` is in pasta's numbering, so `boxes.rs`'s `box_pid` keeps the host's in the
file `pid`. A detached reaper (`cmd/reap.rs`) takes a box down when it is idle past its limit.

## Where a box keeps its files

`$XDG_RUNTIME_DIR/omabox/NAME/` is the box's folder (`omabox path`), of which the box can reach
only `run/` and its HOME:

| File | What |
|---|---|
| `box.json` | its options, network mode and pid namespace |
| `launch.sh`, `box.log` | the command that started it, and what that printed |
| `info.json`, `pasta.pid`, `pid` | bwrap's pids; pasta's and PID 1's on the host, for a box behind pasta |
| `run/` | the box's runtime dir, its `/run/user/$UID` (`omabox path --run`; the host's own is your real session's) |
| `home` | a link to its HOME (below) |
| `used`, `reaper.pid`, `reap.log` | the idle clock; the process that takes it down when idle (the next command starts another when it is gone); what it did |
| `shots.tsv`, `layouts.tsv` | what each shot is of, for `click --in` (81); the desktop and pointer at a screen shot (592) |
| `controls.json` | the numbers `omabox controls` gave (928) |
| `marks`, `events.marks` | what peek draws over the box (85); `omabox events --mark` |

The HOME (`omabox path --home`) is on disk in `~/.cache/omabox/NAME/home`, or in RAM with `--home-ram`
(794). It is removed on `down`. It holds the logs of what runs inside (`hyprland.log`, `labwc.log`,
`shell.log`, `events.log`, `notifications.log`), readable from the host.

## The repo

| Path | What |
|---|---|
| `bin/omabox` | the CLI: a link to `build/omabox`, the binary `install.sh` builds from `crates/omabox` (Rust) |
| `crates/omabox` | omabox's source (a package builds it with cargo and installs the binary at `bin/omabox`) |
| `share/` | runs inside the box: session, Hyprland config (`hyprland.lua`, a plain box's `plain.lua`), shell launcher |
| `tools/pointer`, `tools/keyboard` | virtual pointer and keyboard; `wtype` sends the wrong keys under Hyprland |
| `tools/wlfd` | hands an interactive box its one connection to your compositor |
| `tools/peek` | the live view-only window (`omabox peek`) |
| `tools/still` | waits in a box until its screen holds still or changes (`omabox wait`, `--wait`) |
| `tools/burst` | takes a `shot --burst`'s frames through one capture client (Hyprland's screencast events once a burst), drawing them on threads beside the taking; `omabox-burst frames` times the compositor's frames on one output for `omabox frames`; `omabox-burst place` keeps a tiled window's place while `shot --sizes` floats it |
| `tools/tree` | reads a window's accessibility (AT-SPI) tree in a box, as text (`omabox tree`) |
| `tools/events` | records a box's Hyprland events, stamped, from its start (`omabox events`) |
| `tools/notices` | records what reaches a box's notification server, and apps' unread counts, from its start (`omabox log notifications`, `wait notification`, `wait badge`) |
| `tools/transfer` | serves the FileTransfer portal in a box, so a file dragged or copied from one app to another arrives (the real service needs FUSE) |
| `tools/idlehold` | holds a desk box's idle off (one idle inhibitor on a bare surface with no role, which Hyprland counts as always seen), so your shell's idle timeouts never lock or blank it under an agent |
| `tools/polkit` | the stand-in polkit authority of `up --polkit`, on a system bus of the box's own, and its session shim |
| `tools/qtext` | preloaded into the box's shell: writes what it draws as text, for `omabox tree --layer` and `look plugin` (built where Qt 6 Quick's headers are) |
| `tools/relay` | carries an omabox command from inside ai-jail to the broker outside (`omabox broker`) |
| `tools/fixture` | the suite's own client: plain windows that log the input they get |
| `skill/` | the agent skill (Claude Code, Codex, OpenCode, pi, Hermes) that sends agents here |
| `skill-feedback/` | opt-in: the `omabox-feedback` skill, to report what omabox got wrong in your sessions ([CONTRIBUTING](../CONTRIBUTING.md#reporting-a-problem)) |
| `plugin/` | the bar widget |
| `test/run.sh` | the regression suite: real boxes, never the real desktop (`test/run.sh unit` is fast) |
| `test/docs.sh`, `test/mutants.sh` | the documents' links, citations and sizes; the security tests proven to fail without their checks |
| `NOTES.md` | the findings the code cites as "finding N", and dead ends: a file to search, not to read through |
| `spike/` | the original proof of concept |
