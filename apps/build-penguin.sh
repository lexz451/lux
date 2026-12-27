#!/bin/sh
# Build Penguin Mail with Lux's patches into apps/build/penguin/prefix: a trial,
# not in the image and not shown to anyone yet. Fedora doesn't package it. Runs
# inside the lux-settings toolbox, which needs webkitgtk6.0-devel on top of the
# packages in settings/README.md; never installs to /usr. GPL-3.0-or-later.
# At run time it wants webkitgtk6.0 and gnome-online-accounts.
#
#   apps/build-penguin.sh            # build it, if it isn't built
#   apps/build-penguin.sh --clean    # start over
#
# It is large: about ten minutes with three jobs, 5 GB of memory and 2.5 GB of
# disk, given back at the end. penguin-skel/ holds the defaults for new users,
# which it has no system-wide file for: they go into /etc/skel.
set -eu
cd "$(dirname "$0")"

# The first commit after 1.1.4 in which deleting over list items doesn't freeze
# the app (#501). No release has it yet: move to the next one that comes out.
PENGUIN_COMMIT=52da8136188460a1a0b55616b3ac454b680a2209

if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-settings "$PWD/build-penguin.sh" "$@"
fi

build=$PWD/build/penguin
prefix=$build/prefix
# Everything again whenever the release, a patch or a default changes: nothing
# but the result is kept.
stamp=$(find build-penguin.sh patches/penguin penguin-skel -type f | LC_ALL=C sort | xargs cat | sha256sum)
if [ "${1:-}" != --clean ] && [ "$(cat "$build/stamp" 2>/dev/null)" = "$stamp" ]; then
    echo "built: $prefix/bin/penguin-mail"
    exit
fi
rm -rf "$build"
mkdir -p "$build"
# What it takes, and 2 GB left for everything else.
if [ "$(df --output=avail -k "$build" | tail -1)" -lt 4718592 ]; then
    echo "build-penguin.sh: needs 4.5 GB of free disk" >&2
    exit 1
fi
trap 'rm -rf "$build/src" "$build/target" "$build/cargo"' EXIT

git init --quiet "$build/src"
cd "$build/src"
git fetch --quiet --depth 1 https://github.com/c9dev/penguin-mail.git "$PENGUIN_COMMIT"
git -c advice.detachedHead=false checkout --quiet FETCH_HEAD
# Git allows no fuzz: a patch that only nearly fits needs a look.
git apply "$OLDPWD"/patches/penguin/*.patch
# Preferences says who brings the updates. The new words are in English everywhere.
sed -i 's/Updates come from dnf/Updates come with the system/' client/src/packaging.rs

# Crates and objects go into the build folder, to be deleted with it. --locked:
# the crate versions of the release. packaging-rpm: no updates of its own. The
# app's own crate, the last one, would need over 6 GB of memory with LTO.
export CARGO_HOME="$build/cargo" CARGO_TARGET_DIR="$build/target" CARGO_INCREMENTAL=0 \
    CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_PROFILE_RELEASE_STRIP=true
cargo rustc --release --locked --quiet -j 3 -p mailrs --bin penguin-mail \
    --features mailrs/packaging-rpm -- -C lto=off -C codegen-units=64

# Its own script lays out the files, and asks for a command line tool that the
# app doesn't need (54 MB).
: > "$build/target/release/penguin-mail-cli"
scripts/stage.sh "$prefix"
rm "$prefix/bin/penguin-mail-cli"
install -Dm644 -t "$prefix/share/licenses/penguin-mail" LICENSE docs/third-party-marks.md
install -Dm644 -t "$prefix/share/licenses/penguin-mail/icon-styles" app/data/icon-styles/licenses/*
mkdir -p "$prefix/share/penguin-mail"
cp -r "$OLDPWD/penguin-skel" "$prefix/share/penguin-mail/skel"
echo "$stamp" > "$build/stamp"
echo "built: $prefix/bin/penguin-mail"
