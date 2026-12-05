#!/usr/bin/env bash
# release.sh: the files a GitHub release carries (issue #52), so a package can track omabox by a
# release asset and its checksum instead of GitHub's generated archives.
#
#   ./release.sh            dist/omabox-X.Y.Z.tar.gz from the tag vX.Y.Z (X.Y.Z is VERSION) and
#                           dist/SHA256SUMS
#   ./release.sh --upload   the same, then attach both to that tag's GitHub release (origin's
#                           repository, wherever it is run from), once the tag is checked to be the
#                           one pushed there; a release that already has another sum for the tarball
#                           is refused (a package pins it)
#   ./release.sh --upload --force   replace them anyway
#
# The tarball is `git archive` of the tag, so it holds exactly what the tag does, minus what
# .gitattributes marks export-ignore (demo media, spike/, .github/). git gzips with
# no timestamp: the same tag gives the same bytes, and the checksum can be checked against a rebuild.
# A tarball with crates/ in it is built first as a package builds it (#324 wave 6-flip, proposal D3):
# fresh, its crates fetched (--locked) into a CARGO_HOME of its own, then built with no network
# (--frozen); one that cannot is never uploaded.
set -euo pipefail

ROOT=$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)
die() { echo "release.sh: $*" >&2; exit 1; }

upload=0 force=0
case "${1:-} ${2:-}" in
  "--upload ") upload=1 ;; "--upload --force") upload=1 force=1 ;; " ") ;;
  *) die "usage: ./release.sh [--upload [--force]]" ;;
esac

v=$(cat "$ROOT/VERSION")
[[ $v =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "VERSION is not X.Y.Z: $v"
tag=v$v
# An annotated tag, as every release has: a lightweight one is a local mistake more often than not.
[ "$(git -C "$ROOT" cat-file -t "$tag" 2>/dev/null)" = tag ] || die "no annotated tag $tag (git tag -a $tag -m 'omabox $v')"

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
if [ $upload = 1 ]; then
  url=$(git -C "$ROOT" config --get remote.origin.url) || die "no remote origin to release to"
  repo=$(gh_repo "$url") || die "origin is not a GitHub repository: $url"
  # The tag released is the one GitHub has: a tag made again here and not pushed (or pushed and
  # made again) would attach a tarball of another tree than the tag GitHub shows (#527).
  ls=$(git -C "$ROOT" ls-remote origin "refs/tags/$tag") || die "cannot read origin's tags ($url)"
  pushed=$(awk -v r="refs/tags/$tag" '$2 == r { print $1 }' <<<"$ls")
  [ -n "$pushed" ] || die "$tag is not pushed to origin (git push origin $tag)"
  [ "$pushed" = "$(git -C "$ROOT" rev-parse "$tag")" ] ||
    die "$tag here ($(git -C "$ROOT" rev-parse --short "$tag")) is not the one on origin (${pushed:0:7}): fetch it, or push the one meant"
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
(cd "$out" && sha256sum "$name" > SHA256SUMS)
echo "$out/$name ($(du -h "$out/$name" | cut -f1))"
cat "$out/SHA256SUMS"

[ $upload = 1 ] || exit 0
gh release view "$tag" -R "$repo" >/dev/null 2>&1 || die "no GitHub release $tag in $repo yet (gh release create $tag -R $repo ...)"
# What the release has already: a package pins the tarball's sum, so other bytes under the same name
# (another git's gzip, another tree) would break every build of it (#527). The same sum: nothing to do.
sum=$(cut -d' ' -f1 "$out/SHA256SUMS")
assets=$(gh release view "$tag" -R "$repo" --json assets --jq '.assets[].name') || die "cannot list the assets of release $tag in $repo"
if grep -qxF SHA256SUMS <<<"$assets"; then
  old=$(gh release download "$tag" -R "$repo" -p SHA256SUMS -O -) || die "cannot read the SHA256SUMS of release $tag in $repo"
  had=$(awk -v n="$name" '$2 == n || $2 == "*" n { print $1 }' <<<"$old")
  if [ "$had" = "$sum" ] && grep -qxF "$name" <<<"$assets"; then
    echo "release $tag already has $name with this sum: nothing to upload"; exit 0
  fi
  [ -z "$had" ] || [ $force = 1 ] ||
    die "release $tag already has $name with another sum ($had, this one $sum): a package pins it; --force to replace it"
elif grep -qxF "$name" <<<"$assets"; then
  [ $force = 1 ] || die "release $tag already has $name and no SHA256SUMS to compare it with; --force to replace it"
fi
gh release upload "$tag" -R "$repo" "$out/$name" "$out/SHA256SUMS" --clobber
echo "attached to release $tag ($repo)"
