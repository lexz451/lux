#!/bin/sh
# Run a command from the toolbox inside the nested session that dev/nested.sh
# opened: on its Wayland display and its own D-Bus session bus. For example a
# tray app, to show in the panel's tray:
#
#   dev/in-nested.sh nm-applet --indicator
#   dev/in-nested.sh shell/target/debug/examples/tray-test
set -eu
cd "$(dirname "$0")/.."

session_env=.dev-data/session-env
if [ ! -e "$session_env" ] || ! pgrep -u "$(id -u)" -x wayfire >/dev/null; then
    echo "no nested session running: start one with dev/nested.sh" >&2
    exit 1
fi
[ $# -gt 0 ] || { echo "usage: $0 <command> [args...]" >&2; exit 2; }

# The session's display and bus (one VAR=value per line, no spaces), no
# accessibility bridge, and the nested Vicinae wrapper, as in dev/nested.sh.
# shellcheck disable=SC2046
exec toolbox run -c lux-dev env $(cat "$session_env") \
    XDG_CONFIG_HOME="$PWD/.dev-config" XDG_DATA_HOME="$PWD/.dev-data" \
    XDG_STATE_HOME="$PWD/.dev-data/state" \
    XDG_DATA_DIRS="$PWD/.dev-data/lux/gtk3:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}" \
    QT_QPA_PLATFORMTHEME=gtk3 XDG_CURRENT_DESKTOP=Lux LUX_NESTED=1 GTK_A11Y=none NO_AT_BRIDGE=1 PATH="$PWD/dev/bin:/usr/bin:/bin" "$@"
