# What a box can and cannot touch

Your files, your session, your screens, your network: what a box gets of each, and what it is refused.
The rules behind this page, where each is enforced and its test: [SECURITY.md](../SECURITY.md). Back to
the [README](../README.md).

- **Your files**: the repo you run `omabox up` from, **read-only** at the same path (from a git
  worktree or submodule, its git dir in the main checkout's `.git` too, so git works there; inside
  ai-jail, a worktree's when the jail has that `.git` as a folder of its own, as `ai-jail --worktree`
  maps it), plus the dirs
  in `~/.config/omabox/ro-bind` (one per line) or `--ro-bind`; mise's toolchains (so `omabox run`
  finds node, python, uv as on the host), the `--plugin` and `--theme-dir` dirs, your fonts
  (`~/.local/share/fonts`, `~/.fonts`, at the same place in the box HOME; not in a `--clean` box,
  `--no-seed fonts` leaves them out) and your git `user.name` and `user.email`. Nothing else of your
  HOME. Refused whatever you pass: anything that
  is or contains HOME, `~/.config/omarchy` or `/tmp`, anything inside `~/.config/omarchy` but
  `plugins/` and `themes/` (`api-keys.env`, your hooks), the secret stores (`~/.ssh`, `~/.gnupg`, keyrings,
  `~/.password-store`, `~/.aws`, `~/.kube`, `~/.docker`, `~/.netrc`, `~/.git-credentials`, gh's,
  gcloud's, azure's and 1Password's `op` config; the coding agents' own, `~/.claude`, `~/.codex`, OpenCode's,
  pi's, Hermes' and Gemini's; the browsers' profiles of every channel (`~/.mozilla`, Chromium's, Chrome's,
  Brave's, Vivaldi's, Edge's, Opera's, `~/.pki`); editors' (`~/.config/Code*`, VSCodium's, Cursor's),
  Copilot CLI's and Grok's, Telegram's session, KDE's wallet, Shopify CLI's and wrangler's stores, shell
  histories, Omarchy's clipboard history, GitHub dashboard, AI usage and notifications
  (`~/.local/state/omarchy`), and any store moved by `GNUPGHOME`, `PASSWORD_STORE_DIR`,
  `DOCKER_CONFIG`, `CARGO_HOME`, `KUBECONFIG` or AWS's file variables), omabox's own saves and box HOMEs
  (`~/.local/share/omabox`, `~/.cache/omabox`), your runtime dir, `/run`, `/dev`, `/proc`, `/sys`.
- **Its HOME** is fake, seeded with your theme and shell settings (on Omarchy) and nothing secret
  (no API keys, keyrings or tokens; each file of the look is checked for what looks like a key, and one
  that does stays out, said), and `omabox down` deletes it with whatever a plugin or app
  changed there.
- **Its session**: a private session bus, its own accessibility (AT-SPI) bus and a throwaway keyring
  (secrets stored and read without prompts), no system bus, no real input devices, no audio unless `--audio` (then its own PipeWire, a
  speaker nobody hears and a silent mic; never your audio server or `/dev/snd`), no Xwayland unless `--xwayland`.
  `/usr`, `/etc` and `/sys` are read-only, with no `sudo`, pacman or polkit, so nothing in a box can
  install packages, system config or rules. Your host's processes are not visible from it.
- **Your seat**: a box never gets `/dev/dri/card*`, `/dev/input`, seatd, the system bus or your real
  `$XDG_RUNTIME_DIR`: that is what keeps its Hyprland off your real screens. An interactive box
  holds one already-open connection to your compositor, never its socket, so nothing inside can open
  windows on your desktop. Keys go the other way: what you type into its window, the box reads.
- **The network**: every box has one of its own. By default (`--net connected`) it reaches the
  internet, your LAN and your host's servers, and you reach its servers; with `--net isolated` it has
  only a loopback and the host ports you `--allow` (`omabox up --net isolated --allow 8081,8082`),
  and any `--addr` you give it on that loopback ([network.md](network.md)).
  `--net host`, only when you ask for it by name, is your host's network itself, for a tool that
  scans the real LAN (pasta answers for every address on a connected box's subnet): the box keeps
  its own seat, session bus and HOME, but its servers take your host's real ports (colliding with
  your services and other host boxes; nothing is forwarded), it sees your real interfaces (VPN,
  Docker bridges), its ARP and ICMP reach your LAN, and no port you protect is kept from it (so it
  does not start while you protect one). Not for code you do not trust; no `--xwayland` there.
  What reaches outside (API calls, uploads, changes to a server) is real, and `down` does not undo it.
- **Not a security boundary**: a box shares your kernel and GPU (a runaway app can load or hang it)
  and, by default, your network. Commands you run on the host, a project's `sudo ./setup` or
  `omabox host -- CMD`, are not boxed. For code you do not trust, use `--net isolated` at least,
  [ai-jail](ai-jail.md), or a VM. [SECURITY.md](../SECURITY.md) lists each rule that keeps a box
  off your desktop, where it is enforced and the test that proves it.

Mounts, ports and addresses, with their options: [network.md](network.md). What only your real machine
can test: [limitations.md](limitations.md). Running code someone else wrote:
[testing-a-pr.md](testing-a-pr.md#code-you-did-not-write).
