#!/bin/sh
# Build Google Drive for Files, into apps/build/google-drive/out: gvfs's backend from
# a merge request GNOME hasn't taken yet, gvfs's folder for other programs, which says
# when a file could not be saved, and GNOME Online Accounts' library with Google's
# "Files" switch, which Fedora leaves out. Off until the user turns it on: google-drive.md.
# Runs inside the lux-settings toolbox, which has all it needs but rest-devel; never
# installs to /usr. Both are LGPL-2.0-or-later, with the patches in
# patches/google-drive and patches/goa. The rest of both stays Fedora's.
#
# Never run it in your own session: it would find your own Google account. It runs from
# /usr on the image, or for the luxdev user. The tests bring a container
# (tests/google-drive).
#
#   apps/build-google-drive.sh            # build it, if it isn't built
#   apps/build-google-drive.sh --luxdev   # for luxdev's home, into build/google-drive/luxdev
#   apps/build-google-drive.sh --fetch    # only download, to build without a network
#   apps/build-google-drive.sh --source   # only download, and see if every patch fits
#   apps/build-google-drive.sh --clean    # start over
#
# For the tests: PATCHES is another folder of patches for the backend, SANITIZE=1
# builds it with checks for memory errors, and BUILD is where that goes.
set -eu
cd "$(dirname "$0")"

# Both the releases Fedora 45 ships. With others, google-drive/run leaves all this out.
GVFS_VERSION=1.62.0
GVFS_SHA256=dd8e6c255fd3bed5eeb190b59027c88b38e63c1be0932ddce9cfeb48f3c43d0f
GOA_VERSION=3.58.1
GOA_SHA256=9ec1900cc51409c2067c07c828c10be06fe3bf68d2999bb72d7d5ed325ed9bbc
# gitlab.gnome.org/GNOME/gvfs, merge request 323, as it was on 2026-12-25. The name
# of a commit is its checksum.
BACKEND_COMMIT=1109c5344424506e27434ffcf6bc1a527e08e606

if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-settings "$PWD/build-google-drive.sh" "$@"
fi

downloads=$PWD/build/google-drive/downloads
patches=${PATCHES:-$PWD/patches/google-drive}
build=${BUILD:-$PWD/build/google-drive}
# Where it will run from is written into the programs.
if [ "${1:-}" = --luxdev ]; then
    build=$build/luxdev base=/home/luxdev/.local
    services=$base/share/dbus-1/services units=$base/share/systemd/user
else
    # D-Bus looks here before Fedora's own.
    base=/usr services=/usr/local/share/dbus-1/services units=/usr/lib/systemd/user
fi
prefix=$base/lib/lux-gvfs

[ "${1:-}" = --clean ] && rm -rf "$build"
mkdir -p "$downloads" "$build"

# fetch NAME VERSION SHA256
fetch() {
    [ -e "$downloads/$1-$2.tar.xz" ] && return
    curl -fsSL -o "$downloads/part" "https://download.gnome.org/sources/$1/${2%.*}/$1-$2.tar.xz"
    echo "$3  $downloads/part" | sha256sum --check --quiet
    mv "$downloads/part" "$downloads/$1-$2.tar.xz"
}
fetch gvfs "$GVFS_VERSION" "$GVFS_SHA256"
fetch gnome-online-accounts "$GOA_VERSION" "$GOA_SHA256"
branch=$downloads/gvfs-branch
if [ "$(git -C "$branch" rev-parse --verify --quiet HEAD 2>/dev/null)" != "$BACKEND_COMMIT" ]; then
    rm -rf "$branch"
    git init --quiet "$branch"
    git -C "$branch" fetch --quiet --depth 1 https://gitlab.gnome.org/GNOME/gvfs.git "$BACKEND_COMMIT"
    git -C "$branch" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
fi
[ "${1:-}" = --fetch ] && exit

# A fresh start whenever a release or a patch changes.
stamp=$(cat build-google-drive.sh google-drive/* "$patches"/*.patch patches/goa/*.patch | sha256sum)${SANITIZE:-}
[ "$(cat "$build/stamp" 2>/dev/null)" = "$stamp" ] && { echo "built: $build/out"; exit; }
rm -rf "$build/gvfs" "$build/goa" "$build/dest" "$build/out" "$build/stamp"

# unpack NAME VERSION FOLDER
unpack() {
    mkdir "$3"
    tar --no-same-owner -xf "$downloads/$1-$2.tar.xz" -C "$3" --strip-components=1
}
# apply FOLDER PATCH...
apply() {
    folder=$1; shift
    for patch; do
        # No fuzz: a patch that only nearly fits needs a look.
        patch -d "$folder" -p1 --quiet --fuzz=0 < "$patch"
    done
}

unpack gvfs "$GVFS_VERSION" "$build/gvfs"
for f in gvfsbackendgoogle.c gvfsgooglefile.c gvfsgooglefile.h gvfsgoogleservice.c \
    gvfsgoogleservice.h org.gnome.system.googledrive.gschema.xml; do
    cp "$branch/daemon/$f" "$build/gvfs/daemon/"
done
apply "$build/gvfs" "$patches"/*.patch
unpack gnome-online-accounts "$GOA_VERSION" "$build/goa"
apply "$build/goa" patches/goa/*.patch
[ "${1:-}" = --source ] && exit

# As Fedora builds its packages; its compiler doesn't do this by itself.
[ -n "${SANITIZE:-}" ] || {
    export CFLAGS="-D_FORTIFY_SOURCE=3 -fstack-protector-strong -fstack-clash-protection"
    export LDFLAGS="-Wl,-z,relro,-z,now"
}

# --- gvfs: two programs and the two libraries they were built with ---------------
set -- --buildtype=release --strip -Db_pie=true
[ -z "${SANITIZE:-}" ] || set -- --buildtype=debugoptimized -Db_sanitize=address,undefined -Db_lundef=false
# All else of gvfs is off.
meson setup "$build/gvfs/meson" "$build/gvfs" --prefix="$prefix" --libdir=lib "$@" \
    -Dsystemduserunitdir=no -Dtmpfilesdir=no -Dprivileged_group=wheel \
    -Dgoa=true -Dgoogle=true \
    -Dadmin=false -Dafc=false -Dafp=false -Darchive=false -Dcdda=false -Ddnssd=false \
    -Dgphoto2=false -Dhttp=false -Dmtp=false -Dnfs=false -Donedrive=false -Dsftp=false \
    -Dsmb=false -Dudisks2=false -Dbluray=false -Dfuse=true -Dgcr=false -Dgcrypt=false \
    -Dgudev=false -Dkeyring=false -Dlogind=false -Dlibusb=false -Dwsdd=false > "$build/gvfs.log"
DESTDIR=$build/dest meson install -C "$build/gvfs/meson" --quiet >> "$build/gvfs.log"
out=$build/out
for f in libexec/gvfsd-google libexec/gvfsd-fuse lib/gvfs/libgvfsdaemon.so lib/gvfs/libgvfscommon.so; do
    install -D -m 755 "$build/dest$prefix/$f" "$out$prefix/$f"
done
sed "s|@libexecdir@|$prefix/libexec|" "$build/gvfs/daemon/google.mount.in" > "$out$prefix/google.mount"
install -D -m 644 -t "$out$prefix/schemas" "$build/gvfs/daemon/org.gnome.system.googledrive.gschema.xml"
glib-compile-schemas "$out$prefix/schemas"
install -D -m 644 -t "$out$base/share/licenses/lux-gvfs" "$build/gvfs/COPYING"

# --- GNOME Online Accounts: only the library with the providers differs ---------
# Fedora's options, plus google_files.
meson setup "$build/goa/meson" "$build/goa" --prefix=/usr --libdir=lib64 --buildtype=release --strip -Db_pie=true \
    -Dfedora=true -Dgoogle_files=true \
    -Ddocumentation=false -Dman=false -Dintrospection=false -Dvapi=false > "$build/goa.log"
DESTDIR=$build/dest meson install -C "$build/goa/meson" --quiet >> "$build/goa.log"
install -D -m 755 "$build/dest/usr/lib64/libgoa-backend-1.0.so.2.0.0" "$out$base/lib/lux-goa/libgoa-backend-1.0.so.2"
install -D -m 644 -t "$out$base/share/licenses/lux-goa" "$build/goa/COPYING"

# --- How they are found: beside Fedora's files, none of which is replaced --------
sed "s/@GVFS_VERSION@/$GVFS_VERSION/; s/@GOA_VERSION@/$GOA_VERSION/" google-drive/run > "$build/run"
install -D -m 755 "$build/run" "$out$prefix/run"
for file in "gvfs-daemon.conf $units/gvfs-daemon.service.d/lux-gvfs.conf" \
    "org.gnome.OnlineAccounts.service $services/org.gnome.OnlineAccounts.service"; do
    to=$out${file#* }
    mkdir -p "${to%/*}"
    sed "s|=/usr/lib/lux-gvfs/|=$prefix/|" "google-drive/${file%% *}" > "$to"
done

rm -rf "$build/dest"
echo "$stamp" > "$build/stamp"
echo "built: $out"
