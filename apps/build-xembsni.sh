#!/bin/sh
# Build xembsni into apps/build/prefix: it hands the tray icons of Windows programs (Wine) and
# old X11 programs to the panel. Fedora doesn't package it. Runs inside the lux-dev toolbox;
# never installs to /usr. It's a program of its own (MIT or Apache-2.0), run by
# session/systemd/lux-x11-tray.service. Don't start it on the host: it would take the icons there.
#
#   apps/build-xembsni.sh            # build it, if it isn't built
#   apps/build-xembsni.sh --clean    # start over
set -eu
cd "$(dirname "$0")"

# It has no releases yet.
XEMBSNI_COMMIT=1501eb54a145ba36abd8c35eadc90370e69e4de4

if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-dev "$PWD/build-xembsni.sh" "$@"
fi
# Fedora's Rust, also where the user has rustup.
PATH=/usr/bin:$PATH

prefix=$PWD/build/prefix
src=build/src/xembsni
# A fresh source whenever the commit or a patch changes.
stamp=$(cat build-xembsni.sh patches/xembsni/*.patch | sha256sum)
if [ "${1:-}" = --clean ] || [ "$(cat "$src/.lux-stamp" 2>/dev/null)" != "$stamp" ]; then
    rm -rf "$src"
    git init --quiet "$src"
    git -C "$src" fetch --quiet --depth 1 https://github.com/jmylchreest/xembsni.git "$XEMBSNI_COMMIT"
    git -C "$src" checkout --quiet FETCH_HEAD
    # Git allows no fuzz: a patch that only nearly fits needs a look.
    git -C "$src" apply "$PWD"/patches/xembsni/*.patch
    echo "$stamp" > "$src/.lux-stamp"
fi

# --locked: the crate versions upstream tests with.
(cd "$src" && cargo build --release --locked --quiet -p xembsni)
install -Dm755 "$src/target/release/xembsni" "$prefix/bin/xembsni"
# It has no license file yet; its README names the license.
install -Dm644 "$src/README.md" "$prefix/share/licenses/xembsni/README.md"
echo "built: $prefix/bin/xembsni"
