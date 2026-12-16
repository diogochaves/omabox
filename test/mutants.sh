#!/usr/bin/env bash
# test/mutants.sh: proves the security tests fail without their checks (#592), before a release.
#
#   test/mutants.sh [NAME...]     each entry of test/mutants.tsv (or those named): a throwaway worktree
#                                 of HEAD, the entry's patch applied, the build (cargo and tools/*),
#                                 its tests run there (test/run.sh -j 1; cargo test); one line each:
#                                   caught   every test it names failed
#                                   MISSED   a test it names passed with the check gone: it does not
#                                            test the check (fix the test)
#                                   SKIPPED  a test it names skipped here and failed nothing (a tool
#                                            this machine lacks): not proven
#                                   BROKEN   the patch no longer applies, the build failed, or a test
#                                            it names is gone or did not run (fix the entry, never
#                                            delete it)
#                                 exit 0 only when every one is caught
#   test/mutants.sh --check [NAME...]   no build: each patch applies to this checkout as it is, and
#                                 each test it names exists (BROKEN or ok; seconds)
#   test/mutants.sh --list        the entries: name, rule, tests
#   --rev REV                     the commit the worktrees are made from (default HEAD; the registry
#                                 and patches are this checkout's)
#   --log DIR                     each entry's whole output as DIR/NAME.log (default
#                                 ~/.local/state/omabox/mutants/DATE-PID)
#
# The worktrees are .worktrees/omabox/mutant-NAME beside the main checkout (OMABOX_MUTANTS_DIR names
# another folder), one at a time, each removed when its entry ends, failed or stopped (Ctrl-C, a TERM)
# too. The main checkout and this one are never written to. Box tests run with the suite's own rules:
# from a Hyprland session, headless, nothing on your desktop. Each entry is a build: run it before a
# release (CONTRIBUTING.md), not in every suite.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
REG=$ROOT/test/mutants.tsv
die() { echo "mutants.sh: $*" >&2; exit 2; }

mode=run rev=HEAD logdir="" names=()
while [ $# -gt 0 ]; do
  case $1 in
    --check) mode=check ;;
    --list) mode=list ;;
    --rev) [ $# -ge 2 ] || die "--rev: a commit"; rev=$2; shift ;;
    --log) [ $# -ge 2 ] || die "--log: a folder"; logdir=$2; shift ;;
    -h|--help) sed -n '2,/^set -euo/p' "${BASH_SOURCE[0]}" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
    -*) die "unknown option $1 (--check, --list, --rev REV, --log DIR)" ;;
    *) names+=("$1") ;;
  esac
  shift
done

# The registry: NAME RULE TESTS WHAT, tab-separated. Each line checked as it is read.
E_NAME=() E_RULE=() E_TESTS=() E_WHAT=()
while IFS=$'\t' read -r n r t w extra || [ -n "$n" ]; do
  [[ -z $n || $n == \#* ]] && continue
  [ -z "${extra:-}" ] || die "$REG: $n: more than four columns"
  [[ $n =~ ^[a-z0-9][a-z0-9-]*$ ]] || die "$REG: '$n' is no entry name (a-z, 0-9, -)"
  [[ $r =~ ^S([1-9]|1[0-2])$ ]] || die "$REG: $n: '$r' is no rule (S1-S12)"
  [ -n "$t" ] || die "$REG: $n: no test named"
  for x in $t; do
    [[ $x =~ ^t_[a-z0-9_]+$ || $x =~ ^cargo:[A-Za-z0-9_:]+$ ]] || die "$REG: $n: '$x' is no test (t_NAME or cargo:FILTER)"
  done
  [ -f "$ROOT/test/mutants/$n.patch" ] || die "$REG: $n: no test/mutants/$n.patch"
  for x in "${E_NAME[@]}"; do [ "$x" != "$n" ] || die "$REG: $n twice"; done
  E_NAME+=("$n") E_RULE+=("$r") E_TESTS+=("$t") E_WHAT+=("$w")
done < "$REG"
# (a patch with no entry is a mutant nobody runs)
for p in "$ROOT"/test/mutants/*.patch; do
  n=${p##*/}; n=${n%.patch}
  [[ " ${E_NAME[*]} " == *" $n "* ]] || die "test/mutants/$n.patch has no entry in $REG"
done

sel=()
if [ ${#names[@]} = 0 ]; then
  sel=("${!E_NAME[@]}")
else
  for n in "${names[@]}"; do
    found=""
    for i in "${!E_NAME[@]}"; do [ "${E_NAME[i]}" != "$n" ] || found=$i; done
    [ -n "$found" ] || die "no entry named $n (test/mutants.sh --list)"
    sel+=("$found")
  done
fi

if [ $mode = list ]; then
  for i in "${sel[@]}"; do printf '%-30s %-4s %s\n' "${E_NAME[i]}" "${E_RULE[i]}" "${E_TESTS[i]}"; done
  exit 0
fi

# missing_tests DIR TESTS: the t_ tests of TESTS that DIR's test/run.sh does not define.
missing_tests() {
  local x out=""
  for x in $2; do
    [[ $x == t_* ]] || continue
    grep -q "^$x() {" "$1/test/run.sh" || out+="$x "
  done
  printf '%s' "${out% }"
}

if [ $mode = check ]; then
  bad=0
  for i in "${sel[@]}"; do
    n=${E_NAME[i]} why=""
    out=$(git -C "$ROOT" apply --check "$ROOT/test/mutants/$n.patch" 2>&1) || why="its patch no longer applies: ${out%%$'\n'*}"
    [ -n "$why" ] || { m=$(missing_tests "$ROOT" "${E_TESTS[i]}"); [ -z "$m" ] || why="no such test in test/run.sh: $m"; }
    if [ -n "$why" ]; then printf 'BROKEN  %s: %s\n' "$n" "$why"; bad=1
    else printf 'ok      %s\n' "$n"; fi
  done
  exit $bad
fi

# --- running them ---
command -v cargo >/dev/null || die "no cargo here"
rev_id=$(git -C "$ROOT" rev-parse --verify -q "$rev^{commit}") || die "--rev: no commit $rev"
common=$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir)
WTDIR=${OMABOX_MUTANTS_DIR:-$(dirname "$(dirname "$common")")/.worktrees/omabox}
[ -n "$logdir" ] || logdir=${XDG_STATE_HOME:-$HOME/.local/state}/omabox/mutants/$(date +%Y%m%d-%H%M%S)-$$
mkdir -p "$WTDIR" "$logdir"
logdir=$(cd "$logdir" && pwd)

WT="" CHILD=""
# drop_worktree: the entry's worktree gone, whatever state it is in (its build, the suite's files).
drop_worktree() {
  [ -n "$WT" ] || return 0
  if ! git -C "$ROOT" worktree remove --force "$WT" >/dev/null 2>&1; then
    chmod -R u+w "$WT" 2>/dev/null || true
    rm -rf "$WT"
    git -C "$ROOT" worktree prune >/dev/null 2>&1 || true
  fi
  WT=""
}
# shellcheck disable=SC2329 # (called by the traps below)
# on_signal SIG: what is running stopped, the worktree removed, then out with the signal's status.
# The child first, alone (the suite takes its boxes down on a TERM), then whatever is left of its
# process group (cargo's rustc outlives a TERM to cargo).
on_signal() {
  trap - INT TERM HUP
  if [ -n "$CHILD" ]; then
    kill -TERM "$CHILD" 2>/dev/null || true; wait "$CHILD" 2>/dev/null || true
    kill -TERM -- "-$CHILD" 2>/dev/null || true
    local i; for i in $(seq 50); do kill -0 -- "-$CHILD" 2>/dev/null || break; sleep 0.1; done
  fi
  drop_worktree
  echo "mutants.sh: stopped by SIG$1 (the worktree is removed; logs in $logdir)" >&2
  case $1 in INT) exit 130 ;; HUP) exit 129 ;; *) exit 143 ;; esac
}
trap 'on_signal INT' INT
trap 'on_signal TERM' TERM
trap 'on_signal HUP' HUP
trap drop_worktree EXIT

# child LOG CMD...: CMD, its output appended to LOG, in the background so a signal reaches the trap
# at once (bash runs a trap only after a foreground command ends), in a process group of its own
# (setsid) for on_signal. Its status.
child() {
  local log=$1 rc=0; shift
  setsid "$@" >> "$log" 2>&1 < /dev/null &
  CHILD=$!
  wait "$CHILD" || rc=$?
  CHILD=""
  return "$rc"
}

# BUILD, run by bash -c with the worktree as $1: omabox and its tools, as AGENTS.md builds a worktree.
# shellcheck disable=SC2016 # (expanded by that bash)
BUILD='cd "$1" && cargo build --release --locked -q && install -Dm755 target/release/omabox build/omabox || exit 1
for m in "$1"/tools/*/Makefile; do make -s -C "${m%/Makefile}" || exit 1; done'

# run_entry I: one entry; prints its verdict line, returns 0 only when caught.
run_entry() {
  local i=$1 n=${E_NAME[$1]} log step x rc out caught=() missed=() skipped=() broken="" t_tests=() cargo_tests=()
  log=$logdir/$n.log step=$logdir/.$n.step
  : > "$log"
  for x in ${E_TESTS[i]}; do if [[ $x == t_* ]]; then t_tests+=("$x"); else cargo_tests+=("${x#cargo:}"); fi; done
  local w=$WTDIR/mutant-$n
  if [ -e "$w" ]; then   # (not ours: never removed here)
    printf 'BROKEN  %s: %s is there already (another run, or a leftover: git worktree remove --force %s)\n' "$n" "$w" "$w"
    return 1
  fi
  echo "== $n ($(date '+%F %T')): worktree $w of ${rev_id:0:12}" >> "$log"
  WT=$w
  child "$log" git -C "$ROOT" worktree add -q --detach "$WT" "$rev_id" ||
    { drop_worktree; printf 'BROKEN  %s: no worktree (see %s)\n' "$n" "$log"; return 1; }
  if ! child "$log" git -C "$WT" apply --whitespace=nowarn "$ROOT/test/mutants/$n.patch"; then
    broken="its patch no longer applies"
  elif x=$(missing_tests "$WT" "${E_TESTS[i]}"); [ -n "$x" ]; then
    broken="no such test in test/run.sh: $x"
  elif [ ${#t_tests[@]} -gt 0 ] && ! { echo "== build" >> "$log"; child "$log" bash -c "$BUILD" _ "$WT"; }; then
    broken="the build failed"
  fi
  if [ -n "$broken" ]; then
    drop_worktree
    printf 'BROKEN  %s: %s (see %s)\n' "$n" "$broken" "$log"
    return 1
  fi
  # cargo's: each filter's tests (the #[ignore]d too), one of them FAILED.
  for x in "${cargo_tests[@]}"; do
    echo "== cargo test $x" >> "$log"
    : > "$step"; rc=0
    child "$step" cargo test --locked --manifest-path "$WT/Cargo.toml" -- "$x" --include-ignored || rc=$?
    out=$(cat "$step"); cat "$step" >> "$log"
    if ! grep -q '^test result: ' <<<"$out"; then broken="cargo test did not build or run (rc $rc)"; break; fi
    if grep -Eq "^test [^ ]*${x}[^ ]* \.\.\. FAILED$" <<<"$out"; then caught+=("cargo:$x")
    elif grep -Eq "^test [^ ]*${x}[^ ]* \.\.\. ok$" <<<"$out"; then missed+=("cargo:$x")
    else broken="cargo:$x names no test"; break; fi
  done
  # the suite's: run alone, one at a time; each named test has a FAIL line of its own.
  if [ -z "$broken" ] && [ ${#t_tests[@]} -gt 0 ]; then
    echo "== test/run.sh -j 1 ${t_tests[*]}" >> "$log"
    : > "$step"; rc=0
    child "$step" "$WT/test/run.sh" -j 1 "${t_tests[@]}" || rc=$?
    out=$(cat "$step"); cat "$step" >> "$log"
    for x in "${t_tests[@]}"; do
      if grep -q "^  FAIL $x: " <<<"$out"; then caught+=("$x")
      elif ! grep -qx "${x#t_}" <<<"$out"; then broken="$x did not run (the suite's rc $rc)"; break
      elif grep -q "^  skip $x: " <<<"$out"; then skipped+=("$x ($(grep -m1 "^  skip $x: " <<<"$out" | cut -d' ' -f4-))")
      else missed+=("$x"); fi
    done
  fi
  drop_worktree
  rm -f "$step"
  if [ -n "$broken" ]; then printf 'BROKEN  %s: %s (see %s)\n' "$n" "$broken" "$log"; return 1; fi
  if [ ${#missed[@]} -gt 0 ]; then printf 'MISSED  %s: passed with the check gone: %s (see %s)\n' "$n" "${missed[*]}" "$log"; return 1; fi
  if [ ${#skipped[@]} -gt 0 ]; then printf 'SKIPPED %s: %s\n' "$n" "${skipped[*]}"; return 1; fi
  printf 'caught  %s: %s\n' "$n" "${caught[*]}"
}

echo "mutants of ${rev_id:0:12}: ${#sel[@]} entries, worktrees in $WTDIR, logs in $logdir"
bad=0
for i in "${sel[@]}"; do run_entry "$i" || bad=1; done
exit $bad
