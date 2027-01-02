#!/usr/bin/env bash
# test/docs.sh [DIR]: the documents of DIR (default: this checkout) agree with each other and with the
# code (#616), in a second or two and with nothing but git and python3: CI runs it, and so does the
# suite's unit tier (t_unit_docs, which plants each error below and sees it named). Says FILE:LINE for
# each problem and exits 1:
#
#   links     a relative link, or one to a file of this repository on GitHub, whose file is not tracked,
#             or whose #anchor is no heading there
#   findings  a "finding N" cited in the code, the tests or a document that NOTES.md does not have
#   codes     an exit code in `omabox help exit-codes` with no row in skill/ref/cli.md, or a row it
#             does not have; an `Exit(N)` in the code, or an "exit N" in a document, in neither
#   rules     "S1-SN" in AGENTS.md or test/mutants.tsv that stops before SECURITY.md's last rule
#   shells    a shell with a profile in share/desk-shells and a program of its own (not `qs -c NAME`) with no
#             `omabox up` command that starts it in docs/trying-a-shell.md or skill/ref/builds.md (#673)
#   sizes     a document over its cap (CAPS below); a new finding over 3 KB; a line of SECURITY.md
#             over SECURITY_LINE
set -euo pipefail

ROOT=$(cd "${1:-$(dirname "${BASH_SOURCE[0]}")/..}" && pwd)

# The longest line SECURITY.md may have, in bytes; 0: not checked. Its rules were one table row each, up
# to 12 KB a line, until #615 made them sections.
SECURITY_LINE=${OMABOX_DOCS_SECURITY_LINE:-300}

python3 -I - "$ROOT" "$SECURITY_LINE" <<'PY'
import bisect, os, re, subprocess, sys
from urllib.parse import unquote

root, security_line = sys.argv[1], int(sys.argv[2])
# In bytes. SKILL.md is loaded whole by every agent's task (finding 723): its cap grows only with what it must
# say. The others have about 10% to spare: over it, move something out rather than raise the cap.
CAPS = {"README.md": 10240, "AGENTS.md": 7900, "CONTRIBUTING.md": 8192, "skill/SKILL.md": 6180}
FINDING_CAP, FINDING_FROM = 3072, 932  # the older findings are exempt
REPO = re.compile(r"https://github\.com/diogochaves/omabox/(?:blob|tree|raw)/main/")

bad = []
def no(path, line, what):
    bad.append((path, line, what))

ls = subprocess.run(["git", "-C", root, "ls-files", "-z"], stdout=subprocess.PIPE, check=True).stdout
tracked = [f for f in os.fsdecode(ls).split("\0") if f]
paths = {"."}
for f in tracked:
    while f:
        paths.add(f)
        f = os.path.dirname(f)

text = {}
for f in tracked:
    p = os.path.join(root, f)
    if os.path.isfile(p) and not os.path.islink(p):
        with open(p, "rb") as h:
            b = h.read()
        if b"\0" not in b:
            text[f] = b.decode("utf-8", "replace")
for f in ("NOTES.md", "SECURITY.md", "AGENTS.md", "test/mutants.tsv", "skill/ref/cli.md", "crates/omabox/src/help.txt", *CAPS):
    if f not in text:
        sys.exit(f"docs.sh: no {f} tracked in {root}")
docs = [f for f in text if f.endswith(".md")]

starts = {}
def line_of(f, at):
    if f not in starts:
        starts[f] = [0] + [m.end() for m in re.finditer("\n", text[f])]
    return bisect.bisect_right(starts[f], at)

blank = lambda m: re.sub(r"[^\n]", " ", m.group())
def unfenced(s):
    return re.sub(r"(?ms)^[ \t]*(```+|~~~+).*?^[ \t]*\1[ \t]*$", blank, s)

# links ------------------------------------------------------------------------------------------
anchors = {}
def anchors_of(f):
    """GitHub's anchors of F's headings: lower case, punctuation gone, spaces as -, a repeat -1."""
    if f not in anchors:
        got, seen = set(), {}
        s = unfenced(text[f])
        for m in re.finditer(r"(?m)^ {0,3}#{1,6}[ \t]+(.*?)[ \t]*#*[ \t]*$", s):
            t = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", m.group(1))
            t = re.sub(r"[^\w\- ]", "", t.lower()).replace(" ", "-")
            n = seen.get(t, 0)
            seen[t] = n + 1
            got.add(f"{t}-{n}" if n else t)
        got.update(re.findall(r"<[^>]*\b(?:id|name)=\"([^\"]+)\"", s))
        anchors[f] = got
    return anchors[f]

LINK = re.compile(r"\]\(\s*<?([^)\s>]+)>?(?:\s+\"[^\"]*\")?\s*\)"
                  r"|^ {0,3}\[[^\]^]+\]:[ \t]+<?([^\s>]+)"
                  r"|<[^<>]*?\b(?:src|href|poster)=\"([^\"]+)\"", re.M)
links = 0
for f in docs:
    s = re.sub(r"(`+)(?!`)[^`]+?\1(?!`)", blank, unfenced(text[f]))
    for m in LINK.finditer(s):
        to = next(g for g in m.groups() if g)
        here = REPO.sub("/", to)
        if re.match(r"[a-zA-Z][a-zA-Z0-9+.-]*:|//", here):
            continue
        links += 1
        path, _, anchor = here.partition("#")
        path = unquote(path.partition("?")[0])
        if path.startswith("/"):
            path = os.path.normpath(path.lstrip("/") or ".")
        else:
            path = os.path.normpath(os.path.join(os.path.dirname(f), path)) if path else f
        at = line_of(f, m.start())
        if path not in paths:
            no(f, at, f"link to {to}: no such tracked file")
        elif anchor and path.endswith(".md") and unquote(anchor) not in anchors_of(path):
            no(f, at, f"link to {to}: no such heading in {path}")

# findings ---------------------------------------------------------------------------------------
notes = text["NOTES.md"]
head = re.search(r"(?m)^## Findings.*$", notes)
if not head:
    sys.exit("docs.sh: NOTES.md has no ## Findings")
end = re.compile(r"(?m)^## ").search(notes, head.end())
end = end.start() if end else len(notes)
entries = [(int(m.group(1)), m.start()) for m in re.compile(r"(?m)^(\d+)\. ").finditer(notes, head.end(), end)]
have = {n for n, _ in entries}
# "finding 9", "findings 1, 2 and 3", "findings 5-7", "NOTES 644, 651"; a comment's line may end anywhere
# in it.
gap = r"(?:[ \t]*\n[ \t]*(?://[/!]?|#+|\*|--)?[ \t]*|[ \t]+)"
CITE = re.compile(rf"\b(?:[Ff]indings?|NOTES){gap}(\d+(?!\w|\.\d)(?:(?:,{gap}(?:and{gap})?|{gap}and{gap}|[-–])\d+(?!\w|\.\d))*)")
cited = 0
for f, s in text.items():
    for m in CITE.finditer(s):
        for n in re.finditer(r"\d+", m.group(1)):
            cited += 1
            if int(n.group()) not in have:
                no(f, line_of(f, m.start(1) + n.start()), f"finding {n.group()} is not in NOTES.md")

# codes ------------------------------------------------------------------------------------------
def codes(f, begin, stop, row):
    m = re.search(begin + r"(.*?)" + stop, text[f], re.S)
    got = {}
    for r in re.finditer(row, m.group(1), re.M) if m else ():
        for c in r.group(1).split(","):
            got[c.strip()] = line_of(f, m.start(1) + r.start())
    if not got:
        sys.exit(f"docs.sh: no exit codes found in {f}: its layout changed, so change docs.sh too")
    return got
code = r"((?:\d+|N|128\+N)(?:, \d+)*)"
HELP, CLI = "crates/omabox/src/help.txt", "skill/ref/cli.md"
helped = codes(HELP, r"(?m)^@\+ exit-codes help\n", r"(?:^@|\Z)", rf"^  {code}  +\S")
rows = codes(CLI, r"(?m)^## Exit codes\n", r"(?:^## |\Z)", rf"^\| *{code} *\|")
for c in helped.keys() - rows.keys():
    no(HELP, helped[c], f"exit code {c} has no row in {CLI}")
for c in rows.keys() - helped.keys():
    no(CLI, rows[c], f"exit code {c} is not in `omabox help exit-codes`")
known = helped.keys() | rows.keys()
for f, s in text.items():
    if f.startswith("crates/") and f.endswith(".rs"):
        s = re.split(r"(?m)^#\[cfg\(test\)\]\nmod ", s)[0]
        say = re.finditer(r"\bExit\((\d+)\)|\b\w*_RC: \w+ = (\d+)", s)
    elif f == "README.md" or f == "SECURITY.md" or f.startswith(("docs/", "skill/")) and f.endswith(".md"):
        say = re.finditer(r"\b[Ee]xit(?:s|ed)?(?: code| status| with)?s?\s+`?(\d+)\b", s)
    else:
        continue
    for m in say:
        c = m.group(1) or m.group(2)
        if c not in known:
            no(f, line_of(f, m.start()), f"exit code {c} is not in `omabox help exit-codes`")

# rules ------------------------------------------------------------------------------------------
last = max((int(n) for n in re.findall(r"(?m)^#+ +S(\d+)\b", text["SECURITY.md"])), default=0)
if not last:
    sys.exit("docs.sh: no rule found in SECURITY.md: its layout changed, so change docs.sh too")
for f in ("AGENTS.md", "test/mutants.tsv"):
    said = list(re.finditer(r"\bS1[-–]S(\d+)\b", text[f]))
    if not said:
        no(f, 1, f"does not name the rules as S1-S{last}")
    for m in said:
        if int(m.group(1)) != last:
            no(f, line_of(f, m.start()), f"{m.group()}: SECURITY.md's last rule is S{last}")

# shells -----------------------------------------------------------------------------------------
starts_of = {}
for f in text:
    m = f.startswith("share/desk-shells/") and re.search(r"(?m)^start (.+)$", text[f])
    if m and m.group(1).split()[0] not in ("qs", "quickshell"):
        starts_of[f] = m.group(1)
if not starts_of:
    sys.exit("docs.sh: no shell with a program of its own in share/desk-shells: its layout changed, so change docs.sh too")
for page in ("docs/trying-a-shell.md", "skill/ref/builds.md"):
    said = re.sub(r"\s+", " ", text.get(page, ""))
    for f, start in sorted(starts_of.items()):
        cmd = f"'{start}'" if " " in start else start
        if not re.search(rf"omabox up (?:(?!omabox )[^`])*--shell {re.escape(cmd)}(?![\w-])", said):
            no(page, 1, f"no `omabox up ... --shell {cmd}` ({f})")

# sizes ------------------------------------------------------------------------------------------
size = lambda s: len(s.encode())
for f, cap in CAPS.items():
    if size(text[f]) > cap:
        no(f, 1, f"{size(text[f])} bytes, over its cap of {cap}")
for (n, at), (_, to) in zip(entries, entries[1:] + [(0, end)]):
    b = size(notes[at:to].rstrip())
    if n >= FINDING_FROM and b > FINDING_CAP:
        no("NOTES.md", line_of("NOTES.md", at), f"finding {n} is {b} bytes, over {FINDING_CAP}")
if security_line:
    for i, l in enumerate(text["SECURITY.md"].split("\n"), 1):
        if size(l) > security_line:
            no("SECURITY.md", i, f"a line of {size(l)} bytes, over {security_line}")

for f, l, what in sorted(set(bad)):
    print(f"{f}:{l}: {what}")
if bad:
    sys.exit(1)
print(f"documents ok: {links} links, {cited} citations of {len(have)} findings, {len(known)} exit codes, rules S1-S{last}")
PY
