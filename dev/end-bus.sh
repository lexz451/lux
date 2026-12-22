#!/bin/sh
# End a private D-Bus session bus and the processes it started, such as the
# desktop portal and its helpers. dev/nested.sh calls it when the session
# closes: when a signal ends dbus-run-session, its bus stays, and they with it.
#
#   dev/end-bus.sh <bus address>
#
# dbus-daemon gives what it starts its own address, with an ID made for that
# bus, in DBUS_STARTER_ADDRESS. Only processes with exactly this address are
# ended, so never the host's or another session's.
set -eu

address=${1:-}
case $address in
*guid=?*) ;;
*)
    # The host's bus has none in its address.
    echo "usage: $0 <bus address, with its guid>" >&2
    exit 2
    ;;
esac

started() {
    grep -lzxsF -e "DBUS_STARTER_ADDRESS=$address" /proc/[0-9]*/environ | cut -d/ -f3
}

end() {
    for pid in $(started); do
        kill "-$1" "$pid" 2>/dev/null || true
    done
}

# The bus first, so that it starts nothing again. It knows its own PID.
bus=$(dbus-send --bus="$address" --print-reply=literal --reply-timeout=1000 \
    --dest=org.freedesktop.DBus /org/freedesktop/DBus \
    org.freedesktop.DBus.GetConnectionUnixProcessID \
    string:org.freedesktop.DBus 2>/dev/null | awk '{ print $2 }') || true
[ -z "$bus" ] || kill "$bus" 2>/dev/null || true

end TERM
# Up to two seconds to end by themselves.
for _ in 1 2 3 4 5 6 7 8 9 10; do
    [ -n "$(started)" ] || exit 0
    sleep 0.2
done
end KILL
