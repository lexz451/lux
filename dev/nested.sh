#!/bin/sh
# A nested Lux session that stays open while you work: labwc in a window on
# the GNOME desktop, with lux-shell restarted whenever it exits. Apply changes
# with dev/reload.sh (or keep dev/reload.sh --watch running).
#
#   dev/nested.sh          light theme
#   dev/nested.sh dark     dark theme
#
# Close the window to end it. LUX_SESSION stays unset, so the power menu only
# prints what it would do.
set -eu
cd "$(dirname "$0")/.."

scheme=${1:-light}
case $scheme in
light) labwc_config=.dev-config/labwc ;;
dark) labwc_config=.dev-config/labwc-dark ;;
*)
    echo "usage: $0 [light|dark]" >&2
    exit 2
    ;;
esac

# One at a time: a second lux-shell on the same D-Bus session bus would exit.
if pgrep -u "$(id -u)" -x labwc >/dev/null; then
    echo "a nested labwc is already running; close it first" >&2
    exit 1
fi

dev/reload.sh --build

# The loop ends with labwc (LABWC_PID), so it never outlives the window.
#
# labwc exits if Xwayland can't start, and inside the toolbox the host's
# /tmp/.X11-unix shows up as owned by nobody, which Xwayland refuses. So labwc
# runs in its own mount namespace with an empty private /tmp/.X11-unix; the
# user ID stays the same, so D-Bus and the Wayland socket still work.
exec toolbox run -c lux-dev unshare --user --map-current-user --mount --keep-caps sh -c "
    mount -t tmpfs -o mode=1777 tmpfs /tmp/.X11-unix
    unset LUX_SESSION
    export XDG_CONFIG_HOME=\$PWD/.dev-config XDG_DATA_HOME=\$PWD/.dev-data
    export XDG_DATA_DIRS=\$HOME/.local/share:\$XDG_DATA_DIRS
    export ADW_DEBUG_COLOR_SCHEME=prefer-$scheme
    exec labwc -C \$PWD/$labwc_config -s 'sh -c \"while kill -0 \$LABWC_PID 2>/dev/null; do ./shell/target/debug/lux-shell; sleep 1; done\"'
"
