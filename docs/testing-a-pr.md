# Testing a pull request in a box

From a pull request's number to proof you can paste in it: the code before and after, its tests, two
screenshots and what differs between them. Nothing opens on your desktop. Back to the
[README](../README.md).

The example is an app built with CMake. Change `OWNER/APP`, `123` and the build commands to yours. An agent
can do all of this: give it the pull request's link and this page.

**Did someone else write the code?** Read [what a box does and does not protect](#code-you-did-not-write)
first.

## 1. Get both versions

A fresh clone keeps your own checkout, and any `.env` file in it, out of the box:

```bash
mkdir ~/pr-123 && cd ~/pr-123
git clone https://github.com/OWNER/APP before && cd before
git fetch origin pull/123/head:pr-123
git checkout --detach "$(git merge-base origin/HEAD pr-123)"   # where the pull request started
git worktree add ../after pr-123                               # the pull request
```

If it targets another branch than the default one, put `origin/BRANCH` in place of `origin/HEAD`.

## 2. Run the tests

```bash
cd ~/pr-123/after
omabox run --net isolated -- sh -c 'cmake -B build && cmake --build build && ctest --test-dir build --output-on-failure'
```

`run` starts a throwaway box, passes on the command's exit code and takes the box down. The tests can
write in the repo: those writes are thrown away. Run it in `before` too. A test that fails in both is not
the pull request's fault.

The box has your system's compilers and libraries. If the build downloads its dependencies, leave out
`--net isolated`; the box then reaches the internet, and your LAN and local servers too.

## 3. Take a shot of each

One box for each version, side by side:

```bash
cd ~/pr-123/before
omabox up before --stock --net isolated --overlay "$PWD"
omabox run -b before -- sh -c 'cmake -B build && cmake --build build'
omabox look app -b before -o ../before.png -- ./build/app

cd ~/pr-123/after
omabox up after --stock --net isolated --overlay "$PWD"
omabox run -b after -- sh -c 'cmake -B build && cmake --build build'
omabox look app -b after -o ../after.png -- ./build/app
```

- `--stock` is Omarchy as a new user has it, without your theme or your name. Without Omarchy, leave it
  out.
- `--overlay "$PWD"` lets the build write in the repo inside the box. Your copy does not change.
- `look app` saves the window's screenshot and lists the errors the app printed. It exits 1 if there were
  any.

If the change is behind a click, go there in both boxes, then take the shot:

```bash
omabox controls -b after --window app             # what can be pressed
omabox press Settings -b after --window app       # prints what changed
omabox shot -b after --window app -o ../after.png
```

Then compare the two:

```bash
cd ~/pr-123
omabox check diff before.png after.png --report report.png   # exit 0: same; 1: the regions that differ
```

For something that moves, record it: `omabox record -b after -o after.mp4 --show-input -- keys ctrl+comma`.

When you are done: `omabox down before`, `omabox down after`, and delete `~/pr-123`.

## Omarchy, a plugin, a theme

These replace the build and `look app` in step 3. The rest is the same.

| The pull request changes | Run |
|---|---|
| Omarchy itself | `omabox up after --stock --net isolated --omarchy ~/pr-123/after`, then `omabox shot -b after -o after.png` |
| A bar plugin | `omabox look plugin ~/pr-123/after --open --fresh --stock --net isolated -o after.png` |
| A theme | `omabox look theme ~/pr-123/after --fresh --net isolated -o after.png` |
| A Quickshell shell | [Trying someone else's shell](trying-a-shell.md) |
| Hyprland | `omabox up after --hyprland PATH`, with the build's path ([usage](usage.md#a-hyprland-change)) |

With `--omarchy` the box uses the checkout's config, shell and commands. Files Omarchy installs elsewhere,
such as those in `/etc`, stay your system's.

## 4. Put the proof in the pull request

Drag `before.png` and `after.png` into the comment box on GitHub, and paste this with your own results:

```markdown
Tested in an isolated Hyprland desktop (omabox VERSION), not on real hardware.

- Commit: abc1234, compared with def5678
- System: Omarchy VERSION, Hyprland VERSION, 1920x1080 at scale 1
- Tests: `ctest`, 34 passed; the same before the change
- Steps: opened Settings, turned on Dark mode, restarted the app
- Result: the setting is kept. Before the change it was lost.
- Not tested: a real monitor, suspend

Before | After
--- | ---
(before.png) | (after.png)
```

A real one, with the change and the branch it targets in a box each:
[omacom/omarchy#22454](https://github.com/omacom/omarchy/pull/22454).

`omabox --version`, `Hyprland --version`, `omarchy version` and `git rev-parse --short HEAD` give the
values.

- **Look at every image before you post it.** A window's title or a terminal can show a folder's path, with
  your user name in it.
- **Say what you did not test.** A box has no real monitor, no suspend and no real input devices
  ([limitations](limitations.md)).
- **Read the project's rules on AI first.** Some want a person to write and post.

## Code you did not write

A pull request is a stranger's code until you have read it. **Read the diff first**, build files and test
scripts included. Then:

- **Build it in the box, never outside.** `cmake`, `make`, `npm install` and `cargo build` all run code
  from the repo. On your own terminal they run as you, with all your files.
- **Keep `--net isolated`.** Without it the code reaches the internet, your LAN and the servers on your
  machine.
- **Use a fresh clone.** The box can read the whole repo it starts from, `.git` and untracked files
  included. From a git worktree, it reads the main checkout's `.git` too.
- **Mind your agent.** An agent started inside the checkout may follow the instructions in it
  (`AGENTS.md`, `CLAUDE.md`), and those came with the pull request. Start it in another folder.

| A box keeps the code from | A box does not |
|---|---|
| your screen, pointer and keyboard | protect your kernel or GPU: it shares both |
| your HOME, keys and browser profiles | close the network, unless you pass `--net isolated` |
| your other programs, and `sudo` | hide the repo and the folders you mount |
| changing the repo, or your system's files | stop code written to escape |

A box is **not a security boundary against a hostile program**, as [SECURITY.md](../SECURITY.md) says. If
you would not run the code on your machine at all, use a VM. Keep omabox up to date too: security fixes
come in new releases, and `omabox doctor` says when there is one.
