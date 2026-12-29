#!/bin/sh
# Make Lux's RPM packages for regular Fedora, in image/fedora/build/rpms, with
# rootless podman. Nothing is installed on the host and nothing is published.
#
#   image/fedora/build-rpms.sh               # build everything from source first
#   image/fedora/build-rpms.sh --from-image  # take the finished programs out of the image
#
# From source is what the image does: the same three stages of
# image/Containerfile. It takes about 10 minutes and, until each stage is done, up to
# 3 GB.
#
# --from-image is for trying out the packages. LUX_IMAGE is that image
# (localhost/lux:latest), and LUX_SETTINGS what settings/build.sh --usr made
# (settings/build/usr). Scripts, units and styles always come from this checkout.
set -eu
cd "$(dirname "$0")/../.."

FEDORA=45
from_image=
case "${1:-}" in
"") ;;
--from-image) from_image=1 ;;
*) echo "usage: image/fedora/build-rpms.sh [--from-image]" >&2; exit 2 ;;
esac

die() { echo "build-rpms.sh: $*" >&2; exit 1; }

out=image/fedora/build
src=$out/lux-desktop
rm -rf "$out"
mkdir -p "$src/built" "$out/rpms"

# This checkout's files, without what git ignores.
git ls-files -z --cached --others --exclude-standard image session theme shell/assets |
    tar --null -T - -c | tar -x -C "$src"
mkdir -p "$src/shell/target/release" "$src/apps/build"

# A container that never runs, only to copy files out of.
container=
trap '[ -z "$container" ] || podman rm "$container" > /dev/null' EXIT
open() { container=$(podman create --pull=never "$1" true); }
get() { podman cp "$container:$1" "$2"; }
close() { podman rm "$container" > /dev/null; container=; }

if [ -n "$from_image" ]; then
    settings=${LUX_SETTINGS:-settings/build/usr}
    [ -e "$settings/usr/bin/lux-settings" ] || die "no settings app in $settings: settings/build.sh --usr makes it"
    cp -a "$settings" "$src/built/settings"
    open "${LUX_IMAGE:-localhost/lux:latest}"
    get /usr/lib/lux-compositor "$src/built/"
    for program in shell dock notifications capture bridge greeter polkit locker weather events welcome; do
        get "/usr/bin/lux-$program" "$src/shell/target/release/"
    done
    for file in bin/satty share/applications/satty.desktop share/licenses/satty/LICENSE \
        share/icons/hicolor/scalable/apps/satty.svg bin/lux-gtklock share/licenses/lux-gtklock/LICENSE \
        lib/lux-vicinae/vicinae lib/lux-vicinae/vicinae-server share/licenses/lux-vicinae/LICENSE; do
        mkdir -p "$src/apps/build/prefix/$(dirname "$file")"
        get "/usr/$file" "$src/apps/build/prefix/$file"
    done
    close
else
    # As image/build.sh: half of the processors.
    cpus=$(($(nproc) / 2))
    [ "$cpus" -ge 1 ] || cpus=1
    # One after the other, each deleted once its programs are copied.
    build() {
        stage=localhost/lux-build-$1
        taskset -c "0-$((cpus - 1))" nice \
            podman build --target "$1" --tag "$stage" --file image/Containerfile .
        open "$stage"
    }
    tidy() { close; podman rmi "$stage" > /dev/null; }

    build compositor
    get /usr/lib/lux-compositor "$src/built/"
    tidy
    build shell
    for program in shell dock notifications capture bridge greeter polkit locker weather events welcome; do
        get "/lux/shell/target/release/lux-$program" "$src/shell/target/release/"
    done
    get /lux/apps/build/prefix "$src/apps/build/"
    tidy
    build vicinae
    get /lux/apps/build/prefix/. "$src/apps/build/prefix/"
    tidy
    build settings
    get /lux/settings/build/usr "$src/built/settings"
    tidy
fi

# What each package needs, from the image's list and how packages sorts it.
awk -v out="$out" '
    /^#/ || !NF { next }
    FNR == NR { how[$1] = $2; as[$1] = $3 ? $3 : $1; next }
    !($1 in how) { print "Requires: " $1 > (out "/requires-desktop"); next }
    { done[$1] = 1 }
    how[$1] == "weak" { print "Recommends: " as[$1] > (out "/requires-desktop"); next }
    how[$1] == "login" || how[$1] == "settings" { print "Requires: " as[$1] > (out "/requires-" how[$1]); next }
    { print "unknown word for " $1 ": " how[$1] > "/dev/stderr"; bad = 1 }
    END {
        for (name in how) if (!(name in done)) { print name " is not in image/packages" > "/dev/stderr"; bad = 1 }
        exit bad
    }' image/fedora/packages image/packages || die "fix image/fedora/packages"

# 0.1.0^20261225093000.g66c69f8: newer than the one from any commit before.
version=$(sed -n '0,/^version = "\(.*\)"/s//\1/p' shell/Cargo.toml)
commit=$(git log -1 --date=format:%Y%m%d%H%M%S --format=%cd.g%h)
satty=$(sed -n 's/^SATTY_VERSION=v//p' apps/build-satty.sh)

tar -C "$out" -cf "$out/lux-desktop.tar" lux-desktop
cp image/fedora/lux-desktop.spec "$out/"
rm -rf "$src"

podman run --rm --security-opt label=disable --tmpfs /root/rpmbuild --tmpfs /var/cache/libdnf5 \
    -v "$PWD/$out:/work" "registry.fedoraproject.org/fedora:$FEDORA" sh -euxc '
    dnf install -y --setopt=install_weak_deps=False \
        rpm-build systemd-rpm-macros python3 pango fontconfig \
        vercel-geist-vf-fonts vercel-geist-mono-vf-fonts plymouth-theme-spinner
    rpmbuild -bb --define "_sourcedir /work" --define "_rpmdir /work/rpms" \
        --define "_build_name_fmt %%{NAME}-%%{VERSION}-%%{RELEASE}.%%{ARCH}.rpm" \
        --define "lux_version $1" --define "satty_version $2" /work/lux-desktop.spec
    ' sh "$version^$commit" "$satty" > "$out/log" 2>&1 || { tail -40 "$out/log" >&2; die "see $out/log"; }
rm "$out/lux-desktop.tar"
ls -sh "$out/rpms"
