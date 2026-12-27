# Part of image/vm.sh and image/fedora/vm.sh, from the repo root: put the apps
# and Google Drive in Files (apps/README.md, apps/google-drive.md), as built on this
# computer, into the running VM, without a new image or disk. An image's /usr can't be
# changed, so there they go into a layer over it that is gone after a restart; on
# regular Fedora they stay.
# shellcheck shell=sh disable=SC2154
add_apps() {
    running || die "the VM isn't running"
    set --
    for app in din/usr/usr kiwi/prefix penguin/prefix google-drive/out/usr; do
        [ -d "apps/build/$app" ] || die "no apps/build/$app: build it first (apps/README.md)"
        set -- "$@" -C "$PWD/apps/build/$app" .
    done
    wait_ssh
    vm_ssh 'cat > /tmp/lux-apps' < image/stage/lux-image-apps
    tar -c --owner=root --group=root "$@" | vm_ssh 'cat > /tmp/lux-apps.tar'
    # sudo reads the password from here.
    vm_ssh 'sudo -S -p "" sh -euc "
        [ -w /usr ] || bootc usr-overlay
        command -v tar > /dev/null || dnf install -y tar
        tar -x -f /tmp/lux-apps.tar -C /usr --no-overwrite-dir
        tar -t -f /tmp/lux-apps.tar | sed s,^,/usr/, | xargs -d \"\\n\" restorecon
        /usr/lib/lux-gvfs/run --check
        sh /tmp/lux-apps" &&
        cp -r --update=none /etc/skel/. ~ && rm /tmp/lux-apps*' < "$dir/password"
    echo "the apps are in: log out and in again"
}
