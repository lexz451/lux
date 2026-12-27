#!/bin/sh
# Build the Lux image with rootless podman, as localhost/lux:latest. Nothing is
# installed on the host and nothing is published. The first time takes several
# minutes; after that only what changed is built again.
#
#   image/build.sh                   # build it
#   image/build.sh --pull            # with the newest base image and packages
#
# LUX_IMAGE is another name for it, to keep the one there is.
set -eu
cd "$(dirname "$0")/.."

pull=
for option; do
    case $option in
    # The base and the packages come from the cache otherwise.
    --pull) pull="--pull=newer --no-cache" ;;
    *) echo "usage: image/build.sh [--pull]" >&2; exit 2 ;;
    esac
done

# Half of the processors, so the computer stays usable; the stages side by side.
cpus=$(($(nproc) / 2))
[ "$cpus" -ge 1 ] || cpus=1
# Unquoted: two options, or none.
# shellcheck disable=SC2086
exec taskset -c "0-$((cpus - 1))" nice \
    podman build $pull --jobs 3 --tag "${LUX_IMAGE:-localhost/lux:latest}" --file image/Containerfile .
