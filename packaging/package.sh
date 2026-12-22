#!/usr/bin/env bash
# packaging/package.sh TARBALL RECIPE OUT: a release's ready package for Arch and Omarchy (#605),
# OUT/omabox-X.Y.Z-1-x86_64.pkg.tar.zst, built from the release tarball TARBALL (omabox-X.Y.Z.tar.gz)
# with the AUR recipe in the folder RECIPE (packaging/aur/omabox), its version and checksum set to the
# tarball's. release.sh runs it; by hand it needs only rootless podman and a network.
#
# It builds in a throwaway container: the image below by its digest, its packages from Arch's archive
# of SNAPSHOT, so the same tarball and SOURCE_DATE_EPOCH give the same package on any machine.
#
# SNAPSHOT is what the package can run on: a program built against a library runs with that version
# or a later one, not an earlier one. Omarchy's stable channel trails Arch by weeks, so this day is
# never later than the newest package on https://stable-mirror.omarchy.org (NOTES finding 940). Move
# both lines together, and only when a build needs it: an old snapshot costs nothing until a library
# changes its soname.
set -euo pipefail

SNAPSHOT=2026/11/30
IMAGE=docker.io/library/archlinux@sha256:25f10772416c8021a1a6bbdc2598c76b71645cc405335b52c02d13bdf37059a3   # base-devel-20261129.0.632636

die() { echo "package.sh: $*" >&2; exit 1; }
[ $# = 3 ] || die "usage: packaging/package.sh TARBALL RECIPE OUT"
tarball=$(readlink -e "$1") || die "no tarball $1"
recipe=$(readlink -e "$2") || die "no recipe folder $2"
[ -f "$recipe/PKGBUILD" ] || die "no PKGBUILD in $recipe"
mkdir -p "$3"
out=$(readlink -e "$3")
v=${tarball##*/omabox-} v=${v%.tar.gz}
[[ $v =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "not a release tarball's name (omabox-X.Y.Z.tar.gz): $tarball"
command -v podman >/dev/null || die "podman is needed: the package is built in a container"
name=omabox-$v-1-x86_64.pkg.tar.zst

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/in" "$work/out"
cp "$tarball" "$work/in/omabox-$v.tar.gz"
cp "$recipe"/* "$work/in/"
sum=$(sha256sum "$tarball" | cut -d' ' -f1)
sed -i -e "s/^pkgver=.*/pkgver=$v/" -e 's/^pkgrel=.*/pkgrel=1/' -e "s/^sha256sums=.*/sha256sums=('$sum')/" "$work/in/PKGBUILD"

# As the container's root: the snapshot's packages, the recipe's dependencies, then makepkg as a user
# (the tarball lies beside the PKGBUILD, so nothing of omabox's is downloaded; cargo fetches the
# crates Cargo.lock names, five tries each). The archive stalls at times, and pacman then gives up at once:
# each set of packages is downloaded first (-w), three tries of 15 minutes at most, a try keeping what the
# one before it got, and installed from that. The package is then installed there and must say its version.
# shellcheck disable=SC2016 # expanded in the container
inner='
set -euo pipefail
again() {
  local n
  for n in 1 2 3; do
    "$@" && return 0
    echo "package.sh: try $n of 3 failed: $*" >&2
    [ "$n" = 3 ] || sleep $((n * 10))
  done
  return 1
}
fetch() {
  rm -f /var/lib/pacman/db.lck
  timeout -s INT -k 10 900 pacman "$@" -w --noconfirm --noprogressbar
}
echo "Server = https://archive.archlinux.org/repos/$SNAPSHOT/\$repo/os/\$arch" > /etc/pacman.d/mirrorlist
again fetch -Syyuu
pacman -Suu --noconfirm --noprogressbar
useradd -m build
cp -r /in /home/build/omabox && chown -R build:build /home/build/omabox
cat >> /etc/makepkg.conf <<CONF
PACKAGER="omabox release <https://github.com/diogochaves/omabox>"
OPTIONS+=(!debug)
COMPRESSZST=(zstd -c -T0 --ultra -20 -)
CONF
as_build() { runuser -u build -- env -C /home/build/omabox HOME=/home/build CARGO_NET_RETRY=5 SOURCE_DATE_EPOCH="$SOURCE_DATE_EPOCH" "$@"; }
mapfile -t deps < <(as_build makepkg --printsrcinfo | sed -nE "s/^\s*(make|check)?depends = //p")
again fetch -S --needed "${deps[@]}"
pacman -S --needed --noconfirm --noprogressbar "${deps[@]}"
as_build makepkg --noconfirm
pacman -U --noconfirm --noprogressbar "/home/build/omabox/$NAME"
said=$(as_build env XDG_RUNTIME_DIR=/home/build omabox --version | sed -n 1p)
[ "$said" = "omabox $V" ] || { echo "the installed package says: $said" >&2; exit 1; }
cp "/home/build/omabox/$NAME" /out/
'
podman run --rm -i --init --security-opt label=disable -v "$work/in:/in:ro" -v "$work/out:/out" \
  -e SNAPSHOT="$SNAPSHOT" -e V="$v" -e NAME="$name" -e SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-0}" \
  "$IMAGE" bash -c "$inner" >&2 || die "the package did not build (above)"
[ -s "$work/out/$name" ] || die "the container left no $name"
mv -f "$work/out/$name" "$out/$name"
echo "$out/$name"
