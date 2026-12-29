#!/bin/sh
# Build Pods, which reads the battery and sets the noise control of AirPods, into
# apps/build/prefix. Fedora doesn't package it. Runs inside the lux-dev toolbox; never
# installs to /usr. It's a program of its own (MIT), run by session/systemd/lux-pods.service.
# Don't start it on the host or in a toolbox: it would reach the real AirPods.
#
#   apps/build-pods.sh            # build it, if it isn't built
#   apps/build-pods.sh --clean    # start over (after changing the version)
set -eu
cd "$(dirname "$0")"

# 1.0.12 and a few commits: the one tried with real AirPods.
PODS_COMMIT=e5b69bd02974d1a4ff92e80a88312f2d44a918db

if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-dev "$PWD/build-pods.sh" "$@"
fi

prefix=$PWD/build/prefix
src=build/src/pods
[ "${1:-}" = --clean ] && rm -rf "$src"
if [ ! -d "$src" ]; then
    git init --quiet "$src"
    git -C "$src" fetch --quiet --depth 1 https://github.com/superultrainc/pods.git "$PODS_COMMIT"
    git -C "$src" checkout --quiet FETCH_HEAD
fi
[ "$(git -C "$src" rev-parse HEAD)" = "$PODS_COMMIT" ] ||
    { echo "build-pods.sh: $src isn't the pinned commit; run with --clean" >&2; exit 1; }

# The pictures of its tray icon are Apple's outlines, which its license leaves out. Lux
# has the tray icon off: empty ones of the same size take their place.
for picture in "$src"/crates/daemon/src/daemon/tray/*.argb; do
    size=$(stat -c %s "$picture")
    head -c "$size" /dev/zero > "$picture"
done

# --locked: the crate versions of the release.
(cd "$src" && cargo build --release --locked --quiet -p pods)
install -Dm755 "$src/target/release/pods" "$prefix/bin/pods"
install -Dm644 "$src/LICENSE" "$prefix/share/licenses/pods/LICENSE"
install -Dm644 "$src/packaging/third-party-licenses.txt" "$prefix/share/licenses/pods/third-party-licenses.txt"
echo "built: $prefix/bin/pods"
