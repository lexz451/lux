#!/bin/sh
# How long Wayfire's frames take while something moves near and behind the shell's
# glass: a headless session of its own on the real GPU, with a window that moves in it.
# Nothing shows up on the host's screen, and nothing of the host's session is touched.
#
#   dev/bench.sh                    all scenes (dev/bench/run.py), about two minutes
#   dev/bench.sh near-dock          only this one
#   --shots DIR                     also a picture of each scene, with the window still
#   --run COMMAND...                a command in that session instead of the scenes
#   --xwayland                      first of all: X11 programs work there too, for --run
#   --prefix DIR --shell DIR        another build of Wayfire, and of the shell's programs
#
# Uses the release build of the shell: cd shell && cargo build --release. To compare two
# builds, run them one after the other, with nothing else busy.
set -eu
cd "$(dirname "$0")/.."

xwayland=false
case ${1:-} in
--inside) ;;
--inside-xwayland)
    # As in dev/nested.sh: Xwayland refuses the host's folder of sockets.
    mount -t tmpfs -o mode=1777 tmpfs /tmp/.X11-unix
    shift
    exec setpriv --ambient-caps=-all --inh-caps=-all "$0" --inside --xwayland "$@"
    ;;
--xwayland)
    shift
    exec toolbox run -c lux-dev unshare --user --map-current-user --mount --keep-caps \
        "$0" --inside-xwayland "$@"
    ;;
*) exec toolbox run -c lux-dev "$0" --inside "$@" ;;
esac
shift
if [ "${1:-}" = --xwayland ]; then
    xwayland=true && shift
fi

prefix=$PWD/compositor/build/prefix shell=$PWD/shell/target/release shots=-
while [ $# -gt 0 ]; do
    case $1 in
    --prefix) prefix=$(realpath "$2") && shift 2 ;;
    --shell) shell=$(realpath "$2") && shift 2 ;;
    --shots) mkdir -p "$2" && shots=$(realpath "$2") && shift 2 ;;
    --run) break ;;
    --*) sed -n '2,/^set/s/^# \{0,1\}//p' "$0" >&2 && exit 2 ;;
    *) break ;;
    esac
done
for program in "$prefix/bin/wayfire" "$shell/lux-shell" "$shell/lux-dock" "$shell/lux-notifications"; do
    [ -x "$program" ] || { echo "bench.sh: no $program: build it first" >&2; exit 1; }
done

work=$(mktemp -d)
wayfire=
# By its settings file, which only this run has: ending dbus-run-session leaves it running.
end_wayfire() {
    [ -n "$wayfire" ] || return 0
    pkill -u "$(id -u)" -f "wayfire -c $work/wayfire.ini\$" || true
    wait "$wayfire" 2>/dev/null || true
    wayfire=
}
clean_up() {
    end_wayfire
    # What the session's bus started, such as the portals.
    [ ! -s "$work/bus" ] || dev/end-bus.sh "$(cat "$work/bus")" || true
    rm -rf "$work" 2>/dev/null || true
}
trap clean_up EXIT
trap 'exit 1' HUP INT TERM

export PKG_CONFIG_PATH="$prefix/lib64/pkgconfig"
protocol=/usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml
wayland-scanner client-header "$protocol" "$work/xdg-shell.h"
wayland-scanner private-code "$protocol" "$work/xdg-shell.c"
# shellcheck disable=SC2046
cc -O2 -I"$work" dev/bench/window.c "$work/xdg-shell.c" -o "$work/window" \
    $(pkg-config --cflags --libs wayland-client wayland-egl egl glesv2)
# shellcheck disable=SC2046
c++ -std=c++17 -O2 -fPIC -shared -DWLR_USE_UNSTABLE -DWAYFIRE_PLUGIN dev/bench/frame-times.cpp \
    -o "$work/libframe-times.so" $(pkg-config --cflags --libs wayfire egl glesv2)

mkdir -p "$work/run" "$work/config" "$work/data" "$work/state" "$work/cache"
chmod 700 "$work/run"
export XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/config" XDG_DATA_HOME="$work/data" \
    XDG_STATE_HOME="$work/state" XDG_CACHE_HOME="$work/cache" XDG_CURRENT_DESKTOP=Lux \
    GTK_A11Y=none NO_AT_BRIDGE=1 LUX_NESTED=1
# Wayfire has the folder of its plugins built in, also in a copy of it.
export WAYFIRE_PLUGIN_PATH="$prefix/lib64/wayfire" WAYFIRE_PLUGIN_XML_PATH="$prefix/share/wayfire/metadata"
unset WAYLAND_DISPLAY DISPLAY EGL_PLATFORM LUX_SESSION WAYFIRE_SOCKET DBUS_SESSION_BUS_ADDRESS

# Xwayland isn't needed for the scenes, and neither is what starts by itself.
sed -e "s|^plugins = .*|& $work/libframe-times.so stipc|" -e "s/^xwayland = .*/xwayland = $xwayland/" \
    -e '/^\[autostart\]/,/^\[/{/^\[/!d}' session/wayfire.ini > "$work/wayfire.ini"
[ ! -f theme/build/wayfire/lux-decoration.ini ] || cat theme/build/wayfire/lux-decoration.ini >> "$work/wayfire.ini"
printf '\n[output:HEADLESS-1]\nmode = 2880x1800@120000\nscale = 2\n' >> "$work/wayfire.ini"

start() {
    rm -f "$work/bus" "$XDG_RUNTIME_DIR"/wayland-*
    # shellcheck disable=SC2016
    WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 dbus-run-session -- sh -c '
        echo "$DBUS_SESSION_BUS_ADDRESS" > "$1/bus"
        exec "$2/bin/wayfire" -c "$1/wayfire.ini"' sh "$work" "$prefix" > "$work/log" 2>&1 &
    wayfire=$!
    tries=0
    until ls "$XDG_RUNTIME_DIR"/wayland-*[0-9] "$XDG_RUNTIME_DIR"/wayfire-*.socket >/dev/null 2>&1; do
        tries=$((tries + 1))
        if [ $tries -gt 100 ] || ! kill -0 "$wayfire" 2>/dev/null; then
            tail -20 "$work/log" >&2
            echo "bench.sh: Wayfire didn't start" >&2
            exit 1
        fi
        sleep 0.1
    done
}

on_gpu() {
    grep -q 'GL renderer:' "$work/log" && ! grep -qE 'GL renderer: .*(llvmpipe|softpipe|swrast)' "$work/log"
}

start
if ! on_gpu && ls /run/host/usr/lib64/libgallium-*.so >/dev/null 2>&1; then
    # The toolbox's Mesa may not know a GPU that the host's does: use that one, only here.
    end_wayfire
    host=/run/host/usr/lib64
    mkdir "$work/mesa"
    ln -s "$host"/libgallium-*.so "$host"/libEGL_mesa.so.0* "$host"/libgbm.so.1* "$work/mesa/"
    printf '{"file_format_version":"1.0.0","ICD":{"library_path":"%s/libEGL_mesa.so.0"}}' "$work/mesa" > "$work/mesa/egl.json"
    export LD_LIBRARY_PATH="$work/mesa" LIBGL_DRIVERS_PATH="$host/dri" GBM_BACKENDS_PATH="$host/gbm" \
        __EGL_VENDOR_LIBRARY_FILENAMES="$work/mesa/egl.json"
    start
fi
if ! on_gpu; then
    echo "bench.sh: Wayfire draws in software here, which says nothing about the GPU" >&2
    exit 1
fi

WAYLAND_DISPLAY=$(basename "$(ls "$XDG_RUNTIME_DIR"/wayland-*[0-9])")
WAYFIRE_SOCKET=$(ls "$XDG_RUNTIME_DIR"/wayfire-*.socket)
DBUS_SESSION_BUS_ADDRESS=$(cat "$work/bus")
export WAYLAND_DISPLAY WAYFIRE_SOCKET DBUS_SESSION_BUS_ADDRESS
if $xwayland; then
    # The only one in this folder, which is the session's own.
    DISPLAY=$(ls /tmp/.X11-unix)
    export DISPLAY=":${DISPLAY#X}"
fi
if [ "${1:-}" = --run ]; then
    shift
    "$@"
    exit
fi
python3 dev/bench/run.py "$shell" "$work" "$shots" "$@"
