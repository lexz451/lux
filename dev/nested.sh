#!/bin/sh
# A nested Lux session that stays open while you work: labwc in a window on
# the GNOME desktop, with lux-shell restarted whenever it exits. Apply changes
# with dev/reload.sh (or keep dev/reload.sh --watch running).
#
#   dev/nested.sh          light theme
#   dev/nested.sh dark     dark theme
#
# Close the window to end it. LUX_SESSION stays unset, so the power menu only
# prints what it would do. The session has its own D-Bus session bus, so the
# tray shows only apps started inside it: run them with dev/in-nested.sh.
set -eu
cd "$(dirname "$0")/.."

# Written by the session for dev/in-nested.sh: its Wayland display and bus.
session_env=.dev-data/session-env

scheme=${1:-light}
case $scheme in
--inside)
    # In the toolbox, in a private mount namespace, on the session's own bus.
    #
    # labwc exits if Xwayland can't start, and inside the toolbox the host's
    # /tmp/.X11-unix shows up as owned by nobody, which Xwayland refuses, so
    # this namespace has an empty private one.
    mount -t tmpfs -o mode=1777 tmpfs /tmp/.X11-unix
    unset LUX_SESSION
    export XDG_CONFIG_HOME="$PWD/.dev-config" XDG_DATA_HOME="$PWD/.dev-data"
    export XDG_DATA_DIRS="$HOME/.local/share:$XDG_DATA_DIRS"
    export ADW_DEBUG_COLOR_SCHEME="prefer-$3"
    # The accessibility bus can't start on this private bus (no systemd user
    # session behind it); without this GTK apps log errors every few seconds.
    export GTK_A11Y=none NO_AT_BRIDGE=1
    status=0
    labwc -C "$PWD/$2" -s "$0 --panel" || status=$?
    rm -f "$session_env"
    exit $status
    ;;
--panel)
    # labwc's startup command: note where the session is, then keep the panel
    # running until labwc (LABWC_PID) ends.
    printf 'WAYLAND_DISPLAY=%s\nDBUS_SESSION_BUS_ADDRESS=%s\n' \
        "$WAYLAND_DISPLAY" "$DBUS_SESSION_BUS_ADDRESS" > "$session_env"
    while kill -0 "$LABWC_PID" 2>/dev/null; do
        ./shell/target/debug/lux-shell || true
        sleep 1
    done
    exit 0
    ;;
light) labwc_config=.dev-config/labwc ;;
dark) labwc_config=.dev-config/labwc-dark ;;
*)
    echo "usage: $0 [light|dark]" >&2
    exit 2
    ;;
esac

# One at a time: dev/reload.sh and dev/in-nested.sh find "the" session.
if pgrep -u "$(id -u)" -x labwc >/dev/null; then
    echo "a nested labwc is already running; close it first" >&2
    exit 1
fi

dev/reload.sh --build

# unshare keeps the user ID, so the Wayland socket still works.
# dbus-run-session gives the session a bus of its own, ended with it.
exec toolbox run -c lux-dev unshare --user --map-current-user --mount --keep-caps \
    dbus-run-session -- "$0" --inside "$labwc_config" "$scheme"
