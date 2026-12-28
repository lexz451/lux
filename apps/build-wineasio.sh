#!/bin/sh
# Build WineASIO, which gives music programs for Windows PipeWire's short way to the
# sound card, into apps/build/wine: Fedora has no package, and the COPR's crashes the
# program when the buffer size or rate changes (patches/wineasio/). Wine finds it there
# through WINEDLLPATH (session/lux-amplitube). Runs inside the lux-dev toolbox; never
# installs to /usr. LGPL-2.1.
#
#   apps/build-wineasio.sh            # build it, if it isn't built
#   apps/build-wineasio.sh --clean    # start over (after changing the version)
#
# It needs, in lux-dev: sudo dnf install --setopt=install_weak_deps=False wine-devel
set -eu
cd "$(dirname "$0")"

WINEASIO_COMMIT=b5e668103ad13e6f51f4118ed7090592213e5ca2

if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-dev "$PWD/build-wineasio.sh" "$@"
fi

wine=$PWD/build/wine
src=build/src/wineasio
[ "${1:-}" = --clean ] && rm -rf "$src"
# A fresh source whenever the commit or a patch changes.
stamp=$(cat build-wineasio.sh patches/wineasio/*.patch | sha256sum)
if [ "$(cat "$src/.lux-stamp" 2>/dev/null)" != "$stamp" ]; then
    rm -rf "$src"
    git -c init.defaultBranch=main init --quiet "$src"
    git -C "$src" fetch --quiet --depth 1 https://github.com/wineasio/wineasio.git "$WINEASIO_COMMIT"
    git -C "$src" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
    # Git allows no fuzz: a patch that only nearly fits needs a look.
    git -C "$src" apply "$PWD"/patches/wineasio/*.patch
    # A name of its own: Wine looks in WINEDLLPATH last, and would take the COPR's.
    sed -i 's/"wineasio64\.dll"/"wineasio-lux.dll"/' "$src/regsvr.c"
    mv "$src/wineasio.dll.spec" "$src/wineasio-lux.dll.spec"
    sed -i 's/wineasio\.dll\.spec/wineasio-lux.dll.spec/' "$src/Makefile.mk"
    echo "$stamp" > "$src/.lux-stamp"
fi

make -C "$src" --silent 64 wineasio_dll_MODULE=wineasio-lux.dll
install -Dm755 "$src/build64/wineasio-lux.dll" "$wine/x86_64-windows/wineasio-lux.dll"
install -Dm755 "$src/build64/wineasio-lux.dll.so" "$wine/x86_64-unix/wineasio-lux.dll.so"
install -Dm644 "$src/COPYING.LIB" "$wine/COPYING.LIB"
echo "built: $wine"
