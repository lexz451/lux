#!/bin/sh
# Build Wayfire (pinned release below) and Lux's compositor plugins into
# compositor/build/prefix. Runs inside the lux-dev toolbox; never installs to
# /usr. Fedora packages wlroots but not this Wayfire release, so Wayfire and
# its small helper libraries (wf-config, wf-utils, wf-touch, wf-json) are
# built from source against Fedora's wlroots, with the fixes in patches/ that
# Wayfire has merged since that release.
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

# A fresh build whenever this script or a patch changes.
stamp=$(cat build.sh patches/*.patch | sha256sum)
if [ "${1:-}" = --clean ] || [ "$(cat build/stamp 2>/dev/null)" != "$stamp" ]; then
    rm -rf build
fi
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
    for patch in patches/*.patch; do
        # It never applies one that only nearly fits.
        git -C "$src" apply "$PWD/$patch" ||
            { echo "build.sh: $patch doesn't fit: is it in $WAYFIRE_VERSION already?" >&2; exit 1; }
    done
    echo "$stamp" > build/stamp
fi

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
