# Security

omabox promises one thing: a box never reaches your real desktop. Its Hyprland does not get your
screen, keyboard or mouse; its apps do not see your HOME, your secrets or your session; and the
commands that drive a box do not land on your desktop instead. This page lists each rule behind that
promise, where omabox (`crates/omabox`, the binary `bin/omabox` is; or a tool) enforces it, and the
test in `test/run.sh` that proves it.

## Reporting a problem

Report a way around any rule below privately, through GitHub's
[private vulnerability reporting](https://github.com/diogochaves/omabox/security/advisories/new),
not in a public issue. Say what you ran, what the box reached and your versions (`omabox --version`,
`Hyprland --version`, `omarchy version` or your distribution). Only the latest release gets fixes.

## What omabox is not

A box is **not a security boundary against a hostile program**. It shares your kernel and your GPU
(a runaway app can load or hang either), and by default your network: it reaches the internet, your
LAN and the servers on your host's loopback (and, through the host's other addresses, any server of
yours listening on all of them), but for the ports you protect (S10); with `--net host`, which you
ask for by name, it is on your network itself (S5). It reads what you mount into it. The rules below
keep a box from reaching your desktop, by mistake or through an app that misbehaves. They are not a
defence against code written to escape. For code you do not trust, use `--net isolated` at least,
[ai-jail](https://github.com/akitaonrails/ai-jail), or a VM.

Commands you run on the host are not boxed either: a project's `sudo ./setup`, or `omabox host --
CMD`, which runs on your real desktop on purpose. One command of an agent's puts something there
itself: `omabox ask`, one notification with a fixed title and one fixed button that lends you the box
(S13).

## The rules

A change that adds to a rule or weakens it updates its section; what no test checks yet is in the issues of the
[Hardening](https://github.com/diogochaves/omabox/milestone/10) milestone.

The tests are proven the other way too (#592): `test/mutants.tsv` names, for every rule, checks
whose patch in `test/mutants/` takes them out, and the tests that must then fail; `test/mutants.sh`
applies each in a throwaway worktree, builds it and runs them before every release, after the same
tests have passed without a patch (the baseline). A test that passes with its check gone (MISSED),
or skips a check its entry does not excuse, is fixed before the release, and so is an entry whose
patch no longer applies. A check added to a rule gets an entry there.

### S1. Hyprland never gets your seat.

Hyprland tries DRM first, so a box gets a GPU render node (`renderD*`, plus NVIDIA's `/dev/nvidia*`
nodes for it; `/dev/nvidia-modeset`, NVIDIA's mode-setting interface, only when the box starts with
every connector of every NVIDIA card `disconnected`, #580; a screen plugged in while it runs does
not take it back, and on a card no compositor drives the kernel's `disconnected` can be older than
the cable, #582) and never `/dev/dri/card*`, `/dev/input`, `/run/seatd.sock`, the system bus or your
`$XDG_RUNTIME_DIR`.

Its runtime dir is one of its own, at the same path. `up --polkit`'s system bus is a dbus-daemon of
the box's own in that runtime dir, on which no name can be owned but polkit's own; a stand-in polkit
authority takes it first, lets nobody replace it, and decides nothing for any service. That bus is
the box's: every process in a box has one uid, so one that ends the stand-in can take its name, and
what omabox says of its answers is the box's, said as S7 says.

**Enforced in:**

- `up`'s bwrap arguments (a fresh `/dev`, no host `/run`);
- `render.rs`'s `render_node`/`render_nodes` accept only `/dev/dri/renderD[0-9]+`. By construction:
  `bwrap.rs`'s `Bwrap` checks every bind's source and destination against the seat's paths (its
  plain `words` refuse every bind-like word of bwrap's, in a release build too; a source in the box
  dir skips the check, so a box dir that is, holds or resolves to `/`, HOME, the runtime dir or a
  seat path is refused: finding 607) and takes devices only as render nodes and NVIDIA's own nodes
  (`DevNode`, `render.rs`'s `RenderNode`, `NvidiaDev`), the one card path only as the box dir's
  empty placeholder file; and `up` reads the started box's mountinfo back once its Hyprland is up
  and ends it if a seat path is there by where it is or by what it is: a mount point that is a seat
  path, any mount point under the runtime dir's path, a mount whose source (named through omabox's
  own mountinfo by its device and root) is a seat path or holds one at whatever destination, a card
  in its `/dev/dri` that is not the empty placeholder, a mounted card or input device by its number;
  or if its mounts or omabox's cannot be read (`up_box.rs`'s `seat_check`: `seat_mounts`,
  `dri_seat`, `seat_rdev`), for every box it starts

**Proven by:**

- `t_main`: "no /dev/input", "no DRM card node", "no seatd socket", "no system bus", "the runtime
  dir is the box's own, not yours";
- `t_polkit`: no /run/dbus, its bus in its runtime dir, pkcheck refused, no other name owned;
- `t_seat_check` (a mount under a stand-in runtime dir ends the box);
- `bwrap.rs`'s `check_bind_is_the_oracle`, `no_seat_path_gets_through` and
  `box_dir_never_covers_the_seat`, `up_box.rs`'s `up_options_never_bind_the_seat` (proptests biased
  to the seat's paths, the own roots and the runtime dir, every mount word read by an oracle written
  apart from the code it checks);
- `up_box.rs`'s `seat_mounts_finds_the_seat_by_source_and_place` (mountinfo fixtures: `/dev/dri`
  bound whole, seat paths at other destinations, mounts in the runtime dir),
  `dri_cards_must_be_placeholders`, `seat_devices_by_number`;
- `t_main`'s NVIDIA branch: nvidia-modeset in the box only while `nvidia_screens_off`, never with a
  screen connected (its own sysfs read);
- `render.rs`'s `nvidia_screens_off_only_without_a_screen`

### S2. The box HOME is fake and holds no secrets.

It starts from `/etc/skel` and gets your Omarchy look (theme, terminal configs, branding, menu
extensions) and git's `user.name`/`user.email`; a plain box (`up --desktop plain`) gets git's name
and email alone. A stock or clean box (`up --stock`, `--clean`, without `--keep identity`) gets
`user` / `user@omabox` in their place, and its login name and hostname are `user` and `omabox` too
(#570), so a shot of it names nobody.

Every file of that look (terminal configs, branding, themes, the current theme, Hyprland toggles,
menu extensions) is checked for what looks like a key, token or password before and after it is
copied; one that does, or another over 1 MiB (8 MiB in `extensions/`), stays out and `up` says so;
pictures and videos go in unread.

A desk box (`up --desktop desk`, #321) gets a plain box's HOME, made in its own folder as every
box's, at your HOME's own path in the box instead of `/home/sbx`, so a desktop's settings that name
files by absolute path find them there; none of your real HOME's files are in it but the copies of
your desktop it is given: your Hyprland config's folder, the config and state of each desk shell
found (by `--shell`, the commands your Hyprland config starts, or its unit under the session
targets' `.wants`) and the wallpapers they show (where a shell's profile says it keeps them, and the
pictures your config's `swww`, `swaybg` or hyprpaper names; nothing else a copied file names), each
a file of the box's own.

That copy follows links (a stow or home-manager setup) only where `refuse_src` allows (S3), never
past a secret's name on the way, keeps a link into `/usr` as a link, stops at a loop or 8 folders
deep, has caps (1 MiB a file, 8 MiB and 500 files for the Hyprland config, 16 MiB and 2000 for each
shell, 32 MiB, 128 MiB and 32 files for images, 160 MiB in all; a part stops at its cap, and the
copy at 30 s), and deletes each copy that holds what looks like a key, token or password (images by
their magic aside); what it leaves out, it says, and box.json's `desk_copy` lists.

A shell whose folder is a Quickshell config (a `shell.qml` in it) is a program, and its source is judged as source
(#628): QML, JavaScript, shaders, and the `.json` files of a folder named for translations. No such file stays out for its
name, and a word like `password` given a value keeps one out only when the value is one quoted run of 16 or more
characters; every other shape above (tokens, private keys, environment variables set to a value, URLs with a password)
still does. So a short password typed into a shell's own source does go into its desk box.

A Hyprland config that may not go in, or a `hyprland.lua` (or a module it requires) that could not
be copied, fails `up`. What the host then reads or edits in the box HOME (a shell's wallpaper keys,
its idle timeouts turned off) is opened from its folders held open, never through a link a save left
there. omabox's own links in a desk box's HOME are relative, so on the host they lead into its
folder, not your HOME. Never `api-keys.env`, keyrings, tokens or the rest of your git config.

In the look an Omarchy box is seeded from (a theme, terminal configs), a link into the box HOME, to
what you cannot write (`/usr/share/omarchy`), to a device (`/dev/null`) or to a folder you can write
outside your HOME stays a link; one into your HOME, or to a file you can write, becomes a copy of
that file when the desk copy's rules would copy it (a regular file, `refuse_src` and no secret's
name on its way, a picture up to 32 MiB or another file up to 1 MiB with nothing that looks like a
key; 64 files and 128 MiB in one `up`), else it is removed and `up` says so (#448): the box HOME on
the host, which `path --home` hands to an agent's file tools, holds no link into your HOME.

A link is judged by where the host resolves it from its place in the box HOME (each link on the way
followed, a missing part as written), never by its target's text: one landing in your HOME or in a
folder that holds it (`/`, `/home`) leads out (finding 752), and so does one to what you can write
among your session's live sockets and secrets (`refuse_path`'s places: the runtime dir, `/run`,
`/dev/shm`, `/tmp`'s socket folders; a missing file there too) or one whose way passes through
`/proc` (`/proc/self/cwd`, `/dev/fd/N`, `/proc/PID/root`: where it ends depends on the process that
follows it), each left out and said for what it is (finding 756); a `--plugin` linked to its own
folder (`.config/omarchy/plugins/ID`, to the folder box.json records for that plugin, which the box
has at that same path through the repo `up` runs from, a same-path `--ro-bind` or an `--overlay`) is
the box's own view and stays; any other link into those (a repo file, the plugin's folder under
another name) is judged as the rest, since on the host they are your writable folders (finding 758).

`up --from` a save puts the whole restored HOME through the same pass, whatever box it is restored
in, and so does `--seed` for a folder's links; a file the pass or the extensions check copies is
checked again once copied. The pass walks `.config` and `.local` first, then the other dot folders,
then the rest, up to 200,000 entries and 64 folders deep; past that it says where it stopped and the
links beyond are not checked.

`path --home` warns of any link there that the pass would take out, by the same rule (one helper,
`homelinks.rs`'s `View::judge`), up to 50,000 entries and 32 folders deep (agents call it often),
saying where it stopped if it did (one planted after `up`), but `--theme-dir`'s, which is live by
your ask. Your real HOME is not mounted. A command in a box starts from an empty environment: a host
variable goes in only when you name it (`--env`, `--pass`, `--env-file`).

The box's command log (`log commands`, #447), on the host beside the box dirs where no box reaches
it, holds no typed text, password or environment value: an option's value only when the option is on
its list of names, paths, windows and times, `--env`'s and `--detail`'s as their names, any other as
its length; a hidden value is taken out of the error line too.

A text given to `press --text -` on stdin is in no output, error, log or record of that call but as
its length, also where the app copies it (`hide.rs`, finding 939), a label it changed among them (#701: nor is
what goes into a password field any other way); `controls.json` keeps no field's
value. A jailed caller's lines, the broker's refusals of its calls among them, go only into the logs
of its own jail's boxes, never the user's or another jail's, and a name a jail merely typed gets no
log.

`tree` (its text view, `--json`, `--find` and `click --find`) never reads a password field's text,
only its length, said `(hidden: N characters)`, whatever the toolkit masks, nor anything of a node
whose role it could not read, nor any name, text or value of a node under either; `--wait --tree`
says only that such a field's text changed (#586).

**Enforced in:**

- `seed.rs`'s `seed_home` (`seed_plain` for a plain box; `seed_git` and `up_box.rs`'s
  `clean_identity` for a stock or clean box's names, #570), `seed_copy` and `SEED_ALLOW`, the one
  list of what of your HOME a box may be seeded from (besides `--seed`, `--desk-shell`'s files and a
  save), each file of the look `seed_copy_look` copies (terminal configs, branding, themes, the
  current theme, toggles) and of a plugin's settings (`extensions/`) checked for what looks like a
  key, token or password, as `--desk-shell`'s files are (`content_held_back`: one over 1 MiB held
  back unread, 8 MiB in `extensions/`, findings 758 and 798; pictures and videos unread);
- a desk box's copy in `deskcopy.rs`'s `copy` (each file through `seed.rs`'s `copy_file_in`, its
  folder held open; `desk_box_name_refused`, `desk_content_refused` on the copy; `held_parent` for
  `idle_edit` and `key_paths`; the walk's `halted`), `seed.rs`'s `link_target` and `home_links_out`
  (also after `seed_copy_in` and over a restored save), `cmd/path.rs`'s `real_home_links`, both by
  `homelinks.rs`'s `View` and `walk_links`;
- a desk box's path from `upspec.rs`'s `desk_home` (your `$HOME` as written, absolute, clean, never
  `/` or the box's own system), recorded in box.json and read back by `boxes.rs`'s `box_home`;
- `cmdlog.rs`'s `redact` (`KEEP`, `NAMES`; anything else a length) and `scrub`, its log opened with
  no link followed, a regular file only;
- `cmdlog.rs`'s `callers` (a jailed caller's boxes), `refused` (the broker's refusals, from
  `broker_side.rs`'s `check`);
- `tools/tree/tree.c`'s `text_of` and `secret_role` (a password field's Text asked its character
  count only, its Value not read) and `walk`'s `secret` (nothing of a node under one read),
  `treediff.rs`'s `diff`

**Proven by:**

- `t_main`: "real HOME invisible", `t_stock` and `t_clean` (a stock and a clean box are user@omabox:
  id, hostname, USER, passwd, git; `--keep identity` yours), `neutral_git_identity`,
  `hostname_by_identity`, `t_desk_home` (at your real HOME's path: the box's HOME is its own folder
  by device and inode, no entry of your HOME is in it, launch.sh mounts nothing from at or above
  your HOME and only the box HOME's folder at it), `t_desk_home_standin` (a stand-in HOME's marker
  and `.ssh` not in the box, what `--seed` named there in it), `t_desk_home_linked` (a HOME reached
  through a link: the box's own at both paths, and from the host through `/proc/PID/root`), `t_desk_dms` (DankMaterialShell's
  wallpaper found at the HOME's path), `t_desk_copy` (a stand-in desk's config through a stow link,
  its shell's state and wallpaper copied, none a link; a link to `.ssh`, a 2 MiB file and one whose
  `hl.env` sets a key left out, said; the host's files unchanged by a write in the box),
  `t_unit_desk_copy` and `deskcopy.rs`'s tests (`follows_dotfile_links`, `keeps_usr_links`,
  `refuses_secrets_through_links`, `loop_and_depth`, `caps`, `caps_stop_the_walk`, `a_shells_source_is_judged_as_source`,
  `named_images_found` (a bind's `~/Downloads` stays out), `omarchy_wallpaper` (a relative link),
  `idle_edit_follows_no_link`, `desk_names`, `refusals`), `t_desk_idle_links` (a save's links at the
  idle edit's temp name and on its way: the stand-in HOME's files untouched), `t_desk_wallpaper`
  (`path --home`'s warning), `path.rs`'s `real_home_links_found`, `homelinks.rs`'s
  `links_judged_by_where_they_resolve`, `what_else_leads_out`, `only_a_linked_plugin_is_the_boxs`
  and `walk_says_where_it_stops`, `seed.rs`'s `home_links_by_resolution`, `t_desk_idle_links` (a
  desk box restoring a save with a link to `/` and one through it);
- `upspec.rs`'s `desk_home_validation`, `boxes.rs`'s `box_home_defaults`;
- "no api-keys.env in the box HOME", the whole box HOME read for a file of your secret stores or
  keyrings and for a key's or a token's shape, a box command's environment for what the caller did
  not name;
- `seed.rs`'s `seed_copies_as_bash` (a linked folder copied without its hidden files or `.git`, a
  link inside kept a link with nothing of its target in the box HOME) and `seed_copy_links_out`,
  `t_theme_links` (a stand-in HOME's linked wallpaper a copy the box sees, a link to a password gone
  and said, `path --home` silent, a planted link named, a link to `/` and one through it named, then
  a copy and those two gone after `up --from` a save holding them; a `--seed` folder's links into
  your HOME and to `/` gone; its links to `/dev/null` and a folder you can write outside HOME kept,
  unsaid, a file there a copy; a link planted through `/proc` named by `path --home`),
  `t_plugin_link` (`path --home` silent on the linked plugins, a box-planted link to a repo file and
  one into a `--ro-bind` named), `t_desk_copy`'s `--seed` folder (`/dev/null` and a writable folder
  kept, unsaid);
- `t_extensions_secret`;
- `seed.rs`'s tests (`extensions_big_file_held_back`, `look_copy_holds_keys_back` (a kitty.conf's
  `env` key and a text file over 1 MiB held back; a theme's PNG and MP4 over 1 MiB copied),
  `plain_home_has_no_omarchy`, `content_refused` (Hyprland's `hl.env`/`env =` forms, a call over
  lines, names with `_ID`/`_2`/`_V2` and `_PASS`/`_PW`, Lua's `["NAME"] = "VALUE"`, AWS's secret,
  providers' token shapes and JWTs, a URL's password or key, ordinary desktop lines let in),
  `names_refused`);
- `t_plain` (no Omarchy look in a plain box's HOME);
- `t_press_says` (a label that shows what a password field was given: now, and after the next one);
- `t_press_answers` (`press --text -` into plain fields: the outputs, `controls.json`, the log; on a
  combo box: no command line), `t_cmdlog_secrets` (`keys -t`, `--env`, `--pass`, `--accept` and an
  unknown option's values planted, none in the box dir, its HOME or the log), `cmdlog.rs`'s
  `every_value_option_is_chosen`, `typed_text_is_its_length_only`, `env_and_details_by_name_only`,
  `hidden_values_leave_the_error_line`, `appended_in_order_and_begun_anew_past_its_cap` (a link in
  the log's place neither written through nor read);
- `t_unit_broker_side` (a jail's refusal in its own box's log only: none for the user's box, another
  jail's or a name nothing has);
- `t_tree_password` (a value typed with `keys --pass` into GTK 4's and Qt's password fields: in no
  `tree`, `--all`, `--json`, `--find`, `click --find` or `look` output, nor their bullets, nor in a
  child of the Qt field that shows it; its length said), `t_wait_tree_diff`, `treediff.rs`'s
  `never_a_password`

### S3. Secrets and live sockets are never mounted or copied in.

`--ro-bind`, `--overlay`, `--plugin` (and `plugin add`), `--theme-dir` and `--seed` refuse anything
that is or contains HOME, `~/.config/omarchy` or `/tmp`, anything inside `~/.config/omarchy` but
`plugins/` and `themes/` (`api-keys.env`, your hooks), and anything inside or containing `~/.ssh`,
`~/.gnupg`, keyrings, `~/.password-store`, `~/.aws`, `~/.kube`, `~/.docker`, `~/.netrc`, git's
credential files, gh's, gcloud's, azure's and 1Password's `op` config, package registries' and cloud
and vault CLIs' credentials (`~/.npmrc`, `~/.pypirc`, cargo's, rclone's, `~/.vault-token`, sops' and
age's keys, terraform's, glab's, hub's, doctl's, OCI's), editors' agents' (Copilot's, Cursor's),
Bitwarden's, Signal's and Thunderbird's, Omarchy's own state (`~/.local/state/omarchy`'s clipboard
history and its pictures, GitHub dashboard, AI usage, agents' accounts and notifications), the
browsers' profiles of every channel (`google-chrome*`, `chromium*`, `microsoft-edge*`, `vivaldi*`,
`opera*`, Brave's, `~/.mozilla`, `~/.pki`), the Code family's (`Code*`, VSCodium's, Cursor's) and
Copilot CLI's, Grok's, Telegram's session, KDE's wallet, Shopify CLI's and wrangler's stores, the
shells' histories, and the stores their variables move (`GNUPGHOME`, `PASSWORD_STORE_DIR`,
`DOCKER_CONFIG`, `CARGO_HOME`'s credentials, `KUBECONFIG`'s files, `AWS_SHARED_CREDENTIALS_FILE`,
`AWS_CONFIG_FILE`, as `CLAUDE_CONFIG_DIR` and `CODEX_HOME`), omabox's own saves and box HOMEs, the
runtime dir, `/run`, `/dev`, `/proc`, `/sys` or `/tmp`'s socket dirs.

The one place under `/run` that may go in (#587) is a drive udisks mounted for you,
`/run/media/NAME/DRIVE` and what is in it, NAME the passwd entry's for your uid (never `$USER`),
every part after it a plain name (no `.`, `..` or empty part), as a source (resolved first) and as a
destination; `/run/media` and `/run/media/NAME` themselves, another user's drives and the rest of
`/run` stay refused.

A path is checked as named and where its links lead, so a link to a secret, or a secret's link to a
file elsewhere, is refused too. A desk box's copy of your desktop (S2) puts every link it follows
through the same check, and its Hyprland config's folder too: one that leads into those fails `up`,
one inside it is left out and said. `--seed` never writes through a link already in the box HOME.

Nothing is mounted over the box's own system dirs, runtime dir, `/tmp` or HOME (`/home/sbx`, or a
desk box's at your HOME's path).

Inside a desk box's HOME only the repo, your fonts, `--ro-bind`, `--overlay` and a jail's covers go
in, read-only: never at the HOME or above it, never over omabox's own files there (`events.log`,
`run-*.log`, `gdb.log`, `.cache/omabox-record`, `.config/omabox`, `.config/omarchy/plugins`), never
through a link in the box HOME's folder on the way (one from `--seed` or a save would lead bwrap out
of the box), and never inside another mount there (bwrap would reach it through that folder's
links), but a same-path one whose path is its own resolved path (a repo's git dir).

Anywhere else, a mount below an earlier one is refused when a link in that one's folder is on its
way or at it (bwrap would follow it in the box, over its system dirs, finding 801). A refused mount
fails before a box dir is made; a link in a mount's way (in the box HOME, or inside another mount)
is found once the HOME is seeded, and fails the start before the box runs.

The repo `up` runs from goes in whole, its `.env` and `.git/config` included; for code you don't
trust, use ai-jail, whose hidden paths stay hidden in the box (S9).

**Enforced in:**

- `repo.rs`'s `refuse_src`, `upspec.rs`'s `refuse_dest` (with the box's HOME: `/home/sbx` or the
  desk box's; `seed_copy` also skips what `refuse_src` refuses, and `deskcopy.rs`'s walk every link
  it would follow);
- every named mount through `bwrap.rs`'s `user_ro`;
- `up`'s check for a link in a mount's way under the box HOME, before launch;
- `bwrap.rs`'s `nested_in_home` and `link_through_mount` (every `user_ro` and `tmp_overlay`, through
  the innermost earlier mount; `refuse_dest`'s system dirs include `/sbin`);
- `repo.rs`'s `on_user_drive`, the one exception to `/run` in both `refuse_path` and `refuse_dest`

**Proven by:**

- `t_unit_mount_rules`, `repo.rs`'s `user_drive_alone_under_run` and `upspec.rs`'s `dest_user_drive`
  proptest (a drive's paths allowed; `/run/media`, `/run/media/NAME`, another name's, a way out by
  `..`, `.` or an empty part, and the seat's paths refused);
- `t_user_drive` (a stand-in drive in a mount namespace of the test's own: `up` and a throwaway
  `run` from a repo on it, the seat's paths under `/run` still refused as source and destination);
- `t_unit_refusals` (a `--ro-bind` below another through its link to `/usr`: refused, said, no box
  process), `repo.rs`'s `secret_paths_are_refused`, `credential_stores_refused`,
  `omarchy_state_refused` and `store_families_and_variables_refused`;
- `t_unit_desk_copy` (a Hyprland config leading into `~/.gnupg` refused, links into `.ssh` and to a
  secret's name left out), `deskcopy.rs`'s `refuses_secrets_through_links`;
- `t_desk_home_standin` (your HOME, a mount at it, above it and at its `.config/omabox` refused; a
  mount inside a desk HOME read-only at its path; one under a link `--seed` put in the box HOME
  refused, nothing made where the link led);
- `bwrap.rs`'s `no_bind_inside_another_in_the_home` and `no_bind_through_a_link_in_another_mount`;
- `upspec.rs`'s `refuse_dest` proptest, over both HOMEs (`/sbin` among its system dirs)

### S4. Host code is read-only.

`/usr`, `/etc` and omabox's own files are read-only binds. A repo is mounted read-only at its own
path, or, for `omabox run` with no box up, as an overlay whose writes are thrown away. The only
writable host folders are the box's own HOME and runtime dir (a desk box's HOME too is its own
folder under `~/.cache/omabox`, mounted at your HOME's path; your HOME, or a folder holding it, is
never a writable source).

An `up --home-ram` box's HOME (#520) is a tmpfs of its own, capped at its size, mounted by omabox's
holder in a user and mount namespace of the user's own (their uid and gid mapped to themselves),
which the box is started in: no host folder is writable through it, and the host reaches it only
through that holder.

A plugin added to a box that is up (`plugin add`) is mounted read-only, nosuid and nodev as
`--ro-bind` is, by omabox in the namespace that owns the box's mounts, which the box's processes
have no capability in: only into the mount namespace and owner `up` recorded as bwrap's before
anything of the box ran (a box that had its PID 1 unshare namespaces of its own is refused).

A `--hyprland` folder is mounted read-only at its own path like `--ro-bind`'s; its library dir (as
`/opt/omabox/lib`) and its `hyprctl` (over `/usr/bin/hyprctl`) are read-only binds under the same
refusals (`checked_ro`).

**Enforced in:**

- `up`'s `--ro-bind` and `--tmp-overlay` arguments: `bwrap.rs`'s `Bwrap`, whose only writable binds
  are the box's runtime dir, HOME and (`--systemd`) cgroup, its `own_rw` refusing a source at or
  above your HOME;
- `latemount.rs` (`plugin add`'s mount, its checks bwrap.rs's `checked_ro`);
- `homeram.rs`'s `holder_main` and `up_box.rs`'s `launch_script` (`--home-ram`'s holder, and
  `homeram.rs`'s `enter_main`, `omabox _homeram-enter`: the box started in the holder's namespaces
  through a pidfd checked as the recorded holder, never a pid that may be reused)

**Proven by:**

- `t_home_ram` (the box's HOME the capped tmpfs; a write past it fails in the box);
- `t_main`: "repo read-only";
- `t_desk_home`: the repo read-only at its path inside a desk box's HOME, and the only bind at your
  HOME's path the box HOME's folder;
- `bwrap.rs`'s `own_rw_refuses_real_home`;
- `t_throwaway`: "host checkout unchanged";
- `t_hyprland_folder`: a `--hyprland` folder read-only, its hyprctl and aquamarine the box's;
- `t_plugin_add`: a plugin added later read-only, nosuid, nodev, the box unable to unmount or
  remount it, a link in its way refused, a mount namespace other than up's refused;
- `latemount.rs`'s `only_the_namespaces_up_recorded`;
- `t_run_options`: an `--overlay` written over (a file changed, removed and renamed, a folder and a
  link made, a mode changed), each write seen in the box and the host folder as it was;
- `bwrap.rs`'s `binds`

### S5. Each box has its own namespaces and network.

pid, IPC, UTS and network namespaces of its own, so its Xwayland cannot take your X11 socket;
omabox's own tools in a box join its network too. A connected box's servers are forwarded to your
host's 127.0.0.1 only, never the LAN. An isolated box has a loopback and the `--allow` ports,
nothing else.

The one exception is `--net host` (#313), only when you name it (never a default; no config key
picks it): that box keeps its pid, IPC and UTS namespaces, seat, session bus, runtime dir and HOME,
but shares your network namespace, so its servers take your host's real ports, it sees your
interfaces and LAN, and it reaches your abstract sockets.

Its X server would be your host's, so `--xwayland` is refused there; so are `--allow`, `--addr`, a
desk box (`--desktop desk`: your own programs at your HOME's path would meet your session's abstract
sockets), a jailed caller (S9) and a protected port (S10).

**Enforced in:**

- `up`: bwrap's `--unshare-*`, pasta's arguments: `net.rs`, whose isolated mode carries its allow
  list;
- `up.rs`'s refusals for `host`, `up_box.rs`'s `launch_script` (no pasta, no `--unshare-net` for
  host only)

**Proven by:**

- `t_isolated`, `t_connected`, `t_net_host` (the host's netns, its own pid namespace, runtime dir
  and bus; no abstract X11 socket on the host), `t_unit_refusals` (`--xwayland`, `--allow`, `--addr`
  with host; no `config net`), `t_no_new_privs`;
- `net.rs`'s `pasta_opens_what_it_should` (proptest), `up_box.rs`'s `launch_by_net_mode` and
  `up_options_never_bind_the_seat` (host among the modes)

### S6. Teardown kills the box and nothing else.

`down` SIGKILLs the box's PID 1, and the kernel ends everything in its pid namespace. A recorded pid
counts only while it is still in the box's own pid namespace, and a pasta only while its name and
command line are this box's, so a reused pid of yours is never killed. No code of the box's runs
among your processes, where it could signal them (S7, finding 936).

Each process teardown signals (PID 1, pasta and its child, the commands that entered the box, which
it continues, its peek windows and the box's reaper; and `save`'s pause of the box's processes, and
`stop`'s and `run --replace`'s of a job's) is held by a pidfd opened as it was checked, and
signalled through it: one that went in between, its pid reused, gets nothing. A reaper counts only
while its command line is this box's reaper's and, for the one the box's folder records, its start
time is the recorded one.

A job's process counts for `stop` and `--replace` only while it is the box process listed (the box's
pid namespace, its pid there, its start time). A box ends with its pasta and with its Hyprland. A
box with no pasta (a nested one, or `--net host`, #313) is found by bwrap's own `child-pid`, in the
caller's numbering, and ends the same way: its PID 1's pid namespace with everything in it, its
servers on your ports included.

A box HOME is removed only by its own box's teardown, or once its box is gone in the runtime dir it
was made in (its record) and no process has it mounted or open: an omabox with another runtime dir
never removes, nor shares, a running box's HOME. That judgement is made again under the name's lock
(which an `up` holds while it makes the box) just before the HOME is moved aside in one rename, so a
HOME made meanwhile for a new box of the name is kept, and an `up` makes its HOME with its record in
one rename (#433).

A desk box's HOME is removed as any box's, from its own folder; the path it has in the box (your
HOME's) is never one teardown touches.

A RAM HOME (`up --home-ram`, #520) goes with its box's teardown, or the sweep once its recorded box
dir is gone (under the name's lock, never another runtime dir's box's): its holder (which records
itself, pid and start time, before it mounts anything) is SIGKILLed through a pidfd only while it is
the recorded process (its start time, `_homeram DIR` its command line), and the box is entered into
its namespaces only through such a pidfd (`_homeram-enter`); the sweep leaves a RAM HOME alone while
a process other than its holder has its tmpfs (a box whose dir went while it ran), as it leaves a
used disk HOME.

The kill frees the memory once no box has the mount, and its folder in `/dev/shm` is removed,
nothing of it left there; the user's own `/dev/shm/omabox-UID` (empty, 0700) stays once made, as
removing it raced another `up` making its HOME there (finding 822).

**Enforced in:**

- `boxes.rs`'s `box_pid`, `box_pasta`, `pasta_pid`;
- `down.rs` over `teardown.rs`'s `kill_box`, `kill_reapers`, `reaper_of`;
- `teardown.rs`'s `rm_box`, `home_taken`, `sweep_homes` over `homeuse.rs` and `homeram.rs`
  (`remove`, `sweep`);
- `pidfd.rs`'s `Pidfd::pin`;
- `procfs.rs`'s `entered`;
- `jobs.rs`'s `pin_in_box` (`save.rs`) and `signal_procs` (`stop`, `--replace`)

**Proven by:**

- `t_main` (down leaves no dir, HOME or reaper), `t_desk_home` (down removes the desk box's folder;
  your HOME and the repo in it are as they were), `t_desk_home_standin` (a stand-in HOME's files the
  same after the box as before), `t_stale_pid`, `t_home_sweep`, `t_home_ram` (down and the sweep of
  a gone box leave nothing in `/dev/shm` but the empty `omabox-UID`, the holder gone; a holder
  record naming a live process of the test's, and a holder of the same DIR started again with
  another start time: `down` kills neither; a box whose dir was renamed away while it ran keeps its
  holder and RAM HOME through another `up`'s sweep), `t_home_ram_run` (a throwaway's RAM HOME gone
  with its run, and with a run killed outright: nothing in `/dev/shm`, no holder), `homeram.rs`'s
  `holder_needs_its_start_and_its_command_line` (the pidfd's pin checks the holder again: another
  start time, another command line, another DIR's holder, a bad record) and
  `a_ram_homes_device_in_mountinfo`, `t_isolated_no_pidfile`, `t_net_host` (down leaves no process
  in its pid namespace, its server on a host port gone, no reaper), `t_pasta_dies`,
  `t_hyprland_dies`, `t_other_userns`, `t_jobs`, `t_replace`;
- `teardown.rs`'s `sweep_keeps_a_home_made_again` (a HOME made again between the judgement and the
  removal kept), `kill_box_continues_no_reused_pid` (a stopped process that took an entered one's
  pid stays stopped) and `kill_reapers_by_their_record` (another ROOT's recorded reaper ended; a
  record naming another box's reaper, or the wrong start, ends nothing), `down.rs`'s
  `down_ends_only_a_peek_still_one`, `#[ignore]` tests `t_unit_rust_ignored` runs;
- the suite's end: no process of any of the run's boxes left (whatever their names, in any runtime
  dir, under the runner or not; a RAM HOME's holder among them), a slow one given a while to end,
  and no RAM HOME of the run's left in `/dev/shm` (its boxes' folders and any half-made
  `.new-PID-NAME`);
- a run stopped midway (Ctrl-C, a TERM) kills what is still running of its boxes, those in runtime
  dirs of their own included, and removes their RAM HOMEs before it removes its own folder

### S7. The tools that drive a box never follow it out.

A box can write its runtime dir and HOME, so omabox runs grim, hyprctl, gdb and its input tools
inside the box's namespaces with a clean environment (on_box's, all but gdb and the kill of a hung
shell by `restart-shell`, stay out of its pid namespace, finding 307, so none of their code is the
box's: the box's `/` is read-only, nothing at `/opt` or `/lib64` can be replaced; under `up --pkg`
the tool sees the host's `/usr` and `/etc`, not the packages'; a program at a path of yours,
`--quickshell`'s build, or a package's Quickshell asked its version, runs in the pid namespace as
well: finding 936), writes into a box HOME from inside the box (`gdb --watch`'s log, `run -d`'s,
`aur build`'s files), and only takes plain names from what the box wrote (no paths), reading its
files as regular files only (a FIFO there would hang the host, a link read a host file), by the fd
it opened without following a link or waiting on a FIFO, never a look at the path then an open.

A box path under a desk box's HOME (your HOME's path, #321) is read on the host only through the
box's own folder, never at that path on the host, which is your real HOME; a RAM HOME's
(`up --home-ram`, #520) only under its holder's root, the holder checked by a pidfd and its recorded
start time (never a reused pid's process), a link a box planted there never followed, and nothing of
it once the holder is gone; a note that a path is in the box compares device and inode and says it
is the box HOME's. omabox's own steps in a box run the system's tools by their full paths with a
clean environment (the box's PATH and session environment are the box's to write), and what the host
reads of a box's files or a step's answer it bounds on its own side.

A command in a box gets only the fds it is given, and its stdin, stdout and stderr reach it as pipes
held on the host, or a pseudo-terminal of its own, never a file, a terminal or a device of yours;
your terminal is never its controlling terminal (it runs in a session of its own in the box, or has
its pseudo-terminal's); a box with no pasta in front of it (a nested one) gets none of its caller's
open files.

The tools omabox runs in a box's namespaces get the box's 1-byte core limit, so a crash of one makes
no notification on your desktop (where systemd's coredump socket is in use, which records it anyway,
through `setup`'s filter for Omarchy's crash watcher: `crashwatch.rs`, #441). `omabox env` and
`peek` name the box's own Wayland socket by a hard link in the box's folder, never a path the box
can change.

What a box says reaches your terminal plain: a plugin's words, a tray item's names, labels and
errors, the polkit stand-in's answers (or whatever answers in its place), its shell's answers
(`dnd`, `dock`), the dock's monitors and workspaces, an app's tree changes (`--wait --tree`), the
look's report (a window's class and title, a page's console, a program's output, the shell's
warnings), `windows`' table and the windows a selector refusal lists (a window's class and a
workspace's name), wait's window words, what changed and what got the input (`--wait`'s line,
`click`'s target), a hang's warning (the app's class and title), a box's logs and events as `log`
and `events` print them (with `-f` too, and the programs `log missing` names from them; finding 755;
their colour codes, SGR, dropped whole, finding 758), an app's notifications and badges (`log
notifications`, `wait notification`, `wait badge`: each line read as JSON and written again by omabox,
never passed on as the box wrote it) have every control character but newline and tab, and every byte that is no UTF-8, as `?`,
capped; `--json` is escaped as JSON.

A shot, a recording (its video, marks, captions and contact sheet) or look's contact sheet written
into a folder the box can change (`-o` in its HOME) is made new (never through a link or FIFO at its
name or its `.part`) and renamed through that folder, opened with no link on its way, so a folder
swapped for a link after the checks takes nothing; a path is never resolved through a link in a
box's folder (its HOME or runtime dir), so a folder link the box planted before is refused too, and
missing folders are made through none.

A video `record sheet` is named is read the same way: no link in a box's folder followed, at its
name or on its way (the user's own links elsewhere are), a regular file, never waited on, at most
REC_MAX bytes (finding 755). Its marks are opened in the folder that open held, never by their path
again (finding 804). A scene file (`scene FILE`, `up --scene FILE`) is read as a regular file, never
waited on, 1 MiB at most (finding 805).

Quickshell's crash reports are read through `box_home_file`, 64 KiB each, 256 folders at most
(finding 802). A file named to ImageMagick is read as a PNG (`png:PATH`, a calibrate card from a
file opened here), never by a coder its name might name (`msl:`, `ephemeral:`, `@FILE`), and a name
drawn as a label is escaped, so `@FILE` in it is no file's text (`shots.rs`'s `magick_label`, finding
974). `sheet`'s pictures are opened as `record sheet`'s video is.

**Enforced in:**

- `enter.rs`'s `tool`, `host_view` and `cover`, `up_box.rs`'s `--remount-ro /`, `exec.rs`'s
  `user_program`;
- `exec.rs`'s `on_box`, `box_exec`, `stdio_relay`, `box_pty` and `command` (a child entering a box's
  pid namespace keeps only the fds it is given), `boxes.rs`'s `box_env`, `open_box_file`
  (`run_read`, `tail_file`) and `box_home_file` (`open_beneath`: a box HOME's file opened from the
  box folder's HOME fd with openat2's `RESOLVE_BENEATH|RESOLVE_NO_SYMLINKS`, else an `O_NOFOLLOW`
  walk a folder at a time, `O_NONBLOCK`, a regular file by its fstat, the `File` handed back: every
  reader of one reads that fd, bounded, `look`'s `job_log` and `run`'s failed-runs copy too; finding
  747; a RAM HOME's from `homeram::home_root`, kept only if `homeram::held()` after the open,
  finding 806), `shellnote.rs`'s `crash_reports` (through `box_home_file`, 64 KiB a report, 256
  folders), `record_stop.rs`'s `box_copy`, `cmd/gdb.rs`;
- `logs.rs`'s `log_host_path` (a desk HOME's paths through the box's folder), `repo.rs`'s
  `host_path_text`;
- `up_box.rs`'s launch script (the fds);
- `enter.rs` (setns through a pidfd of the box's PID 1, the command's own session, no fd of the
  entry's left to the box) and `cmd/env.rs` (`socket_link`, `cmd/peek.rs`'s too);
- `cmd/save.rs`'s `save_keyring` (`open_beneath`);
- `term.rs`'s `plain` (`notices.rs`, `cmd/plugin.rs`, `cmd/tray.rs`, `cmd/polkit.rs`, which also
  bounds what it reads, `omshell.rs`'s `ipc`, `cmd/dock.rs`, `treediff.rs`'s `shown`,
  `cmd/look/mod.rs`'s `report`);
- `shots.rs`'s `OutDir` (`shot_path`) and `OutFile` (`record`, `record stop`, `record sheet`, look's
  `contact_sheet`), both through `hold_folder` (`walk_folder`, `box_writable`: no link followed in a
  box's folder), `png_arg` and `open_regular` (`cmd/calibrate.rs`);
- `record_sheet.rs`'s `open_video` (`record sheet`'s video; it returns the folder it held, where the
  marks are opened);
- `jqprog.rs`'s `plain_jq!` (`WINDOWS_TABLE_JQ`, `WIN_LINES_JQ`, `WIN_DESC_ONE_JQ`, `win_desc_jq!`,
  `desk_facts_jq!`'s line, `DESK_TARGET_JQ`'s text) and `anr.rs`'s `hangs_in` (`term::plain_str`),
  finding 803;
- `cmd/scene.rs`'s `read_file` and `load` (stdin bounded too);
- `cmd/log.rs`'s `Reading::cat` (`LOG_CAP`: a log's last 8 MiB, in the box by `tail -c`, on the host
  by `tail_file`), `-f`'s lines (`LINE_CAP`) and `plain_log` (`log`, `events`), `cmd/events.rs`'s
  `events_from` (8 MiB from a mark), `cmd/look/mod.rs`'s `shell_log_mark` and `shell_log_since` (the
  shell log through `box_home_file`, bounded);
- `homesnap.rs`'s `walk` (`snapshot`, `diff`: each folder opened from its parent's fd, no link
  followed, only a regular file opened, bounded; #446)

**Proven by:**

- `t_pkg_tools` (a package's hyprctl and `ld.so.preload`: not run by up, `hyprctl`, `shot`,
  `click`), `t_tools_ns` (`/opt` and `/lib64` not replaced; a tool's namespaces the box's but its
  pid one), `exec.rs`'s `a_program_of_the_users_is_contained`;
- `t_hostile`, `t_hostile_reads` (a look's log and a plain look's run -d logs swapped for a link to
  a host file and for a FIFO: not printed, no hang; a failed throwaway's HOME log renamed between a
  file, a link and a FIFO: no host file kept; a window title's OSC 52 said plain), `t_gdb`,
  `boxes.rs`'s `box_files_open_no_fifo_no_link` and `box_home_file_no_link_no_fifo_no_escape`,
  `look/app.rs`'s `a_jobs_log_is_read_as_the_boxs`, `look/mod.rs`'s `the_report_is_plain`,
  `t_desk_home` (a desk box's `run -d` log, `gdb --watch`'s log and a file it wrote in its HOME read
  through its folder, none of them in your HOME; gdb's HOME the box's), `logs.rs`'s
  `log_host_path_never_real_home`, `repo.rs`'s `host_path_text` desk note test, `t_replace`,
  `t_jail_record` (a copy out of a box capped), `t_run_stdio`, `t_leak_control` (the nested box),
  `t_inspect` (the core limit), `crashwatch.rs`'s
  `the_shim_leaves_out_a_boxs_crash_and_passes_the_rest`;
- `env.rs`'s `a_link_in_the_sockets_place_is_refused` and
  `a_swap_after_the_check_leaves_the_link_on_the_box`;
- `save.rs`'s `keyring_no_link_no_fifo`;
- `t_tray`, `t_polkit` (an item's and a stand-in's escapes said plain; a polkit answer of 300 KB
  bounded), `term.rs`'s `plain_keeps_escapes_off_the_terminal`, `omshell.rs`'s
  `ipc_answer_is_plain`, `treediff.rs`'s `shown_keeps_an_apps_escapes_off_the_terminal`,
  `notices.rs`'s `plain_on_the_terminal`, `polkit.rs`'s `answer_is_plain_and_bounded`;
- `shots.rs`'s `out_dir_holds_the_folder` and `out_file_writes_through_no_link`, `record_stop.rs`'s
  `record_marks_as_bash`, `look/app.rs`'s `contact_sheet_through_no_link`, `t_record_links` (links a
  box plants at a recording's names and its folder, before the start too);
- `shots.rs`'s `out_file_follows_no_box_folder_link`, `record_sheet.rs`'s
  `sheet_video_opens_no_link_no_fifo`, `log.rs`'s `a_box_log_is_capped_and_plain`, `look/mod.rs`'s
  `the_shell_log_is_read_bounded`;
- `t_hostile_reads` also: a log line's OSC 52 said plain, its colours dropped, a sparse 1 TiB log
  read bounded, `record sheet` of a link to a host file, to `/dev/zero`, a FIFO or behind a folder
  link refused, `shot -o` through a box's folder link refused, a crash report sparse, a FIFO, a link
  and swapped between the three (read bounded, no hang), a box HOME video's marks read;
- `record_sheet.rs`'s `sheet_marks_open_in_the_held_folder`;
- `jqprog.rs`'s `the_table_is_plain`, `anr.rs`'s `a_hangs_class_is_plain`, `t_anr` (a hung app's
  class with OSC 52: `windows`, a refusal and shot's warning plain);
- `scene.rs`'s `a_scene_file_is_read_bounded`, `t_unit_scene` (a FIFO, `/dev/zero`, past 1 MiB:
  refused, never waited on);
- `t_unit_calibrate` (an `msl:` card runs nothing), `t_unit_sheet` (a FIFO, a link in a box's folder);
- `shots.rs`'s `labels_are_the_names` and `look/app.rs`'s `contact_sheet_names_each_picture` (`@FILE`
  in a name is drawn as it is; the second an `#[ignore]` test `t_unit_rust_ignored` runs);
- `record_stop.rs`'s `box_copy_is_capped` and `box_copy_bounds_a_fifo` (a file swapped for a FIFO
  after its stat is read under a time, not for ever: an `#[ignore]` test `t_unit_rust_ignored`
  runs);
- `homesnap.rs`'s `walk_is_safe` and `t_diff` (a link and a FIFO planted in a box HOME: listed,
  neither followed nor opened; a name's escape printed plain);
- `t_home_ram` (a RAM HOME's job log read through its holder, not through another process's root
  once it is gone) and `homeram.rs`'s `holder_needs_its_start_and_its_command_line` (a RAM HOME's);
- `t_log_missing` (the programs `log missing` names) and `missing.rs`'s `plain_text` (no escape left
  in its text form)

### S8. Input never reaches your desktop.

omabox's keyboard, pointer, still and events tools, the notification recorder (which would otherwise
watch your session bus) and a desk box's idle hold (which would hold your desktop's idle off), and
the session scripts a box runs from `share/` (session.sh, shell.sh, start-hyprland.sh,
confirm-close.sh, crash-dialog.sh: run from a host shell they would restart your shell, ask your
Hyprland for an output or end it, or kill every process of yours), refuse to run outside a box.

While the suite runs, a watcher listens to your Hyprland's event socket (read-only): any window,
focus change or virtual keyboard of the suite's that shows up there fails the test that was running.
At the end it checks your focused workspace and window are what they were.

**Enforced in:**

- the tools' own check, and its shell form at the top of each session script
  (`mountpoint -q /opt/omabox/share` and no `/run/dbus/system_bus_socket`): `/opt/omabox/share` a
  mount point and no system bus, as in every box and never on your desktop;
- the suite's watcher;
- only `host.rs` reaches your Hyprland, its hyprctl and Lua private there: every other module reads
  it through `host_query` (a fixed set of `-j` reads) and acts on it through `HostSilent`, whose Lua
  is built from checked words: a window (an interactive box's, a peek, a box's monitor) opened
  `silent` on the configured workspace without focus, a box's own window floated, sized or moved by
  its address, the passthrough's hooks and its submap's reset. A focus is `HostAsked`'s, made only
  for `peek --focus` and `omabox host`, which the user asked for. A lend (`peek --take`, #591,
  finding 925) sends input one way, your desktop to the box: the peek window's own keys and pointer,
  while it has them, on a virtual keyboard and pointer of its own on the box's seat;
- it binds no data device, takes no focus, reads nothing of the box's but the frames it checks as
  every peek does, and gives the box a sealed copy of the keymap, never your compositor's fd;
- one whose lend omabox gave up on while it started (its lock unlinked, a TERM) exits before its
  window. Its return clears the box's selection and drops what was copied while it was lent from the
  box's clipboard history (the box's shell stopped and started again for it), the HOME's folders and
  files opened by fd with no link followed: a link at the history or its images folder is refused
  and the return fails closed (every call refused, 75)

**Proven by:**

- `t_unit_host_dispatch` (no hyprctl, signature or socket of your Hyprland's outside `host.rs`, its
  raw calls private, its windows silent, its dispatches only those, a `HostAsked` only there; and
  each planted on a copy, found) and the crate's `host_silent_sends_only_its_own_lua` (each Lua word
  for word, the refusals);
- `t_unit_pointer`, `t_unit_wait`, `t_unit_inspect` (the refusals, omabox-notices' and
  omabox-idlehold's too);
- `t_unit_inbox_refusals` (each of the five session scripts run in a sandbox of its own pid and
  network namespaces, `/run` a tmpfs, a cleared environment: refused, exit 1, said, with a system
  bus and with the share a plain folder; past the check with the share bound and no bus);
- `t_unit_leak_scan`, and `t_leak_control`, which leaks on purpose into a box standing in for your
  desktop and must see each leak;
- `t_peek_take` (a box standing in for your desktop: its clipboard, windows and focus unchanged
  while the lent box copies and opens a window; a `--take` peek whose lend was dropped while it
  started opens no window; a lent box with the shell: what was copied while lent gone from its
  history, the shell restarted, and not restarted when nothing was) and the crate's `lendhist` tests
  (the trim, a link at the history file or its images folder refused, nothing written or deleted
  through it, an unparseable history failing closed);
- the suite: your pointer where it was after each box test (read with `hyprctl cursorpos`; a move is
  noted, since you may be using the mouse, and fails the test under `OMABOX_TEST_CURSOR=strict`)

### S9. An agent in ai-jail drives only its own boxes, and gets no more than its jail.

The broker reads the jail's policy from its bwrap command line, which nothing in the jail can
change, and refuses what it cannot read. The jail is the bwrap whose parent is ai-jail itself in the
broker's own user and pid namespaces (a binary named ai-jail run inside a jail never is), and each
folder its command line names counts only when the jail has that same folder, by device and inode,
at its path inside the jail.

It refuses boxes another jail or you started, folders and a network the jail was not given, a path
outside the jail to write a shot to, `omabox host`, and `up --net host` (#313: your network
namespace, which no jail's policy names), in a jail with a network too, and `up --home-ram` (#520:
your RAM, reached on the host only through a holder's `/proc` path, which no jail's policy names).

It refuses `sheet` too (#668): its pictures would be opened outside the jail.

A jail's box takes no plugin after `up` (`plugin add` refuses it, from the jail or not), since its
covers are checked on up's mounts only. A jail's shots and recordings are written (and a video for a
contact sheet read) only through files its own omabox opened and passed: regular files open as they
are used, none of the kernel's, never reopened by name. A folder with paths the jail hides goes in
with those hidden again, checked on the box's own mounts before anything in it runs.

A jail cannot start a desk box (`--desktop desk`, #321) until the copy of your desktop into it
honours what the jail hides. What shared the GPU (`gpu`, `frames`, #499) names only the jail's own
boxes to it, never your desktop nor processes of no box of its.

**Enforced in:**

- `broker_side.rs` (the caller's jail and its policy, read from the jail's own bwrap, checked before
  any command; `find_jail`, `jail_has`: finding 751), `select.rs`'s `select_box`, `jailpath.rs`'s
  `jail_cover` and `jail_verify`, `shots.rs`'s `fd_file`, `relay.rs`;
- `down.rs` and `up.rs` check a jailed caller's box again once they hold the name's lock;
- `up.rs` refuses a jailed caller's `--desktop desk` and `--home-ram`;
- `gpushare.rs`'s `jailed`

**Proven by:**

- `t_desk_home_standin` (a jailed caller's desk box refused, nothing made), `t_jail`, `t_plugin_add`
  (a jail's box refused), `t_jail_record`, `t_unit_jail_policy` (`--net host` refused to a jail with
  a network, `--home-ram` to a jail), `t_unit_jail_covers`, `t_unit_broker_units`,
  `t_unit_broker_side` (every command a jailed caller is let through or refused, every internal `_`
  word refused; a fake ai-jail and bwrap of its own inside the jail passed over for the real jail),
  `broker_side.rs`'s `find_jail_wants_ai_jail_in_the_brokers_namespaces` and
  `jail_has_wants_the_same_folder_inside_the_jail`, `t_unit_jailed_caller` (what reaches the relay:
  values on an fd, never its command line), `t_unit_record`, `t_unit_down_jail_race`,
  `gpushare.rs`'s `two_boxes_and_the_desktop_on_one_gpu`;
- `t_jail` (`gpu --json` and `frames --json` from the jail with a box of yours up on the same GPU:
  neither it, the desktop nor processes of no box of the jail's named)

### S10. A connected box reaches no protected port.

`protect-ports` in `~/.config/omabox/config` names host ports (none by default) that no connected
box reaches: pasta forwards none of them, either way (a box server on one does not take your
`127.0.0.1:PORT` while your service there is down), and the box's network namespace rejects a
connection to any of the host's own addresses on them, TCP and UDP (a server listening on all
addresses is otherwise reached through the host's docker bridge or VPN address), and to any address
on the subnets of the host's bridge and veth links (a container's: a service published as the same
port listens at its container address too; one whose inner port differs is still reached at that
inner port, a macvlan or ipvlan network is not covered, a link that carries a default route is left
out, and another guest on those subnets, a libvirt VM's, is refused the port too).

The rule is set by pasta's own shell before anything in the box runs; the box's processes have no
capability in that namespace to remove it. An isolated box's `--allow` refuses a protected port, and
a `--net host` box (#313), which shares your network and so reaches every port, does not start while
any port is protected. A value that is not a list of ports refuses every `up`, and so does a config
that cannot be read.

The box's reaper keeps the rule on the host's addresses and container subnets: one the host gains
after the box started is in it within a few tens of milliseconds (the reaper wakes on the kernel's
address event; in a burst of changes, at most one look per 250 ms, with one more after the last),
one it loses leaves it.

A look that fails (pasta not up yet, nft refusing, or hung: killed after 5 s) is tried again within
250 ms, doubling to 2 s while it fails, with no event needed; until one works the rule keeps the
addresses last set (a connection in such a moment is not covered; nor is one after the reaper is
killed, until the next command on the box starts another, which sets the rule only from the network
the box's `up` ran in, `hostnet` in its folder: never a sandbox's addresses in place of the host's,
#607).

An nft that ends before reading the rule cannot end the reaper (it ignores SIGPIPE, #440).

**Enforced in:**

- `net.rs`: pasta's `-T`/`-U` and `-t`/`-u` rules with each port left out (`~PORT`), the nftables
  rule `up_box.rs`'s launch script runs in pasta's shell, its address sets kept by `reap.rs`'s guard
  (the host's addresses, and its bridges' and veths' subnets by netlink link kind, `net.rs`'s
  `host_addrs`, finding 807; netlink address events, nft in pasta's namespaces through `enter.rs`'s
  `Entry::pasta`);
- nft is `exec.rs`'s `nft`, used by up, the launch script (by its path), the reaper, `config` and
  `doctor`: `/usr/bin/nft` or else `/usr/sbin/nft` (#439), never PATH (a lookup there would let
  anything earlier on it stand in), refused when writable by its group or anyone or owned by someone
  other than root and the user (an owner a user namespace leaves unmapped counts as root, outside
  the host's own);
- `up` refuses to start without one, and a rule nft could not set ends the start

**Proven by:**

- `t_unit_config` (`--net host` refused while a port is protected, nothing of the box made);
- `t_protect_ports` (throwaway servers on 127.0.0.1 and 0.0.0.0, tried by loopback and by each host
  address; `nft flush ruleset` refused in the box; a box's TCP and UDP servers on a protected port
  the host does not hold stay off its `127.0.0.1`; a missing and a failing nft, under a stand-in
  `/usr/bin/nft`);
- `t_protect_ports_ns` (in a network namespace of the test's own: UDP and TCP, IPv4 and IPv6, to a
  second link's addresses and over loopback; two addresses gained after up and one lost; a second
  box whose reaper's nft, a stand-in, fails, then hangs: the address gained meanwhile set once nft
  works, long before the reaper's next poll (within half its interval), the hung one killed, a burst
  of 40 changes in a few nft runs; the reaper ignores SIGPIPE and outlives a stand-in that exits
  without reading its rule; a container's address behind a bridge the host gains after up: the
  subnets in the rule on its events, TCP and UDP, v4 and v6, not reached, the unprotected port
  reached);
- `reap.rs`'s `guard_looks_when`;
- `net.rs`'s `pasta_opens_what_it_should`, `rules` and `bridges`;
- `exec.rs`'s `nft_from_the_system_folders_only` (/usr/sbin's, /usr/bin's first, none on PATH,
  writable by others refused);
- a reaper started again guards only from the network its `up` ran in (`reap.rs`:
  `a_reaper_guards_only_from_its_ups_network`)

### S11. `up --pkg` changes nothing on your host, and lays in only what pacman's keyring vouches for.

(#557, Arch only.) pacman resolves the packages as you (`pacman -Sp`: it reads the sync databases,
needs no root; omabox never refreshes them or runs anything as root, and `--pkg` is refused as
root).

Each package and its `.sig` go into your own cache (`~/.cache/omabox/.pkg`, refused when that folder
is not yours), copied from pacman's cache or fetched; every signature is checked with gpg against
pacman's keyring (`/etc/pacman.d/gnupg`, read only: no lock, no trustdb update, no agent, no key
fetched) as pacman checks it: each signature good, by a key in the keyring that it trusts fully or
ultimately (not marginal, unknown, expired or revoked).

That is done for every package **before any is unpacked**; one that fails refuses the whole `up`,
deletes the pair from the cache and leaves no box. Then the archive's `.PKGINFO` must name the
package and version pacman resolved (an older signed file served under its name is refused), no
member may leave its tree (absolute or `..`), and bsdtar unpacks it as you, without its metadata or
install scriptlet (never run, only said).

What is checked, listed and unpacked is one file held open, whatever another `up` puts under its
name meanwhile; it was downloaded or copied into a file made new by that `up` under a name of its
own and given to its curl already made, so no other download, nor one left running by a killed `up`,
writes to it; and one `up` at a time fetches a file or makes and vouches for a tree (a lock of
each).

A tree is named by its file's sha256 and never replaced or changed, so another build of the same
version is another tree; one already there is taken only for the package and version its file was
checked as. Trees no box uses are pruned at the end of an `up --pkg`: never one that a process of
the machine names (a box's own bwrap does, whichever omabox started it), nor any while another `up`
has chosen its trees and not mounted them, nor from inside another pid namespace, which cannot see
every box.

What bsdtar says is taken up to 64 MiB, and of what it or a package's own tool says on stderr only
the end is kept. omabox writes and reads nothing of its own inside that tree: its stamp is a file
beside it, for that folder alone.

In the box, `/usr` is a read-only overlay with no upper layer (the host's `/usr` at the bottom, the
packages on top), their `etc` a layer of the box's read-only `/etc` overlay, each `opt/NAME`
read-only at `/opt/NAME` (never `/opt/omabox`), the rest left out; a layer is only a real folder of
an unpacked tree in that cache, reached through no link.

The caches pacman's hooks would build for them (#575: icons, schemas, module caches, desktop and
MIME) are built as you, each tool in a throwaway bwrap with no network and nothing of the runtime
dir, seat, HOME or system bus, the host's `/usr` and the packages read-only under an overlay whose
upper is a folder of that cache; a package can bring the tool, so it is its sandbox's pid 1, all it
started is dead before its files are looked at, and only the regular files it wrote (opened with no
link followed, 1 GiB at most) go into a cache tree, laid on top of the box's `/usr` under the same
layer check.

Inside ai-jail, `--pkg` is refused (it would fetch over the host's network).

**Enforced in:**

- `pkg.rs` (`lay`: resolve, fetch, `verify` + `status_verdict` for all, then `unpack` with
  `pkginfo_check`, `members_ok` and `stamp_path`; `Held`, `Part`, `lock`, `both_said`, `own_dir`);
- `pkgprune.rs` (`hold`, `aside`, `uses`, `doomed`);
- `bwrap.rs`'s `usr`, `etc_overlay` and `pkg_opt` with `pkg_layers_ok`;
- `up.rs` (the jail and off-Arch refusals);
- `pkgcache.rs` (`build`, `bwrap_args`, `files_under`, `copy_files`)

**Proven by:**

- `t_up_pkg` (a real package the host lacks runs from the box's `/usr`; the host's `/usr` and
  pacman's database without it; a signature by a key outside pacman's keyring and a package changed
  after signing refused, nothing unpacked, no box, the bad pair gone; off Arch, the refusal);
- `pkg.rs`'s `signatures_with_gpg` (the suite's signed package: good; tampered, by an untrusted key,
  by an unknown key and junk refused), `verdicts`, `pkginfo`, `members`, `unpacked` (no metadata or
  scriptlet in the tree; a refused one leaves nothing), `stamp_never_in_the_tree` and `t_pkg_stamp`
  (a package's link named as the stamp: its target as it was; a tree vouched for only from inside
  unpacked again), `unpacks_what_was_checked` (the file replaced after its check),
  `late_orphan_writes_nothing_checked` (a killed `up`'s curl that opens its file late and ends after
  the check), `one_unpacks_at_a_time` and `one_fetches_at_a_time` (several processes at once; two
  builds of one version, two trees), `pkgprune.rs`'s `which_go`, `processes_name_trees` and
  `old_trees_and_the_hold`, `t_pkg_prune` (a box keeps its build while another is laid in and others
  are pruned), `bsdtar_drained_and_capped`, `git_drained_and_capped`;
- `bwrap.rs`'s `pkg_layers` (no `--pkg`: `/usr` as before; the overlays' words in order; layers
  outside the cache, through a link, of another part, `/opt/omabox` and too many refused) and
  `no_seat_path_gets_through` (package layers among the calls);
- `t_pkg_caches` (built for the box, the host's caches unchanged, only regular files in the tree);
- `pkgcache.rs`'s `sandboxed` (no seat, runtime or HOME path, one read-only bind), `built_for_real`
  (the host's file unchanged), `no_swapped_link_followed`, `tool_said_capped` and
  `tool_left_nothing_running`

### S12. An AUR recipe runs only inside a box, on your go, and what it makes is marked unsigned.

(#558, Arch only.) `omabox aur build NAME` never sources or runs the PKGBUILD on the host: it clones
the AUR's repository into your cache (git with no global or system config, so no credential helper
or rewrite of yours; https only; no hooks; links checked out as plain files; a recipe with a link or
a submodule refused), reads `.SRCINFO` as data, and builds nothing without `--reviewed COMMIT`, the
whole commit it showed (reading the PKGBUILD is the user's or agent's, said).

The host then fetches the sources `.SRCINFO` lists, itself: https and http files with curl
(redirects to https only), git+https repositories with that git, only from hosts named on the
internet (no address, local or single-label name, or login), each host resolved first and refused
when any address it resolves to is not global unicast (loopback, private, CGNAT, link-local, ULA,
multicast, documentation, reserved, and their IPv4-mapped, NAT64 and 6to4 forms), the fetch pinned
to the addresses checked (curl `--resolve`, git `http.curloptResolve`; no proxy; curl's reached
address checked), a redirect checked and pinned again at each hop (https only, 10 at most; none for
git), every other kind refused; signed sources (validpgpkeys) refused for now; a source that would
take the name of a file of the recipe (`PKGBUILD` always, any case) refused, and the recipe shown
and the one built are the commit's blobs, written by omabox and not by git's checkout or archive
(its `.gitattributes` has no say), at no path out of their folder or in the clone's `.git`. makepkg
runs as the box's user in a plain box with no shell and `--net isolated` with no ports (a loopback
only), never root, with no pacman or sudo run (`--nodeps`: what the build needs that the host lacks
is laid over `/usr` by `--pkg`, S11); it checks the checksums of the sources the PKGBUILD lists
(never skipped; a source only `.SRCINFO` lists is fetched and not checked, said).

The host gets the recipe and sources in a cache folder no box sees, and the box unpacks them into
its own HOME from a pipe, so the host writes at no path the box can change; the packages come out of
that HOME as regular files only (its `~/out` and each file opened with no link followed or FIFO
waited on, 16 GiB in all at most), each `.PKGINFO` naming one of the recipe's packages, no member
outside its tree; they are kept in `~/.cache/omabox/.pkg/aur/built/NAME` with a record (from the AUR
at that commit, built by omabox, unsigned, its sha256), and the box goes down.

`--pkg` takes one only as `aur/NAME` (its file must match the record's sha256), never for a plain
name, and box.json says `repo: aur`, `signed: false`, `aur_commit`. A box is not a boundary against
code written to escape (above): the gate is reading the recipe. Refused inside ai-jail and as root.

**Enforced in:**

- `aur.rs` (`parse_srcinfo`, `plan_source`, `host_ok`, `addr_global`, `pin_url`, `fetch_file`,
  `clone_mirror`, `tree_ok`, `plan_sources`, `write_files`, `show_files`, `gate`, `git`, `Built`);
- `cmd/aur.rs` (`build`, `fetch_recipe`, `prepare`, `give`, `send`, `in_box_steps`, `collect`,
  `keep`);
- `boxes.rs`'s `copy_beneath`;
- `pkg.rs`'s `aur_builds`, `aur_needs`, `Target::tree`

**Proven by:**

- `t_aur_build` (pfetch: without the go nothing built and the commit named; a go for another commit
  refused; with it, built in a box with no network, the record's commit and `signed no`, no box or
  HOME left; `up --pkg aur/pfetch` runs it from the box's `/usr`, box.json unsigned with the commit;
  plain `--pkg pfetch` never the build; a changed file refused; the host's `/usr` and the stand-in
  HOME as they were);
- `t_aur_recipe` (a source named `PKGBUILD` or as the `.install` file refused before a box or a
  fetch);
- `t_aur_home` (a process in the build box swaps its `~/build` for a link to a host folder: nothing
  written there);
- `t_aur_out` (a link at `~/out` to a host folder refused);
- `boxes.rs`'s `copy_beneath_regular_and_capped`;
- `aur.rs`'s `srcinfo_read`, `sources_planned` (files, git, local; ftp, file, ssh, an address,
  localhost, a single-label or `.local` name, `localhost.`, a login refused), `addresses_classified`
  (each refused range, v4 and v6), `sources_pinned` (a name resolving to loopback or the LAN
  refused, the system's `localhost` too), `refused_fetches_nothing`, `recipe_tree`,
  `source_never_over_the_recipe`, `recipe_files_are_its_blobs`, `recipe_paths_held`,
  `gate_wants_the_go`, `record_marks_the_build`;
- `pkg.rs`'s `aur_marked`, `aur_unbuilt_refused`

### S13. `omabox ask` puts one notification on your desktop, and nothing else until you press its button.

(#598.) `ask -b NAME MESSAGE` sends one notification to the server that owns
`org.freedesktop.Notifications` on your session bus, which it finds at `/run/user/UID/bus` by its
own uid, never by a variable the caller sets: app name `omabox`, no icon, summary
`omabox: box NAME asks` (NAME a box name: letters, digits, `.`, `_`, `-`), urgency normal, no expiry
of the server's, one action, `open`, labelled `Open the box`.

The agent's message is the body only, as data: every control character (newlines, tabs, escapes,
C1), line and paragraph separator, direction mark or override and byte-order mark a space, a byte
that is no UTF-8 U+FFFD, trimmed, cut at 300 bytes at a character (said with `…`), `&`, `<` and `>`
escaped when the server reads markup (`body-markup`: no tag, link or image of the agent's), then
omabox's own line, "The button lends you this box until you give it back." No option sets the title,
icon, urgency, category, sound, expiry or actions.

One ask a box: a second replaces the first (its id as `replaces_id`, its waiter ended first, its
record taken away so that waiter leaves the notification to it), never a second notification. Until
the button, nothing else reaches your desktop: no window opens, nothing is focused or raised.

The button is the server's own `ActionInvoked` for that id and that action, from the unique name
that owned `org.freedesktop.Notifications` when the ask was sent, on the connection that sent it (a
server may send it to that sender alone); the same words from any other client are nothing. Then
omabox runs `omabox peek -b NAME --take --focus`, what you could run yourself, with every check it
has, and the lend keeps S8's rules (the agent's input refused, only you end it, the clipboard
cleared on return).

Whoever listens (`ask --wait` itself, or else a waiter of omabox's own, `_ask-wait`, started with
`setsid -f`, recorded in the box's folder with its pid and start time, the message on its stdin,
never its command line) closes the notification at its timeout (10 minutes by default, 24 h at
most), on INT, TERM or HUP, when the box is gone, and once the button is pressed; `down` ends it
first (pinned by a pidfd, its start time and command line checked, S6), so no button is left that
would lend a box later.

Refused at once, exit 1 (a lent box 75), nothing sent: a caller inside a box (tools/common/box.h's
test: the bus there is the box's own, no person's), from ai-jail (the broker refuses `ask`; without
it, a caller that cannot make a user namespace), no notification server, one without `actions`, an
interactive box, a lent one.

The suite's stand-in for the host (finding 26) is the one seam: `OMABOX_ASK_STAND_IN=1` lifts the
refusal inside a box and nothing else (it names no bus: the one at `/run/user/UID/bus` in that box
is the stand-in's own). The command log keeps the message's length, never its text (S2).

**Enforced in:**

- `ask.rs`: `notify_args` (`summary`, `body`, `clean`, `escape`), `event` (the button: sender, path,
  interface, id, action), `send` (`host_bus`, the server's name owner and capabilities,
  `replace_old`, the record), `watch` (the close at every end but the server's own), `start_lend`,
  `end_waiter`, `pin_waiter`, `inside_box`, `jailed`, `refusal`, `server_refusal`, `waiter_main`;
- `dbus.rs` (one connection: Notify and its signals; a message over 1 MiB refused);
- `cmd/ask.rs` (the refusals before the box, then the box's);
- `cmd/down.rs` (`end_waiter` before the kill);
- `broker_side.rs`'s `refusal`;
- `cmdlog.rs`'s `POS_HIDDEN`

**Proven by:**

- `t_ask` (a stand-in for your desktop with a notification server of the test's own, its records
  from the stand-in bus's own recorder: a box not up, inside a box without the seam, no server, a
  server without `actions` refused, 1, nothing sent; a message with markup, a link, an image, a
  newline, a control character and 2 kB sent as omabox's app name, summary, no icon, one action and
  label, urgency 1, expiry 0, its body escaped, one line, cut at 300 bytes, omabox's line after; the
  stand-in's windows and focus unchanged until the button; another client's `ActionInvoked` sent to
  the waiter itself: no lend; a second ask: `replaces_id` the first's, one waiter, the first not
  closed; the button: the box lent, its peek window focused, the agent's input refused (75), the
  notification closed by the waiter, the waiter gone; `ask` on a lent box 75; `--wait` answered once
  given back, `lent_secs`, the note; `--timeout` 124 and `CloseNotification` sent; dismissed 1, no
  lend; `down` ending a waiter, which closed its notification; `log commands` with the message's
  length, not its words), `ask.rs`'s `body_is_data`, `fields_are_omaboxs`, `events_read`,
  `refusals`, `records_and_status`;
- `dbus.rs`'s `notify_marshalled_and_read_back`, `values_decoded`, `lengths_and_errors`;
- `cmd/ask.rs`'s `words` (no option for a title or an icon);
- `cmdlog.rs`'s `typed_text_is_its_length_only`;
- `broker_side.rs`'s `broker_check_allows_and_refuses`

### Outside a box

`record sheet VIDEO` with no box up runs ffmpeg and ffprobe on the host, in a bwrap sandbox of
their own: every namespace unshared (no network), an empty environment (no display, no runtime
dir), `/usr` read-only, the video only as an fd omabox opened, and one fresh folder of omabox's cache
for the frames; omabox reads the frames back as regular files under the bounds a box's have
(`record_sheet.rs`'s `host_sandbox`, `host_ff`; `host_sandbox_holds_only_usr_and_the_folder`,
`t_record_sheet_frames`).

The agent guard (`omabox guard`) gives agents' shells a display that does not exist, so a GUI app
an agent starts by mistake fails instead of opening on your desktop (`t_guard`,
`t_unit_guard_settings`, `t_unit_guard_exec_host`, `t_unit_guard_omarchy_shell`,
`t_unit_guard_theme_set`, `t_unit_guard_dispatcher`). Its `notify-send` stand-ins refuse a
notification to your desktop; `omabox ask` is omabox's own, past them, under S13's rules (`t_ask`).
It catches mistakes. It is not a boundary: an agent can still run anything you could.
