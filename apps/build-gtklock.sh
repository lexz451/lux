#!/bin/sh
# Build gtklock, the lock screen's program, into apps/build/prefix, as
# lux-gtklock: Fedora has an older release, whose package stays beside it. That
# one brings the PAM file both use and takes over when this one doesn't start
# (session/lux-lock). Runs inside the lux-dev toolbox; never installs to /usr.
# It's a program of its own (GPL-3.0), used as released, without patches.
#
#   apps/build-gtklock.sh            # build it, if it isn't built
#   apps/build-gtklock.sh --clean    # start over (after changing the version)
set -eu
cd "$(dirname "$0")"

GTKLOCK_VERSION=v5.0.1
# What the tag pointed to when it was picked: a moved tag stops the build.
GTKLOCK_COMMIT=4f7520abdf7f2fe04adba2d80c4ab228b009adfa

if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-dev "$PWD/build-gtklock.sh" "$@"
fi

prefix=$PWD/build/prefix
src=build/src/gtklock
[ "${1:-}" = --clean ] && rm -rf "$src"
if [ ! -d "$src" ]; then
    git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$GTKLOCK_VERSION" \
        https://github.com/jovanlanik/gtklock.git "$src"
fi
[ "$(git -C "$src" rev-parse HEAD)" = "$GTKLOCK_COMMIT" ] ||
    { echo "build-gtklock.sh: $src isn't $GTKLOCK_VERSION; run with --clean" >&2; exit 1; }

# --prefix=/usr is only where it looks for translations: the package's. Hardened as
# Fedora's packages are, since it handles the password.
[ -e "$src/build/build.ninja" ] ||
    meson setup "$src/build" "$src" --prefix=/usr --buildtype=release -Dman-pages=disabled \
        -Db_pie=true -Dc_args="-fstack-protector-strong -D_FORTIFY_SOURCE=3" \
        -Dc_link_args="-Wl,-z,relro,-z,now" >/dev/null
meson compile -C "$src/build" >/dev/null
install -Dm755 "$src/build/gtklock" "$prefix/bin/lux-gtklock"
install -Dm644 "$src/LICENSE" "$prefix/share/licenses/lux-gtklock/LICENSE"
echo "built: $prefix/bin/lux-gtklock"
