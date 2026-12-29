#!/bin/sh
# Make the symbols of the icon theme, into theme/build/icons/Tiles (theme/README.md).
# After building the shell, whose lux-tiles does it, and after apps/build-icons.sh.
#
#   theme/build-symbols.sh                        # with the debug build
#   theme/build-symbols.sh shell/target/release   # with another
set -eu
cd "$(dirname "$0")/.."
if [ ! -e /run/.toolboxenv ] && [ -z "${CI:-}" ]; then
    exec toolbox run -c lux-dev "$PWD/theme/build-symbols.sh" "$@"
fi
# MoreWaita's colored icons go with them, if it's there.
base=apps/build/prefix/share/icons/MoreWaita
[ -e "$base/index.theme" ] || base=
"${1:-shell/target/debug}/lux-tiles" symbols theme/icons theme/build/icons/Tiles ${base:+"$base"}
