# How omabox works

The process tree of a box, the repo's layout and where a box keeps its files. Back to the
[README](../README.md).

```
[pasta]                        boxes behind pasta: connected (default), or isolated (--allow ports)
└ bwrap (pid/ipc/uts namespaces, fake HOME, private /run/user/$UID and /tmp)
  └ share/session.sh           the session: private bus (dbus-daemon), keyring, PATH, env
    ├ [systemd --user]         --systemd only (in its own delegated cgroup scope)
    ├ [pipewire, wireplumber]  --audio only (and pipewire-pulse): a null sink, a silent mic
    └ labwc, headless          invisible parent compositor
      └ Hyprland, nested       Omarchy's config, or a plain box's own; screen = a headless output of any size
        ├ quickshell           the Omarchy shell (not with --no-shell), or a plain box's --shell CMD
        └ your app             via `omabox run` (nsenter into the box)
```

In interactive mode, labwc is left out: Hyprland runs inside your Hyprland through a single
Wayland connection.

A box is Omarchy's or plain (`--desktop`; plain where Omarchy is not installed). The same
`share/hyprland.lua` runs in both: Omarchy's bootstrap, the box HOME's Hyprland modules and toggles
on Omarchy, `share/plain.lua` (Hyprland's defaults, your keyboard layout, a terminal and a close
bind) on plain, then what every box needs. A plain box sees an empty `/usr/share/omarchy`, and its
shell, if any, is the command `--shell` names. A desk box (`--desktop desk`) is a plain one
whose fake HOME is mounted at your HOME's own path instead of `/home/sbx`, so settings that name
files by absolute path find them; its folder on the host is the same as any box's
(`~/.cache/omabox/NAME/home`), and none of your HOME's files are in it. `--hyprland DIR` runs another
Hyprland version from a folder: its libraries first, its `hyprctl` bound over the box's.

| Path | What |
|---|---|
| `bin/omabox` | the CLI: a link to `build/omabox`, the binary `install.sh` builds from `crates/omabox` (Rust) |
| `crates/omabox` | omabox's source (a package builds it with cargo and installs the binary at `bin/omabox`) |
| `share/` | runs inside the box: session, Hyprland config (`hyprland.lua`, a plain box's `plain.lua`), shell launcher |
| `tools/pointer`, `tools/keyboard` | virtual pointer and keyboard; `wtype` sends the wrong keys under Hyprland |
| `tools/wlfd` | hands an interactive box its one connection to your compositor |
| `tools/peek` | the live view-only window (`omabox peek`) |
| `tools/still` | waits in a box until its screen holds still or changes (`omabox wait`, `--wait`) |
| `tools/burst` | takes a `shot --burst`'s frames through one capture client (Hyprland's screencast events once a burst); `omabox-burst frames` times the compositor's frames on one output for `omabox frames` |
| `tools/tree` | reads a window's accessibility (AT-SPI) tree in a box, as text (`omabox tree`) |
| `tools/events` | records a box's Hyprland events, stamped, from its start (`omabox events`) |
| `tools/notices` | records what reaches a box's notification server, from its start (`omabox log notifications`, `wait notification`) |
| `tools/idlehold` | holds a desk box's idle off (one idle inhibitor on a bare surface with no role, which Hyprland counts as always seen), so your shell's idle timeouts never lock or blank it under an agent |
| `tools/relay` | carries an omabox command from inside ai-jail to the broker outside (`omabox broker`) |
| `skill/` | the agent skill (Claude Code, Codex, OpenCode, pi, Hermes) that sends agents here |
| `skill-feedback/` | opt-in: the `omabox-feedback` skill, to report what omabox got wrong in your sessions ([CONTRIBUTING](../CONTRIBUTING.md#reporting-a-problem)) |
| `plugin/` | the bar widget |
| `test/run.sh` | the regression suite: real boxes, never the real desktop (`test/run.sh unit` is fast) |
| `NOTES.md` | design notes: architecture, findings (cited in the code as "finding N"), dead ends |
| `spike/` | the original proof of concept |

Boxes live in `$XDG_RUNTIME_DIR/omabox/<name>/` (`omabox path`): `box.json` (its options),
`info.json` (bwrap's pids; `pid` and `pasta.pid` for a box behind pasta), `run/` (the box's runtime
dir, its `/run/user/$UID`: `omabox path --run`; the host's own is your real session's), `used` (idle clock), `reaper.pid` (the process that takes it down when idle; the next command starts another when it is gone), `events.marks` (`omabox events --mark`), `reap.log`, `box.log`. The box's HOME (`home/`, `omabox path --home`, on disk in
`~/.cache/omabox/<name>/home`, removed on `down`) and logs are readable from the host.

## Architecture

```
$XDG_RUNTIME_DIR/omabox/<name>/   box dir: run/ (the box's /run/user/$UID), home/ (-> ~/.cache/omabox/<name>/home),
                                  box.json (options, net, pidns), info.json (bwrap child-pid), pid + pasta.pid
                                  (boxes behind pasta), used (idle clock), launch.sh, box.log, reap.log,
                                  shots.tsv (what each shot is of, for click --in: 81), layouts.tsv (a
                                  screen shot's desktop and pointer then: 592)
[systemd-run --user --scope]      --systemd only: a delegated cgroup the box's user manager owns (61)
[pasta]                           top-level boxes: own netns, connected (default) or isolated (44, 45, 89);
                                  none for --net host (the host's netns, asked for by name: 706);
                                  a nested connected box gets bwrap's --unshare-net instead (net: none)
bwrap sandbox            fake HOME=/home/sbx, private /run/user/$UID and /tmp, pid/ipc/uts namespaces
│                        binds: /usr /etc /sys ro, the repo + ro-bind file + --ro-bind ro, mise installs ro,
│                        --hyprland's and --quickshell's folders ro (116, 358),
│                        one render node (plus its NVIDIA render-side nodes on NVIDIA);
│                        an interactive box every render node (95),
│                        share/ → /opt/omabox/share, a private aquamarine (125) →
│                        /opt/omabox/lib, keyboard/pointer → /opt/omabox/bin, --plugin dirs ro →
│                        ~/.config/omarchy/plugins/<id>, --overlay dirs (discarded writes); every source
│                        and DEST checked (refuse_src/refuse_dest, finding 63)
└ share/session.sh       the session (bwrap's init is PID 1): private session bus (dbus-daemon, or
  │                      systemd's dbus.service with --systemd), omabox-notices on it (680),
  │                      gnome-keyring, PATH, env, then:
  ├ [systemd --user]     --systemd only
  └ labwc -S (headless)  invisible parent compositor (WLR_BACKENDS=headless, 1 output); ends with Hyprland
    └ Hyprland (nested)  real Omarchy config minus autostart, or a plain box's plain.lua (645, 656);
      │                  LD_LIBRARY_PATH → patched aquamarine when one is used (finding 125);
      │                  /usr/bin/Hyprland, or --hyprland's build or folder (116, 644)
      ├ HEADLESS-2       screen on AMD/Intel; WAYLAND-1 bootstrap disabled
      │ WAYLAND-1        screen on NVIDIA; labwc's private headless output is resized to --size
      ├ quickshell       the Omarchy shell (bar, menu, tray host, notifications): share/shell.sh;
      │                  on a plain box only `--shell CMD`, all CMD starts (652, 659);
      │                  not with --no-shell; /usr/bin/quickshell, or --quickshell's build (358)
      ├ keyboard, pointer --hold: idle devices so focus changes work (41)
      └ apps             `omabox run [-d]` (nsenter into the namespaces, Hyprland's env)
interactive: no labwc; Hyprland nests in the host Hyprland through one fd (tools/wlfd, WAYLAND_SOCKET),
             launched by the host's hl.exec_cmd with rules → workspace 9 silent; WAYLAND-1 is the screen
```

Driving it from the host is `omabox` (`omabox help`): `hyprctl`, `grim` (shot), the keyboard, the
pointer and `omabox-still` (`wait`, finding 82) all run inside the box's mount namespace (`nsenter -U -m`), so they only ever see the box's
sockets (finding 63). The spike's manual way (a symlinked runtime dir, `wtype`, the pointer run from a
host shell) is history and unsafe: `wtype` sends the wrong keys (13), and a tool run from a host shell
drives the real desktop; both tools now refuse to run outside a box (where `/opt/omabox/share` is
no mount point, or the system bus is there: finding 177).
