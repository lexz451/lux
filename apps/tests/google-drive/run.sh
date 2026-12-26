#!/bin/sh
# Test Google Drive in Files against a pretend Google (fakedrive.py), in a throwaway
# container WITHOUT a network. Never run gvfs or GNOME Online Accounts for this in your
# own session or in a toolbox: both reach your real accounts, passwords and home folder.
#
#   run.sh                      # build with apps/patches/google-drive, run every test
#   run.sh save moveoff         # only these tests of test.py
#   run.sh --sanitize [TEST...] # built with checks for memory errors
#   PATCHES=folder run.sh       # another set of patches, to compare
#   HTTP1=1 run.sh              # a server with HTTP/1.1 only, as behind some proxies. Otherwise it offers
#                               # HTTP/2 too, which the accounts service takes and the backend doesn't
#
# LUX_IMAGE is the Lux image to stand on (localhost/lux:latest).
set -eu
cd "$(dirname "$0")/../.."
name=lux-drive-test

sanitize=
[ "${1:-}" = --sanitize ] && { sanitize=1; shift; }
podman image exists "localhost/$name" ||
    podman build --memory 1500m --build-arg "LUX_IMAGE=${LUX_IMAGE:-localhost/lux:latest}" \
        --tag "localhost/$name" tests/google-drive
# What comes from the internet comes now.
./build-google-drive.sh --fetch

set -- /lux/apps/tests/google-drive/session.sh "$@"
[ -z "${PATCHES:-}" ] || set -- -v "$(realpath "$PATCHES"):/patches:ro" -e PATCHES=/patches "localhost/$name" "$@"
[ -n "${PATCHES:-}" ] || set -- "localhost/$name" "$@"
# /dev/fuse and SYS_ADMIN are for gvfs's folder, which is a mount of its own.
exec podman run --rm --name "$name" --network none --memory 1500m --cpus 4 \
    --device /dev/fuse --cap-add SYS_ADMIN --security-opt label=disable \
    -v "$PWD:/lux/apps" -e CI=1 -e "SANITIZE=$sanitize" -e "HTTP1=${HTTP1:-}" -e "PLACES=${PLACES:-}" --entrypoint "" "$@"
