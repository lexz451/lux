#!/bin/sh
# Build Vicinae, the launcher, with Lux's patch: its symbols are pastel, without a
# tile behind them. Runs inside the lux-dev toolbox; never installs to /usr. GPL-3.0.
#
# Only the program and its server, which end up in apps/build/prefix/lib/lux-vicinae.
# The rest comes from the package, which stays installed: its helpers
# (/usr/libexec/vicinae, one of which has a right only root can give it), its themes,
# and the packaged Vicinae itself, for when this one is missing or doesn't start. All
# of one version: session/lux-vicinae uses this build only beside a package that has
# the same. So move both together.
#
#   apps/build-vicinae.sh            # build it, if it isn't built
#   apps/build-vicinae.sh --luxdev   # for the luxdev user, into build/prefix-luxdev
#   apps/build-vicinae.sh --clean    # start over
#
# LUX_JOBS: how many files to compile at once. Each takes up to 2 GB of memory.
set -eu
cd "$(dirname "$0")"

# The newest release, and the one the COPR has.
VICINAE_VERSION=v0.31.2
# What the tag pointed to when it was picked: a moved tag stops the build.
VICINAE_COMMIT=ed0e22a9e3466d5fb8020d53b408cbe2ec183184

# It only runs with the Qt it was built with. For luxdev that is the host's, and
# lux-settings has the host's Fedora; lux-dev, where the nested session runs, may not.
toolbox=lux-dev variant=
[ "${1:-}" != --luxdev ] || { toolbox=lux-settings; variant=-luxdev; }
if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c "$toolbox" env LUX_JOBS="${LUX_JOBS:-}" "$PWD/build-vicinae.sh" "$@"
fi

build=build/vicinae$variant
src=$build/src
out=$build/out
prefix=$PWD/build/prefix$variant
# A fresh source whenever the release or a patch changes.
stamp=$(cat build-vicinae.sh patches/vicinae/*.patch | sha256sum)
if [ "${1:-}" = --clean ] || [ "$(cat "$build/stamp" 2>/dev/null)" != "$stamp" ]; then
    rm -rf "$src" "$out" "$build/stamp"
    git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$VICINAE_VERSION" \
        https://github.com/vicinaehq/vicinae.git "$src"
    [ "$(git -C "$src" rev-parse HEAD)" = "$VICINAE_COMMIT" ] ||
        { echo "build-vicinae.sh: $VICINAE_VERSION isn't the commit it was" >&2; exit 1; }
    # Git allows no fuzz: a patch that only nearly fits needs a look.
    git -C "$src" apply "$PWD"/patches/vicinae/*.patch
    echo "$stamp" > "$build/stamp"
fi

# By memory as much as by processors.
jobs=${LUX_JOBS:-$(awk '/^MemAvailable/ { n = int($2 / 2097152); print n < 1 ? 1 : n }' /proc/meminfo)}
[ "$jobs" -le "$(nproc)" ] || jobs=$(nproc)

# As the COPR's package is built, which is where the helpers come from.
# --prefix=/usr is only where it looks for them.
[ -e "$out/build.ninja" ] ||
    cmake -S "$src" -B "$out" -G Ninja -Wno-dev --log-level=WARNING \
        -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr -DCMAKE_INSTALL_LIBEXECDIR=libexec \
        -DVICINAE_PROVENANCE=Lux -DVICINAE_GIT_TAG="$VICINAE_VERSION" \
        -DVICINAE_GIT_COMMIT_HASH="$(echo "$VICINAE_COMMIT" | cut -c1-9)" \
        -DBUILD_SHARED_LIBS=OFF -DUSE_SYSTEM_CMARK_GFM=OFF -DUSE_SYSTEM_GLAZE=ON \
        -DUSE_SYSTEM_NUMEN=ON -DLOCAL_AI=ON -DUSE_SYSTEM_INFERENCE_ENGINES=OFF
# npm fetches what bundles the part that runs extensions, by the release's lock file.
# Its cache stays here, and no package runs a script of its own.
npm_config_cache="$PWD/$build/npm" npm_config_ignore_scripts=true \
    cmake --build "$out" --target vicinae vicinae-server -j "$jobs"

mkdir -p "$prefix/lib/lux-vicinae"
install -s -m 755 -t "$prefix/lib/lux-vicinae" "$out/bin/vicinae" "$out/bin/vicinae-server"
install -Dm644 "$src/LICENSE" "$prefix/share/licenses/lux-vicinae/LICENSE"
echo "built: $prefix/lib/lux-vicinae"
