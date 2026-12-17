#!/usr/bin/env bash
# test/mutants.sh: proves the security tests fail without their checks (#592), before a release.
#
#   test/mutants.sh [NAME...]     first the tests every entry (or those named) names, once, on a
#                                 worktree of HEAD as it is (the baseline: each must pass there); then
#                                 each entry: a throwaway worktree of HEAD, its patch applied, the
#                                 build (cargo and tools/*), its tests run there (test/run.sh -j 1;
#                                 cargo test); one line each:
#                                   caught   every test it names failed, and passed on the baseline
#                                   MISSED   a test it names passed with the check gone, or skipped a
#                                            check the entry does not excuse: it does not test the
#                                            check (fix the test)
#                                   SKIPPED  a test it names failed nothing and skipped what the entry
#                                            excuses (its fifth column: a tool this machine lacks):
#                                            not proven; read its log
#                                   BROKEN   the patch no longer applies, the build failed, a test it
#                                            names is gone or did not run, or failed on the baseline
#                                            too (fix the entry, or what fails there; never delete it)
#                                 exit 0 only when every one is caught
#   test/mutants.sh --check [NAME...]   no build: each patch applies to this checkout as it is, and
#                                 each test it names exists (BROKEN or ok; seconds)
#   test/mutants.sh --list        the entries: name, rule, tests
#   --rev REV                     the commit the worktrees are made from (default HEAD; the registry
#                                 and patches are this checkout's)
#   --log DIR                     each entry's whole output as DIR/NAME.log (default
#                                 ~/.local/state/omabox/mutants/DATE-PID)
#
# The worktrees are .worktrees/omabox/mutant-NAME.PID (the baseline's mutant.PID) beside the main
# checkout (OMABOX_MUTANTS_DIR names another folder), one run's own, one at a time, each removed when
# its entry ends, failed or stopped (Ctrl-C, a TERM) too. The main checkout and this one are never
# written to; the builds go to each worktree's target/ whatever CARGO_TARGET_DIR says, and the suite
# runs without OMABOX_TEST_STRICT (a skip read as a FAIL would read as caught). Box tests run with the
# suite's own rules: from a Hyprland session, headless, nothing on your desktop. Each entry is a build:
# run it before a release (CONTRIBUTING.md), not in every suite.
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

# The registry: NAME RULE TESTS WHAT [SKIP], tab-separated. Each line checked as it is read.
E_NAME=() E_RULE=() E_TESTS=() E_WHAT=() E_SKIP=()
while IFS=$'\t' read -r n r t w k extra || [ -n "$n" ]; do
  [[ -z $n || $n == \#* ]] && continue
  [ -z "${extra:-}" ] || die "$REG: $n: more than five columns"
  [[ $n =~ ^[a-z0-9][a-z0-9-]*$ ]] || die "$REG: '$n' is no entry name (a-z, 0-9, -)"
  [[ $r =~ ^S([1-9]|1[0-2])$ ]] || die "$REG: $n: '$r' is no rule (S1-S12)"
  [ -n "$t" ] || die "$REG: $n: no test named"
  for x in $t; do
    [[ $x =~ ^t_[a-z0-9_]+$ || $x =~ ^cargo:[A-Za-z0-9_:]+$ ]] || die "$REG: $n: '$x' is no test (t_NAME or cargo:FILTER)"
  done
  [ -f "$ROOT/test/mutants/$n.patch" ] || die "$REG: $n: no test/mutants/$n.patch"
  for x in "${E_NAME[@]}"; do [ "$x" != "$n" ] || die "$REG: $n twice"; done
  E_NAME+=("$n") E_RULE+=("$r") E_TESTS+=("$t") E_WHAT+=("$w") E_SKIP+=("${k:-}")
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

# missing_tests DIR TESTS: the tests of TESTS that DIR does not have: a t_ test test/run.sh does not
# define, a cargo:FILTER whose last part is in no fn name of the crate (of its module's file, when the
# filter names one: net::tests::rules looks in net.rs or net/). A read of the source, not cargo's list:
# --check builds nothing; the run's baseline still says "names no test" for what this lets by.
missing_tests() {
  local x out="" f seg mod src
  for x in $2; do
    case $x in
      t_*) grep -q "^$x() {" "$1/test/run.sh" || out+="$x " ;;
      cargo:*)
        f=${x#cargo:} seg=${f##*::} src=$1/crates/omabox/src
        if [[ $f == *::* ]]; then
          mod=${f%%::*} src=""
          [ -e "$1/crates/omabox/src/$mod.rs" ] && src+="$1/crates/omabox/src/$mod.rs "
          [ -d "$1/crates/omabox/src/$mod" ] && src+="$1/crates/omabox/src/$mod "
        fi
        # shellcheck disable=SC2086 # src is one or two paths, none with spaces (the crate's own)
        { [ -n "$src" ] && command grep -rqE "fn [A-Za-z0-9_]*${seg}[A-Za-z0-9_]*[[:space:]]*[(<]" $src; } || out+="$x "
        ;;
    esac
  done
  printf '%s' "${out% }"
}

if [ $mode = check ]; then
  bad=0
  for i in "${sel[@]}"; do
    n=${E_NAME[i]} why=""
    out=$(git -C "$ROOT" apply --check "$ROOT/test/mutants/$n.patch" 2>&1) || why="its patch no longer applies: ${out%%$'\n'*}"
    [ -n "$why" ] || { m=$(missing_tests "$ROOT" "${E_TESTS[i]}"); [ -z "$m" ] || why="no such test: $m"; }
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
STEP=$logdir/.step BLOG=$logdir/_baseline.log
# (--strict would make a skipped check a FAIL, read here as caught; a target dir of the caller's would
# take the builds out of the worktrees, maybe into the main checkout's)
unset OMABOX_TEST_STRICT CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR

WT="" CHILD="" WHY=""
# drop_worktree: the worktree gone, whatever state it is in (its build, the suite's files). WT is only
# ever a path of this run's own (make_worktree), so nothing another run uses is removed.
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
  rm -f "$STEP"
  echo "mutants.sh: stopped by SIG$1 (the worktree is removed; logs in $logdir)" >&2
  case $1 in INT) exit 130 ;; HUP) exit 129 ;; *) exit 143 ;; esac
}
trap 'on_signal INT' INT
trap 'on_signal TERM' TERM
trap 'on_signal HUP' HUP
trap 'drop_worktree; rm -f "$STEP"' EXIT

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

# make_worktree PATH LOG: a worktree of rev_id at PATH, WT set to it. PATH carries this run's PID, so
# no other run makes it; one there already is a leftover, never removed here (WHY says so).
make_worktree() {
  if [ -e "$1" ]; then WHY="$1 is there already (a leftover: git worktree remove --force $1)"; return 1; fi
  echo "== worktree $1 of ${rev_id:0:12} ($(date '+%F %T'))" >> "$2"
  WT=$1   # (before the add: a signal mid-add removes what it made)
  child "$2" git -C "$ROOT" worktree add -q --detach "$WT" "$rev_id" || { drop_worktree; WHY="no worktree"; return 1; }
}

# BUILD, run by bash -c with the worktree as $1: omabox and its tools, as AGENTS.md builds a worktree.
# shellcheck disable=SC2016 # (expanded by that bash)
BUILD='cd "$1" && CARGO_TARGET_DIR="$1/target" cargo build --release --locked -q && install -Dm755 target/release/omabox build/omabox || exit 1
for m in "$1"/tools/*/Makefile; do make -s -C "${m%/Makefile}" || exit 1; done'

# build DIR LOG TESTS...: DIR built when TESTS has a t_ one (the suite's tests run the build; cargo
# test builds its own).
build() {
  local dir=$1 log=$2; shift 2
  [[ " $* " == *" t_"* ]] || return 0
  echo "== build" >> "$log"
  child "$log" bash -c "$BUILD" _ "$dir"
}

# run_tests DIR LOG TESTS...: TESTS run in DIR (cargo test for each cargo:FILTER, the #[ignore]d too;
# test/run.sh -j 1 for the t_ ones, alone, one at a time). RES[TEST] for each: fail (a FAIL line of
# its own, a FAILED cargo test), pass, skip (it skipped and failed nothing; SKIPS[TEST] its skip
# lines), gone (no such test, or it did not run). 1, with WHY, when cargo test did not build or run.
declare -A RES=() SKIPS=() BASE=()
SUITE_RC=0
run_tests() {
  local dir=$1 log=$2 x f rc out t_tests=(); shift 2
  RES=() SKIPS=()
  for x in "$@"; do
    if [[ $x == t_* ]]; then t_tests+=("$x"); continue; fi
    f=${x#cargo:}
    echo "== cargo test $f" >> "$log"
    : > "$STEP"; rc=0
    child "$STEP" env CARGO_TARGET_DIR="$dir/target" cargo test --locked --manifest-path "$dir/Cargo.toml" -- "$f" --include-ignored || rc=$?
    out=$(cat "$STEP"); cat "$STEP" >> "$log"
    if ! grep -q '^test result: ' <<<"$out"; then WHY="cargo test did not build or run (rc $rc)"; return 1; fi
    if grep -Eq "^test [^ ]*${f}[^ ]* \.\.\. FAILED$" <<<"$out"; then RES[$x]=fail
    elif grep -Eq "^test [^ ]*${f}[^ ]* \.\.\. ok$" <<<"$out"; then RES[$x]=pass
    else RES[$x]=gone; fi
  done
  [ ${#t_tests[@]} -gt 0 ] || return 0
  echo "== test/run.sh -j 1 ${t_tests[*]}" >> "$log"
  : > "$STEP"; rc=0
  # (From inside the worktree: a box mounts the repo it was started from, and a test that runs the
  # worktree's omabox inside a box, as t_leak_control's nested box does, needs that repo to be it.)
  child "$STEP" env -C "$dir" "$dir/test/run.sh" -j 1 "${t_tests[@]}" || rc=$?
  out=$(cat "$STEP"); cat "$STEP" >> "$log"
  SUITE_RC=$rc
  for x in "${t_tests[@]}"; do
    if grep -q "^  FAIL $x: " <<<"$out"; then RES[$x]=fail
    elif ! grep -qx "${x#t_}" <<<"$out"; then RES[$x]=gone
    elif grep -q "^  skip $x: " <<<"$out"; then RES[$x]=skip SKIPS[$x]=$(grep "^  skip $x: " <<<"$out" | sed 's/^  skip [^ ]* //')
    else RES[$x]=pass; fi
  done
}

# baseline: every test the entries name, once, on rev_id as it is. An entry is caught only by tests
# that pass there: a FAIL that is the machine's, a flake or a box that would not start is not the
# mutant's.
baseline() {
  local i x all=()
  for i in "${sel[@]}"; do
    for x in ${E_TESTS[i]}; do [[ " ${all[*]} " == *" $x "* ]] || all+=("$x"); done
  done
  : > "$BLOG"
  make_worktree "$WTDIR/mutant.$$" "$BLOG" || { echo "BROKEN  the baseline: $WHY (see $BLOG)"; return 1; }
  if ! build "$WT" "$BLOG" "${all[@]}"; then
    drop_worktree; echo "BROKEN  the baseline: the build failed (see $BLOG)"; return 1
  fi
  if ! run_tests "$WT" "$BLOG" "${all[@]}"; then
    drop_worktree; echo "BROKEN  the baseline: $WHY (see $BLOG)"; return 1
  fi
  drop_worktree
  local failing=()
  for x in "${all[@]}"; do
    BASE[$x]=${RES[$x]}
    [ "${RES[$x]}" != fail ] && [ "${RES[$x]}" != gone ] || failing+=("$x: ${RES[$x]}")
  done
  if [ ${#failing[@]} = 0 ]; then echo "baseline: ${#all[@]} tests, every one passes without a patch"
  else echo "baseline: ${#all[@]} tests; not passing without a patch (their entries are BROKEN): ${failing[*]} (see $BLOG)"; fi
}

# run_entry I: one entry; prints its verdict line, returns 0 only when caught.
run_entry() {
  local i=$1 n=${E_NAME[$1]} excuse=${E_SKIP[$1]} log x caught=() missed=() skipped=() broken=""
  log=$logdir/$n.log
  : > "$log"
  for x in ${E_TESTS[i]}; do
    case ${BASE[$x]:-gone} in
      fail) broken="$x fails on the baseline too, without the patch (see $BLOG)"; break ;;
      gone) broken="$x is no test, or did not run, on the baseline (see $BLOG)"; break ;;
    esac
  done
  if [ -n "$broken" ]; then printf 'BROKEN  %s: %s\n' "$n" "$broken"; return 1; fi
  echo "== $n" >> "$log"
  make_worktree "$WTDIR/mutant-$n.$$" "$log" || { printf 'BROKEN  %s: %s (see %s)\n' "$n" "$WHY" "$log"; return 1; }
  # shellcheck disable=SC2086 # (the tests, one word each)
  if ! child "$log" git -C "$WT" apply --whitespace=nowarn "$ROOT/test/mutants/$n.patch"; then
    broken="its patch no longer applies"
  elif x=$(missing_tests "$WT" "${E_TESTS[i]}"); [ -n "$x" ]; then
    broken="no such test in test/run.sh: $x"
  elif ! build "$WT" "$log" ${E_TESTS[i]}; then
    broken="the build failed"
  elif ! run_tests "$WT" "$log" ${E_TESTS[i]}; then
    broken=$WHY
  fi
  drop_worktree
  if [ -z "$broken" ]; then
    for x in ${E_TESTS[i]}; do
      case ${RES[$x]} in
        fail) caught+=("$x") ;;
        pass) missed+=("$x") ;;
        skip)
          # (a skip the entry excuses: every skip line of the test matches its fifth column, an ERE)
          if [ -n "$excuse" ] && ! grep -vqE -- "$excuse" <<<"${SKIPS[$x]}"; then skipped+=("$x (${SKIPS[$x]//$'\n'/; })")
          else missed+=("$x (it skipped: ${SKIPS[$x]//$'\n'/; })"); fi ;;
        *) if [[ $x == t_* ]]; then broken="$x did not run (the suite's rc $SUITE_RC)"; else broken="$x names no test"; fi; break ;;
      esac
    done
  fi
  if [ -n "$broken" ]; then printf 'BROKEN  %s: %s (see %s)\n' "$n" "$broken" "$log"; return 1; fi
  if [ ${#missed[@]} -gt 0 ]; then printf 'MISSED  %s: passed with the check gone: %s (see %s)\n' "$n" "${missed[*]}" "$log"; return 1; fi
  if [ ${#skipped[@]} -gt 0 ]; then printf 'SKIPPED %s: %s (see %s)\n' "$n" "${skipped[*]}" "$log"; return 1; fi
  printf 'caught  %s: %s\n' "$n" "${caught[*]}"
}

echo "mutants of ${rev_id:0:12}: ${#sel[@]} entries, worktrees in $WTDIR, logs in $logdir"
baseline || exit 1
bad=0
for i in "${sel[@]}"; do run_entry "$i" || bad=1; done
exit $bad
