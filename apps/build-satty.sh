#!/bin/sh
# Build Satty, the editor lux-capture opens a screenshot in, into
# apps/build/prefix. Fedora doesn't package it. Runs inside the lux-dev
# toolbox; never installs to /usr. It's a program of its own (MPL-2.0), used
# as released, without patches.
#
#   apps/build-satty.sh            # build it, if it isn't built
#   apps/build-satty.sh --clean    # start over (after changing the version)
set -eu
cd "$(dirname "$0")"

SATTY_VERSION=v0.23.1
# What the tag pointed to when it was picked: a moved tag stops the build.
SATTY_COMMIT=a10ea53b2e9504da8f616852553eabc8dc0142de

if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-dev "$PWD/build-satty.sh" "$@"
fi

prefix=$PWD/build/prefix
src=build/src/satty
[ "${1:-}" = --clean ] && rm -rf "$src"
if [ ! -d "$src" ]; then
    git clone --quiet --depth 1 --branch "$SATTY_VERSION" \
        https://github.com/gabm/Satty.git "$src"
fi
[ "$(git -C "$src" rev-parse HEAD)" = "$SATTY_COMMIT" ] ||
    { echo "build-satty.sh: $src isn't $SATTY_VERSION; run with --clean" >&2; exit 1; }

# --locked: the crate versions of the release.
(cd "$src" && cargo build --release --locked --quiet)
install -Dm755 "$src/target/release/satty" "$prefix/bin/satty"
# Its name and icon in the dock.
install -Dm644 "$src/satty.desktop" "$prefix/share/applications/satty.desktop"
install -Dm644 "$src/assets/satty.svg" "$prefix/share/icons/hicolor/scalable/apps/satty.svg"
install -Dm644 "$src/LICENSE" "$prefix/share/licenses/satty/LICENSE"
echo "built: $prefix/bin/satty"
