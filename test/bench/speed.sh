#!/bin/bash
# The speed run (#706): how long omabox's own commands take, with no model. Each command is a new
# process, as an agent's are, against small apps in a box of its own (speed/app.py); after each one the
# app's state file, or the command's answer, says whether it did what it should. README.md, "The speed run".
set -euo pipefail

usage() {
  cat <<'EOF'
usage: test/bench/speed.sh [--against BIN]... [--bin BIN] [--seconds N] [--only NAME]... [--out FILE]

Times this checkout's bin/omabox (or --bin BIN): each command as a new process, median and p90 in ms.
--against BIN is another omabox build to time in the same sitting, in turns, in a box of its own
(an unpacked release: DIR/usr/lib/omabox/bin/omabox). This build is then in twice: what it differs
from itself is the noise. A command slower by over 10 % and over three times the noise is timed
again alone, and only then called slower. --seconds is how long to measure (100); --only NAME
times one command of the table. The numbers go to FILE as JSON too.

Run it by itself: beside a suite or a build the numbers mean little.
Exit: 0 every command did what it should, however long it took; 1 one did not; 2 usage.
EOF
}

HERE=$(cd "$(dirname "$0")" && pwd)
bin=$HERE/../../bin/omabox seconds=100 out="" against=() only=()
need() { [ "$#" -ge 2 ] && [ -n "$2" ] || { echo "speed.sh: $1 needs a value" >&2; exit 2; }; }
while [ "$#" -gt 0 ]; do
  case "$1" in
    --against) need "$@"; against+=("$2"); shift 2 ;;
    --bin) need "$@"; bin=$2; shift 2 ;;
    --seconds) need "$@"; seconds=$2; shift 2 ;;
    --only) need "$@"; only+=(--only "$2"); shift 2 ;;
    --out) need "$@"; out=$2; shift 2 ;;
    -h | --help) usage; exit 0 ;;
    *) echo "speed.sh: unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done
[[ "$seconds" =~ ^[1-9][0-9]*$ ]] || { echo "speed.sh: --seconds takes a positive number, not $seconds" >&2; exit 2; }
for b in "$bin" ${against[@]+"${against[@]}"}; do
  [ -f "$b" ] && [ -x "$b" ] || { echo "speed.sh: no omabox at $b" >&2; exit 2; }
done

# The card a user's box gets may be busy with a model or a VM: as in run.sh, the first node not nvidia's.
if [ -z "${OMABOX_RENDER_NODE:-}" ]; then
  for r in /dev/dri/renderD*; do
    [ -e "$r" ] || continue
    drv=$(readlink -f "/sys/class/drm/${r##*/}/device/driver" 2>/dev/null) || drv=""
    [ "${drv##*/}" = nvidia ] || { export OMABOX_RENDER_NODE=$r; break; }
  done
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/omabox-speed.XXXXXX")
builds=("$bin") boxes=()
[ "${#against[@]}" = 0 ] || builds+=("$bin" "${against[@]}")
down() {
  local i
  for i in "${!boxes[@]}"; do "${builds[$i]}" down "${boxes[$i]}" >/dev/null 2>&1 || true; done
  rm -rf "$work"
}
trap down EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP

args=()
for i in "${!builds[@]}"; do
  b=${builds[$i]} box=speed-$$-$i
  boxes+=("$box")
  "$b" up "$box" --no-shell --size 1920x1080 --ro-bind "$HERE/speed" >"$work/log" 2>&1 ||
    { cat "$work/log" >&2; echo "speed.sh: no box from $b" >&2; exit 1; }
  for scene in form count press fill big; do
    "$b" run -b "$box" -d --wait -- python3 "$HERE/speed/app.py" "$scene" "/home/sbx/$scene.json" >"$work/log" 2>&1 ||
      { cat "$work/log" >&2; echo "speed.sh: the app's $scene did not open in $b's box" >&2; exit 1; }
  done
  home=$("$b" path --home -b "$box" 2>/dev/null)
  args+=(--build "$b" "$box" "$home")
done
python3 -I "$HERE/speed/measure.py" --seconds "$seconds" --work "$work" ${out:+--out "$out"} \
  ${only[@]+"${only[@]}"} "${args[@]}"
