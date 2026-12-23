#!/bin/sh
# Rebuild lux-shell, the theme and the compositor, and apply them to the
# nested session that dev/nested.sh opened: Wayfire reloads its config when
# the file changes, and the panel restarts with the new build. A rebuilt
# Wayfire or compositor plugin needs a new nested session.
#
#   dev/reload.sh            once
#   dev/reload.sh --watch    again whenever shell/, theme/, compositor/plugins/
#                            or session/wayfire.ini change
#   dev/reload.sh --build    build only, don't touch a running session
set -eu
cd "$(dirname "$0")/.."

build() {
    toolbox run -c lux-dev sh -c 'cd shell && cargo build' || return 1
    toolbox run -c lux-dev python3 theme/generate.py >/dev/null || return 1
    compositor/build.sh >/dev/null || return 1

    # Config for the nested session (gitignored dev folders): the theme, and
    # the session's Wayfire settings with these changes. Alt stands in for
    # Super, which the host desktop keeps, Vicinae opens with Alt+Shift+Space
    # (GNOME keeps Alt+Space too), the panel, the dock and the notifications
    # run in dev/nested.sh's loops, the keys call the builds in shell/target,
    # and Vicinae's server starts through dev/nested.sh, which stops it at the end.
    # Then the title bar section from the palette, in the session's style.
    mkdir -p .dev-config .dev-data
    cp -r theme/build/gtk-4.0 .dev-config/
    install_vicinae .dev-config .dev-data
    mkdir -p .dev-data/lux
    cp -r theme/build/accents .dev-data/lux/
    install_portals .dev-config .dev-data
    install_schemas .dev-data || return 1
    scheme=$(cat .dev-config/color-scheme 2>/dev/null || echo light)
    {
        sed -e 's/^binding_launcher = .*/binding_launcher = <alt> <shift> KEY_SPACE/' \
            -e 's/^always_binding_layout = .*/always_binding_layout = <alt> <ctrl> KEY_SPACE/' \
            -e 's/<super>/<alt>/g' \
            -e "s|^session = .*|lux = $PWD/dev/nested.sh --panel\\
dock = $PWD/dev/nested.sh --dock\\
notifications = $PWD/dev/nested.sh --notifications\\
bridge = $PWD/dev/nested.sh --bridge\\
vicinae = $PWD/dev/nested.sh --vicinae|" \
            -e "s|^\(command_[a-z0-9_]* = \)lux-lock|\1$PWD/session/lux-lock|" \
            -e "s|^\(command_[a-z0-9_]* = \)lux-|\1$PWD/shell/target/debug/lux-|" \
            session/wayfire.ini
        echo
        sed -e "s/^color_scheme = .*/color_scheme = $scheme/" \
            theme/build/wayfire/lux-decoration.ini
    } > .dev-config/wayfire.ini.new
    # Replaced in one step: Wayfire reloads as soon as the file changes.
    mv .dev-config/wayfire.ini.new .dev-config/wayfire.ini
}

# Vicinae's Lux themes and settings (theme/build/vicinae) into the nested
# session's config and data folders. Nested, Vicinae's power commands are
# off (nested.json): the session shares the host's system bus, so they would
# power off or suspend the host. settings.json is made once and can be
# edited, like a user's own.
install_vicinae() {
    mkdir -p "$1/vicinae" "$2/vicinae"
    cp -r theme/build/vicinae/themes "$2/vicinae/"
    cp theme/build/vicinae/lux.json "$1/vicinae/"
    # No scopes for the apps it starts either: the user's systemd is the host's.
    # The clock's format: lux.json looks for it in ~/.config, not in here.
    cat > "$1/vicinae/nested.json" << 'EOF'
{
  "imports": ["./lux-clock.json"],
  "providers": {
    "power": { "enabled": false },
    "applications": { "preferences": { "launchPrefix": "" } }
  }
}
EOF
    [ -e "$1/vicinae/settings.json" ] ||
        printf '{\n  "imports": ["./lux.json", "./nested.json"]\n}\n' > "$1/vicinae/settings.json"
}

# Desktop portals and default apps, as session/install-dev.sh installs them.
# The portals read them when a nested session starts.
install_portals() {
    mkdir -p "$1/xdg-desktop-portal-wlr" "$2/xdg-desktop-portal/portals" "$2/applications"
    cp session/portals/lux-portals.conf "$2/xdg-desktop-portal/"
    cp session/portals/lux.portal "$2/xdg-desktop-portal/portals/"
    # dev/nested.sh starts lux-bridge, not systemd: with a command that only
    # succeeds, D-Bus waits for it.
    mkdir -p "$2/dbus-1/services"
    sed -e 's|^Exec=.*|Exec=/usr/bin/true|' -e '/^SystemdService=/d' \
        session/portals/org.freedesktop.impl.portal.desktop.lux.service \
        > "$2/dbus-1/services/org.freedesktop.impl.portal.desktop.lux.service"
    cp session/portals/xdg-desktop-portal-wlr.ini "$1/xdg-desktop-portal-wlr/Lux"
    cp session/lux-mimeapps.list "$2/applications/"
}

# Lux's defaults for GNOME's settings, over a copy of the schema they change:
# GLib looks in the user's data folder before the system's. A default doesn't
# touch what was chosen.
install_schemas() {
    # shellcheck disable=SC2016
    toolbox run -c lux-dev sh -ec '
        mkdir -p "$1/glib-2.0/schemas"
        cp /usr/share/glib-2.0/schemas/org.gnome.desktop.enums.xml \
            /usr/share/glib-2.0/schemas/org.gnome.desktop.interface.gschema.xml \
            session/20_lux.gschema.override "$1/glib-2.0/schemas/"
        glib-compile-schemas "$1/glib-2.0/schemas"
    ' sh "$1"
}

# Only our own processes: luxdev's real session belongs to another user.
apply() {
    # dev/nested.sh restarts the panel, the dock and the notifications when
    # they exit; gtk.css reloads with them.
    pkill -u "$(id -u)" -x lux-shell || true
    pkill -u "$(id -u)" -x lux-dock || true
    # The kernel keeps 15 letters of a program's name.
    pkill -u "$(id -u)" -x lux-notificatio || true
    pkill -u "$(id -u)" -x lux-bridge || true
}

case "${1:-}" in
"")
    build && apply
    ;;
--build)
    build
    ;;
--watch)
    stamp=.dev-data/reload.stamp
    mkdir -p .dev-data
    touch "$stamp"
    echo "watching shell/, theme/, compositor/plugins/ and session/wayfire.ini (Ctrl+C to stop)"
    while :; do
        changed=$(find shell/src shell/assets shell/Cargo.toml session/wayfire.ini compositor/plugins \
            theme -path theme/build -prune \
            -o -type f -newer "$stamp" -print | head -n 1)
        if [ -n "$changed" ]; then
            touch "$stamp" # edits made during the build trigger the next round
            echo "changed: $changed"
            if build && apply; then echo "reloaded"; else echo "build failed"; fi
        fi
        sleep 1
    done
    ;;
*)
    echo "usage: $0 [--watch|--build]" >&2
    exit 2
    ;;
esac
