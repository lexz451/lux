#!/bin/sh
# Rebuild lux-shell and the theme, and apply them to the nested session that
# dev/nested.sh opened: labwc reloads its config and theme, and the panel
# restarts with the new build.
#
#   dev/reload.sh            once
#   dev/reload.sh --watch    again whenever shell/, theme/ or session/labwc-rc.xml change
#   dev/reload.sh --build    build only, don't touch a running session
set -eu
cd "$(dirname "$0")/.."

build() {
    toolbox run -c lux-dev sh -c 'cd shell && cargo build' || return 1
    toolbox run -c lux-dev python3 theme/generate.py >/dev/null || return 1

    # Theme files for the nested session (gitignored dev folders).
    mkdir -p .dev-config/labwc .dev-config/labwc-dark .dev-data/themes
    cp -r theme/build/gtk-4.0 .dev-config/
    for dir in theme/build/themes/*/; do
        rm -rf ".dev-data/themes/$(basename "$dir")"
        cp -r "$dir" .dev-data/themes/
    done
    {
        echo '<?xml version="1.0"?>'
        echo '<labwc_config>'
        grep -v '^<!--' theme/build/labwc/rc.xml.snippet
        cat session/labwc-rc.xml
        echo '</labwc_config>'
    } > .dev-config/labwc/rc.xml
    sed 's|<name>Lux</name>|<name>Lux-dark</name>|' .dev-config/labwc/rc.xml \
        > .dev-config/labwc-dark/rc.xml
}

# Only our own processes: luxdev's real session belongs to another user.
apply() {
    # SIGHUP makes labwc reload rc.xml and the theme.
    pkill -HUP -u "$(id -u)" -x labwc || true
    # dev/nested.sh restarts the panel when it exits; gtk.css reloads with it.
    pkill -u "$(id -u)" -x lux-shell || true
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
    echo "watching shell/, theme/ and session/labwc-rc.xml (Ctrl+C to stop)"
    while :; do
        changed=$(find shell/src shell/Cargo.toml session/labwc-rc.xml theme -path theme/build -prune \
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
