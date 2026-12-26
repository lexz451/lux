#!/bin/sh
# Turn the Lux image (image/build.sh) into a disk and start it in a virtual
# machine. Everything runs as you, without root: podman, QEMU with KVM, and
# bcvk, which installs the image to a disk from inside a small VM of its own.
# bcvk is downloaded from Fedora, not installed.
#
#   image/vm.sh               start it in a window, making the disk if needed
#   image/vm.sh disk          make the disk again from the current image
#   image/vm.sh headless      start it without a window, in the background
#   image/vm.sh ssh ...       a shell, or a command, in it as the user "test"
#   image/vm.sh monitor CMD   a command for QEMU's monitor, for example
#                             "screendump /tmp/lux.png -f png" or "sendkey ret"
#   image/vm.sh preview-apps  put the three preview apps (apps/README.md), as built
#                             on this computer, into it until it restarts
#   image/vm.sh stop          shut it down
#
# The user "test" gets the password in .image-vm/password, made up on the first
# run. Change the file and make the disk again for another one. All of
# .image-vm/ is ignored by git and can be deleted.
set -eu
cd "$(dirname "$0")/.."

image=${LUX_IMAGE:-localhost/lux:latest}
dir=$PWD/.image-vm
disk=$dir/disk.qcow2
socket=$dir/monitor.sock
pidfile=$dir/qemu.pid
ssh_port=${LUX_VM_SSH_PORT:-2223} # dev/vm.sh has 2222
memory=${LUX_VM_MEMORY:-6144}
cpus=${LUX_VM_CPUS:-6}

die() { echo "image/vm.sh: $*" >&2; exit 1; }

running() { [ -s "$pidfile" ] && kill -0 "$(cat "$pidfile")" 2>/dev/null; }

# From Fedora's repository, in a container; dnf checks where it comes from and
# rpmkeys that it's signed with Fedora's key.
get_bcvk() {
    [ -x "$dir/bin/bcvk" ] && return
    echo "downloading bcvk"
    mkdir -p "$dir/bin"
    podman run --rm --volume "$dir/bin:/out:Z" registry.fedoraproject.org/fedora:45 sh -euc '
        cd /tmp
        dnf -q download --arch "$(uname -m)" bcvk
        rpmkeys --checksig --define "_pkgverify_level signature" bcvk-*.rpm
        rpm2archive -n bcvk-*.rpm | tar -x ./usr/bin/bcvk
        cp usr/bin/bcvk /out/'
}

# QEMU with what every start has in common.
qemu() {
    case $(uname -m) in
    x86_64)
        machine=q35 display=virtio-vga
        code=/usr/share/edk2/ovmf/OVMF_CODE.fd vars=/usr/share/edk2/ovmf/OVMF_VARS.fd
        ;;
    aarch64)
        machine=virt display=virtio-gpu-pci
        code=/usr/share/edk2/aarch64/QEMU_EFI-pflash.raw vars=/usr/share/edk2/aarch64/QEMU_EFI-qemuvars-pflash.raw
        ;;
    *) die "no settings for $(uname -m) yet" ;;
    esac
    [ -e "$dir/efivars" ] || install -m 600 "$vars" "$dir/efivars"
    "qemu-system-$(uname -m)" -name lux-image -pidfile "$pidfile" \
        -machine "$machine" -accel kvm -cpu host -smp "$cpus" -m "$memory" \
        -drive "if=pflash,format=raw,readonly=on,file=$code" \
        -drive "if=pflash,format=raw,file=$dir/efivars" \
        -drive "if=virtio,format=qcow2,discard=unmap,file=$disk" \
        -netdev "user,id=net0,hostfwd=tcp:127.0.0.1:$ssh_port-:22" \
        -device virtio-net-pci,netdev=net0 \
        -device "$display,xres=1280,yres=800" \
        -device qemu-xhci -device usb-kbd -device usb-tablet \
        -device virtio-rng-pci \
        -monitor "unix:$socket,server=on,wait=off" -serial "file:$dir/console.log" "$@"
}

make_disk() {
    running && die "the VM is running: image/vm.sh stop first"
    podman image exists "$image" || die "no image yet: image/build.sh"
    mkdir -p "$dir"
    get_bcvk
    if [ ! -s "$dir/password" ]; then
        (umask 077 && head -c 10 /dev/urandom | base32 | tr '[:upper:]' '[:lower:]' > "$dir/password")
    fi
    [ -e "$dir/id_ed25519" ] || ssh-keygen -q -t ed25519 -N '' -C lux-image-vm -f "$dir/id_ed25519"

    echo "installing the image to a disk"
    rm -f "$disk" "$dir/new.qcow2" "$dir/efivars"
    # Btrfs, as Fedora's desktops have. The file only takes the space it uses.
    "$dir/bin/bcvk" to-disk --format qcow2 --disk-size 30G --filesystem btrfs \
        --vcpus "$cpus" --memory 4G "$image" "$dir/new.qcow2"

    echo "first start: adding the user \"test\""
    first_boot
    mv "$dir/new.qcow2" "$disk"
    echo "made $disk; log in as \"test\" with the password in $dir/password"
}

# Start the new disk once with a unit that adds the user, lets it in by SSH and
# turns the VM off. QEMU hands it over as systemd credentials (systemd.io/CREDENTIALS),
# so neither the image nor its layers ever have a password or key.
first_boot() {
    credentials=$dir/credentials
    [ -d "$credentials" ] || mkdir -m 700 "$credentials"
    printf 'io.systemd.credential:lux-vm.password=%s' "$(cat "$dir/password")" > "$credentials/password"
    printf 'io.systemd.credential:lux-vm.key=%s' "$(cat "$dir/id_ed25519.pub")" > "$credentials/key"
    printf 'io.systemd.credential.binary:systemd.extra-unit.lux-vm-user.service=%s' "$(base64 -w0 <<'UNIT'
[Unit]
Description=Add the test user of image/vm.sh
After=systemd-user-sessions.service sshd-keygen.target
[Service]
Type=oneshot
ImportCredential=lux-vm.*
StandardOutput=journal+console
ExecStart=useradd --create-home --groups wheel --comment "Lux Test" test
ExecStart=sh -c 'printf "test:%%s\\n" "$(cat "$CREDENTIALS_DIRECTORY/lux-vm.password")" | chpasswd'
ExecStart=install -d -m 700 -o test -g test /home/test/.ssh
ExecStart=install -m 600 -o test -g test ${CREDENTIALS_DIRECTORY}/lux-vm.key /home/test/.ssh/authorized_keys
ExecStart=restorecon -R /home/test
ExecStart=systemctl enable sshd.service
ExecStart=touch /var/lib/lux-vm-ready
ExecStopPost=systemctl poweroff --no-block
UNIT
)" > "$credentials/unit"
    printf 'io.systemd.credential.binary:systemd.unit-dropin.multi-user.target=%s' \
        "$(printf '[Unit]\nWants=lux-vm-user.service\n' | base64 -w0)" > "$credentials/dropin"
    timeout 300 image/vm.sh --first-boot || die "the first start failed: see $dir/console.log"
    rm -r "$credentials"
}

wait_ssh() {
    tries=0
    until vm_ssh true 2>/dev/null; do
        tries=$((tries + 1))
        [ "$tries" -lt 60 ] || die "the VM doesn't answer: see $dir/console.log"
        sleep 1
    done
}

vm_ssh() {
    ssh -i "$dir/id_ed25519" -p "$ssh_port" -o UserKnownHostsFile=/dev/null \
        -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=5 test@127.0.0.1 "$@"
}

# Without a new image or disk. An installed system's /usr can't be changed, so they
# go into a layer over it that is gone after a restart.
preview_apps() {
    running || die "the VM isn't running"
    for app in din/usr/usr kiwi/prefix penguin/prefix; do
        [ -d "apps/build/$app" ] || die "no apps/build/$app: build it first (apps/README.md)"
        set -- "$@" -C "$PWD/apps/build/$app" .
    done
    wait_ssh
    vm_ssh 'cat > /tmp/preview-apps' < image/stage/lux-image-preview-apps
    tar -c --owner=root --group=root "$@" | vm_ssh 'cat > /tmp/preview-apps.tar'
    # sudo reads the password from here.
    vm_ssh 'sudo -S -p "" sh -euc "
        [ -w /usr ] || bootc usr-overlay
        tar -x -f /tmp/preview-apps.tar -C /usr
        sh /tmp/preview-apps" &&
        cp -r --update=none /etc/skel/. ~ && rm /tmp/preview-apps*' < "$dir/password"
    echo "the preview apps are in: log out and in again"
}

monitor() {
    running || die "the VM isn't running"
    # QEMU's own prompt and echo stay in the output. Python, since not every
    # computer has a tool for Unix sockets.
    python3 - "$socket" "$1" <<'PYTHON'
import socket, sys
monitor = socket.socket(socket.AF_UNIX)
monitor.connect(sys.argv[1])
def answer():
    text = b""
    while not text.endswith(b"(qemu) "):
        data = monitor.recv(4096)
        if not data:
            break
        text += data
    return text.decode(errors="replace")
answer()
monitor.sendall(sys.argv[2].encode() + b"\n")
lines = answer().splitlines()[1:-1]
if lines:
    print("\n".join(lines))
PYTHON
}

case "${1:-}" in
"" | headless)
    running && die "the VM is already running"
    [ -e "$disk" ] || make_disk
    if [ "${1:-}" = headless ]; then
        # A sound card that nothing is heard from.
        qemu -display none -daemonize -audiodev none,id=audio0 \
            -device virtio-sound-pci,audiodev=audio0
        wait_ssh
        echo "running; image/vm.sh ssh for a shell in it"
    else
        echo "log in as \"test\" with the password in $dir/password"
        qemu -display gtk,gl=off,zoom-to-fit=off -audiodev pipewire,id=audio0 \
            -device virtio-sound-pci,audiodev=audio0
    fi
    ;;
disk) make_disk ;;
--first-boot)
    disk=$dir/new.qcow2
    qemu -display none -no-reboot -smbios "type=11,path=$dir/credentials/password" \
        -smbios "type=11,path=$dir/credentials/key" -smbios "type=11,path=$dir/credentials/unit" \
        -smbios "type=11,path=$dir/credentials/dropin"
    ;;
ssh) shift; vm_ssh "$@" ;;
preview-apps) preview_apps ;;
monitor) monitor "${2:?a command for the monitor}" ;;
stop)
    running || die "the VM isn't running"
    monitor system_powerdown
    ;;
*) sed -n '7,16s/^# \{0,1\}//p' "$0" >&2; exit 2 ;;
esac
