#!/bin/sh
# Build gtklock, the lock screen's program, into apps/build/prefix, as
# lux-gtklock: Fedora has an older release, whose package stays beside it. That
# one brings the PAM file both use and takes over when this one doesn't start
# (session/lux-lock). Runs inside the lux-dev toolbox; never installs to /usr.
# It's a program of its own (GPL-3.0), at the commit below: 5.0.1 let a wrong password in
# when two attempts overlapped. patches/gtklock/ has what upstream hasn't merged: without
# it, a password check that crashes or hangs locks the user out for good.
#
#   apps/build-gtklock.sh            # build it, if it isn't built
#   apps/build-gtklock.sh --clean    # start over (after changing the version)
set -eu
cd "$(dirname "$0")"

GTKLOCK_COMMIT=ab4be7a603e2737a122c9b0d3f8695b58f1b4453

if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-dev "$PWD/build-gtklock.sh" "$@"
fi

prefix=$PWD/build/prefix
src=build/src/gtklock
[ "${1:-}" = --clean ] && rm -rf "$src"
# A fresh source whenever the commit or a patch changes.
stamp=$(cat build-gtklock.sh patches/gtklock/*.patch | sha256sum)
if [ "$(cat "$src/.lux-stamp" 2>/dev/null)" != "$stamp" ]; then
    rm -rf "$src"
    git -c init.defaultBranch=main init --quiet "$src"
    git -C "$src" fetch --quiet --depth 1 https://github.com/jovanlanik/gtklock.git "$GTKLOCK_COMMIT"
    git -C "$src" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
    # Git allows no fuzz: a patch that only nearly fits needs a look.
    git -C "$src" apply "$PWD"/patches/gtklock/*.patch
    echo "$stamp" > "$src/.lux-stamp"
fi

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
