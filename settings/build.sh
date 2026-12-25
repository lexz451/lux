#!/bin/sh
# Build Lux's settings app: GNOME Settings at the release pinned below, with
# the patches in patches/ and Lux's own pages (pages/, Rust) linked in. Runs in
# a toolbox of its own, lux-settings (README.md has its packages), and never
# installs to /usr.
#
#   settings/build.sh             # into settings/build/prefix
#   settings/build.sh --luxdev    # for the luxdev user, into settings/build/luxdev
#   settings/build.sh --usr       # for /usr on the image, into settings/build/usr
#   settings/build.sh --source    # only fetch, patch and check the source
#   settings/build.sh --clean     # start over
set -eu
cd "$(dirname "$0")"

VERSION=51.2.1
SHA256=6dab67eab50ec842ae55c797b180b853b8a8d3f0292cf4325a081fbb5b75ffc1

# CI runs --source in a Fedora container instead.
if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-settings "$PWD/build.sh" "$@"
fi

target=${1:-}
case "$target" in
"" | --luxdev | --usr | --source | --clean) ;;
*) echo "usage: settings/build.sh [--luxdev | --usr | --source | --clean]" >&2; exit 2 ;;
esac
[ "$target" = --clean ] && rm -rf build
mkdir -p build

tarball=build/gnome-control-center-$VERSION.tar.xz
if [ ! -e "$tarball" ]; then
    curl -fsSL -o "$tarball.part" \
        "https://download.gnome.org/sources/gnome-control-center/${VERSION%%.*}/gnome-control-center-$VERSION.tar.xz"
    echo "$SHA256  $tarball.part" | sha256sum --check --quiet
    mv "$tarball.part" "$tarball"
fi

# A fresh source whenever the release or a patch changes.
src=build/src
stamp=$(cat build.sh patches/*.patch | sha256sum)
if [ "$(cat "$src/.lux-stamp" 2>/dev/null)" != "$stamp" ]; then
    rm -rf "$src"
    mkdir "$src"
    tar -xf "$tarball" -C "$src" --strip-components=1
    for patch in patches/*.patch; do
        # No fuzz: a patch that only nearly fits needs a look.
        patch -d "$src" -p1 --quiet --fuzz=0 < "$patch"
    done
    # What lux-hidden.c hides must exist, or the option is back in sight.
    sed -n 's/^    { "\([a-z-]*\)", "\(group:\)\{0,1\}\([a-z_]*\)" },$/\1 \3/p' "$src/shell/lux-hidden.c" |
        while read -r page name; do
            dir=$src/panels/$page
            [ -d "$dir" ] || dir=$src/panels/system/$page
            grep -rqw --include='*.blp' "$name {" "$dir" ||
                { echo "build.sh: no $name in the $page page: fix shell/lux-hidden.c" >&2; exit 1; }
        done
    echo "$stamp" > "$src/.lux-stamp"
fi
[ "$target" = --source ] && exit

cargo build --quiet --release --locked --manifest-path pages/Cargo.toml --target-dir build/pages
# Where the third patch looks for it.
install -D -m 644 build/pages/release/liblux_settings_pages.a "$src/lux-pages/liblux_settings_pages.a"

# The prefix is compiled in, so luxdev's copy and the image's are builds of
# their own.
if [ "$target" = --luxdev ]; then
    build=build/meson-luxdev prefix=/home/luxdev/.local
    export DESTDIR="$PWD/build/luxdev"
    rm -rf "$DESTDIR"
elif [ "$target" = --usr ]; then
    build=build/meson-usr prefix=/usr
    export DESTDIR="$PWD/build/usr"
    rm -rf "$DESTDIR"
else
    build=build/meson prefix=$PWD/build/prefix
    export DESTDIR=
fi
# The linker drops what the pages leave unused of the Rust libraries.
export LDFLAGS="-Wl,--gc-sections"
# Again over an older build, in case the options changed.
[ -d "$build" ] && set -- --reconfigure || set --
meson setup "$@" "$build" "$src" --prefix="$prefix" --buildtype=release \
    -Dtests=false -Dsnap=false -Dibus=true \
    -Ddistributor_logo=/usr/share/pixmaps/fedora_logo_med.png \
    -Ddark_mode_distributor_logo=/usr/share/pixmaps/fedora_whitelogo_med.png
meson install -C "$build" --quiet --strip

# Lux's pages: how the sidebar and search show them.
share=$DESTDIR$prefix/share
install -m 644 pages/data/*.desktop "$share/lux-settings/pages/"
install -m 644 pages/data/*.svg "$share/lux-settings/icons/hicolor/scalable/apps/"
# Names search doesn't know, after GNOME's words in every language.
sed -i '/^Keywords/s/$/Email;Microsoft;Outlook;Exchange;Apple;iCloud;Nextcloud;WebDAV;/' \
    "$share/lux-settings/pages/gnome-online-accounts-panel.desktop"
# Lux's wallpapers, for the Appearance page.
install -D -m 644 ../shell/assets/wallpaper.jpg "$share/lux-settings/backgrounds/wallpaper.jpg"
install -m 644 pages/data/backgrounds/*.jpg "$share/lux-settings/backgrounds/"
mkdir -p "$share/gnome-background-properties"
sed "s|@FOLDER@|$prefix/share/lux-settings/backgrounds|" pages/data/wallpapers.xml \
    > "$share/gnome-background-properties/lux.xml"
# Apps open the accounts page by names of GNOME Settings: on D-Bus
# (patches/0012), or by its desktop file. Only on the image, which doesn't have
# it. Not at the paths of its package: rpm-ostree adds no package that has a file of
# the image with other contents. When both are there, D-Bus takes the package's.
if [ "$target" = --usr ]; then
    services=lux-settings/dbus-1/services
    mkdir -p "$share/$services" "$share/dbus-1/session.d" "$share/applications/gnome"
    sed 's/^Name=.*/Name=org.gnome.Settings/' \
        "$share/dbus-1/services/io.github.lexz451.Lux.Settings.service" \
        > "$share/$services/org.gnome.Settings.service"
    echo "<busconfig><servicedir>$prefix/share/$services</servicedir></busconfig>" \
        > "$share/dbus-1/session.d/lux-settings.conf"
    # A folder counts as the start of the name: gnome-online-accounts-panel.desktop.
    sed 's/^Exec=.*/Exec=lux-settings online-accounts/' \
        "$share/lux-settings/pages/gnome-online-accounts-panel.desktop" \
        > "$share/applications/gnome/online-accounts-panel.desktop"
fi
glib-compile-schemas "$share/glib-2.0/schemas"
echo "built: $DESTDIR$prefix/bin/lux-settings"
