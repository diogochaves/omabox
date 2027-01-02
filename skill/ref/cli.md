# omabox: exit codes and JSON

The safety rules are in `SKILL.md` ("Never"), some spelled out here; nothing here relaxes them.

Read it for what an exit code means, or the fields of a command's `--json`.

Sections:

- Exit codes
- JSON

## Exit codes

The same in every command (`omabox help exit-codes`):

| Code | Means |
|---|---|
| 0 | Done, or the condition held (`wait`, `events --until`; `check run`: nothing changed). `press`: it went out, also when the window could not be listed after it (said). |
| 1 | It ran and failed, or the answer is no: no such box up, a refusal, `wait`'s `unknown` (the box went down), `tree` or `controls` finding nothing (or reading nothing published), `tree --absent` finding it, `wait tree --gone --window-stays` when the window closed, `which`'s `not in a box`; `check`: a checkpoint changed; `sheet`: a picture missing or damaged (named), no sheet made. |
| 2 | Called wrong: an unknown option or command (the nearest one is named: "did you mean --window?"), a value missing or not of its form, a word too many or too few. The message says which, and `omabox help CMD`: fix the call, do not retry it. Also `--window SEL` matching no window or several (they are listed), `which PID` for a process gone, every error of `check`'s. |
| 3 | `press`: no control matched, several did (they are listed), or a number is stale or retired: list again with `omabox controls`; `press --text` on a combo box: no such option (they are listed); `controls --find --scroll`: several found. `check run`: the scenario itself failed. |
| 4 | `check run`: no baseline to compare with. |
| 75 | The box is lent to the user (`peek --take`, `ask`'s button): your input is refused, nothing sent. `omabox wait released` waits for it to be given back. |
| 124 | Not in time: `wait`, `--wait` (keys, click, scroll, drag, `run -d`), `press` (the screen did not settle), `events --until`; `tree --absent`: no whole read, so not known. |
| 125 | `run`: omabox's own failure (no box, a bad option, a throwaway that did not start, the box going down while the command ran), never the command's. |
| 126, 127 | `run`: the command could not be run / was not found in the box. |
| N | `run`, `hyprctl`: the command's own status, passed through; `run -d`: the job's, when it ended at once (`--wait`: before the screen settled). |
| 128+N | Ended by signal N (130: Ctrl-C). |

An option that takes a value takes it as `--opt VALUE` or `--opt=VALUE`, in every command.
A form on its way out still works for one minor release, with a warning on stderr (`omabox:
deprecated: OLD: write NEW`): write NEW from then on. It is refused (2) after that; `OMABOX_STRICT=1`
refuses it at once (2), for CI.

With `--json`, an error is also one object on stdout (the line on stderr stays, and so does the exit
code): `{"error": {"exit", "code", "message", "hint"}}`, with `delivered` and `retry` for `keys`,
`click`, `scroll` and `drag` (the JSON table's `error` row). A refusal of theirs before any input went
out ends in `(nothing sent)` on stderr.

## JSON

What `--json` gives, by its top-level fields. These are kept from 1.0: a field may be added, never
renamed, dropped or given another type; read the ones you need by name. Field order, whitespace and
the words inside `message` are not part of it. Snake_case everywhere; rectangles are `x`, `y`, `w`,
`h`; durations seconds; sizes in kB (`_kb`). One object or array on stdout unless said "a line each".

| Command | Shape |
|---|---|
| `error` (any command's `--json` when it fails without its own document) | `{"error": {...}}`: `exit` (the exit code), `code` (`no_box`, `box_dead`, `box_expired`, `no_window`, `ambiguous` (a selector matching several windows), `covered`, `out_of_view`, `stopped`, `lent` (75: the box lent to the user, `peek --take`), more to come; else `usage` for 2, `timeout` for 124, `failed`), `message` (the line said on stderr), `hint` (its way out, a command or an option; null for none); `keys`, `click`, `scroll` and `drag` add `delivered` (`none`: refused before any input went out; `sent`: some may have) and `retry` (`safe` only for `none`) |
| `up --json`, `ls --json` | a box (an array of them for `ls`): `name, state, mode, size, scale, created, dir, net, allowed, addrs, idle, plugins, plugin_status, bar, theme, render, monitors, hyprland_version, quickshell_version, omarchy_version, aquamarine, clean, starter, hung, peeking, keys_to_box, shell_state, shell_crashes, orphan` and more |
| `jobs --json` | an array, oldest first: `pid, age` (seconds), `processes, log, argv` |
| `windows --json` | an array: `address, stableId, class, title, initialClass, initialTitle, pid, workspace, workspace_id, x, y, w, h, at, size, floating, pinned, fullscreen, maximized, fullscreenMode, xwayland, active, onscreen, cover, layers` (Hyprland's own names kept: selectors use them; `workspace` is the name, `workspace_id` (ours, so snake_case) the number, which a named workspace keeps; `fullscreen` is true only when really fullscreen (the whole screen, no bar), `maximized` when maximized (the work area, the bar kept), `fullscreenMode` the same as one word: `none`, `maximized`, `fullscreen`; before 1.8.0 `fullscreen` was true for both, `fullscreenMode != "none"` is that); each of `layers`: `namespace, pid, layer, x, y, w, h, at, size, monitor, certain, span` (`certain` false: a layer spanning the screen, which may take input only where its items are, so it may not cover the window at all; `span` then says how: `screen`, or the edge a full-height or full-width strip is at, `right`, `left`, `top`, `bottom`, else `height` or `width`; null on a certain one) |
| `tree --json` | an array of nodes: `depth, role, name, states`, and `text, value, x, y, w, h, path` when known; with `--absent` one object: `absent` (true, false, or null: not known), `read` (`whole`, `part`, `none`), `read_why` (null when whole), `found` (the lines holding it) |
| `controls --json` | an array of the controls printed: `n` (the box's number for it), `bus, path` (the accessible's bus name and object path: opaque), `role, name, value` (null: none; a password field's only its length; a combo box's the option it holds), `description` (only of one with no name: its tooltip), `states, x, y, w, h` (the window's coordinates; the screen's for a layer), `in_view` (false: scrolled out of its viewport, or past the window's edge), `visible` (`x, y, w, h` of the part that shows, where a pointer reaches it, or null), `in` (the row, tab or dialog it sits in, or null), `how` (`how`: action, select, pointer, disabled or refused; `action, index` with action). A layer's text item: role `text item`, `bus` and `path` empty, `how` pointer |
| `press --json` | one object: `how` (`way`: action, select or pointer, and with `--text`/`--enter` fill, keys, choose or enter; `did`, as the helper says it; `answered`; `at` [x, y] for the pointer; `enter`: Return typed), `control` (as `controls --json` gives it, before the press), `new` (controls, as `controls --json`), `changed` (each `n, role`, and `name`, `description`, `value`, `states`, `in` as [old, new] or null), `gone` (each `n, role, name`), `unchanged` (a count of controls), `texts` (the texts beside them: `changed` each `role, old, new, in_view`, `new` and `gone` each `role, text, in_view`, null as the controls' are, `in_part` a count of long ones compared in their first 4000 characters; null: not compared), `screen` (`changed`, `at` where it last did; null: not watched), `read` (`whole`, or `part`: a read was cut short, `read_why` says which, and `new` or `gone` is null, not known; or `none`: the window could not be read after the press, which went out: exit 0, `read_why` why), `focus_moved` (`window, address, controls, texts, whole`, or null), `opened_not_focused` (the same, for a window the control's app opened that has not the focus; `focus_moved` is null then), `also_opened` (each other window the app opened, `window, address`; empty when none, null when not looked at), `closed`; the difference's keys, `also_opened` and `closed` null with `--no-changes` |
| `ask --json` | one object: `asked` (true), `box`, `id` (the notification's); without `--wait` `timeout_secs`; with `--wait` `answered` (the button was pressed and the lend that followed has ended), `lent_secs` (null unless answered), `ended` (given back, timeout, expired, dismissed, closed, server gone, box gone, replaced, bus lost, lend failed, still lent). Neither says the user did what was asked |
| `tray --json` | an array of items: `id, title, status, category, service, path, menu` (null: none), `item_is_menu, rows` (each `id, label, role, enabled, visible, toggle, checked, rows`); `tray menu --json`: one item |
| `pixel --json` | a line each point: `x, y, hex, r, g, b` |
| `find --json` | `image, similar, matches` (an array in reading order: `x, y, w, h, middle` ([x, y]), `score`, and `window` (`address, x, y`: the window's own coordinates) with `--window`), `more` (true: past 1000, not all listed), `best` (the best place seen, a match's shape, null for none), `near_tie` (a scaled template's one match with another place within 0.05 of it: that place, a match's shape; null for none) |
| `lua --json` | a line each value Lua returned (any JSON value) |
| `wait --json`, `--wait --json` | `result, condition, message, elapsed`; still/change/settle add `first_change, last_change, change, late_changes, ignored, frames, blinking`; window/layer/job/log/tree/until add `detail`; `log LOG` also `log, offset` (where the line found ends: the next wait's `--since`; null for hyprland); `notification` also `log, offset, notification` (the record, as `log notifications --json` has it; null when none came); `badge` the same with `badge`; `for` has `detail` null; `--expect` adds `expect` (`tree, met, detail`: `met` null when the screen did not settle); `--tree` adds `tree` (`window, changes, why`: each change `kind` changed, appeared or vanished, `role, name, path, line`, and `name_was, text, value` (`from, to`), `states_added, states_removed, hidden, inside` when they apply, `name_past, text_past, value_past` (`length, end`, each `from, to`) for a change past the 4000th character; `changes` null and `why` when there was no tree to compare; both when a read was cut short, nothing said to have vanished or appeared, or a long text was not compared to its end); an action's `--wait` adds `changes` (an array, `[]` none, null not read: each `kind`, more kinds may come, ignore unknown ones), `target` (`kind` window, layer or none, `window, namespace, at, certain`: false when a layer spanning the screen over the point may have taken it), `events_since` (an `events --since` offset), and for keys, click, scroll and drag `delivered` (`verified`: the change was seen; `sent`: sent, nothing seen) and `retry` (always `unsafe`: look first); still/change and an action's `--wait` add `not_responding` (one object an app Hyprland holds as not responding: `app, pid, windows, dialog, since, message`; `[]` none); `run -d --wait --json` adds `job` (the job's pid, printed alone otherwise) and `handed_off_to` (the open window a command that ended with 0 handed off to, focused or retitled with no window of its own: `address, class, title, workspace`; null otherwise) |
| `events --json` | a line each event: `time, event, data`; `--mark --json`: `mark, offset` |
| `log notifications --json` | a line each record: `time, event` (notify, close, closed, action, badge, omabox); notify: `id` (null: none came), `error` (null, or why there is no id), `serial` (the call's, when it wanted a reply), `reply_time` (only when the id came after the 5 s the recorder waits: joined from the late reply's own line), `sender, app_name, replaces_id, app_icon, summary, body, actions` (each `key, label`), `hints` (a basic value each; a structured one, image-data, as its D-Bus signature), `expire_timeout`; close: `id, sender`; closed: `id, reason` (1 expired, 2 dismissed, 3 CloseNotification); action: `id, action`; badge: `sender, app, count, visible` (`count`, `visible` null when the app left it out); omabox: `note` |
| `log missing --json` | a line each missing program, the most tried first: `program, count, callers` (each `process, pid` (null when it came from a log), `command` (the shell's command line, or the run -d job's; may be empty), `from` (`hook`, or the log: `shell`, `apps`, `journal`, `run PID`...), `count`) |
| `log commands --json` | a line each command run against the box: `time, box, command, args` (the words, `<hidden: N bytes>` or `KEY=<hidden>` for what is never logged), `read` (it only looked), `exit, secs, pid, ppid, jailed`; `session` (the agent's, when known), `jail` (when jailed), `error` (its last line, when it failed) |
| `shot --json` | `path, kind` (screen, region, monitor, window, layer), `region` (the part taken: layout coordinates, a window's own for a window), `image` (`w, h`), `scale` (image px per layout px), `window, layer` (`--layer`: `address, namespace, pid, level, monitor, x, y, w, h`), `monitor, fit, zoom, grid` (`--grid`: `n, margin, file` (`w, h`), `columns` (`name, x, w`), `rows` (`name, y, h`)), `changed` (`--changed`: `result` changed, nothing or whole, `since, why`) |
| `check run --json` | `result` (same, changed), `base, shots, report, report_scaled, setup, only, counts` (`skipped`: not named by `--only`), `checkpoints` (each `id, result, as, size, regions, holes, tree, specks, marked, approved_holes, still`); exit 3 or 4: `result` failed or no_baseline |
| `check diff --json` | `result, size, regions, specks, marked, report, report_scaled` |
| `record status --json` | `recording, stopped, monitors, fps, file, audio, started` |
| `record stop --json` (and `record --json -- ACTION`, `record --json --for`) | `file, sheet` (null without `--sheet`), `shared` (as `gpu --json`'s, or null) |
| `mode --json` | `name, mode, scale` |
| `window --json` | the window, as an element of `windows --json` |
| `scene --json` | `ok`, `show` (the workspace shown), `focus` (the scene's window focused, or null), `windows` (the file's order: `name, address, opened` (false: its window was there already), `ok, problem` (null, or what it is instead), `workspace, floating, pinned, at, size`) |
| `dock --json` | `enabled, position, autohide, visibility` (Omarchy 4.6's: always, first-app, hidden, off; null on 4.5), `monitors` (each `name, workspace, layout, fullscreen, maximized` (true or false: a window so on its workspace), `occupied` (the workspace has a window), `layer` (`at, size`, or null), `state` (shown, tucked, hidden, off, none), `input` (icons, edge, none)) |
| `monitor list --json` | an array: `name, mode, scale, x, y, workspace` (`dropped` for one `output drop` took) |
| `gpu --json` | `box, seconds, source, render, percent, engines`, `shared` (what else drew on the GPU over the span: `gpu, seconds, counted` (engine time), `sampled` (NVIDIA's pmon samples), `source` (`drm fdinfo`, `nvidia-smi pmon` or null), `boxes` [`box, percent`], `desktop` [`compositor, percent`] or null, `elsewhere_percent`; a percent null only where there is no figure: `frames` and `record` on NVIDIA) and more |
| `frames --json` | `box, output, mode, refresh_hz, refresh_ms, seconds, frames, intervals, fps, frame_ms` (`median, p95, p99, max, mean`; null with nothing timed), `late` (`over_ms, count, percent, refreshes_skipped, unsure, during_action, during_hold`: the last two with `-- ACTION` only), `cadence` (null, or a steady pace slower than the refresh: `hz, ms, refreshes, every, share`; `every` N when it is every Nth refresh), `action_start_ms, action_end_ms` (on the clock of `times_ms`; null without an action), `shared` (as `gpu --json`'s), `pauses` (`over_ms, count, seconds, longest_ms`), `interactive, software, notes, render, times_ms` and more. With `-- ACTION`, the action's output goes to stderr, so stdout is this one document: pipe stdout alone to `jq`, never `2>&1` |
| `cpu --json` | `box, seconds, settle, cores, percent, processes, total` and more |
| `audio --json` | `box, seconds, sound, sound_s, peak_db, rms_db, spans, levels` and more |
| `polkit ask --json` | `result` (authenticated, not-authenticated, cancelled, timeout, agent-gone, no-agent), `tries, wrong, agent, path, action, why`; `polkit agents --json`: an array, `subject, name, path, fallback` |
| `ports --json` | an array: `box, port, addresses, process, host` |
| `path --logs --json` | `{NAME: PATH}`, each log there is |
| `saves --json` | an array: `name, box, saved, size, size_kb, keyring` |
| `diff --json` | `box, from` (a snapshot, or `seed`), `to` (`now` or a snapshot), `changes` (each `path, change` added/changed/removed, `type, area, what, target, inside`), `left_out, cut` |
| `config --json` | `workspace, confirm_close, bar_icon, gpu, shot_fit, protect_ports, desktop, confirm_close_available, version, gpus, gpu_auto, gpu_now, hyprland` (OMABOX_HYPRLAND's path, or null) |
| `calibrate --answer --json` | `result` (one, fit, up, none), `card, marks, scale, fit, fit_size, error_px, worst, off, shot_fit` |
| `which --json` | `pid, box, by` (pidns or env; `box` null: not in one) |
| `pid --json` | `box, process` (hyprland or shell), `pid` (the host's), `box_pid` (the box's own) |
| `--version --json` | `version, aquamarine` (`kind, version, fixed, message`), `hyprland` (null, or with OMABOX_HYPRLAND set `given, binary, message`) |
| `doctor --json` | `ok, os` (`id, id_like, family`: null for one omabox has no package names for), `checks` (an array: `id, status` ok, info (what this machine is: no Omarchy), warn or fail, `found, fix` an array of lines), `smoke` (null without `--smoke`; else `ok, box, shot, error`) |
| `aur ls --json` | an array, one per AUR build omabox keeps: `name, pkg` (`aur/NAME`, what `--pkg` takes), `version, pkgbase, commit` (the AUR commit built), `built, file, signed` (always false) |
