# image

Lux as a Fedora 45 bootc image: it starts by itself, shows a login screen and
opens the Lux session. For personal use for now. **Don't publish or share the
image:** it contains Brave Origin, whose terms on that are still open
(`docs/decisions.md`).

```sh
image/build.sh          # build the image (localhost/lux:latest)
image/vm.sh             # start it in a window, making the VM's disk the first time
image/vm.sh disk        # make the disk again, after building a new image
```

Log in as `test`, with the password in `.image-vm/password`: `vm.sh` makes one
up, or put your own there before making the disk. Type the name too, the login
screen doesn't list users. Your own desktop keeps Super: Ctrl+Alt+G in the
window gives the VM the whole keyboard, and takes it back. `image/vm.sh` explains its other commands: without a
window, a shell over SSH, screenshots.

It all runs as your own user. Needed on the host: podman, QEMU with KVM and
`virtiofsd`. Space: about 6 GB in `.image-vm/`, and what podman keeps for
building, which `podman system df` shows.

## What is where

- `Containerfile`: three stages build Wayfire with its plugins, the shell with
  the theme and Satty, and the settings app, with the same scripts as in the
  toolboxes. The last one is `fedora-bootc` plus packages plus their results.
- `packages`: what is installed besides the base, one name a line. Libraries
  aren't listed. `stage/lux-image-requires` finds what Lux's programs link to.
- `stage/lux-image-install`: where the shell, the theme and the session's files
  go. The counterpart of `session/install-dev.sh`: a new file needs a line in
  both.
- `files/`: copied as is: the login screen's settings, the language and the
  session file.
- `repos/`: the repositories that aren't Fedora's (Brave's, and Vicinae's
  COPR), with their signing keys. If a key changes, the build stops until the
  new one is put here.
- `build.sh`, `vm.sh`: see above.

## How a user gets Lux's settings

Everything is in `/usr` (`/usr/share/lux`), so an update of the image updates it
for everyone. A user's own file wins. `lux-session` finds Lux's files from where
it is itself, which is why the same script also works in `luxdev`'s home.

Two programs look only in the user's folder. At login `lux-session` makes these
if they're missing:

- `~/.config/gtk-4.0/gtk.css`: a link to Lux's.
- `~/.config/vicinae/settings.json`: imports Lux's.

`~/.config/lux/wayfire.ini` replaces Lux's `wayfire.ini` as a whole. Who makes
one doesn't get later changes to Lux's.

## The base system

- The system in `/usr` and `/opt` can't be changed while it runs. Updates come
  with a new image.
- Off, unlike in `fedora-bootc`: SSH, and the timer that installs an update and
  restarts the computer by itself.
- The VM's disk is installed with `bcvk`, which runs `bootc install` in a small
  VM of its own. `vm.sh` takes it from Fedora's repository and doesn't install
  it.
- The `test` user, its password and an SSH key are added on the disk's first
  start, through systemd credentials that QEMU hands over. The image has none
  of them.

## Not tried

aarch64 (nothing names an architecture, and `vm.sh` has settings for it), real
hardware, real graphics (the VM draws in software), hearing sound (the VM's
sound card shows up), Wi-Fi, Bluetooth, suspend, printing, and updating an installed system to a newer image.

## For the next steps

- **Login screen:** gtkgreet is a program of its own that talks to greetd over a
  small protocol, so one of ours can replace it. Its title bar, the typed user
  name and the command (`lux-session`) in place of a name are what's plain
  about it. Users > Automatic Login in Settings writes GDM's settings, so it
  does nothing here.
- **Startup:** the base has no Plymouth. The kernel's text shows for a moment.
- **Installer or first start:** the image has no user, UTC as its time zone, and
  English only (`glibc-langpack-en`, `files/etc/locale.conf`).
- **Fonts:** none yet for Chinese, Japanese and Korean.
- **Flatpak** is there, without Flathub. Flatpak apps don't see `gtk.css`.
- **Wine and Proton:** nothing here stands in the way, and Fedora has Wine and the
  32-bit graphics drivers. None are in.
- **Sound:** PipeWire, WirePlumber and rtkit as Fedora has them.
- **Size:** parts of the base a desktop doesn't need (emulators for other
  processors, server tools) could go.
- **Updates:** where the image comes from has to be settled first
  (`bootc switch`).
