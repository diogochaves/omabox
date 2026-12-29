# omabox: working a web page

The safety rules are in `SKILL.md` ("Never"), some spelled out here; nothing here relaxes them.

Read it to do work in a web page in a box: fill a form, follow links, read what comes back.
`omabox look page` is for looking at one (a shot, held keys, its console's errors): ref: look.md.

Sections:

- A DevTools driver in the box
- The example
- Signed in

## A DevTools driver in the box

Pixels and the pointer are the slow way through a page. omabox has no page driver of its own:
any driver that speaks Chromium's DevTools protocol works, run inside the box with `omabox run`
against a Chromium it starts there. So the browser has the box's HOME as its profile and the box's
network rules (`up --net isolated [--allow PORT]`: ref: session.md), and nothing of it is on the
user's desktop. What the driver needs has to be in the box: what is installed on the host (a box
runs the host's /usr, read-only), or a project's own (its `node_modules` or venv come with the
repo, mounted read-only).

Keep its endpoint inside the box. Best a pipe (`--remote-debugging-pipe`): nothing listens
anywhere. A port (`--remote-debugging-port`) in a connected box is forwarded to the host's
127.0.0.1 like any server the box runs (`omabox ports` shows it), where any program of the user's
can drive the browser: use one only in a box `up --net isolated`, whose ports stay its own.

Where Omarchy ships it, `omabox run -- omarchy agent browser open URL` uses a DevTools pipe.
Run `press`, `read` and `download` with the same prefix. The relay socket, profile and downloads
stay in the box. If the box selects Chrome and `omabox run -- google-chrome-stable --version`
reports a missing program under `/opt/google/chrome`, start a box with `--ro-bind /opt/google/chrome`.

## The example

`page-driver.py`, beside this page: Python's standard library only, so it runs wherever python3
does. It starts Chromium with a pipe on fds 3 and 4, opens URL, types into the fields, clicks, waits
for the element to read to have text and prints it. A page of code: copy it and change it for the
task. Python reads it on stdin, so it need not be in the box:

```
omabox up --net isolated --ro-bind ~/site
omabox run -- python3 -I - file://$HOME/site/form.html --fill '#name' Ada --click 'button[type=submit]' --read '#out' < page-driver.py
```

Exit 1 names the step that timed out (`--timeout`, 20 s each). `--keep 30` leaves the browser
open 30 s at the end, for `omabox shot` in another call. Its profile is `--profile`, by default
`~/.config/page-driver` in the box HOME; one browser per profile at a time (a second hands its URL
to the first and exits: the driver says the pipe closed).

## Signed in

A box's HOME starts empty: no cookies, no accounts. Sign in once in the box (its window is there:
ref: input.md), then `omabox save NAME` keeps the HOME, the profile with it, and `omabox up --from
NAME` starts the next box signed in. A save leaves `~/.cache` out, so keep the profile elsewhere
(the example does). Never the user's real profile, and their real accounts only when they asked
(`SKILL.md`, "Never").
