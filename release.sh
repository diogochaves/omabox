#!/usr/bin/env bash
# release.sh: the files a GitHub release carries (issue #52), so a package can track omabox by a
# release asset and its checksum instead of GitHub's generated archives.
#
#   ./release.sh            dist/omabox-X.Y.Z.tar.gz from the tag vX.Y.Z (X.Y.Z is VERSION),
#                           dist/omabox-X.Y.Z-1-x86_64.pkg.tar.zst, the ready package for Arch and
#                           Omarchy built from it (#605), and dist/SHA256SUMS with both
#   ./release.sh --ci [COMMIT]   only checks that CI's jobs, shellcheck and rust, passed on the push of
#                           that commit (HEAD without one): before it is tagged (#614)
#   ./release.sh --upload   the same, then attach them to that tag's GitHub release (origin's
#                           repository, wherever it is run from), once the tag is checked to be the
#                           one pushed there and CI to have passed on its commit; a release that
#                           already has another sum for one of them is refused (a package pins the
#                           tarball's)
#   ./release.sh --upload --force   replace them anyway (CI is asked all the same)
#
# The tarball is `git archive` of the tag, so it holds exactly what the tag does, minus what
# .gitattributes marks export-ignore (demo media, spike/, .github/). git gzips with
# no timestamp: the same tag gives the same bytes, and the checksum can be checked against a rebuild.
# A tarball with crates/ in it is built first as a package builds it (#324 wave 6-flip, proposal D3):
# fresh, its crates fetched (--locked) into a CARGO_HOME of its own, then built with no network
# (--frozen); one that cannot is never uploaded.
#
# The package is built by packaging/package.sh in a container (rootless podman), with the tag's recipe
# (packaging/aur/omabox) and the tag's commit time, so it can be built again to the same sum too.
set -euo pipefail

ROOT=$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)
die() { echo "release.sh: $*" >&2; exit 1; }

upload=0 force=0 ci=0
case "${1:-} ${2:-}" in
  "--ci "*) ci=1 ;;
  "--upload ") upload=1 ;; "--upload --force") upload=1 force=1 ;; " ") ;;
  *) die "usage: ./release.sh [--upload [--force] | --ci [COMMIT]]" ;;
esac

# gh_repo URL: OWNER/NAME of a GitHub remote's URL (ssh, scp-like or https), for gh -R: gh run from
# the caller's directory would ask another repository, or none (#527). The URL as configured, not as
# insteadOf rewrites it.
gh_repo() {
  local r=$1
  r=${r%/}; r=${r%.git}
  case $r in
    git@github.com:*) r=${r#git@github.com:} ;;
    ssh://git@github.com/*) r=${r#ssh://git@github.com/} ;;
    https://github.com/*) r=${r#https://github.com/} ;;
    *) return 1 ;;
  esac
  [[ $r =~ ^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$ ]] || return 1
  echo "$r"
}
# origin_repo: `url` and `repo`, origin's URL and its OWNER/NAME.
origin_repo() {
  url=$(git -C "$ROOT" config --get remote.origin.url) || die "no remote origin to release to"
  repo=$(gh_repo "$url") || die "origin is not a GitHub repository: $url"
}

# ci_green SHA: CI passed on that very commit (#614), or die saying which job did not. The push's run of
# ci.yml only (a pull request's tests a merge with main, not the commit), its newest, each job as its
# last attempt left it. Anything that cannot be read is a refusal, and no option skips this.
ci_green() {
  local sha=$1 run jobs j st why=""
  run=$(gh api "repos/$repo/actions/workflows/ci.yml/runs?event=push&head_sha=$sha" \
    --jq "[.workflow_runs[] | select(.head_sha == \"$sha\" and .event == \"push\")][0].id // empty") ||
    die "cannot read CI's runs in $repo: not released"
  [[ $run =~ ^[0-9]+$ ]] || die "CI has no run for the push of ${sha:0:12} in $repo: push the commit to main and wait for CI"
  jobs=$(gh api "repos/$repo/actions/runs/$run/jobs?per_page=100" --jq '.jobs[] | "\(.name) \(.status) \(.conclusion)"') ||
    die "cannot read the jobs of CI's run $run in $repo: not released"
  for j in shellcheck rust; do
    st=$(awk -v j="$j" '$1 == j { print $2, $3 }' <<<"$jobs")
    case $st in
      "completed success") ;;
      "") why+="; $j is missing" ;;
      completed\ *) why+="; $j did not pass (${st#completed })" ;;
      *) why+="; $j is still running (${st% *})" ;;
    esac
  done
  [ -z "$why" ] || die "CI is not green for ${sha:0:12}: ${why#; } (gh run watch $run -R $repo)"
  echo "CI is green for ${sha:0:12} (shellcheck, rust)"
}

if [ $ci = 1 ]; then
  sha=$(git -C "$ROOT" rev-parse --verify -q "${2:-HEAD}^{commit}") || die "no commit ${2:-HEAD}"
  origin_repo
  ci_green "$sha"
  exit 0
fi

v=$(cat "$ROOT/VERSION")
[[ $v =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "VERSION is not X.Y.Z: $v"
tag=v$v
# An annotated tag, as every release has: a lightweight one is a local mistake more often than not.
[ "$(git -C "$ROOT" cat-file -t "$tag" 2>/dev/null)" = tag ] || die "no annotated tag $tag (git tag -a $tag -m 'omabox $v')"

command -v podman >/dev/null || die "podman is needed: the package is built in a container"

if [ $upload = 1 ]; then
  origin_repo
  # The tag released is the one GitHub has: a tag made again here and not pushed (or pushed and
  # made again) would attach a tarball of another tree than the tag GitHub shows (#527).
  ls=$(git -C "$ROOT" ls-remote origin "refs/tags/$tag") || die "cannot read origin's tags ($url)"
  pushed=$(awk -v r="refs/tags/$tag" '$2 == r { print $1 }' <<<"$ls")
  [ -n "$pushed" ] || die "$tag is not pushed to origin (git push origin $tag)"
  [ "$pushed" = "$(git -C "$ROOT" rev-parse "$tag")" ] ||
    die "$tag here ($(git -C "$ROOT" rev-parse --short "$tag")) is not the one on origin (${pushed:0:7}): fetch it, or push the one meant"
  ci_green "$(git -C "$ROOT" rev-parse "$tag^{commit}")"
fi

name=omabox-$v.tar.gz
out=$ROOT/dist
mkdir -p "$out"
git -C "$ROOT" archive --format=tar.gz --prefix="omabox-$v/" -o "$out/$name" "$tag"

# offline_build TARBALL: the package's sequence on a fresh extract; its binary answers --version.
offline_build() {
  local t rc=0
  t=$(mktemp -d) || return 1
  # (each step checked: set -e does nothing in a subshell whose status `||` reads)
  (
    tar -xzf "$1" -C "$t" || exit 1
    src=$t/omabox-$v
    [ -f "$src/Cargo.toml" ] || exit 0
    export CARGO_HOME=$t/cargo-home CARGO_TARGET_DIR=$t/target
    cargo fetch --locked --manifest-path "$src/Cargo.toml" || exit 1
    unshare -rn cargo build --frozen --release -q --manifest-path "$src/Cargo.toml" || exit 1
    [ "$("$t/target/release/omabox" --version 2>/dev/null | head -n 1)" = "omabox $v" ] ||
      { echo "release.sh: the binary built from the tarball does not say omabox $v" >&2; exit 1; }
    echo "built offline from the tarball: omabox $v"
  ) || rc=$?
  rm -rf "$t"
  return $rc
}
offline_build "$out/$name" || { rm -f "$out/$name"; die "the tarball does not build offline (as a package builds it): not released"; }
pkg=omabox-$v-1-x86_64.pkg.tar.zst
recipe=$(mktemp -d)
trap 'rm -rf "$recipe"' EXIT
# (git show, not git archive: .gitattributes leaves packaging/ out of archives)
for f in PKGBUILD omabox.install; do
  git -C "$ROOT" show "$tag:packaging/aur/omabox/$f" > "$recipe/$f" || die "$tag has no packaging/aur/omabox/$f"
done
at=$(git -C "$ROOT" log -1 --format=%ct "$tag")
rm -f "$out/$pkg"
SOURCE_DATE_EPOCH=$at "$ROOT/packaging/package.sh" "$out/$name" "$recipe" "$out" || die "no package: not released"
(cd "$out" && sha256sum "$name" "$pkg" > SHA256SUMS)
echo "$out/$name ($(du -h "$out/$name" | cut -f1)), $pkg ($(du -h "$out/$pkg" | cut -f1))"
cat "$out/SHA256SUMS"

[ $upload = 1 ] || exit 0
gh release view "$tag" -R "$repo" >/dev/null 2>&1 || die "no GitHub release $tag in $repo yet (gh release create $tag -R $repo ...)"
# What the release has already: a package pins the tarball's sum, so other bytes under the same name
# (another git's gzip, another tree) would break every build of it (#527), and someone may have
# checked the ready package's. The same sums: nothing to do.
assets=$(gh release view "$tag" -R "$repo" --json assets --jq '.assets[].name') || die "cannot list the assets of release $tag in $repo"
old=
if grep -qxF SHA256SUMS <<<"$assets"; then
  old=$(gh release download "$tag" -R "$repo" -p SHA256SUMS -O -) || die "cannot read the SHA256SUMS of release $tag in $repo"
fi
same=1
for f in "$name" "$pkg"; do
  sum=$(awk -v n="$f" '$2 == n { print $1 }' "$out/SHA256SUMS")
  had=$(awk -v n="$f" '$2 == n || $2 == "*" n { print $1 }' <<<"$old")
  there=0; ! grep -qxF "$f" <<<"$assets" || there=1
  if [ "$had" = "$sum" ] && [ $there = 1 ]; then continue; fi
  same=0
  [ $force = 0 ] || continue
  [ -z "$had" ] || [ "$had" = "$sum" ] ||
    die "release $tag already has $f with another sum ($had, this one $sum): a package may pin it; --force to replace it"
  [ -n "$had" ] || [ $there = 0 ] ||
    die "release $tag already has $f and no sum of it in SHA256SUMS to compare it with; --force to replace it"
done
if [ $same = 1 ]; then
  echo "release $tag already has $name and $pkg with these sums: nothing to upload"; exit 0
fi
gh release upload "$tag" -R "$repo" "$out/$name" "$out/$pkg" "$out/SHA256SUMS" --clobber
echo "attached to release $tag ($repo)"
