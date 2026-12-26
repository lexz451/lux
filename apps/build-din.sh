#!/bin/sh
# Build Din, a calendar, into apps/build/din: a trial, not in the image and not
# shown to anyone yet. Fedora doesn't package it. Runs inside the lux-settings
# toolbox, which has all it needs (settings/README.md); never installs to /usr.
# GPL-3.0-or-later, with the patches in patches/din. To run, it needs Fedora's
# evolution-data-server, python3-gobject, python3-lxml and python3-pyyaml.
#
#   apps/build-din.sh            # into apps/build/din/prefix
#   apps/build-din.sh --usr      # for /usr on the image, into apps/build/din/usr
#   apps/build-din.sh --clean    # start over
set -eu
cd "$(dirname "$0")"

DIN_VERSION=v2.0.1
# What the tag pointed to when it was picked: a moved tag stops the build. It
# also pins the Python packages, by version and SHA-256, in Din's own list.
DIN_COMMIT=8aaa39bfcfb58b53a35bbfe7fd386eb62301bb58

if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-settings "$PWD/build-din.sh" "$@"
fi

src=build/din/src
# A fresh start whenever the release or a patch changes.
stamp=$(cat build-din.sh patches/din/*.patch | sha256sum)
if [ "${1:-}" = --clean ] || [ "$(cat build/din/stamp 2>/dev/null)" != "$stamp" ]; then
    rm -rf build/din
    git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$DIN_VERSION" \
        https://github.com/taara-apps/din.git "$src"
    [ "$(git -C "$src" rev-parse HEAD)" = "$DIN_COMMIT" ] ||
        { echo "build-din.sh: $DIN_VERSION isn't the commit it was" >&2; exit 1; }
    for patch in patches/din/*.patch; do
        # No fuzz: a patch that only nearly fits needs a look.
        patch -d "$src" -p1 --quiet --fuzz=0 < "$patch"
    done
    # The packages Din needs and Fedora lacks or has too old, for a folder of
    # its own. This downloads them, and stops at a wrong checksum.
    python3 "$src/build-aux/packages/vendor.py" \
        "$src/build-aux/flatpak/io.github.taara_apps.Din.json" build/din/packages > /dev/null
    echo "$stamp" > build/din/stamp
fi

# The prefix is written into the program, so the image's is a build of its own.
if [ "${1:-}" = --usr ]; then
    prefix=/usr out=$PWD/build/din/usr
    export DESTDIR="$out"
else
    prefix=$PWD/build/din/prefix out=
fi
dest=$out$prefix
rm -rf build/din/meson "$dest"
# Fedora's python3, by the path its package gives it.
export PATH="/usr/bin:$PATH"
log=build/din/meson.log
meson setup build/din/meson "$src" --prefix="$prefix" -Dvendordir="$prefix/lib/din" > "$log" ||
    { cat "$log" >&2; exit 1; } # its errors go to standard output
meson install -C build/din/meson --quiet
mkdir -p "$dest/lib"
cp -r build/din/packages "$dest/lib/din"
install -Dm644 "$src/LICENSE" "$dest/share/licenses/din/LICENSE"
echo "built: $dest/bin/din"
