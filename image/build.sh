#!/bin/sh
# Build the Lux image with rootless podman, as localhost/lux:latest. Nothing is
# installed on the host and nothing is published. The first time takes several
# minutes; after that only what changed is built again.
#
#   image/build.sh           # build it
#   image/build.sh --pull    # with the newest base image and packages
#
# LUX_IMAGE is another name for it, to keep the one there is.
set -eu
cd "$(dirname "$0")/.."

case "${1:-}" in
"") set -- ;;
# The base and the packages come from the cache otherwise.
--pull) set -- --pull=newer --no-cache ;;
*) echo "usage: image/build.sh [--pull]" >&2; exit 2 ;;
esac

# Half of the processors, so the computer stays usable; the stages side by side.
cpus=$(($(nproc) / 2))
[ "$cpus" -ge 1 ] || cpus=1
exec taskset -c "0-$((cpus - 1))" nice \
    podman build "$@" --jobs 3 --tag "${LUX_IMAGE:-localhost/lux:latest}" --file image/Containerfile .
