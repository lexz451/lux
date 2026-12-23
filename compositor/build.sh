#!/bin/sh
# Build Wayfire (pinned release below) and Lux's compositor plugins into
# compositor/build/prefix. Runs inside the lux-dev toolbox; never installs to
# /usr. Fedora packages wlroots but not this Wayfire release, so Wayfire and
# its small helper libraries (wf-config, wf-utils, wf-touch, wf-json) are
# built from source against Fedora's wlroots.
#
#   compositor/build.sh            # build what changed
#   compositor/build.sh --clean    # start over
set -eu
cd "$(dirname "$0")"

WAYFIRE_VERSION=v0.11.0

# CI runs it in a Fedora container instead.
if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-dev "$PWD/build.sh" "$@"
fi

[ "${1:-}" = --clean ] && rm -rf build
mkdir -p build
# The image (image/Containerfile) builds for /usr/lib/lux-compositor.
prefix=${LUX_COMPOSITOR_PREFIX:-$PWD/build/prefix}

src=build/src/wayfire
if [ ! -d "$src" ]; then
    git clone --quiet --depth 1 --branch "$WAYFIRE_VERSION" \
        https://github.com/WayfireWM/wayfire.git "$src"
    # The helper libraries come as submodules; wlroots comes from Fedora.
    git -C "$src" submodule --quiet update --init --depth 1 \
        subprojects/wf-config subprojects/wf-utils \
        subprojects/wf-touch subprojects/wf-json
fi
[ "$(git -C "$src" describe --tags)" = "$WAYFIRE_VERSION" ] ||
    { echo "build.sh: $src isn't $WAYFIRE_VERSION; run with --clean" >&2; exit 1; }

# Find the helper libraries next to the binaries ($ORIGIN), so the prefix can
# be copied anywhere (session/install-dev.sh puts it in luxdev's home).
# shellcheck disable=SC2016
export LDFLAGS='-Wl,-rpath,$ORIGIN/../lib64:$ORIGIN/..'

if [ ! -d build/wayfire ]; then
    meson setup build/wayfire "$src" --prefix="$prefix" --buildtype=release \
        -Duse_system_wlroots=enabled -Duse_system_wfconfig=disabled \
        -Dtests=disabled -Dbuild_locales=disabled
fi
meson install -C build/wayfire --quiet

if [ ! -d build/plugins ]; then
    PKG_CONFIG_PATH=$prefix/lib64/pkgconfig meson setup build/plugins plugins \
        --prefix="$prefix" --buildtype=release
fi
meson install -C build/plugins --quiet
echo "built: $prefix/bin/wayfire"
