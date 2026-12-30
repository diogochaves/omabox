# Waiting on upstream

What omabox carries only until an upstream release has it. When one lands in Arch, drop the
workaround, re-run `./install.sh --check`, and move the entry to "Dropped" with the date.

## aquamarine: configure fix (PR #415)

- **Needed for:** headless boxes on an NVIDIA render node and confirm-close (a Wayland output made
  after the backend started, or whose parent is labwc: NOTES findings 4, 125). Everything else runs
  on the system's aquamarine.
- **Waiting for:** every system omabox supports to have a release containing commit `7bb8bdf4`
  ("wayland: fix configure not applying sometimes (#415)", 2026-09-22). **v0.16.0** (2026-11-01,
  soname `.so.15`) has it. Arch `extra` carries it since 2026-11-02, and Omarchy's stable channel since
  4.6 (2026-12-22: Omarchy 4.6.1, Hyprland 0.57.2-12.1, its own aquamarine 0.16.0-1.4). What is left is
  Omarchy 4.5 (Hyprland 0.56.2, aquamarine 0.15.1, `.so.14`), while it is supported
  ([docs/install.md](docs/install.md), "Which versions stay supported").
- **Until then:** `omabox setup --aquamarine` builds the source `AQ_SOURCES` names for the soname
  Hyprland links (`.so.14`: `7bb8bdf4`; `.so.15`: v0.16.0, `b77d6764`; finding 655) into a
  checkout's `build/prefix` (`install.sh` calls it) or `~/.local/share/omabox/aquamarine`; without
  one, `up` refuses what needs it, saying so.
- **Check:** `git -C build/aquamarine fetch -q --tags && git -C build/aquamarine tag --contains 7bb8bdf4`,
  then `pacman -Q aquamarine` at or past that tag, or a package patched with #415 (`OMABOX_AQUAMARINE=system
  omabox --version` says "patched with the fix": `AQ_FIX_SYMBOL`, finding 246). Once it is, `omabox
  --version` names the system's copy with no warning and `up` refuses nothing for want of it
  (`AQ_FIXED_AFTER` in `crates/omabox/src/install.rs`, 0.15.1: correct it if that release lacks the fix). The private
  build stays all the same while omabox carries patches of its own (held keys, the pointer's and the
  cursor's entries below: `setup --aquamarine` builds them whatever the system's copy has, finding
  247), on that release's commit (`AQ_SOURCES`' `.so.15` entry is v0.16.0's).
- **Then drop:** what is #415's alone, in `crates/omabox/src`: the refusals (`cmd/up.rs`'s on
  `u.aq.fixed`, `install.rs`'s `nvidia_needs_fix_in`, `cmd/config.rs`'s for `confirm-close`,
  `confirm_close_available_in`) and the confirm-close downgrade in `cmd/up_box.rs`, with `Aq`'s
  `fixed`, `lacks` and `howto`, `AQ_HOWTO` and `AQ_FOLDER_HOWTO`; `ready.rs`'s `aq_unfixed`; the fix's
  detection (`AQ_FIX_SYMBOL`, `AQ_FIXED_AFTER`, `aq_has_fix`, `aq_ver_fixed`, and their checks in
  `t_unit_aquamarine`); `aq_unfixed` and `box_aq_unfixed` in the suite. Keep
  `confirm-close.sh`'s fallback. Only once omabox's own patches are gone too (below), the
  private build itself: `setup --aquamarine` (`cmd/setup.rs`'s `aquamarine`, `aquamarine_said`,
  `aq_note`, `aq_tools_missing`), the private-build half of `aq_pick_env` (`AQ_SOURCES`,
  `aq_private_dirs`, `aq_incompatible`, the stale-soname note) and `paths::aq_user`, the `/opt/omabox/lib` bind and `LD_LIBRARY_PATH` in `share/start-hyprland.sh`, the
  aquamarine step and its build packages in `install.sh` (cmake, ninja, hyprwayland-scanner, ...),
  `OMABOX_AQUAMARINE` in the suite, and the mentions in AGENTS.md, CONTRIBUTING.md,
  docs/install.md and the skill's `ref/` pages.

## aquamarine: keys held when keyboard focus leaves (not submitted)

- **Needed for:** interactive boxes: a key held when the box's window loses focus stays down in the
  box (NOTES finding 132).
- **Waiting for:** an aquamarine release that releases held keys on `leave`. omabox does not plan to
  submit the patch itself; if someone fixes it upstream, check the fix with `t_held_keys`.
- **Until then:** `patches/aquamarine/0001-*.patch`, applied by `setup --aquamarine` on top of
  each of `AQ_SOURCES`' commits (its `build` names the result). Boxes on the system's aquamarine keep the bug, #415 or
  not (no system copy can be seen to carry the patch: finding 247).
- **Then drop:** the patch, `+keys` in `AQ_SOURCES`' builds (and the suite's checks for it); with no other
  patch left (the pointer's and the cursor's, below), the `git apply` loop in `cmd/setup.rs`'s `aquamarine_said`, the
  builds (back to commits) and the old-build note in `aq_note_text`; `t_held_keys` then checks any aquamarine
  that has the fix.

## passt: `pasta --no-pidns`

- **Needed for:** simpler bookkeeping of every top-level box, which runs behind pasta (NOTES findings
  44, 45, 89). Not for correctness: without it, pasta adds its own pid namespace, so bwrap's
  `child-pid` is in pasta's numbering and omabox looks up the host pid itself.
- **Released:** commit `588b545` ("pasta: Add --no-pidns to keep spawned command in caller's PID
  namespace", 2026-09-06) is in passt `2026_10_02`. On 2026-12-22 Omarchy's stable channel has that
  one, Arch and Debian sid `2026_12_04`, openSUSE Tumbleweed `2026_10_02`; Fedora's was not looked at.
  The simplification below is not done yet.
- **Check:** `pasta --help | grep -- --no-pidns`.
- **Then drop:** in `crates/omabox`'s `boxes.rs`, `pasta_pid` and the `pasta.pid` branch of `box_pid`
  (`child-pid` is the host's pid then), and with them the box's `pid` file; add `--no-pidns` to
  `pasta_args` (`net.rs`). Also: the `pid` mentions in docs/architecture.md, AGENTS.md's teardown line,
  `pasta_pid` in SECURITY.md, `t_isolated_no_pidfile`, and `t_stale_pid`'s "a stale pasta.pid reads dead".
- **Stays:** `box_pasta`, and the `-P` file it reads. The protected ports' rule is changed through it
  (`Entry::pasta`, `enter.rs`), the reaper watches it (`cmd/reap.rs`), and `up` and `kill_box` find by it a
  box that has no `info.json` yet (`cmd/up_box.rs`, `teardown.rs`). So `t_race`, `t_pasta_dies` and
  `t_stale_pid`'s other pasta.pid checks stay as they are.
- **Check then:** `pasta_command`'s step over pasta's own init (#654): with no pid namespace there may be
  none. pasta stays bwrap's parent, so `--die-with-parent` stays. Test headless connected and isolated
  boxes, and an interactive one on the real desktop (with the user's go-ahead): a stand-in cannot
  run an interactive box behind pasta (NOTES finding 89).

## Hyprland: a nested Hyprland ignores its window being resized

- **Needed for:** interactive boxes following their window's size.
- **Waiting for:** a fix; not reported yet. Brief with repro, source locations and a fix hypothesis:
  `docs/hyprland-nested-resize-bug.md`.
- **Workaround:** a size watcher in `share/hyprland.lua` that reloads the box's config (NOTES finding
  28; brief black flicker).
- **Then drop:** that watcher, after checking a resize in an interactive box.

## Hyprland: a nested Hyprland puts the pointer over its whole layout

- **Needed for:** an interactive box with more monitors: the pointer in a monitor's window (NOTES
  finding 238).
- **Waiting for:** Hyprland 0.56 to leave the supported ones (Omarchy 4.5's). 0.57 maps an absolute
  pointer event to the output it names (finding 655), so its builds leave this patch out: only
  `AQ_SOURCES`' `.so.14` one has it. Hyprland 0.56.2's `src/devices/Mouse.cpp` passes aquamarine's `SWarpEvent` on
  without its `output`, and `CPointerManager::warpAbsolute` maps the point over the box around every
  monitor (a pointer has no `m_boundOutput` setting), so a point of any window but a lone one lands
  in the wrong place: the middle of each of three windows put the box's pointer at (1600, 1079).
- **Until then:** `patches/aquamarine/0002-*.patch` (`AQ_SOURCES`' `+layout`): aquamarine reads each
  output's box in the layout from the file `AQ_WAYLAND_LAYOUT` names (the box's
  `share/hyprland.lua` writes it at each layout change; `share/start-hyprland.sh` sets the variable
  for interactive boxes) and gives the point in the whole layout's terms. omabox-specific: not to
  submit. Boxes on another aquamarine keep the bug; `monitor add` says so.
- **Then drop:** the patch, `AQ_WAYLAND_LAYOUT` and `write_layout` in `share/hyprland.lua`,
  `+layout` in `AQ_SOURCES`' builds and in `monitor_add_window`'s note; `t_monitors_window`'s pointer check
  then checks any build.

## aquamarine: the cursor hidden over one output's window by another's (not reported yet)

- **Needed for:** an interactive box with more monitors: your cursor going from one monitor's window
  into another's (NOTES finding 239).
- **Waiting for:** an aquamarine whose Wayland backend sets the cursor only from the output the
  pointer is in; not reported yet. In `src/backend/Wayland.cpp` (at `7bb8bdf4`),
  `CWaylandOutput::setCursor(nullptr)` sends `wl_pointer.set_cursor(serial, NULL)` even from an
  output whose window the pointer has left (its serial 0 since `leave`). All outputs share one
  `wl_pointer`, and the parent takes the request from the client that has pointer focus, so when the
  nested compositor hides its cursor on the output the pointer left, the parent hides it over the
  window it entered. Showing a cursor already checks the serial; hiding does not. Any nested
  compositor with more than one Wayland output can hit it, so this one is worth reporting, with the
  patch as a PR.
- **Until then:** `patches/aquamarine/0003-*.patch` (`AQ_SOURCES`' `+cursor`): the hide only from the
  output with a serial, and `onEnter` on an output with no cursor sends `set_cursor(serial, NULL)`
  (before, it sent nothing, and the parent's cursor or the surface's last image stayed). Boxes on
  another aquamarine keep the bug; `monitor add` says so.
- **Then drop:** the patch, `+cursor` in `AQ_SOURCES`' builds and its note in `monitor_add_window`;
  `t_monitors_window`'s cursor check then checks any build.

## aquamarine: no way to set a Wayland output's app_id (not reported)

- **Needed for:** an interactive box's monitor windows kept off your workspace (NOTES finding 429).
  Each gets a host rule of its own, which needs a class of its own to match.
- **Waiting for:** an aquamarine that lets its consumer choose a Wayland output's app_id (in
  `src/backend/Wayland.cpp` at `7bb8bdf4`, every output's toplevel is `sendSetAppId("aquamarine")`),
  and a Hyprland that passes one through, e.g. `output create wayland NAME [APPID]`. Not reported;
  whether it is worth proposing is the maintainer's call.
- **Until then:** `patches/aquamarine/0004-*.patch` (`AQ_SOURCES`' `+appid`): with
  `AQ_WAYLAND_APP_ID_FILES=PREFIX`, an output NAME whose file PREFIX+NAME holds a token gets the
  app_id `aquamarine-TOKEN`. Interactive `monitor add` and `up --interactive --monitor` are refused on
  any other aquamarine.
- **Then drop:** the patch and `+appid` in `AQ_SOURCES`' builds; `monitor_add_window` names its class through
  the new way instead of the token file.

## Omarchy: its aquamarine changes the ABI under the same soname (no change planned)

- **Needed for:** omabox's own aquamarine fixes on Omarchy 4.6, whose Hyprland is built against
  Omarchy's own aquamarine (`0.16.0-1.3` and later): six patches on v0.16.0, one of which adds a virtual
  `IOutput::showsAdoptedPicture` (larger vtables, same `libaquamarine.so.15`). A plain v0.16.0
  build cannot back that Hyprland (NOTES findings 766, 767).
- **Waiting for:** an aquamarine release with Omarchy's patches (its PKGBUILD: "None is in a hyprwm
  release yet: drop each once one carries it"), and Omarchy back on it.
- **Until then:** `patches/aquamarine/omarchy/` (copied from omarchy-pkgs `43d59acb`, its README),
  the `.so.15` source in `AQ_SOURCES` marked `omarchy` (`+omarchy`), which `setup --aquamarine`
  builds when Hyprland's own aquamarine exports that method. When Omarchy changes its patches, copy
  them again: a build on the old ones that no longer fits is skipped by the vtable check (finding
  766) and `doctor` says no omabox build fits. They have changed since: `0.16.0-1.4` (stable on
  2026-12-22) adds a seventh (a GBM fallback for display-only devices, in the DRM renderer), and
  `0.16.0-2.3` (edge) eleven for its boot splash, which change public headers too: not copied yet.
- **Then drop:** the folder, that source and `+omarchy`, and `aq_source_for`'s marker (with no other
  downstream, `aq_source` alone).

## Omarchy: the shell's crash dialog takes focus (not reported yet)

- **Needed for:** driving a box after its shell crashed. Quickshell's crash reporter opens a dialog
  (class `org.quickshell`, title `quickshell`) that takes focus; a following `omabox keys` Return hit
  its "Open report page" and opened a browser in the box (NOTES finding 183).
- **Waiting for:** Omarchy keeping that dialog from opening or from taking focus. Checked on 4.0.4-1
  and `quattro` 81145eb (2026-10-05): the shell is relaunched by `omarchy-launch-shell` (about 1.5 s
  after a crash within Quickshell's 10 s window), the dialog still opens, and no window rule covers
  it. Not reported upstream yet.
- **Until then:** `share/hyprland.lua`'s `window.open` hook closes the reporter's window (its environ
  has `__QUICKSHELL_CRASH_DUMP_PID`).
- **Then drop:** nothing while omabox supports an Omarchy without the fix: the hook costs nothing
  when no dialog opens.

## Omarchy: idle timeout 0 means off (#12538): no change planned

- omabox sets `idle.screensaver` and `idle.lock` to 1000000 s in a box's `shell.json` (NOTES
  finding 51). `quattro` 7901d7d (merged 2026-10-04, after v4.0.4) makes 0 mean off, but on 4.0.4
  and before, 0 starts the screensaver and lock at once. 1000000 holds idle off on both, and stays
  under the Qt timer's limit of about 24.8 days (#13920). Do not switch to 0 while omabox supports
  4.0.4, an installed one or an `--omarchy` tree that old.

## Omarchy: `plugin enable` right after `rescanPlugins` (#9304): no change planned

- setup's widget prompt (`cmd/setup.rs`'s `widget` in `crates/omabox`) retries `omarchy plugin enable` (20 x
  0.2 s) while it says "is not known": `rescanPlugins` returns before the shell has discovered the
  plugin (NOTES finding 133). Upstream: #9304 and #11115, with fixes in #11117, #11118 and #7754 (a
  targeted `discoverPlugins`; `plugin add --enable` discovers first). The retry is harmless where
  that is fixed: keep it. If #7754 lands, `discoverPlugins` could replace rescan plus retry, only
  where the shell has the method (`t_unit_omarchy_contract` can tell).

## Could be reported (nothing waiting on it)

- aquamarine: fixed protocol versions (NOTES finding 2).
- passt: in a strong `-t` auto rule (`1-65535,auto`, `32768-60999,auto`), a port pasta cannot bind
  on the host (another namespace's forward holds it) stops the namespace's later ports, on each
  rescan, while it is held (`fwd_sync_one` returns -1; a weak rule skips the port). Standalone
  repro, no omabox: two pasta namespaces. omabox uses `auto`, which is weak, plus a
  strong rule for the ephemeral range only, where the bug remains (NOTES finding 156). A weak
  explicit range, or a skip in auto rules, would let that rule go too.

## Dropped

(none yet)
