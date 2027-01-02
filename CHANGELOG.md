# Changelog

What changed in each version of omabox, newest first. The CLI, the agent skill and the bar widget
share one version (`omabox --version`). Update: [docs/install.md](docs/install.md).

## Unreleased

### Added
- `omabox up --gpu amd|nvidia|intel|DRIVER|SLOT`: that GPU for one box, an error when it is not there. `OMABOX_RENDER_NODE`
  takes the same names, and a value it cannot use is named with the GPUs there are
  ([#691](https://github.com/diogochaves/omabox/issues/691)).
- `up` says when Vulkan apps cannot show a window in the box it started (NVIDIA, with a screen on the card), and how to
  start one where they can ([#713](https://github.com/diogochaves/omabox/issues/713)).
- `keys --every DURATION` and `scroll --source wheel --every DURATION`: a steady pace, each key or notch started that long
  after the one before ([#682](https://github.com/diogochaves/omabox/issues/682)). `keys 'Down*25'` presses a key 25 times
  ([#717](https://github.com/diogochaves/omabox/issues/717)).
- `scroll --source wheel --hires N`: one notch as N small events, as a high-resolution wheel sends it
  ([#683](https://github.com/diogochaves/omabox/issues/683)).
- `frames` says when the box runs slower than your monitor (60 Hz against 144), and how to get one at its rate
  ([#680](https://github.com/diogochaves/omabox/issues/680)).
- `omabox cpu`: each process's peak memory (`PEAK`, `peak_rss_kb`) ([#697](https://github.com/diogochaves/omabox/issues/697)).

### Changed
- First guesses that got no hint, or a wrong one, name the command that does it: `hover`, `move`, `resize`, `theme`,
  `up --name`, `--name` for `-b`, `record start FILE`, `pointer move --window`. `omabox run BOX -d -- CMD` is refused before a
  throwaway box starts ([#690](https://github.com/diogochaves/omabox/issues/690)).
- **`down` removes the box's unnamed shots** (`/tmp/omabox-NAME-….png`, a burst's folder) and says how many: they stayed
  until a reboot, in memory where `/tmp` is a tmpfs. `--keep-shots` leaves them, a shot with `-o FILE` is never touched,
  and a box that goes by itself leaves its own ([#712](https://github.com/diogochaves/omabox/issues/712)).
- `help run` starts with run's own options and names `omabox help up` for the rest; `help up` says what `--ro-bind`,
  `--overlay` and `--seed` do ([#689](https://github.com/diogochaves/omabox/issues/689)).
- `--window WORD` takes the one window whose class is that word when other windows only have it in their titles (a terminal
  in the project's folder); it was refused ([#696](https://github.com/diogochaves/omabox/issues/696)).
- `keys` names the box's layout when it has no such key, and the line that gives it one that does
  ([#684](https://github.com/diogochaves/omabox/issues/684)).
- The skill leads to what agents kept writing by hand: `run -d --replace`, `shot --burst`, recording, `frames`, `cpu`, `--shot`;
  and says that a box sees only the repo, so a build or scripts elsewhere need `--ro-bind` at `up`
  ([#688](https://github.com/diogochaves/omabox/issues/688), [#714](https://github.com/diogochaves/omabox/issues/714)).
- `omabox brief` teaches `controls` and `press`, so a subagent no longer presses by pixels
  ([#704](https://github.com/diogochaves/omabox/issues/704)).
- The guard's answer to `hyprctl monitors` names `omabox up --size host`, a box at the desk's size and rate
  ([#718](https://github.com/diogochaves/omabox/issues/718)).
- **`press NAME` no longer takes the start of a word.** `press new` with no "New" button pressed "Newsletter" and exited 0: a
  pass for a button that is missing. A start now ends where a word does: "Save" still finds "Save as...", "appr" no longer
  finds "Approve". A name that finds nothing (exit 3) lists the controls that hold its words, with their numbers
  ([#703](https://github.com/diogochaves/omabox/issues/703)).
- `controls` and `tree` say which option a combo box holds when it has a name of its own (`combo box "Country" ="Norway"`), and
  `press` says when it changed. GTK 3 gave nothing but the name, and `press Country --text Chile` could not check what it
  chose. A control with no name, an icon alone, shows what describes it, its tooltip in most toolkits: `button described
  "Delete the row"` ([#702](https://github.com/diogochaves/omabox/issues/702)).
- `press` says which text changed, not only which control: `text: "chair: 31" → "chair: 32"`, `text: new "Saved"`, eight at
  most. A dialog it opened gives its own words too, `says: "Discard it?"`. Its last line is the verdict, `1 text changed; 8
  controls unchanged`, where it was `8 unchanged` before a dialog's listing; a button that does nothing ends with `nothing
  changed on the screen in 2.00s`, or with where the screen did change. More than 50 new controls are counted, not listed.
  `--json` has `texts` and `screen`. What `--text -` or a password field was given is in none of it. A box started by an
  older omabox says `(text not compared)` ([#701](https://github.com/diogochaves/omabox/issues/701)).
- `shot --window SEL --sizes 1280x800,700x900,640x460 --sheet` shoots one window at each size, waited for until still, and
  puts them on one sheet labelled with the sizes it took. The window goes back to its size, its place or its tile (the
  windows beside it too), on a signal as well ([#675](https://github.com/diogochaves/omabox/issues/675)).
- **`keys`, `click` and `press` with `--window SEL --shot` take that window's picture**, not the whole screen's; `-g` crops it
  and `--fit N` makes it smaller. Without `--window`, or when the input closed that window, it is the screen
  ([#681](https://github.com/diogochaves/omabox/issues/681)).
- `sheet` makes few pictures larger and fills its rows: two window shots come 992 px wide each, not 480, on a sheet of at
  most 2000 px a side, and six go three a row. `--cols N` chooses the columns (1: one under another), `--fit N` the
  sheet's size. `shot --burst --sheet` does the same and takes `--cols`
  ([#692](https://github.com/diogochaves/omabox/issues/692)).
- `shot --burst` takes its frames first and makes their pictures after, so `--fit` no longer halves the pace and a large
  screen is as quick as a crop: 14 frames of 3440x1440 with `--fit 900` come 0.01 s apart, not 0.13, and `--every 30ms` is
  30 ms there. `--every 0` covers much less time for it: to film a transition, give a pace. A pace well short of `--every`
  is said, with what was asked and got ([#710](https://github.com/diogochaves/omabox/issues/710)).

### Deprecated
- `check point --expect TEXT` goes on working, with its warning, until 1.25, not 1.23 as 1.22.0 said: write `--describe TEXT`
  ([#565](https://github.com/diogochaves/omabox/issues/565)).

### Fixed
- The `omabox-feedback` skill's `digest.py` no longer takes the app's own binary, a heredoc's lines or a quoted pattern for a
  script that drives omabox, and keeps every command omabox answered, one through a variable or a function too. A refusal
  such as `omabox: up: unknown option --name` and an `unsatisfied: ` wait count as failed, and a long command that is cut
  keeps its omabox lines ([#693](https://github.com/diogochaves/omabox/issues/693)).
- `up --no-shell` no longer says it seeded a bar ([#715](https://github.com/diogochaves/omabox/issues/715)).
- `shot --burst --after --`, `record --` and `frames --` take `press` as their action, as they take `click` and `keys`: a
  control pressed by its name is filmed from its start
  ([#711](https://github.com/diogochaves/omabox/issues/711)).

## 1.22.0 — 2026-12-31

omabox acts on the window and the box you meant. Two windows of one title shared one tree, so `press` could press in the
wrong one and say it had; a long list's option was "not there" when it was; a box an agent had named itself was not taken
as its own. A `--wait` ends with its answer, where a cut output still shows it. Most commands also take 15 to 50 % less time.
And the skill gives way to you: asked for your real desktop, or for no box, an agent no longer starts one.

**Start your boxes again after the update** (`omabox down NAME`, then `omabox up` as before): in a box started before it,
`tree` and `press` refuse two windows of one title. **If you use the guard, run `omabox guard on` once**: from then on what it tells
your agents comes with each update, and it says so on your screen when it needs renewing.

### Changed
- **The guard keeps up with updates, and tells you when it cannot. If you use it, run `omabox guard on` once more.** What it
  tells your agents now comes from the installed omabox at each session start, not from a copy in their settings, so new
  words need no `guard on`. When an update changes the hook itself, Claude Code and Codex show you that on the screen; only
  the agent was told, and it could keep it to itself. This time, the guard being an older one, Claude Code shows it at a
  session's first omabox command, and Codex still tells only its agent. omabox still never changes your settings by itself. In Codex, trust the
  new hook once (`/hooks`) ([#709](https://github.com/diogochaves/omabox/issues/709)).
- The guard is applied where `XDG_RUNTIME_DIR` names a folder that does not exist: its hook ended there, with no guard and
  no word of it ([#709](https://github.com/diogochaves/omabox/issues/709)).
- `windows`, `tree`, `controls` and `press --no-changes` take about half the time on a small window, and `press`, `press
  --text`, `keys` and `shot --window` 10 to 20 % less: Hyprland is asked once for what a call needs, and a jq is no longer
  started for each plain field ([#705](https://github.com/diogochaves/omabox/issues/705)).
- A command with no `-b` uses the one box its agent has up, whatever its name and from any directory, and says so once: a
  box started as `omabox up demo` no longer needs `-b demo` on every line. It must be that agent's for certain. With several,
  or one that may be another agent's (a sibling subagent's, one started in a script), nothing is guessed: the error names
  each with its `-b`, and `run` refuses where it started a throwaway. A `run` or `look` with `up`'s options (`--net isolated`)
  still gets a throwaway with them, and a `run` from a repo that box does not have says that its command runs in the box
  HOME. `down` with no name still takes only the session's
  default box; for any other it names the box and its `down` line, and exits 1
  ([#686](https://github.com/diogochaves/omabox/issues/686)).
- Outside a repo, a command or a `down` with no `-b` no longer takes the session's one box when no agent is named on both
  sides (an agent without `omabox guard on` or `OMABOX_AGENT`): that box may be a subagent's. The error gives the `-b` to
  use ([#686](https://github.com/diogochaves/omabox/issues/686)).
- `up` of a box that dies while starting, when no log says why, goes on in the same line to `omabox doctor --smoke`, this
  omabox's version and the releases page. `omabox doctor` no longer says that boxes can start here: it says that nothing is
  missing, and that `--smoke` starts one to be sure ([#698](https://github.com/diogochaves/omabox/issues/698)).
- An action's `--wait` that is not satisfied says so in its last line, what was sent included: `unsatisfied: nothing changed
  in 2.0s; the keys went to ...; the keys were sent: look before sending again`. Two notes came after it on stderr, so a
  caller that kept the last line never read the answer. The notes now come before it, `run -d --wait`'s on Vulkan included,
  and the tip on `--start 5s` once per box. The `--json` document is as it was; with it too
  the notes on stderr come first ([#685](https://github.com/diogochaves/omabox/issues/685)).

### Deprecated
- `check point --expect TEXT` is now `check point --describe TEXT`: it is a caption for whoever judges the shot and checks
  nothing, unlike `--expect-tree`, `--expect-image` and `--expect-cmd` beside it. `--expect` works until 1.23, with a
  warning, which `check run` passes on from its scenario; the `expect` field in `--json` keeps its name
  ([#565](https://github.com/diogochaves/omabox/issues/565)).

### Fixed
- Two windows of one app with the same title (two new documents, two equal dialogs): `controls`, `tree`, `press`,
  `click --find` and `wait tree` used the first one's tree for both, so `press --window` could press a button in the wrong
  window and say it had. Each window now gets its own, told by its size, then by which of them is active, and is known from
  then on; when neither tells, or a menu open in one of them (GTK 4) hides which is active, the command refuses, names the
  ambiguity and says what to do first. In a box started before the
  update these commands refuse such windows until it is started again
  ([#700](https://github.com/diogochaves/omabox/issues/700)).
- `tree`, `controls`, `press` and `wait tree` read a large GTK 3 window as fast as 1.20.0 did (1.21.0 took some 70 %
  longer), and a Chromium one too; a Qt app's own log stays free of what a read makes it warn of
  ([#708](https://github.com/diogochaves/omabox/issues/708)).
- `press --text OPTION` could say "no option named" of an option that a long list has (GTK 4, Qt Quick): it read the list
  while the wheel still moved it, and missed a row. An option counts as absent only once every row was seen in a list that
  holds still; where the app leaves some out, the answer is that the list was read in part ([#679](https://github.com/diogochaves/omabox/issues/679)).
- `--wait --tree` said "no change" of a text that changed past its 4000th character, such as a line added to a long log. It
  is compared to its end, its line saying how long it is and how it ends now; one too long to be read whole is said not to
  be compared to the end ([#678](https://github.com/diogochaves/omabox/issues/678)).
- A box started with `flock LOCK omabox up` records its agent, in Claude Code under the guard
  ([#694](https://github.com/diogochaves/omabox/issues/694)).
- `down` no longer warns an agent about its own box because a script or a `$B` used it last
  ([#694](https://github.com/diogochaves/omabox/issues/694)).
- `run -d` says that its command names a host path the box has elsewhere, or not at all, as its last line, after `started`
  and `satisfied`, or as a `--wait` is interrupted: it came first, where `2>&1 | tail -2` cut it. A file that does not exist yet, in a folder only the host
  has (a log the app is to create), is said too ([#687](https://github.com/diogochaves/omabox/issues/687)).
- A `run -d` app that crashed or was killed (`pkill -9`) no longer leaves a line of omabox's own script in its log, but a
  plain one: `omabox: the command was killed by SIGKILL (137)`
  ([#695](https://github.com/diogochaves/omabox/issues/695)).
- `aur build` takes a package whose AUR dependencies have AUR dependencies of their own: each one omabox has built is laid
  into the build box, to the end, and a missing one is said with the build that needs it. A split recipe whose packages
  need each other (`ftxui`), by name or by what one of them provides (a split `-git`), no longer "needs" itself. The
  `up --pkg` command it ends with names the AUR builds the package runs with too
  ([#677](https://github.com/diogochaves/omabox/issues/677)).
- The skill gives way to your word. Asked in the chat or in your instruction file for your real desktop ("run the app on my
  desktop", "open it so I can see it"), an agent starts it there and leaves it alone; told not to use omabox, it does not;
  and builds, linters and unit tests need no box, unless they open a window or reach the session (D-Bus, the tray, the
  keyring). A project's file that only says to run the app still means a box. The guard's note and its refusal of `omarchy
  agent computer` say the same ([#699](https://github.com/diogochaves/omabox/issues/699)).
- The skill says that `OMABOX=NAME` picks the box for a whole script
  ([#686](https://github.com/diogochaves/omabox/issues/686)).

## 1.21.0 — 2026-12-30

omabox no longer says yes when it does not know. A wait took another window closing for the app drawing, a search said that
a long text's last line was not there, a list or a name was cut with no word of it, and a check that something is absent
passed with the app dead: each now gives the right answer, or says that it has none. All of it came from agents working on
real apps.

**Start your boxes again after the update**: `omabox down NAME`, then `omabox up` as before. A box started before it works
on, but `tree` there still reads as 1.20.0 did, and `tree --absent` does not take its word (exit 124).

### Added
- `press` says each other window one press opened: `also opened: WINDOW` after the one it lists, and `also_opened` in
  `--json` ([#652](https://github.com/diogochaves/omabox/issues/652)).
- `tree --absent TEXT` checks that a window does not show something: 0 only when the window is up, was read whole and
  nothing in it holds TEXT; 1 when it is there, 2 with no such window, 124 when no read was whole. `! tree --find TEXT`
  also passed with the app dead or the read cut short ([#658](https://github.com/diogochaves/omabox/issues/658)).
- `wait tree TEXT --gone --window-stays`: the text gone with its window still up. When the window closes, or none
  matched, the wait ends unknown (1); without the option that still counts as gone
  ([#658](https://github.com/diogochaves/omabox/issues/658)).
- `omabox sheet A.png B.png... -o OUT.png`: PNGs you already have on one contact sheet, each numbered and named under it,
  to compare an app at several sizes, in several themes or languages, in one look. It needs no box
  ([#668](https://github.com/diogochaves/omabox/issues/668)).

### Changed
- [Trying someone else's shell](docs/trying-a-shell.md) starts from `up --pkg` and `omabox aur build`, with the command
  for Dux Shell, Noctalia, Waybar and Caelestia, and says what a shell's profile does
  ([#673](https://github.com/diogochaves/omabox/issues/673)).
- `tree` says on stderr when it cut a name or text at 80 characters or a value at 40, on one line with a cut list: a
  `tree | grep` for words past the cut found nothing and was told nothing
  ([#659](https://github.com/diogochaves/omabox/issues/659)).
- An app started with `run -d` that crashes: the warning says how to get a backtrace of the next crash
  (`omabox gdb --pid PID --watch`), or where this one's is when gdb was attached (`omabox log gdb --crash`).
  `omabox help` and the skill say that `gdb` works for any app in the box
  ([#666](https://github.com/diogochaves/omabox/issues/666)).

### Fixed
- A lock held around `omabox up` (`flock LOCK omabox up`) stayed held for as long as the box was up: the box's idle
  reaper, and with `--home-ram` the process that holds its HOME, kept the caller's open files. They keep none now, nor
  does `ask` while it waits ([#669](https://github.com/diogochaves/omabox/issues/669)).
- `run -d --wait` right after another window closed (a restart by hand) took that window's fading out for the app drawing.
  It goes on to the app's own window now, up to 5 s, and says so when none has opened. A window that got the address of
  the one just closed is said as opened, not as a new title ([#670](https://github.com/diogochaves/omabox/issues/670)).
- `wait tree TEXT --layer NAMESPACE:top` (or another edge) never found the layer, which `tree --layer` does, so `--gone`
  was satisfied with the text on it ([#658](https://github.com/diogochaves/omabox/issues/658)).
- `tree` counted rows that are not showing (a closed dialog's, a hidden help text's) towards the 50 it reads of a list:
  it said a list was cut when nothing on screen was left out, and could miss a control after them
  ([#657](https://github.com/diogochaves/omabox/issues/657)).
- `tree --find` and `wait tree` looked at the first 4000 characters of a name or text and said that a word past them,
  such as a log's last line, was not there; `--gone` was satisfied with it in the window. They look through all of it,
  and say when a text is too long for that (over 8 million characters)
  ([#671](https://github.com/diogochaves/omabox/issues/671)).
- `tree`, `controls` and `press` filled a Qt app's own log with accessibility warnings, one for each slider, spin box
  and progress bar, so `log run` showed those and not what the app said. A very large GTK 3 window takes longer to read
  for it (4000 nodes: 1 s, was half) ([#667](https://github.com/diogochaves/omabox/issues/667)).
- An app whose Vulkan fails on an NVIDIA GPU and that then draws on the CPU opened its window with nothing said, and
  `frames` gave the CPU's times beside the GPU's name. When the app's log shows it, `run --wait`, `look app` and `frames`
  (`notes` in `--json`) say that it may be drawing on the CPU, and which GPU's box to use
  ([#655](https://github.com/diogochaves/omabox/issues/655)).
- `look app` left the last look's app running when the arguments differed, and did not say so. It stops the same
  program left by an earlier look, whatever its arguments, and says what it stopped. Through a launcher (`timeout`,
  `flatpak run`, `cargo run`, `sh -c`) only the same whole command is the same program; another one is named and stays
  ([#665](https://github.com/diogochaves/omabox/issues/665)).
- `look page --shots N`'s sheet had no labels: each shot's name is under it now
  ([#672](https://github.com/diogochaves/omabox/issues/672)).

## 1.20.0 — 2026-12-30

omabox against real apps: a file manager, a video editor, a theme editor, an office suite and a disk map were worked in
boxes, and what got in the way is fixed. Files go from one app to another, a Tauri or Wails app can be read and pressed by
name, and an app with a splash screen is waited for. end-4's dots (illogical-impulse) come up whole as a desk box.

**Start your boxes again after the update**: `omabox down NAME`, then `omabox up` as before. A box started before it
works on, but drops no file between apps, and `tree` there still sees nothing of a WebKitGTK page.

### Added
- A profile for end-4's dots (illogical-impulse): a desk box brings its shell, settings and colours
  ([#561](https://github.com/diogochaves/omabox/issues/561)).

### Changed
- `run -d --wait` goes on to the app's next window when its first one closes again (a splash screen), and says so when
  none comes ([#661](https://github.com/diogochaves/omabox/issues/661)).
- `keys --wait` and `click --wait`, when nothing changed, name a dialog of the same app open over the window: it may be
  holding the input ([#663](https://github.com/diogochaves/omabox/issues/663)).

### Fixed
- **`tree`, `controls`, `press` and `click --find` saw nothing of a WebKitGTK page**, so of any Tauri or Wails app
  ([#660](https://github.com/diogochaves/omabox/issues/660)).
- `omarchy version` printed nothing in a box, and an app that asks it took the box for an Omarchy too old
  ([#662](https://github.com/diogochaves/omabox/issues/662)).
- **A file dragged or copied from one app to another never arrived in a box** when the apps hand files over through the
  desktop portal, as Qt 6.12 and GTK 4 do: the drag showed its picture, the drop did nothing, and only the app's own log
  said why. It arrives now. A `--systemd` box's user manager says `running`
  now, not `degraded` ([#656](https://github.com/diogochaves/omabox/issues/656)).
- **`up --desktop desk` failed for a shell started through a variable** (`qs -c $qsConfig`, as end-4's dots
  do): the variable is read from your Hyprland config, and one that cannot be read is said
  ([#627](https://github.com/diogochaves/omabox/issues/627)).
- **`up --desktop desk` could leave out a shell's own source files**, taken for secrets by their names or a word in them
  (`PasswordChars.qml`, a translation of "password"), and the shell then did not start. A Quickshell config's source and
  translations stay out now only for what looks like a real key or token. A short password typed into such a source
  file does go into the box ([#628](https://github.com/diogochaves/omabox/issues/628)).

## 1.19.0 — 2026-12-29

omabox says what is wrong where it used to stay silent: an app on NVIDIA that opens no window, a folder the box does
not have, a setting it never reads, a dialog that opened behind another window. `keys`, `click` and `press` can take
the shot themselves, and what a box on NVIDIA draws, and what `record` keeps, is now exact.

**Boxes start again with the newest `passt`** (2026_12_23, already on Arch and Debian sid): every older omabox says
"died while starting" there. If that is what you see, this is the update.

**Start your boxes again after the update**: `omabox down NAME`, then `omabox up` as before. A box started before it
works on, but keeps its old rate on NVIDIA and records no unread counts.

**A box on NVIDIA now says 58.82 Hz where you ask for 60**, the rate its screen really runs at: a script that compares
the mode `up`, `ls` or `mode` print with the one it asked for needs a change.

### Added
- **`keys`, `click` and `press` take `--shot [FILE]`**, a shot once the screen settled, **and `--after
  DURATION`**, a fixed pause in place of that wait for a window that never settles (a video). The "still
  changing" message names them, and `keys -s` for a pause between keys
  ([#640](https://github.com/diogochaves/omabox/issues/640)).
- `--seed` (of `up`, `run`, `look` and `check run`), `reload` and `hyprctl reload` say when a file of the
  box's `~/.config/hypr` is one a box never loads (`autostart.lua`, `hyprland.lua`, `monitors.lua`) and
  where its lines go: `bindings.lua`.
  They were taken without a word and did nothing
  ([#633](https://github.com/diogochaves/omabox/issues/633)).
- `status` is another name for `ls`, as `list` is
  ([#645](https://github.com/diogochaves/omabox/issues/645)).
- `--bind`, `--mount` and `--volume`, refused, point to `--ro-bind DIR[:DEST]` and say how a folder the app
  writes to gets in ([#648](https://github.com/diogochaves/omabox/issues/648)).
- **An app's unread count is recorded**: `log notifications` has a line for each badge an app sets
  (`badge app.desktop: 3`, `badge app.desktop: hidden`), and `wait badge RE` waits for one. A box started
  before the update records none until you start it again
  ([#634](https://github.com/diogochaves/omabox/issues/634)).

### Changed
- `run -d` says when an app that ended at once may have handed over to a copy of it open on your desktop,
  which a box reaches on 127.0.0.1, and names `up --net isolated`
  ([#635](https://github.com/diogochaves/omabox/issues/635)).
- The guard refuses `omarchy agent desktop` too, where an Omarchy has it: it opens a coding agent's app on
  your desktop ([#650](https://github.com/diogochaves/omabox/issues/650)).

### Fixed
- **No box started with passt 2026_12_23** (Arch and Debian sid have it): `up` said "died while starting"
  after 10 s, for a box that was fine
  ([#654](https://github.com/diogochaves/omabox/issues/654)).
- **A Vulkan app (Godot, vkcube) opened no window in a box on an NVIDIA card with a screen connected, and
  nothing said why**: `run -d --wait`, `wait window` and `look app` now do, with the GPU to start a box on
  ([#643](https://github.com/diogochaves/omabox/issues/643)).
- **`look app` said "problems: none" when a folder or file given to the app was not in the box and the app
  opened its window all the same**, with nothing in it. It is a problem now, with a note of the option that mounts it
  ([#647](https://github.com/diogochaves/omabox/issues/647)).
- **A box on NVIDIA drew faster than its refresh rate** (166 frames a second at 144 Hz, 62 at 60), with
  `frames` counting late ones against the wrong refresh. Its screen can only run at whole milliseconds a
  frame: it now gets the nearest such rate, and `up`, `ls`, `mode`, `frames` and the box's apps are told that
  one (`@58.82` for 60, `@142.85` for 144), every monitor at the main screen's
  ([#636](https://github.com/diogochaves/omabox/issues/636)).
- **`record`'s picture slid to the right across the screen**, 1 px at the right edge of a 3440 px wide one
  (half that at 1920), and blurred thin vertical lines: each pixel is now where `shot` has it
  ([#632](https://github.com/diogochaves/omabox/issues/632)).
- **`press` said nothing of a dialog that opened without the focus, or that another app's window took it
  from**: it now lists the window the control's app opened either way (`opened, not focused: WINDOW:`,
  `opened_not_focused` in `--json`), and one that got a closed window's address is no longer read as
  that window ([#649](https://github.com/diogochaves/omabox/issues/649)).
- **`record` could not copy its video out of the box under a `LANG` other than English**: it said that `out.mp4`
  "is not a file", and left the video in the box
  ([#629](https://github.com/diogochaves/omabox/issues/629)).
  Thanks to [@kzagoris](https://github.com/kzagoris) for the report and the fix.
- `up --plugin` and `restart-shell` could time out waiting for Omarchy's stock bar when a plugin
  had replaced it ([#631](https://github.com/diogochaves/omabox/issues/631)).
  Thanks to [@yamz8](https://github.com/yamz8) for the fix.
- **The guard's agent mark was added to commands that only mention omabox** (`grep 'omabox log' notes.txt`,
  a commit message), which Claude Code's auto mode then sometimes refused. Only a command that runs
  omabox gets it now ([#639](https://github.com/diogochaves/omabox/issues/639)).
- `down` warned that a box "may be another agent's" when either the box or the command did not say which
  agent it was. It says that now ([#638](https://github.com/diogochaves/omabox/issues/638)).
- The `omabox-feedback` skill left out the agents a Claude Code workflow ran, and commands run through a
  project's own script; `digest.py --wrapper NAME` names one it does not recognise
  ([#637](https://github.com/diogochaves/omabox/issues/637)).

## 1.18.0 — 2026-12-22

Eight fixes, most of them for a box that runs on its own for a while: waits keep it alive, `save` copies
it whole, and it keeps its HOME when the command that started it ends.

**Start your boxes again after the update**: `omabox down NAME`, then `omabox up` as before. A box started
before it works on, but without the fixes in how a box starts.

### Changed
- `up --pkg` removes package files it downloaded that no `up` asked for in 30 days, or in a day once a
  newer version is there, and says what it freed
  ([#621](https://github.com/diogochaves/omabox/issues/621)).

### Fixed
- **`up --hyprland FOLDER` ignored the folder's libraries unless one was an aquamarine**: an unpacked
  Hyprland package with the one library your system lacks beside it was refused. The folder's
  libraries are used now, after omabox's own aquamarine
  ([#626](https://github.com/diogochaves/omabox/issues/626)).
- **A wait lost its box when the idle limit was under 30 s**: `wait`, `events` and the like count as use
  from their first moment now, often enough for the box's own limit
  ([#619](https://github.com/diogochaves/omabox/issues/619)).
- **An interactive `--home-ram` box lost its HOME, seen from your desktop, when the command that started
  it ended with its systemd unit**: `path --home` and `save` keep working
  ([#618](https://github.com/diogochaves/omabox/issues/618)).
- **`save` could copy files while they were being written**: a program with a process namespace of its own
  in the box (an app's sandbox) was not paused, nor was a command that entered during the copy. The first
  is paused now, and the second waits until the save ends
  ([#620](https://github.com/diogochaves/omabox/issues/620)).
- **A desk box had no HOME at its real path when yours is reached through a link** (`/home` leading to
  `/var/home`, as on Fedora's atomic desktops): it is at both paths now, as on your machine
  ([#623](https://github.com/diogochaves/omabox/issues/623)).
- **`press --text` could not choose an option past the edge of a small window**: the open list goes on
  past it, and so does the click now ([#622](https://github.com/diogochaves/omabox/issues/622)).
- `omabox doctor` and `setup` called an aquamarine built with all of omabox's patches "older" when it
  was made for a Hyprland patched further than Omarchy's. They take it as current now
  ([#625](https://github.com/diogochaves/omabox/issues/625)).

## 1.17.0 — 2026-12-22

omabox now comes as a ready package for Arch and Omarchy: download it, check it, install it. There
is nothing to compile and no Rust to install. [docs/install.md](docs/install.md) has the commands,
and how to move from a checkout to the package. Building from source works as before.

`omabox press` is more exact: it clicks the part of a control that shows, refuses a number whose row
now holds something else, and finds options in long lists.

**Start your boxes again after the update.** In a box started before it, `press --text` is refused
until you do: `omabox down NAME`, then `omabox up` as before. A box started before 1.16.1 also keeps
the security problem fixed there.

### Security
- **`press NAME --text -` on a combo box put the text on a command line**
  ([GHSA-33h8-crcm-cjcq](https://github.com/diogochaves/omabox/security/advisories/GHSA-33h8-crcm-cjcq)).
  While the option was being chosen, programs in the box and other users of the machine could read
  it in the process list. Text for a field was not affected. It goes on stdin now, as a field's text
  does. 1.16.0 and 1.16.1 are affected.

### Added
- A ready package for Arch and Omarchy on each release, `omabox-X.Y.Z-1-x86_64.pkg.tar.zst`:
  download it, check its sum against `SHA256SUMS`, `sudo pacman -U ./FILE`, `omabox setup`. Nothing
  to compile and no Rust ([docs/install.md](docs/install.md),
  [#605](https://github.com/diogochaves/omabox/issues/605)).
- `omabox config update-check on`: `omabox doctor` says when a newer omabox is out, with the way to
  update the one you have (no system update brings a package installed by hand). It asks GitHub's
  releases page at most once a day. Off by default: `doctor` then asks nobody, and says where the
  releases are ([#605](https://github.com/diogochaves/omabox/issues/605)).
- `press --name 3`: the control named 3, such as a bar's workspace, where `press 3` is the control
  numbered 3 ([#600](https://github.com/diogochaves/omabox/issues/600)).

### Changed
- `omabox doctor` names a missing `eglinfo` with its package (Arch's `mesa-utils`), and `install.sh`
  installs it: without it `up` and `ls` cannot say that a box's apps render in software
  ([#605](https://github.com/diogochaves/omabox/issues/605)).
- `up --pkg` clears omabox's cache of unpacked packages no box uses, and says what it freed: those
  not used for 30 days, a day for a build with a newer one, and everything unpacked by omabox 1.16.1
  or older, once. Nothing was ever removed before
  ([#577](https://github.com/diogochaves/omabox/issues/577)).

### Fixed
- `press` by the pointer clicked the middle of a control even where a scrolled list showed only its
  edge, and so hit what was below the list. It clicks the part that shows (`visible` in
  `controls --json`) ([#609](https://github.com/diogochaves/omabox/issues/609)).
- `press N` refuses a number whose row holds other data now (exit 3): a list that keeps a row's
  "Delete" and changes the row under it had the new row deleted. A row that changes is in the
  answer's `changed:` too ([#609](https://github.com/diogochaves/omabox/issues/609)).
- `press --text OPTION`: an option past the 200th of a page's list, or below what an open list
  shows, was "no option named ...". The list is read whole, and scrolled to the option
  ([#610](https://github.com/diogochaves/omabox/issues/610)).
- `press --text`: a field the app makes read-only once it is full ended in "reading the tree failed
  (status 139)"; it is read back, and `--enter` works after it. A tab, or a newline in a one-line
  field, is refused where the text goes by keys: they were typed as Tab and Return, which left the
  field or submitted it ([#610](https://github.com/diogochaves/omabox/issues/610)).
- `press --text OPTION` on a Qt Widgets combo box could take the option above the one asked for on a
  busy machine. It waits until the compositor has placed the list; a choice that fails says what the
  combo box shows now ([#617](https://github.com/diogochaves/omabox/issues/617)).
- `controls` said `(out of view)` of the options of an open combo box, so `press --pointer` and
  `click --find` refused them; in GTK 3 the pointer could take another option than the one named.
  They have their place now, but for a page's `<select>` of more than 20 options, whose place
  Chromium does not say ([#600](https://github.com/diogochaves/omabox/issues/600)).
- `omabox record` lost its timing (`--cut-idle` exit 1, `--monitor all` no video) on a system
  without `perl`, which nothing named: `doctor`, `install.sh` and the packages now do.
- `omabox setup` and `doctor` say what `setup --aquamarine` needs installed first, before you run
  it.
- A box could stay up with no idle limit: when the program that started a `--systemd` or interactive
  box was itself a systemd unit and was stopped, what watches the box went with it. It outlives that
  now, and the next command on a box starts it again if it is gone
  ([#607](https://github.com/diogochaves/omabox/issues/607)).
- A box no longer goes down for being idle while an `omabox ask` waits for you, nor when a command
  used it just as its limit ran out. `ask --wait` says so when its box is taken down (exit 1; it
  ended with 143 and no words) ([#607](https://github.com/diogochaves/omabox/issues/607)).
- `omabox save` keeps the box paused for its whole copy: processes the box started just before the
  pause went on writing, and a second save of the same box under another name let it run again under
  the first. A second save now waits ([#608](https://github.com/diogochaves/omabox/issues/608)).
- `omabox peek --take` just after you gave the box back could fail to open, or open a box the agent
  could still type in ([#613](https://github.com/diogochaves/omabox/issues/613)).
- `up --pkg` with a package built again at the same version removed the first build's files from
  under a box that had it. Each build has its own folder in omabox's cache now, never changed once
  there ([#577](https://github.com/diogochaves/omabox/issues/577)).
- `up --pkg` refused a package that pacman's cache holds without its signature file, as an install
  image leaves it, with "no answer (no network?)": both are fetched from the repository's server now
  ([#612](https://github.com/diogochaves/omabox/issues/612)).
- An icon, schema or module cache that failed to build once for `up --pkg` stayed "not built": the
  next `up` tries it again ([#612](https://github.com/diogochaves/omabox/issues/612)).
- `shot --changed` compared a new window with the last shot of a closed one, where Hyprland had
  given it the same address and the size was the same: a crop, or "nothing changed". It is a first
  shot now, whole ([#611](https://github.com/diogochaves/omabox/issues/611)).
- `tree --layer` listed a text the layer shows in two places once (a calendar's "30" of two months),
  and `click --layer NAME --find 30` clicked the first. Both are listed, and the click asks for
  `--index` ([#611](https://github.com/diogochaves/omabox/issues/611)).
- `record stop` with marks that cannot be written ended with no word of the video, which was whole.
  It names the video and makes the sheet, says the marks are missing, and exits 1
  ([#611](https://github.com/diogochaves/omabox/issues/611)).
- The skill and the guard's refusal said Omarchy's coming `agent computer` and `agent browser` use
  your real session. Omarchy's development branch runs them on a hidden desktop, still as you and in
  your real HOME: the text is true for both now
  ([#596](https://github.com/diogochaves/omabox/issues/596)).

## 1.16.1 — 2026-12-22

Security fixes, and three fixes to `press` and `wait tree --gone`. Update, then restart your boxes.

**Restart every box started before this update.** A running box keeps the first problem below until
it is started again: `omabox down NAME` (`omabox down --all` takes every box, other agents' too),
then `omabox up` as before. `omabox doctor` names the boxes that are left.

**What changes for programs in a box:** the box's `/` is now read-only. A program can still write in
its HOME, `/tmp`, `/var/tmp`, the runtime dir and what you mounted writable. Anywhere else it now
gets "Read-only file system": beside an `--overlay` or your repo's mount (`../out`), or at your real
home's path (`/home/YOU/...`; a desk box has its own HOME there). Files written in those places were
already lost at `down`.

### Security
- **A program in a box could run code of its own outside the box**, among your processes and on your
  network
  ([GHSA-3mwc-4658-mj44](https://github.com/diogochaves/omabox/security/advisories/GHSA-3mwc-4658-mj44)).
  It could end your programs and reach your local servers, protected ports and LAN, also from an
  `--net isolated` box. It could not read your files. Every version up to 1.16.0 is affected, with
  any kind of box. A box's `/` is now read-only, and omabox's tools never use a package's programs
  or libraries, and they run on the box's network.
- **A package laid in with `up --pkg` could overwrite a file of yours** outside omabox's cache
  ([GHSA-xmgr-2ch9-9grf](https://github.com/diogochaves/omabox/security/advisories/GHSA-xmgr-2ch9-9grf)).
  omabox now keeps its record of a package beside the unpacked files and trusts nothing among them.
  Packages unpacked by an older omabox are unpacked again at their next `up --pkg`.
- **`aur build` could write a recipe's files into a folder of yours** when hostile code was already
  running in the build box, as from another AUR package laid in as a dependency
  ([GHSA-39v6-q522-v286](https://github.com/diogochaves/omabox/security/advisories/GHSA-39v6-q522-v286)).
  The box now unpacks those files itself.
- **A package laid in with `up --pkg` could get a file of yours copied into the box**, where its
  code could read it
  ([GHSA-5chh-7x2r-pp7h](https://github.com/diogochaves/omabox/security/advisories/GHSA-5chh-7x2r-pp7h)).
  A package's tools have now ended before omabox reads what they made, and no link is followed.
- **`aur build` could build another recipe than the one you read**
  ([GHSA-qx2x-5m92-x5c9](https://github.com/diogochaves/omabox/security/advisories/GHSA-qx2x-5m92-x5c9)).
  A source that would replace a file of the recipe is now refused, and what you are shown and what
  is built are the commit's files exactly as stored. `.gitignore` is now among the files named for
  you to read.
- **`up --pkg` could lay in another package than the one whose signature it had checked**, when the
  same package was being downloaded twice at that moment
  ([GHSA-vhrr-52r6-cx3x](https://github.com/diogochaves/omabox/security/advisories/GHSA-vhrr-52r6-cx3x)).
  The file checked is now the one unpacked, and no other download can write to it. A second `up` of
  the same package file waits for the first, and says so after a second.
- **A hostile package could make `up --pkg` and `aur build` hang, or use memory and disk without
  limit**
  ([GHSA-xp93-jrcp-q7wc](https://github.com/diogochaves/omabox/security/advisories/GHSA-xp93-jrcp-q7wc)).
  What omabox reads from a package, its tools and git is now limited in size. `aur build` takes only
  regular files from the box's own output folder, 16 GiB in all at most.

### Fixed
- `omabox press` ended with exit 1 and no word of the press when the window could not be read after
  it (a page with only text, a busy app, a window that closed), so an agent pressed twice. It now
  always says first what was pressed, then `not listed after the press:` and why, and exits 0
  (`"read": "none"` in `--json`) ([#602](https://github.com/diogochaves/omabox/issues/602)).
- `omabox wait tree TEXT --gone` could answer "gone" while TEXT was still there, when a read of the
  window stopped early (a busy app, the wait's time running out, more than 4000 nodes). Such a read
  no longer counts: the wait goes on, and its exit 124 says "not known gone" and why. `press` no
  longer lists as `new:` or `gone:` what such a read did not reach, and says `read in part` (`read`
  and `read_why` in `--json`); an action's `--wait --tree` says it too. The 4000-node limit is now
  always said, and `controls` keeps the numbers of what lies past it
  ([#603](https://github.com/diogochaves/omabox/issues/603)).
- `omabox press N --text -` printed the text it was given on stdin, meant for secrets, when the
  field was not a password field, and kept it in the box's numbers file. It now says only its
  length, `(hidden: N characters)`, also where the app copies the text elsewhere. `controls`, `tree`
  and `shot` still show what a plain field holds
  ([#604](https://github.com/diogochaves/omabox/issues/604)).

## 1.16.0 — 2026-12-21

Work a window's controls by name: `omabox controls` lists what can be pressed, numbered, and `omabox
press` presses, fills and chooses through the accessibility bus, then prints what changed. `omabox
ask` tells you a box needs you, with one button that lends it. The guard refuses Omarchy's `agent
computer` and `agent browser` from an agent's shell, where an Omarchy has them, and the skill says
how to work a web page in a box with a DevTools driver. All of it works on any Hyprland a box runs,
with or without Omarchy.

### Added
- **`omabox controls` and `omabox press`** (#597): `controls [--window SEL | --layer SEL] [--find
  TEXT] [--role ROLE] [--limit N] [--json]` lists a window's interactive controls only, each with a
  number that stays with it while it is there and is never reused in the box. `press N|NAME` presses
  one through its own accessibility action, with no pointer event, so the window need not be
  visible, uncovered or at the right scale; a control with no action gets a real click at its
  middle, and `--pointer` forces one. `--text TEXT|-` replaces a field's whole text and reads it
  back (it fails when the field then says something else; `-` reads the text from stdin, for a
  secret), or on a combo box chooses the option of that name; `--enter` then types Enter in the
  field. After the action `press` waits for the window to settle and prints only the difference:
  controls new, changed and gone by number, the listing of a dialog that took focus, `closed` when
  the window closed. `controls --find TEXT --scroll` brings one control into view where the toolkit
  can. A number whose control was replaced or renamed is refused (exit 3) with the command that
  lists again; a disabled control, a slider and a spin button are refused. Every answer says which
  way it went (`pressed by action`, `clicked at X,Y`, `filled`, `chose`): a press by action lands on
  a covered or hidden window and under a modal dialog, so it does not prove a person could press it;
  `--pointer` or `click` does. Checked with GTK 3, GTK 4, Qt Widgets, Qt Quick and Chromium pages
  (`--force-renderer-accessibility`); a shell's layers that publish no controls are pressed by their
  text, with the pointer.
- **`omabox ask`** (#598): `omabox ask "Please sign in to the test server" [--wait] [--timeout
  DURATION]` puts one notification on your desktop, titled after the box, with one button, "Open the
  box", that lends it to you (`peek --take`, with its rules: the agent's input refused while you
  have it, only you end it, the clipboard cleared on return). The agent's message is the body only,
  as plain text, cut at 300 bytes; the title, the button and everything else are omabox's. Nothing
  opens until you press the button; a second ask for a box replaces the first; the notification is
  closed at its timeout (10 minutes by default) or when the box goes down. `--wait` returns when the
  lend that followed has ended, or 124 at the timeout; neither says you did what was asked. Refused
  inside a box, from ai-jail, and where no notification server with buttons runs. It needs only a
  notification server, on any desktop. SECURITY.md has its rule (S13).
- **Working a web page in a box, in the skill** (#599): for a task in a page (fill a form, follow
  links, read results) the skill now says to run a DevTools driver inside the box, against a
  Chromium started there, with its endpoint on a pipe; `look page` is for looking.
  `skill/ref/page-driver.py` is a small example (Python's standard library only) that opens a page,
  fills, clicks and reads, and the suite runs it as documented. omabox ships no page driver of its
  own.

### Changed
- **The guard refuses `omarchy agent computer` and `omarchy agent browser`** (#595) from an agent's
  shell: where an Omarchy has those commands they drive apps as you, in your real session, while the
  omabox skill sends GUI work to a box. The refusal says which is for what: building and testing go
  in a box; a task in your own apps that you asked for goes through `omabox host -- omarchy agent
  computer …`. It goes by those words alone, so it changes nothing where an Omarchy has no such
  command, and it never redirects into a box. The skill says the same.
- **Exit code 3** now also means, for `press`, a control that matched nothing or several, or a
  number gone stale (`omabox help exit-codes`).

## 1.15.0 — 2026-12-16

Lend a running box to the user with `peek --take`: a password, a 2FA code or a sign-in is typed
into the box by them, never told in chat, with the agent's input refused until it is given back.
Each security rule's tests are proven to fail without their check before every release, and Fedora
45 joins plain Arch in the release VMs. A window that took a closed one's address no longer passes
as it, `tree` never shows a password field's text, and a page in Chromium is placed right on a
scaled box.

### Added
- **Lend a headless box to the user** (#591): `omabox peek --take` opens a peek window whose keys
  and pointer go into the box, for a login an agent must not be told in chat (a password, a 2FA
  code, a captcha). While it is lent, the agent's `keys`, `click`, `scroll`, `drag`, `pointer` and
  `window` exit 75 and a waiting `--wait` gives way; shots and reads go on. Ctrl+Shift+Escape in the
  window, closing it or `--timeout` gives it back: what was held is let go, the box's clipboard is
  cleared (and what was copied while lent is dropped from Omarchy's clipboard history, its shell
  restarted when it got something), and the agent's next call says the user had it. `omabox wait released` waits for that. It needs wl-copy.

### Changed
- **Each security rule's tests are proven to fail without their check** (#592): `test/mutants.sh`
  takes a check out (a patch in `test/mutants/`, at least one per rule of SECURITY.md) in a
  throwaway worktree, builds it and runs the tests `test/mutants.tsv` names for it, which must then
  fail and must pass without the patch (a baseline run first); it runs before every release
  (CONTRIBUTING.md). `--check` says, without a build, which
  patches no longer apply.
- **A wait wakes when the box's log changes** (#545): `wait window`, `wait layer`, `wait log`,
  `wait notification`, a job's `wait log` and `log -f` used to ask the box on a fixed interval.
  They now wake as soon as the log that would change first is written to (inotify), and ask at
  the latest every 250 ms. A window is seen about 70 ms sooner, and a long wait uses half the
  CPU. With nothing to watch they poll as before.
- **`run -d --wait` says a handoff to an open window** (#546): a command that ended with 0, opened
  no window and focused (or retitled) one already open, as a single-instance app's launcher does,
  is said as having handed off to that window; `--json` has `handed_off_to`.
- **Fedora 45 is checked in a VM for every release** (#564), beside plain Arch: `install.sh`,
  `doctor` and real boxes, on Hyprland 0.57.2 from the pm4rcin/Hyprland COPR.
- **Desk boxes are proven on plain Arch** (#560, #321): Dux 2.1.2, Caelestia 2.6.0, Noctalia 5.8.0
  and Waybar 0.16.0, each installed in an Arch VM without Omarchy and its desktop copied into a box
  with `up --desktop desk`: the shell guessed from the Hyprland config, its layers as on the guest.
- **The guard stands in for `omarchy` and for uinput injectors** (#590): `omarchy theme set`,
  `font set`, `theme bg next|set` and `restart shell` from a guarded shell are refused like the
  commands they run, instead of changing the real desktop; `ydotool`, `ydotoold`, `dotool`,
  `dotoolc`, `evemu-event` and `evemu-play` are refused and point at `omabox keys` and `click`.
- **A box on a special workspace says why it gets no frame** (#589): while the user shows another
  special workspace (a scratchpad), Hyprland draws no other hidden one; `shot` and the waits now
  name it and say it resumes when it is closed.

### Fixed
- **`pixel`, `find` and `record` say why a box on a special workspace gets no frame** (#594), as
  `shot` and the waits do: another special workspace is open on the desktop, and it resumes when
  that one is closed.
- **A desk whose config turns on `ecosystem.enforce_permissions` can be looked at** (#588): every
  capture waited on a permission prompt nothing granted. Every box now turns it off over the
  desk's config.
- **`tree` never shows a password field's text** (#586), in the text view, `--json` and `--find`
  alike, nor anything under the field: it says `(hidden: N characters)`.
- **`tree` and `click --find` place a web page right on a scaled box** (#585): Chromium and
  Electron report a page in physical pixels, so on a box at scale 1.5 `click --find` missed and
  some nodes were not found.
- **`click --in SHOT` refuses a window that took a closed one's address** (#584): Hyprland gives
  the address to the next window, so a window opened in the same slot took the click. Window
  shots now record the window's id.
- **`wait --since`, `wait --like` and `shot --changed --since` refuse it too** (#593): a window shot
  was compared with whatever window had its address now, so another window in the same slot was
  read as the shot's window.
- **A repo on a drive udisks mounted goes into a box** (#587): `/run/media/USER/DRIVE/…` was
  refused with the rest of `/run`. Only your own user's drives are allowed; the rest of `/run`
  stays refused.

## 1.14.1 — 2026-12-16

Apps that would not start in a box: Vulkan and wgpu apps on an NVIDIA card with no screen, and
AppImages. `look app` says when the program's file is not in the box, and `tree` says a cut list
where a pipe cannot drop it.

### Fixed
- **Vulkan apps start in a box on an NVIDIA GPU that drives no screen** (#580): wgpu apps (GPUI,
  eframe, iced, Bevy) and `vkcube` failed there (`No GPU adapter found`, or a segfault in NVIDIA's
  driver), because NVIDIA's Vulkan answers a Wayland surface's queries through
  `/dev/nvidia-modeset`, which a box never had. A box now gets it when every connector of every
  NVIDIA card reads `disconnected` (a headless or dev machine); with a screen on one, nothing
  changes.
  Thanks to @iam4x for the report, the measurement and the patch (#581). Known limit (#582): the
  kernel's connector status is only as fresh as its last probe, so on a card nothing drives, a
  cable plugged or pulled since may not show yet.
- **An AppImage starts in a box** (#579): a box has no FUSE for it to mount itself with, and it
  ended with "Cannot mount AppImage". A command in a box now has `APPIMAGE_EXTRACT_AND_RUN=1`, so
  the AppImage unpacks itself in the box and runs; `--env` of that name wins.
- **`look app` says a program's file the box does not have** (#578): a program named by a host
  path outside the box's mounts failed with `setsid: ... No such file or directory` and nothing
  else. The look now gives `run`'s note, with the fix for where it runs: `--ro-bind DIR` on the
  look for its own box.
- **`tree` says a cut list on stderr** (#567): the text view reads 50 rows of a list and marks the
  rest with a line in the tree, which `tree | grep` dropped, so a script read a row past the 50th
  as absent. The cut is now said on stderr too. Scripts: read with `--find TEXT` or `--all`.
- **`run`'s note on `/dev/nvidia-modeset`** (#582) no longer says no box may have it.

## 1.14.0 — 2026-12-09

Try a shell without installing it: `up --pkg NAME` lays Arch's packages, signatures checked
against pacman's trust, over the box's `/usr` (with the caches pacman's hooks would build), and
`omabox aur build NAME` builds an AUR package inside a box after you have read its PKGBUILD, for
`--pkg aur/NAME`. Nothing is installed on the host and no recipe runs there. A known shell in a
plain box gets its profile (its own lock and idle off, its first-run folder), and a shell started
by its systemd unit runs as the unit says.

### Added
- **`up --pkg NAME,...`: repository packages over the box's /usr, never installed** (#557, Arch
  only): try a shell without a hand-made folder or launcher (`up --desktop plain --net isolated
  --pkg waybar --shell waybar`), or test an app against a library the host lacks or a newer one.
  pacman resolves the names and what the host lacks; each package's signature is checked against
  pacman's keyring as pacman checks it before anything is unpacked; the packages are cached in your
  `~/.cache/omabox/.pkg` and laid in as a read-only overlay of the box's `/usr` (their `/etc` and
  `/opt` too), so programs find their libraries, QML modules and fonts where they always look.
  Install scriptlets never run. `up` says them in one line, `ls --json` lists them (`pkgs`). Other
  distributions get a plain refusal. Nothing changes without `--pkg`.
- **`--pkg`'s packages get the caches pacman's hooks would build** (#575): when they bring an icon,
  a GSettings schema, a GIO, GTK or gdk-pixbuf module, a desktop file or a MIME type, omabox builds
  those caches for the box (as you, in a throwaway sandbox over the box's `/usr`, never the host's)
  into a tree of your cache, keyed by the packages and the host's own caches, and lays it on top: a
  package's own icon now shows in a launcher, its schemas are found. A tool the host lacks is skipped
  and said. `look` and `check run` take `--pkg` as `up` does. A name pacman resolves through
  `provides` is said as asked (`pfetch: pfetch-rs 3.1.1-1 (provides it)`), not as a package the host
  lacks.
- **`omabox aur build NAME`: an AUR package built in a box, never on your host** (#558, Arch only),
  then laid in with `up --pkg aur/NAME`. The recipe is cloned into your cache and shown first (its
  commit, its PKGBUILD's path, its sources, what it needs); nothing is built until you give the go for
  that commit (`--reviewed COMMIT`): reading it is yours. omabox fetches the sources itself (the recipe
  never runs on the host), then makepkg runs as the box's user in a plain box with no network, the
  build's dependencies laid over its `/usr` with `--pkg`, checksums checked. The package is kept
  marked as omabox's build of that commit, unsigned; `--pkg` takes it only as `aur/NAME`, never in
  place of a repository package. `omabox aur ls` lists the builds.
- **A known shell in a plain box is handled as in a desk box** (#559): `--shell CMD` that runs a
  shell omabox has a profile for (`dms run`, `caelestia shell -d`, `noctalia`, `waybar`, a
  Quickshell config) gets its lock and idle turned off in what `--seed` brought, its first-run state
  folder made, its idle held off, and `up` says the version its profile was checked on.
- **`up` names the layers of a shell that renamed its bar** (#559): when a shell's profile names
  the layer that shows it (Waybar's `waybar`, Dux's `dms:bar`) and it draws others (a Waybar bar
  with a `"name"`), `up` waits a moment for it, then says the names it drew, for `wait layer` and
  `tree --layer`.
- Profiles from `OMABOX_DESK_SHELL_DIR` reach the box too, so a desk box starts a shell only such a
  profile knows.

### Fixed
- **A shell your systemd unit starts runs as the unit runs it** (#571): a desk box that finds your
  shell by its linked user unit runs the unit's `ExecStart`, with its arguments (`waybar -c
  %h/.config/waybar/other.jsonc`), its drop-ins and `%h`-style specifiers, instead of the bare
  program, and `up` says the shell was found by its unit. An ExecStart it cannot run as written is
  said, and the profile's start runs.
- **`aur build` no longer fetches a source whose host resolves to a local address** (#576,
  security): a recipe's source on a public-looking name whose DNS points at your machine or LAN
  (loopback, private, CGNAT, link-local, ULA, multicast, documentation ranges, their IPv4-mapped
  forms) is refused. Each host is resolved and checked first, and curl and git are pinned to the
  addresses checked, with no proxy; a redirect is checked again at each hop (https only), and a git
  source that redirects is refused.
- **A desk box makes only one of a shell's state folders** (#574): a fresh Dux Shell user's box got
  both 2.x's `~/.local/state/dms` and 1.x's `DankMaterialShell`, which made 2.x run its migration;
  now only the first, as a plain box does.
- `tree` no longer tells a program with no accessibility support at all (a shell that draws its
  own UI, as Noctalia v5) that it is an old AccessKit app: it says it may publish none, then the
  AccessKit case.

## 1.13.0 — 2026-12-08

Your shell's desktop in a box: Noctalia v5, Caelestia, Waybar and Dux Shell 2.x come up as their
users have them under `--desktop desk`, each profile saying what it was checked on, and a shell
tried from a folder with `--ro-bind` gets its config copied as an installed one does. `tree` reads
the text of a Quickshell shell started with `--shell`. A stock box no longer shows your login name,
hostname or git identity. Also 1.12.1's two `tree` fixes, which ship here.

### Added
- **Noctalia v5 in a desk box** (#553): its own profile (`noctalia`, started by the config or by
  its user unit, also under uwsm's `wayland-session@hyprland.desktop.target`), its config and state
  copied, its lock off in the box's copy of its `settings.toml` (its PAM cannot unlock in a box),
  and the wallpaper it shows copied in. Checked on 5.6.0. v4's Quickshell config keeps its profile,
  renamed `noctalia-v4` (`OMABOX_DESK_SHELL` and box.json's `shell_guess` say that name for it).
- **A desk profile says what it was checked on** (#553): `up` says `its shell: CMD (PROFILE
  profile, checked on VERSION, from your config)`, or `unverified`, so a shell that changed under
  its name is noticed.
- **Caelestia in a desk box, checked** (#554): its config, its state (scheme, wallpaper) and the
  picture it shows come up as yours, its idle timeouts off in the box's copy. Its state folder is
  made, empty, when you have none, so a scheme set in the box recolours it (it watches that folder
  from its start).
- **Waybar in a desk box, checked** (#556): started by your Hyprland config or as its user service
  (`systemctl --user enable waybar`), your bar comes up as yours, its whole `~/.config/waybar`
  copied (what it includes, its scripts). Checked on 0.16.0.
- Desk profiles read and edit TOML files as well as JSON (`images`, `idle`, the new `lock`), the
  rest of the file kept as written.
- **Dux Shell 2.x in a desk box, checked** (#510): the `dms` profile copies 2.x's `~/.config/dms`
  and `~/.local/state/dms` (and 1.x's `DankMaterialShell` folders, which 2.x moves at its start; a
  2.x user's old names, links to the new ones, are copied once), and turns its idle timeouts and the
  settings that lock it by themselves off in the box's copy. Checked on 2.1.2.

### Fixed
- The suite no longer fails "host workspace untouched" when Hyprland or your shell changes the
  host's workspace with no event (a monitor re-plug), and test/run.sh is clean under shellcheck 0.12
  (#572, #573).
- **A stock box names nobody** (#570): `up --stock`, the box for a showcase or a shot for someone
  else, had your login name, your hostname and git's name and email, which a shell's user tile, a
  terminal's title or a `git log` shows. It is `user` on `omabox` now, as a clean box, git's
  `user@omabox` too (a clean box had kept your git name and email as well); `--keep identity` keeps
  yours. Boxes that are neither keep your names, as before.
- **A desk box copies the config of a shell `--ro-bind` brings** (#568): a shell your Hyprland config
  starts by a full path outside /usr and HOME, made visible with `--ro-bind DIR`, was said not
  installed and its config, state and lock or idle edits left out, while the box started it all the
  same. The copy now sees what the box mounts, as the box does.
- **`tree --layer` reads the text of a `--shell` or desk shell that runs Quickshell** (#569): Dux
  Shell, Caelestia or a `qs -p` bar started by `--shell` (or as a desk box's shell) now gets the text
  reader Omarchy's shell has; a native shell (Waybar, Noctalia v5) is not given it. tree's message
  no longer says the box's shell always has it, and says how to add it to another Qt Quick program.
- A desk profile's `lock` line no longer makes its file's folders in the box, only the file in a
  folder the copy brought.
- **A Chromium started with `--force-renderer-accessibility` before a box's first `tree` has a
  tree** (#551): `run` turns the box's accessibility bus on before a command with the flag (a
  Chromium started while it was off never joined it), and one that started off the bus with the
  flag anyway is told to start again, not to add a flag it has.
- **`tree` leaves out an iframe's rows outside it** (#552): rows scrolled out of an iframe were
  printed, and found by `--find`, at places on the page a click would miss; a node wholly outside
  its document's part in view is now left out, as one outside the window was (`--all` keeps it).

## 1.12.0 — 2026-12-07

Under `--json`, a failure is JSON too: a code to branch on, the message and a hint, and for keys,
click, scroll and drag whether any input went out and whether it is safe to try again. `tree` reads
a Chromium or Electron page started without the accessibility flag. Inside, the long commands are
split at their seams and a lint ratchet keeps them so; a failed `record stop` cleans up as a
finished one does.

### Added
- **Errors under `--json` are JSON too** (#547): a call with `--json` that fails prints one object
  on stdout, `{"error": {"exit", "code", "message", "hint"}}` (`code`: `no_box`, `no_window`,
  `ambiguous`, `covered`, `stopped`... else `usage`, `timeout`, `failed`), as well as its line on
  stderr; exit codes are unchanged. An agent parsing JSON had nothing to branch on.
- **Whether input went out** (#547): `keys`, `click`, `scroll` and `drag` say `delivered` (`none`,
  `sent`, `verified`) and `retry` (`safe` only when nothing was sent) in their `--wait --json`
  document and their errors, and a refusal before any input went out ends in "(nothing sent)".

### Fixed
- **`tree` reads a Chromium or Electron page started without `--force-renderer-accessibility`**
  (#544): its frame read as childless until its attributes were asked, and a long page first came
  out as an empty placeholder; `tree` now wakes the frame and waits out the placeholder (at most
  1 s).

### Changed
- **The lint ratchet** (#530): clippy now refuses new long functions, repeated match arms, and sleeps
  or child processes that bypass omabox's signal handling; the suite runs clippy as CI does.
- **A desk box reads a config's commands one way** (#530): the autostart policy and the shell slot
  share one reader, checked against one table of cases with the host's. The policy now sees what a
  subshell `( ... )` or a `$(...)` runs (a `(hypridle)` is dropped as idle, as `hypridle` is).
- **A failed `record stop` cleans up as a finished one does** (#530): whatever step failed, the
  box's recording state goes; its recording files go once the video is out (they stay for a retry
  before that).
- **The code behind `up`, `check`, `shot`, `record stop` and teardown is split at its seams** (#530):
  no behaviour change; waits are bounded by the clock as they say, not by counting tries.

## 1.11.0 — 2026-12-07

Connected boxes start with the newest pasta (2026_12_04, which Debian has and Arch will), and
omabox works on Debian and Ubuntu where `/bin/sh` is dash. The guard stops notifications from an
agent's shell. `log run all` searches every job's log. `tree` keeps what a slow read got, reads
past long lists, sees GTK 3 menus, placeholders and clickable page elements, and `click --find`
refuses a control behind a dialog. Fixes from agents' reports to `--ro-bind`, `run -d`, `keys` and
`check`.

### Added
- **`log run all`** (#537): every `run -d` job's log at once, each under its pid and command, so
  `--grep` searches them all in one call.

### Fixed
- **The guard refuses `notify-send` and `omarchy-notification-send`** (#540): a test run in an agent's
  shell whose code sent a notification popped it up on your desktop (the guard took the display, not
  the session bus). They exit 1 and name `omabox run` and `omabox log notifications`; `omabox host --`
  still sends one when you asked.
- **Connected boxes start with pasta 2026_12_04 and later** (#548): that pasta forwards the
  ephemeral port range with `auto` again and refuses omabox's extra rule for it ("Forwarding
  configuration conflict"), so no connected box started (Debian sid has it; Arch will). omabox now
  reads pasta's version and passes that rule only to an older pasta.
- **`log missing` works where `/bin/sh` is dash** (Debian, Ubuntu; #550): dash dropped the box's
  not-found hook for everything started through `sh`, so almost nothing was logged there.
- **`keys -t` and `--pass` refuse text while a key is held** (#541): after `keys down:shift`, text
  was typed in capitals (Hyprland joins every keyboard's modifiers). `keys up:shift -t hi` in one
  call still types.
- **`tree`, `keys --window` and `shot --window` on a stopped app say so at once** (#541), instead of
  waiting out their timeout.
- The suite checks every `omabox CMD --opt` line in the agent skill against the command's options
  (#541), so a renamed option can't leave the skill teaching one that fails.
- **`--ro-bind` of a link mounts it where you named it** (#531): a link given as the folder goes in
  at its own path and its target's, a link given as DEST is where the mount goes; before, both went
  to the link's target alone, and the box showed nothing at the path you named. The note for a path
  the box lacks names a link on its way.
- **`run -d --replace` looks through a leading `env NAME=VALUE`** (#536): `--replace -- env X=1 app`
  replaces `app`'s job, and the other way round; before, the old window stayed up beside the new one.
- **`tree` shows an empty field's placeholder** (GTK 4, Gecko; `[placeholder]`) and **a page's unnamed
  clickable element** (`[clickable]`), so `--find` and a look at the tree find them (#544).
- **An open GTK 3 menu is in the tree**, and `click --find` picks its items (#543); **a control behind
  a libadwaita alert dialog is refused** instead of clicked (the click would land on the dialog).
- **`tree`'s text view reads 50 rows of a long list and says how many more** (#542), so the buttons
  beside a long page list are read too; `--find`, `--json` and `--all` read every row.
- **A slow or stalled tree read keeps what it read** (#532, #542): `tree` and `wait tree` stop at a
  deadline of their own and print what they had, said, instead of nothing at the timeout; an app
  that stops answering mid-read ends the read at once, so `wait tree` polls again sooner.
- **A `check point -g` crop on a modal dialog no longer turns "changed" on the rows behind it** (#534):
  elements wholly behind a modal dialog in the crop are left out of its tree comparison.
- `keys --wait` and `click --wait` that see nothing begin within `--start` say a slow window (a
  file chooser) may come later and `--start 5s` waits for it (#535).
- `run -d xdg-open` (and `gio open`, `gtk-launch`, other launchers) ending at once is said as its
  hand-off to the app, not as a command that needed no `-d` (#533).
- A mount refused under `/dev/shm` says a folder in `/tmp` is in RAM too and can be bound (#538);
  `help check` gives `--runs`' range, 2 to 9 (#539).
- `test/distros-boxes.sh` reads a RAM HOME's mount without `findmnt`, which openSUSE's container
  lacks (#549).

## 1.10.1 — 2026-12-07

Fixes from the review of 1.10.0: `--home-ram`'s failure paths and its sweep, `record --frames-log`
with a relative or linked path, `frames -- ACTION` and `scene` that could report what did not
happen, `log missing` on a program named by its path, the session scripts refusing to run outside a
box, the bar widget's actions that never answered. Three security holes are fixed (see Security: keys in
the look a box is seeded with, host files and escapes reached through omabox's reads of a box,
protected ports at a container's address); update. The docs catch up with Omarchy 4.6's dock.

### Security
- **The look a box is seeded with holds no keys, and more stores stay out of every box**
  ([GHSA-p9wf-37g9-9g4v](https://github.com/diogochaves/omabox/security/advisories/GHSA-p9wf-37g9-9g4v)):
  the terminal configs, branding, themes and toggles copied into an Omarchy box get the content check
  `extensions/` had (a kitty.conf's `env OPENAI_API_KEY=...` stays out, said; another file over
  1 MiB too; pictures and videos copied unread). Omarchy 4.6's clipboard history, GitHub dashboard,
  AI usage and notifications, every channel of the browsers (`google-chrome-beta`, ...), the Code
  family, Copilot CLI, Grok, Telegram, KDE's wallet, Shopify CLI, wrangler, shell histories and the
  stores `GNUPGHOME`, `PASSWORD_STORE_DIR`, `DOCKER_CONFIG`, `CARGO_HOME`, `KUBECONFIG` and AWS's
  file variables move are refused as mounts and seeds. A mount below another one, reached through a
  link in that one's folder (which put a host folder over the box's `/usr/share/doc`), is refused.
- **omabox's reads of what a box writes are bounded and plain**
  ([GHSA-phfw-cj6j-g4h4](https://github.com/diogochaves/omabox/security/advisories/GHSA-phfw-cj6j-g4h4)):
  Quickshell's crash reports (a sparse or FIFO one filled memory or hung nearly every command),
  a scene file (a FIFO or `/dev/zero`), `record sheet`'s marks (read from a host folder a box swapped
  in) and a RAM HOME's files once its holder is gone (another process's file read as the box's);
  a window's class and a workspace's name now reach your terminal plain in `windows`, refusals,
  `--wait` and a hang's warning (an app_id holding an escape such as OSC 52 reached your terminal as is).
- **Protected ports are refused at a container's address too**
  ([GHSA-5xpx-7fjq-xphf](https://github.com/diogochaves/omabox/security/advisories/GHSA-5xpx-7fjq-xphf)):
  a service published as the same port (`8080:8080`) listens on its docker, podman or libvirt
  bridge's address, where a connected box reached it. The rule now holds the subnets of the host's
  bridges and veths. A container publishing `8080:80` is still reached on port 80 there
  (`docs/network.md`).

### Changed
- **`log missing` says whose hook it is**: the not-found hook is bash's, so where `sh` is dash an
  `sh -c` whose stderr is thrown away is not seen (1.10.0's notes said any shell's). A shell's miss
  of a program named by its path (`sh -c ~/.config/x/helper.sh`), which no hook sees, is now read
  from its line in a log, and `~/missing.log` keeps its newest few MiB
  ([#525](https://github.com/diogochaves/omabox/issues/525)).
- **The guard's agent hook marks only commands that run omabox** (`omabox ...`, `bin/omabox ...`),
  no longer every Bash command whose text holds the word (`cat crates/omabox/...`, a path through
  `~/.cache/omabox`), which auto mode then refused once
  ([#526](https://github.com/diogochaves/omabox/issues/526)).
- **`./release.sh --upload` checks the tag and what the release has**: the tag here must be the one
  pushed to origin, the upload goes to origin's repository wherever it is run from, and a release
  that already has another sum for the tarball is refused unless `--force`
  ([#527](https://github.com/diogochaves/omabox/issues/527)).
- **The bar widget's actions and settings calls have a time limit**: an action (down, shot, peek,
  clip, keys-to-box, a new box) is stopped after `actionTimeoutSec` (120 s) with what it started and
  notified as "omabox CMD did not answer in N s"; the settings calls take `listTimeoutSec` (15 s).
  One that never answered left every button "still busy" until the shell restarted
  ([#527](https://github.com/diogochaves/omabox/issues/527)).

### Fixed
- **`record --frames-log` refused `..` or a folder reached through your own link**: the path is
  resolved as `-o`'s is. A log that cannot be written at the stop is said and the stop goes on (the
  sheet, the answer, exit 1), and a take longer than a log holds (131071 frames: 36 min at 60 fps)
  is said before the second pass instead of after it
  ([#523](https://github.com/diogochaves/omabox/issues/523)).
- **`frames -- ACTION` could report an idle screen without running the action, exit 0**, when its
  watcher was slow to start: it now waits 35 s, then says the action was not run and exits 1
  ([#523](https://github.com/diogochaves/omabox/issues/523)).
- **`scene` again took another window for a closed one**: Hyprland gives a closed window's address
  to the next at once, so a scene's window was "kept" as the wrong app. A name's window is now known
  by its address, stableId, pid and class
  ([#523](https://github.com/diogochaves/omabox/issues/523)).
- **`record sheet VIDEO` stopped by a signal left its copy of the video in the box**: removed on any
  way out, and what a KILL left is swept by the next sheet
  ([#523](https://github.com/diogochaves/omabox/issues/523)).
- **`--home-ram`'s failure paths**: an `up` of a box already up says "already up" whatever RAM is
  free; an `up` that fails before the launch frees its RAM HOME; a throwaway `run --home-ram` killed
  while its box was being made leaves no holder or folder in `/dev/shm`; the sweep no longer ends the
  RAM HOME of a box still running whose folder went; with `--systemd` the holder runs in a scope of
  its own, so the box keeps its HOME when the caller's unit ends; and `/dev/shm/omabox-UID` stays
  once made (empty), where removing it made another `up --home-ram` fail
  ([#524](https://github.com/diogochaves/omabox/issues/524)).
- **A desk box's autostart policy read a launcher's options with a value as the program**: `uwsm app
  -s b -- hyprlock` is the lock, dropped (it ran); and the shell slot takes a bar started by
  `systemd-run` without `--` or by `bash -l -c` (it ran beside the slot)
  ([#525](https://github.com/diogochaves/omabox/issues/525)).
- **The not-found hook broke a `set -e` script whose parent had exited**: bash's message and 127
  come back, and the line is logged
  ([#525](https://github.com/diogochaves/omabox/issues/525)).
- **share/'s session scripts refuse to run outside a box**, as the input tools do: run from a host
  shell they could restart your shell, ask your Hyprland for an output or end it
  ([#525](https://github.com/diogochaves/omabox/issues/525)).
- **A desk file whose name holds a control character** (a newline, a tab) is left out of a desk
  box's copy and of `--desk-shell`'s seed, said, instead of forging lines of the copy's report
  ([#526](https://github.com/diogochaves/omabox/issues/526)).
- **`look page` on a file with `#`, `?`, `%` or a space in its name** shot Chromium's "file not
  found" page: the path now goes into the URL encoded
  ([#526](https://github.com/diogochaves/omabox/issues/526)).
- **A Hyprland linked with an RPATH** was said to run omabox's aquamarine while its loader took the
  RPATH's: such a Hyprland now runs, and is said to run, on that one
  ([#526](https://github.com/diogochaves/omabox/issues/526)).
- **A `down` while other commands ran on the box could miss another agent's use** of it: a box's
  state files are written new and renamed, never truncated in place; and `shot --grid` without
  ImageMagick says "not found in PATH" as every command does
  ([#526](https://github.com/diogochaves/omabox/issues/526)).
- **`install.sh`'s grim check** could fail on a grim that writes its help in more than one write
  ([#527](https://github.com/diogochaves/omabox/issues/527)).
- **The distribution runs** (`test/distros*.sh`) fail on a failing `setup` or `doctor`, take down a
  stopped run's VM, and also run `--home-ram`, `scene` and `log missing`
  ([#527](https://github.com/diogochaves/omabox/issues/527)).
- **The suite's end check** also sees a RAM HOME's holder and fails on a RAM HOME of the run left in
  `/dev/shm`; a run stopped midway no longer leaves its boxes in runtime dirs of their own running;
  its floor of checks is 90% of a full run again, and a full run prints its counts beside the floors
  ([#528](https://github.com/diogochaves/omabox/issues/528)).
- **The docs**: Omarchy 4.6's dock (on every workspace by `dock.visibility`, a tucked one still
  taking input on its edge), `OMABOX_AGENT` in the help, `dock --json`'s `visibility`, `record stop
  --json` and `gpu`'s `sampled`/`source` in the JSON table, `setup --aquamarine`'s third source and
  its ABI check, the versions tested, and SECURITY.md's proofs (a unit check now holds each test it
  names to the suite) ([#529](https://github.com/diogochaves/omabox/issues/529)).

## 1.10.0 — 2026-12-04

A box's HOME can live in RAM (`up --home-ram SIZE`) for runs that write a lot, `log missing` lists
what a box's programs tried to run and couldn't find, `run`, `path` and `look` no longer take a
sibling agent's box for the caller's, and `frames` keeps a steady pace steady on a busy machine.

### Added
- **`up --home-ram SIZE`: a box's HOME in RAM, capped at SIZE**, for a run that writes hundreds of
  MB or more into HOME it needn't keep, so it wears no drive. Opt-in only: a HOME stays on disk by
  default. A write past SIZE gets "no space left" in the box, never more of your memory; `up`
  refuses a SIZE below 64M or above the RAM free now (MemAvailable). On the host it is
  `/dev/shm/omabox-UID/NAME/home` (`path --home`, a script writing into it and `log` after a crash
  work as before); `ls` shows what it holds; `down` frees it and leaves nothing in /dev/shm. `run`
  takes it for a throwaway box; not for an agent inside ai-jail
  ([#520](https://github.com/diogochaves/omabox/issues/520)).
- **`log missing`: the programs something in a box tried to run that aren't installed**, counted,
  with who tried (`12x  xmllint  (qs, pid 41: sh -c xmllint ...)`; `--json`). For trying someone's
  shell or plugin whose README misses a dependency, or an app that shells out to a helper. Every
  box exports a bash not-found hook (it costs nothing until a command is missing, and prints bash's
  own message), so any shell's miss is seen, its stderr thrown away or not; the box's logs add
  Quickshell's Process, Python's subprocess, GLib, Node and Go failures. A compiled program whose
  failed exec prints nothing is not seen
  ([#453](https://github.com/diogochaves/omabox/issues/453)).

### Changed
- **`run`, `run -d`, `path` and `look` decide "no box" per agent**: when the agent is known (the
  guard's hook, `OMABOX_AGENT`) and the session's only boxes up are another agent's, a foreground
  `run` starts its throwaway box as with none, with a note naming theirs (`-b NAME` uses one);
  `run -d` says the `up` it needs and names theirs, and `path` and `look` do what they do with no
  box, instead of stopping at "this agent has none in this session". Without an agent id, or with a
  box of the caller's own up, it is as before
  ([#521](https://github.com/diogochaves/omabox/issues/521)).

### Fixed
- **`frames` lost a steady pace in a box under load**: a 30 Hz redraw whose intervals jitter by a
  few ms on a busy machine was called nearly all late frames. An interval now keeps the pace within
  half a refresh of it, the same margin the late rule gives it, so it is said as `steady at 30 Hz
  (every 2nd refresh)` with only its truly late frames counted
  ([#522](https://github.com/diogochaves/omabox/issues/522)).

## 1.9.0 — 2026-12-04

Subagents of one Claude Code session are told apart: the guard's new hook names the agent behind
each omabox command, so `ls`, `down` and the "no box" hints know whose box is whose. **Run `omabox
guard on` once after upgrading** to install it. `record` says what else shared the GPU, `gpu` gives
the other boxes a figure on NVIDIA, and Omarchy's own shell tests run in a box but for three that
need root-owned folders.

### Added
- **`record` says what else shared the GPU while it recorded**: its stop (and `--for`, `-- ACTION`)
  ends with the same `shared the GPU ...` line as `frames`, on stderr, over the take from start to
  stop. `record stop --json` (and with `--for`, `-- ACTION`) prints `{file, sheet, shared}` instead
  of the paths; not for a jailed agent yet, which gets the line
  ([#517](https://github.com/diogochaves/omabox/issues/517)).
- **`gpu` on NVIDIA gives the other boxes a figure**: from the `nvidia-smi pmon` run it already
  makes, each process told by its pid namespace, as % of the GPU the driver samples each second
  (SM, encoders, decoders), not engine time. `shared` in `--json` gains `sampled` and `source`
  (`"drm fdinfo"`, `"nvidia-smi pmon"` or null). `frames` and `record` keep names only on NVIDIA:
  they run no nvidia-smi beside what they time
  ([#518](https://github.com/diogochaves/omabox/issues/518)).
- **Subagents told apart**: the guard adds a Claude Code `PreToolUse` hook on Bash that marks each
  command naming omabox with the agent that runs it (a `# omabox-agent=ID` comment line; no
  permission given, other commands untouched), and `OMABOX_AGENT` names one by hand. With it, a box
  records the agent that started and used it (box.json `agent_id`, `ls --json`), `ls` names it, and
  `down` warns of a sibling's box in the same folder and no longer of one's own box from another
  folder. Without it, the old rule by folder, and `ls` says it is a guess. `omabox guard` reads an
  older guard as outdated until `omabox guard on` renews it. In auto mode Claude Code's classifier now
  and then refuses a marked call once; the same command runs on the retry
  ([#502](https://github.com/diogochaves/omabox/issues/502)).

### Fixed
- **A second Omarchy shell a test starts in a box keeps its command**: the box's `systemd-cat`
  stand-in treats only the box's own shell config as the box's shell; another one (Omarchy's
  `bar-startup-budget` test on a scratch copy) runs as given and no longer replaces the box's shell
  pid. Omarchy's own `test/shell` now fails 3 of 300 files in a box, all on root-owned directories
  a box cannot have ([#484](https://github.com/diogochaves/omabox/issues/484)).
- **A subagent is no longer pointed at a sibling's box as its own**: when the agent is known (the
  guard's hook, `OMABOX_AGENT`), "no box 'X' is up; this session's box is ..." names the caller's own
  boxes and another agent's as theirs (`another agent's in this session: NAME (subagent ID)`); a
  command run outside any repo no longer falls back to another agent's box, `down` offers a
  `down -b` for the caller's own only, and `up`'s note names its own only. Without an agent id it
  is as before ([#519](https://github.com/diogochaves/omabox/issues/519)).

## 1.8.0 — 2026-12-04

For agents that measure and wait: `frames` marks when the action ran and names a steady slower pace
instead of counting it late, `gpu` and `frames` say what else shared the GPU, and `wait`, `shot`,
`look`, `tree` and every action's `--wait` say when Hyprland holds an app as not responding. `scene`
sets the workspace shown and the window focused. One breaking change: `windows --json`'s
`fullscreen` is true only for a really fullscreen window, with a new `maximized` beside it (#474).
Omarchy 4.0 is no longer supported for Omarchy boxes (#312).

### Added
- **`scene` says the workspace shown and the window focused**: `"show": N` and `"focus": NAME`
  beside `"windows"`, set once the windows are, and said by `--json`. Windows open in the file's
  order on their workspace, each beside the one before it, so dwindle splits them in that order.
  `"windows": []` is a scene too: `up --scene` can start a box on a workspace with no window
  (#496).
- **`frames -- ACTION` marks the action**: `action_start_ms` and `action_end_ms` in `--json`, on
  the clock of `times_ms`, an `action:` line in the text, and the late frames split into those up
  to the action's return and those in the hold (`late.during_action`, `late.during_hold`)
  ([#498](https://github.com/diogochaves/omabox/issues/498)).
- **`gpu` and `frames` say what else shared the GPU while they measured**: the other boxes rendering
  on it with their engine time over the same span (% of wall time, all engines; names only on
  NVIDIA, whose driver keeps no per-process time), and when your desktop's compositor drives a
  screen from that GPU, that it does, with the desktop's processes' time. `shared` in `--json`.
  Read from `/proc` as `gpu` reads a box's own figures; nothing is asked of another box or of your
  desktop ([#499](https://github.com/diogochaves/omabox/issues/499)).

### Changed
- **`windows --json`'s `fullscreen` is true only for a really fullscreen window** (the whole screen,
  no bar), no longer for a maximized one, which has a new `maximized` bool beside it;
  `fullscreenMode` is unchanged. The old meaning is `fullscreenMode != "none"`. The `window_state`
  change (`events`, an action's `--wait` line and JSON) follows: a maximized window is `now
  maximized` / `out of maximized`, never `now fullscreen`, and the change has `maximized` too.
  `dock --json`'s per-monitor `fullscreen` (it was Hyprland's 0, 1 or 2) is the same two bools
  (#474, finding 783).

### Removed
- **Omarchy 4.0.** An Omarchy box needs Omarchy 4.5 or later, a month after 4.5 reached Omarchy's
  stable channel, as 1.2.0's `deprecated:` line said: `up` refuses an older one (the installed one or
  an `--omarchy` tree) on one line, and `setup` says so once done. Plain boxes still run there. The
  4.0 paths went with it: the clean box's shell-defaults bind (#410) and the bar's unsplit centre (#312).
  `config workspace special` stays: on 4.5 it is Omarchy's scratchpad console.

### Fixed
- **`frames` counted a steady 30 Hz redraw as all late.** A screen redrawn at a steady pace slower
  than its refresh is said as that pace (`steady at 30 Hz (every 2nd refresh)`, `cadence` in
  `--json`) and late is counted against it, not against every refresh
  ([#498](https://github.com/diogochaves/omabox/issues/498)).
- **An app Hyprland holds as not responding went unsaid.** While Hyprland's "Application Not
  Responding" dialog is up for an app, `wait still` and `wait change` are no longer satisfied: they
  answer 124 with "APP is not responding (Hyprland's dialog, since 12 s)" (with `--window`, only for
  that window's app); `wait window` of its windows waits for it to answer again; `shot` warns and
  `look` lists it under problems; `tree` names the dialog as Hyprland's not-responding one instead
  of giving the AccessKit hint. An action's own `--wait` (`click`, `keys`, `scroll`, `drag`, `run
  -d`) adds the same words to its line, its answer and exit code unchanged (with `--window`, only for
  that window's app), and `--json` of both gains `not_responding` (#487, finding 784).
- **A desk box's config error vanished from Hyprland's log.** The `ERR from omabox` line `omabox log
  hyprland` shows for a desk config that fails to load was overwritten by Hyprland's next line (it
  keeps that log open without appending); Hyprland now writes it itself (#514).

## 1.7.0 — 2026-12-03

Omarchy 4.6: boxes run on its release candidate as they ran on 4.5, the whole suite passing on its
Hyprland and on a rebuilt one. Omarchy changed where it keeps per-monitor workspaces, how its dock
shows, its stock bar (see-through), its window blur, its shell's crash handling and its aquamarine;
omabox follows each, and still runs on 4.5. Thanks to @OmarGonD, who found the first of them on the
rc and fixed it (#503).

### Fixed
- **Hyprland built against a downstream-patched aquamarine that adds a virtual method under the same
  soname** (e.g. Omarchy's `aquamarine 0.16.0-1.3` adding `IOutput::showsAdoptedPicture()`): omabox
  now compares exported `Aquamarine::` vtable sizes between its private build and the aquamarine
  Hyprland's own loader resolves, skipping the private build and falling back to Hyprland's instead
  of segfaulting at start (#503, finding 766).
- **Misleading S1 error when a box dies right after Hyprland comes up**: `seat_check` now checks
  whether the box is still alive before reporting an unreadable `/proc/<pid>/mountinfo`, so a
  startup crash reports `died while starting` with its logs (#503, finding 766).
- **Omarchy 4.6: omabox's own aquamarine fixes again** (keys held, the cursor, monitor windows kept
  off your workspace). `omabox setup --aquamarine` now builds on Omarchy's aquamarine patches when
  your Hyprland is built against them, and `doctor` no longer sends you round `setup --aquamarine`
  when no build of omabox's fits (#504, finding 767).
- **`record --frames-log` with a relative path** failed with "Invalid argument"; it is the caller's
  folder's now, as `-o` is (#500, finding 768).
- **`scene` on a box with named workspaces** (a desk box's names file) reported every window on a
  named numbered workspace as misplaced and exited 1; a number is matched by id now, and
  `windows --json` has `workspace_id` beside the name (#495, finding 769).
- **`frames --json -- ACTION`**: the help and the skill now say that the action's output goes to
  stderr, so stdout is the report alone (`2>&1` mixed them; #497, finding 770).
- **`drag` and `click` at a point a layer draws over**: a layer other than the notifications or the
  dock is said as one that *may* take the input, no longer as one that does (a frame's edge overlay
  draws there and leaves the press to the window; #501, finding 771).
- **Omarchy 4.6: boxes came up on workspace 11** (4.6 moved its per-monitor workspace file): the
  box seeds both layouts now, so its screen is on 1 again (#505, finding 772).
- **A jailed agent's box on a private aquamarine its Hyprland cannot load** died while starting:
  the ABI check now runs for a jailed caller too (#511, finding 773).
- **A Hyprland whose RUNPATH holds its own aquamarine**: omabox named `/usr/lib`'s copy instead of
  the one the loader takes (#512, finding 774).
- **"skipping the aquamarine in …" on every command** while a private build does not fit: said by
  `setup --aquamarine` now, explained by `doctor` (#513, finding 775).
- **`diff` on Omarchy 4.6** listed the shell's clipboard history and agent state as changes; they
  are noise now (#510, finding 776).
- **Omarchy 4.6's dock**: `dock`, `windows` and input checks follow 4.6's rules (on every workspace,
  tucked by its visibility setting) instead of 4.5's floating-only dock (#507, finding 777).
- **`check` on Omarchy 4.6**: a clean box has blur off and an opaque bar, so holes behind windows
  are found again, the stock bar's see-through glyphs are no holes, and runs agree (#508,
  finding 778).
- **Shell crashes on Omarchy 4.6 went unreported**: 4.6 turns Quickshell's crash handler off; a
  box's shell has it again, so `up`, `restart-shell` and the next command name the crash and its
  report (#506, finding 780).

## 1.6.1 — 2026-11-26

### Fixed
- **1.6.0 could not be packaged**: one of the crate's own tests failed (the command log had no
  rule for the values of `up --scene` and `record --frames-log`), and a package's build runs
  them. An installed 1.6.0 works; update to build a package (finding 765).

## 1.6.0 — 2026-11-26

What a night of about twenty agents measuring a shell's animations asked for: a known desk in one
command, the times of a box's frames, a recording that says which frame each of its frames holds,
and less noise from `up`.

### Added
- **`omabox scene FILE`** (or `-`, on stdin): the windows a JSON file lists, each opened by its
  command and put on its workspace (a number or `special:NAME`), floating, sized, placed or pinned
  as the file says, in one command that returns when every one is mapped as asked or names each
  that is not (exit 1). The box stays on the workspace it showed. Applied again it opens nothing
  twice: a window is known by its entry's name. `up --scene FILE` starts a box in that state
  (#489).
- **`window --pin`** pins a floating window (shown on every workspace), `--pin off` unpins it;
  `windows --json` has `pinned` (#489).
- **`omabox frames [DURATION | -- ACTION...]`**: how a box's screen ran. The time between the
  compositor's frames on its output (median, p95, p99, max), how many a second while it drew, and
  the frames that came late (over 1.5 refreshes after the one before, with the refreshes that went
  without one); `--json` adds each frame's time. An idle screen is "no frame" and a gap over
  `--idle` (250ms) a pause, listed apart. It names the GPU that drew the box, and says when the
  numbers are software rendering's or an interactive box's (about 15 frames a second when hidden)
  (#488).
- **`record --frames-log FILE`** (with `stop`, `-- ACTION` or `--for`): which captured frame each
  frame of the video holds, when the compositor drew it, whether it is new or the one before
  repeated, and how many captures the video's fps left out before it, with one line that counts
  them (`92 frames: 61 new, 0 repeated, 30 skipped`). Counted by ffmpeg's own fps filter over the
  same recording, not estimated (#488).
- **`--layer NS:top`** (`:bottom`, `:left`, `:right`) picks one of several layers that share a
  namespace, as a frame drawn with one layer per screen edge has; their addresses change at each
  shell restart. For `tree`, `wait tree` and `shot` (#494).

### Fixed
- **`record --from 0`** (and `0s`, `0ms`) is the video's first frame; it was refused as "not a
  time" (#492).
- **`look page file:///...`** is the file it names: its folder is mounted for the look's own box
  (or the look refused in a box that lacks it), with a `#fragment` or `?query` kept, on a path
  too. It was opened as a URL the box could not see, and Chromium's error page was shot with
  "problems: none" (#491). An `http://` page nothing answers at is a problem too (`nothing
  answers at HOST:PORT from the box`).
- **`up --desktop desk --autoreload`** reloads when the box's copy of your `hyprland.lua` is
  edited; only `omabox reload` did (#482).
- **`diff --seed`** no longer lists the folders a box's plugins and mounts sit on as added (#483).
- `help broker --long` names ai-jail's `config.toml` (#481); `docs/limitations.md` says the other
  distributions are tested in VMs (#485).

### Changed
- **`up` and `restart-shell` say less**: the widgets a hosting plugin places itself are one note
  naming them, not one each, and short the next time; the files `--desk-shell` leaves out are one
  line with each reason and its count (#493).

## 1.5.3 — 2026-11-22

Fixes and a cleanup of the code behind them, with no change to what commands do or print otherwise:
`ls --json` is byte for byte what 1.5.2 wrote.

### Fixed
- **`down`'s list of your boxes put `~` before every box folder when `HOME` was empty**; it shows
  them as they are now. Paths are compared by one rule everywhere (finding 759).
- **The check for a repo link that leads out of the repo took a top folder with trailing slashes
  wrongly** (`/r//` crashed it); no command passes one today (finding 760).

### Changed
- **The code behind `up`, `record`, `look` and box.json is restructured**: one "is this path under
  that folder" rule instead of about 40 copies, box.json read once into a typed record, `record`'s
  timing arithmetic done in-process instead of by awk (checked against awk on edge values).

## 1.5.2 — 2026-11-22

Security and hardening from a review of the whole codebase. A process in a box could make omabox
read a host file through a link in the box HOME, overwrite one through a link at a recording's
name, or keep a link that leads into your real HOME across a save; a desk box could get a key set
in Hyprland's own env syntax. All fixed, each with a test that plants the link, FIFO or key. Update.

### Security
- **What a box writes in its HOME is read by an fd opened beneath it, never through a link**:
  `look`'s job log, the plugin check, the shell's warnings, `run`'s failed-runs copy and every other
  read of a box HOME file; a FIFO there no longer hangs `up`, `plugin add` or `restart-shell`.
- **`record` writes its video, marks, captions and contact sheet through no link**, as `shot` does;
  so does `look --shots`' contact sheet.
- **A desk box's content check catches Hyprland's env forms** (`hl.env("API_KEY", ...)`,
  `env = NAME,VALUE`) and more token shapes (Google, Hugging Face, Groq, xAI, Stripe, npm, URLs
  with a password); more credential stores stay out of every box (`.npmrc`, `.pypirc`, cargo,
  rclone, Vault, sops/age, Copilot, Cursor and others).
- **Links in a box HOME are judged by where they resolve**: a link into your HOME or a folder holding
  it, to a file you can write, into the runtime dir or `/tmp`'s sockets, or through `/proc`, is
  removed (a writable file copied); links to devices and to folders elsewhere stay. Every restored
  save and `--seed` folder is checked, `path --home` warns by the same rule, and a check cut short
  says where it stopped.
- **`record sheet VIDEO`, `omabox log` and `look` read box files bounded and through no box link**:
  a video or log a box swapped for a link, a FIFO or `/dev/zero` is refused; logs are read from
  their last 8 MiB and printed plain (colour codes dropped, other controls as `?`); `-o` through a
  folder link a box planted is refused.
- **The secret check sees more**: a multi-line `hl.env(`, names like `_KEY_ID`, `_PASS`, Lua
  `["NAME"] =`, AWS secret keys, JWTs, keys in URLs, Perplexity, Replicate and Tavily keys; a plugin
  settings file over 8 MiB is held back unread.
- **The ai-jail broker trusts only an ai-jail in its own namespaces**, and only folders the jail
  really has; `peek` connects through the box's socket link, as `omabox env` does.

### Changed
- **The agent guard refuses Omarchy's theme, wallpaper and font commands** (`omarchy-theme-set`,
  `omarchy-theme-bg-set`, `omarchy-theme-bg-next`, `omarchy-font-set`), which changed your real
  desktop without a display, whatever `WAYLAND_DISPLAY` names (a box's from `omabox env` too), but
  hands them over under `omarchy update`, whose migrations would otherwise stop half way; the docs
  say exactly what the guard stops, and what Codex's does not. `guard on codex` makes the guard's
  runtime file itself.
- **`look`'s report is said plain**: a window title's or page's terminal escapes come out as `?`.
- **Every edit of a box's `box.json` holds the box's lock** and writes a temp file of its own, so
  concurrent commands no longer lose an edit or leave broken JSON.
- **Error lines**: a box that is not up, a program that cannot run, and io errors are said in
  omabox's words with the command that fixes them, never Rust's "(os error N)"
  ([#480](https://github.com/diogochaves/omabox/issues/480): a path no box may mount is no longer
  offered as a copy).
- **A TERM to `run` or `look` reaches the box they are starting**, which goes down at once.
- **`check run --json` survives a tab in `--base` or `-o`**, which shifted its summary's fields.

## 1.5.1 — 2026-11-21

`omabox shot --layer SEL`: a shot of the bar, a panel or a menu by the selector `tree`, `click` and
`wait` take. Every error line agents hit in a three-run benchmark with local models now ends with
the command that fixes it, and the agent guard refuses `hyprctl --instance`, which reached the
user's Hyprland past it. Update.

### Added
- **`omabox shot --layer SEL`: a shot of the bar, a panel or a menu** ([#473](https://github.com/diogochaves/omabox/issues/473)):
  the layer's rectangle of the screen, by the selector `tree`, `click` and `wait` take (its
  namespace, `address:0x...`, `pid:N`), with `--monitor NAME` when it is on several monitors. It
  goes with `--fit`, `--zoom`, `--grid`, `--changed`, `--burst` and `--json` (the layer's box), and
  `click --in` maps it to the screen. A layer not drawn yet is refused naming `wait layer`; one
  spanning its monitor is shot whole, said with the `-g` for a part.

### Changed
- **Every error line the three-run benchmark hit ends with the command that fixes it** ([#471](https://github.com/diogochaves/omabox/issues/471)):
  `omabox run hyprctl keyword ...` (itself or in a `bash -c` script) adds keyword's `hl.config`
  line after hyprctl's bare `unknown request`; a `run -d` that ends at once says, after its log,
  what to run instead (no `-d` for a command that ends, `omabox hyprctl` for hyprctl, a script's
  interpreter for 126, `./FILE` for 127, the terminals there for one that is not installed), and
  so does `look app`'s report; `run` without `-d` says on stderr, once its command has run 10 s,
  that it waits for it to exit and the `run -d` that leaves it running; `no box is up` for a look's
  own box, gone with its look, says so and how to keep one (`--keep-box`); `omabox lua` adds the
  next step after a Lua error about an object's fields or a missing function; `pixel` past 32
  points says to split them or zoom a shot.
- **The rest of the benchmark's error lines end with the command that fixes it** ([#478](https://github.com/diogochaves/omabox/issues/478)):
  `look plugin .`/`look theme .` from the folder above names the subfolder that is one, as the
  look to run; `look shot` and `look --shot` name `omabox look -o FILE`; `up --fresh` names `up
  --new`, `up --config` the `omabox lua 'hl.config(...)'` line; a throwaway box that failed to
  start says how its up ended when up said nothing (a run left with `&` goes with its shell) and
  what to run; `shot --layer` with `-g` gives both as `-g` commands; `--in` a shot of another box
  names that box (`-b` it, or gone with its look); look plugin `--open`'s `no live bar widget` says
  the widget has no panel, or is not on the bar; a shot named in a box's command is noted as on the
  host, `cp` it there.
- **The agent guard refuses `hyprctl -i`/`--instance SIG`** ([#476](https://github.com/diogochaves/omabox/issues/476)):
  it reached the user's Hyprland past the guard's signature (a benchmark run did). A `hyprctl`
  in `share/guard/`, first on a guarded agent's PATH beside `quickshell` and `omarchy-shell`,
  refuses it naming `omabox hyprctl -b BOX ...` (and `omabox host -- hyprctl ...` when the user
  asked for their desktop), passes the rest to the real hyprctl, and after a request the guard's
  signature cannot reach (`Couldn't connect to .../omabox-guard/.socket.sock`) adds the same line.

### Fixed
- **`omabox -b NAME look page FILE` and `look -b NAME page FILE` were refused** as `look: unknown
  option page`: `-b NAME` before look's kind is the kind's.
- **`look page` reported its window as `chromium`**, which `--window chromium` does not select
  (Chromium's `--app` windows have a class of their own): the line names its address as the
  selector.
- **A look's report cut a problem before the commands it ends with** (`its Hyprland did not
  answer (h… (+62 chars)`): each line of a problem is cut on its own, its last `(... omabox ...)`
  kept whole.
- **`wait change --since` and `wait still --like` refused a shot of a strip as wide as the screen at
  its top** (`shot -g "0,0 1920x30"`, a top bar's `shot --layer`) as scaled: it was taken for a
  whole screen by its width alone.
- **`look app` from a folder in no repo gave a 127 hint that failed again**: its throwaway box
  runs the program in its HOME, without the folder. The report says so and names the look that
  mounts it (`omabox look app --overlay DIR -- python3 hello.py`); a script that ends at once gets
  its 126/127 note too, and one that ends with status 0 at once is said so, not as `no window
  within 10s` after the whole timeout.
- **`diff` on Omarchy 4.0 listed Hyprland's `lastNag`** in an idle box (`+ ~/.local/share/hyprland/`):
  it is noise, as `lastVersion` beside it already was.

## 1.5.0 — 2026-11-20

`omabox look`: an app, a plugin, a theme or a web page checked in one call, with a shot, what it
shows as text and the problems it logged; in the box you already have up, or in one of its own.
`omabox look` alone reports your box as it is now and only what went wrong since the last look.
Also `snapshot` and `diff` (what a program wrote into the box HOME), a command log for each box,
theme checks, a widget's text without OCR, and a skill short enough for small local models.
Update.

### Added
- **`omabox snapshot` and `omabox diff`: what a program wrote into the box HOME** ([#446](https://github.com/diogochaves/omabox/issues/446)):
  `snapshot before`, then install, use and remove a plugin or an app, and `diff before` lists what
  was added, changed or removed, grouped by area (autostart, systemd user units, mimeapps.list,
  desktop entries, the shell's settings, `~/.config`, elsewhere in HOME...), a new folder as one
  line. What a box writes on its own is left out (`--ignore PATH` adds, `--all` shows everything),
  so an idle box diffs to no changes; `diff --seed` starts from what `up` seeded; `--json` too.
  Links are never followed and FIFOs never opened.
- **`omabox look app -- CMD`: does it look right, did it log errors, in one call** ([#461](https://github.com/diogochaves/omabox/issues/461)):
  a throwaway box, the program's window shot (keys first with `--keys` and `--type`), its problems
  and output in a short report, exit 1 when it found problems, nothing left up. `omabox look plugin
  DIR [--open]` does the same for a shell plugin: the bar shot, its panel with `--open`, its state
  and the shell's warnings about it. `omabox look theme DIR` applies a theme for real and shoots the
  desktop and a terminal printing its palette. `omabox look page FILE|URL` opens a page or a web
  game in Chromium in the box, with real frames (headless Chrome runs a `requestAnimationFrame`
  loop only a few times): `--hold KEY DURATION` holds a key over many frames, `--shots N` puts N
  shots over `--after` in a contact sheet, and the page's uncaught exceptions are its problems
  ([#463](https://github.com/diogochaves/omabox/issues/463)).
  A look works in the box you already have: with your box up (or `-b NAME`), each kind looks into
  it and leaves it as it is, so the same line after every rebuild or edit is the check (`look app`
  replaces the program it left running, `look plugin` restarts the shell, or adds the plugin).
  With no box up, or with `--fresh`, it is a throwaway box as above. `omabox look` with no kind
  reports the box as it is now: a screen shot, its windows, the active one's text, its plugins,
  and only the problems its programs and shell logged since the last look.
- **Theme checks** ([#462](https://github.com/diogochaves/omabox/issues/462)): `look theme` and
  `up --theme-dir` say what a person would notice: a key Omarchy reads that no fallback resolves, a
  value that is no `#rrggbb`, text too faint to read, a background that is too small, nearly one
  colour, or too bright or dark for the theme's mode. No stock theme trips them; each line says what
  stock themes score. They are notes in `up`, problems in `look`. An installed theme is checked
  by its name too: `up --theme NAME` and `look theme NAME` read it as Omarchy builds it, its own
  folder with yours of the same name over it.
- **A bar widget's text, without a screenshot** ([#467](https://github.com/diogochaves/omabox/issues/467)):
  `tree --layer omarchy-bar` lists the text the box's shell draws, `text "cups 391" @1845,5 58x16`,
  so `--find TEXT` finds what a widget shows and `click --find` clicks it; panels the same, on their
  own layers. Omarchy's bar sets no accessibility roles, so `tree` found nothing there and agents
  read the bar with OCR. `look plugin` prints the widget's text (`text:`) and, with `--open`, its
  panel's (`panel text:`). The box's shell runs with a small reader of its own Qt Quick items
  (`tools/qtext`, which needs Qt 6's Quick headers to build: `./install.sh` installs them).
- **Setting a Hyprland option, written down** ([#468](https://github.com/diogochaves/omabox/issues/468)):
  `omabox lua 'hl.config({ general = { gaps_out = 40 } })'`, read back with `omabox hyprctl
  getoption general:gaps_out`, in `help lua` and the skill's `ref/hyprland.md`. `omabox hyprctl
  keyword` (and `set`), which a box's Lua config answers `unknown request` with exit 0 (Hyprland
  0.56: `keyword can't work with non-legacy parsers`), now fails
  with the `hl.config` line for the option it was given.
- **`up` says when its GPU is nearly out of video memory** ([#470](https://github.com/diogochaves/omabox/issues/470)):
  under 1 GB free on the GPU a headless box renders on (a local model holding the rest), a note
  names the other GPU's `OMABOX_RENDER_NODE`. A warning only: `up` never picks another GPU itself.
  NVIDIA through nvidia-smi, amdgpu cards through sysfs.
- **A box's command log** ([#447](https://github.com/diogochaves/omabox/issues/447)): `omabox log
  commands [-n N] [--grep RE] [-f] [--json]` lists every omabox command run against the box, in
  order: when, the command and its words, whether it only looked, who ran it (pid, agent session,
  jailed or not), how long it took and how it ended (exit code, its error line); after `down` too.
  When several agents share a box, it says who clicked, typed or reloaded what. A typed text
  (`keys -t`), `--accept`'s password and the values of `--env` are never in it, only their lengths
  or names; a run's environment neither. Kept on the host, out of every box's reach, at most 512
  KiB a box. A command that reads every box (`ports`, `down --orphans`' search) is in the log
  of the box it was run against only, not of each box it passed.

### Fixed
- **`up` refused a Hyprland that finds its aquamarine through its RUNPATH** ([#460](https://github.com/diogochaves/omabox/issues/460)):
  a Hyprland built with its own aquamarine in a private folder under `/usr` (a local package beside
  the distribution's older aquamarine) ran as your desktop, but `up` said its soname "is not in
  /usr/lib". omabox now looks in that Hyprland's RUNPATH folders under `/usr` too, as the loader
  does, and `omabox --version` says where the library is. A Hyprland without a RUNPATH is picked
  as before. omabox's own aquamarine build (`setup --aquamarine`) is skipped, saying which symbol
  it lacks, when that Hyprland was built against a patched aquamarine it does not match: boxes
  died at start with "symbol lookup error".
- **`omabox log` printed lines of any length** ([#458](https://github.com/diogochaves/omabox/issues/458)):
  one of Hyprland's, its list of GL extensions, is about 8 kB. Each line is now cut at 400
  characters, ending `… (+N chars)`; `--width N` cuts elsewhere, `--full` keeps lines whole.
  `--json` records are never cut.
- **`wait still` (and an action's `--wait`) sometimes never settled beside a pulsing dot** ([#455](https://github.com/diogochaves/omabox/issues/455)):
  a pulse is taken for a blinker partway through its cycle, and each shade it then showed for the
  first time made omabox forget it and learn it again. Those shades are now learnt, once each.
- **A binary run from cargo's `target/release` could not start a box** ([#459](https://github.com/diogochaves/omabox/issues/459)):
  it looked for its tools under `target/`. It now finds the checkout it was built in.

### Changed
- **Trying someone else's shell in a box** ([#452](https://github.com/diogochaves/omabox/issues/452)):
  `docs/trying-a-shell.md` says how (a plain box, `--net isolated`, `--shell 'qs -p DIR'`), what a
  box blocks for it and what it does not; the skill's reference has the trial's two notes (a box is
  always a first run; edge gestures), and how to give a guided demo: `peek` while the agent drives,
  `--interactive` when the user does, never both at once ([#451](https://github.com/diogochaves/omabox/issues/451)).
- **Refusals name the command that does what was meant** ([#471](https://github.com/diogochaves/omabox/issues/471)):
  from the benchmark's transcripts. `omabox layers` and `omabox notify` (and other words agents try)
  name the command for them; `look hello -- python3 hello.py` says `omabox look app -- python3
  hello.py`; `shot --layer` says how a layer is shot; `pixel 20,540` gives the command with the
  points split; `hyprctl eval` of words that are no Lua gives the hl.config and `omabox lua`; `tree`
  of a Chromium off the accessibility bus gives the commands that start it again with the flag.
- **`find --image WORD` names the text search** ([#469](https://github.com/diogochaves/omabox/issues/469)):
  an `--image` that is no file or no PNG is refused with `--image takes a PNG; to find text: omabox
  tree --find TEXT` (`click --image`: `click --find TEXT`; `wait image`: `wait tree TEXT`).
- **The skill's reference is eleven pages in `skill/ref/`** ([#464](https://github.com/diogochaves/omabox/issues/464)):
  `reference.md` (159 KB) is split by topic (`look.md`, `shots.md`, `checks.md`, `input.md`,
  `session.md`, `builds.md`, `hyprland.md`, `shell.md`, `apps.md`, `agents.md`, `cli.md`), its text
  unchanged, and `SKILL.md` names the page (`ref: input.md`), so a small model reads one page of
  6-22 KB instead of the whole. `grep -rn TERM` the folder finds a term in all of them.
- **The skill's core is 3.6 KB and opens with the four looks** ([#464](https://github.com/diogochaves/omabox/issues/464), [#461](https://github.com/diogochaves/omabox/issues/461)):
  `SKILL.md` (8 KB) now holds the rules, `look app`, `look plugin`, `look theme` and `look page`
  first, a short loop and a table of which `ref/` page to read for a task; the step-by-step loop
  and driving an app are in `ref/loop.md`, the table for project instructions written for the
  real desktop in `ref/agents.md`. A small local model loads less than half of what it did.

## 1.4.1 — 2026-11-08

A fix for Omarchy boxes on a theme whose pictures are links into your HOME (a dotfiles or
wallpapers folder): the box gets copies, so the folder `path --home` gives an agent no longer leads
into your files, and the box shows those pictures. Also a short `omabox help`, one line a command,
the skill's loop typing with `--wait --tree`, and ai-jail 3's config path. Update.

**Omarchy:** as 1.4.0, Omarchy 4.5 and, deprecated, 4.0 (dropped in the first release after
2026-12-04), on Hyprland 0.56.2; 0.57.1 also runs boxes.

### Fixed
- **An Omarchy box's HOME held links into your real HOME** ([#448](https://github.com/diogochaves/omabox/issues/448)):
  a theme of yours whose wallpapers are links into another folder of your HOME (a dotfiles or
  pictures repo) was seeded with those links, so on the host the folder `omabox path --home` gives an
  agent's file tools led into your files, and in the box the pictures were missing. Each such link
  is now a copy of its file, as a desk box copies (no secret's name or content, 32 MiB a picture,
  1 MiB other files, 128 MiB in all), or is left out and `up` says so; `up --from` a save made
  before this fixes the save's links the same way. `path --home` warns about a link into your HOME
  for every box now, not only a desk box.

### Changed
- **Bare `omabox help` is an index: each command once, with a few words on what it is for**
  ([#450](https://github.com/diogochaves/omabox/issues/450)). It printed every command's options,
  147 lines, which agents cut with `head` to find one name. `omabox help --all` prints those lines
  as before; `help CMD` and `help --long` are unchanged.
- **The skill's loop types with `--wait --tree`**
  ([#449](https://github.com/diogochaves/omabox/issues/449)): the action's own line says what changed
  in the app's tree, instead of a `tree` call in a second turn; step 1 names `--expect tree TEXT`,
  and `omabox brief` says the same to a subagent.
- **ai-jail 3: `omabox broker on` says to add its `ro_maps` to `~/.config/ai-jail/config.toml`**
  (`$XDG_CONFIG_HOME/ai-jail/` when that is set), where ai-jail 3.0 moved its global config;
  ai-jail before 3.0 read `~/.ai-jail`, and 3.0 moves that file there on its first launch, so lines
  already added keep working. `broker off` and `up`'s "this sandbox refuses new namespaces" say so
  too. Tested with ai-jail 3.3.0: the broker reads a 3.x jail as it read a 2.x one, and a real
  Claude Code in the jail drives its own box. `docs/ai-jail.md` says how to start Claude in the
  jail on Omarchy 4.5, where mise's command wrappers cannot take their lock in the mise folder
  ai-jail maps read-only.

## 1.4.0 — 2026-11-07

Your own desktop in a box: `up --desktop desk` runs your Hyprland config, your shell and your look
at your HOME's path, on a copy of your files, held awake between an agent's steps. Also `window
--fullscreen` and `--maximize`, which set a window's state instead of toggling it, and `--net host`
for tools that scan your real LAN. Update.

**Omarchy:** as 1.3, Omarchy 4.5 and, deprecated, 4.0 (dropped in the first release after
2026-12-04), on Hyprland 0.56.2; 0.57.1 also runs boxes.

### Added
- **`up --desktop desk`: your own desktop in a box** ([#321](https://github.com/diogochaves/omabox/issues/321)):
  your Hyprland config, your shell and your look, where an agent can drive them without touching
  your session. The box HOME is the same fake HOME every box gets, made in its own folder, but
  mounted at your HOME's own path (`/home/you`, not `/home/sbx`), so what keeps absolute paths
  (DankMaterialShell's wallpaper, say) finds them in the box; nothing of your real HOME is mounted
  at it or above it.
  - **The copy:** `up` copies your `~/.config/hypr`, the config and state of the shell you run
    (found by `--shell`, by what your `hyprland.lua` starts, or by its systemd unit), and the
    wallpapers they show (where the shell keeps its wallpaper's path, and what your config's `swww`,
    `swaybg` or hyprpaper names; nothing else a copied file names), into the box's HOME before
    `--seed`. Links (stow, home-manager)
    are followed and copied as files, so nothing the box writes reaches yours; a link into a secret
    store, a secret's name or a file that holds a key's shape stays out, and so does what is over
    the caps. `up` says what it left out; box.json's `desk_copy` lists every file. A config the copy
    would refuse fails `up` before any box is made.
  - **Its files from the host:** `omabox path --home` gives the box HOME's folder as for any box;
    omabox's own links in it are relative, and `path --home` warns on stderr when the folder holds a
    link into your real HOME (following one from the host edits your file, not the box's). A mount
    inside another mount in that HOME (a font folder, the repo) is refused.
  - **Your config runs:** the box's Hyprland loads your `hyprland.lua` as your desk does, your look,
    input and binds with it, omabox's settings over it (the screen and monitors, no red error bar,
    the cursor's buffer). What it starts goes through an autostart policy: idle and lock daemons,
    your systemd session, system-bus applets and what the box runs itself are dropped, the rest runs,
    and each decision is a line of the new `omabox log autostart`. A `hyprland.conf` alone is
    refused (`hyprctl eval`, which keys, click and the rest use, refuses it).
  - **Your shell:** DMS, Noctalia, Caelestia, Waybar or a Quickshell config, found in what your
    config starts (through `env`, `setsid`, `uwsm app --` and `sh -c`) or by its systemd unit, runs
    in the box's shell slot, as `--shell CMD` does on a plain box: `up` waits for it and says which,
    and `ls` (and `ls --json`'s `shell_cmd`, `shell_from`), `pid shell`, `log shell`,
    `restart-shell` and the crash notes work on it. A second shell is dropped; `--shell CMD` runs
    another instead, `--no-shell` none; a config that starts none omabox knows makes `up` fail at
    once, saying so. A shell found whose program is not installed (a unit link left after its
    package went) is never started: `up` says so and the box comes up with no shell.
  - **On an Omarchy desk** (Omarchy installed and your config loading it; box.json's `desk_base`) the
    box is an Omarchy box running your config, its shell Omarchy's with your plugins and
    `shell.json`, on your wallpaper even when your backgrounds folder is a link into another repo
    (its pictures are copied; an intro video beside them is not). It takes `--plugin`, `--theme`, `--theme-dir`, `--dnd`, `--no-dock` and
    `--omarchy`, and refuses `--stock`, `--stock-bar` and `--keep` (not your desk). `--desk-shell`
    is part of `--desktop desk` now: alone it still works, with a note, for this release.
  - **Held awake:** your shell's own idle timeouts (a lock, a blank screen) would fire between an
    agent's steps, so a desk box keeps an idle inhibitor on a bare surface with no role, which
    Hyprland counts on every monitor, under a fullscreen window too (`tools/idlehold`, new;
    `install.sh` and the AUR package build it, `doctor` lists it), and turns a shell's timeouts
    off in its copy where it knows how (Caelestia). A shell's idle client that ignores inhibitors
    still goes idle. Inside a desk box labwc's `LABWC_PID`, which a shell may take for a labwc
    session, is `OMABOX_LABWC_PID`.
  - Refused for now: `--clean` (the HOME path carries your login name), `config desktop desk`, a
    jailed agent's desk box, `check run --desktop desk` (a check needs the same box every run), and
    `--net host` (your own programs on your network namespace would reach your session's abstract
    sockets).
- **`window --fullscreen` and `--maximize`: a window's state set, not toggled** ([#443](https://github.com/diogochaves/omabox/issues/443)):
  `omabox window --window SEL --fullscreen` makes the window fullscreen (the whole screen, no bar:
  for a take or a shot of the app alone), `--maximize` maximizes it (the bar kept), and `off` after
  either takes it out of that state. Asking again changes nothing, so an agent that does not know the
  window's state cannot flip it the wrong way, as the old `hyprctl dispatch fullscreen` toggle did.
  `windows` shows the state (`on-screen,active,fullscreen`), and `windows --json` has it as
  `fullscreenMode` (`none`, `maximized` or `fullscreen`).
- **`--net host`: a box on your host's network, for tools that scan the real LAN** ([#313](https://github.com/diogochaves/omabox/issues/313)):
  a connected box sits behind pasta, which answers for every address on its subnet, so a device
  scan there finds one at each. `up --net host` (or `run --net host`) shares your host's network
  namespace and keeps the rest of the box its own: seat, session bus, runtime dir, HOME. Only when
  you name it: never the default, and no `omabox config` key picks it. Its servers take your host's
  real ports, so they collide with your services and other host boxes (nothing is forwarded;
  `omabox ports` says `host-net`), it sees your real interfaces (VPN, Docker bridges), and its ARP
  and ICMP reach your LAN. Not for code you do not trust. Refused with `--allow`, `--addr`,
  `--xwayland` (its X server would catch your X11 apps), `--desktop desk`, inside ai-jail, and while
  `protect-ports` names a port.

### Changed
- `--net host` was a silent alias of `--net connected` (its name before every box had a network of
  its own); it is the mode above now, and `up --net host` says so in a note on stderr through the
  1.4 releases. A script passing `--net host` for a connected box should pass `--net connected`, or
  nothing (the default).

## 1.3.0 — 2026-11-07

omabox beyond Omarchy: plain boxes (`up --desktop plain`, with your own shell by `--shell`), chosen
by themselves where Omarchy is not installed; `install.sh`, `setup` and `doctor` on Arch without
Omarchy, Debian, Fedora and openSUSE; and Hyprland 0.57 beside 0.56 (`up --hyprland DIR`, the
aquamarine build for its soname). Also what an app notified (`log notifications`, `wait
notification`), one `run -d` job's log (`log run JOB`), real drag-and-drop by `drag`, and `record`
without libx264 and with every frame kept. Update.

**Omarchy:** as 1.2, Omarchy 4.5 and, deprecated, 4.0 (dropped in the first release after
2026-12-04), on Hyprland 0.56.2; 0.57.1 also runs boxes.

### Added
- **What an app notified: `log notifications` and `wait notification RE`** ([#430](https://github.com/diogochaves/omabox/issues/430)):
  every box records what reaches its notification server from `up` on, whatever server that is (the
  shell's, a plain box's, none yet): each notice with its app, summary, body, hints, actions and the
  id the server gave (one it gave late too, up to D-Bus's 25 s), and each close, dismissal and
  action; GTK apps' GNotifications included. `omabox log notifications` prints a line each (`--json`:
  a JSON object each); `omabox wait notification RE` waits for one whose summary or body matches. No
  more `dbus-monitor` in the box and grepping its output.
- **`up --hyprland DIR` runs another Hyprland version whole** ([#424](https://github.com/diogochaves/omabox/issues/424)):
  besides a binary, `--hyprland` takes a folder: an unpacked package (`usr/bin/Hyprland`), an install
  prefix (`bin/Hyprland`) or a build folder (`Hyprland`). Its libraries load first (its aquamarine is
  the box's) and its `hyprctl` is the box's, so a box can run Hyprland 0.57 on a desktop that still has
  0.56. `OMABOX_HYPRLAND=PATH` makes it the default for every `up`.
- **`up --desktop plain`: a box without Omarchy** ([#247](https://github.com/diogochaves/omabox/issues/247)):
  its Hyprland runs omabox's own small config (Hyprland's defaults, your keyboard layout, a terminal
  on SUPER+RETURN) and sees no Omarchy tree; it has no shell and a HOME with git's name and email
  only. Options that need Omarchy are refused. `ls` and `ls --json` say each box's desktop; Omarchy
  stays the default.
- **Setting omabox up on a distribution other than Arch** ([#247](https://github.com/diogochaves/omabox/issues/247)):
  `install.sh` knows Debian and Ubuntu, Fedora, openSUSE and NixOS besides Arch. It checks that
  distribution's packages under their own names and, for what is missing, prints the command that
  installs them (`sudo apt install …`, `sudo dnf install …`, `sudo zypper install …`) and stops; it
  runs sudo itself only on Arch, as before. NixOS is not supported yet (a box looks for its
  programs in `/usr/bin`): it says so and what it would need. Hyprland 0.56 or later, compared
  without pacman.
- **`omabox doctor` on a machine without Omarchy** ([#247](https://github.com/diogochaves/omabox/issues/247)):
  the Omarchy and theme checks are information (`info`, a new status in `--json`), not failures:
  plain boxes only. quickshell is information there too (only a shell in a box needs it); on
  Omarchy it is still required. Package names for NixOS, and Debian's quickshell and openSUSE's
  dbus packages corrected.
- **`up --desktop plain --shell CMD`: your shell in a plain box** ([#247](https://github.com/diogochaves/omabox/issues/247)):
  the box's shell is CMD (`dms run`, `qs -p DIR`, ...). `up` waits until it draws, says when it
  exits or crashes on the way, `omabox log shell` is its output, `restart-shell` starts it again and
  its crash is said as the shell's; `--quickshell` makes a build its `qs`. `ls` names it.
- **Plain boxes where Omarchy is not installed, and `--clean` on them** ([#247](https://github.com/diogochaves/omabox/issues/247)):
  without `--desktop`, `up` starts a plain box on a machine without Omarchy (the same test `doctor`
  and `setup` make) and says so; on Omarchy it is still Omarchy's. `omabox config desktop omarchy`
  or `plain` sets your default (`--desktop` wins). `up --clean` works on a plain box: its
  background is the `#ff00ff` sentinel `check` finds holes on, with the locale, pointer, network,
  animations and fonts frozen as on an Omarchy box.
- **`up --clean` shows no name of yours**: the box's user is `user` (no full name, in its own
  `/etc/passwd` and `/etc/group`) and its host `omabox`, so a greeting, a terminal's title or a
  prompt in a shot to publish carries neither. `--keep identity` keeps yours. Baselines approved
  before that show your name or host name will differ once.
- **`log run JOB` reads one `run -d` job's log** ([#429](https://github.com/diogochaves/omabox/issues/429)):
  by its pid, as `wait log JOB RE` takes it, however many jobs were started after it (a terminal,
  an `xdg-open`) and after it ended; `--grep`, `-n` and `-f` as for any log. `log run` alone still
  reads the latest job's. A pid no job had is refused naming the jobs there are, by `wait job` and
  `wait log` too. `run -d` now prints the job's pid alone on stdout (under `-q` too; `--print-log`
  still prints the log's path instead), so `J=$(omabox run -d -- app)` keeps it for `log run "$J"`,
  `wait job "$J"`, `wait log "$J" RE` and `stop "$J"`.

### Changed
- **`record stop` still makes a video when ffmpeg is stuck** ([#445](https://github.com/diogochaves/omabox/issues/445)):
  when the video's encode ran out of its time limit twice (ffmpeg 9.0.1 can deadlock, or a busy
  machine made it too slow), `stop` failed and left the raw recording in the box. It now copies the
  recorded H.264 into the MP4 without re-encoding it, which takes seconds, and says in one line what
  that video lacks next to a normal one: a steady frame rate, and whatever else was asked for (the
  sound, the drawn input, captions, the cut of still stretches, a layout's monitors composed into one
  picture: each is its own track instead); it is also larger. Only when that copy fails too does
  `stop` fail, keeping the raw files as before.

### Fixed
- **`up --interactive` says why its box never came up on aquamarine 0.15.1** ([#406](https://github.com/diogochaves/omabox/issues/406)):
  on an aquamarine without the fix for nested Wayland outputs (hyprwm/aquamarine#415), such as the
  system's 0.15.1, an interactive box's window could lose its size as it opened, and `up` gave up
  with only "Hyprland not up after 30s". When the box's Hyprland shows that (its output at 0x0),
  `up` now says so and points to `omabox setup --aquamarine`, which builds the fix.
- **`record stop` keeps every frame recorded before it, under load too** ([#444](https://github.com/diogochaves/omabox/issues/444)):
  wf-recorder drops the frames still waiting for its encoder when it is told to stop, so on a busy
  machine a video lost up to a second before the stop, even right after a `record hold` that had
  said those frames were there. Stop now waits for them to be written first (a few milliseconds when
  the encoder keeps up; at most 10 s, said if it runs out). The test suite's check of a stop whose
  ffmpeg hangs once no longer fails on a busy machine ([#445](https://github.com/diogochaves/omabox/issues/445)):
  the short time limit it set for the hung run also cut off the real encode after it, and a failure
  there now keeps the stop's output and its raw recording.
- **`click --in` a crop at a fractional scale lands on the pixel you read** ([#432](https://github.com/diogochaves/omabox/issues/432)):
  a pixel of a `shot -g` crop at 1.25, 1.5 or 4/3 was turned into a layout point by the image's size
  over the region's, which could put it a layout pixel off the one under that pixel. It now maps
  as `find --image` and `pixel` do, by its monitor's scale (`drag`, `pointer`, `scroll` and `pixel
  --in` too); `--fit` and `--zoom` shots map by their size as before.
- **A box's HOME is no longer removed while its `up` sets it up** ([#433](https://github.com/diogochaves/omabox/issues/433)):
  with several omabox commands at once (agents in parallel), a `down` and a new `up` of one name
  could meet another `up`'s sweep of gone boxes' HOMEs, which removed the new box's HOME as it was
  seeded (`up: could not write … in the box HOME`). The sweep now checks again under the name's lock
  and moves a HOME aside in one step before removing it. Every HOME removal is logged in
  `~/.cache/omabox/.removed.log`, with the process and the reason.
- **`drag` does real drag-and-drop in GTK, Chromium and Qt apps** ([#428](https://github.com/diogochaves/omabox/issues/428)):
  a drag in a GTK 4 app could stay a click (GTK starts one only on a motion 100 ms after the press),
  and one that began on the path's last step dropped at the window's centre (Hyprland's first word to
  the drop target), so a folder dragged onto a Nautilus bookmark gave "You cannot move a file over
  itself". The path now takes 150 ms at least and ends with a 1 px nudge and back, so the drag starts
  and drops where it ends; other drags end where they did.
- **A jailed agent's recording stopped outside the jail is no longer deleted at the next `up`** ([#433](https://github.com/diogochaves/omabox/issues/433)):
  its video went to `~/.cache/omabox/records`, the folder of box HOMEs, whose sweep of gone boxes'
  HOMEs took `records` for one. It now goes to `~/.local/share/omabox/records`; videos already in
  the old folder are moved there at the next `up`, which says so.
- **A box ends with its pasta under SELinux too** ([#247](https://github.com/diogochaves/omabox/issues/247)):
  on Fedora, SELinux refuses pasta the death signal that ends a box when pasta does, so a box whose
  pasta died stayed up without its network. Its reaper now ends it within a second or two, the box
  then dead as anywhere else.
- **`record` works where ffmpeg has no libx264** ([#247](https://github.com/diogochaves/omabox/issues/247), [#442](https://github.com/diogochaves/omabox/issues/442)):
  Fedora's `ffmpeg-free` and openSUSE's `ffmpeg` leave libx264 out, and `record start` failed with
  wf-recorder's "Failed to find the given codec". There it now records with openh264, which both
  distributions install with their ffmpeg: still an H.264 MP4, about 1.7 times the bytes at the same
  quality, `--crf N` its fixed quantiser, no `--crf 0` (lossless), and at most 4096x2304's pixels a
  frame (a larger monitor is refused, a larger `--monitor all` layout scaled down to fit).
  `record` says so at start and stop, and `omabox doctor` says which encoder record uses. With
  neither, `record` refuses before starting, naming the packages that bring one.
- **A crash inside a box no longer shows as a crash notification on your desktop where systemd's coredump socket is in use** ([#441](https://github.com/diogochaves/omabox/issues/441)):
  systemd 262's socket (a fresh install's default) records a crash whatever the box's core limit,
  and Omarchy's crash watcher announced it. `omabox setup` offers a filter for what the watcher
  reads (a drop-in for its unit in `~/.config/systemd/user`, Omarchy's script untouched), `setup
  --remove` takes it away, and `omabox doctor` says whether a box's crash would be announced.
- **`doctor` names the right file for the desktop session's PATH off Omarchy** ([#247](https://github.com/diogochaves/omabox/issues/247)):
  its fix for a session that cannot find omabox named Omarchy's `~/.config/uwsm/env` everywhere; on
  other machines it now names `~/.config/environment.d/`, which the systemd user manager reads.
- **A plain box's first shots no longer catch its screen zooming in** ([#247](https://github.com/diogochaves/omabox/issues/247)):
  Hyprland's default animation for a new output zoomed a plain box's screen in for most of a second
  after `up` returned, so a shot right after it was mid-zoom and `shot --no-pointer` could still show
  the pointer. Plain boxes turn that animation off (also for `monitor add`'s outputs).
- **A plain box's shell may be a launcher that starts it and exits** ([#438](https://github.com/diogochaves/omabox/issues/438)):
  `up --desktop plain --shell 'caelestia shell -d'` (or `qs -d`, or any script that starts the shell
  in the background) was taken as the shell exiting. The shell is now all its command starts, gone
  once nothing of it is left: `up` waits for a layer of the shell's own (not any process's),
  `restart-shell` stops all of it, and `pid shell` and `gdb shell` find the process it left.
- **A plain box keeps the config it started with across an omabox update**: its desktop
  (`plain.lua`) is copied into the box as the rest of its config is, and `omabox reload` refreshes
  both, so an update no longer mixes an old copy with a new file.
- **`setup` and `doctor` no longer suggest `setup --aquamarine` where it builds nothing**: for a
  Hyprland whose aquamarine omabox has no build for, they say what boxes use and what they go
  without. `tray` on a plain box says it has no shell, not `--no-shell`.
- **`protect-ports` on Debian and openSUSE** ([#439](https://github.com/diogochaves/omabox/issues/439)):
  omabox looked for `nft` in `/usr/bin` only, where those distributions do not put it, so `up`
  refused every connected box once the setting was on, and `doctor` kept asking for nftables after
  it was installed. omabox now runs `/usr/bin/nft` or else `/usr/sbin/nft` (never one found on your
  `PATH`), and refuses one another user could change.
- **Boxes on Debian and openSUSE** ([#247](https://github.com/diogochaves/omabox/issues/247)): no box
  started there (`bwrap: execvp /opt/omabox/share/session.sh: No such file or directory`): a box's
  `/lib64` led where Arch keeps its loader, not where they do. A box's `/bin`, `/sbin`, `/lib` and
  `/lib64` are now your system's own links into `/usr`. A plain box also hides Hyprland's
  "hyprland-guiutils is not installed" notice, which kept its screen from settling for 10 s.
- **`install.sh` and `omabox setup --aquamarine` on Hyprland 0.57** ([#48](https://github.com/diogochaves/omabox/issues/48)):
  omabox's aquamarine build was for Hyprland 0.56 only (aquamarine 0.15.1), so on Arch and openSUSE,
  whose Hyprland 0.57 links aquamarine 0.16, `setup --aquamarine` failed and `install.sh` stopped
  there. It now builds the version your Hyprland links: 0.15.1 with the fix for 0.56, 0.16.0 for
  0.57, each with omabox's fixes for interactive boxes (on 0.57 Hyprland puts the pointer on the
  right monitor itself). For a Hyprland it has no build for, it says so and boxes use your system's;
  `install.sh` goes on when the build fails, saying what interactive boxes go without.
- **`keys` on a Hyprland config that leaves `kb_variant`, `kb_model` or `kb_options` unset**: xkb was
  handed Hyprland's `[[EMPTY]]` as their value and built no keymap, so every `keys` failed.
- **No "XDG_CURRENT_DESKTOP set from outside" warning in a box whose config does not set it**: the
  box's Hyprland no longer inherits labwc's `labwc:wlroots`.
- **The system's aquamarine is found on Debian, Fedora and openSUSE** ([#247](https://github.com/diogochaves/omabox/issues/247)):
  omabox looked for it in `/usr/lib` only; now in `/usr/lib64` and the multiarch dir too. And
  `omabox setup --aquamarine` installs its build where omabox looks for it there too (`lib/`, not
  CMake's `lib64`).
- **`omabox setup` without Omarchy links no bar widget** ([#247](https://github.com/diogochaves/omabox/issues/247)):
  it says it skipped it, instead of making `~/.config/omarchy/plugins`.
- **Hyprland 0.57: layers that hold the keyboard, and special workspaces** ([#434](https://github.com/diogochaves/omabox/issues/434)):
  0.57 renamed a layer's `interactivity`, so `keys --window` typed into a launcher that held the
  keyboard and `tree --layer` could not tell two same-size layers apart; and a special workspace has
  no id any more, so a window on a hidden one was listed on screen. Both read on 0.56 and 0.57.
- **A `--hyprland DIR` box knows its Hyprland's version** ([#424](https://github.com/diogochaves/omabox/issues/424)):
  the version written to the box HOME was asked without the folder's libraries, so a folder's
  Hyprland wrote 0.0.0, and the next Hyprland started in the box opened its update news.
- **`--version` and `config --json` describe OMABOX_HYPRLAND's Hyprland** ([#424](https://github.com/diogochaves/omabox/issues/424)):
  with it set they named the aquamarine of the installed Hyprland, not the folder's that boxes load.
  They now say the folder's (kind `folder`), and name the Hyprland (`hyprland` in both `--json`s).
- **Hyprland 0.57: a shot of a window that keeps resizing** ([#436](https://github.com/diogochaves/omabox/issues/436)):
  0.57 fails a window's copy all through its size animation, so `shot --window` of a window resized
  over and over failed nearly every time. It is now tried for up to 4 s while the window changes
  size, with the window's own animations off after half a second of it, and back after the shot.
- **Hyprland 0.57: a turned monitor in `shot --burst` and `record`** ([#435](https://github.com/diogochaves/omabox/issues/435)):
  0.57 hands a turned monitor's frames over upright already, and the burst and wf-recorder turned
  them again: the screen squeezed into a band, a portrait monitor recorded sideways. A frame that
  already has the turned size is now taken as it is, on 0.56 and 0.57 alike.
- **The keys come back when a focused interactive box goes** ([#437](https://github.com/diogochaves/omabox/issues/437)):
  when the box's window was focused and nothing else on its workspace took focus, `down` left your
  Hyprland in omabox's submap (every key but the toggle swallowed) while another interactive box was
  still up: on Hyprland 0.57 with keys-to-box on and the pointer over the window, and on 0.56 too
  after the toggle key. A closing window no longer counts as the focused box.
- **`windows` no longer names Omarchy 4.5's notifications layer while it shows no toast** ([#431](https://github.com/diogochaves/omabox/issues/431)):
  every listing ended with that layer "spans the screen, possibly over" the windows, with nothing on
  screen; it stays mapped while idle and takes no input then. It is left out while the box's shell
  counts no toast (`click --window` too, and a `click --wait` that times out no longer says the click
  was "possibly on layer omarchy-notifications"); with one up it is said, worded for what it is: "is
  full height at the right edge", in the click's warnings too. `windows --json` gives each such layer
  a `span`.
- **`hyprctl dispatch` in the old syntax says it dispatched nothing, and the Lua for it** ([#427](https://github.com/diogochaves/omabox/issues/427)):
  a box's Hyprland runs a Lua config, where `dispatch fullscreen 0` is run as Lua and does nothing
  but print Hyprland's note; in a `--batch` it even exited 0. `omabox hyprctl` now fails it (exit 1
  for a batch, hyprctl's own status otherwise) and prints the `omabox lua 'hl.dispatch(…)'` line for
  it: fullscreen, togglefloating, setfloating, settiled, workspace, focuswindow, killactive,
  closewindow, movetoworkspace(silent) and exec are translated; the rest are pointed at `hl.dsp`.
  A Lua dispatch Hyprland refuses (no such window), which also exited 0, is now exit 1 with its
  answer as it came: `omabox hyprctl dispatch`'s `warning: …` (with `-q` too, and in a `--batch`)
  and `omabox lua 'hl.dispatch(…)'`'s `{"ok":false,…}`, or a dispatch given no dispatcher, which
  `lua` printed nothing for. And an `omabox lua` source whose request came to a multiple of 1023
  bytes no longer stalls the box's Hyprland for 5 s and fails ("Hyprland IPC didn't respond in
  time"), as Hyprland read it 1023 bytes at a time.

### Deprecated
- **Omarchy 4.0 goes by date, not in 1.3** ([#312](https://github.com/diogochaves/omabox/issues/312)):
  omabox drops it in its first release after 2026-12-04, a month after Omarchy 4.5.0 reached the
  stable channel. `up` and `setup` now say `omabox: deprecated: Omarchy 4.0.x: omabox's first
  release after 2026-12-04 needs Omarchy 4.5 or later (omarchy update brings it)`.

## 1.2.2 — 2026-11-05

One fix on top of 1.2.1: at a fractional scale, `find --image` names a `shot -g` crop's region where
it was cut, and `pixel` reads each point's own pixel. Update.

**Omarchy:** as 1.2.1, Omarchy 4.5 and, deprecated, 4.0, on Hyprland 0.56.2.

### Fixed
- **At a fractional scale a crop is found where it was cut** ([#425](https://github.com/diogochaves/omabox/issues/425)):
  `find --image` (and `click` and `wait image`) named a `shot -g` crop's region a pixel off, in the
  screen or a `-g` region around it (`66,59 62x16` for `66,59 63x16` at 1.25), and `pixel` could read
  a neighbouring pixel. Every path now maps layout and pixels the same way.

## 1.2.1 — 2026-11-05

Fixes on top of 1.2.0: a crash of an app built on Quickshell is said as itself, a box started before
a rebuild or an upgrade says its helpers are old, a desktop on a `.conf` Hyprland config gets a clear
refusal, and a `shot -g` crop at a fractional scale is the screen's own pixels. Also the decisions
left open in 1.1.0's work: a scaled image's near tie refused, `gpu auto` past a software-only render
node, and what `up --stock` keeps said. Update.

**Omarchy:** as 1.2.0, Omarchy 4.5 and, deprecated, 4.0. Tested on Hyprland 0.56.2, which Omarchy's
package mirror serves; Hyprland 0.57 comes with 1.3.0 ([#424](https://github.com/diogochaves/omabox/issues/424)).
A visual check approved at a fractional scale from a `shot -g` crop may now differ slightly: its
crops are the screen's pixels, where grim blended them (approve it again).

### Changed
- **A scaled image's near tie is refused** ([#267](https://github.com/diogochaves/omabox/issues/267)):
  when a template shot at another scale has one match and another place scores within 0.05 of it
  (a look-alike: "MARK ore" for "MARK one"), `click --image` refuses it (exit 2, both places named,
  `--index` too), `find --image` lists the match and says the tie on stderr and in `--json`'s
  `near_tie`, and `wait image` is not satisfied by it. Measured across scales 1, 1.25, 1.5 and 2,
  a scaled template's score does not tell the image from a look-alike, so the 0.8 it needs stays.
- **`gpu auto` takes a render node that renders** ([#396](https://github.com/diogochaves/omabox/issues/396)): a VM's virtio-gpu without virgl
  comes after any other, and when it is the only one `up` refuses it before starting a box that
  would die there (`OMABOX_RENDER_NODE` or the `gpu` setting naming it still forces it).
- **`up --stock --from SAVE` says the save's HOME stays** ([#265](https://github.com/diogochaves/omabox/issues/265)), under its stock line; the
  `--stock` help says your git name and email stay.
- **A pre-1.0 `down` marker is no longer ordered by its file's time** ([#404](https://github.com/diogochaves/omabox/issues/404)): one of its start
  alone, in a tie, counts as a down that came, so the `up` is cancelled.

### Fixed
- **A crash of another Quickshell in the box is said, and its dialog named** ([#420](https://github.com/diogochaves/omabox/issues/420)): when an app
  built on Quickshell crashes, the next command says `a Quickshell in the box crashed since the last
  command (not its shell: CONFIG; report: PATH)`, once, never as the shell's. A click or `shot
  --window` that its crash dialog covers calls it Quickshell's crash dialog, whose, with its report
  and how to close it (the dialog takes the app's id as its class and `quickshell` as its title). The
  shell's own crash warning names its report too.
- **A box kept its helpers from before a rebuild or an upgrade, unsaid** ([#421](https://github.com/diogochaves/omabox/issues/421)): `up` binds each
  helper as one file, which keeps the old one when the host's is replaced. `up` now records which
  file it bound, and a command that runs a replaced one in the box (`keys`, `click`, `wait still`,
  `tree`, `events`…) warns once: `box 'B' started with older omabox helpers (keyboard, still),
  replaced on the host since: omabox down B, then up again`. Boxes up before this release say
  nothing.
- **A desktop whose Hyprland reads a `.conf` config gets a clear refusal** ([#422](https://github.com/diogochaves/omabox/issues/422)):
  interactive mode, `peek` and keys-to-box act on your Hyprland with Lua, which a `.conf`
  (hyprlang) config does not run, and they failed with Hyprland's raw answer. They now say that
  they need a Lua config (`hyprland.lua`) and that headless boxes work as they are;
  `up --interactive` says it before it makes anything (it left a dead box), and `doctor` warns of
  it (`host-config`, read from Hyprland's status, nothing sent).
- **A `shot -g` crop at a fractional scale is the screen's own pixels** ([#423](https://github.com/diogochaves/omabox/issues/423)):
  at 1.25 or 1.5 a region that did not start on a whole pixel (30 at 1.25 is 37.5 px) was
  resampled by grim, so `find --image`, `click --image` and `wait image` missed a crop taken in the
  same box (GTK text 0.82-0.93 against the screen it was cut from, under the 0.95 it needs). Such a
  region is now taken from a whole pixel and cut there, by `shot -g` (`--zoom`, `--burst`, `--grid
  --cell` too), `find -g`, `pixel` and `wait change --since` a crop; the region it records, its
  image size and `click --in` are as before, and a small crop's scale comment is its screen's.

## 1.2.0 — 2026-11-05

Omarchy 4.5.0 final, and Omarchy 4.0 deprecated: `up` and `setup` say so on a `deprecated:` line,
and omabox 1.3 drops 4.0, not before 2026-12-02. Also omabox's test suite as a package installs it
(`/usr/lib/omabox/test/run.sh`) runs on any machine, and a package build's `cargo test` passes in a
container. Update.

**Omarchy:** 1.2.0 supports Omarchy 4.5 and, deprecated, 4.0. 1.1.0 planned to drop 4.0 here
([#312](https://github.com/diogochaves/omabox/issues/312)); it moved to 1.3, four weeks after 4.5
reached Omarchy's stable channel (2026-11-04), so that users on stable have time to update
(`omarchy update`).

### Changed
- **A clean box no longer binds its `shell.json` over Omarchy's defaults on Omarchy 4.5**
  ([#410](https://github.com/diogochaves/omabox/issues/410)). The bind kept the frozen clock from
  a race in Omarchy 4.0's shell, which 4.5 fixed; on 4.0 it stays.

### Fixed
- **`cargo test` failed in a container without user namespaces** (a package build's `check()`):
  `a_bound_home_is_used` now skips its namespace half when `unshare` is refused, as when it is
  missing.
- **The installed test suite failed on any machine but omabox's own** ([#413](https://github.com/diogochaves/omabox/issues/413),
  [#414](https://github.com/diogochaves/omabox/issues/414), [#415](https://github.com/diogochaves/omabox/issues/415),
  [#416](https://github.com/diogochaves/omabox/issues/416), [#417](https://github.com/diogochaves/omabox/issues/417)):
  a fresh session's guard mark taken for a leak, `up`'s goldens holding that machine's facts, a
  fixture bind under /usr that `up` refuses, a wait check that compared two waits' answers, and a
  crash check that assumed which thread a signal lands on.

### Deprecated
- **Omarchy 4.0** ([#411](https://github.com/diogochaves/omabox/issues/411)): `up` (once the box is
  up) and `setup` say `omabox: deprecated: Omarchy 4.0.x: omabox 1.3 needs Omarchy 4.5 or later
  (omarchy update brings it)` on stderr when the box's Omarchy (yours, or `--omarchy`'s tree) is older
  than 4.5. Not refused under `OMABOX_STRICT=1`: nothing in the call can change it. omabox 1.3 drops
  4.0 ([#312](https://github.com/diogochaves/omabox/issues/312)), not before 2026-12-02: four weeks
  after Omarchy 4.5.0 reached the stable channel, not in 1.2.0 as 1.1.0 planned.

## 1.1.0 — 2026-10-31

New ways to drive and check a box: `run -d` jobs listed, stopped and waited for (`jobs`, `stop`,
`wait job`, `wait log`); waits and checks on the accessibility tree (`wait tree`, `--expect tree`,
`--wait --tree`) and on a picture where there is none (`find`, `click` and `wait --image`); `click
--find`; `window --size`; `tray`; `dnd` and `dock`; `doctor`; `plugin add`; `up --stock` and `up
--polkit`; `shot --grid`; checkpoints with proofs and `check run --only`; `record --crf` and
frame-by-frame sheets; `omabox pid`; and the skill pre-approves the commands that stay in a box.
Also security hardening (S1, S8 and S10 held more tightly, signals through pidfds, a box's text made
safe for your terminal, output paths a box cannot redirect, ImageMagick reading only PNGs) and many
fixes, among them an `up` with another `XDG_RUNTIME_DIR` that deleted the HOMEs of boxes still
running. Update.

**Omarchy:** 1.1.0 supports Omarchy 4.0 and the 4.5 release candidates. Dropping 4.0 waits for
4.5's release ([#312](https://github.com/diogochaves/omabox/issues/312), planned for 1.2.0).

### Added

- **`omabox jobs`, `omabox stop PID`, `wait job` and `wait log`**: a `run -d` job is listed, stopped
  and waited for by its pid, with no `pgrep` or `kill` on the host (where the same program may run on
  your desktop). `run -d` says the job's pid; `jobs [--json]` lists the running ones (pid, age,
  processes, log, command); `stop PID... | --all` stops one as `--replace` does, its windows gone,
  by its pid or a window's; `wait job [PID] [--gone]` until it ends, with its exit status; `wait log
  [PID] RE [-i]` until a line of its log matches. `--replace` with other arguments now says the new
  job starts beside the one still running, and the `omabox stop PID` that stops it
  ([#299](https://github.com/diogochaves/omabox/issues/299)).
- **`wait log LOG RE [-i]`** waits for a new line in a box log, by `log`'s names (`shell`,
  `hyprland`, `apps`, `journal`, ...), as `wait log [JOB] RE` does for a `run -d` job's: a plugin's
  line, Hyprland's own (from its rolling log, since its file is written late); RE also as `--grep
  RE`. A line already there does not count, and a 124 says when one was;
  `--since OFFSET` reads from a byte (`--since 0`: the whole log), and `--json`'s `offset` is where
  the line found ends, for the next wait. A log begun anew meanwhile (restart-shell's) is read from
  its start. **`wait for DURATION`** is a fixed wait that says it is one, for agents whose harness
  blocks `sleep`: no more `wait until -- false` as a sleep
  ([#330](https://github.com/diogochaves/omabox/issues/330)).
- **`wait tree TEXT [--window SEL | --layer SEL] [--gone] [--shot FILE]`** waits for the
  accessibility tree to hold TEXT, matched as `tree --find` matches it: satisfied at the first read
  holding it (a toast or a sheet that lasts a second is caught), `--gone` when two reads in a row do
  not, `--shot FILE` a shot the moment it holds. A 124 says what the tree had instead. And
  **`--expect tree TEXT`** on `keys`, `click`, `scroll` and `drag --wait`: once the screen settled,
  the tree must hold TEXT, else 124, so a chain of steps stops when one's effect is not the one
  wanted. `tree --find` (and both of these) takes TEXT's `[STATE ...]` as a set: `"Dark mode"
  [checked]` finds a box that is `[focused checked]`
  ([#319](https://github.com/diogochaves/omabox/issues/319)).
- **`--wait --tree`** on `keys`, `click`, `scroll` and `drag` says what changed in the app's own
  accessibility tree: the window's tree is read before the input and again once the screen settled,
  and the line ends with "no change in the app's tree" or "the app's tree: N changes", one line each
  under it (20 at most): `entry "Name": '' → 'hello'`, `check box "Beta": +checked -unchecked`,
  `label "Idle" → "Saving"`, `+ dialog "Confirm" (and 3 inside)`. Nodes are known by their ancestry,
  role and name, not their place, so a row put first is one row added. A password field's text is
  never shown. `--json` adds `tree`. Opt-in: it costs a read before the input
  ([#288](https://github.com/diogochaves/omabox/issues/288)).
- **`find --image FILE`, `click --image FILE` and `wait image FILE [--gone]`** find what has no
  accessibility tree (the bar, the shell's panels, plugins, terminals) by its picture: a crop of a
  shot (`shot -g "X,Y WxH" -o FILE`). Each match is a line `X,Y WxH SCORE` in the layout's
  coordinates, a text line where a shot cost ~1.5k tokens; several are all listed in reading order,
  and `click --image` refuses them (exit 2, `--index N` picks one); `--offset DX,DY` clicks beside
  the match. `--similar` (0.95) is a colour correlation that also falls with another contrast or
  tone, so a greyed or switched-off copy does not pass; transparent pixels are not compared, and the
  pointer's place is left out. Each shot records its scale in its PNG comment, and a crop shot at
  another scale is resized to the box's and said. `-g` or `--window SEL` narrow the search
  ([#267](https://github.com/diogochaves/omabox/issues/267)).
- **`check point --expect-image FILE`** proves a checkpoint by a picture where there is no tree: it
  fails the checkpoint when `find --image FILE` finds no match on the screen (or in `--window`'s own
  pixels), as `--expect-tree` does for a tree
  ([#267](https://github.com/diogochaves/omabox/issues/267), [#266](https://github.com/diogochaves/omabox/issues/266)).
- **`click --find TEXT`** clicks what the accessibility tree names TEXT, with the real pointer at
  the middle of what of it is in view, read fresh on every call: no `tree --find`, then working out
  the middle by hand. An exact name wins over a part of one, and a control over a label of its name;
  several in view is exit 2 with their lines, numbered for `--index N`. A hidden node, one with no
  bounds, one scrolled out of its container and a disabled one are refused, saying which, and
  nothing is clicked. `--window SEL` (none: the active window) or `--layer SEL` for the shell's
  layers. Thanks to [@btsouth](https://github.com/btsouth)
  ([#408](https://github.com/diogochaves/omabox/pull/408),
  [#318](https://github.com/diogochaves/omabox/issues/318)).
- **`tree` names an unnamed control after its label** (LABELLED_BY), so `--find Email` finds the
  entry its label names, and reads a node once when it sits under two parents (Qt WebEngine)
  ([#318](https://github.com/diogochaves/omabox/issues/318)).
- **`click --in SHOT` refuses when the screen changed at its point since that shot**: a click,
  scroll, drag or pointer move `--in` a screen shot is refused (exit 1, nothing sent) when what is at
  the point is not what was there at the shot (a menu or dialog over it, another window, the window
  moved or resized under it), saying what it was on then and now and what changed since; take a new
  shot. A change elsewhere on the screen (a toast, a clock, a window away from the point) is not
  refused. A window's shot follows its window as before
  ([#333](https://github.com/diogochaves/omabox/issues/333)).
- **`wait change --since SHOT` and `wait still --like SHOT`**: the screen against an earlier shot.
  `--since` is satisfied at once when the screen (`-g`: part of it; a window's shot: that window)
  already differs from SHOT, so a redraw done before the wait started (after an edit to a file the
  shell applies, an IPC call) is no longer missed, else at the first change; `--like` waits until it
  looks like SHOT again. The pointer, a caret blinking alone and `--ignore`'s regions are no
  difference ([#344](https://github.com/diogochaves/omabox/issues/344)).
- **`omabox window --size WxH`** floats one window of the box at that size, centred, where `mode`
  resizes the whole screen: an app checked at a narrow width, again at another. `--window SEL` takes
  the same selectors as `click --window` (none: the active window); it prints the window as it is
  then, and a size the app did not take (its smallest or largest) is exit 1, saying the size it
  took. `--float` floats a window as it is, `--tile` tiles it again, `--json` gives the window as
  `windows --json` does ([#362](https://github.com/diogochaves/omabox/issues/362)).
- **`wait layer` says which monitor a layer is on**: `… at 0,0 1920x1080 on HEADLESS-2`, each one
  when there are several (a bar on every monitor), and `--json`'s `detail` has it. `wait layer NS
  --monitor NAME` waits for one on that monitor (`--gone`: none left there); a monitor the box does
  not have is said, with the ones it has. `windows` names the monitor of each layer under its table,
  and `windows --json`'s `layers` have `monitor`
  ([#316](https://github.com/diogochaves/omabox/issues/316)).
- **`omabox tray`** lists the box's tray items and their menus, read over the box's own session
  bus: each item's id, title and status, and its rows as `tree` words them (`check menu item
  "Sync" [checked]`, a submenu's rows under it, [disabled]); `--json` for scripts. `tray click ID
  LABEL` clicks a row by its label, as the bar's menu does, and prints it as the app has it after
  (several alike: `--index N`; a hidden, disabled or submenu row is refused). `tray menu ID` opens
  one item's menu as a host does, `tray activate ID` is a left click on its icon (`--secondary` a
  middle one). No pixels: Omarchy's bar publishes no place for its icons, so where a real click on
  one lands is still found from a shot. `tray menu`, `activate` and `click` are actions for `shot
  --burst --after` and `record -- ACTION`. What an item says of itself is printed plain (an escape
  sequence in its name or a label never reaches your terminal); one call reads at most 64 items, in
  15 s at most, and says what it left out
  ([#343](https://github.com/diogochaves/omabox/issues/343)).
- **`omabox dnd [on|off] [--clear]` and `up --dnd`**: the box's Do Not Disturb, in its own Omarchy
  shell, so no toast lands over a window between steps; `--clear` dismisses the toasts up. **`omabox
  dock [on|off]` and `up --no-dock`**: whether Omarchy 4.5's dock takes input in the box, per
  monitor, and its service off or on. `windows` and `click --window` no longer name the dock where
  it is hidden (a workspace that is not floating), since it takes no input there
  ([#309](https://github.com/diogochaves/omabox/issues/309)).
- **Input under a layer spanning the screen is narrowed to where it draws**: Omarchy's
  notifications column and dock take input on their items only, and `click`, `scroll`, `drag` and
  `pointer --window` said "may go to it" at every point under them. Now the box compares the screen
  with the window's own pixels there: on a toast (or a dock icon) the layer is named as over the
  point, and `--no-raise` refuses; far from one, nothing is said. A click at the screen's X Y names
  it on a toast too. Where the pixels cannot tell (a scaled output), the "may" stays
  ([#283](https://github.com/diogochaves/omabox/issues/283)).
- **A click, scroll or drag at the screen's X Y says a layer over the window there**, as `--window`
  does, when the layer certainly covers the point: a panel or menu over it is named on stderr before
  the input is sent (never refused). A layer spanning the screen (Omarchy 4.5's notifications
  column, its dock) is not said there, since it takes input on its items only
  ([#361](https://github.com/diogochaves/omabox/issues/361)).
- **`omabox doctor [--json] [--smoke]`** says whether this machine can run boxes, changing nothing:
  Omarchy and your theme, Hyprland (0.56+, Lua), the aquamarine boxes use, labwc, quickshell, bwrap
  (0.11+), pasta, grim, the programs a box runs, omabox's tools, user namespaces, the render nodes
  and the one a box uses, socket path length, and which omabox your shell's and your desktop
  session's PATH find. Each failure or warning has a fix line for your distribution's family (Arch,
  Debian and Ubuntu, Fedora, openSUSE); exit 1 when something fails. `--smoke` also starts a box,
  takes a shot and takes it down ([#320](https://github.com/diogochaves/omabox/issues/320)).
- **`omabox plugin add PATH|ID` puts a shell plugin into a box that is already up**, as `up --plugin`
  would have: read-only, linked where the box has it at its own path or mounted, the shell made to
  know it and enabled, its state said (`ls --json`: plugin_status). `plugin remove ID` takes one out.
  A link made by hand in the box HOME, then `omarchy plugin enable`, said "is not known": the enable
  ran before the shell's rescan was done ([#345](https://github.com/diogochaves/omabox/issues/345)).
- **`up --stock`: Omarchy as a new user sees it**, for a showcase or a shot for someone else:
  Omarchy's bar on tokyo-night (or `--theme NAME`) with the theme's own wallpaper, English in UTC,
  and nothing of your desktop's look (terminal configs and choice, branding, your themes and
  wallpapers, the plugins' settings, Hyprland toggles, fonts); the clock live, animations on, the
  network and pointer as in any box. `--plugin`, `--theme-dir` and the rest work on top; `ls --json`
  says `stock` ([#265](https://github.com/diogochaves/omabox/issues/265)).
- **`up --polkit`: a polkit agent can be tested in a box.** The shell's polkit plugin (or a copy of it
  under test, or a GTK or Qt agent) registers and shows its dialog as on a desktop: the box gets a
  system bus of its own, never your system bus or polkitd, on which only polkit's name can be owned,
  taken by a stand-in authority.
  `omabox polkit ask [--action ID] [--message TEXT] [--accept PASSWORD] [--timeout 60s] [--delay
  DURATION]` makes a request and says how the agent ended it (authenticated, cancelled, timeout, the
  agent gone), with the passwords tried and how many were wrong; `--accept` names the one test
  password the box's helper takes. `omabox polkit agents` lists who registered; `log polkit` is the
  authority's log. It decides nothing for any service (pkexec and pkcheck get no answer from it).
  That bus is the box's (a process in the box can answer in the stand-in's place), so what `polkit`
  prints of its answers is bounded and plain: an escape sequence in it never reaches your terminal
  ([#258](https://github.com/diogochaves/omabox/issues/258)).
- **`shot --grid N`** draws N lettered columns and N numbered rows over a shot, the labels in a
  margin so nothing is hidden, and names each column's and row's span on stderr: aim at a small
  target on a surface with no accessibility tree. `--grid N --cell C3` is that cell cropped,
  enlarged and gridded again (`--cell C3:D3` for a target a line cuts), and `click --in GRID.png
  --cell C3` clicks a cell's middle; `click --in GRID.png X Y` takes the margin off
  ([#268](https://github.com/diogochaves/omabox/issues/268)).
- **`check run --only ID,GLOB`** checks only the named checkpoints, while you work on one screen: the
  baseline's others are skipped (counted, not missing), `check point` takes no other, and a scenario
  skips whole sections with **`omabox check wants ID...`** (the list is also in
  `OMABOX_CHECK_ONLY`). A name that matches none of the baseline's is refused before a box starts.
  `--approve --only` replaces those checkpoints and keeps every other one as it was
  ([#376](https://github.com/diogochaves/omabox/issues/376)).
- **Proofs on a checkpoint**: `check point --expect TEXT` says in words what that screen must show,
  kept with it and said under its line in `check run` and `--approve`, on its cards in `report.png`
  and `baseline.png`, and in `--json`, for whoever judges a change or a baseline. `--expect-tree TEXT`
  (a `tree --find` of its `--window`) and `--expect-cmd -- CMD...` (run in the box) are checked: a
  failed one is its own result, `proof ID: proof failed: ...`, even where the pixels are the
  baseline's, and `--approve` keeps no run where it failed, nor anything when it failed in every
  run ([#266](https://github.com/diogochaves/omabox/issues/266)).
- **`--report-scale N`** (`check run`, `check diff --report`) also draws the report for people,
  `report@Nx.png` (`baseline@Nx.png` at `--approve`): the same layout N times its size, crops at the
  shots' own pixels on a box of scale N. `report.png` stays sized for an agent at any box scale
  ([#402](https://github.com/diogochaves/omabox/issues/402)).
- **`record --crf N`** sets the video's H.264 quality (18 by default) for footage that will be zoomed
  or encoded again: `record start --crf 8`, or with `-- ACTION` and `--for`. It holds with
  `--cut-idle` and the overlays; 0 is lossless (a profile browsers do not play, said at stop)
  ([#278](https://github.com/diogochaves/omabox/issues/278)).
- **A contact sheet of a stretch of a video, frame by frame**: `record sheet` (and `stop --sheet`)
  take `--from T --to T`, `--every-frame`, `-g "X,Y WxH"` (that region of each frame, small ones
  enlarged pixel for pixel) and `--changed` (the frames where the region changes), each tile labelled
  with its time to the ms and its frame number
  ([#260](https://github.com/diogochaves/omabox/issues/260)).
- **`record sheet VIDEO` needs no box**: with none named and none up, ffmpeg reads the video on the
  host in a sandbox of its own (no network, no display, only the video) and makes the same sheet
  ([#279](https://github.com/diogochaves/omabox/issues/279)).
- **`omabox pid [hyprland|shell]`** prints the host PID of a box's Hyprland (the default) or its
  shell, for `/proc/PID/maps`, perf or strace; `--in-box` the PID as the box numbers it, `--json`
  both. Nothing on stdout and exit 1 when it is not running
  ([#331](https://github.com/diogochaves/omabox/issues/331)).
- **Who started a box, and who took it down**
  ([#295](https://github.com/diogochaves/omabox/issues/295)). A session's subagents share its
  default box name. `ls` now says under each box where it was started and by which agent session
  (and who used it last, when another); `down` of a box another caller started or used in the last
  10 minutes warns that it may be another agent's (it still takes it down); and the name's next
  command says when another caller's `down` took it and from where, not just `no box is up` (a
  caller's own `down` leaves nothing to say: its next `run` starts a throwaway as before).
- **`run` says when its command names a host path the box sees elsewhere or not at all**, before it
  runs: the box HOME's host path (`omabox path --home`, the log `run -d` printed) with its path in
  the box (`/home/sbx/…`), a file in a `--plugin` folder with where the box has it, a scratch file in
  the host's `/tmp` or a build dir in `LD_LIBRARY_PATH` with the mount that brings it in (not the
  dirs of `PATH` or `XDG_*_DIRS`, where a missing one is normal). `run -d`
  names its log as the box has it too (`/home/sbx/run-NS.log`), and `up` says where a `--plugin`
  folder that is not at its own path is in the box
  ([#301](https://github.com/diogochaves/omabox/issues/301)).
- **An app that died of a Wayland protocol error says so.** Where omabox says a `run -d` job ended
  (its first moments, `run -d --wait`, the next command's warning), a log holding libwayland's line
  for it adds "its Wayland connection was closed for a protocol error: xdg_surface#12: error 3: …".
  GTK and Qt apps, which write their own line instead, get theirs, said as a protocol error only
  when it says so, else as a lost or failed connection. A `wait window` or `wait layer` that gives
  up now says a job that ended meanwhile itself, instead of leaving it to the next command
  ([#335](https://github.com/diogochaves/omabox/issues/335)).
- **The skill pre-approves the omabox commands that stay in a box** (Claude Code's `allowed-tools`):
  `shot`, `windows`, `tree`, `keys`, `click`, `wait`, `log` and the rest that act only inside a box
  and read none of your files run without a permission prompt while the skill is in use. `up`,
  `run`, `down`, `host`, `peek`, `config` and the others that can reach your desktop, your files or
  other boxes still ask. The skill's reference says which, and what Codex and OpenCode take instead
  ([#338](https://github.com/diogochaves/omabox/issues/338)).

### Changed

- **`up --clean` is `--stock` plus its freezes**, so the two cannot drift apart: a clean box now
  leaves out your terminal configs, branding, themes, wallpapers, plugins' settings and Hyprland
  toggles too, and `--keep wallpaper` gives the theme's own wallpaper, not yours for it
  ([#265](https://github.com/diogochaves/omabox/issues/265)).
- **Only one part of omabox talks to your Hyprland, in words it builds itself** (S8): the rest reads
  it through a fixed set of `-j` queries, and acts on it only by a window opened `silent` on the
  configured workspace without focus, a box's own window floated, sized or moved by its address, or
  the passthrough's hooks; a focus is made only for `peek --focus` and `omabox host`, which you ask
  for. Nothing omabox sends changed: what it can send is now held by construction, and the suite
  checks it ([#366](https://github.com/diogochaves/omabox/issues/366)).

### Fixed

- **An `up` with another `XDG_RUNTIME_DIR` deleted the HOMEs of boxes still running** (a test's
  stand-in runtime dir, another login, with the same cache). A box HOME now records the box it was
  made for, and goes only once that box is gone where it was made and nothing uses the HOME; an
  older omabox's HOME only when nothing uses it. An `up` of a name whose HOME is another box's is
  refused instead of taking it.
- **`up`'s check of the started box's own mounts (S1) looked only at where each mount is**: a
  `/dev/dri` folder bound whole, a seat path bound somewhere else, and a mount inside the runtime
  dir's path got by it. It now also names each mount's source on the host (a seat path at any
  destination, or a folder that holds one, ends the box), lists the box's `/dev/dri` (every card
  there must be the empty placeholder file), refuses a mounted card or input device by its number,
  and refuses any mount under the runtime dir's path. `up` never made such mounts (its binds refuse
  them as they are added): this is the second line behind that one. With `XDG_RUNTIME_DIR` outside
  `/run`, `--ro-bind DIR:DEST` with DEST inside it is now refused
  ([#363](https://github.com/diogochaves/omabox/issues/363)).
- **`down` signals the box's processes through pidfds**: the continue it sends the commands that
  entered the box, and the kill of its PID 1, pasta and peek windows, went by pid number after the
  check that they were the box's, so a pid reused in between (a stopped job of yours) could be
  continued or killed; so did `save`'s pause of the box, `run --replace`'s stop of the earlier job,
  `shot`'s end of a stuck capture and `log -f`/`events -f`'s of their followers. Now each goes to
  the process that was checked, or to none
  ([#377](https://github.com/diogochaves/omabox/issues/377)).
- **`protect-ports` missed an address the host gained after a box started**: a server on all
  addresses on a protected port was reachable from a connected box through a VPN or docker network
  that came up later. The box's reaper now keeps the rule on the host's addresses as they change,
  within a few tens of milliseconds (a failed update is tried again after 250 ms, then up to every
  2 s while it fails; a hung nft is killed), and drops the ones the host loses ([#399](https://github.com/diogochaves/omabox/issues/399)).
- **`config protect-ports` said nothing about boxes up already**: they keep reaching the ports they
  could reach at their start. Changing it now names the connected boxes that need a restart, and
  warns when `nft`, which the rule needs, is missing
  ([#374](https://github.com/diogochaves/omabox/issues/374)).
- **`calibrate CARD --answer` ran what CARD's name told ImageMagick to**: a card named
  `msl:FILE` ran an ImageMagick script, which can write files. The card is now read as the PNG file
  it is (a link to one is no card), and every file omabox gives ImageMagick is read as a PNG
  ([#338](https://github.com/diogochaves/omabox/issues/338)).
- **`shot -o FILE` wrote over any file there, through a link too**, as did `drag --shot`,
  `calibrate CARD` and a burst's frames in `-o DIR`. They now write over only an earlier image or
  an empty file, and refuse a link, a folder or any other file, saying why, before anything is
  written; a new path is made as before
  ([#338](https://github.com/diogochaves/omabox/issues/338)).
- **`shot -o` into a box's HOME could be sent elsewhere**: a box that swapped a folder on the way
  for a link between omabox's checks and the write had the shot written where the link pointed.
  The shot is now made and renamed in the folder omabox checked, held open
  ([#338](https://github.com/diogochaves/omabox/issues/338)).
- **`shot --burst --after -- run --env-file FILE` read a host file** into the box command's
  environment through a shot. The action now refuses `--env-file` (`--env KEY=VAL` still goes),
  so a pre-approved `shot` reads none of your files
  ([#338](https://github.com/diogochaves/omabox/issues/338)).
- **Inside ai-jail, a link in the project to a file outside it had that file opened** before it was
  refused. It is now refused before anything outside is opened, and a plugin's manifest or a `.git`
  file read there is read up to 1 MiB ([#367](https://github.com/diogochaves/omabox/issues/367)).
- **An INT, TERM or HUP while `up` made its box dir could leave a box dir with no box.json**: the
  stop's cleanup ran alongside up's own work instead of after it. It now waits for that step (at
  most 10 s, said as a stop that waits is said)
  ([#367](https://github.com/diogochaves/omabox/issues/367)).
- **A `down` from another pid namespace (a container of its own) could miss the `up` it raced**: an
  up started a moment before it, but slower to get going, was taken for one started after it, and
  its box stayed up. The two are now ordered on one clock all pid namespaces share. A jailed agent's
  `up` now counts from its own call, not from when the broker took it up, so your `down` in between
  cancels it; and `up`/`down` in a pid namespace that shows the host's `/proc` read their own start,
  not the host init's ([#404](https://github.com/diogochaves/omabox/issues/404)).
- **A `down` by another omabox left the box's reaper running** (a package's `down` of a box a
  checkout started, or another worktree's) until its next look. The reaper now records its pid in
  the box's folder, and `down` ends it whichever omabox started it
  ([#383](https://github.com/diogochaves/omabox/issues/383)).
- **A `save` killed with SIGKILL (or by the OOM killer) during its copy left the box paused**, read
  as hung until someone resumed it by hand. A watch the save starts in a session of its own now
  resumes the box when the save dies without letting it go
  ([#369](https://github.com/diogochaves/omabox/issues/369)).
- **A box whose Hyprland crashed was sometimes said to be hung** ("did not answer (hung?)"): on a
  loaded machine while the crashed Hyprland was still exiting, and when the box ended in the moment
  between two of a call's looks (`omabox lua`, any call to its Hyprland). One whose exit is under
  way now reads as going, and the command says the box went down and how, with its signal
  ([#222](https://github.com/diogochaves/omabox/issues/222),
  [#351](https://github.com/diogochaves/omabox/issues/351)).
- **A window shot failed with "grim failed: it ended with status 139"** when the window changed size
  during it (just resized, or shown at a new size): Hyprland fails such a copy, and grim 1.5.0 then
  crashes. The window is now taken again, up to four tries, and one that keeps failing says why
  ([#387](https://github.com/diogochaves/omabox/issues/387)).
- **A click at the top of a fullscreen window was reported as on the bar**: `--wait`'s answer and
  `--json`'s `target` named a top layer (Omarchy's bar) over the point, `certain`, where a window in
  fullscreen covers it and takes the click. Overlays still count
  ([#409](https://github.com/diogochaves/omabox/issues/409)).
- **`tree --layer` could not read an Omarchy 4.5 bar popup**: the popup is a full-screen layer, the
  size of the wallpaper (and of 4.5's bar), so it refused with "which one is the layer's cannot be
  told". The popup is the one of them that takes the keyboard (on demand, not exclusively, which was
  all `tree` looked for), so its tree is read now, and the wallpaper's and the bar's say they publish
  nothing ([#315](https://github.com/diogochaves/omabox/issues/315)).
- **`tree` on a Chromium or Electron window started without `--force-renderer-accessibility`**
  said it was not on the accessibility bus with a reason about egui apps; it now says it is
  Chromium's or Electron's and to start it with the flag
  ([#323](https://github.com/diogochaves/omabox/issues/323)).
- **`tree` placed a Qt dock widget's contents relative to the dock**: Designer's filter field said
  `@4,4`, drawn at 4,88, so a click at its middle missed. They now have where they are drawn, as a
  Qt Quick dialog's contents do ([#318](https://github.com/diogochaves/omabox/issues/318)).
- **`tree` printed no text for an editable combo box** (an input with suggestions in Chromium or Qt
  WebEngine), so a typed value could not be read, found by `--find` or seen in `--json`. It is now
  its `'text'`; a closed select still says its choice as `=value`
  ([#341](https://github.com/diogochaves/omabox/issues/341)).
- **A small blinking or pulsing dot timed every `wait still` and `--wait` out**, and an `--ignore`
  of it stopped matching once a re-layout moved it. A spot 48 px a side at most whose changes keep
  bringing it back to how it looked (a dot blinking or pulsing, a looping spinner) now counts for its
  first few changes and is then left out as a blinker, said on stderr and in `--json` as `blinking`,
  and learnt again wherever it moves. A counter or a progress bar never looks as it did before, so
  it still counts; `--strict` counts blinkers too
  ([#307](https://github.com/diogochaves/omabox/issues/307)).
- **`help` and the skill say that `shot --window` cuts off a menu past the window's edge**: a window
  shot is the window's box, and Hyprland says nowhere where a window's popups (a GTK or Chromium
  context menu, a dropdown) are, so it cannot grow the shot to them. Take the screen around the
  window with `shot -g`, or a whole shot ([#334](https://github.com/diogochaves/omabox/issues/334)).
- **A box has `/var/tmp` and `/var/lib`, and its `/run` is 0755 as on a host**: `mktemp -p
  /var/tmp`, a mount over `/var/lib` in a namespace of the program's own and a check of `/run`'s
  mode failed in a box only. Six of Omarchy's own tests that failed in a box pass now
  ([#322](https://github.com/diogochaves/omabox/issues/322)).
- **`timedatectl` answers its read-only questions in a box** (`list-timezones`, `show -p Timezone`):
  it failed for want of a system bus, so Omarchy's Elsewhen panel had no zone list and no local zone.
  Setting the zone still fails: the clock is not the box's to set
  ([#322](https://github.com/diogochaves/omabox/issues/322)).
- **A Hyprland started inside a box opened Hyprland's update news over its first frames**: the box
  HOME now records the box's Hyprland version, as a desk's does after its first session
  ([#322](https://github.com/diogochaves/omabox/issues/322)).
- **No "plugin X disabled: listed but not enabled" for a plugin that is running.** A service with a
  bar widget, loaded from its own `plugins[]` entry with its widget off the bar, now reads `loaded`
  with no warning. A widget in no layout of the box's shell.json while another mounted plugin runs
  (one that may place it through its own config and IPC) gets a note naming that plugin, not a
  warning (`plugin_status`: `off the bar`); with none, the warning says "not in the bar's layout"
  and gives the `putBarWidget` command that puts it there
  ([#326](https://github.com/diogochaves/omabox/issues/326)).
- **`run`'s note "WORD is relative to DIR" fired on words that only share a folder's name**: from a
  checkout with a `stash` folder, `run -- omarchy-shell stash modules` was told to restart the box
  with `--overlay`. A word now counts only when it reads as a path (a `/` in it, the command itself,
  `cd`'s folder) ([#325](https://github.com/diogochaves/omabox/issues/325)).
- **A `run -d` job stopped with `omabox run -- pkill` was still warned about when it exits with a
  code of its own** on SIGTERM (foot exits 230). A job that ends while a `run` that kills runs (or
  just after) is no longer said, whatever its status; the warning's hint now reads `(log: omabox
  log -b NAME run)` ([#329](https://github.com/diogochaves/omabox/issues/329)).
- **A foreground `run` and a plain `path` skipped the session's box**: run from another directory,
  `run` quietly started a throwaway box and `path` printed the folder of a box that was not there.
  Both now name the session's boxes, as `run -d` does; `omabox help` says how the box is picked
  without -b ([#327](https://github.com/diogochaves/omabox/issues/327)).
- **A bound folder deleted and made again on the host showed empty in the box**, with every command
  succeeding. `run` now says so once, with what to do
  ([#391](https://github.com/diogochaves/omabox/issues/391)).
- **Inside ai-jail, a project folder without `.git` silently gave a box with no project**: `up` (and
  a throwaway `run`) started fine, the box had none of the folder's files, and nothing said why. It
  now says the folder is not a git repo and that `--ro-bind DIR` (or `--overlay`) brings it in
  ([#394](https://github.com/diogochaves/omabox/issues/394)).
- **Ctrl-D at one of `omabox setup`'s questions ended it silently** (exit 1). It is now a no, said
  so, and setup goes on; a Ctrl-D at the widget's question is not remembered as a no
  ([#373](https://github.com/diogochaves/omabox/issues/373)).
- **The agent guard refused `omarchy plugin list` naming `omarchy-shell`**, a command the agent never
  ran. When one of Omarchy's commands calls it, the guard now names that command, and for `omarchy
  plugin list` says where the installed plugins are
  ([#332](https://github.com/diogochaves/omabox/issues/332)).
- **A Hyprland notification looked missing from shots**: `hyprctl notify` (and Hyprland's own
  warnings, such as the monitor-layout one) draws at the top right of the focused monitor, so a shot
  of the screen's left never had it. `omabox hyprctl notify` now says where, with the `shot -g` of
  that corner, and the reference says it
  ([#359](https://github.com/diogochaves/omabox/issues/359)).
- **`omabox log` missed Hyprland's latest lines**: Hyprland writes `hyprland.log` 8 KiB at a time,
  so what a reload or a plugin just logged was often not in the file yet, and `log --grep` found
  nothing as if it never happened. `log hyprland` of a live box now adds the lines past the file's
  end from `hyprctl rollinglog`; when the file is further behind than rollinglog's last 4 KiB reach,
  it says so on stderr ([#328](https://github.com/diogochaves/omabox/issues/328)).
- **`up` on a GPU a box cannot render on said only "died while starting"**: on a VM's virtio-gpu
  without virgl the reason was only in `labwc.log`. It now says a box needs GPU rendering and that
  the node renders in software only (or has no EGL), how to give a VM 3D, and another GPU when the
  machine has one ([#396](https://github.com/diogochaves/omabox/issues/396)).

## 1.0.2 — 2026-10-30

Omarchy 4.5.0-rc2 support for `click`, `windows` and `tree --layer` (its bar now spans the screen),
and a batch of smaller fixes: `wait until` with a command the box cannot run, `tree` names past 80
characters, `check point` regions, back-to-back `run`s. Update if you run the 4.5 release candidates.

### Fixed

- **`check point -g` kept the region as typed**: `-g "010,010 400x300"` went into the checkpoint as
  `010,010`, so the same region typed another way (`10,10,400,300`) read as a different one. It is
  now kept as read, `10,10 400x300`, as `shot` does
  ([#384](https://github.com/diogochaves/omabox/issues/384)).
- **`shot -o x.ppm` wrote a PNG without a word**: shot writes PNG whatever the file is called. It
  now says so on stderr when the name is another image format's (`.ppm`, `.jpg`, ...), and `help
  shot` says how to convert one ([#346](https://github.com/diogochaves/omabox/issues/346)).
- **`check point --ignore` partly outside the shot was cut down without a word**: a region given in
  the wrong coordinates was kept as a sliver. It now says what was kept, and `check run --approve`'s
  "with regions left out" counts the checkpoints with `--ignore` regions too
  ([#342](https://github.com/diogochaves/omabox/issues/342)).
- **`tree --json` and `--find` saw names and text cut at 80 characters**: a status line whose end
  mattered could not be found or read. They now see them whole (up to 4000 characters); the text
  view still cuts them at 80, as `help tree` now says
  ([#314](https://github.com/diogochaves/omabox/issues/314)).
- **A box whose `used` file was removed never went down for idleness**, and a folder in the runtime
  dir that no box can be named made `ls` exit 2 with nothing listed. The reaper now counts the idle
  time from when it finds the file gone, and `ls` leaves such a folder out, saying so
  ([#371](https://github.com/diogochaves/omabox/issues/371)).
- **Back-to-back `run`s got slower**: each kept a marker file for 10 s, and every run read them
  all. Runs close together now share one, so thousands in a row cost the same each
  ([#392](https://github.com/diogochaves/omabox/issues/392)).
- **`wait until` with a command the box cannot run retried it to the timeout**, and never showed
  why. A command not found (127) or that cannot run (126) in the box now ends the wait at once
  ("unknown", exit 1); a wait that did not succeed shows the last lines of the command's stderr; and
  a command naming a host path the box cannot see (this box's folder, your `$TMPDIR`) is said before
  waiting ([#400](https://github.com/diogochaves/omabox/issues/400)).
- **On Omarchy 4.5.0-rc2 every `click` said it "may go to omarchy-bar"**: the bar's surface now
  spans the screen, taking input on its strip only. omabox now takes the bar as that strip, along
  the edge it reserves ([#407](https://github.com/diogochaves/omabox/issues/407)). And `tree
  --layer omarchy-bar` refused as ambiguous (the bar and the wallpaper, one size): two frames with
  nothing in either now read as a layer that publishes no accessible items, as one does.

## 1.0.1 — 2026-10-27

Fixes for what an upgrade from 0.x runs into, and a security fix: a box could take a port on your
`protect-ports` list while your own service on it was down (S10). Update.

**Upgrading from 0.x:** while `./install.sh` builds the new omabox, the bar widget still running from
the old one can notify "omabox: cannot list boxes". That goes away by itself once the install is done.

### Fixed

- **`omabox guard on` and `off` left one more `settings.json.bak-*` each time**: they now keep only
  the newest backup of each file and say how many older ones they removed, also when the guard is
  already on or off, so the upgrade (whose `install.sh` turns the guard on) clears the ones earlier
  versions left. Backups of your own (`settings.json.bak`, `.bak-mine`) stay. `setup --remove` names
  the backups it leaves. Thanks to [@btsouth](https://github.com/btsouth)
  ([#403](https://github.com/diogochaves/omabox/pull/403), [#398](https://github.com/diogochaves/omabox/issues/398)).
- **A box could take a protected port while your service on it was down**: pasta still forwarded
  the box's servers on `protect-ports` to your `127.0.0.1`, so a box listening there took the port
  and your browser's `localhost:PORT` reached the box. Protected ports are now left out both ways.
  And a missing or failing `nft` no longer shows as "bwrap did not start" after 10 s: `up` looks for
  it in `/usr/bin`, where the box's start runs it, and says at once when setting the rule failed,
  with nft's error ([#364](https://github.com/diogochaves/omabox/issues/364)).
- **`run --pass` from an agent in ai-jail started before the upgrade exited 2**, as if its command
  had: the jail still had 0.x's `omabox-relay`, which does not know how 1.0 hands it the values. It
  now exits 125, `run`'s own, saying to restart the jail; the relay's own usage errors are `run`'s
  125 too ([#380](https://github.com/diogochaves/omabox/issues/380)).
- **`omabox broker off` left the broker's socket file behind** in `$XDG_RUNTIME_DIR/omabox/.broker/`:
  the socket unit now removes it whenever it stops, and `off` removes it (and `.broker/`, when
  nothing else is in it) itself, so the first `off` after upgrading also clears what an earlier
  version's unit left ([#393](https://github.com/diogochaves/omabox/issues/393)).
- **`omabox setup`'s `omarchy plugin enable chaves.omabox` line failed when run right after it**
  ("plugin 'chaves.omabox' is not known"): the running shell had not yet seen the widget setup just
  linked. setup now has the shell rescan its plugins, as `omarchy plugin add` does, and waits until
  it lists the widget, so the line works at once; a shell that still does not know it after 4 s gets
  a line that names the rescan too ([#397](https://github.com/diogochaves/omabox/issues/397)).
- **`./install.sh` without a terminal**: `--check`'s failure named box logs that its own cleanup had
  just removed; they are now kept in `~/.local/state/omabox/install-check/`. With missing packages
  and no terminal for sudo, it prints the exact `sudo pacman -S --needed …` line to run, then
  `./install.sh` again, instead of sudo's own error. A machine whose only render node renders in
  software (a VM's virtio-gpu without virgl) is told up front that a box needs GPU rendering,
  instead of the box dying "while starting"
  ([#395](https://github.com/diogochaves/omabox/issues/395)).

## 1.0.0 — 2026-10-27

omabox is one Rust binary now, with the same commands, options, output and exit codes as before
except where this section says otherwise ("Changes from the bash omabox" lists each). What scripts
and agents branch on is kept from this release on: exit codes and `--json` fields stay as they are
within 1.x, or change only by addition, and a command, option or variable that has to change warns
for one minor release first (`omabox: deprecated: …`, naming the new form) before it is refused.
README, "Stability", says what that covers and what it does not (message wording, help text,
defaults and heuristics, image pixels, what other programs report through omabox). The forms 0.9.0
deprecated are refused now, and a region given beside `--window` is the window's everywhere. Also:
protected ports no box reaches, boxes at home on Omarchy 4.5 (1.0.x keeps working on 4.0; 1.1 will
need 4.5), and the fixes from a review of every rule in SECURITY.md.

**Upgrading from 0.x:** take your boxes down (`omabox down --all`), then `git pull && ./install.sh`
in one go: it now builds omabox, and needs Rust (it installs Arch's `rust` when there is no `cargo`).
Restart any agent running in ai-jail. Every path in your HOME stays where it was.

### Added

- **Protected ports**: `protect-ports=8080,5432` in `~/.config/omabox/config` names host ports no
  connected box reaches, on the host's loopback or through any of its other addresses (a docker
  bridge, a VPN), TCP and UDP; an isolated box's `--allow` refuses them. None by default. Needs `nft`
  (nftables) when set. A value that is not a list of ports refuses every `up` (exit 2) rather than
  being ignored. Set it with
  `omabox config protect-ports 8080,5432` (checked as `up` reads it, kept sorted; `default` removes
  it); `omabox config` lists it, `--json` as `protect_ports`
  ([#355](https://github.com/diogochaves/omabox/issues/355)).

- **`OMABOX_STRICT=1`** refuses a deprecated form at once (exit 2) instead of warning, for CI.
  Every deprecation warning from 1.0 on starts `omabox: deprecated:` and names what to write; 1.0
  itself has none ([#287](https://github.com/diogochaves/omabox/issues/287)).

### Changed

- **omabox is one binary, built by `./install.sh`, which now needs Rust**: `bin/omabox` is a link to
  `build/omabox`, built from `crates/omabox` (install.sh installs Arch's `rust` when there is no
  `cargo`; the first build fetches its crates). Pull and run `./install.sh` in one go: until it has
  run, `omabox` is missing, new agent sessions start without the guard, and ai-jail with omabox's
  maps does not start. Take boxes down before the upgrade, and restart agents running in ai-jail.
  Every path in your HOME (`~/.local/bin/omabox`, ai-jail's maps, the broker's unit, the guard's hook)
  stays as it was; what changed beside it is under "Changes from the bash omabox" below
  ([#324](https://github.com/diogochaves/omabox/issues/324)).
- **An interactive box's monitor windows have a class of their own**: `aquamarine-omabox-<token>`
  where it was `aquamarine` (the box's first window keeps `aquamarine`), each with a host rule of its
  own that keeps it on the box's workspace, silent, and stays until your Hyprland next reloads its
  config, so those windows stay drawn while hidden. A rule of yours matching `^aquamarine$` no longer
  applies to them; `^aquamarine` matches both. `monitor add` on an interactive box and `up
  --interactive --monitor` need omabox's own aquamarine build for this: on the system's aquamarine,
  or in a box started before you rebuilt it or by an older omabox, they are refused, saying so
  (`omabox setup --aquamarine`, then a new box). Two `monitor add`s on one interactive box now take turns (the
  box's lock: the second waits up to 60 s, then says the box is busy)
  ([#349](https://github.com/diogochaves/omabox/issues/349)).

- **Beside `--window`, `-g` and `--ignore` are the window's own coordinates everywhere** (0,0 its top
  left corner), as `click`'s X Y, `shot -g` and `check point` already were: `wait still|change
  --window SEL --ignore`, and `--wait`'s `-g` and `--ignore` beside `--window` on `keys`, `click`,
  `scroll` and `drag`. 0.9 took them in the screen's, with a warning. A 124's `--ignore "X,Y WxH" if
  that is an animation` gives the window's coordinates there too. To watch a part of the screen
  whatever the window, `-g` without `--window`.

- The skill's reference says a box turns PipeWire's realtime module off for its clients, which hides
  a realtime-limit bug, and how to run one client without that
  ([#305](https://github.com/diogochaves/omabox/issues/305)).
- The reference says plainly that wgpu apps (eframe's default renderer, iced, Bevy) do not start in
  a box on NVIDIA, and what to do: a GL renderer, or a box on the AMD/Mesa GPU
  ([#306](https://github.com/diogochaves/omabox/issues/306)).
- Parallel subagents of one session share its default box name: the reference tells each to take a
  box of its own (`up --new` or `-b` a name of its task), and `omabox brief` to take down no box it
  did not start ([#295](https://github.com/diogochaves/omabox/issues/295)).

- **Where box windows open**: the widget's Settings offers workspaces 1-10 and **Its own
  (special:omabox)**, a special workspace of omabox's: full size, opened by the widget's Show, hidden
  by a workspace switch. It no longer offers the scratchpad, which Omarchy 4.5 made its Quake console
  (a half-height panel that starts the default agent when it opens empty). `special` still works
  (`--workspace`, `omabox config workspace`), and a config that names it is kept and shown as it is;
  on 4.5 `omabox` says what the scratchpad is now. The README gives a key binding for `special:omabox`
  ([#292](https://github.com/diogochaves/omabox/issues/292)).

### Removed

- The forms deprecated in 0.9.0 are refused (exit 2; `run`'s 125) with one line naming what to
  write, never read another way ([#287](https://github.com/diogochaves/omabox/issues/287)):
  - `wait cmd`: write `wait until -- CMD`.
  - `up --idle 45` and `OMABOX_IDLE=45`, a bare number (minutes up to 0.9): write `45m`.
  - `keys -s 300` and `pointer -- sleep 300`, a bare number (milliseconds up to 0.9): write `300ms`.
  - `up -i`: write `--interactive`. `save -f`: write `--force`.
  - `shot` and `calibrate` given two files: name one.
  - A box name given with characters a box name cannot have, or past 40 of them (`-b "my box"`):
    the refusal names the one that fits (`my-box`).
  - `keys --delay MS`: for a pause, `-s DURATION`.
- The JSON fields 0.9 kept beside their successors: `config --json`'s kebab-case keys (`bar-icon`,
  `confirm-close-available`, `gpu-now`...: read `bar_icon`...), `ls --json`'s `allow` (read
  `allowed`), `ports --json`'s `address` (read `addresses`).

### Fixed

- **Plugin settings that held what looks like a key, token or password were copied into every box**:
  `~/.config/omarchy/extensions` went into the box HOME without the check your desk's other files
  get under `--desk-shell`. Such a file now stays on your desk, and `up` names it ("not seeded:
  extensions/NAME ..."); a setting that only mentions one (`maxTokens`) still goes in.
- **`up --clean --from SAVE` could write its wallpaper outside the box**, onto the file a link the
  save left at `~/.config/omabox/clean-wallpaper.png` led to. It is written in the box HOME.
- **A monitor window of an interactive box could open on your workspace and take focus**: when the
  box's Hyprland took more than 5 s to make it, when `monitor add` was interrupted (Ctrl-C, TERM,
  HUP) while the box made it, or when two adds ran at once; and an add cut short could leave its host
  rule on, sending every later aquamarine window (a nested Hyprland's too) to the box's workspace.
  The window now has its own class and rule from the start, so it opens on the box's workspace
  without focus whatever happens to the add, unless your Hyprland reloads its config between the
  rule and the window's first map (a theme change, a saved config: the reload drops the rule). An
  add cut short removes its half-made monitor, and a second Ctrl-C ends that at once
  ([#349](https://github.com/diogochaves/omabox/issues/349)).
- **An `up` interrupted after its box started (Ctrl-C, TERM, HUP) left the box running**, unseen
  and, for an interactive one, with no idle limit to take it down: during `up --interactive
  --monitor`'s add, or while it waited for the box's shell. It now ends the box, as any other `up`
  that fails, with the signal's exit code (130, 143, 129); a Ctrl-C to `up` alone no longer lets it
  go on.
- **`pixel` left a temporary file in $TMPDIR** when grim's frame was cut short, its size unreadable,
  the point past its end, or a signal ended it; a failed update of a box's `box.json` left
  `box.json.tmp` in the box's folder, and `output` its `output.dropped.tmp`. Scripts: nothing to
  change ([#357](https://github.com/diogochaves/omabox/issues/357)).
- **A command in a box had your terminal as its controlling terminal** when it had no terminal of
  its own (its output piped or in a file, from a terminal): it, and what it left running, could open
  `/dev/tty` and read what you typed there, write to it or signal its session. It now runs in a
  session of its own in the box, with no controlling terminal; a Ctrl-C, Ctrl-\ or Ctrl-Z at your
  terminal, or a signal to `run`'s process group, still reaches it and everything it started, and
  nothing of it is left once `run` is stopped or killed. A command run at your terminal keeps the
  pseudo-terminal of its own it had.
- **`omabox env` printed a path inside the box's runtime folder**, which the box can write: a link
  put there in its socket's place could lead a host tool to another display, your desktop's included.
  It now prints a hard link to the box's own socket in the box's folder, and refuses a socket that is
  not one.
- **The tools omabox runs against a box (grim, hyprctl, its input tools, gdb) could make a crash
  notification on your desktop**: unlike a box's own commands, they kept your core limit. They get
  the box's 1-byte limit.
- **`monitor remove` on an interactive box returned before its screens had their new scales**: right
  after it, the main screen could still be at the scale it had beside the monitor (0.825 for 1). It
  now waits for them, 5 s at most ([#382](https://github.com/diogochaves/omabox/issues/382)).
- **`click --window` (and `--in` a window's shot) could fail with "did not take focus in 3 s"** on a
  window moved while its workspace was hidden: the window it had been over took the focus back. A
  window that had the focus and lost it at once is focused again.
- **`keys up:KEY` of the last key held returned while the key holder was still letting go**: its
  virtual keyboard stayed on the box's seat, and the holder in the box's process list, for some
  30 ms more. It now returns once the holder has ended.
- **A monitor could come up at scale 2 where `--monitor` or `monitor add` asked for another**: one
  at the size an output starts at (1280x720 on NVIDIA) was now and then kept at Hyprland's default
  scale, which a reload kept too. Its scale is set before it exists, and the add waits until the box
  has it (rounded to whole pixels at most, as `mode`'s); one Hyprland makes at another is removed,
  saying what it made, exit 1 ([#379](https://github.com/diogochaves/omabox/issues/379)).
- **`check run` failed a checkpoint on holes its baseline already had**: every hole was read as
  new, so an approved see-through design failed each run. Only holes the baseline has none
  overlapping count as new, as before the Rust omabox.
- **A call right after a box's Hyprland crashed could say it "did not answer (hung?)"**: the call
  that hit the crash said the box went down while the box was still ending. It now says so once
  the box is down (within a second), and the next call says the box is dead and why.

- **`tree --window` printed another window's tree for a window its app does not publish**
  ([#302](https://github.com/diogochaves/omabox/issues/302)). An app that puts only one of its
  windows on the accessibility bus (egui's root viewport, not its child ones) had that window's tree
  printed for every other one. Now the app's only window stands for one of another title only when
  it is that window's size and no other window of the app is; else `tree` says the window has no
  tree, or that which one it is cannot be told, exit 1.

- **`run -d` in a repo no longer says to start a box when your session has one up elsewhere**
  ([#296](https://github.com/diogochaves/omabox/issues/296)). After `omabox up` in a scratch folder,
  `run -d` back in the repo said `omabox up <repo>-…`, and agents started a second box. It now names
  the session's box to pass with `-b`, as the other commands do there.

- **`up --desk-shell` leaves omabox's own bar widget out**
  ([#304](https://github.com/diogochaves/omabox/issues/304)). It lists your boxes with `omabox ls`,
  which a box does not have, so the box's shell logged a warning for it (and would have notified).
  `up` says it left it out; `--plugin` still mounts it.

- **`up`'s line names every monitor** ([#308](https://github.com/diogochaves/omabox/issues/308)):
  `box 'NAME' up (1920x1080@60 + 1080x1920@60)` for a box started with `--monitor 1080x1920`, not
  the main screen alone.

- **`run -d --wait` said `satisfied` for a command that had already died**
  ([#297](https://github.com/diogochaves/omabox/issues/297)), when something else on the screen
  settled meanwhile (the last app's window closing, another agent's window), and its end only came
  as a warning on the next command. Now a command killed or ended with a status other than 0 by the
  time the screen settles makes the answer `unsatisfied`, says its end and its log's last lines, and
  exits with its status. One that ends with 0 having changed the screen stays satisfied.

- **A `run -d` job's warning said "its words were not kept" for ordinary jobs**
  ([#298](https://github.com/diogochaves/omabox/issues/298)). The next command's warning about a
  job that ended lost what the job was when it died at once, when the box was slow to make it a
  session of its own, when `--replace` or another command had looked at it first, or when another
  command touched the job records at the same moment. A job's record is now always kept until its
  end has been said, so the warning names the command and its pid.

- **The warning about a `run -d` job that ended fired for jobs you stopped yourself**
  ([#300](https://github.com/diogochaves/omabox/issues/300)): after `omabox run -- pkill APP`, the
  next command said the job "was killed by SIGTERM". A job killed (SIGTERM, SIGINT or SIGKILL) while
  an `omabox run` ran in its box, or within 2 s of one ending, is no longer said; exits and crashes
  still are.

- **A box going down could show on your desktop as "Process crashed: Xwayland"** (`up --xwayland`).
  Hyprland starts Xwayland with `-core`, which raised its core limit back past the 1 byte everything
  in a box gets, so its abort when the box's compositor went was recorded as a crash. A box's Xwayland
  now keeps the 1-byte limit (unless you raised it yourself).
- **The shell-crash warning fired for any Quickshell in the box, and missed a killed shell.** A
  Quickshell of your own crashing (to test its crash handling) was reported as the shell crashing,
  and omabox closed its crash dialog; now only the box shell's crashes count and only its dialog is
  closed. A shell killed outright (`kill -9`) and started again by Omarchy's launcher is now said by
  the next command: `the shell was killed by SIGKILL (137) since the last command and was started
  again`.
- **`run` printed bash's `line N: PID Killed prlimit …` for a command killed by a signal**; it now
  says `the command was killed by SIGKILL (137)`, with the same exit status.

- **`wait` and `--wait` could print a garbled answer under load**
  ([#310](https://github.com/diogochaves/omabox/issues/310)), such as `unsatisfied: changingt=2002`,
  when the screen watcher's answer arrived in two pieces split at a space. The space is kept now.

- **An interactive `monitor add` could open its window on your workspace, focused**, when the box
  took more than 5 s to make it: `hyprctl` stops waiting after 5 s, and omabox took that for a
  refusal and turned off the rule that sends the window to the box's workspace. Now an answer that
  says nothing either way counts as "maybe made": the add removes the monitor again, waiting for the
  box to answer (about 20 s at most), and only then turns the rule off, also when the add is
  interrupted or its terminal hangs up; `monitor add` returns only once the rule is off, whatever the
  signal. The add still fails, saying the box did not answer
  ([#349](https://github.com/diogochaves/omabox/issues/349)). While the rule is on (about 35 s at
  worst), a nested Hyprland of your own opening a window is caught by it too, as before.
- **A shell a test starts itself, under `omabox run`, no longer loses plugin hot-reload.** The box's
  stand-in that keeps its own shell from reloading a mounted plugin on every save also caught other
  shells, so Omarchy's own `runtime-smoke-test.sh` failed in a box. Now it applies to the box's
  session only ([#317](https://github.com/diogochaves/omabox/issues/317)).
- **The first shot after `up` could be a black screen**: 4.5's shell covers every screen for a new
  login until the theme's intro has played, which in a box (no OWE daemon) took up to 5 s past `up`.
  A box's start is now marked as had, and `up` also waits out the cover
  ([#291](https://github.com/diogochaves/omabox/issues/291)).
- **A box's screen came up on workspace 11**: 4.5 gives each monitor ten workspaces of its own, and
  Hyprland's stand-in output took the first ten. The main screen is on 1-10 again, monitors added
  after it on 11-20 and on; an interactive box closed with confirm-close and opened again keeps its
  workspaces ([#292](https://github.com/diogochaves/omabox/issues/292)).
- **`omarchy-theme-set` reloaded Hyprland about a second after it returned** in a box, on themes with
  intros: now before it returns, so `wait still` and a shot see the new theme.
- **A desk's `centerAnchor` and a plugin's `center` section** are placed as 4.5 places them
  (`centerBegin`, `center`, `centerEnd`), also for a desk on an older Omarchy in an `--omarchy` box.
- **`up --clean --from SAVE` showed the save's notifications**: 4.5 keeps them in the HOME; a clean box
  starts without them.
- **`up --omarchy` of a 4.5 tree on an older host**: the tree's xkb files go into the box (its keyboard
  option), and `up` says which of owe, omasnap and the titlebars plugin the host lacks
  ([#293](https://github.com/diogochaves/omabox/issues/293)).
- **`click --window --no-raise` was refused over 4.5's notifications column and dock with nothing
  there**: both stay mapped while idle and take input only on their items. A layer spanning the
  screen's height or width (and not reserving its edge, as a bar does) is now said as one the input
  may go to, like a full-screen one, and never refused; the message says "a layer spanning the screen"
  where it said "a full-screen layer" ([#311](https://github.com/diogochaves/omabox/issues/311)).

### Changes from the bash omabox

- **`omabox up B` right after `omabox down B` starts the box**: the bash omabox could cancel it as
  if the down had come while it was starting, when both began within the same 10 ms. A down that
  comes while its up starts (`omabox up B & omabox down B`) still cancels it, told by the order the
  two processes were made in. Scripts: nothing to change.
- **A host command omabox runs gets your `SHLVL` and `_` as they came** (`guard exec`, `host`, a
  `check run` scenario); the bash omabox set its own. Neither is part of omabox's contract. Scripts:
  nothing to change.
- **`omabox --version` says the version omabox was built from**: a build older than its checkout
  (pulled without `./install.sh`) says its own, where the bash omabox read the checkout's file.
- **A jailed agent's `--pass` and `--env-file` values reach omabox-relay on a file descriptor, not its
  command line**, as values everywhere else in omabox do. `omabox-relay call` takes `--env-fd N`. A
  jail started before the upgrade keeps its old relay: restart it.
- **A jailed agent's `config` leaves `protect-ports` out**, and `config protect-ports` from inside
  ai-jail is refused saying why ("protect-ports is not for a jailed agent"), not as a change of
  settings: which host ports are protected is the user's to know. Scripts: nothing to change.
- **Without `XDG_RUNTIME_DIR`, omabox says so in its own words**: "omabox: XDG_RUNTIME_DIR is not
  set" (exit 1, as before), where the bash omabox printed "bin/omabox: line 13: XDG_RUNTIME_DIR:
  XDG_RUNTIME_DIR is not set". Scripts matching that line: match "XDG_RUNTIME_DIR is not set".
- **`help WORD` takes WORD as written**: `omabox help 'u\160'` is an unknown command (exit 2). The
  bash omabox handed the word to awk, which read escapes in it, so it printed `up`'s help. Scripts:
  nothing to change.
- **`config` and `guard` refuse a settings link they cannot follow** (into a folder not there yet,
  or a loop), saying so and naming it; the bash omabox exited 1 there without a word. The link is
  kept. A config that cannot be read stops every `up` (exit 2) and `config` says so; the bash
  omabox read it as empty, protecting no port. Scripts: nothing to change.
- **Entering a box is omabox's own**, not `nsenter`'s (`omabox run -b B -- true` takes about 3 ms
  on a box already up). What a failed entry says is in omabox's words, "omabox: cannot enter the box: REASON",
  where nsenter's own line was printed (and "dropped N bytes of other output on the box entry's
  stderr" where it said "nsenter's stderr"). A TERM or KILL sent to omabox alone, or to the process
  that waits for a box command (`pkill -f 'omabox run'` reaches it), ends the command and what it
  started, where nsenter (or omabox) died and left them running; that process is named
  `omabox-enter`, and `pgrep -f 'omabox run ...'` finds it besides omabox; in the box, `ps` shows the
  command's session led by `omabox-session`, its command line that name alone (nothing in the box has
  the words of your call, so `run -- pgrep -f WORD` finds only what is in the box). Scripts that
  matched `nsenter` lines or processes: match these.
- **A command in a box has no controlling terminal** unless it runs at yours (then it has a
  pseudo-terminal of its own, as before): `/dev/tty` there is "No such device or address", and it
  runs in a session of its own, in a process group of its own. A command that needs a terminal while its output is piped: run it as
  `script -qc CMD /dev/null` in the box.
- **`omabox env` exports `WAYLAND_DISPLAY=$(omabox path)/wayland`**, a hard link to the box's
  socket, where it exported `$(omabox path --run)/wayland-1`; it exits 1 when the box's socket is not
  a socket (a link in its place). Scripts that built the path from `path --run`: use `omabox env`.
- **`down` of a box it cannot see from this user namespace** (a sandbox's) **refuses**, as `up` does:
  "cannot tell whether box 'B' is up from this user namespace ...", exit 1, the box left running and
  listed. The bash omabox said "box 'B' down", exited 0 and removed the box's dir while it ran on.
  Scripts: run `down` outside the sandbox.
- **`omabox config` has a sixth key, `protect-ports`**: listed after `shot-fit` (`protect-ports=`
  when none is set), in `--json` as `protect_ports`, and named among the keys when one is unknown.
  A bad value of it in the file is said as `up` says it and shown, not ignored. Scripts that read
  `omabox config` line by line or its `--json` keys: expect the new one.
- **`host` and `guard exec` say a command they cannot run in omabox's words**: "omabox: host: cannot
  run CMD: not found in PATH" (or "no such file", "permission denied"), where the bash omabox printed
  "bin/omabox: line N: exec: CMD: not found". Exit codes unchanged (127, 126).
- **A jailed agent's `down` and `up` check whose the box is again once they hold its name's lock**,
  and a jailed `down` that finds no box cancels only its own jail's `up` of that name, not yours.
  Scripts: nothing to change.
- **The idle reaper says how often it looks**, once, in the box's `reap.log` (`omabox log reap`):
  "box 'B': watching it every 60 s". The bash omabox said nothing of it. Scripts: nothing to change.
- **`save` and `saves rm` say what they could not remove in omabox's words** ("could not remove all
  of save 'S': ..."), where the bash omabox printed `rm`'s own line. Exit codes unchanged.
- **`up` stopped by INT, TERM or HUP ends with the signal's code at every step** (130, 143, 129),
  its box ended; the bash omabox could exit 1, its box left running, when the signal landed during
  `up --interactive --monitor`'s add. Scripts: nothing to change.
- **`up --no-seed` and `--keep` take their words as written**: `*`, `?` or `[` in them are refused.
  The bash omabox matched them against the current folder's file names (`--no-seed 'font?'` was
  `fonts` in a folder holding a file of that name). Name the words instead.
- **`up` says its own words**: `up --audio` names the programs it lacks as "pipewire, pactl" (the
  bash omabox wrote "pipewire,pactl"); a desk with no `shell.json` no longer prints bash's "No such
  file or directory" line; a failure to make the box HOME is said as "up: could not ... in the box
  HOME". Exit codes unchanged.
- **An INT sent to omabox by another process (`kill -INT PID`) stops the command like TERM**, once
  the step in progress is over, with what a TERM would leave (a temporary file removed, a monitor
  half made removed, a `record --for` stopped), exit 130. The bash omabox went on or stopped
  depending on the step it was in (`cpu`, `gpu`, `peek --focus`, `gdb`, `record --for` and `check
  run` went on to their end). A Ctrl-C at the terminal is unchanged where a program takes it (the
  scenario of `check run`): if that program carries on, so does omabox; any other step it lands on,
  `gdb`'s among them, now stops the command (gdb's runs in a process group of its own, which a
  Ctrl-C never reached). Scripts that sent INT to omabox expecting it to go on: send nothing, or send
  it to the child.
- **A TERM or HUP lets the step in progress end before omabox undoes its work** (at most ~20 s,
  then that step, with its process group, is stopped; after a second omabox says "stopping once the
  step in progress ends (at most 20 s)"): `check run` stopped during a scenario takes down its boxes
  once the scenario's step is over, where the bash omabox took them down under it and left the
  scenario running. Exit codes unchanged.
- **`record --for` and `record -- ACTION` stopped by INT, TERM or HUP stop their recording**: the
  video so far is made and said, the pointer shown again, then omabox exits 130, 143 or 129. The
  bash omabox left the recording running in the box, the pointer hidden, and said nothing (`record
  stop` ended it later). Scripts that ran `record stop` after such a signal: it now says the box is
  not recording; the video is already where `-o` said.
- **The first INT, TERM or HUP decides how omabox ends**, and what it was undoing finishes: a
  second signal no longer cuts its cleanup short, and the exit code is the first signal's (TERM then
  INT: 143; the bash omabox gave the lowest-numbered one's, 130). A signal during `record stop`
  stops the step in progress: during `--sheet`'s frames, no sheet is made (the bash omabox made it,
  then exited 130 or 143 all the same); during its encode, an INT sent to omabox alone stops it with
  130 (the bash omabox went on). Scripts: nothing to change unless they relied on the second
  signal's code.
- **An interactive `monitor add` ends at any Ctrl-C or INT**, its half-made monitor removed, exit 130.
  The bash omabox did so for a Ctrl-C to its terminal, but an INT sent to omabox alone (`kill -INT
  PID`) ended it with 130 while the add went on and kept the monitor. A script that sent omabox an
  INT and counted on the monitor being made should let the add finish instead.
- **A box name such as `-n` is named in its refusal** (`OMABOX=-n`, a repo of that name): "bad box
  name -n: ...". The bash omabox read the name through `echo`, which took `-n`, `-e` or `-E` for its
  own options, so its message showed an empty name. Exit code unchanged. Scripts: nothing to change.
- **`--mod` takes its words as written** (click, drag, pointer, scroll): `*`, `?` or `[` are refused
  as modifiers. The bash omabox matched them against the current folder's file names, so `--mod '*'`
  in a folder holding a file named `ctrl` held Ctrl. Name the modifiers instead.
- **`run`'s command killed by a signal is said**: "omabox: the command was killed by SIGTERM (143)"
  (any signal but INT and PIPE). The bash omabox counted its own "Terminated" line as nsenter's, said
  "dropped 50 bytes of other output on nsenter's stderr" for a TERM, and waited 2 s before
  answering; now only a SIGKILL (what a box's end sends) waits up to 2 s, to say whether the box
  went down. That wait and that word now come from every box step killed so (a `record` or `audio`
  step that had to be killed after its time limit), where some said nothing. Exit codes unchanged. A script that matched "dropped N bytes" after a TERM:
  match "was killed by", or the exit code.
- **Errors omabox meets on its way are said in its own words**, no longer in bash's or a tool's: a
  `check run` scenario that cannot run says so in its run's log as "omabox: check: cannot run
  scenario X: its #! interpreter '/bin/sh^M' is not there (CRLF line ends?)" (was "bash: X:
  /bin/sh^M: bad interpreter: ..."), a file omabox could not write as "omabox: CMD: cannot write
  PATH: why" (was a bare "PATH: why"), a missing tool as "omabox: cannot run jq: not found in PATH"
  (was "jq: command not found"), `pixel` past its image as "omabox: pixel: the point is past the end
  of grim's image" (was od's words), and `clip`'s refusal names the process "omabox", not "bash". Exit
  codes unchanged (127 for a scenario not found, 126 for one that cannot run). Scripts that matched
  those texts: match the exit code, or the new words.
- **Where omabox ended without a word, it says why**, with its usual exit codes: `pixel` on a frame
  it cannot read (1), `gdb` on a box this user namespace cannot read (1, was 3) or a gdb that did
  not start (1, was gdb's status), `check` on a folder or file it cannot make, write or copy (2,
  check's code for its own failures; was 1, check's code for "changed"), `shot`, `record` and
  `calibrate` on a path that cannot be resolved (1). A box's list of monitors that cannot be written
  to its `box.json` is said and the command carries on (some commands ended with 1 there, unsaid, and
  others went on). Scripts that tested for exit 3 from gdb, or exit 1 from `check` for those: test
  for non-zero, or for 2.
- **Box names, and every number and name omabox checks, are ASCII** in every locale: `é` or `²`
  are refused with the usual message. The bash omabox checked them in the caller's locale, where
  en_US.UTF-8 and most others take `é` for a letter and `²` for a digit: a process with
  OMABOX_BOX=é was named box é by `which`, and `pixel 1 ²` ended in bash's own words ("invalid
  integer constant", exit 1). `events --grep` and `--until` still read your pattern in your locale.
  Scripts: nothing to change.
- **Lists are in byte order, the same in every locale**: a session's boxes in a message, run logs,
  `check run`'s checkpoints, `ports` and `gpu`'s rows, and `ls` and `saves` (table and `--json`).
  The bash omabox followed the locale's collation, so under en_US.UTF-8 `a` came before `B`, under C
  after it. Scripts that sorted the output themselves: nothing to change.
- **Text is read as UTF-8 whatever the locale**: the default box name of a repo with non-ASCII
  letters, `keys`' notes (`secret N`) and `record`'s `--as` and mark lengths come out the same under
  LANG=C as under a UTF-8 locale (the bash omabox counted bytes under C), and option words are
  lowered the same way in every locale (a Turkish locale refused `--mod SHIFT`). A monitor's scale
  and rate are written with a dot whatever LC_NUMERIC says, and a system error in omabox's message
  in English. `events --grep` and `--until` still read your pattern in your locale. Scripts:
  nothing to change.
- **Numbers with zeros in front are decimal**: `--fps 010` is 10 fps, `-g 010,0,…` starts at
  x=10, `--frames 08` is 8 frames. The bash omabox read them as octal (8), and `08` or `09` ended
  the command with bash's "value too great for base", exit 1. A number too big for 64 bits gets the
  option's usual refusal (it wrapped). Scripts that padded numbers with zeros get what they wrote.
- **JSON numbers are written in standard form**: `1000`, not jq's `1E+3`; `1e+300`, not `1E+300`
  (`lua --json`, a box's `box.json`). A number written without an exponent stays as it was. Scripts
  that read the JSON with a JSON reader: nothing to change.
- **Waits and timeouts run on a clock that a time change does not move**: `wait --timeout`,
  `events --until`'s timeout, `run -d --replace`'s grace before SIGKILL, `shot --burst`'s spacing,
  `cpu` and `gpu`'s sampling window, and the built-in waits (a window to appear, a mode to apply,
  peek's focus, gdb's attach, `wait`'s 30 s notes), which also last their full time now. The bash
  omabox measured them on the wall clock, and the built-in ones in whole seconds, so they could end
  up to a second early. Scripts: nothing to change.
- **`check run SCENARIO` always runs the program found in PATH**: a scenario named like a shell
  builtin or one of omabox's functions (`test`, `true`, `say`) is no longer run inside omabox. One
  that names a program in PATH (`test`, `true`) runs that program; one that names none (`say`,
  `shopt`) fails as a scenario not there does: "omabox: check: cannot run scenario say: not found
  in PATH" in its run's log, its status 127, `check run` exit 3. The bash omabox ran its own
  builtin or function there. Scripts: nothing to change (give a path, as before, for a scenario of
  your own).
- **A Ctrl-C (or a TERM or HUP) during `omabox up` clears the box**: the box was ended either way,
  but the bash omabox kept its folder once it was written, so `omabox ls` listed it `dead` and its
  idle watcher ran until `omabox down`. Now it goes as a `down` would. An `up` that fails still keeps
  the box's folder and logs, as before (#388). Scripts: nothing to change.
- **A signal no longer leaves temporary files behind**: `omabox shot` stopped during its capture
  left an empty `OUT.part` and grim's error file in `$TMPDIR` (#386; with `--no-pointer` the
  `OUT.part` still can), and a signal in the instant
  between making and registering `cpu`'s, `gpu`'s or `record stop`'s working files left those
  (#360). The bash omabox did the same.

## 0.9.2 — 2026-10-20

A fix to the agent guard for hosts on Omarchy 4.5 (its release candidates and the edge channel):
without it, a guarded agent could reach your desktop's shell through `omarchy-shell`. Run `omabox
guard on` once after updating. Also: a box's shell is no longer killed now and then as it starts
under load.

### Fixed

- **The agent guard let Omarchy 4.5's `omarchy-shell` reach your desktop's shell** (#290). On
  Omarchy 4.5 (its release candidates and the edge channel today), `omarchy-shell` finds your
  session's display when the one it is given does not exist, which the guard's never does, and then
  talks to your bar's shell directly, so a guarded agent's `omarchy shell …`, menus or theme hooks
  could act on your real desktop. The guard now leaves a file in your runtime directory that keeps
  `omarchy-shell` from looking further, and its own `omarchy-shell` refuses with a reason. Run
  `omabox guard on` once to renew the hooks (sessions say theirs is outdated until you do).
- **A box's shell was now and then killed as it started, under load** (`the shell exited after
  starting`; its log: `exited with status 137`). PipeWire, asking a box's portal for realtime limits
  it cannot give (a box has no RealtimeKit), set the shell's realtime time limit to zero, and the
  kernel kills such a process the moment a thread of it is boosted to a realtime priority, which
  happens under load. PipeWire's clients in a box no longer load that module, so the limit stays
  unlimited.

## 0.9.1 — 2026-10-20

The release candidate for 1.0 (planned for 2026-10-24). The skill's core is about half its size,
the rest in `reference.md`. An action's `--wait` says what changed on the desktop, and where the
input went when it timed out. A `run -d` job that dies in its first 30 s is said on the box's next
command. A full-screen layer such as Omarchy's notifications is only "possibly" over a point, so
`--no-raise` goes on. And `up --clean`'s frozen clock no longer slips under load.

### Added

- **`--wait` says what changed on the desktop** (#274). After `keys`, `click`, `scroll`, `drag` and
  `run -d` with `--wait`, the line (still starting `satisfied:` or `unsatisfied:`) adds what changed
  since just before the input: `window opened, focused: zenity "Save as"`, `window opened on
  workspace 2: ...`, `window closed: ...`, `layer omarchy-menu opened`, `focus: none`, `foot title
  now "..."`, `workspace now 2`; three at most, then `+N more (omabox events --since OFFSET)`. A 124
  says where the input went (the focused window, a layer holding the keyboard, what was under the
  click, in the window's own coordinates) and `no window, layer or focus changed` when nothing did,
  so it needs no shot to learn that nothing happened. `--json` adds `changes`, `target` and
  `events_since`. Exit codes are unchanged; it costs ~25 ms a call (~40 ms on a 124).

- **A `run -d` job that dies a few seconds in is said by the next command**
  ([#286](https://github.com/diogochaves/omabox/issues/286)). `run -d` catches a job over in its
  first 0.3 s; a server that died a second later was said by nothing. Now a job that ends within its
  first 30 s with a status other than 0 is one warning on the box's next command, whatever it is
  (`omabox: warning: run -d job ./server (pid 115) exited with status 1 after 2.1s, since the last
  command (omabox log -b NAME run)`), once. A job `--replace` stopped, one `run -d` already
  reported, one that ran longer, a one-shot that exited 0 and a launcher whose app still runs are
  not said. No cost to a command while no job has ended.

### Changed

- **A full-screen layer is said as possibly over a `--window` point, not refused**
  ([#263](https://github.com/diogochaves/omabox/issues/263)). Omarchy's notifications sit in a
  layer covering the whole screen that takes input on its toasts only, so while a toast showed every
  click counted as under it: `--no-raise` refused clicks far from the toast. Such a layer is now
  said as one the input *may* go to (`a full-screen layer "omarchy-notifications" … is up …: input
  at X,Y may go to it if one of its items (a toast) is there`), `--no-raise` goes on, `windows`
  lists it as possibly over the windows, and an action's 124 names the window under it, `or
  possibly on layer omarchy-notifications`. A layer smaller than its screen (a panel, a menu) is
  still over the point for certain and still refused, and wins where both are. `--json` adds
  `certain` to `windows`' `layers` and to `--wait`'s `target`.

- **The agent skill's SKILL.md is the core every task needs**, about half its size (8 kB where it
  was 14 kB, ~2k tokens fewer each time an agent loads it): what never to do, the project
  instructions table, the loop, driving an app, waiting, coordinates, and a line for each section of
  `reference.md` beside it. The rest (the guard and `omabox host`, ai-jail, mounts, showing the
  user, what a box cannot test, reporting) moved to `reference.md` sections the core names; nothing
  was dropped. A text question (a label, a checked box, a field's text) now goes to `tree --find`
  before a shot ([#270](https://github.com/diogochaves/omabox/issues/270)).

### Fixed

- **`up --clean`'s bar clock showed the real time in about one start in six under load**, so
  `omabox check` read the bar as changed with nothing changed. Omarchy's shell reads its defaults
  and the user's shell.json each on its own, and when the defaults came first the frozen "Friday
  12:00" was lost while the bar was being built. In a clean box the shell's defaults are now the
  box's own shell.json, so either order draws the same bar.

## 0.9.0 — 2026-10-20

The last release before 1.0. `omabox help CMD` is short, the command's lines and options
(`--long` for the prose), and `omabox brief` prints what a subagent needs in place of the whole
skill. New: `wait until` (the new name of `wait cmd`), `path --home`, `tree --layer` for the
shell's bar and panels, `record --for` and `record hold`, and the time on each `log shell` line.
Every duration option takes one grammar, every option takes `--opt=value`, `--json` is there where
it was missing, and exit codes mean one thing in every command (`omabox help exit-codes`): called
wrong is exit 2 with the nearest option or command named, and `run`'s own failures are 125. The
forms under Deprecated still work, with a warning; 1.0 refuses them.

### Added

- **`omabox brief -b NAME`** prints ~15 lines a parent agent pastes into a subagent's prompt
  instead of the subagent loading the whole skill (a quarter of its size or less): the box's name,
  size and windows, each window with a `--window` word that finds it alone, then the rules (`-b NAME`
  on every call, one literal command per call, look, act once, look again, never resend unseen
  input, no sleep, never the real desktop, the box HOME's host path for file tools, scripts there
  for several shell steps, stay in your worktree) and when to load the skill after all. The skill
  tells a parent that delegates box work to use it
  ([#271](https://github.com/diogochaves/omabox/issues/271)).
- **`--opt=value`** wherever an option takes a value, in every command (`shot --window=firefox
  --fit=1456`, `omabox --box=x windows`, `pointer move X Y --steps=5`): as `--opt value`. An option
  that takes none refuses one (`--json=1`, exit 2); a value given as a separate word stays as it is
  (`log --grep --x=y` looks for `--x=y`), and so does everything after `--`.
- **`omabox wait until -- CMD`**: the new name of `wait cmd`, waiting until a command run in the
  box exits 0 (the same flags, exit codes and `--json`, whose `condition` is `until`). Claude Code
  refuses any call holding `wait cmd` from a subagent working in its own git worktree, since it
  reads the word as a shell; `wait until` passes
  ([#272](https://github.com/diogochaves/omabox/issues/272)).
- **`omabox path --home`** prints the box's HOME (`/home/sbx` inside) as the host sees it, a plain
  path for an agent's own file tools, in place of `$(omabox path)/home` inside a command.
- The skill's reference has a section for subagents in an isolated worktree: five rules that keep
  every omabox call one the worktree check lets through.
- **`omabox record --for 5s`** records the screen for that long with no action: something that
  moves by itself (a panel cycling on a timer) no longer needs a dummy action that moves the
  pointer. The video is that long, a frame or two more
  ([#259](https://github.com/diogochaves/omabox/issues/259)).
- **`omabox record hold 2s`**, between `record start` and `record stop`, is a pause in a scripted
  take: it returns once the video has 2 s more from when it was called, measured in the video's own
  clock (its frames' times), so a slow box or a slow script never shortens the pause the viewer
  sees; it prints the span ("held 4.210s to 6.210s"). With nothing recording it exits 2, naming
  `record start`. `record mark TEXT --hold 2s` marks, then holds from the mark. The skill names
  both as the way to let time pass in a recording
  ([#280](https://github.com/diogochaves/omabox/issues/280)).
- **`omabox tree --layer SEL`** reads the accessibility tree of a layer surface: the Omarchy
  shell's bar, panels and menus, a plugin's panel. SEL is a namespace (`omarchy-bar`),
  `address:0x...` or `pid:PID`; `--find`, `--json` and `--all` work as for windows, and the bounds
  are the screen's, so a plain `click X Y` at a node's middle lands on it. It needs Quickshell 0.3.2
  or later (or `up --quickshell` a build), and shows only items that set an `Accessible.role`: a
  layer without any says it "publishes no accessible items", as Omarchy's own bar does today
  ([#254](https://github.com/diogochaves/omabox/issues/254)).
- **`--json` on what lacked it** ([#273](https://github.com/diogochaves/omabox/issues/273)):
  `check run` and `check diff` (each checkpoint's result, regions, holes and tree changes, the
  report; for CI), `shot` (the path, what it covers, in which coordinates, the image's size and
  scale, and what `--changed` found), `record status`, `mode`, `path --logs`, `calibrate --answer`,
  `which`, `--version` and `events --mark`. `ls --json` adds `scale`, `dir` and `allowed` (the
  ports as numbers), `ports --json` `addresses`, `saves --json` `size_kb`, `windows --json`
  `x, y, w, h` beside Hyprland's `at` and `size`. The skill's reference lists each command's
  fields under "JSON": from 1.0 they only grow.
- **`omabox ports` lists an isolated box's `--allow` ports** as `allowed` (pasta's, in the box):
  pasta listens on each inside the box, leading to the host's, so a box server on one fails at
  once with "address in use", and before, it just never appeared. `help up` and the skill's
  reference say so: an `--allow` port is for reaching that host port from the box; serve on another
  ([#286](https://github.com/diogochaves/omabox/issues/286)).

### Changed

- **`omabox help CMD` is short**: the command's lines and its options, one line each (30 lines at
  most; `help up` 2 kB where it was 19 kB), ending with `more: omabox help CMD --long`, which
  prints the whole text as before: what each option does, defaults, limits. `omabox CMD --help` is
  the short form too. `omabox help` lists every command's lines (11 kB); `omabox help --long` is
  all of it, as `omabox help` was (60 kB)
  ([#269](https://github.com/diogochaves/omabox/issues/269)).
- `config --json` gives its keys in snake_case (`bar_icon`, `shot_fit`, `gpu_now`), as every other
  `--json` does; the bar widget reads them. `windows --json` is one line, as the others are.
- `omabox help CMD` names every option the command takes, aliases too: `--box`, `--output`,
  `--follow`, `--detach`, `-l`, `-w` and `--active` where they go, `scroll --no-raise`.
- **Exit codes mean one thing in every command**, in one table: `omabox help exit-codes` and the
  skill's reference ([#273](https://github.com/diogochaves/omabox/issues/273)). Called wrong (an
  unknown option or command, a value missing or not of its form, a word too many or too few) is
  exit **2** everywhere, where most commands gave 1; 1 stays "it ran and failed", 124 "not in
  time". Each such refusal names the nearest option, subcommand or command when one is close
  (`shot: unknown option --widnow (did you mean --window?)`), the form a missing value takes
  (`-g needs a value: -g "X,Y WxH"`), and `omabox help CMD`. A script that tested for 1 after a
  bad call should test for non-zero, or 2.
- **`omabox run` exits 125 for its own failures** (no box, a bad option, a throwaway that did not
  start, the box going down while the command ran, the broker out of reach from ai-jail), so they
  are never read as the command's status, which passes through as before (126 and 127: the command
  could not run, or was not found, in the box).
- Refusals that did not say what to do now do: a bad box name says what one is; a box's name where
  `windows`, `wait`, `record` and others take no word says it goes with `-b`; `click`, `drag` and
  `scroll` list what goes where a word was not understood; `keys` with nothing to send gives
  examples; `config`, `monitor remove`, `guard` and `events` say what goes there; a window that
  will not take focus is named, with the way round; `mode`, `gdb`, `peek --focus` and
  `restart-shell` say what to look at next; messages that lacked their command's name have it.
- `keys` refuses an unknown `--option` (exit 2) where it handed it to the keyboard tool (`--hold`
  there never returned).
- **One duration grammar for every option** ([#273](https://github.com/diogochaves/omabox/issues/273)):
  `300ms`, `2s`, `1.5m` and now `1h`; a bare number is seconds. `gpu`, `cpu` and `audio` take
  their length as one (`omabox gpu 500ms`, `cpu 1m --settle 2s`), where they took plain numbers
  only, and so does `$OMABOX_READY_TIMEOUT`.
- `--active` (`--window active`) goes with `keys`, `click`, `scroll`, `pointer`, `drag` and
  `wait` too; `check run`, `check point` and `check diff` take `--output` beside `-o`;
  `events --grep -i RE` ignores case, as `log --grep -i RE` does; `check point` refuses a bad
  `--timeout` before the scenario gets there.
- **`omabox log shell` lines carry their time**, to the millisecond (`2026-10-20 14:03:07.512
  WARN qml: ...`): the box's shell runs with Quickshell's `--log-times`, and the launcher's
  `logger -t omarchy-shell` lines have the same stamp. Timing what a shell plugin does (a retry's
  backoff) no longer takes `quickshell log --log-times` by hand; `--grep` and `-f` work as before
  ([#276](https://github.com/diogochaves/omabox/issues/276)).
- `record start`, `stop`, `status` and `sheet` refuse `--hold` (exit 2), which they ignored: it
  goes with `-- ACTION` or `mark`.
- `omabox help tree --long` and the skill's reference say what an egui/winit app needs for a tree
  on at-spi2-core 2.61 and later (Arch's now): accesskit_unix 0.22+ (eframe 0.37+). An older one
  waits only for a property those versions dropped, so it never joins the accessibility bus, and
  nothing `tree` sets helps; they no longer say `tree` turns it on
  ([#282](https://github.com/diogochaves/omabox/issues/282)).
- `test/run.sh` prints a long failure's first 100 and last 200 characters, where it printed its
  first 300 and lost the reason at the end, and keeps the newest 10 runs with a failure besides the
  newest 5 that passed: runs that pass no longer prune a failed run's evidence
  ([#285](https://github.com/diogochaves/omabox/issues/285)).
- **`omabox run -d` says a command that ended at once** (in its first 0.3 s, leaving nothing
  running) instead of "started": its exit status and its log's last lines, and it exits with that
  status (0 stays 0, said; with `-q`, not said). A server on a port already taken was "started" and
  never seen again. A job still running after 0.3 s is "started" as before; `--wait` keeps its own
  answer ([#286](https://github.com/diogochaves/omabox/issues/286)).

### Fixed

- A jailed agent's `shot --monitor NAME` took NAME for the output file, and the broker refused it
  ([#284](https://github.com/diogochaves/omabox/issues/284)).
- A jailed agent's one-action `record -- ACTION` (and `--for`) gives `--show-input`, `--captions`
  and `--cut-idle` to its stop, where they belong; its start refused them.

### Deprecated

- `omabox wait cmd` still works, with a warning naming `wait until`; 1.0 refuses it.
- Each of these still works, with a warning naming what to write instead, and 1.0 refuses it
  ([#273](https://github.com/diogochaves/omabox/issues/273)):
  - `up --idle 45` and `OMABOX_IDLE=45`, a bare number read as minutes: write `45m`.
  - `keys -s 300` and `pointer -- sleep 300`, a bare number read as milliseconds: write `300ms`.
  - `up -i`: write `--interactive` (`-i` is ignore-case in `log` and `events`).
  - `save -f`: write `--force` (`-f` is follow in `log` and `events`).
  - `shot` and `calibrate` given two files: the last was taken without a word; name one.
  - A box name given with characters a box name cannot have, or past 40 of them (`-b "my box"`):
    it was written to fit without a word (`my-box`), `up` aside; write the name that fits.
  - `keys --delay MS`, the keyboard tool's own time between keys, read only as the first word and
    never documented: for a pause, `-s DURATION`.
- With `--window`, every coordinate is the window's own (`click`'s X Y, `shot -g`, `check point`),
  except the regions `wait still|change --window` and `--wait` take beside it (`--ignore`, `-g`):
  those are still the screen's, now with a warning, and 1.0 takes them in the window's own. A script
  that wants the screen's watches with `-g` (the window's place) instead of `--window`.
- Fields that 1.0 drops, each with its successor beside it now: `config --json`'s kebab-case keys
  (`bar-icon`, `confirm-close-available`, `gpu-now`...), `ls --json`'s `allow` (a comma string; use
  `allowed`), `ports --json`'s `address` (use `addresses`).

## 0.8.0 — 2026-10-20

Visual checks: `omabox check` compares an app's or a plugin's look with a baseline, in an `up
--clean` box where only what is tested moves. `up --quickshell PATH` runs the box's shell on a
Quickshell build of yours, your fonts are in every box, and `click --window` says when a toast or
another layer covers the point it aims at. A config error no longer hangs a box, `reload` says when
Hyprland stopped answering, `record stop` no longer waits forever on a stuck ffmpeg, `tree` puts
what is inside a Qt Quick dialog where it is drawn, and `down` names your session's box when the
directory's name has none.

### Added

- **Visual checks: `omabox check`.** An app's or a plugin's look compared with a baseline, so
  nobody has to look at every screen. A scenario (a script of yours that drives the box and calls
  `omabox check point ID` where a shot should match) runs in a fresh clean box; `check run
  --approve -- SCENARIO` runs it three times and keeps what most runs agree on as the baseline,
  saying what was not the same from one run to the next (and leaving that out from then on); `check
  run -- SCENARIO` then says, for each checkpoint, same or changed: each region that changed, marked
  on a copy of the shot, and, for an app with an accessibility tree, which element moved, resized,
  changed its text or state, appeared or vanished (`moved -6,+0 button "Save"`), and one report
  image of every change, each cropped from the baseline beside the new shot and labelled, a fifth
  of the image tokens of looking at each changed shot or less. Shots are compared exactly, as users
  see them, leaving out only specks: stray parts smaller than what that checkpoint's approve runs
  differed by (twice their largest, 16 px at least; Qt Quick's text varies by a few pixels a glyph
  from one start of an app to the next), and under 8 px where the runs agreed to the pixel (the bar,
  most apps), so a 2 px spacing change in a bar widget or a vanished sort arrow is caught, and a
  colour a few levels off too; `same` says what it left out. `--approve` also writes one image of
  the whole baseline, what is left out marked, to look at before keeping it (what most runs showed
  is kept, a wrong screen too). `check point --window SEL -g "X,Y WxH"` checks a part of a window,
  in its coordinates, with the tree of that part. The last line counts same, changed, new and
  missing checkpoints, each run says how long its box took to start, and a check with no baseline
  exits 4; one called wrongly or that cannot run (an unknown option, a missing file, no box, no
  magick) exits 2, never 1, its "changed". Checkpoints are shot full size whatever your `shot-fit`,
  so a baseline is the same image on every machine, and `--ignore "X,Y WxH"` is in `-g`'s
  coordinates: the window's with `--window`, else the screen's. Each checkpoint is searched for holes too: the clean wallpaper showing through inside a
  window, the bar or a popup (a transparent part, a gap, a surface that did not draw), not around
  them or at rounded corners; `--approve` says each, and a check fails on any the baseline lacks.
  `check diff A.png B.png` compares two shots of yours the same way (`--report` too).
- **`up --clean`: a desktop where only what is tested moves.** Omarchy's own bar on tokyo-night, a
  solid `#ff00ff` wallpaper (any of it inside a window or the bar is a hole), the bar's clock frozen
  at "Friday 12:00" by its format (in its place, at its width; nothing is preloaded into the box's
  processes, which keep the real clock: seed an app's dates relative to now, `--ignore` a time it
  shows), English (en_US.UTF-8, or C.UTF-8) in UTC for the whole session whatever your locale and
  timezone (a Portuguese LC_TIME made an app's dates "Há 9 meses"), no pointer, no network, none of
  your fonts and no animations (over reloads too). `--keep
  animations,bar,clock,fonts,locale,pointer,wallpaper` takes any of them back, for a test of Hyprland or the shell that needs them; `--theme` and `--net connected`
  choose their own. `run` takes it for a throwaway box too.
- **`up --quickshell PATH`: the box's shell on a Quickshell build of yours** (and `run --quickshell
  PATH` for a throwaway), for a Quickshell fix your installed package does not have yet, such as
  0.3.2's accessibility tree. The box's shell, `restart-shell`, Omarchy's own restart and anything
  calling `quickshell`/`qs` in the box run the build; its folder is mounted read-only. Quickshell
  uses Qt's private API, so a build against another Qt than the installed one is refused (naming
  both versions), as is one needing a library the box lacks. `ls`, `ls --json`, `windows` and
  `save` name it. Every box's `ls --json` now has `quickshell_version`; it is the last release's
  number even for a build of a newer commit, so it is no proof that a fix is in.
- **Your fonts are in every box.** `~/.local/share/fonts` and `~/.fonts` are mounted read-only at
  the same place in the box HOME, so a theme's or a plugin's own faces draw as on your desktop:
  without them the box drew them in a fallback family, silently, and shots looked plausible but
  wrong. `up` says it; `ls --json` has `desk_fonts`. `--no-seed fonts` leaves them out; an `up
  --clean` box has none (Omarchy's look), `--keep fonts` brings them. A box HOME with its own folder
  there (a `--from` save's, a `--seed` into it) keeps it, said, and a link in them that leads out of
  them is said too: it leads nowhere in the box.

### Fixed

- **`click --window` over a notification toast says so.** A layer surface (a notification toast, a
  panel, the bar over a float) over the point a `click`, `scroll`, `drag` or `pointer` `--window`
  aims at takes the input there, and nothing said it: the click went to a toast and the app seemed
  flaky. Now it is said on stderr, naming the layer, and `--no-raise` refuses (raising the window
  would not help); `windows` lists the layers over windows under its table, and `--json` has each
  window's `layers`. Only a layer's rectangle is known, not where it takes input: while the Omarchy
  shell shows a toast, its full-screen layer is named over every point. `omabox wait layer
  omarchy-notifications --gone` waits toasts out.

- **A config error no longer hangs a box.** Under load, `hyprctl reload` in a box whose config had
  an error could freeze its Hyprland for good while it drew the red "Your config has errors" bar (a
  Hyprland deadlock in that bar's text). A box now draws no such bar, even when your
  `looknfeel.lua` asks for it; `up`, `reload` and `hyprctl reload` still print the errors, and
  `omabox hyprctl configerrors` lists them.
- **`reload` and `hyprctl reload` say when the box's Hyprland stopped answering after the reload.**
  They printed nothing more when Hyprland answered the reload and then hung, which read as a clean
  reload. Now they say it did not answer (with `omabox gdb` and `omabox down` to go on) and exit 1;
  so does `up`, which leaves the box up.
- **`logger` reaches the box's journal by name.** 0.7.0 said `logger --journald` lands in `omabox
  log journal`, but in a box `logger` is omabox's own stand-in, which wrote `~/logger.log`, so the
  journal stayed empty unless you typed `/usr/bin/logger`. Now `logger --journald` and a plain
  `logger [-t TAG] MESSAGE` (or its stdin's lines) go to the journal, as on your desktop; `logger -t
  omarchy-shell`, the shell launcher's, still goes to `omabox log shell`. `systemd-cat` by its bare
  name still writes `~/IDENTIFIER.log` (the box's shell relies on it): use `/usr/bin/systemd-cat`
  for the journal, as the help now says.
- **`up` says when the box's bar is your desk's, not Omarchy's.** A box copies your bar's layout
  and `shell.toml` (its sizes and fonts), and `--theme` leaves both as they are, so a shot or a
  measured icon size taken "on a stock theme" came out of your bar without a word. Now `up` says
  "seeded the bar from your desk: its shell.json layout and shell.toml [font], [bar] (--stock-bar
  starts from Omarchy's default)" when they differ from Omarchy's (names only), and the skill's row
  for theme-dependent results says `--theme NAME --stock-bar`. `--stock-bar` from a save now drops
  the save's `shell.toml` too.
- **`run` says when the command runs in the box HOME because the box lacks your current dir.**
  Outside a repo a throwaway `run` mounts nothing of the current dir, so `omabox run -- python3
  tests/x.py` from a scratch copy failed with "can't open file '/home/sbx/tests/x.py'", which read as
  a wrong path. When a word of the command (or of an `sh -c` script) is a path in your current dir
  and the box does not have that dir, `run` now says so first, with the mount that brings it in
  (`run --overlay DIR`, or `--ro-bind DIR`; for a box that is up, `down`, then `up` with it). A plain
  `run -- app` says nothing.
- **`record stop` no longer waits forever on a stuck ffmpeg.** ffmpeg 9.0.1 now and then deadlocks
  (about 1 run in 100 of the same encode), and `record stop` (or `record sheet`) then hung. Each
  ffmpeg and ffprobe step a recording runs now has a time limit, 60 s and 5 s more for each second
  of 1080p at 30 fps it recorded (so a long recording still has the time to encode); one that runs
  out is killed and run once more, and a second time `stop` says so and fails, keeping the raw
  recording in the box as its other failures do. `omabox audio`'s ffmpeg is bounded too.
- **`tree` puts what is inside a Qt Quick dialog where it is drawn.** A Qt Quick popup with the
  dialog role (a settings or add sheet) read `@0,0`, and everything in it relative to the sheet, not
  the window (Qt measures from it), so a click at a row's middle landed on what was behind the sheet,
  and `check point --window SEL -g` on a sheet compared the elements behind it instead of its own.
- **`check`'s `--ignore` holds for the tree too.** A region left out of a checkpoint (a time the app
  shows) still changed its tree, so `--approve` saw every run differ and named the wrong cause for an
  app whose layout moved in one start of three, and a check a minute later read changed. An element
  wholly inside an `--ignore` region is now left out of the tree's comparison and the report; an
  `unstable` tree line says the element's box, so the region can be made to hold it.
- **`baseline.png` stays readable with many checkpoints.** It fitted every checkpoint into one image,
  so 28 of them came out 40-70 px wide each. Each shot now keeps a size you can read a screen at
  (about 400x225 for a window), and what does not fit one look goes on more pages, `baseline-2.png`
  and on, all named when `--approve` ends.
- **One change seen in many checkpoints is said once.** A margin that moved the same rows in 17
  checkpoints of one sheet listed its regions and tree lines 17 times, and the report showed the same
  card until it ran out of room. A checkpoint whose change an earlier one had (the same tree changes
  and no other pixels; without a tree, the same regions) is now one line, `changed  ID: as FIRST`,
  still counted as changed (`18 changed (16 as another)`), and the report names it on the first one's
  card.
- **`tree` prints no warning on every call with at-spi2-core 2.61 or later.** That version dropped
  `org.a11y.Status.ScreenReaderEnabled`, and each `tree` said it could not set it, a line that broke
  `--find`'s one-line answer and `--json` read with its errors. `tree` now leaves it alone where it
  is gone and says why only when an app is not on the accessibility bus: an egui/winit app on
  AccessKit before accesskit_unix 0.22 waits for that property, so it has no tree there. libatspi's
  warning about such an app's missing cache, which `tree` drops, is dropped under libatspi's new log
  name too.
- **A plugin that loaded is no longer said to have a warning on Quickshell 0.3.2.** That version
  warns about every plugin folder outside the shell's config folder, as all of Omarchy's are, and
  `up` and `restart-shell` printed it as each plugin's own warning ("plugin ID loaded, with a
  warning in the shell log: Module path ... is outside of the config folder"). That message is left
  out now; any other line naming the plugin still shows.
- **Omarchy's idle-spawn test passes in a box.** The box's stand-in for the plugin registry's
  `inotifywait` started a `sleep 5` every 5 s for as long as the shell ran, so Omarchy's own "an
  idle shell starts no processes" test failed in every box (`6 sleep 5`). It now waits on its
  stdin, which the shell holds and never writes, and starts nothing; it still ends with the shell.
- **`down` removes a box's HOME even when an app in the box left a read-only folder in it.** The
  HOME (`~/.cache/omabox/BOX`) stayed behind, `down` printed only rm's "Permission denied", and the
  next box under that name started with its leftovers. A HOME that still cannot be removed is now
  said on stderr, by `down` and by the clean-up at each `up`.
- **`run -d --replace` with other arguments names the job it leaves running.** `--replace` stops
  only the job started with the same command and arguments, so relaunching `./build/app --demo
  table` after `./build/app --demo details` left both running, while the note said "no earlier job
  of this command". It now says which job of that program still runs and how to deal with it:
  `--replace: no earlier job with these arguments; ./build/app (pid 115, --demo details) still runs:
  stop it, or --replace with its arguments`. The skill's line says "the same command and arguments".
- **`omabox down` names your session's box when the directory's name has none.** A box is named
  after the directory a command runs in, so a box started in a scratch folder and a `down` run later
  in a worktree said only "no box '…'" and exited 0, leaving the box up. When your session has boxes
  up under other names, `down` now names each, where it was started and the command that takes it
  down (`this session has 'default-…' (started in ~/…): omabox down -b default-…`), and exits 1.

## 0.7.0 — 2026-10-16

Hold keys across commands, a journal in every box, CPU per thread, and an opt-in skill for
reporting what omabox got wrong. Print no longer kills a box on NVIDIA, `tree` reads egui apps, a
box loads your Hyprland bindings and input settings, and a crash says it crashed, with the signal.
A box refuses the coding agents' and the browsers' own stores, as it does other secrets. Includes
0.6.2's security fix. The guard's hooks changed and now say when an update changes them: run
`omabox guard on` (or `omabox setup`) once.

### Added

- **`keys down:KEY` and `keys up:KEY` hold a key down across other commands.** `keys` only tapped,
  so a bind on a key's release, or anything that happens while a key is held, could not be tested:
  now `omabox keys down:XF86Tools`, then `omabox pointer move …`, then `omabox keys up:XF86Tools`
  fires the press bind, then the release bind, as a held key does. A held key joins the others as on
  a real keyboard (`down:super`, then `keys a` is SUPER+A; `down:shift` types capitals), and a held
  letter repeats in the app until let go. Pressing a held key again, or letting go of one that is not
  held, is an error, before any key of that call is sent; anything still held goes with the box, and
  a key whose holder was killed outright is let go, once, by the next `keys`.

- **A box has a journal: `omabox log journal`.** A program that logs only to the journal failed in a
  box: a test harness that starts its own accessibility bus from a cleaned environment got
  "at-spi-bus-launcher exited with 1", because the dbus-broker it launches exits when it cannot
  reach `/run/systemd/journal/socket`. Every box now has its own journal sockets there (the native
  one and the stdout stream; never your host's), and what comes in goes to `omabox log journal`, one
  line per message with the sender's name and pid: dbus-broker, `logger --journald`, a `--systemd`
  box's units' output. The log keeps at most 4 MB, then starts again (the one before as
  `journal.1.log`). Still no journald: `journalctl` reads nothing in a box.

- **`omabox-feedback`, an opt-in skill for reporting what omabox got wrong.** Off unless you run
  `omabox setup --feedback-skill` (`--no-feedback-skill` takes it out; a plain `omabox setup` never
  adds it). Then `/omabox-feedback` has your agent look back through the session (in Claude Code,
  every subagent's transcript too) for omabox failures, refusals, workarounds, missing commands and
  misleading docs, check them against the issues, and file them on your yes, after a short list you
  can ask to see in full or change. Your paths, names, hosts, tokens, projects and the session's
  content are taken out of every draft first; a safety problem is never filed, only pointed to
  SECURITY.md. It runs only when you ask; `/omabox-feedback auto` files without the question.
- **`--window` takes a hyphen-separated part of the class.** `--window portal` (or `gtk`) finds a
  window of class `xdg-desktop-portal-gtk` when nothing matches the word as a whole class, a last
  dotted part or part of a title; those still win, and a word matching several windows is still
  refused with each one listed.
- **`up` says when a plugin under test gets your desktop's settings, and `--no-seed extensions`
  starts without them.** A box gets a copy of your `~/.config/omarchy/extensions`, where shell
  plugins keep their settings (an on/off switch for their key binds, say). A `--plugin` whose switch
  was off on the desktop bound nothing in the box, and the test failed with only a timeout. Now `up`
  prints "seeded extensions/NAME.json from your desk: plugin ID reads it" for each such file, and
  `--no-seed extensions` gives the box a new Omarchy user's `extensions` instead. The skill now lists
  everything `up` copies from your desktop.
- **`up` and `run` say when a path in the repo links out of it, to what the box does not have.** A
  build cache that turns `target/` into a link to `~/.cache/…` left it dangling in the box (your HOME
  is not mounted), and `run -- target/debug/app` said only "No such file or directory". Now `up` names
  each such link at the top of the repo, and `run` each argument that goes through one, with the
  `--ro-bind` that mounts its target when that is a cache, outside your HOME or in no hidden folder of
  it (a repo's link may lead anywhere: elsewhere no mount is offered).
- **A box refuses the coding agents' and the browsers' own stores**, as it does the other secret
  stores: `~/.claude`, `~/.codex`, OpenCode's, pi's, Hermes' and Gemini's, the browser profiles
  (`~/.mozilla`, Chromium, Chrome, Brave, Vivaldi, Edge) and `~/.pki`, whether by `--ro-bind`,
  `--seed`, `--overlay` or a plugin.
- **`cpu --threads`: CPU per thread.** With `--app NAME` or `--pid PID`, each of the app's threads
  is listed under it by name, over the same window: a Qt Quick app's main thread apart from its
  `QSGRenderThread`, each thread of a pool on its own row. `--json` gives them as
  `processes[].threads[]` (`tid` as the box numbers it, `host_tid`, `name`, `cpu`). Without `--app`
  or `--pid` it is refused: every process's threads would bury the app's.

- **The guard's hooks say when an omabox update changed them.** What `omabox guard on` writes into
  Claude Code's and Codex's settings changes now and then, and the old hook kept working, so nobody
  was told: only `omabox guard` read it as outdated. Now each hook carries a stamp, and at session
  start, when its omabox ships another, it adds one line to its note: "this hook is outdated (omabox
  changed it): tell the user to run omabox guard on to renew it". This version changes both hooks
  itself, so run `omabox guard on` (or `omabox setup`) once after updating: the last time a change to
  them goes unannounced.

### Fixed

- **`omabox tree` reads egui and other winit (AccessKit) apps.** An egui app on eframe 0.36 or older
  never joined the box's accessibility bus: its AccessKit waits for a screen reader
  (`ScreenReaderEnabled`), and `tree` only turned on what Qt waits for. `tree` now sets both, and
  libatspi's "Unknown object '/org/a11y/atspi/cache'" warning, printed after every such app's tree,
  is gone.
- **Print (Omarchy's screenshot) no longer kills a box on NVIDIA.** The screenshot turns hardware
  cursors on while it runs, and Hyprland then wrote the cursor into a buffer NVIDIA cannot map: the
  box's Hyprland crashed at the next cursor change (the selection going away, a pointer move). A box
  now draws hardware cursors on the GPU; nothing changes on other GPUs.
- **A box loads `~/.config/hypr/bindings.lua`, `input.lua` and `looknfeel.lua` from its HOME**, as
  Omarchy does. An edit there, then `omabox hyprctl reload`, did nothing: a box never loaded them, so
  a plugin's "add this line to `bindings.lua`" (or its own Set up button) bound nothing, and the
  reload still answered `ok`. A new box's are Omarchy's comment-only files, so nothing changes until
  you write to them. `monitors.lua` and `autostart.lua` stay unloaded: the box's screen is the one
  `--size`, `--monitor` and `mode` give it, and nothing autostarts. A file with an error does not
  stop the rest of the config loading, and `up`, `reload` and `hyprctl reload` now print the
  config's errors (what the red bar at the top of the box's screen says) instead of answering only
  `ok`. A box started before this update loads them after `omabox reload`.

- **`run -- wl-copy TEXT` returns.** A command that left a process running (`wl-copy`'s server, a
  `daemon &`) kept `run`'s output open, so `$(omabox run -- wl-copy TEXT)`, or a run whose output went
  to a pipe, waited until that process ended, and every `run` writing to a file paid a second for it.
  Now `run` returns as soon as its command exits, with its status and all of its output; what the
  process it left writes after that is dropped (that process keeps running). For a process you want
  to keep the output of, use `run -d` and its log.
- **A call that crashes the box's Hyprland says it crashed, with the signal.** `omabox lua` (and
  `hyprctl`, `windows`, `shot` and the rest) said "its Hyprland did not answer (hung?)" when Hyprland
  had just segfaulted. Now: "went down: its Hyprland crashed (SIGSEGV)", with how to get a backtrace
  (`omabox gdb --watch` before the call, in a new box: boxes keep no core dumps), or where it is
  when one was watching (`omabox log gdb --crash`). A later call to that box says it too.
- **`omabox log gdb` puts the thread a crash hit first.** After `gdb --watch` caught a fatal
  signal, every thread's backtrace followed it with Hyprland's main thread last, after its worker
  threads. The thread the signal hit now comes right under the signal line, then every thread; `omabox
  log gdb --crash` prints only that thread's backtrace for each crash.
- **`shot -g` past the window or the screen is cut to it.** `shot --window SEL -g` a few pixels past
  the window was refused ("not inside window"), and `-g` past the screen gave an image padded with
  transparent pixels. Both now take the part inside and say so on stderr, by edge (`-g clipped to
  1380,40 474x330 of window …: 6 px past the right edge`), exit 0; only a region with nothing
  inside is refused.

- **`omabox ls --json` has the Hyprland version of every box.** `hyprland_version` was null for a
  box on the installed Hyprland, the usual one; it was recorded only with `up --hyprland`. Now it is
  the first line of the box's own `hyprctl version` for each box `up` starts. The skill names the
  keys to report from (`omarchy_version`, `hyprland_version`).
- **`omabox ls` refuses arguments it does not take.** `ls -b NAME --json` printed the table and
  exited 0, as did `ls` with any unknown flag. Now `-b` after `ls` says "ls takes no -b", as before
  it, and anything else but `--json` is an unknown argument; both exit 2. `omabox saves` too:
  `saves --json --bogus` printed the JSON and exited 0. And `omabox --version` (`version`, `-V`):
  `version foo` printed the version and exited 0.
- **`omabox tree` no longer prints libatspi's warnings after a tree it read.** A warning about
  another app on the box's accessibility bus came out as a stray `omabox: tree:` line; now they show
  only when `tree` fails.
- **`omabox ls` no longer calls a box whose Hyprland just crashed `hung`.** In the moment before the
  box goes down it says `crashed` (or `going`), in `ls --json`'s `state` too. An interactive box's
  crash now names its signal at once, as a headless box's does.
- **The skill shows `wait change` again**, for an app that redraws later by itself (a sync, a
  timer): `omabox wait change --window APP`, then `wait still`. Without it agents slept with
  `wait cmd -- false`. `omabox help wait` says what `change` waits for.
- **The guard no longer piles its line into Claude Code's session environment.** Its hook added the
  line again on every resume and compaction, so a long session sourced it many times before each
  command. It is written once now, an older omabox's replaced. `omabox guard` reads the hook as
  outdated: `omabox guard on` renews it.

## 0.6.2 — 2026-10-16

A security fix over 0.6.1, and nothing else. A process in a box could write into what omabox printed
of nsenter's own messages on a call into the box (any amount, control characters included), and
reach files the caller of `omabox gdb` or `restart-shell` had open above fd 2 through omabox's own
steps in the box. Update.

### Fixed

- **nsenter's own messages are read through a bounded pipe and printed only when they look like
  nsenter's.** What nsenter (and the shell it starts in the box) said before a command's own stderr
  took over was held in a temporary file and printed whole; it is now held in a pipe, read up to
  4 KiB, and only nsenter's own lines, without control characters, are printed; anything else is
  dropped and counted. `gdb`'s and `restart-shell`'s own steps in a box now get only the files they
  are meant to have, as `run`'s commands do, not every one omabox had open.

## 0.6.1 — 2026-10-14

Security fixes, and a fix pass over 0.6.0. A process in a box could reach the host files you gave
`omabox run` as stdin, stdout or stderr, your terminal, and other files the caller had open,
through the box's own view of `/proc`; omabox's own helpers in a box ran from the box's PATH; and
a jailed agent's `shot --to-fd` took its own `/proc` files. Update. Also `omabox record` for agents
inside ai-jail, and four fixes from a review of 0.6.0's new features.

### Added

- **Videos people can follow: `record stop --show-input`, `--captions`, `--cut-idle`, `--glide`.**
  `--show-input` draws what omabox's clicks, pointer moves, drags and keys did into the video, as
  `peek` shows them, at the times they happened: a ring over the pointer, a ripple from each click,
  key captions at the bottom (a `--pass` as `*`). `--captions` puts the `record mark` texts at the
  top. `--cut-idle [1s]` cuts every still stretch (no change on screen, no input, no mark, no sound)
  down to that, and moves the marks and captions with it. `record start --glide 600ms` (or `--glide`
  on `click`, `pointer`, `drag`) makes the pointer travel there in that time instead of jumping, while
  agents' clicks stay instant otherwise (#176).

- **`omabox record` inside ai-jail.** A jailed agent's `record start -o demo.mp4`, `mark`, `stop`,
  `record -- ACTION` and `record sheet` work as outside: the video, its marks, captions and contact
  sheet land in the jail's project, written there by the agent's own `omabox`; the broker writes
  and reads them only through the files it was handed, never at a path the jail names (#224). A
  video is at most 16 GiB (an hour of 4K): `record stop` says so and keeps a larger one in the box.

### Fixed

- `record --no-pointer -- ACTION` ended by Ctrl-C while the action ran showed the pointer again
  although the recording went on; it stays hidden until `record stop`, as a plain `start`'s does.
- `--show-input` drew the pointer's ring 40 ms early for each scroll or drag pause in a line.
- `up --desk-shell` kept a plugin's config out of the box when a setting's name only contained a
  word like token or password (`"maxTokens": 4`); only a key of that name with a value is a secret.
- `omabox tree --find` paths lost an ancestor past 64 printed levels.
- **What omabox runs in a box for itself is the system's.** Its own steps there (recording, the
  clipboard, `up`'s checks) run the box's `/usr/bin` tools by their paths, not what the box's own
  PATH would pick, and what omabox reads back from a box is bounded on its side. A command in a box
  (`omabox run`) gets stdin, stdout and stderr, and no other file the caller has open.
- **A box command's stdin, stdout and stderr are never your files.** They reach the box as pipes
  held on the host (a terminal of its own when you run a command from one), so no process in the
  box can open them again through `/proc` and read or write a host file you redirected `omabox run`
  to, or your terminal. Since 0.1.0 it could, while the command ran. A command run from a terminal
  with its output elsewhere (`omabox run -- cmd > log`, `| less`) no longer reads the terminal.

## 0.6.0 — 2026-10-14

Agents can read a window as text (`omabox tree`), check how their model reads click points
(`omabox calibrate`), and make videos with sound, marks and every monitor (`up --audio`, `record
mark`, `record --monitor all`, `--no-pointer`). A box can mirror your whole shell (`up
--desk-shell`), `ls` names boxes nobody will take down (`down --orphans`), and fast `shot --burst`es
no longer stall what they record. Fixes for scaled and turned screens, video colours, and the Codex
guard. Packages: two new tools, `omabox-burst` (libpng) and `omabox-tree` (at-spi2-core, glib2).

### Added

- **Text instead of a shot: `omabox tree`.** A window's accessibility tree as compact text: each
  control's role, name, text, value and state (checked, focused, selected...) with its bounds in the
  coordinates `click --window` takes. Ask first: `omabox tree --find 'dark mode'` prints the one
  line that answers "is Dark mode checked?" (~17 tokens against a shot's ~1.5k), and the middle of
  its bounds is where to click. For GTK and Qt apps (`tree` turns Qt's tree on), and Chromium or
  Electron started with `--force-renderer-accessibility`; a terminal or the Omarchy shell says "no
  accessibility tree" (#178).
- **`omabox calibrate`: does this model need `--fit` to click right?** It draws a test card the size
  of a full shot of the box, six lettered crosses at random points; the agent reads it as it reads a
  shot and answers where it sees them (`omabox calibrate --answer "A X,Y B X,Y ..."`). omabox fits the
  readings and says whether full-size shots read 1:1, else the `--fit N` whose shots, with `click
  --in`, land within a few pixels, and the `omabox config shot-fit N` to suggest to you (it never sets
  it), or that no one scale fits (read again). For any model and harness, without knowing either
  (#188).
- **Your desk's whole shell in a box: `omabox up --desk-shell`.** Every plugin in
  `~/.config/omarchy/plugins` (read-only, as `--plugin` mounts one; a `--plugin` of the same id wins,
  for your working copy), your `shell.json` as it is (only idle held off), and the other files in
  `~/.config/omarchy` your plugins read, such as a plugin's JSON or a folder of profiles, copied into
  the box. Never `api-keys.env` nor anything named or holding a key, token, secret or password,
  your hooks, a git dir or a backup; regular files only, with a size cap, and a link only to a file
  inside the folder. `up` lists what went in and what did not, and why (`ls --json`: `desk_shell`),
  so a widget can be checked against the bar you really have (#206).
- **Sound in a box, and in its videos.** `omabox up --audio` gives a box its own PipeWire (Pulse
  apps too) with a speaker nobody hears as its only output and a silent microphone: an app's sounds
  play, and never reach your speakers or your audio server. `omabox audio 3` listens for three
  seconds and says whether the box made a sound, when and how loud (`--json` for every 100 ms), so
  an agent can check a notification sound or a player without hearing it. `omabox record start
  --audio` puts the sound in the video (AAC), in step with the picture to about 15 ms, with
  `--monitor all` too (#226).
- **A video of every monitor at once.** `omabox record start --monitor all` (and `record --monitor
  all -- ACTION`) records a box's whole layout as one video, laid out as `omabox shot` takes the
  screen: each monitor at its place, a lower-scale or turned one as it is shown, the gaps black, the
  video the size of the shot. The monitors are kept in step by their own frame times, so something
  drawn on two of them at once shows in the same frame; marks and contact sheets work as for one
  monitor. A layout too big for H.264 is scaled down to fit, and said (#225).
- **Marks and contact sheets for `omabox record`.** `omabox record mark "scene 2"`, while a
  recording runs, notes the text at that moment in the video's own clock (milliseconds from its
  first frame, exact to a few ms), and `record stop` writes them beside the video: `demo.marks.tsv`
  and `demo.vtt`, captions any player loads or `ffmpeg -vf subtitles=demo.vtt` burns in. They also
  show where a script of omabox calls and sleeps drifts from its plan. `record stop --sheet` (or
  `omabox record sheet demo.mp4`) makes `demo.sheet.png`, a contact sheet of the video's frames with
  their times and the marks under them (`--frames N`, `--every 2s`, `--fit N`), so an agent can check
  a take without watching it (#176).
- **Shots and videos without the pointer.** `shot --no-pointer` and `record --no-pointer` leave the
  pointer out, for stills and videos meant for people: no arrow on the app, and none parked on
  something with a hover state. It is shown again afterwards, as it was, also when the shot or
  recording fails or is stopped (#228). `omabox pointer hide` (or `up --no-pointer`) hides it in a
  box until `omabox pointer show`, and it stays hidden over config reloads and theme switches, so a
  series of stills across themes needs it once. Hidden, the pointer still moves, clicks and gives
  focus as before.
- **`ls` tells a box nobody will take down.** A headless box at `--idle 0` with no agent session to
  go with has nothing to end it, and when the script or agent that started it was gone it stayed up
  for good, listed like any box in use (#220). `up` now records what started a box; `ls` says
  `orphan` under IDLE for such a box once that is gone (`ls --json`: `orphan`, and `starter`), the bar
  widget says it on the box's row, and `omabox down --orphans` takes those down, naming each. Nothing
  takes one down by itself, and a box you start at a terminal is never one. `up --idle 0` says, to a
  caller that is not a terminal, that nothing will take the box down but `omabox down`.
- **Addresses of its own for an isolated box.** `up --net isolated --addr 203.0.113.10 --addr
  203.0.113.11` puts those addresses on the box's loopback, for apps that judge their network by
  where a peer comes from: a BitTorrent client reads "firewalled" until a peer connects from a
  non-local address, and in an isolated box every peer was on 127.0.0.1. A server on one sees a
  client bound to another come from there. Nothing in the box could add one itself. Documentation
  ranges only (192.0.2.0/24, 198.51.100.0/24, 203.0.113.0/24, 2001:db8::/32), so they never stand for
  a real host; `--allow` forwards are unchanged. `ls` lists them under the box, `ls --json` as
  `addrs` (#229).

### Fixed

- **`omabox shot --burst` no longer holds up what it records.** Each frame was a grim of its own, and
  each grim four Hyprland events: a shell or widget that works on every event (as widgets do to refresh) was
  held up by a fast burst, so its timers and animations stalled in the very frames meant to show them.
  A burst is now one capture client in the box for all its frames, four events in all, so `--every 0`
  (back to back, ~15 ms a crop) shows an animation as it runs. Frames are the same images `omabox shot`
  takes. A box started before this update still takes a frame at a time until it is started again
  (#196).
- **`omabox record`'s colours.** Every video came out washed out: pure green as #0cea0d, white as
  #e8e8e8, black as #101010. wf-recorder wrote its frames' values in TV range (16-235) but marked them
  full range, and every player believed the mark. Videos now come out in the standard form players
  and browsers all read the same (H.264 4:2:0, limited range, BT.709, and marked so), a pure colour
  within 2 levels of the screen's; `--monitor all` and contact sheets alike. Videos made before keep
  their muted colours.
- **Turned (portrait) monitors.** A monitor turned by its transform (`hl.monitor({ ..., transform =
  1 })`) was taken at its unturned size: a 1280x720 one turned upright counted as 1280 wide and 720
  high. The screen's size was wrong (`shot` said 2560x1080 of a 2000x1280 layout), so `click`,
  `pointer move` and `pixel` were refused or landed elsewhere below its old height, and `shot
  --monitor` of it took the wrong part, partly black. Every monitor's size in the layout now follows
  its transform: `shot`, `shot --monitor`, `--fit`, `click --in`, `pointer`, `pixel` and an
  interactive box's windows on a turned host monitor.
- **A `run` killed while its throwaway box starts takes the box with it at once.** Killed outright
  (SIGKILL, a harness's timeout) before its box was ready, the box's `up` went on to the end, waiting
  for the bar, and the box went only once its reaper got the box's lock after that: seconds later
  under load. The `up` now notices its run is gone and ends the box itself (#222).
- **`omabox gpu` exits 0 when no process has GPU figures.** On a GPU whose driver keeps no
  per-process counters (a VM's virtio GPU) it printed its header and ended with 1, before saying
  "(no GPU time)". It says so now, and exits 0.
- **`shot --fit N` on a scaled screen.** It compared N with the layout's size, not the image's: at
  `--size 2560x1440,scale=2`, `--fit 2000` gave the full 2560x1440, and a window's shot came out at
  twice N. The longest side is N now on any screen, window, region or mix of scales.
- **`shot --window -g` and `pixel --window` on a scaled monitor.** They read the window's buffer
  pixels as its own coordinates: at scale 2, `-g "10,10 300x200"` took the window's 150x100 at 5,5,
  `click --in` that shot missed by the scale, and `pixel --window X Y` read X/2,Y/2. Both take the
  window's own coordinates now, as the help says.
- **The bar widget's mark keeps its size beside the box count.** On Omarchy with fitted bar icons
  (after 4.0.4) the count was scaled down with the mark, and the mark shrank from 12 px to about
  7 px as soon as two boxes were up. The count is drawn beside the mark now; on 4.0.4 the widget
  looks as it did, except that the mark no longer moves up a pixel when the count shows.
- **A bare "shot: grim failed" says how grim ended** when grim gives no reason of its own: an empty
  image, nothing in 10 s, or the status it ended with. A shot grim gives an empty image for, which
  happens now and then under load, is taken once more.
- **The Codex guard works with your own `shell_environment_policy.set`.** `guard on` refused a
  `~/.codex/config.toml` that already had one, and told you to add its keys by hand, after which
  `omabox guard` said `outdated` forever. It now adds its keys to your table between its markers, and
  `guard off` takes out only those. Keys you merged by hand read as on, and `guard on` marks them.
  Your own value for one of the guard's keys is never overwritten: `guard on` says which one.

## 0.5.5 — 2026-10-14

Sharp, high-resolution screenshots and videos of a box: a scale for the main screen (`--size
3840x2160,scale=2`) and a new `omabox record`. On NVIDIA, apps in a box now draw on the GPU instead of
in software, and `omabox gpu` gives per-process figures there.

### Added

- **A scale for the main screen**: `up --size 3840x2160,scale=2` and `omabox mode 3840x2160,scale=2`.
  The box lays out as 1920x1080, with the bar and apps at their usual size drawn in twice the pixels,
  so a `shot` is 3840x2160 and stays sharp when you zoom or crop it. Scale 1 to 4, as `--monitor`'s;
  coordinates stay the layout's, and `click --in` maps a shot's. Headless boxes only.
- **`omabox record`: a video of a box's screen.** `record start [-o FILE] [--monitor NAME] [--fps 30]`,
  then `record stop`, which prints the file: an H.264 MP4 at a steady frame rate, at the screen's
  own pixels (4K from a box at `--size 3840x2160,scale=2`). `record -o FILE -- ACTION` records one
  action (`keys super+space`, `click X Y`, ...). Needs wf-recorder and ffmpeg. Not yet for agents
  inside ai-jail (#224).
- **`omabox gpu` on NVIDIA.** NVIDIA's driver reports no per-process DRM counters, so `gpu` listed
  nothing there. It now takes the driver's own per-process sampling through `nvidia-smi pmon`, for
  the box's processes only: whole seconds, each process's share of the GPU as sampled once a second
  (`--json` has `source`).

### Fixed

- **Apps in a box on an NVIDIA GPU draw on the GPU** (#204). They fell back to Mesa's software
  renderer (llvmpipe): NVIDIA's Wayland EGL looks for the GPU's card node, which a box never has,
  and gave up without trying the render node the box does have. An NVIDIA box now has an empty
  read-only file at that path (never the device), and its apps and bar render on the GPU. Vulkan in
  an NVIDIA box is unchanged (`vulkaninfo` still crashes).

## 0.5.4 — 2026-10-13

A security fix for agents inside ai-jail driving boxes through the broker: update if you use
`omabox broker on`. A jailed agent's box now has its project even when the jail hides files in it.
Also new: back and forward mouse buttons, and `up`, `ls`, `gpu` and `cpu` say when a box's apps
render in software.

### Added

- **Back and forward mouse buttons** (#216). `click X Y back`, `forward` (also `side`, `extra`), in
  `drag` and `pointer -- click|down|up BTN` too: a mouse's thumb buttons, which apps take as back
  and forward.
- **A 0x0 output on NVIDIA is said** (#213). In a box on NVIDIA an output the app makes itself
  (`hyprctl output create headless`) comes up 0x0 with no error. `monitor list` and `shot` now say
  so, why, and which box to test it in instead (one on your AMD/Intel GPU, `OMABOX_RENDER_NODE`).
- **Apps rendering in software are said** (#204). In a box on NVIDIA, apps get Mesa's software
  renderer (llvmpipe), so their CPU and frame cost there is not the GPU's. `up` now says so once,
  with a box on your other GPU to use instead; `ls`, `gpu` and `cpu` show an `apps:` line, and
  `ls --json` a `client_render` record (from `eglinfo`, when mesa-utils is installed).

### Fixed

- **A jailed agent's box has its project even when the jail hides files in it** (#210). An agent in
  ai-jail whose project had a path the jail hides (an `ai-jail --mask`, or the project's own
  `.ai-jail` file, which ai-jail hides by default) got a box without its project: `run` started in
  the box HOME. Now the project is mounted with those paths hidden in the box as in the jail (empty),
  checked before the box starts. So are `--ro-bind` of such a folder and a git worktree's main `.git`
  with a hidden `config`. Plugins, themes, `--omarchy`, `--hyprland` and `--overlay` inside such a
  project are still refused, and so is `--seed` from one whose hidden paths sit below its folders.
  The check needs `/usr/bin/python3` (package `python`): without it the project stays out, as
  before, and `up` says why. If you replace a hidden file on the host while the jail runs, ai-jail
  stops hiding it, and `up` from that jail is refused until the jail restarts.
- **A frozen shell reads as `hung`, not `running`** (#209). A shell whose pid lived but which
  answered nothing (a crash whose handler hung, its bar left frozen with no report and no relaunch)
  was taken as healthy by `ls` and every command. Now `ls` (and `ls --json`'s `shell_state`) says
  `hung`, `shot`, `windows`, `keys`, `click`, `scroll`, `pixel` and `wait` warn, and `restart-shell` kills it at once
  and says so (it waited 10 s on it before).
- **No hidden X server in a box without `--xwayland`** (#211). The box's parent compositor kept a
  lazy Xwayland on `:0`: an X client that set `DISPLAY=:0` itself ran, but its window was on a screen
  nobody sees (`windows` never listed it, `wait window` timed out). Now there is no X server unless
  `up --xwayland`, so such a client fails with "unable to open display", and `--xwayland`'s
  `DISPLAY` is `:0` (it was `:1`).
- **The bar widget keeps the theme's colours on Qt 6.12.** Qt 6.12's QtQuick brings its own `Color`
  type, which shadows Omarchy's palette singleton, so the widget's `Color.foreground` and
  `Color.urgent` fallbacks no longer reached the theme. It reads `Commons.Color` now, as Omarchy's
  shell does since its b83d3df.
- **CUDA works in a box on an NVIDIA GPU** (#149). The box had the GPU's node and `/dev/nvidiactl`
  but not `/dev/nvidia-uvm`, which CUDA allocates through, so `cuInit` failed (999). It is bound now
  when the driver has made it. Wayland EGL and Vulkan in an NVIDIA box are unchanged (#204).
- **`run -d --wait` says when the command already exited** (#215). A command that ended at once
  (say, on a file under `/tmp`, which a box does not mount) was reported as "started all the same"
  with 124, pointing at the screen. Now it says the command exited with status N, names any argument
  that is a host path the box does not have, shows its log's last lines, and exits with that status
  (124 still when it was 0).
- **`scroll --source finger` and `tilt` arrive as a touchpad and a tilt** (#214). Hyprland dropped
  the source omabox sent first in each frame, so a finger scroll reached apps as a wheel's small
  notches (no kinetic scrolling, Qt with no scroll phases) and fired a wheel bind per frame, and a
  tilt's first notch came as a wheel. It is sent last now. `help scroll` also says why a Qt Quick
  `WheelHandler` at its defaults ignores every wheel, a real mouse's too (a Qt bug), and what to set.

## 0.5.3 — 2026-10-10

Security fixes for agents inside ai-jail driving boxes through the broker: update if you use
`omabox broker on`. Also new: `omabox cpu`, `omabox path --run` and `omabox config shot-fit`.

### Added

- **`omabox path --run`: where a box's /run/user/$UID is on the host** (#208): `<dir>/run`, the
  box's `XDG_RUNTIME_DIR`, where an app's runtime state (a `status.json`, a socket) is read from the
  host. The host's own `/run/user/$UID` is your real session's: `omabox help path` and the agent skill
  now say so, after an agent read a desktop app's state there instead of the box's.
- **`omabox cpu`: CPU and memory of a box's processes** (#205), `gpu`'s twin. `omabox cpu
  [SECONDS] [--settle S] [--pid PID | --app NAME] [--json]` gives each process of the box (never the
  desktop's, which `top` and `pgrep` mix in), or one, its CPU over the window as % of one core, RSS
  and PSS, and a total. A process that starts or exits during the window is counted for what was
  seen of it, and says so. No more hand-written samplers of `/proc/PID/stat`, or a `sleep` before them.
- **`omabox config shot-fit N`: a default size for every shot** (#188). Some models read click
  points in the smaller image their API scales a big shot down to (Haiku 4.5: hundreds of pixels
  off on a 1920x1080 shot); whoever runs one sets `shot-fit 1456` once, and every `shot` given no
  `--fit` comes out as with `--fit 1456`, `click --in` mapping it as usual. `OMABOX_SHOT_FIT`
  overrides the setting (an agent inside ai-jail's too), `--fit N` on a shot wins, and the new
  `--fit 0` takes one full size. It reaches what `--fit` reaches (window shots, `-g`, `--monitor`,
  `--burst`, `drag --shot`), not `--changed` or `--zoom`.

### Fixed

- **`output back` on an NVIDIA box brings the main screen back at its mode under load** (#200). When
  the box's labwc was slow to size the new window, the screen came back at 1280x720, `output back`
  failed, and the box listed it twice (on screen, and as dropped): `mode` and the next `drop` then
  refused it as away. Its mode is now set again until it holds, and a screen made again is never
  kept as dropped.
- **A peek window survives its monitor dropping** (#200). `omabox peek --monitor NAME` of a monitor
  that `omabox output drop` took away kept asking the box for the dead screen, and its window died
  (or froze on the last frame); after `output back` it never showed the monitor again. It now lets the
  screen go: its window turns dark, says `NAME is gone`, and its title ends ` (gone)`; when a monitor
  of that name comes back it shows it again.
- **`keys --window` no longer types into a launcher that has the keyboard** (#201). With Omarchy's
  launcher (or another layer that holds the keyboard against any window) open, `keys --window SEL`
  exited 0 while the text went into the launcher's search field. It now refuses before sending or
  focusing anything, exit 1, naming the layer: `a layer (omarchy-menu) has the keyboard`. It also
  focuses the window when it is already the active one, the pointer left where it is: a window can
  be active without the keyboard (after such a layer closed with the pointer over no window, or with
  a panel that takes the keyboard on demand clicked), and the keys went nowhere or to the panel.
- **Git works in a jailed agent's box from a git worktree** (#193). Inside ai-jail, a box started
  from a linked worktree still had no git (`fatal: not a git repository`): the main checkout's `.git`
  went in only outside a jail, where git itself is asked. omabox now reads the worktree's `.git` file
  and `commondir` instead, never running git on the jail's files, and mounts the main checkout's
  `.git` read-only when the jail has it as a folder of its own (`ai-jail --worktree` maps it so).
- **A box starts on the wallpaper the desk has, one of your own too** (#184). A wallpaper added with
  Omarchy's background install (`~/.config/omarchy/backgrounds/THEME/`) gave a box with no wallpaper:
  its background link led to a path the box does not have, and the shell started with
  `OMARCHY_STARTUP_BACKGROUND` empty. The box now gets a copy of your wallpapers for its theme
  (images only, none followed through a link, up to 64 MiB each and 256 MiB in all) and its link
  leads to the copy; `up --theme NAME` brings NAME's, and the box picks from them as Omarchy does.
  A background set from elsewhere gives the box's first, never a link to a host path.
- **A theme installed from git stays one in a box** (#184). The box's copy left out the theme's
  `.git`, so the box's `omarchy-theme-set` took its Lua and app configs, which the desk ignores. The
  copy now has an empty `.git` (nothing of the real one), and the box treats the theme as the desk
  does.
- **Security: a jailed agent's `up` says nothing of host paths outside its jail** (#198). `up`
  looked at each path it was given before checking the jail, and its refusal named where the path
  led: from ai-jail, `up --seed /etc/localtime:x` answered with the zoneinfo file it links to, and
  "no such path" for one not there, so an agent could learn whether any host file exists, or where a
  host link leads (nothing was copied or mounted). `--seed`, `--theme-dir`, `--overlay`, `--ro-bind`,
  `--plugin`, `--hyprland` and `--omarchy` now follow a jailed agent's path only inside the jail's
  folders, through links in its project too, and refuse one that leaves them with the same words
  whether anything is there or not, naming the path as written. Outside a jail nothing changes.
- **Security: a jailed agent's `up` runs no host program or git on paths the jail can write** (#198).
  A jailed `up --plugin` or `up --omarchy` had the broker run `git status` on the agent's own plugin
  dir and `--omarchy` tree to read their commit, and `core.fsmonitor` in a `.git/config` the jail
  writes runs a program on `git status`; `up --omarchy` also ran that tree's own
  `bin/omarchy-plugin-validate`, both on the host, outside the jail. The commit is now left unknown
  for a jailed caller (no git is run), and a jailed caller's plugins are checked with the host's
  installed Omarchy validator, never the tree's.
- **Security: a jailed agent's `up --seed` refuses a file ai-jail masked** (#198). ai-jail's
  `--mask`/`--deny-path` put an empty file over a path while the real one stays on the host, and the
  box seeds from the host, so `up --seed SECRET:x` could copy the masked host file into the box. A
  jailed `up` now refuses a `--seed` at, under or holding a path the jail masks, where the jail's
  mounts have it now (a folder the jail renamed included), and refuses every seed if it cannot tell
  which paths are masked. A jailed agent's box from a git worktree no longer gets the main
  checkout's `.git` when the jail masks a path inside it (its `config`, say). Outside a jail nothing
  changes.
- **A jailed `up --omarchy` with a relative path works.** `./tree` went to the broker as written, so
  it was refused as outside the jail.
- **A git worktree of omabox runs headless NVIDIA boxes on its main checkout's aquamarine build**
  (#182). A fresh `git worktree add` has no `build/prefix`, so its boxes on NVIDIA were refused for
  lacking aquamarine's fix the main checkout had built. A worktree with none of its own now uses the
  main checkout's (`omabox --version` and `omabox gpu` say so), and `up` from a worktree whose tools
  are not built says to build them with make, not to run `install.sh` (which would link your omabox
  to the worktree).
- **`up` refuses a `--seed` into a `--plugin`'s or `--theme-dir`'s folder** (#199). The plugin's or
  theme's place in the box HOME became a folder holding only the seeded file: the plugin silently not
  in the box (while `ls --json` still said `via: linked`), or the theme gone; under a mounted plugin
  the file was hidden. `up` now says so before the box starts, naming the plugin or theme: write the
  file in its folder instead, or seed outside it.
- **`wait still` (and every `--wait`) sees a thin change that is no caret** (#180). Any change 4 px
  thin was taken for a blinking caret and ignored, however long: a tab's underline appearing or a
  2 px progress bar could leave it "still" while the screen changed. A caret is now 40 px long at
  most, as for `shot --changed`, and blinks in place: a short thin segment that moves (a "working"
  sweep) is a change too.
- **A box has an accessibility (AT-SPI) bus** (#177). It never started (its launcher's
  dbus-broker needs a journal a box lacks), so GTK apps showed no accessibility tree and any AT-SPI
  client, dogtail or a toolkit's a11y tests aborted. `up` now has it run on dbus-daemon, in the
  box's own runtime dir; it adds ~18 MB to a box. `up --env ATSPI_DBUS_IMPLEMENTATION=dbus-daemon`
  is no longer needed.
- **Inside ai-jail, the guard's hook no longer says omabox is gone** and that it can be removed
  from settings.json (#203). It looked for omabox only in its checkout, which a jail sees only as
  the `~/.local/bin/omabox` the broker maps in. A jailed agent got the guard's usual note instead.
  Run `omabox guard on` once to update the hook.
- **omabox's bar widget stays quiet inside a box** (#207). A box that mounts every plugin of
  your desk brought the widget along, and with no `omabox` in the box it notified "cannot list
  boxes: cannot run omabox" and kept the error in the box's bar. Inside a box it now draws nothing
  until an `omabox` runs there. Restart the shell to load the new widget.

## 0.5.2 — 2026-10-09

`omabox shot` works again from a directory you cannot read, as `up` does since 0.5.1.

### Fixed

- **`omabox shot` works from a directory you cannot read** too (an `su` or `runuser` that kept
  root's): it wrote the image, then exited 1 with only `find: Failed to restore initial working
  directory`, as `up` did in 0.5.0.

## 0.5.1 — 2026-10-09

Fixes from a review of 0.5.0. Security: a jailed agent's `up --seed` could have copied a file it
swapped in after the check, and a box could hang `omabox ls --json` (so the bar widget) with a FIFO
in its runtime dir. `up` works again from a directory you cannot read. Update.

### Fixed

- **`omabox up` works again from a directory you cannot read** (an `su` or `runuser` that kept
  root's), where 0.5.0's ended with only `find: Failed to restore initial working directory`.
- **Security: a jailed agent's `up --seed` copies what was checked.** The source was resolved and
  checked once and copied by path later; a path swapped for a link out in between (one the agent
  can make in its own project) would have been followed. The copy now reads from inside the folder
  checked and refuses one that is not what it was.
- **Security: a box cannot hang the host's reads of its runtime dir.** The shell's pid, the monitor
  list, the box environment and the parent display are read only as regular files: a FIFO a box
  planted there would have hung `omabox ls --json` (so the bar widget) and `restart-shell`; a link
  would have read a host file.
- **`omabox down` outside any repo takes the session's box**, as the help said and the other commands
  do; it said `no box 'default-…'` and left the box up.
- **`mode` and `monitor remove` wait for Hyprland to move the monitors** before saying which moved;
  the line was empty when read too soon.
- **`pixel` names a point in a gap with one monitor left**, instead of "no frame from box";
  `monitor add --name` refuses the main screen's names and `FALLBACK`; `up --owner` must be a pid;
  `shot --burst --after run -d -- CMD -b …` passes `-b` to CMD; `output drop NAME` names the ones
  dropped before it; a jailed agent may run `omabox monitor` (it could `up --monitor` already).
- **A jailed agent's call turned away by a busy broker says so** (exit 1) instead of dying of
  SIGPIPE (#197).
- **Interactive multi-monitor boxes keep their layout file** when a monitor lands on a fractional
  position; **`wait -g` ignores a monitor moved out of the region**; **`omabox peek` on a stopped box
  gives up after 10 s** instead of hanging with no window.

## 0.5.0 — 2026-10-09

Several monitors in one box, a box on the theme you name or the one you are editing, and new ways
to see what a box did (`shot --changed`, `shot --burst`, `pixel`, `gdb`, `which`). Security fixes:
files from `~/.config/omarchy`, such as `api-keys.env`, could reach a box through links in your
current theme or a `--ro-bind` inside that folder, and a box started without pasta inherited its
caller's open files. Update.

### Added

- **A box on a theme of your choosing**: `omabox up --theme NAME` starts the box on that theme
  (Omarchy's, one of yours or a `--theme-dir` one) instead of your desktop's current one, so a test
  gets the same start whatever your desktop is on; with `--from SAVE` it wins over the save's look.
  An unknown name is refused before anything is made (#173).
- **A theme you are editing, live in a box**: `omabox up --theme-dir DIR` links the box's
  `~/.config/omarchy/themes/NAME` to DIR, so edits after `up` reach the box and `omarchy-theme-set
  NAME` there applies the theme as it is then. A DIR the box already has at its own path (in the
  repo, a same-path `--ro-bind` or an `--overlay`) is linked to there; any other is mounted
  read-only at its own path. Your other themes are still copies made at `up`, and `up` now says so
  when one is a link into the repo you run it from, or into another checkout of it (a worktree's main
  one) (#170).
- **More monitors in a headless box**: `omabox up --monitor 1080x1920 --monitor 2560x1440,scale=1.6,below`,
  and `omabox monitor add SPEC | remove NAME | list` on a running one: any size, scale and place, a bar
  on each, kept over a config reload, `remove` as an unplug; one placed right or below moves with the
  one before it (`omabox mode`, an unplug). `shot --monitor NAME`; `peek --monitor NAME`, a peek
  window per monitor, each marking the clicks and pointer on its own monitor, `down` closing them all
  (#164); `drag --shot` takes `--shot-fit`, `--shot-g`, `--shot-monitor`; `pixel` refuses a point in a
  gap between monitors. On a box rendering on NVIDIA too, where they are named WAYLAND-1, WAYLAND-2,
  ... (#122, #165). In an interactive box each monitor is a window on your desktop, on the box's
  workspace without focus; together they are the box's layout scaled as a whole, as display settings
  draw it, laid out again at each `monitor add` and `remove`, and each window is a view of its
  monitor, which keeps the size asked for (the main screen `--size`'s) at the window's scale: resizing
  a window scales its view. Closing one unplugs it. Your pointer in a monitor's window lands on that
  monitor, and your cursor stays shown as it goes from one window to another, with omabox's
  aquamarine build (`omabox setup --aquamarine`, then a new box); `monitor add` says when a box's
  build lacks either (#123, #161, #174, #175).
- **`omabox output drop [NAME] [--for DURATION] [--cycles N]` and `output back [NAME]`**: a headless
  box's screen goes and comes back under its own name, mode and position, as a monitor that drops
  off on wake does; cycles stop at the first shell crash. It found a real shell plugin crash (#146).
  With `--monitor`s, the main screen by default or a monitor by its name, each kept apart until it
  is back (`back` alone brings back all of them); while the main screen is away `mode` says so and a
  second `drop` is refused (#163). On NVIDIA boxes too (#165).
- **`omabox up --seed SRC:DEST`** (and `run --seed`): a file or folder copied into the box HOME before
  its session starts, for a plugin that reads its config once at start, where a box needed a second
  shell start after writing it in (#80). It gets `--ro-bind`'s refusals (#159).
- **`omabox up --autoreload`**: the box's Hyprland reloads its config when a file it loaded
  changes, as a desktop's does, so a project can see what a file change does (a helper that
  rewrites a file the config loads, on a Hyprland event, reloads a desktop for ever). Boxes keep
  autoreload off otherwise (see `omabox reload` under Changed).
- **`--ignore "X,Y WxH"` on `wait still`, `wait change` and every `--wait`, and `-g` on `--wait`**:
  an animation that never stops (a spinner, a glow) no longer keeps them from their answer. A 124
  "still changing" names the region that kept changing as an `--ignore` to add (#131).
- **`omabox pixel X Y`** prints the colour of a screen or window pixel (`#rrggbb`, several points
  in one call, `--json`, `--in SHOT`), and **`shot -g … --zoom N`** shows a small crop with each
  pixel N x N, unblended: colours and 1 px details without an image tool of your own (#133).
- **`shot --burst N [--every DURATION] [--diff] [--sheet] [--after -- ACTION]`**: frames of a
  transition into a folder, each with its time and (`--diff`) what changed from the one before, in
  the screen's coordinates (the window's with `--window`) whatever the crop or `--fit`, the action
  (`keys`, `click`, `scroll`, `monitor add` ...) sent after the first frame, and one contact sheet of
  them all. A folder of its own each time, or `-o DIR`, cleared of an earlier burst's frames
  (#132, #167). Frames are 100 ms apart unless `--every` says otherwise (`--every 0`: back to back):
  each grab is four Hyprland events, and faster grabs froze the animation of a shell or widget that
  works on each event, so frames identical to the one before are now counted on stderr (#191).
- **`shot --changed [--window SEL]`**: only what changed since the last whole shot of that window or
  screen, cropped with a margin and `click --in`-able: a menu opening is ~65 image tokens instead of
  ~1.5k (a median 6.7x less over 17 measured actions). Nothing changed: no image, said so. A caret
  blinking alone and where the pointer was are not changes; `--ignore "X,Y WxH"` leaves out an
  animation; `--since SHOT` compares with an earlier shot (#145).
- **`omabox scroll X Y DY [DX] [--source wheel|finger|continuous|tilt] [--mod MODS]`** and `pointer --
  hscroll DX`: horizontal scrolling, a mouse wheel's notches (a DY that is not whole notches said) or a
  touchpad's smooth scroll with its stop, and Omarchy's SUPER+wheel binds with `--mod super`, where
  `pointer -- scroll DY` was one vertical event only (#134, #167).
- **`omabox gdb [--shell | --pid PID] [--watch]`**: every thread's backtrace of the box's Hyprland
  (or shell, or any process of the box), hung or stopped too; `--watch` catches a crash into `omabox
  log gdb`. A gdb started in the box was refused by the kernel's ptrace rules (#135).
- **`omabox config gpu auto|nvidia|amd|intel|SLOT`**: the GPU headless boxes render on, kept in the
  settings (a jailed agent's `up` and every terminal get it), falling back to the first GPU when
  that one is gone, where `OMABOX_RENDER_NODE` named a node that could vanish or change number;
  `omabox config gpu` lists the GPUs, their slots and the one in use (#156). The widget's Settings
  has it as a picker, `ls` and `omabox gpu` show each box's GPU (`render` in `ls --json`), and
  **`omabox gpu release GPU`** takes down the headless boxes on a GPU before it goes to a VM, once any
  `up` in progress is done (#118). A driver's name (`config gpu amdgpu`) is taken; a box that fell
  back says why and on which GPU, in `up`, `ls`, `gpu` and the widget (#168).
- **`omabox ls` has a SHELL column**: `running`, `restarting`, `gone` (a bar that crashed for good
  mid-test), `+N` for the crashes since `up` (`shell_state` and `shell_crashes` in `ls --json`), and
  `shot`, `wait`, `windows`, `keys` and `click` say when the shell is gone, and once when it crashed
  since the last command, where a box with no bar read as up (#147).
- **`omabox which PID`: the box a host process is in**, or `not in a box` (exit 1). A box's bar has
  your desktop's command line, so a host `pgrep quickshell` showed what looked like two desktop
  shells. Every process a box's session starts also carries `OMABOX_BOX=<name>` in its environment
  (`--env` cannot set it) (#172).
- **The bar widget says whether a box is up, for a rail that hosts bar widgets.** It exposes
  `consoleAwake` and `consoleState` (`running` while a box is up), so the rail no longer reads the
  widget's own box count.
- The README says how to open a box's server from another machine on your tailnet (`tailscale serve`
  on your host), and what that shares.

### Changed

- **A `--plugin` inside the repo you run `omabox up` from (or a same-path `--ro-bind`, or an
  `--overlay`) is a link in the box, as on your desk.** It was mounted at
  `~/.config/omarchy/plugins/<id>`, so a helper that finds the rest of its repo through `readlink -f`
  failed in a box and worked on the desk. Any other plugin is still mounted; `ls --json`'s
  `plugin_status` says which (`via`: `linked` or `mounted`). From ai-jail, a plugin inside the jail's
  project no longer has to be a folder the jail was given whole (#171).
- **A running box keeps the Hyprland config it started with.** Every box loaded omabox's config
  live, so a pull, a branch switch or an upgrade of omabox reloaded every running box at once and
  wiped the binds, rules and Lua state an agent had added; an Omarchy upgrade could do the same.
  A box now runs its own copy, with autoreload off (`up --autoreload` keeps it on), and **`omabox
  reload`** gives it this omabox's config and reloads it once. omabox's other scripts in a box are
  still the new ones from their next start (#140).
- **A box's shell runs under `omarchy-launch-shell`, as Omarchy starts it since 4.0.4**: a shell that
  crashes is started again, as on your desktop, where a box was left with no bar (#151).
- **A command run outside any repo uses your session's box**, said once, when it has exactly one,
  `omabox down` included; agents no longer need `-b NAME` on every call from a scratch directory, and
  "no box" names the session's box first (#136).
- **`up --env`, `run --pass` and `--env-file` refuse the variables the session sets itself**
  (`PATH`, `HOME`, `XDG_RUNTIME_DIR`, the `XDG_*_HOME` dirs, the display variables, `LD_PRELOAD`...),
  which only broke the box 30 s later ("Hyprland not up after 30s"). A plugin's manifest id must be
  letters, digits, `.`, `_` and `-`, and `--allow` ports 1-65535, kept sorted (`--allow 8082,8081`
  matches a box up with `8081,8082`) (#106).
- **`keys -t` and `--pass` refuse control characters other than newline and tab** (exit 2, nothing
  typed): a backspace or escape in the text was pressed as that key, and a password with a trailing
  `\r` submitted the form. A `--pass` value's one trailing `\r` (a Windows line ending) is dropped
  (#104).
- **`omabox host` shortens only long arguments in the line it prints** before it runs a command
  (`env PATH=$PATH` printed ~900 characters ahead of what mattered); the record stays (#150).
- **A system aquamarine patched with the fix for nested Wayland outputs is used as fixed.** omabox
  told the fix (hyprwm/aquamarine#415) by the version, so a package that patched it into 0.15.0 would
  still have refused headless NVIDIA boxes and turned confirm-close off. It now looks for what the fix
  added to the library; `omabox --version` says "patched with the fix" for such a one. `omabox setup
  --aquamarine` still builds with such a one, for omabox's own fixes for interactive boxes, which no system
  aquamarine has (held keys, the pointer and cursor in monitor windows); it builds nothing only when
  boxes already use this omabox's build, and `omabox setup` says what yours lacks (#48, #186).
- **The bar widget's list holds still while the pointer is over it**: a box that goes stays in its
  row, greyed and marked gone, and a new one is counted in the header until the pointer leaves, so a
  click never lands on a box that slid under it (#117). **A list taller than the screen scrolls**,
  the New button and the keys staying in view, and stays where the wheel left it (#121, #168).
  **Every row has its buttons in the same places**, so a click from habit on an interactive box's row
  no longer pastes your clipboard into it, and **a double-click on Down no longer shuts a box down**
  (nor `d d`, `n n`) (#120).
- **The agent skill is a third of its size** (SKILL.md 29 KB → 12 KB, ~4k tokens a load): what every
  task needs stays, every safety rule included; the rest is in `reference.md`, named by section (#143).
- **The agent skill says what agents worked out by trial** (waits sent to `/dev/null`, screens that
  never stop moving, compound commands refused in worktree subagents, the plugin registry's reloads,
  Lua state lost on a reload) (#138), that `up --new` starts the box and takes `up`'s options on that
  call (#148), and that Omarchy's lock screen runs in a box, with a recipe for unlocking it with a
  test password (a real one cannot work there).
- The test suite checks the box safety rules on every kind of box it starts, not one, covers
  fourteen flags no check used, and no longer passes checks that could not fail or fails ones that
  ran late under load (#91, #110, #111, #116).
- **The agent skill no longer says a full-size screen shot is read 1:1.** That held for Opus and
  Sonnet; Haiku 4.5 reads points in the smaller image the model API shows it (0.76x of a 1920x1080
  shot), so its clicks landed hundreds of pixels off, and other providers' models scale images with
  limits of their own. To click off a whole screen or a big window the skill now says `shot --fit
  1456` (16:9 on Claude) and `click --in` it, which worked for every model measured (#188). It also
  names `omabox gpu` for a box's rendering cost, which agents had been summing by hand (#190).

### Fixed

- **An interactive box's window resized just after a config reload is followed.** The box's bar and
  wallpaper kept the old size when the resize came in the quarter second after a reload (#174).
- **A link inside your current theme no longer brings the file it names into a box.** omabox copied
  your theme into each box HOME following its links, and `omarchy-theme-set` keeps the links of a
  theme you made: a link to `api-keys.env` put your keys in every box (and in its saves). Links in
  the theme now stay links, as in the rest of the box HOME. If a theme of yours has links to files
  outside it, update (#97).
- **Nothing inside `~/.config/omarchy` goes into a box but `plugins/` and `themes/`**, nor a link
  there or in a secret store to a file elsewhere: `--ro-bind` mounted a file or folder inside it
  (`api-keys.env`, `hooks/`), refusing only the folder itself. If you or an agent mount anything from
  `~/.config/omarchy`, update. The new `--seed` gets the same refusal, never writes through a link
  already in its DEST (an earlier seed's, or a save's: it overwrote the host file the link named),
  and takes a relative SRC from inside ai-jail (#159).
- **A box started without pasta gets none of its caller's open files.** A nested box, or one started
  from a process that cannot gain privileges, inherited every file descriptor omabox's caller had
  open (a harness pipe, a lock, a log), readable or writable from inside it (#112).
- **omabox's input tools tell a box from your desktop by what only a box has.** The keyboard,
  pointer, still and events tools refused outside a box by checking that `/opt/omabox/share` exists,
  so on a machine with that folder they would have driven your real desktop. They also give up after
  10 s on a compositor that stopped answering, where `keys` and `click` waited for ever (#108).
- **A box can no longer make `gdb --watch` write to your files**: it appended its header to whatever
  the box's `gdb.log` linked to; the header is now written from inside the box, as the rest of the
  log is, and `run -d`'s log is opened in the box too. `gdb` runs in the box's network namespace, and
  prints a process name the box set with escapes or newlines as `?` (#160).
- **Under the agent guard, `quickshell`/`qs` `kill` and `ipc` are refused**, with bundled options
  too (`qs -np PATH kill --any-display`): `omarchy restart shell` from an agent stopped your
  desktop's shell and could not start it again, leaving you with no bar (#141, #166). The guard's
  note and the skill say that your own `!` commands in Claude Code are guarded too, and send desktop
  commands to your own terminal (#142). The note changed, so `omabox guard` calls an installed hook
  outdated: `omabox guard on claude` renews it.
- **`wait still` and every `--wait` end on a box whose Hyprland stopped answering** (stopped, or
  deadlocked by a plugin under test): "its Hyprland did not answer (hung? …)", exit 1, where they
  waited forever whatever `--timeout` said (#124).
- **A box whose Hyprland stopped answering is said so in a few seconds**, with the same words, by
  `windows`, every `--window`, `shot -g`, `wait window` and `wait layer`, where they printed jq's
  errors or "grim failed" after 10-15 s. `omabox ls` shows such a box as `hung`, and `ls --json`
  has `"hung": true` (#125). **`omabox hyprctl` and `omabox lua`** end there in 10 s with the same
  words, exit 1, where they could wait for ever or print hyprctl's "IPC didn't respond in time"
  (#139, #166).
- **A box that goes down while a command reaches into it is said in words** by `keys`, `click` and
  every other command, and by `run` in place of nsenter's "cannot open /proc/…" or a bash "Killed"
  line (#166). **`omabox run -- pkill -x labwc` no longer ends the box** (its own labwc is
  `omabox-labwc`), and `run` says when the box went down while its command ran (#128).
- **`restart-shell` and `up` say when the shell crashes as it starts**, naming Quickshell's crash
  report, and exit 1; `restart-shell` said "shell restarted". Quickshell's crash dialog no longer
  appears in a box, where it took the keys meant for the app under test (Return on it opened a
  browser); the report is kept (#126).
- **`up` gives up at once on a box that dies while it waits for the bar**, where it retried until its
  timeout, holding the box's lock (#157).
- **A box whose `up` is killed still goes down at its idle limit**: an `up` killed after the box
  started (a harness's timeout, a suite run ended with its process group) left a box that nothing
  would take down. The reaper now starts before the box (#137, #168).
- **`wait` and every `--wait` no longer exit 1 "lost the box's screen"** for an answer that came at a
  whole second of the wait, as whole-second `--timeout` values make it do (in 0.4.8 too).
- **`wait still`, `wait change` and every `--wait` watch every monitor of a box**, in the layout's
  coordinates as `click` and `shot -g` take them: a change on another monitor (a spinner, typing into
  a window there, an app opening at scale 1.6) went unseen, `-g` or `--window` there was "not on the
  screen", and after `output drop`/`back` the regions named were another monitor's own pixels. An
  `--ignore` outside the region watched is said, and `help scroll`/`help drag` show `--wait` (#162).
- **`drag --wait` ignores the cursor along the whole path**, not only at its ends: a drag across an
  empty screen reported "settled" on its own arrow (#102).
- **Omarchy's plugin registry no longer reloads a mounted plugin in a box** on every save in your
  checkout (about four times a save), so a shot or `wait still` never catches it half-reloaded (#129).
- **A bar widget kept in another mounted plugin's layout is `hosted`**, its host named in
  `plugin_status`, where `up` and `restart-shell` warned it was disabled every time (#127).
- **A box's session bus is at `$XDG_RUNTIME_DIR/bus`, and its runtime dir is 0700**, as in a
  session: helpers that check their bus refused the old one (a socket in `/tmp`, a 0755 dir) (#153).
- **A jailed agent gets `omabox ports` and `omabox config KEY`**: the ai-jail broker refused both
  (`config KEY`, a read, as a change). The host side of `ports` is a state only, with no process of
  yours named, and a port a box outside the jail serves on reads as taken (`host`), without naming
  that box. A caller outside any jail that reaches the broker is told why (#93, #114, #168).
- Three edges agents tripped on: `log --grep -i RE` took `-i` as the expression (both orders work
  now); `lua` returning a dispatcher printed `HL.Dispatcher`, exit 0, and nothing ran (it now says
  on stderr that it was returned, not run, and how to run it); `run --env K=V` on a box that is up
  was dropped (#130).
- `omabox windows` keeps its columns for a window with no class, and shows a quoted title once
  (`"hi"`, not `\\"hi\\"`) (#105).
- `down` no longer fails without a word, leaving the dead box's dir and HOME, when the box's reaper
  exits at the same moment (#115).
- **An `omabox down` that comes while an `up` of the same box is starting always wins**: two narrow
  gaps let the `up` start the box anyway (#168).
- **The runtime dir no longer keeps a lock and a marker for every box name ever used** (4443 lock
  files two days after a boot, for one box up): they go with the box, a `down`'s marker after ten
  minutes, an idle box's note after a day (#158, #168).
- Small edges said in words: `events --mark v1.0` no longer removes the mark `v1x0`; `click`,
  `pointer` and `drag` past the screen name the point and the screen; `keys ü` suggests `-t`; `shot`
  on an interactive box gives grim's reason; `up 'bad name!'` says the name as written (#107).
- `peek` gives up after 10 s on a box that never draws ("the box sent no frame in 10 s"), where it
  left a peek with no window; `peek` and `wait` name a frame format they cannot read, where peek's
  view froze; the ai-jail relay serves at most 64 connections at once (#109).
- In a box, a test's stub `hyprctl` in `~/.local/bin` can no longer end an interactive box without
  asking (confirm-close); `lua` prints bytes that are not UTF-8 as `\u00XX`, where they came out as
  U+FFFD; the box's `systemd-cat`, `systemd-run` and `uwsm-app` take `--level-prefix VALUE`, `--shell`
  and a desktop file's path with an action as the real ones do; the guard's hook no longer adds its
  folder to PATH again at each session start (#113).
- The guard's Codex check runs the system's Python, not a mise shim first on PATH that could exit
  instead; `install.sh` lists `python` (#152).
- **The bar widget no longer logs `TypeError`s while a bar rebuilds** (a `bar.layout` edit with the
  widget inside another plugin): it falls back to the theme's colours while its bar is gone (#155).
- **git works in a box started from a git worktree.** The box mounted the worktree but not its git
  dir, inside the main checkout's `.git`, so `git status`, `git describe` and an installer that runs
  git there failed with "not a git repository". That `.git` is now mounted too, read-only at its own
  path (not the rest of the main checkout): git reads work, writes (a commit, a tag) fail. The same
  for a submodule (#183).
- **A GPU moved to the nvidia driver while the machine runs (from vfio-pci, after a VM) gets both its
  device nodes.** omabox asked NVIDIA's helper for the GPU's node only, so `/dev/nvidiactl` stayed
  missing, every headless box on that GPU was refused, and the error suggested a command that could
  not make it. A GPU on nvidia from boot is not affected (its udev rule makes both). Each missing
  node is now made, and the error names the right command for each (`nvidia-modprobe -c 255` for
  `/dev/nvidiactl`).
- **`restart-shell` no longer says the shell exited when it is running.** When the shell had just
  died (a plugin edit crashing it, a kill), Omarchy's launcher started it again a second later next
  to the new one, which exited with "An instance of this configuration is already running":
  `restart-shell` reported a failed start (exit 1), and every restart after failed the same way.
  `restart-shell` now stops every running copy of the shell and its launcher before starting one. If
  something else starts the shell at the same moment, it reports that shell as the running one (exit 0),
  and a crash of an old copy it stopped is not taken for the new shell's (#192).

## 0.4.8 — 2026-10-03

A security fix for boxes started from a save, and a bar widget that no longer freezes on a command
that hangs.

### Fixed

- **`up --from` no longer writes through links in a saved HOME.** A box can put links in its HOME,
  and a save keeps them; starting a box from that save then made omabox, on your machine, write the
  box's settings wherever those links pointed, onto your own files. omabox now removes such links
  before it seeds the box. If you start boxes from saves of boxes that ran code you do not trust,
  update.
- **The bar widget stops an `omabox ls --json` that does not answer** within 15 s, with what it
  started, and says so; one that hung used to freeze the widget's list until it was killed by hand.
- **The bar widget reads its own settings.** Its `command` and `refreshIntervalSec` in shell.json
  were ignored since 0.1.0 (the CLI's settings hid them); `listTimeoutSec` sets the new limit.

## 0.4.7 — 2026-10-03

Fixes from a review of the whole tool, first among them `ls --json` reading a file the box can
replace, and `omabox ports`, which says which box holds a port on your machine.

### Added

- **`omabox ports`** lists every box's TCP servers and what holds each port on your `127.0.0.1`:
  that box, one of several boxes serving on it, one of your own processes, or nothing yet
  (`--json` too; `omabox help ports` lists the states) (#88).
- **SECURITY.md**: each box rule, where it is enforced and the test that proves it, and how to
  report a way around one privately (#83).

### Fixed

- **`ls --json` reads only plain files from a box.** A box could make its theme name a pipe, which
  hung `ls --json` and the bar widget, or a link to one of your files, whose first line then showed
  as the box's theme. The same check now covers every file omabox reads from a box's HOME (#95).
- **Mounting omabox's own saves and box HOMEs is refused**, with the token dirs of gh, gcloud,
  azure, 1Password's `op` and git's credential files, as `~/.ssh` already was (#98).
- **Six rare states no longer end omabox without a word**: a peek window closing during `down`, a
  shell log the host cannot read in `restart-shell`, a failed bar capture while `up` waits, a box
  dying at two points of `up`, and `run -d` on a box that is gone (#101).
- **A box's idle limit holds when a `down` fails.** The reaper that takes idle and orphaned boxes
  down stopped when a `down` timed out under load, leaving the box running; it tries again now. A
  throwaway's owner is checked by its start time too, so a reused pid does not keep its box (#99).
- **A failed `up` leaves nothing behind**, and `up --from` reads its save once: a save removed while
  `up` waited could have made it copy your home into the box (#96).
- **`ports` no longer exits silently** when a box goes down while it reads it (#92).
- **`ports` names a box whose server listens on `::1` only** as holding its port: its pasta takes
  the port on your `127.0.0.1` and connections there are reset; it said "not forwarded" (#90).
- **The docs say a box server on a port your host or another box has fails to start** (address in
  use); they said it still answered inside its box (#89).
- **`omabox help ports` lists what its states mean**, and leftover text from `ports` is fixed (#94).
- **`drag --hold` is documented as a duration** (`300ms`, `2s`; a bare number is seconds), and its
  refusal says so; the docs said milliseconds (#103).
- **A failed throwaway `run` keeps its logs** where its message points (#100).
- **A box keeps forwarding its servers when one of its ports is taken on your machine.** pasta
  stopped forwarding every port above one it could not bind, for as long as it was taken (#88).
- **A failed `up` takes its box down completely**: its cleanup stopped after the first step and
  could leave the network helper running.
- **`ls` lists a box it cannot read as `unknown`** instead of refusing the whole list (from a
  sandbox, for instance) (#87).
- **An `up` and a `down` of one box started together** are ordered by when each was started, so
  the `down` wins as it should under load.

## 0.4.6 — 2026-10-02

Fixes found on a dev-linked Omarchy and with a bar widget kept in a sidebar plugin.

### Fixed

- **A box started from a dev-linked Omarchy checkout runs one Omarchy.** `omarchy dev link` puts the
  checkout's `bin` first on your PATH, and a box started from inside that checkout had the
  checkout's `omarchy-*` commands while the rest of it was the installed Omarchy. A box's PATH now
  leaves an Omarchy checkout's `bin` out (`--omarchy DIR` still runs a checkout on purpose);
  `omabox host` keeps it, since there the link is your real desktop.
- **Binds, the bar and terminals in a box get omabox's stand-ins.** Omarchy's config puts its own
  `bin` first for everything Hyprland starts, so there `omarchy-version` printed nothing and the
  browser policy stand-in was skipped. They come first again.
- **`up --plugin` puts a bar widget in the bar when you keep it in a plugin of yours.** A widget you
  placed inside a sidebar plugin's layout was in no bar in a box (the sidebar is not there): it now
  goes where its manifest says, its settings kept. Mounting the sidebar too keeps it there.

## 0.4.5 — 2026-10-01

Fixes found by testing what had shipped untested: a box that outlived its `down`, `wait layer` on
newer Omarchy, pi not loading the skill, and light dialogs under a dark theme.

### Fixed

- **A `down` while its box is still starting takes it down.** A `down` in the first moments of an
  `up` said "no box" and exited 0, and the box came up behind it and ran until its idle limit. Now
  it waits for that `up` and takes its box down, or the `up` stops itself ("up: cancelled: omabox
  down NAME came while it was starting").
- **`wait layer` on newer Omarchy shells.** Omarchy's development branch keeps its menus mapped as
  1x1 layers while hidden, so `wait layer omarchy-menu` was satisfied with the launcher closed and
  `--gone` never was. A layer counts only when it is drawn (bigger than 1x1), here and in `up`'s wait
  for the bar.
- **pi loads the agent skill.** The skill's description was not valid YAML to a strict parser, and pi
  skipped the skill without a word. Claude Code, OpenCode, Codex and Hermes read it either way.
- **Dialogs follow the theme's light or dark mode.** A box's settings said "no preference", so file
  choosers and other portal dialogs, GTK, libadwaita and Qt apps were light under a dark theme. A box
  sets the mode from its theme at start, as `omarchy-theme-set` does on your desktop.
- **`restart-shell` records an `--omarchy` tree's commit again** (`+dirty` once edited), as it does
  for plugins, so `ls --json` says what the box tested.
- `omabox gpu` names the aquamarine the box runs (a line under the first; `aquamarine` in `--json`).

## 0.4.4 — 2026-10-01

An agent inside ai-jail 2.6.2 drives boxes again, and each command has its own help.

### Added

- **`omabox help CMD` and `omabox CMD --help`** print one command's options and the notes about it,
  not the whole help (`omabox help shot` is about a twelfth of `omabox help`). The agent skill sends
  agents there, and tells them to check with text (`windows`, `wait`, `events`, `log --grep`) before
  taking a screenshot, and to take the smallest one that shows what they need.

### Fixed

- **The ai-jail broker works with ai-jail 2.6.2.** ai-jail 2.6.2 passes bwrap's options through a
  memfd (`bwrap --args`) to keep `--env` values off the process list, and the broker, which reads a
  jail's limits from bwrap's command line, refused every command from such a jail ("cannot read the
  jail's policy: unknown bwrap option --args"). It now reads them from ai-jail's memfd. Older
  ai-jail versions work as before.

## 0.4.3 — 2026-10-01

Plugin and app work in a box: `up --plugin` and `restart-shell` say why a plugin is not in the bar,
`omabox ls --json` says what a box tested (Omarchy version, theme, each plugin's commit),
`omarchy-version` works in a box, and the agent skill maps plugin and app steps written for the real
desktop to boxes, with recipes.

### Added

- **The agent skill knows plugin and app work**: what to do in a box instead of linking a plugin into
  your plugins dir, editing your `shell.json` or running `omarchy plugin add` on your desktop (writes
  the guard does not stop: your bar would change at once), and recipes for testing a shell plugin
  (settings, placement, a vertical bar, data states, leftover processes, the install path), an app
  from the launcher, a theme switch, a demo video, and reviewing an Omarchy pull request. It also
  says how to report what a box showed, and to use `--net isolated` for anything that starts local
  servers (a connected box's server holds that port on your machine too).
- **`omabox up --plugin` and `restart-shell` say why a plugin is not in the bar**: Omarchy's plugin
  validator's message, or the shell's own (a refused manifest, a QML error), as a warning; the box
  still comes up. `omabox ls --json` and `up --json` have each plugin's state (`plugin_status`).
- **`omabox ls --json` says what a box tested**: the Omarchy version (`omarchy_version`), the box's
  current theme (`theme`) and each mounted plugin's git commit, `+dirty` with uncommitted changes.

### Fixed

- **`omarchy-version` works in a box**: it says the installed Omarchy's version (or, with `up
  --omarchy`, the tree's commit), where it printed nothing and exited 1.

## 0.4.2 — 2026-10-01

Omarchy's browser bind and its own shell restart work in a box, a box can run an Omarchy checkout
(`up --omarchy`), keys held when an interactive box loses focus are released (with omabox's aquamarine
build), `setup` offers the bar widget and tidies up after a checkout, and `up` refuses options a
running box lacks.

### Added

- **`omabox setup` offers to put the bar widget in your bar** (yes by default, a "no" remembered).
- **The widget says when it is older than the omabox installed** (after an upgrade, until the shell
  restarts), and `omabox config --json` names the version.
- **`omabox up --omarchy DIR`** runs a box on an Omarchy checkout instead of the installed Omarchy
  (its Hyprland config, shell, `bin/` and `OMARCHY_PATH`), as `omarchy dev link` would, without
  touching your system.
- **`omabox up --json`** prints the box as `omabox ls --json` lists it.

### Changed

- **`omabox up` on a box that is already up refuses options the box lacks** (exit 1, naming each),
  where it ignored them: an agent asking for a plugin, isolation or a size no longer goes on without.
  A bare `omabox up`, or one asking for what the box has, is fine as before.

### Fixed

- **Omarchy's browser bind (SUPER+SHIFT+B) opens the browser in a box**, and so do the other things
  Omarchy starts with `systemd-run --user` (LocalSend from the share menu). Without `--systemd`
  nothing opened; with it, the browser closed again at once.
- **A key held when an interactive box loses focus no longer stays down in it** (SUPER held while
  SUPER+1 switched your workspace made a later W in the box SUPER+W), with omabox's aquamarine build:
  `omabox setup --aquamarine` builds it, or rebuilds an older one (`omabox setup` says when).
- **`omabox setup` from a package notices an `omabox` link left in `~/.local/bin` by a checkout**,
  says whether it takes over, and offers to remove it.
- **Your Hyprland binds are never left dead** by an interactive box going down right after a config
  reload (the host could stay in omabox's key-passing mode with no way out).
- **A box no longer follows your own `omarchy dev link`** in its terminals (they took the host's
  checkout while the rest of the box ran the installed Omarchy).
- **An interactive box's window stays tiled on its workspace** when another tool's rule floats
  every nested Hyprland window.
- **`omarchy restart shell` in a box brings the bar back.** It left the box with no bar (no journald
  for `systemd-cat`); it and `omabox restart-shell` now take turns cleanly.

## 0.4.1 — 2026-10-01

Fixes from more testing of the package for Omarchy's repository: a clear message instead of a bare
error for an account Omarchy has not set a theme for, no empty directories left by
`setup --remove`, and a test suite that copes with an installed omabox on NVIDIA.

### Fixed

- **`omabox up` for someone Omarchy has not set a theme for yet** (an account that never logged in)
  now says so and what to do, before making anything. It died on a bare `cp: cannot stat` and left
  the box's directories behind.
- **`omabox setup --remove` leaves no empty directories** of omabox's behind.
- **The tools link only what they use** when built with a distribution's flags (`libm` stayed
  linked, unused, in three of them).
- **The test suite says once when no box can start here** (a headless box on NVIDIA without
  aquamarine's fix), instead of failing every box test, and finds your aquamarine build from an
  installed omabox in the tests that start a box inside a box or from a save.

## 0.4.0 — 2026-10-01

omabox is ready to be packaged: it runs read-only from `/usr/lib/omabox`, `omabox setup` does what
each user needs (and `--remove` undoes it), and boxes run on your system's aquamarine unless a box
needs the fix.

### Added

- **`omabox setup`** makes what each user needs: the links (omabox, the agent skill, the bar
  widget), the settings dir, and the agent guard question. `install.sh` runs it; a package's users
  will run it themselves. **`omabox setup --remove`** undoes it before you delete omabox: guard and
  broker off, widget disabled, links removed; your settings and saves stay
  ([#49](https://github.com/diogochaves/omabox/issues/49)).
- **omabox runs from a system install**, read-only at `/usr/lib/omabox` with `/usr/bin/omabox`, as a
  package installs it ([#50](https://github.com/diogochaves/omabox/issues/50)). Checked in a fresh
  Omarchy VM: built in a clean chroot, installed, a box driven, removed with nothing left behind.
  `test/run.sh --installed` checks it on a checkout, and the suite run from an install skips by
  itself what only a checkout has.

### Changed

- **omabox runs on your system's aquamarine unless a box needs the fix** (Hyprland's backend
  library; [#47](https://github.com/diogochaves/omabox/issues/47)). Only headless boxes on an NVIDIA
  GPU and confirm-close need [aquamarine PR #415](https://github.com/hyprwm/aquamarine/pull/415)
  until a release ships it. `omabox setup --aquamarine` builds it (`install.sh` runs it, into the
  checkout's `build/prefix` as before); without it, `up` refuses those two and says what to run, and
  confirm-close from your settings stays off for the box. A private build whose soname Hyprland no
  longer links (after an aquamarine upgrade) is skipped for the system's instead of stopping `up`.
  `omabox --version` says which aquamarine new boxes use, `omabox ls --json` each box's.

### Fixed

- **`omabox shot -o` to a path it cannot write says so**: it reported a failed capture instead
  ("no frame ... ask the user" on an interactive box, "grim failed" on a headless one)
  ([#63](https://github.com/diogochaves/omabox/issues/63)).
- **Closing an interactive box whose window could not come back now ends it**: with confirm-close
  on, a box that could not open its new window ran on with no window at all. It now ends after 5 s.
- **The bar widget's "Confirm before closing" switch says when it cannot work**: on an aquamarine
  without the fix, it read on while no box asked. It is now off and greyed, its caption saying to run
  `omabox setup --aquamarine`.

## 0.3.2 — 2026-09-30

The agent guard steps aside once omabox is gone, and Codex's agents now get its note too.
`omabox ls` shows every box even while one goes down, and the test suite runs in about 1.5 minutes.

### Fixed

- **The agent guard no longer outlives omabox**: deleting omabox without `omabox guard off` left
  every Claude Code session without a display, and nothing to turn that off with. The guard's hook
  now applies nothing when omabox is gone, and says so. Codex's guard gains a hook of its own
  (Codex asks you to trust it once, `/hooks`): it gives Codex's agents the guard's note, and once
  omabox is gone it tells them which lines of `~/.codex/config.toml` to delete. `install.sh` offers
  the update ([#51](https://github.com/diogochaves/omabox/issues/51)).
- `omabox ls` no longer stops partway through the list when a box goes down while it lists them.
- **Going to your own box during a test run no longer fails it**: `test/run.sh` failed with
  "omabox's workspace 9 came up" when you switched to workspace 9 for your interactive box (or an
  app of yours there). omabox's workspace coming up is now a note when the focus it brings is on a
  window that is not the suite's, and still a failure otherwise. With a special workspace in
  `omabox config workspace`, the suite now watches that one too
  ([#56](https://github.com/diogochaves/omabox/issues/56)).

### Changed

- **The test suite takes about 1.5 minutes instead of 9**: `test/run.sh` runs box tests side by
  side, as many as half your CPUs (at most 8); `-j N` picks the number and `-j 1` runs them one at a
  time, as before ([#60](https://github.com/diogochaves/omabox/issues/60)).

## 0.3.1 — 2026-09-30

With keys-to-box on, pointing away from the box (your bar, another monitor) gives SUPER keys back to
your desktop.

### Changed

- **keys-to-box: the pointer decides too** ([#55](https://github.com/diogochaves/omabox/issues/55)).
  SUPER keys go to the box while its window has focus and the pointer is over it. Move the pointer
  off it (onto your bar, an empty part of the workspace, another monitor) and they are your
  desktop's again, keys-to-box still on; back over the box, they are the box's. The first key you
  press with the pointer off the box is already yours: SUPER+1 switches your workspace at once. The
  red border and the widget's icon follow. A running desktop picks the new rule up at the next
  `omabox up --interactive` or `omabox keys-to-box`.

## 0.3.0 — 2026-09-30

Agents see inside a box (`omabox lua`, `log`, `events`), restart an app in one step
(`run -d --replace`), move the pointer the way a hand does (`--steps`) and click with modifiers held
(`--mod`). Interactive boxes get SUPER keys that follow focus and your clipboard on demand, and
`--hyprland` runs a Hyprland build of yours in a box. Releases now carry a source tarball and its
checksum.

### Added

- **SUPER keys that follow focus into an interactive box**: `omabox keys-to-box -b NAME on` (or the
  keyboard button, or `f`, in the widget) sends SUPER keys to the box whenever its window has focus,
  and gives them back to your desktop when focus goes elsewhere, with no key to press. Per box, off
  by default, until the box goes down; SUPER+ALT+ESCAPE still passes them once, and in this mode is
  the way out until the box loses focus. While keys go to a box, its window's border turns the
  theme's red and the widget's icon lights up. `ls` shows the mode. A config reload of your Hyprland
  no longer leaves passthrough stuck on with nothing bound: the box puts it back within 2 s
  ([#22](https://github.com/diogochaves/omabox/issues/22)).
- **Agents inside [ai-jail](https://github.com/akitaonrails/ai-jail) drive boxes of their own**:
  `omabox broker on` (a systemd user socket) prints the lines to add to `~/.ai-jail`, and `omabox`
  in the jail then works as outside. A jail's boxes get no more than the jail: no network when it
  has none, only its project, only its own boxes, gone when it exits. No change to ai-jail
  ([#16](https://github.com/diogochaves/omabox/issues/16)).
- **Saves**: `omabox save SAVE` keeps a box's HOME (what its apps set up: signed in, a PIN, a
  library), and `up --from SAVE` / `run --from SAVE` start a box with it. Your Omarchy look is
  seeded on top as for any box. The box is paused for the copy, so a database is saved whole.
  `omabox saves` lists them (and which hold keyring secrets), `saves rm SAVE` deletes one. They live
  in `~/.local/share/omabox/saves`, private to you.
- **`omabox drag`**: press, move, hold, release, with `--window`/`--in` like `click` and `--shot` to
  see the drag while the button is down. `pointer --window` moves in a window's coordinates, and
  `down`/`up` default to the left button
  ([#25](https://github.com/diogochaves/omabox/issues/25)).
- **`run --env-file FILE`** hands a `dev.env`'s variables to the command, off the command line
  ([#30](https://github.com/diogochaves/omabox/issues/30)).
- **`shot --window SEL -g "X,Y WxH"`** crops a window in its own coordinates
  ([#27](https://github.com/diogochaves/omabox/issues/27)).
- **`up --hyprland PATH`** (and `run --hyprland PATH`) runs a Hyprland build of yours in the box
  instead of the installed one, to check a compositor change without installing it. A build linked
  against another aquamarine soname, or a file that is not an executable ELF, is refused before the
  box starts; `ls` and `windows` name the build, the box log has its version, and `up` warns when
  your `hyprctl` is another version ([#44](https://github.com/diogochaves/omabox/issues/44)).
- **`run -d --replace -- CMD`** restarts an app after a rebuild in one step: it stops what `run -d`
  started in the box with the same command (SIGKILL if it ignores SIGTERM for 5 s), waits until its
  windows are gone, then starts it again. Nothing else in the box is touched
  ([#29](https://github.com/diogochaves/omabox/issues/29)).
- **`run -d -q`** drops the "started in box" line, and **`run -d --print-log`** prints only the
  log's path, on stdout, for scripts ([#42](https://github.com/diogochaves/omabox/issues/42)).
- **A pointer that travels**: `click --steps N` and `pointer --steps N -- move X Y` (or `move X Y
  --steps N`) move there in N steps from where the pointer is, so what lies on the way is hovered
  and, under Omarchy's focus-follows-mouse, takes focus, as with a real mouse. `click` and `move`
  still jump by default ([#38](https://github.com/diogochaves/omabox/issues/38)).
- **Modifier clicks**: `click --mod ctrl` (shift, alt, super, altgr; `ctrl+shift`), and `--mod` on
  `drag` and `pointer`, hold modifiers down across the click, then let go, however omabox ends
  ([#25](https://github.com/diogochaves/omabox/issues/25)).
- The skill says the pointer's position is part of what a test sets up: where it starts, that
  `click` jumps, how to travel ([#43](https://github.com/diogochaves/omabox/issues/43)).
- **`omabox lua EXPR`** evaluates Lua in the box's Hyprland and prints what it returns (tables and
  Hyprland's objects as JSON), where `hyprctl eval` says only `ok`
  ([#40](https://github.com/diogochaves/omabox/issues/40)).
- **`omabox log`** prints or follows (`-f`) a box's logs: Hyprland's by default, the shell's, the
  apps', the latest `run -d`'s and more, `--grep RE`, `-n N`, a box that died too. `omabox path
  --logs` says where each one is ([#41](https://github.com/diogochaves/omabox/issues/41)).
- **`omabox events`**: every box records its Hyprland events (`activewindow`, `urgent`,
  `openlayer`, ...) from its start, timestamped. `--mark` says "from here" without clearing anything,
  `--since MARK` (or `30s`) reads from there, `--grep`, `--json`, `-f`, and `--until RE` waits for an
  event like `omabox wait` does ([#39](https://github.com/diogochaves/omabox/issues/39)).
- **`omabox clip`** hands your clipboard's item (text, or an image by its type) to an interactive
  box, once, and `clip --from-box` hands the box's back: for a password or a URL while you drive a
  box. With no `-b` it takes the box whose window has focus, so a key binding of yours pastes into
  the box you are in; the widget has **Paste your clipboard into the box** and **Copy the box's
  clipboard out** on an interactive box's row (`v`, `c`). Nothing keeps watching either clipboard; a
  password manager's "sensitive" mark goes along. Never for agents: refused in their sessions, under
  the guard, in ai-jail, and for headless boxes ([#23](https://github.com/diogochaves/omabox/issues/23)).
- **Release files**: each GitHub release carries `omabox-X.Y.Z.tar.gz` (the tag, without the demo
  media) and `SHA256SUMS`, made by `release.sh`, so a package can track omabox by them
  ([#52](https://github.com/diogochaves/omabox/issues/52)).

### Changed

- `shot -o DIR/FILE` makes DIR when it is missing, and `-g` also takes `X,Y,W,H`
  ([#27](https://github.com/diogochaves/omabox/issues/27)).
- `omabox pointer --hold` is refused: it never returned, and read like "hold the button"
  ([#25](https://github.com/diogochaves/omabox/issues/25)).
- An unknown command is one line pointing at `omabox help`, not the whole help
  ([#36](https://github.com/diogochaves/omabox/issues/36)).

### Fixed

- **`-b NAME` goes before the command too**: `omabox -b NAME windows` failed with "unknown command:
  -b" and the whole help. It now means the same as after the command, for every command that takes
  `-b`; the others (`ls`, `config`, ...) say in one line that they take none
  ([#36](https://github.com/diogochaves/omabox/issues/36)).
- **`wait window SEL` is satisfied when several windows match** (an app with one window per vault or
  document): it failed with exit 2. Any match answers it and the line names them all; `--focused`
  when one of them has focus. `--window` on `shot`, `click`, `keys`, `pointer` and `drag` still
  wants exactly one ([#37](https://github.com/diogochaves/omabox/issues/37)).
- An interactive box kept running after a close (confirm-close) comes back on the workspace it
  showed, with its windows, instead of a new, empty one
  ([#24](https://github.com/diogochaves/omabox/issues/24)).
- A box's bar shows workspace numbers when yours come from a plugin left out of the box: Omarchy's
  go where that plugin was, or after the menu when your bar has none
  ([#21](https://github.com/diogochaves/omabox/issues/21)).
- **Peeking at the test suite's boxes no longer fails it**: a peek you open from the bar widget (or
  `omabox peek`) while `test/run.sh` runs is noted as watched by you, and the checks it holds up
  (a box you watch is not reaped) are skipped, saying why. A peek the suite's own commands open, or
  one opened any other way, still fails it, and the message now names a peek of yours as a possible
  cause ([#45](https://github.com/diogochaves/omabox/issues/45)).
- **A box starts on an NVIDIA GPU just switched to its driver** (from `vfio-pci`, say): its
  `/dev/nvidiaN` did not exist yet and `up` stopped. omabox now creates it with NVIDIA's
  `nvidia-modprobe -c N` (no root needed), and says to run that when it cannot.

## 0.2.1 — 2026-09-29

`OMABOX=NAME` works under `omabox run`, `--window` finds apps by name, and a Qt app's logging reaches
its `run -d` log.

### Changed

- **`--window nautilus` finds `org.gnome.Nautilus`**: a bare word also matches the last part of a
  reverse-DNS class, whole (`naut` does not)
  ([#20](https://github.com/diogochaves/omabox/issues/20)).

### Fixed

- **`OMABOX=NAME` works in commands `omabox run` started**: they got the default box instead
  ([#19](https://github.com/diogochaves/omabox/issues/19)).
- **A Qt app's warnings and errors reach its `run -d` log**: Qt logged to the journal, which a box
  has none of, so the log stayed empty ([#26](https://github.com/diogochaves/omabox/issues/26)).

## 0.2.0 — 2026-09-29

Agents drive apps by their windows and wait for the screen instead of sleeping; every box gets a
network of its own, and each agent session its own box.

Much of this release is Tyler South's ([@btsouth](https://github.com/btsouth)): the network of its
own, the box per agent session, hidden interactive boxes that can still be shot, and the guard
keeping links off your desktop. Thank you, Tyler
([#2](https://github.com/diogochaves/omabox/pull/2), [#7](https://github.com/diogochaves/omabox/pull/7),
[#8](https://github.com/diogochaves/omabox/pull/8), [#9](https://github.com/diogochaves/omabox/pull/9),
[#10](https://github.com/diogochaves/omabox/pull/10), [#11](https://github.com/diogochaves/omabox/pull/11),
[#12](https://github.com/diogochaves/omabox/pull/12)).

### Added

- **Windows as targets**: `omabox windows` lists the box's windows (where, on screen or covered);
  `shot --window SEL` captures one window's own pixels, covered or on another workspace too;
  `click --window SEL X Y` takes window coordinates and focuses the window first when needed;
  `keys --window SEL` focuses it, then types. A selector never guesses: none or several is exit 2.
- **`shot --fit N`** scales a shot down; `click --in SHOT X Y` and `pointer --in` take the pixels of
  a cropped or scaled shot, so nobody does the arithmetic.
- **`omabox wait`** instead of `sleep`: until the screen holds still (`still`) or changes (`change`),
  a window or a shell layer is there or gone, or a command in the box succeeds. `keys`, `click` and
  `run -d` take `--wait`: they return once what they caused has settled, and say so when nothing
  changed. Exit 0, 124 at the deadline, 1 when it cannot be seen (never 0). A blinking caret and the
  cursor are not changes. Costs nothing while the screen is idle (`tools/still`).
- `omabox keys --pass VAR` types one of your variables (a password) without putting it on a command
  line, where the process list would show it.
- The peek window shows what the agent does for a few seconds: a ring that follows its pointer and
  clicks, and captions of the keys it types (secrets as `*`). Drawn over the view only, never into the
  box's screen or its screenshots.
- Each agent session gets its own box. In Claude Code, Codex, or an agent started with
  `omabox guard exec`, the default box name ends with the session's id (`myrepo-5cc72cdc`), so two
  agents in one repo no longer share a box or take each other's down. A session's box goes down when
  its agent exits, `--idle 0` or not (unless it is in use then; a `run -d` job does not count),
  instead of waiting out the 2 hour idle limit. A session resumed in a new process
  (`claude --continue`) takes over its box if it is still up. `-b NAME` and `OMABOX=NAME` work as
  before; `OMABOX_SESSION=` (empty) turns this off. Thanks to [@btsouth](https://github.com/btsouth) ([#2](https://github.com/diogochaves/omabox/pull/2), [#11](https://github.com/diogochaves/omabox/pull/11)).

### Changed

- `shot --active` is `shot --window active`: the window's own pixels, not a crop of the screen. With
  no focused window it exits 2, as a selector that matches nothing.
- install.sh checks that grim can capture a window (`-T`, grim 1.5).
- `shot` is about twice as fast (PNG compression level 1; files ~20% larger).
- The agent skill has rules for driving an app (look, act once, look again; never resend input not
  seen to land; set state directly) and a symptom → next step table; the details that are not about
  safety moved to `skill/reference.md`.
- Every box has a network of its own (pasta). A default box (`--net connected`; `--net host` still
  works) reaches the internet, your LAN and your host's servers, and you reach its servers. Across
  the box boundary use `127.0.0.1` and a server that listens on IPv4 (`127.0.0.1`, `0.0.0.0` or
  `::`): from a box, `localhost` is reset when the server listens on IPv4 only, and from one box to
  another it never works. A box's ports appear on your host's `127.0.0.1` only (never your LAN
  address), usually within a second of its server listening; a TCP port there also takes the UDP
  port of the same number. A connected box started inside another box has no network. Thanks to
  [@btsouth](https://github.com/btsouth) ([#8](https://github.com/diogochaves/omabox/pull/8)).
- Every box needs `passt` (`./install.sh` installs it) and, unless it is `--net isolated`,
  `/dev/net/tun`; `omabox up` says so at once. Started from a process with no_new_privs (some agent
  sandboxes, a systemd unit with `NoNewPrivileges=`), a headless box has no network, only a loopback
  of its own, and `up` says so; a `--net isolated` one is refused there. A box that is already up
  can still be used from such a process.
- Boxes that were up before you updated still share your network, and can still catch host X11
  apps, until `omabox down` (`omabox ls` shows them as `host`).
- Take your boxes down before going back to an older omabox: it lists a box started by this one as
  dead (unless it is `--net isolated`), and its `down` can leave that box running.

### Fixed

- An interactive box now starts on a machine with two GPUs whatever GPU the desktop renders on. It
  failed with "bwrap did not start" when the desktop's GPU was not the first render node, or when
  `OMABOX_RENDER_NODE` named another GPU (which now applies to headless boxes only). A box that dies
  while starting says so, with Hyprland's last words, instead of "bwrap did not start".
- `omabox up` run from another user namespace (some agent sandboxes, `unshare -Ur`) no longer
  takes a box that is up for a dead one, clearing its dir and leaving it running out of reach. It
  stops and says it cannot tell.
- `omabox up` no longer exits silently when git has no global `user.email`, as on a fresh machine,
  thanks to [@btsouth](https://github.com/btsouth) ([#7](https://github.com/diogochaves/omabox/pull/7)).
- The agent guard now refuses to open links and files on your desktop. `xdg-open URL` or
  `gh pr view --web` from a guarded agent handed the URL to a browser already running there, which
  opened a tab and could take focus. `BROWSER` and `GH_BROWSER` point at a stand-in that fails with a
  note, and Claude Code and `guard exec` put it first on PATH as `xdg-open`. Under Codex only `gh`
  and what reads `$BROWSER` are covered: a plain `xdg-open` there still uses the desktop's URL
  handler. After updating, `install.sh` offers to update the guard for the agents that have it
  (`omabox guard on` does it too). Thanks to [@btsouth](https://github.com/btsouth) ([#10](https://github.com/diogochaves/omabox/pull/10)).
- `omabox shot`, `wait`, `click` and `keys` work on an interactive box while its window is hidden on its
  workspace. The host now keeps drawing the window (at `misc.render_unfocused_fps`), and the error
  for a box started by an older version no longer suggests showing the window, which led an agent
  to switch the user's workspace before every screenshot. After you closed a box's window and kept
  the box running (`confirm-close`), its new window is only drawn while on screen: `click` and
  `keys` still reach it, but `shot` and `wait` get no frame while it is hidden. Thanks to [@btsouth](https://github.com/btsouth) ([#9](https://github.com/diogochaves/omabox/pull/9)).
- A headless box no longer captures X11 apps started on the host. Its parent compositor's Xwayland
  claimed the host's abstract `:0` X11 socket (or the next free one), and a host app (Steam) then
  opened in the box. An X server run inside a box (Xvfb) could do the same. Thanks to
  [@btsouth](https://github.com/btsouth) ([#8](https://github.com/diogochaves/omabox/pull/8)).
- A check in the test suite (`t_throwaway`, "no box left") counted other boxes than its own, thanks
  to [@btsouth](https://github.com/btsouth) ([#12](https://github.com/diogochaves/omabox/pull/12)).

## 0.1.2 — 2026-09-26

Apps installed inside a box start from the launcher, and pull requests get a check.

### Fixed

- Apps installed per user inside a box (a `DBusActivatable` desktop entry and its D-Bus service in
  `~/.local/share`) now start from the launcher, as on the host. Boxes set `XDG_DATA_HOME`,
  `XDG_CONFIG_HOME`, `XDG_CACHE_HOME` and `XDG_STATE_HOME` like an Omarchy session
  ([#4](https://github.com/diogochaves/omabox/issues/4)).
- A flaky check in the test suite (`t_widget`, "the viewer is started"), thanks to
  [@btsouth](https://github.com/btsouth) ([#3](https://github.com/diogochaves/omabox/pull/3)).

### Changed

- Pull requests run shellcheck in CI ([#6](https://github.com/diogochaves/omabox/pull/6)). The
  suite still needs a Hyprland session, so it stays a local step (CONTRIBUTING.md).

## 0.1.1 — 2026-09-25

NVIDIA GPUs, thanks to [@btsouth](https://github.com/btsouth) ([#1](https://github.com/diogochaves/omabox/pull/1)).

### Fixed

- Headless boxes now start and resize on NVIDIA GPUs with a render node, without exposing the host
  display or DRM card. A custom bar without a tray no longer holds startup at the tray check.
- On NVIDIA, startup checks for the screen resize helper (`wlr-randr`) before creating a box.

### Changed

- `install.sh` installs one more package, `wlr-randr` (NVIDIA boxes size their screen with it), so
  the next update may ask for sudo once. AMD and Intel boxes keep working without it.

## 0.1.0 — 2026-09-25

The first release.

### Added

- **Boxes**: `omabox up` starts a contained, invisible Hyprland + Omarchy desktop (Omarchy's
  Hyprland config and shell, your theme and bar) on a private screen and a private D-Bus session bus,
  in 3-4 s. `run`, `shot`, `keys`, `click`, `pointer`, `hyprctl`, `restart-shell`, `mode`, `gpu`,
  `env`, `path`, `down` and `ls` drive it.
- **Tests that touch the desktop**: `omabox run -- ctest ...` with no box up runs them in a throwaway
  box, the repo as a discarded overlay. `--pass VAR` hands the command one of your variables without
  putting it on a command line.
- **Box options**: `--size WxH[@HZ]|host`, `--plugin`, `--ro-bind DIR[:DEST]`, `--net isolated
  --allow PORTS` (no internet or LAN, only the listed host ports), `--env`, `--idle`, `--stock-bar`,
  `--systemd` (a real systemd user manager), `--xwayland`, `--no-shell`.
- **Seeing a box**: `omabox peek` (a live, view-only window of a headless box) and `omabox up
  --interactive` (a box as a window you use; SUPER+ALT+ESCAPE sends SUPER keys to it).
- **Settings**: `omabox config` for where windows open (`workspace`), `confirm-close` and the widget's
  `bar-icon`.
- **Bar widget** (`chaves.omabox`): the boxes on this machine, with Peek, Screenshot and Down, a New
  interactive box button and a Settings face.
- **Agent skill** for Claude Code, Codex, OpenCode, pi and Hermes, so agents do GUI work in a box.
- **Agent guard** (opt-in): `omabox guard on` gives agents' shell commands a display that does not
  exist, so a window opened by mistake fails instead of reaching your desktop; `omabox host -- CMD`
  for what you ask for on the real one.
- `install.sh` for a fresh Omarchy, with `--check`; `test/run.sh`, the regression suite.
