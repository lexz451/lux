#!/bin/sh
# Build Kiwi Weather with Lux's patches into apps/build/kiwi/prefix. Fedora
# doesn't package it. Runs inside the lux-dev toolbox; never installs to /usr. GPL-3.0-or-later. It finds
# its translations beside itself, so the prefix can be copied anywhere. Nothing
# in it looks for updates: only upstream's AppImage carries the address for that.
#
#   apps/build-kiwi.sh            # build it, if it isn't built
#   apps/build-kiwi.sh --clean    # start over
set -eu
cd "$(dirname "$0")"

KIWI_VERSION=v1.1.1
# What the tag pointed to when it was picked: a moved tag stops the build.
KIWI_COMMIT=565ca08b503d0134477cd2c139fdc542d4982711

if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-dev "$PWD/build-kiwi.sh" "$@"
fi

src=build/kiwi/src
prefix=$PWD/build/kiwi/prefix
# A fresh source whenever the release or a patch changes.
stamp=$(cat build-kiwi.sh patches/kiwi/* kiwi-skel/.config/autostart/* | sha256sum)
if [ "${1:-}" = --clean ] || [ "$(cat build/kiwi/stamp 2>/dev/null)" != "$stamp" ]; then
    rm -rf build/kiwi
    git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$KIWI_VERSION" \
        https://github.com/kem-a/kiwi-weather.git "$src"
    [ "$(git -C "$src" rev-parse HEAD)" = "$KIWI_COMMIT" ] ||
        { echo "build-kiwi.sh: $KIWI_VERSION isn't the commit it was" >&2; exit 1; }
    # Git allows no fuzz: a patch that only nearly fits needs a look.
    git -C "$src" apply "$PWD"/patches/kiwi/*.patch
    # The one text the patches add.
    while read -r lang text; do
        printf '\nmsgid "Updated %%s ago"\nmsgstr "%s"\n' "$text" >> "$src/po/$lang.po"
    done < patches/kiwi/updated-ago.txt
    echo "$stamp" > build/kiwi/stamp
fi

# --locked: the crate versions of the release.
(cd "$src" && CARGO_PROFILE_RELEASE_STRIP=true cargo build --release --locked --quiet)
rm -rf "$prefix"
install -Dm755 "$src/target/release/kiwi-weather" "$prefix/bin/kiwi-weather"
# Its own build puts these only into the AppImage.
for po in "$src"/po/*.po; do
    dir=$prefix/share/locale/$(basename "$po" .po)/LC_MESSAGES
    mkdir -p "$dir"
    msgfmt -o "$dir/kiwi-weather.mo" "$po"
done
id=com.github.KiwiWeather
install -Dm644 "$src/data/$id.desktop" "$prefix/share/applications/$id.desktop"
install -Dm644 "$src/data/$id.metainfo.xml" "$prefix/share/metainfo/$id.metainfo.xml"
mkdir -p "$prefix/share/icons"
cp -r "$src/data/icons/hicolor" "$prefix/share/icons/"
install -Dm644 -t "$prefix/share/licenses/kiwi-weather" "$src/LICENSE" "$src/assets/icons/LICENSE-meteocons"
# Starts it at login, in the background: for /etc/skel, as Penguin Mail's.
mkdir -p "$prefix/share/kiwi-weather"
cp -r kiwi-skel "$prefix/share/kiwi-weather/skel"
echo "built: $prefix/bin/kiwi-weather"
