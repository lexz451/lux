#!/bin/sh
# Build the packages btrfs-patrol (from its author's release 0.8.0, unchanged)
# and lux-back into .fedora-vm/rpms, in a container that is deleted afterwards.
# Before another release of btrfs-patrol: read what changed, it runs as root.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=${LUX_VM_DIR:-$(dirname "$(dirname "$(dirname "$here")")")/.fedora-vm}/rpms
mkdir -p "$out"
podman run --rm --volume "$here:/src:ro,z" --volume "$out:/out:z" registry.fedoraproject.org/fedora:45 sh -euc '
    version=0.8.0
    sum=6406c79d55cb7bac62a1f18a3eca5ec6620f47100f1533810870118377be5839
    dnf -q install -y rpm-build python3-devel systemd-rpm-macros "dnf5-command(builddep)" >/dev/null
    mkdir -p ~/rpmbuild/SOURCES
    cd ~/rpmbuild/SOURCES
    curl -fsSLO "https://github.com/jccl1706/btrfs-patrol/archive/v$version/btrfs-patrol-$version.tar.gz"
    echo "$sum  btrfs-patrol-$version.tar.gz" | sha256sum --check --quiet
    tar -xOf "btrfs-patrol-$version.tar.gz" "btrfs-patrol-$version/packaging/btrfs-patrol.spec" > ../btrfs-patrol.spec
    build() { rpmbuild --quiet -bb --define "autorelease 1" --define "autochangelog %{nil}" "$1"; }
    # Its build asks for packages in two rounds.
    rpmbuild -br --nodeps --quiet --define "autorelease 1" --define "autochangelog %{nil}" ../btrfs-patrol.spec >/dev/null 2>&1 || :
    dnf -q builddep -y ~/rpmbuild/SRPMS/btrfs-patrol-*.buildreqs.nosrc.rpm ../btrfs-patrol.spec >/dev/null
    build ../btrfs-patrol.spec
    dnf -q install -y ~/rpmbuild/RPMS/noarch/btrfs-patrol-*.rpm >/dev/null
    cp /src/* .
    build lux-back.spec
    rm -f /out/btrfs-patrol-*.rpm /out/lux-back-*.rpm
    cp ~/rpmbuild/RPMS/noarch/btrfs-patrol-"$version"*.rpm ~/rpmbuild/RPMS/noarch/lux-back-*.rpm /out/'
ls -l "$out"
