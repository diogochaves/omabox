"""The clock of test/bench/speed.sh, which starts the boxes and the apps: every command once per build and
round, the builds in a new order each round, so that the machine's load falls on all of them alike."""

import argparse
import json
import os
import random
import statistics
import subprocess
import sys
import time

SLOWER, NOISES = 10, 3  # Slower: by over 10 %, and by over three times what a build differs from itself.
AGAIN = 15  # Rounds of the second look at a command that seemed slower.
SELDOM = {"press, nothing changes": 4}  # Waits its 2 s by design: timed once in so many rounds.


def window(scene):
  return ["--window", f"title:Bench {scene}"]


# name: (arguments, what tells that it worked). A string is a part of the answer; a pair is a scene's state
# file and key with what the key must be after, from what it was before; "png" is the file of -o.
typed = lambda before, now: now != before and now.endswith("x")
filled = lambda _, now: now == filled.text
COMMANDS = {
  "run -- true": (["run", "--", "true"], ""),
  "windows": (["windows"], "Bench form"),
  "controls": (["controls", *window("form")], "Newsletter"),
  "controls, 1600 nodes": (["controls", *window("big")], "Remove"),
  "tree": (["tree", *window("form")], "New customer"),
  "tree, 1600 nodes": (["tree", "--all", *window("big")], "Row 399"),
  "shot --window": (["shot", *window("form"), "-o", "@PNG@"], "png"),
  "press": (["press", "Add chair", *window("count")], ("count", "chairs", lambda b, n: n == b + 1)),
  "press, nothing changes": (["press", "Refresh", *window("press")], ("press", "refreshed", lambda b, n: n == b + 1)),
  "press --no-changes": (["press", "Refresh", "--no-changes", *window("press")],
                         ("press", "refreshed", lambda b, n: n == b + 1)),
  "press --text": (["press", "Name", "--text", "@TEXT@", *window("form")], ("form", "name", filled)),
  "keys": (["keys", *window("fill"), "x"], ("fill", "nickname", typed)),
  "keys --wait --tree": (["keys", *window("fill"), "--wait", "--tree", "x"], ("fill", "nickname", typed)),
}


class Build:
  def __init__(self, binary, box, home):
    self.binary, self.box, self.home, self.lacks = binary, box, home, set()
    said = subprocess.run([binary, "--version"], capture_output=True, text=True).stdout.split()
    self.name = said[1] if len(said) > 1 else "?"

  def state(self, scene, key):
    with open(f"{self.home}/{scene}.json") as f:
      return json.load(f)[key]

  def time(self, name, work):
    """One run of the command: its milliseconds, and what was wrong with it ("" when nothing was)."""
    args, want = COMMANDS[name]
    filled.text, png = f"t{time.time_ns() % 10**6}", f"{work}/shot.png"
    if os.path.exists(png):
      os.remove(png)
    args = [{"@TEXT@": filled.text, "@PNG@": png}.get(a, a) for a in args]
    before = self.state(*want[:2]) if isinstance(want, tuple) else None
    if want[2:] == (typed,) and len(before) > 30:
      # Emptied, untimed: in a full field one more x only scrolls it, the same picture, and --wait rightly
      # says that nothing changed.
      subprocess.run([self.binary, args[0], "-b", self.box, *window("fill"), "--wait", "ctrl+a", "BackSpace"], capture_output=True)
      before = self.state(*want[:2])
    began = time.perf_counter()
    ran = subprocess.run([self.binary, args[0], "-b", self.box, *args[1:]], capture_output=True, text=True)
    took = (time.perf_counter() - began) * 1000
    if ran.returncode:
      return took, f"exit {ran.returncode}: {ran.stderr.strip()[-200:]}"
    if want == "png":
      return took, "" if os.path.exists(png) and open(png, "rb").read(4) == b"\x89PNG" else "no picture"
    if isinstance(want, str):
      return took, "" if want in ran.stdout else f"no {want!r} in its answer"
    for _ in range(50):  # The app may write a moment after the command ends.
      now = self.state(*want[:2])
      if want[2](before, now):
        return took, ""
      time.sleep(.01)
    return took, f"the app's {want[1]} was {before!r} and is {now!r}"


def rounds(builds, names, times, wrong, work, until):
  """Rounds until until(n) is true. The first is not counted: it finds caches cold."""
  n = 0
  while n < 2 or not until(n):
    for name in names:
      if len(names) > 1 and n % SELDOM.get(name, 1):
        continue
      order = [i for i, b in enumerate(builds) if name not in b.lacks]
      random.Random(f"{n} {name}").shuffle(order)
      for i in order:
        took, bad = builds[i].time(name, work)
        if bad.startswith("exit 2") and n == 0 and i > 1:  # An older omabox without this command or option.
          builds[i].lacks.add(name)
        elif bad:
          wrong.append(f"{builds[i].name}: {name}: {bad}")
        elif n:
          times.setdefault((name, i), []).append(took)
    n += 1
  return n - 1


def p90(values):
  return sorted(values)[max(0, -(-len(values) * 9 // 10) - 1)]


def compared(times, name, old):
  """This build against another, and against itself, in %."""
  mid = [statistics.median(times[(name, i)]) for i in (0, 1, old)]
  return 100 * (statistics.mean(mid[:2]) / mid[2] - 1), 100 * abs(mid[1] / mid[0] - 1)


def slower(times, name, old):
  by, noise = compared(times, name, old)
  return by > SLOWER and by > NOISES * noise


def main():
  asked = argparse.ArgumentParser()
  asked.add_argument("--build", nargs=3, action="append", required=True)
  asked.add_argument("--seconds", type=int, required=True)
  asked.add_argument("--work", required=True)
  asked.add_argument("--only", action="append")
  asked.add_argument("--out")
  asked = asked.parse_args()
  names = asked.only or list(COMMANDS)
  if unknown := [n for n in names if n not in COMMANDS]:
    print(f"speed.sh: no command {unknown[0]!r}; there are: {'; '.join(COMMANDS)}", file=sys.stderr)
    return 2
  builds = [Build(*b) for b in asked.build]
  times, wrong, olds = {}, [], range(2, len(builds))
  began, load = time.time(), os.getloadavg()[0]
  n = rounds(builds, names, times, wrong, asked.work, lambda _: time.time() - began >= asked.seconds)

  print(f"{n} rounds in {time.time() - began:.0f} s, load {load:.1f} before and {os.getloadavg()[0]:.1f} after; "
        "median and p90 in ms")
  heads = [b.name + (" again" if i == 1 else "") for i, b in enumerate(builds)]
  print(" " * 24 + "".join(f"{h:>18}" for h in heads) + ("   noise" if olds else "")
        + "".join(f"{'to ' + builds[i].name:>12}" for i in olds))
  for name in names:
    line = f"{name:24}"
    for i in range(len(builds)):
      v = times.get((name, i))
      line += f"{statistics.median(v):11.0f}{p90(v):7.0f}" if v else f"{'-':>18}"
    if olds and all((name, i) in times for i in (0, 1)):
      line += f"{100 * abs(statistics.median(times[(name, 1)]) / statistics.median(times[(name, 0)]) - 1):7.1f}%"
      line += "".join(f"{compared(times, name, i)[0]:+11.1f}%" if (name, i) in times else f"{'-':>12}" for i in olds)
    print(line)

  complete = lambda t, name, i: all((name, x) in t for x in (0, 1, i))
  suspects = [(name, i) for name in names for i in olds if complete(times, name, i) and slower(times, name, i)]
  again = {}
  if suspects:
    print(f"\nTimed again, alone, {AGAIN} rounds:")
    rounds(builds, sorted({name for name, _ in suspects}), again, wrong, asked.work, lambda k: k > AGAIN)
    for name, i in suspects:
      if not complete(again, name, i):
        continue
      by, noise = compared(again, name, i)
      verdict = "SLOWER" if slower(again, name, i) else "not slower"
      print(f"  {name}: {verdict} than {builds[i].name} ({by:+.1f} %, noise {noise:.1f} %)")
  elif olds:
    print("\nNo command is slower.")

  if asked.out:
    with open(asked.out, "w") as f:
      json.dump({"load": load, "builds": heads, "ms": {n: [times.get((n, i), []) for i in range(len(builds))] for n in names},
                 "again": {n: [again.get((n, i), []) for i in range(len(builds))] for n in {s[0] for s in suspects}}}, f)
  if wrong:
    print(f"\n{len(wrong)} wrong:", *sorted(set(wrong))[:20], sep="\n  ", file=sys.stderr)
  return 1 if wrong else 0


sys.exit(main())
