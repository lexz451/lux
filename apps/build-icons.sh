#!/bin/sh
# Fetch MoreWaita, the icons for apps, files and folders that Adwaita has none for, into
# apps/build/prefix. lux-tiles puts them on tiles, and all others are taken as they are
# ([icons] in theme/palette.toml). Fedora doesn't package it. GPL-3.0, used as released.
# Only pictures are copied: nothing of it is ever run.
#
#   apps/build-icons.sh            # get it, if it isn't there
#   apps/build-icons.sh --clean    # start over (after changing the version)
set -eu
cd "$(dirname "$0")"

MOREWAITA_VERSION=v50.1
# What the tag pointed to when it was picked, which is a checksum of all files too: a moved
# tag stops the build.
MOREWAITA_COMMIT=1934092ebc94977f03e49a49f5543297479ac0e4

if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-dev "$PWD/build-icons.sh" "$@"
fi

prefix=$PWD/build/prefix
src=build/src/morewaita
theme=$prefix/share/icons/MoreWaita
[ "${1:-}" = --clean ] && rm -rf "$src" "$theme"
if [ ! -d "$src" ]; then
    git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$MOREWAITA_VERSION" \
        https://github.com/somepaulo/MoreWaita.git "$src"
fi
[ "$(git -C "$src" rev-parse HEAD)" = "$MOREWAITA_COMMIT" ] ||
    { echo "build-icons.sh: $src isn't $MOREWAITA_VERSION; run with --clean" >&2; exit 1; }

rm -rf "$theme"
mkdir -p "$theme"
# As it was committed, whatever happened to the folder since.
git -C "$src" archive HEAD index.theme scalable symbolic 16x16 | tar -x -C "$theme"
find "$theme" -name meson.build -delete
# Pictures and links between them, and nothing else.
odd=$(cd "$theme" && {
    find . -type f ! -name '*.svg' ! -name '*.png' ! -path ./index.theme
    find . ! -type f ! -type d ! -type l
    find . -type l -exec sh -c 'case $(realpath -m "$1") in "$PWD"/*) ;; *) echo "$1" ;; esac' sh {} \;
})
[ -z "$odd" ] || { echo "build-icons.sh: not a picture: $odd" >&2; exit 1; }
# For session/install-dev.sh: this one is ours to replace.
touch "$theme/.lux"
install -Dm644 "$src/LICENSE" "$prefix/share/licenses/MoreWaita/LICENSE"
echo "built: $theme"
