#!/usr/bin/env python3
"""Digest a Claude Code session, and every subagent it ran, down to the omabox moments.

The omabox-feedback skill reads the conversation, but a subagent's work never reaches it: only
its final report does. Claude Code keeps each whole transcript on disk, beside the session's:

    ~/.claude/projects/<cwd, each non-alphanumeric as ->/<session id>.jsonl            the session
    ~/.claude/projects/<cwd, ...>/<session id>/subagents/agent-*.jsonl              each subagent
    ~/.claude/projects/<cwd, ...>/<session id>/subagents/workflows/<id>/agent-*.jsonl   a workflow's
    (with agent-*.meta.json: its description, worktree, parent agent)

($CLAUDE_CONFIG_DIR instead of ~/.claude when it is set.) They can run to hundreds of MB, so this
keeps only what the sweep needs: each command that ran omabox, a script that drives a box
(*box.sh, *-walk.sh, one whose text in a transcript calls omabox, one that printed an "omabox: "
line, or one named with --wrapper) or a desktop tool the guard is there for (hyprctl, grim, wtype,
xdg-open, ...), or that omabox answered however it was called (a line of its own in the result), with
its result (longer when it looks failed: FAILED?); every shell command the guard answered (GUARD); and the agent's own words where it talks about a box, the guard or a workaround. One
digest file per transcript, and a summary table on stdout. Standard library only; run it with
`python3 -I`.

With no --session, the session is the newest *.jsonl in the project dir: the one running the
sweep. The project dir defaults to the one for the current directory, so run it from where the
session started.
"""

import argparse
import json
import os
import re
import sys
from pathlib import Path

# A command worth keeping is one that *runs* omabox, a script that drives it, or a desktop
# tool the guard is there for; reading a file that mentions omabox is not.
RUNS = re.compile(
    r"^(omabox|omabox-\w+|[\w.-]*box\.sh|[\w.-]*-walk\.sh|hyprctl|grim|slurp|wtype|ydotool|quickshell"
    r"|qs|omarchy-[\w-]+|xdg-open|notify-send|busctl|dbus-send|gdbus|secret-tool|qmltestrunner)$"
)
ENV = re.compile(r"\b(WAYLAND_DISPLAY|HYPRLAND_INSTANCE_SIGNATURE|DISPLAY)=")
LEAD = re.compile(
    r"^(\w+=\S*\s+|timeout\s+(-\S+\s+)*\S+\s+|(bash|sh|python3?)\s+(-\S+\s+)*|env\s+"
    r"|exec\s+|sudo\s+|time\s+|nohup\s+|setsid\s+)+"
)
# Words in an agent's own text that mean it is talking about the box rather than the code.
# The guard speaking: its wrappers' "omabox guard: ..." line, or a program that failed on the
# display the guard sets, as a program prints it (at most a prefix such as "qt.qpa.xcb: " before
# it). A file that merely mentions them (a skill or this script read back: quoted, in a table, in
# a regex) is not, nor a process list showing the shell's own WAYLAND_DISPLAY=omabox-guard.
GUARD = re.compile(
    r"^\s*omabox guard: |^[^\"'`|\n]{0,80}?(Failed to create wl_display|could not connect to display|cannot open display)",
    re.I | re.M,
)
TALK = re.compile(r"omabox|\bthe box\b|\bboxes\b|the guard|workaround|work around", re.I)
# A result that went wrong: Claude Code's "Exit code N", a tool error, or a few loud words.
BAD = re.compile(
    r"^Exit code [1-9]|^Traceback|^\s*(error|fatal)[:!]|refus(ed|ing)|permission denied"
    # (a refusal may name the command first: "omabox: up: unknown option --x"; "up: not copied: ..." is a note)
    r"|^omabox(-keyboard)?: ([\w-]+: )?(?!not copied)(error|cannot|can.t|no |not |failed|unknown |bad |needs? )|^unsatisfied: "
    r"|timed out|no such file|command not found|segmentation fault|core dumped|\bkilled\b",
    re.I | re.M,
)


# omabox as a program another language starts: ["omabox", "up"].
QUOTED = re.compile(r"""["']omabox["']\s*,""")
SCRIPT = re.compile(r"^[\w./~${}-]*(/[\w.-]+|\.(sh|bash|py))$")
SAYS = re.compile(r"^omabox: ", re.M)
# A line only omabox prints: its answer, whatever the command looks like ($B keys Down, a function).
ANSWER = re.compile(r"^(omabox|satisfied|unsatisfied|omabox-keyboard): ", re.M)
# A command that names omabox itself, so an "omabox: " line says nothing of its other programs.
NAMES = re.compile(r"(?<![\w.-])omabox(?![\w./-])")
# ...and not a program of the system's, nor a language's own.
SYSTEM = re.compile(r"^(/usr(/local)?)?/s?bin/|(^|/)(python[\d.]*|node|ruby|perl|bash|sh|env)$")
CAT = re.compile(r"(?:cd \S+ *(?:&&|;) *)?cat (?:-n )?([^\s;|&<>]+)")


HEREDOC = re.compile(r"(?<!<)<<-?[ \t]*\\?(['\"]?)([\w.-]+)\1")
# In order: the text of a `bash -c`, an escaped character, a quoted text, a comment.
QUOTES = re.compile(
    r"""(?P<run>\b(?:ba|z)?sh\s+(?:-\S+\s+)*-\w*c\s+)(?P<q>['"])(?P<text>.*?)(?<!\\)(?P=q)"""
    r"""|\\.|'[^']*'|"(?:\\.|[^"\\])*"|(?:(?<=\s)|^)\#[^\n]*""",
    re.S | re.M,
)


def without_heredocs(cmd):
    """A shell command without the bodies of its heredocs."""
    lines, kept, i = cmd.split("\n"), [], 0
    last = {line.strip(): n for n, line in enumerate(lines)}
    while i < len(lines):
        kept.append(lines[i])
        here, i = HEREDOC.findall(lines[i]), i + 1
        for _, end in here:
            if last.get(end, -1) >= i:  # (else it is no heredoc: a shift, C++'s <<)
                while lines[i].strip() != end:
                    i += 1
                i += 1
    return "\n".join(kept)


def plain(cmd):
    """A shell command without what only looks like one: heredoc bodies and comments out, each
    quoted text made one word, except what runs in it: a `bash -c`'s text, a $(...)."""

    def word(m):
        t = m[0]
        if m["run"]:
            return "\n" + plain(m["text"]) + "\n"
        if t == "\\\n":
            return " "
        if t[0] == "#":
            return ""
        runs = re.search(r"\$\(|`", t) if t[0] == '"' else None
        at = runs.start() if runs else len(t)
        return re.sub(r"[\s;|&()`]", "_", t[:at]) + t[at:]

    return QUOTES.sub(word, without_heredocs(cmd))


def commands(cmd):
    """The program each part of a shell command runs."""
    for part in re.split(r"\|\||&&|[;|\n]|\$\(|`", plain(cmd)):
        part = LEAD.sub("", part.strip())
        if part:
            yield part.split(None, 1)[0].strip("\"'")


def runs_box(cmd, wrappers=()):
    if ENV.search(plain(cmd)):
        return True
    names = [os.path.basename(w) for w in commands(cmd)]
    return any(RUNS.match(n) or n in wrappers for n in names)


def find_wrappers(path):
    """The names of the scripts in one transcript that drive omabox: their text, written or read
    there, calls it, or their result has a line of omabox's own."""
    found, calls = set(), {}
    with open(path, encoding="utf-8", errors="replace") as f:
        for raw in f:
            if '"tool_use"' not in raw and "omabox" not in raw:
                continue
            try:
                e = json.loads(raw)
            except ValueError:
                continue
            msg = e.get("message")
            if not isinstance(msg, dict) or not isinstance(msg.get("content"), list):
                continue
            for b in msg["content"]:
                if not isinstance(b, dict):
                    continue
                name, inp = b.get("name"), b.get("input") or {}
                script, text = inp.get("file_path", ""), ""
                if b.get("type") == "tool_use" and name in ("Bash", "Read"):
                    calls[b.get("id")] = (name, inp)
                elif b.get("type") == "tool_use" and name in ("Write", "Edit"):
                    text = inp.get("content") or inp.get("new_string") or ""
                elif b.get("type") == "tool_result" and b.get("tool_use_id") in calls:
                    name, inp = calls.pop(b["tool_use_id"])
                    out = result_text(b, e)
                    cat = CAT.fullmatch(inp.get("command", "").strip())
                    if name == "Read" or cat:
                        script = cat[1].strip("\"'") if cat else inp.get("file_path", "")
                        text = re.sub(r"(?m)^\s*\d+[\t→]", "", out)
                    elif SAYS.search(out) and not NAMES.search(inp.get("command", "")):
                        # (a script by its path or extension: not the cat or grep that showed the line)
                        ran = commands(inp.get("command", ""))
                        found |= {os.path.basename(w) for w in ran if SCRIPT.match(w) and not SYSTEM.search(w)}
                if QUOTED.search(text) or any(os.path.basename(w) == "omabox" for w in commands(text)):
                    found.add(os.path.basename(script))
    return found


CMD_MAX = 400
RESULT_OK_MAX = 300
RESULT_BAD_MAX = 1500
TEXT_MAX = 700


def project_dir(cwd):
    config = Path(os.environ.get("CLAUDE_CONFIG_DIR") or Path.home() / ".claude")
    return config / "projects" / re.sub(r"[^A-Za-z0-9]", "-", str(cwd))


def clip(s, n):
    s = s.strip()
    return s if len(s) <= n else s[: n // 2] + f"\n  … [{len(s) - n} chars cut] …\n" + s[-n // 2 :]


def clip_command(s):
    """clip() to CMD_MAX, with every line that names omabox kept (400 characters around the name)."""
    s, half = s.strip(), CMD_MAX // 2
    if len(s) <= CMD_MAX:
        return s
    named = [m.span() for m in re.finditer(r"[^\n]{0,400}omabox[^\n]{0,400}\n?", s)]
    out, end = "", 0
    for a, b in sorted([(0, half), (len(s) - half, len(s)), *named]):
        if a > end:
            out += ("" if out.endswith("\n") else "\n") + f"  … [{a - end} chars cut] …\n"
        out += s[max(a, end) : b]
        end = max(end, b)
    return out


def result_text(block, entry):
    tur = entry.get("toolUseResult")
    if isinstance(tur, dict) and ("stdout" in tur or "stderr" in tur):
        out = (tur.get("stdout") or "") + ("\n[stderr]\n" + tur["stderr"] if tur.get("stderr") else "")
        if tur.get("interrupted"):
            out += "\n[interrupted]"
        return out
    c = block.get("content")
    if isinstance(c, list):
        return "\n".join(x.get("text", "") for x in c if isinstance(x, dict))
    return str(c or "")


def tool_input_text(name, inp):
    if name == "Bash":
        return inp.get("command", "")
    if name in ("Skill",):
        return f"Skill {inp.get('skill')} {inp.get('args') or ''}"
    if name in ("Read", "Write", "Edit"):
        return f"{name} {inp.get('file_path', '')}"
    if name == "Monitor" or name.startswith("mcp__"):
        return f"{name} {json.dumps(inp)[:CMD_MAX]}"
    return ""


def digest(path, wrappers):
    """Return (lines, stats) for one transcript."""
    pending = {}  # tool_use_id -> n, for the calls kept
    names = {}  # tool_use_id -> tool name, for every call
    unkept = {}  # tool_use_id -> its time and command, for the shell commands not kept (yet)
    lines, stats = [], {"calls": 0, "bad": 0, "talk": 0}
    n = 0
    with open(path, encoding="utf-8", errors="replace") as f:
        for raw in f:
            try:
                e = json.loads(raw)
            except ValueError:
                continue
            msg = e.get("message")
            if not isinstance(msg, dict) or not isinstance(msg.get("content"), list):
                continue
            ts = (e.get("timestamp") or "")[11:19]
            for b in msg["content"]:
                if not isinstance(b, dict):
                    continue
                t = b.get("type")
                if t == "tool_use":
                    name, inp = b.get("name", ""), b.get("input") or {}
                    cmd = tool_input_text(name, inp)
                    names[b.get("id")] = name
                    hit = (
                        (name == "Bash" and runs_box(cmd, wrappers))
                        or (name == "Skill" and "omabox" in cmd)
                        or (name == "Edit" and "/omabox/" in cmd)
                        or (name.startswith("mcp__") or name == "Monitor") and "box" in cmd
                    )
                    if cmd and hit:
                        n += 1
                        stats["calls"] += 1
                        pending[b.get("id")] = n
                        lines.append(f"\n[{n}] {ts} {name}: {clip_command(cmd)}")
                    elif name == "Bash":
                        unkept[b.get("id")] = (ts, cmd)
                    continue
                if t == "tool_result" and b.get("tool_use_id") in unkept:
                    # A command omabox answered counts, however it was called.
                    at, cmd = unkept.pop(b["tool_use_id"])
                    out = result_text(b, e)
                    if ANSWER.search(out) and not GUARD.search(out):
                        n += 1
                        stats["calls"] += 1
                        pending[b["tool_use_id"]] = n
                        lines.append(f"\n[{n}] {at} Bash: {clip_command(cmd)}")
                if t == "tool_result" and b.get("tool_use_id") not in pending:
                    # Any command the guard stopped counts, whatever it was.
                    out = result_text(b, e)
                    if names.get(b.get("tool_use_id")) == "Bash" and GUARD.search(out):
                        n += 1
                        stats["calls"] += 1
                        stats["bad"] += 1
                        lines.append(f"\n[{n}] {ts} (a command the guard answered)")
                        lines.append(f"  -> [{n}] GUARD: " + clip(out, RESULT_BAD_MAX).replace("\n", "\n     "))
                elif t == "tool_result":
                    k = pending.pop(b["tool_use_id"])
                    out = result_text(b, e)
                    guard = names.get(b["tool_use_id"]) == "Bash" and bool(GUARD.search(out))
                    bad = guard or bool(b.get("is_error")) or bool(BAD.search(out))
                    if bad:
                        stats["bad"] += 1
                    tag = "GUARD" if guard else "FAILED?" if bad else "ok"
                    body = clip(out, RESULT_BAD_MAX if bad else RESULT_OK_MAX)
                    lines.append(f"  -> [{k}] {tag}: " + body.replace("\n", "\n     "))
                elif t in ("text", "thinking") and e.get("type") == "assistant":
                    txt = b.get("text") or b.get("thinking") or ""
                    hits = [p for p in re.split(r"\n\s*\n", txt) if TALK.search(p)]
                    for p in hits[:3]:
                        stats["talk"] += 1
                        who = "thought" if t == "thinking" else "said"
                        lines.append(f"  ({ts} {who}) " + clip(p, TEXT_MAX).replace("\n", "\n     "))
    return lines, stats


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--project", type=Path, default=project_dir(Path.cwd()), metavar="DIR",
                    help="Claude Code's transcript dir for the project (default: the current directory's)")
    ap.add_argument("--session", metavar="ID", help="the session to digest (default: the newest in DIR)")
    ap.add_argument("--out", type=Path, metavar="DIR",
                    help="where the digests go (default: omabox-feedback-<session id> in $TMPDIR or /tmp)")
    ap.add_argument("--no-main", action="store_true", help="skip the session's own transcript: its subagents only")
    ap.add_argument("--wrapper", action="append", default=[], metavar="NAME",
                    help="a script of the project's that drives omabox (look.sh), when its calls are missing; repeatable")
    a = ap.parse_args()

    if a.session:
        main_t = a.project / f"{a.session}.jsonl"
    else:
        ts = sorted(a.project.glob("*.jsonl"), key=lambda p: p.stat().st_mtime)
        if not ts:
            sys.exit(f"no session transcripts in {a.project}")
        main_t = ts[-1]
    sid = main_t.stem
    out = a.out or Path(os.environ.get("TMPDIR", "/tmp")) / f"omabox-feedback-{sid}"
    out.mkdir(parents=True, exist_ok=True)

    todo = [] if a.no_main else [(main_t, {"description": "the session itself"})]
    sub, unread = a.project / sid / "subagents", []
    for t in sorted(sub.rglob("agent-*.jsonl"), key=lambda p: p.stat().st_mtime):
        if t.parent != sub and t.parent.parent != sub / "workflows":
            unread.append(t)
            continue
        meta = t.with_suffix("").with_suffix(".meta.json")
        try:
            m = json.loads(meta.read_text())
        except (OSError, ValueError):
            m = {}
        todo.append((t, m))

    rows = []
    wrappers = {os.path.basename(w) for w in a.wrapper}.union(*(find_wrappers(t) for t, _ in todo))
    for t, m in todo:
        lines, s = digest(t, wrappers)
        name = "session" if t == main_t else t.stem.removeprefix("agent-")
        if t != main_t and t.parent != sub:
            name = f"{t.parent.name}/{name}"
        d = out / f"{name.replace('/', '-')}.txt"
        head = [
            f"# {name}: {m.get('description', '')}",
            f"# transcript {t}",
        ]
        if m.get("worktreePath"):
            head.append(f"# worktree {m['worktreePath']}")
        if m.get("parentAgentId"):
            head.append(f"# spawned by {m['parentAgentId']}")
        d.write_text("\n".join(head + lines) + "\n")
        rows.append((name, m.get("description", ""), s, d.stat().st_size if lines else 0))

    print(f"session {sid}: {len(rows)} transcripts, digests in {out}")
    wide = max([20, *(len(r[0]) for r in rows)])
    print(f"{'transcript':<{wide}} {'calls':>5} {'failed?':>7} {'remarks':>7} {'digest':>8}  description")
    for name, desc, s, size in rows:
        print(f"{name:<{wide}} {s['calls']:>5} {s['bad']:>7} {s['talk']:>7} {size // 1024:>6} K  {desc[:60]}")
    for t in unread:
        print(f"not read (an unknown place): {t}")
    total = sum(r[3] for r in rows)
    print(f"total digest {total // 1024} K; transcripts with no omabox calls or remarks have empty digests")


if __name__ == "__main__":
    main()
