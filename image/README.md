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
up, or put your own there before making the disk. Your own desktop keeps Super: Ctrl+Alt+G in the
window gives the VM the whole keyboard, and takes it back. `image/vm.sh` explains its other commands: without a
window, a shell over SSH, screenshots. If making the disk ends with "Too many open
files", the desktop has used up its 128 inotify instances: close some apps and
try again. `LUX_IMAGE` (another name for the image)
and `LUX_VM_SSH_PORT` keep a second one, from another checkout, apart from the
first.

It all runs as your own user. Needed on the host: podman, QEMU with KVM and
`virtiofsd`. Space: about 6 GB in `.image-vm/`, and what podman keeps for
building, which `podman system df` shows.

## What is where

- `Containerfile`: stages build Wayfire with its plugins, the shell with
  the theme and its symbols, Satty, gtklock and the MoreWaita icons, and the settings app, with the same scripts as in the
  toolboxes. The one called `lux` is `fedora-bootc` plus packages plus their results.
  Vicinae and the calendar, mail and weather apps with Google Drive (`apps/README.md`) have
  stages of their own.
- `packages`: what is installed besides the base, one name a line. Libraries
  aren't listed. `stage/lux-image-requires` finds what Lux's programs link to.
- `stage/lux-image-install`: where the shell, the theme and the session's files
  go. The counterpart of `session/install-dev.sh`: a new file needs a line in
  both.
- `files/`: copied as is: the login and startup screens' settings, the language
  and the session file.
- `stage/lux-image-plymouth`: the startup screen's pictures.
- `stage/lux-image-apps`: the packages those apps need, for the image and for the VM.
  `apps.sh` puts a new build of them into a running VM, this one or `fedora/`'s.
- `repos/`: the repositories that aren't Fedora's (Brave's, and Vicinae's
  COPR), with their signing keys. If a key changes, the build stops until the
  new one is put here.
- `build.sh`, `vm.sh`: see above.
- `check-copies.sh`: whether the Containerfile copies all it builds from, in
  seconds. CI runs it.

## How a user gets Lux's settings

Everything is in `/usr` (`/usr/share/lux`), so an update of the image updates it
for everyone. A user's own file wins. `lux-session` finds Lux's files from where
it is itself, which is why the same script also works in `luxdev`'s home.

Two programs look only in the user's folder. At login `lux-session` makes these
if they're missing:

- `~/.config/gtk-4.0/gtk.css`: a link to Lux's. Beside it, `lux-windows.css`, which
  that one imports: a link to see-through app windows or to nothing.
- `~/.config/vicinae/settings.json`: imports Lux's.

`~/.config/lux/wayfire.ini` replaces Lux's `wayfire.ini` as a whole. Who makes
one doesn't get later changes to Lux's.

## The login screen

greetd does the login and starts `lux-login` (`files/usr/libexec/`) when nobody
is logged in. That runs `lux-greeter` (`shell/src/greeter/`) in a Wayfire of its
own, with the few settings in `files/usr/share/lux/greeter.ini`, as the user
`greetd`. It looks like the lock screen because it loads the same generated CSS.
Behind it is the wallpaper of the person who's chosen, as on their lock screen.

- **The wallpaper** is a copy in `/var/lib/lux/login`, which `lux-shell` leaves there
  whenever it loads the picture. Users can't list the folder or open each other's
  copies. Lux's own picture shows, darkened by a fixed 54%, for a typed name and when
  there's no copy or something is wrong with it: `journalctl` below says what.
- **Who** is listed comes from AccountsService. Up and down in the password field,
  or a click, choose someone. Last time's person and their desktop are kept in
  `/var/lib/greetd/.local/share/lux-greeter.ini`.
- **Desktops** are the files in `/usr/share/wayland-sessions`. The choice shows
  only when there are several, and so does the keyboard layout's button
  (Super+Shift+Space works too). The layouts are the system's (`localectl`).
- **The screens go dark** after 5 minutes without input. A key, a click or the mouse
  turns them on; that key isn't typed and that click presses nothing. To try it:
  `LUX_LOGIN_SCREEN_OFF`, in seconds, in `lux-login`.
- **If it fails:** after three crashes, or when nothing shows for 40 seconds twice,
  gtkgreet comes up; if that fails too, a login on the text console.
  Ctrl+Alt+F3 always gives a text login. An expired password can only be
  changed there.

- **From here to the desktop** there's no gap: with the right password only the
  picture stays, `lux-login --done` keeps the graphics card open for 15 seconds, so that
  the kernel doesn't go back to its black console when this Wayfire ends, and the
  session's Wayfire starts with the same picture, which `lux-greeter` names (`lux-curtain`,
  `compositor/README.md`).

```sh
journalctl -b -t lux-greeter         # the login screen, its Wayfire, lux-login
journalctl -b -u greetd              # the login itself
journalctl -b -t lux-login-session   # what the session prints
```

## The startup screen

Plymouth's theme `lux` (`files/usr/share/plymouth/themes/lux`), at startup,
shutdown and restart. Escape shows the messages. It asks for the password of an
encrypted disk. The theme is in the initramfs, so a change needs a new image.
To start once without it: F4 in the first second for the boot menu (pressing it
several times is fine; Escape twice ends at GRUB's prompt), E, and remove
`rhgb quiet`. A wrong disk password only empties the field, and after three the
startup stops there: that is Plymouth's and systemd's doing.

## Sound

PipeWire and WirePlumber as Fedora has them, with these additions (reasons and
measurements in `docs/decisions.md`). The first three are in `session/sound/` and
reach "Lux (dev)" too:

- `pipewire.conf.d/50-lux.conf`: music plays at its own sample rate.
- `jack.conf.d/50-lux.conf`: a short buffer for musicians' programs (JACK).
- `wireplumber.conf.d/50-lux.conf` and `scripts/lux/clock.lua`: the sample rate and
  buffer size of Settings > Sound.
- `files/etc/security/limits.d/50-lux-sound.conf`: real-time priority and locked
  memory for everyone who logs in. Only the image has it; on a host, "Lux (dev)"
  gets rtkit's lower priority.

A file of the same name in `/etc/pipewire/` or `~/.config/pipewire/` (or
`wireplumber/`) replaces ours.

```sh
pw-top                               # what plays, at which rate and buffer
wpctl settings lux.buffer-size       # what Settings chose; 0 is automatic
wpctl settings --save lux.buffer-size 128
```

Two programs for musicians are in the image: Guitarix, a guitar amplifier, and
qpwgraph, which shows what is connected to what. Guitarix starts without
connections: in qpwgraph, drag from the interface's `capture` port to
`gx_head_amp`'s `in_0`, and from `gx_head_fx`'s `out_0` and `out_1` to the
`playback` ports. Guitarix remembers them. Closing qpwgraph's window leaves it in
the panel's tray.

In a VM PipeWire doesn't go below 1024 samples by itself, but a size chosen in
Settings holds.

## Typing Chinese, Japanese and Korean

IBus with one input method each: Intelligent Pinyin, Anthy and Hangul, 233 MiB
together. How it runs is in `session/README.md`. Others from Fedora, such as
`ibus-rime`, `ibus-mozc` or `ibus-libzhuyin`, need an image of one's own with
the package added. Not on the login screen.

## The base system

- The system in `/usr` and `/opt` can't be changed while it runs. Updates come
  with a new image.
- Off, unlike in `fedora-bootc`: SSH, and the timer that installs an update and
  restarts the computer by itself.
- Updating was tried in the VM (aarch64) with `bootc switch --transport oci-archive FILE`,
  from a file `podman save` made, so without a registry. Home folders, settings, users and changed
  files in `/etc` stay, and `bootc rollback` goes back to the version before. Each
  version has an `/etc` of its own: what changes there after an update, a new user
  too, is gone after going back, while that user's home folder stays.
- The VM's disk is installed with `bcvk`, which runs `bootc install` in a small
  VM of its own. `vm.sh` takes it from Fedora's repository and doesn't install
  it.
- The `test` user, its password and an SSH key are added on the disk's first
  start, through systemd credentials that QEMU hands over. The image has none
  of them.

## Not tried

Real hardware (aarch64 was tried in a VM too; a Mac needs Asahi's kernel),
real graphics (the VM draws in software), hearing sound (the VM's
sound card shows up), low delay on a real interface, MIDI devices, Wi-Fi, Bluetooth, printing, and
an update that brings a new kernel or packages, or comes from a registry. Suspend works
only as `s2idle` (below). The disk password was tried with a
second encrypted disk, not with an encrypted system: with GRUB's files on that
same partition, as `bcvk` makes it, one wouldn't start.

To try suspend in the VM, as root in it: `echo s2idle > /sys/power/mem_sleep`,
then `systemctl suspend`. `image/vm.sh monitor system_powerdown` is the power
button and wakes it, but not on aarch64 with kernel 7.3.10: there only
`image/vm.sh monitor system_reset` helps, also without a Lux session. With
`echo devices > /sys/power/pm_test` first, the kernel wakes up
by itself after 5 seconds, which is how sleep on battery was tried. On aarch64 the VM's
graphics then stay off (`virtio_gpu` errors) until `chvt 3; chvt 1`, as root. The VM has no
battery: mount a folder with `BAT0/type` (`Battery`) and `BAT0/status` (`Discharging`)
over `/sys/class/power_supply`.

## Fingerprints

With a finger enrolled in Settings > Users, the lock screen's reader listens from the
start, as a fingerprint under the password field says, for five tries. On the login screen Enter on the
empty field asks for the finger, for 10 seconds and three tries; it says so below the field. A typed password works as always and never
waits for the reader. sudo and the password window ask for the password only, and so
does the first program that needs the keyring after such a login: a finger can't
open it.

`files/etc/pam.d/lux-finger-wait` is what the lock screen listens with. `lux-finger` beside it
explains the steps after Enter; `greetd` and `gtklock` include it. They replace Fedora's files: compare them with
`/usr/lib/pam.d/greetd` and gtklock's own when those change.

To try it without a reader, in the VM as root: libfprint has a virtual one, with
`FP_VIRTUAL_DEVICE=/run/fpvirt/sock` in fprintd's environment, `RuntimeDirectory=fpvirt`
and `semanage permissive -a fprintd_t`. It takes `SCAN name` on that socket while it
waits for a finger.

## Weather and calendar events

- **Weather** is in every image: `lux-weather` gets it with `libgweather`, which
  `gnome-settings-daemon` needs anyway. It asks for nothing until a city is set in
  Settings.
- **Calendar events** in the notification pane come from Evolution Data Server, which
  `stage/lux-image-apps` installs for the calendar. The build stops if `lux-events` misses one of
  its libraries: its unit would only be skipped, without a word.

## For the next steps

- **Login screen:** Users > Automatic Login in Settings writes GDM's settings, so
  it does nothing here; greetd has `initial_session` for that. PAM's questions
  and messages are shown as they come.
- **Installer or first start:** the image has no user, UTC as its time zone, and
  English only (`glibc-langpack-en`, `files/etc/locale.conf`).
- **More apps:** no Flatpak, and users must be able to install any RPM package
  (`docs/decisions.md`). How, on an image, isn't settled: `rpm-ostree install` is there,
  not tried yet. By its source it refuses a package that has a file of the image with
  other contents. Fedora's GNOME Settings has 32 files in common with Lux's, the same as
  long as both are of one release.
- **Wine and Proton:** nothing here stands in the way, and Fedora has Wine and the
  32-bit graphics drivers. None are in.
- **Wine and sound:** what WineASIO needs is there: PipeWire's JACK library,
  real-time priority, locked memory, and one buffer size and rate for everything.
  For 32-bit programs, `pipewire-libs` and the JACK library also as i686.
- **Size:** parts of the base a desktop doesn't need (emulators for other
  processors, server tools) could go.
- **Updates:** where the image comes from has to be settled first
  (`bootc switch`).
