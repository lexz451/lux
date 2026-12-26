#!/bin/sh
# Regular Fedora 45 in a virtual machine, put there by Fedora's own installer
# with kickstart.cfg. Everything runs as you, without root: QEMU with KVM.
#
#   image/fedora/vm.sh              start it in a window
#   image/fedora/vm.sh headless     start it without a window, in the background
#   image/fedora/vm.sh install      install Fedora again, on an empty disk
#   image/fedora/vm.sh packages     put btrfs-patrol and lux-back into the running system
#                                   (build them first: image/fedora/lux-back/build.sh)
#   image/fedora/vm.sh lux          put Lux's packages into it and restart into Lux
#                                   (build them first: image/fedora/build-rpms.sh)
#   image/fedora/vm.sh preview-apps put the preview apps and Google Drive into it, on top of Lux
#                                   (build them first: apps/README.md)
#   image/fedora/vm.sh ssh ...      a shell, or a command, in it as the user "test"
#   image/fedora/vm.sh copy F... TO copy files into it
#   image/fedora/vm.sh wait         wait until it answers
#   image/fedora/vm.sh monitor CMD  a command for QEMU's monitor, for example
#                                   "screendump /tmp/lux.png -f png" or "sendkey ret"
#   image/fedora/vm.sh stop         shut it down
#   image/fedora/vm.sh cut          cut its power
#   image/fedora/vm.sh save NAME    keep the disk as it is now under a name (while it's off)
#   image/fedora/vm.sh reset NAME   put the disk back to that (while it's off)
#   image/fedora/vm.sh saved        list what is kept
#
# The user "test" gets the password in .fedora-vm/password, made up on the first
# run. All of .fedora-vm/ is ignored by git and can be deleted.
# LUX_VM_DIR (another folder) and LUX_VM_SSH_PORT keep a second one apart. A copy of the
# folder has the same password and key: put another port into its file ssh-port, or
# "stop" for one could shut down the other.
set -eu
here=$(cd "$(dirname "$0")" && pwd)

dir=${LUX_VM_DIR:-$(dirname "$(dirname "$here")")/.fedora-vm}
disk=$dir/disk.qcow2
socket=$dir/monitor.sock
pidfile=$dir/qemu.pid
# dev/vm.sh has 2222, image/vm.sh 2223.
ssh_port=${LUX_VM_SSH_PORT:-$(cat "$dir/ssh-port" 2> /dev/null || echo 2245)}
memory=${LUX_VM_MEMORY:-6144} # with the browser open, Lux takes 3 GB
cpus=${LUX_VM_CPUS:-4}
arch=$(uname -m)
tree=https://dl.fedoraproject.org/pub/fedora/linux/releases/45/Everything/$arch/os

. "$here/../preview-apps.sh"

die() { echo "image/fedora/vm.sh: $*" >&2; exit 1; }

running() { [ -s "$pidfile" ] && kill -0 "$(cat "$pidfile")" 2>/dev/null; }

is_off() { ! running || die "the VM is running: image/fedora/vm.sh stop first"; }

# QEMU with what every start has in common.
qemu() {
    case $arch in
    x86_64)
        machine=q35 display=virtio-vga
        code=/usr/share/edk2/ovmf/OVMF_CODE.fd vars=/usr/share/edk2/ovmf/OVMF_VARS.fd
        ;;
    aarch64)
        machine=virt display=virtio-gpu-pci
        code=/usr/share/edk2/aarch64/QEMU_EFI-pflash.raw vars=/usr/share/edk2/aarch64/QEMU_EFI-qemuvars-pflash.raw
        ;;
    *) die "no settings for $arch yet" ;;
    esac
    [ -e "$dir/efivars" ] || install -m 600 "$vars" "$dir/efivars"
    # The serial port is a socket, to type into the start menu from a script,
    # and everything it says is also in console.log.
    "qemu-system-$arch" -name lux-fedora -pidfile "$pidfile" \
        -machine "$machine" -accel kvm -cpu host -smp "$cpus" -m "$memory" \
        -drive "if=pflash,format=raw,readonly=on,file=$code" \
        -drive "if=pflash,format=raw,file=$dir/efivars" \
        -drive "if=virtio,format=qcow2,discard=unmap,detect-zeroes=unmap,file=$disk" \
        -netdev "user,id=net0,hostfwd=tcp:127.0.0.1:$ssh_port-:22" \
        -device virtio-net-pci,netdev=net0,romfile= \
        -device "$display,xres=1280,yres=800" \
        -device qemu-xhci -device usb-kbd -device usb-tablet \
        -device virtio-rng-pci \
        -monitor "unix:$socket,server=on,wait=off" \
        -chardev "socket,id=serial0,path=$dir/serial.sock,server=on,wait=off,logfile=$dir/console.log,logappend=on" \
        -serial chardev:serial0 "$@"
}

# The installer's kernel and first files come to the disk (300 MB, deleted
# afterwards); its large part (1 GB) goes from Fedora's server into the VM's memory.
get_installer() {
    curl -fsSL "$tree/.treeinfo" -o "$dir/treeinfo"
    for file in vmlinuz initrd.img; do
        sum=$(sed -n "s#^images/pxeboot/$file = sha256:##p" "$dir/treeinfo")
        echo "$sum  $dir/$file" | sha256sum --check --status 2>/dev/null && continue
        echo "downloading the installer's $file"
        curl -fL --progress-bar "$tree/images/pxeboot/$file" -o "$dir/$file"
        echo "$sum  $dir/$file" | sha256sum --check --quiet || die "$file isn't what Fedora's list says"
    done
}

install_fedora() {
    is_off
    mkdir -p "$dir"
    if [ ! -s "$dir/password" ]; then
        (umask 077 && head -c 10 /dev/urandom | base32 | tr '[:upper:]' '[:lower:]' > "$dir/password")
    fi
    [ -e "$dir/id_ed25519" ] || ssh-keygen -q -t ed25519 -N '' -C lux-fedora-vm -f "$dir/id_ed25519"
    get_installer
    serial=ttyS0
    [ "$arch" != aarch64 ] || serial=ttyAMA0
    # The installer finds the kickstart file in its own first files, where
    # another archive can be added at the end.
    (umask 077 && mkdir -p "$dir/ks" && sed -e "s#@ARCH@#$arch#; s#@SERIAL@#$serial#" \
        -e "s#@PASSWORD@#$(cat "$dir/password")#; s#@KEY@#$(cat "$dir/id_ed25519.pub")#" \
        "$here/kickstart.cfg" > "$dir/ks/ks.cfg")
    (cd "$dir/ks" && echo ks.cfg | cpio --quiet -o -H newc) >> "$dir/initrd.img"

    rm -f "$disk" "$dir/efivars" "$dir/console.log"
    qemu-img create -q -f qcow2 "$disk" 25G
    echo "installing Fedora: about 10 minutes; image/fedora/vm.sh monitor or $dir/console.log to look"
    [ "$memory" -ge 5000 ] || memory=5000
    qemu -display none -no-reboot -kernel "$dir/vmlinuz" -initrd "$dir/initrd.img" \
        -append "inst.stage2=$tree inst.ks=file:/ks.cfg inst.text inst.profile=fedora-workstation console=$serial" \
        || die "the installation failed: see $dir/console.log"
    rm -rf "$dir/ks" "$dir/vmlinuz" "$dir/initrd.img" "$dir/treeinfo"
    echo "installed; log in as \"test\" with the password in $dir/password"
}

vm_ssh() {
    ssh -i "$dir/id_ed25519" -p "$ssh_port" -o UserKnownHostsFile=/dev/null \
        -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=5 test@127.0.0.1 "$@"
}

vm_copy() {
    scp -q -r -i "$dir/id_ed25519" -P "$ssh_port" -o UserKnownHostsFile=/dev/null \
        -o StrictHostKeyChecking=no -o LogLevel=ERROR "$1" "test@127.0.0.1:$2"
}

as_root() { vm_ssh "sudo -S -p '' sh -c '$1'" < "$dir/password"; }

wait_ssh() {
    tries=0
    until vm_ssh true 2>/dev/null; do
        tries=$((tries + 1))
        [ "$tries" -lt "${1:-90}" ] || die "the VM doesn't answer: see $dir/console.log"
        sleep 1
    done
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

packages() {
    [ -e "$dir/rpms" ] || die "no packages yet: image/fedora/lux-back/build.sh"
    vm_ssh rm -rf /tmp/rpms
    vm_copy "$dir/rpms" /tmp
    as_root "dnf -y install /tmp/rpms/*.rpm && lux-back setup"
}

# The steps of README.md, "Installing", for a system without a desktop. And what
# only this VM needs: its serial port would keep Plymouth from showing, its window
# would start at 640x480, and calendars should have the time of here.
lux() {
    [ -e "$here/build/rpms" ] || die "no packages yet: image/fedora/build-rpms.sh"
    vm_ssh rm -rf /tmp/lux-rpms
    vm_copy "$here/build/rpms" /tmp/lux-rpms
    as_root "set -e
        cd /tmp/lux-rpms
        dnf -y install ./lux-repos-*.rpm
        dnf -y install ./lux-desktop-*.rpm ./lux-settings-*.rpm ./lux-login-*.rpm ./satty-*.rpm
        systemctl set-default graphical.target
        grubby --update-kernel=ALL --remove-args=console \
            --args=\"rhgb quiet console=tty0 plymouth.ignore-serial-consoles video=1280x800\"
        dracut --force
        timedatectl set-timezone $(timedatectl show -P Timezone)
        systemctl reboot"
}

wait_off() {
    tries=0
    while running; do
        tries=$((tries + 1))
        [ "$tries" -lt 120 ] || die "still on after 2 minutes"
        sleep 1
    done
}

case "${1:-}" in
"" | headless)
    is_off
    [ -e "$disk" ] || install_fedora
    if [ "${1:-}" = headless ]; then
        qemu -display none -daemonize
        echo "started; image/fedora/vm.sh wait, then image/fedora/vm.sh ssh for a shell in it"
    else
        echo "log in as \"test\" with the password in $dir/password"
        qemu -display gtk,gl=off,zoom-to-fit=off -audiodev pipewire,id=audio0 \
            -device virtio-sound-pci,audiodev=audio0
    fi
    ;;
install) install_fedora ;;
packages) packages ;;
lux) lux ;;
preview-apps) cd "$here/../.." && preview_apps ;;
ssh) shift; vm_ssh "$@" ;;
copy)
    shift
    for to; do :; done
    while [ $# -gt 1 ]; do
        vm_copy "$1" "$to"
        shift
    done
    ;;
wait) wait_ssh "${2:-90}" ;;
monitor) monitor "${2:?a command for the monitor}" ;;
stop)
    # Not with the power button if it answers: Lux asks there first.
    running || die "the VM isn't running"
    as_root "systemctl --no-block poweroff" 2>/dev/null || monitor system_powerdown
    wait_off
    ;;
cut) running || die "the VM isn't running"; kill -9 "$(cat "$pidfile")"; wait_off ;;
save) is_off; qemu-img snapshot -c "${2:?a name}" "$disk" ;;
reset) is_off; qemu-img snapshot -a "${2:?a name}" "$disk" ;;
saved) qemu-img snapshot -l -U "$disk" ;;
*) sed -n '5,24s/^# \{0,1\}//p' "$0" >&2; exit 2 ;;
esac
