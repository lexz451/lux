#!/bin/sh
# A Fedora VM for testing Lux as a real session: QEMU with KVM on the
# (aarch64) host, nothing installed on the host. See dev/README.md.
#
#   dev/vm.sh create   download Fedora Cloud, make the disk, first boot
#   dev/vm.sh run      start the VM (a window; close it to power off)
#   dev/vm.sh deploy   install the current build into the VM, restart Lux
#   dev/vm.sh ssh ...  a shell, or a command, in the VM as luxdev
#   dev/vm.sh destroy  delete the VM (keeps the downloaded image)
#
# Everything lives in .dev-vm/ in the repo. The VM boots to tty1, logs in
# luxdev automatically and starts lux-session once it's deployed.
set -eu

cd "$(dirname "$0")/.."
dir=.dev-vm

fedora=44 # same release as the lux-dev toolbox, so its builds run as is
image_url=https://download.fedoraproject.org/pub/fedora/linux/releases/$fedora/Cloud/aarch64/images
image_name=Fedora-Cloud-Base-Generic-$fedora-1.7.aarch64.qcow2
checksum_name=Fedora-Cloud-$fedora-1.7-aarch64-CHECKSUM

disk_size=40G
memory=4096
cpus=4
ssh_port=2222  # localhost:2222 -> VM port 22
seed_port=18765 # cloud-init reads its settings from here on first boot
firmware=/usr/share/edk2/aarch64

ssh_opts="-i $dir/id_ed25519 -p $ssh_port -o UserKnownHostsFile=/dev/null \
-o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=5"

die() { echo "dev/vm.sh: $*" >&2; exit 1; }

vm_ssh() {
    # shellcheck disable=SC2086
    ssh $ssh_opts luxdev@127.0.0.1 "$@"
}

create() {
    [ -e "$dir/disk.qcow2" ] && die "the VM exists; dev/vm.sh destroy first"
    mkdir -p "$dir/seed"

    if [ ! -e "$dir/$image_name" ]; then
        echo "downloading $image_name"
        curl -fL --output "$dir/$image_name.part" "$image_url/$image_name"
        curl -fsL --output "$dir/$checksum_name" "$image_url/$checksum_name"
        want=$(sed -n "s/^SHA256 ($image_name) = //p" "$dir/$checksum_name")
        have=$(sha256sum "$dir/$image_name.part" | cut -d' ' -f1)
        [ -n "$want" ] && [ "$want" = "$have" ] || die "checksum mismatch for $image_name"
        mv "$dir/$image_name.part" "$dir/$image_name"
    fi

    # The VM's disk starts as a copy of the image, grown; Fedora grows its
    # file system to match on first boot.
    qemu-img convert -O qcow2 "$dir/$image_name" "$dir/disk.qcow2"
    qemu-img resize -q "$dir/disk.qcow2" "$disk_size"
    cp "$firmware/QEMU_EFI-qemuvars-pflash.raw" "$dir/efivars.raw"

    [ -e "$dir/id_ed25519" ] || ssh-keygen -q -t ed25519 -N '' -C lux-vm -f "$dir/id_ed25519"
    seed
    echo "first boot: installing packages takes a few minutes"
    run &
    wait_ready
    echo "ready: build the shell and the theme, then dev/vm.sh deploy"
    wait
}

# cloud-init NoCloud settings, served over HTTP to the VM (see run).
seed() {
    printf 'instance-id: lux-vm\nlocal-hostname: lux-vm\n' > "$dir/seed/meta-data"
    : > "$dir/seed/vendor-data"
    cat > "$dir/seed/user-data" <<EOF
#cloud-config
timezone: $(timedatectl show -p Timezone --value)
users:
  - name: luxdev
    gecos: Lux dev
    groups: [wheel]
    sudo: ALL=(ALL) NOPASSWD:ALL
    shell: /bin/bash
    lock_passwd: false
    plain_text_passwd: luxdev
    ssh_authorized_keys:
      - $(cat "$dir/id_ed25519.pub")
packages:
  # The session and its runtime: what session/lux-session starts.
  - wlroots
  - wayland-logout
  - xorg-x11-server-Xwayland
  - gtk4
  - libadwaita
  - gtk4-layer-shell
  - libgweather
  - adw-gtk3-theme
  - vercel-geist-vf-fonts
  - vercel-geist-serif-vf-fonts
  - vercel-geist-mono-vf-fonts
  - gtklock
  - swayidle
  - mesa-dri-drivers
  - adwaita-icon-theme
  - default-fonts-core-sans
  - default-fonts-core-mono
  # The services the command center talks to.
  - pipewire
  - pipewire-pulseaudio
  - wireplumber
  - NetworkManager-wifi
  - bluez
  - upower
  - power-profiles-daemon
  # Test apps, and tools for checking the session.
  - foot
  - ptyxis
  - gnome-text-editor
  - grim
  - wlr-randr
  - rsync
write_files:
  # Log luxdev in on tty1 without a password; its .bash_profile then starts
  # Lux once it's deployed.
  - path: /etc/systemd/system/getty@tty1.service.d/autologin.conf
    content: |
      [Service]
      ExecStart=
      ExecStart=-/sbin/agetty --autologin luxdev --noclear %I \$TERM
runcmd:
  - |
    cat >> /home/luxdev/.bash_profile <<'PROFILE'

    # Start Lux on tty1 once dev/vm.sh deploy has installed it. When the
    # session ends, getty logs in again and it starts over.
    if [ "\$(tty)" = /dev/tty1 ] && [ -x "\$HOME/.local/bin/lux-session" ]; then
        exec "\$HOME/.local/bin/lux-session"
    fi
    PROFILE
  - systemctl restart getty@tty1
EOF
}

run() {
    [ -e "$dir/disk.qcow2" ] || die "no VM yet: dev/vm.sh create"
    [ -e /dev/kvm ] || die "no /dev/kvm"

    python3 -m http.server --bind 127.0.0.1 --directory "$dir/seed" "$seed_port" \
        >/dev/null 2>&1 &
    server=$!
    trap 'kill $server 2>/dev/null' EXIT INT TERM

    # The QEMU GTK window, without GL: QEMU's GL display fails on this host
    # (eglMakeCurrent errors, a broken window), so the VM draws in software.
    # 10.0.2.2 is the host as the VM sees it.
    qemu-system-aarch64 \
        -name lux-vm \
        -machine virt -accel kvm -cpu host -smp "$cpus" -m "$memory" \
        -drive if=pflash,format=raw,readonly=on,file="$firmware/QEMU_EFI-pflash.raw" \
        -drive if=pflash,format=raw,file="$dir/efivars.raw" \
        -drive if=virtio,format=qcow2,file="$dir/disk.qcow2" \
        -netdev user,id=net0,hostfwd=tcp:127.0.0.1:$ssh_port-:22 \
        -device virtio-net-pci,netdev=net0 \
        -device virtio-gpu-pci -display gtk,gl=off,zoom-to-fit=off \
        -device qemu-xhci -device usb-kbd -device usb-tablet \
        -audiodev pipewire,id=audio0 -device virtio-sound-pci,audiodev=audio0 \
        -smbios "type=1,serial=ds=nocloud;s=http://10.0.2.2:$seed_port/"
}

# Wait until the VM answers on ssh and cloud-init has finished.
wait_ready() {
    printf 'waiting for the VM'
    until vm_ssh true 2>/dev/null; do
        sleep 5
        printf .
    done
    echo
    vm_ssh 'sudo cloud-init status --wait'
}

deploy() {
    set -- shell/target/debug/lux-shell shell/target/debug/lux-dock shell/target/debug/lux-notifications \
        shell/target/debug/lux-capture shell/target/debug/lux-bridge shell/target/debug/lux-polkit shell/target/debug/lux-locker \
        shell/target/debug/lux-weather shell/target/debug/lux-events shell/target/debug/lux-agents shell/target/debug/lux-welcome
    for f in "$@" theme/build/gtk-4.0/gtk-see-through.css compositor/build/prefix/bin/wayfire; do
        [ -e "$f" ] || die "missing $f: build the shell, the theme and the compositor first (see CLAUDE.md)"
    done
    vm_ssh true 2>/dev/null || die "the VM isn't running: dev/vm.sh run"
    # The same files session/install-dev.sh installs from, at the same paths.
    # shellcheck disable=SC2086
    rsync -a --delete -e "ssh $ssh_opts" --relative \
        "$@" shell/assets/wallpaper.jpg session theme/build compositor/build/prefix \
        luxdev@127.0.0.1:lux/
    # QEMU's window opens at 640x480; 1280x720 at scale 1 fits a window on
    # the host's 1280x832 (2x).
    vm_ssh 'cd lux && sudo session/install-dev.sh >/dev/null &&
        printf "\n[output:Virtual-1]\nmode = 1280x720\n" >> ~/.config/lux/wayfire.ini &&
        { pkill -u luxdev -x wayfire || sudo systemctl restart getty@tty1; }'
    echo "deployed; Lux restarts in the VM"
}

case "${1:-}" in
create) create ;;
run) run ;;
deploy) deploy ;;
ssh) shift; vm_ssh "$@" ;;
destroy) rm -f "$dir/disk.qcow2" "$dir/efivars.raw"; echo "VM deleted" ;;
*) sed -n '2,13s/^# \{0,1\}//p' "$0"; exit 1 ;;
esac
