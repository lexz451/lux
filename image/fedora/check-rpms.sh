#!/bin/sh
# Try Lux's RPM packages (build-rpms.sh) in a throwaway Fedora container: install
# them, put GNOME beside them, remove them, install them where GNOME is. What
# needs a screen or a restart isn't tried here.
#
#   image/fedora/check-rpms.sh
#
# Takes some minutes, about 1 GB of downloads and 4 GB on the disk until it ends.
set -eu

if [ "${1:-}" != --inside ]; then
    cd "$(dirname "$0")"
    exec podman run --rm --security-opt label=disable -v "$PWD:/fedora:ro" \
        registry.fedoraproject.org/fedora:45 sh /fedora/check-rpms.sh --inside
fi

bad=0
ok() { echo "ok: $*"; }
no() { echo "NOT OK: $*"; bad=1; }
# check WHAT COMMAND...: the command says whether it's as it should be.
check() { what=$1; shift; if "$@"; then ok "$what"; else no "$what"; fi; }
dnf_() { dnf -y "$@" > /tmp/log 2>&1 || { tail -30 /tmp/log; no "dnf $*"; exit 1; }; }
login_screen() { [ "$(readlink -f /etc/systemd/system/display-manager.service)" = "/usr/lib/systemd/system/$1.service" ]; }
nothing_from() { ! find /etc /usr /opt -xdev -iname '*lux*' ! -iname '*luxembourg*' ! -path '/usr/lib/modules/*' | grep .; }
as_packaged() { rpm -V "$@"; }

cd /fedora/build/rpms
dnf_ install ./lux-repos-*.rpm
dnf_ install ./lux-desktop-*.rpm ./lux-login-*.rpm ./lux-settings-*.rpm ./satty-*.rpm
check "dnf check with Lux" dnf check
check "Lux's files are as packaged" as_packaged lux-desktop lux-login lux-settings lux-repos satty
check "files of other packages are untouched" as_packaged greetd gtkgreet gtklock plymouth gnome-settings-daemon
check "Lux's login screen is on" login_screen greetd

# Each release Fedora has of GNOME Settings, the oldest first.
for version in $(dnf -q repoquery --qf '%{version}-%{release}\n' gnome-control-center | sort -Vu); do
    dnf_ install "gnome-control-center-$version"
    check "GNOME Settings $version beside Lux's" rpm -q --quiet "gnome-control-center-$version"
done
rpm -ql gnome-control-center | sort > /tmp/theirs
rpm -ql lux-settings | sort | comm -12 - /tmp/theirs | while read -r path; do [ -d "$path" ] || echo "$path"; done > /tmp/shared
echo "$(wc -l < /tmp/shared) files in both"
check "only pictures and sounds are in both" \
    sh -c '! grep -vE "^/usr/share/(pixmaps/faces|sounds/gnome|icons/gnome-logo)" /tmp/shared'

dnf_ install gdm gnome-shell gnome-session-wayland-session
check "GNOME beside Lux" rpm -q --quiet gnome-shell gdm lux-desktop
check "Lux's login screen stays" login_screen greetd
check "dnf check with both" dnf check

dnf_ remove lux-desktop lux-repos satty
check "GNOME's login screen is back after removing Lux" login_screen gdm
check "nothing of Lux is left in /etc, /usr and /opt" nothing_from
check "GNOME Settings is still complete" as_packaged gnome-control-center gdm gnome-shell
check "dnf check without Lux" dnf check

# Without what Lux only recommends, to be quicker.
dnf_ install ./lux-repos-*.rpm
dnf_ install --setopt=install_weak_deps=False ./lux-desktop-*.rpm ./lux-login-*.rpm ./lux-settings-*.rpm
check "GNOME's login screen stays when Lux comes second" login_screen gdm
check "Lux is in its list" test -e /usr/share/wayland-sessions/io.github.lexz451.Lux.desktop
exit "$bad"
