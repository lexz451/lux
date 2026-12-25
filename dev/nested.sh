#!/bin/sh
# A nested Lux session that stays open while you work: Wayfire in a window on
# the host desktop, with lux-shell, lux-dock and lux-notifications restarted
# whenever they exit. Apply changes with dev/reload.sh (or keep dev/reload.sh --watch running).
#
#   dev/nested.sh          light style
#   dev/nested.sh dark     dark style
#
# Close the window to end it. LUX_SESSION stays unset, so Suspend, Restart and
# Power Off only print what they would do. The session has its own D-Bus session bus, so the
# tray shows only apps started inside it: run them with dev/in-nested.sh.
# Super belongs to the host desktop, so Alt stands in for it (Alt+E
# overview, Alt+P exposé, Alt+Enter terminal). Vicinae is Alt+Shift+Space.
set -eu
cd "$(dirname "$0")/.."

# Written by the session for dev/in-nested.sh: its Wayland display and bus.
session_env=.dev-data/session-env

# Restart a program whenever it exits, until Wayfire's socket goes away.
keep_running() {
    # Apps started through the session's own D-Bus, such as the portals, open
    # in the session, not on the host's display, which the toolbox passes on.
    # Here, because any of these programs may be the first to start one.
    dbus-update-activation-environment WAYLAND_DISPLAY DISPLAY WAYFIRE_SOCKET
    while [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]; do
        "$1" || true
        sleep 1
    done
}

# What outlives Wayfire, stopped with the session.
end_session() {
    rm -f "$session_env"
    # Vicinae's server.
    if [ -s .dev-data/vicinae.pid ]; then
        kill "$(cat .dev-data/vicinae.pid)" 2>/dev/null || true
        rm -f .dev-data/vicinae.pid
    fi
    # Its extension manager too, found by its path in this repo.
    pkill -u "$(id -u)" -f "$PWD/.dev-data/vicinae/extension-manager.js" || true
    # The bus, when a signal ended dbus-run-session before it could, and what
    # the bus started (the desktop portal and its helpers).
    if [ -s .dev-data/bus-address ]; then
        dev/end-bus.sh "$(cat .dev-data/bus-address)" || true
        rm -f .dev-data/bus-address
    fi
}

mode=${1:-light}
case $mode in
--inside)
    # In the toolbox, in a private mount namespace.
    #
    # Xwayland refuses the host's /tmp/.X11-unix, which shows up as owned by
    # nobody inside the toolbox, so this namespace has an empty private one.
    mount -t tmpfs -o mode=1777 tmpfs /tmp/.X11-unix
    unset LUX_SESSION
    # Not the host's, which the toolbox passes on: it picks the portals.
    export XDG_CURRENT_DESKTOP=Lux
    # As in session/lux-session: Qt programs follow the light or dark style.
    export QT_QPA_PLATFORMTHEME=gtk3
    export XDG_CONFIG_HOME="$PWD/.dev-config" XDG_DATA_HOME="$PWD/.dev-data"
    export XDG_STATE_HOME="$PWD/.dev-data/state"
    # As session/lux-session does: no first window from Vicinae.
    state=$XDG_STATE_HOME/vicinae
    if [ ! -e "$state/onboarding.json" ]; then
        mkdir -p "$state"
        printf '{"version":1,"completedAt":"%s"}\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$state/onboarding.json"
    fi
    # First Lux's GTK3 theme, which lux-bridge puts there.
    export XDG_DATA_DIRS="$PWD/.dev-data/lux/gtk3:$HOME/.local/share:$PWD/apps/build/prefix/share:$XDG_DATA_DIRS"
    # The accessibility bus can't start on this private bus (no systemd user
    # session behind it); without this GTK apps log errors every few seconds.
    export GTK_A11Y=none NO_AT_BRIDGE=1
    # Every vicinae call in the session goes through dev/bin/vicinae, which
    # keeps it away from a Vicinae running on the host.
    # Satty, lux-capture's editor, is apps/build-satty.sh's.
    export PATH="$PWD/dev/bin:$PWD/apps/build/prefix/bin:$PATH"
    status=0
    # Also when Ctrl+C or a closed terminal ends the session.
    trap end_session EXIT
    trap 'exit 1' HUP INT TERM
    # Wayfire as built by compositor/build.sh, with Lux's plugins, on a bus of
    # its own that ends with it. The bus starts only here, after the exports:
    # apps it starts get its environment, and without these they'd use the
    # host user's own settings and files. LUX_NESTED tells lux-shell that
    # the settings are the session's own, so its dark style tile may change
    # them; the starting style is set there first.
    scheme=default
    [ "$2" = light ] || scheme=prefer-dark
    # setpriv drops what unshare --keep-caps gave for the mount above: with it,
    # bubblewrap refuses to start, and GTK decodes most pictures in it.
    # shellcheck disable=SC2016
    LUX_NESTED=1 setpriv --ambient-caps=-all --inh-caps=-all dbus-run-session -- sh -c '
        echo "$DBUS_SESSION_BUS_ADDRESS" > .dev-data/bus-address
        gsettings set org.gnome.desktop.interface color-scheme "$1"
        exec compositor/build/prefix/bin/wayfire -c "$PWD/.dev-config/wayfire.ini"
    ' sh "$scheme" || status=$?
    exit $status
    ;;
--vicinae)
    # Wayfire's autostart: Vicinae's server, noting its PID for the end.
    echo $$ > .dev-data/vicinae.pid
    exec vicinae server --replace
    ;;
--panel)
    # Wayfire's autostart (.dev-config/wayfire.ini): note where the session
    # is, then keep the panel running.
    printf 'WAYLAND_DISPLAY=%s\nDBUS_SESSION_BUS_ADDRESS=%s\nWAYFIRE_SOCKET=%s\n' \
        "$WAYLAND_DISPLAY" "$DBUS_SESSION_BUS_ADDRESS" "${WAYFIRE_SOCKET:-}" > "$session_env"
    keep_running ./shell/target/debug/lux-shell
    exit 0
    ;;
--dock)
    keep_running ./shell/target/debug/lux-dock
    exit 0
    ;;
--notifications)
    keep_running ./shell/target/debug/lux-notifications
    exit 0
    ;;
--bridge)
    keep_running ./shell/target/debug/lux-bridge
    exit 0
    ;;
light | dark) ;;
*)
    echo "usage: $0 [light|dark]" >&2
    exit 2
    ;;
esac

# One at a time: dev/reload.sh and dev/in-nested.sh find "the" session.
if pgrep -u "$(id -u)" -x wayfire >/dev/null; then
    echo "a nested Wayfire is already running; close it first" >&2
    exit 1
fi

# Title bars the compositor draws follow the same style (dev/reload.sh reads it).
# .dev-config/lux: Lux's programs watch the files in it.
mkdir -p .dev-config/lux
echo "$mode" > .dev-config/color-scheme
dev/reload.sh --build

# unshare keeps the user ID, so the Wayland socket still works.
exec toolbox run -c lux-dev unshare --user --map-current-user --mount --keep-caps \
    "$0" --inside "$mode"
