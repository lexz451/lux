#!/bin/sh
# Does what may go wrong to the lock screen, and checks that nobody gets in without the
# password and nobody is locked out: dev/lock/check.py has the cases.
#
#   dev/check-lock.sh                 all of them, about a minute and a half
#   dev/check-lock.sh screens kill    only these
#   dev/check-lock.sh --keep ...      keep the container afterwards, to look into it
#
# Everything runs in a container of its own on top of the toolbox's files, with its own
# systemd, logind, accounts and PAM, without a network. Nothing of the host's session or
# accounts is in it, and nothing stays. Pictures and logs: .dev-data/lock/.
#
# Needs the shell, the theme, the compositor and apps/build-gtklock.sh built.
set -eu
cd "$(dirname "$0")/.."

box=lux-check-lock
keep=
if [ "${1:-}" = --keep ]; then keep=1 && shift; fi
for file in shell/target/debug/lux-locker shell/target/debug/lux-shell theme/build/gtklock/dark.css \
    compositor/build/prefix/bin/wayfire apps/build/prefix/bin/lux-gtklock; do
    [ -e "$file" ] || { echo "check-lock.sh: no $file: build it first" >&2; exit 1; }
done

out=$PWD/.dev-data/lock
mkdir -p "$out/rpms"
# Fedora's gtklock, which takes over last, and swayidle: the toolbox hasn't got them.
if ! ls "$out"/rpms/gtklock-*.rpm "$out"/rpms/swayidle-*.rpm >/dev/null 2>&1; then
    toolbox run -c lux-dev sh -c 'cd "$1" && dnf download --quiet gtklock gtk-session-lock swayidle' sh "$out/rpms"
fi
toolbox run -c lux-dev cc -shared -fPIC -o "$out/pam_test.so" dev/lock/pam_test.c -lpam

end() { [ -n "$keep" ] || podman rm --force --time 0 "$box" >/dev/null 2>&1 || true; }
trap end EXIT
trap 'exit 1' HUP INT TERM

# The toolbox's own files stay as they are: :O puts a layer over them.
# shellcheck disable=SC2016
podman unshare sh -c '
    root=$(podman mount lux-dev)
    podman run --detach --replace --name "$1" --hostname locktest --systemd=always \
        --userns keep-id:uid=$3,gid=$4 --user 0:0 --network none --memory 3g --shm-size 2g \
        --security-opt label=disable --cap-add SYS_ADMIN,AUDIT_WRITE,SYS_PTRACE \
        --volume "$2:$2:ro" --volume "$2/.dev-data/lock:/out" --tmpfs /run --tmpfs /tmp \
        --rootfs "$root:O" /usr/lib/systemd/systemd >/dev/null
    podman unmount lux-dev >/dev/null' sh "$box" "$PWD" "$(id -u)" "$(id -g)"
podman exec "$box" python3 "$PWD/dev/lock/check.py" "$PWD" "$@"
