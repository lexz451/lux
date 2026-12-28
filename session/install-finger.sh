#!/bin/sh
# A fingerprint for the lock screen on a computer that isn't the image, which has this
# already (image/files/etc/pam.d/). The reader listens while the screen is locked. Only
# for who has a finger enrolled; a typed password works as before.
#
#   sudo session/install-finger.sh            put it in place
#   sudo session/install-finger.sh --remove   back to how it was
#
# It changes /etc/pam.d/gtklock, keeping the original beside it, and adds
# /etc/pam.d/lux-finger, /etc/pam.d/lux-finger-wait and /usr/local/libexec/lux-finger. No other login or
# password prompt reads these. LUX_ROOT: another folder than /, for trying it.
set -eu
cd "$(dirname "$0")/.."

root=${LUX_ROOT:-}
pam=$root/etc/pam.d
helper=/usr/local/libexec/lux-finger
original=$pam/gtklock.before-lux

die() { echo "install-finger.sh: $*" >&2; exit 1; }

[ -n "$root" ] || [ "$(id -u)" = 0 ] || die "needs sudo"

case ${1:-} in
--remove)
    # The lock screen's file first: it includes the other.
    [ ! -e "$original" ] || mv "$original" "$pam/gtklock"
    if grep -q lux-finger "$pam/gtklock" 2>/dev/null; then
        die "$pam/gtklock still asks for a finger, and there's no original: nothing removed"
    fi
    rm -f "$pam/lux-finger" "$pam/lux-finger-wait" "$root$helper"
    echo "removed: the lock screen takes the password only"
    exit
    ;;
'') ;;
*) die "unknown: $1" ;;
esac

[ -e "$pam/gtklock" ] || die "$pam/gtklock is missing: sudo dnf install gtklock"
[ -e "$root/usr/lib64/security/pam_fprintd.so" ] || die "fprintd-pam is missing: sudo dnf install fprintd-pam"

install -D -m 755 image/files/usr/libexec/lux-finger "$root$helper"
sed "s|/usr/libexec/lux-finger|$helper|" image/files/etc/pam.d/lux-finger > "$pam/lux-finger.new"
chmod 644 "$pam/lux-finger.new"
mv "$pam/lux-finger.new" "$pam/lux-finger"
install -m 644 image/files/etc/pam.d/lux-finger-wait "$pam/lux-finger-wait"
if ! grep -q lux-finger "$pam/gtklock"; then
    cp -p "$pam/gtklock" "$original"
    # Before the password's own steps, which stay as they are.
    sed '0,/^auth/s/^auth/auth include lux-finger\nauth/' "$original" > "$pam/gtklock.new"
    chmod 644 "$pam/gtklock.new"
    mv "$pam/gtklock.new" "$pam/gtklock"
fi
[ -n "$root" ] || restorecon "$pam/gtklock" "$pam/lux-finger" "$pam/lux-finger-wait" "$helper" 2>/dev/null || true
echo "installed: when the lock screen shows a fingerprint, touch the reader"
