# image/fedora

A trial: Lux on regular Fedora 45 instead of the bootc image. Lux itself comes as
RPM packages. The image and its decision (`docs/decisions.md`) stay as they are.

## Lux as RPM packages

```sh
image/fedora/build-rpms.sh               # build everything from source, then the packages
image/fedora/build-rpms.sh --from-image  # only the packages, with the image's programs
image/fedora/check-rpms.sh               # try them in a throwaway container
```

They end up in `build/rpms/`. **Don't publish them:** they aren't signed.

| Package | What it is |
| --- | --- |
| `lux-repos` | Brave's repository and Vicinae's COPR, with their keys. Goes first. |
| `lux-desktop` | shell, Wayfire and plugins, session, styles, sound settings |
| `lux-settings` | the settings app |
| `lux-login` | the login screen (greetd) and the startup screen (Plymouth) |
| `satty` | the screenshot editor, apart so that another build can replace it |

- **From source** runs the image's own three stages (`../Containerfile`), one after
  the other, and copies the programs out. `--from-image` takes them from
  `localhost/lux:latest`, and the settings app from what `settings/build.sh --usr`
  made (`LUX_SETTINGS` is another folder).
- **One list of files:** the spec lays them out with the image's scripts
  (`../stage/lux-image-install`, `../stage/lux-image-plymouth`) and `../files`, then
  changes what is different here. A new file of the image that fits none of the
  spec's lists stops the build. `files/` has what only the packages have.
- **One list of packages:** `../packages`. `packages` here says which of those
  belong to the login screen or the settings app, and which are only recommended. dnf installs
  these too, and they can be removed or replaced without Lux going with them.
- The version is the last commit's date, so newer builds replace older ones.
  Commit before building for a computer that has an older one.

### Installing

```sh
sudo dnf install ./lux-repos-*.rpm
sudo dnf install ./lux-desktop-*.rpm ./lux-settings-*.rpm ./lux-login-*.rpm ./satty-*.rpm
```

Two steps, because the second needs the repositories of the first.

- **With another desktop there** (Fedora Workstation), Lux is in the list on the
  login screen it has. That one stays: only one can be on, and Fedora never
  switches by itself. To take Lux's: `sudo systemctl enable --force greetd.service`,
  and `sudo systemctl enable --force gdm.service` to go back. Without `lux-login`
  nothing about starting up or logging in changes at all.
- **Without a desktop** (Server, minimal), Lux's login screen is on by itself, but
  such a system starts in text mode: `sudo systemctl set-default graphical.target`.
- **The startup screen** is in every initramfs made from then on, so from the next
  kernel. For the kernel there is: `sudo dracut --force`. The packages don't do that,
  since a damaged initramfs doesn't start.
- **GRUB:** the image's two settings (`rhgb quiet`, and a hidden menu) are what
  Fedora Workstation's installer sets anyway, and there the menu comes up by itself after a start
  that failed. On other editions:

  ```sh
  sudo grubby --update-kernel=ALL --args="rhgb quiet"
  sudo grub2-editenv - set menu_auto_hide=1
  ```

### What is different from the image

No file of another package is replaced or changed.

- **greetd:** Lux's settings are in `/etc/greetd/lux.toml`, which
  `greetd.service.d/lux-config.conf` names. `config.toml` stays Fedora's.
- **PAM:** the login screen has its own `/usr/lib/pam.d/lux-login`. It takes
  `password-auth`, as GDM does for a password: with a finger enrolled, Fedora's
  `system-auth` can wait for the reader first.
- **Lock screen:** gtklock always reads `/etc/pam.d/gtklock`, and gtklock's package
  owns that file and replaces it with each update. So it stays Fedora's: the
  password works, the finger only the way Fedora's `system-auth` has it.
  A way out would be an option in gtklock for another name.
- **Plymouth:** `plymouthd.conf` stays as it is, and a theme chosen there wins.
  `dracut.conf.d/50-lux.conf` puts Lux's theme in the initramfs, and
  `tmpfiles.d/lux-plymouth.conf` names it for shutting down.
- **Language:** the user's own (`/etc/locale.conf`).
- **Defaults for GNOME's settings** hold only on Lux, so a GNOME beside it keeps its
  own. GLib can't do that for the 12-hour clock, so here the clock follows the region.
- **GNOME Settings** can be installed beside Lux's. The image has 32 paths in common with it, the
  same files only while both are of one release: with 51.0, five of them differ from Lux's
  51.2.1, and one such file is enough for dnf to refuse the pair, or an update of either (tried). The packages leave
  out what only developers need, and have the permissions under names of
  their own. What is left are 21 pictures and sounds, which
  didn't change between 51.0 and 51.2.1. If a later release changes one, dnf refuses to
  update GNOME Settings until Lux's follows.
- **Power modes:** Workstation's `tuned-ppd` will do as well as
  `power-profiles-daemon`. They can't both be installed.

### Removing

`sudo dnf remove lux-desktop` takes `lux-settings` and `lux-login` with it. If GNOME's
or another login screen is there, that one is on again; otherwise the computer starts with a
text login. dnf also removes what was only installed for Lux, Brave and Files
among it. To keep those: `sudo dnf remove --no-autoremove lux-desktop`.

`greetd.service` refuses to be stopped, also by hand: its package stops it while it's
removed, which would end the session, and dnf with it when that runs in a terminal on Lux.

What stays:

- `lux-repos` and `satty`, which were asked for by name, until they're removed too.
- `/var/lib/lux/login`, copies of wallpapers for the login screen; `/var/lib/greetd`
  and the user `greetd`; the signing keys in rpm's list; `*.rpmsave` of settings
  someone changed.
- Lux's startup screen in each initramfs made with it, until the next one.
- In each home: `~/.config/lux`, `~/.local/share/lux`, `~/.local/state/lux`, Vicinae's
  settings, and `~/.config/gtk-4.0/gtk.css`, which then links to nothing.
  **While Lux is installed, that link also gives GNOME's programs Lux's
  colors in a GNOME session.**

### Tried, and not

On aarch64, on 2026-12-25, in containers of `fedora:45`:

- Both ways to build; from source it took 8 minutes. The packages have the same files and
  requirements either way.
- What `check-rpms.sh` says. An update to newer packages, with a changed `lux.toml` (kept,
  the new one beside it), and back to the older ones with `dnf downgrade`.
- Lux together with all of Workstation's packages: dnf finds a solution
  (1751 packages), only computed. With `tuned-ppd` there before, Lux installs and leaves it.
- The login screen's PAM file takes the right password and refuses a wrong and an empty one. No finger.
- Lux's theme and its name are in an initramfs of kernel 7.3.11, and a theme of one's own choice wins.
- greetd isn't stopped when the packages are removed: with systemd running, but a stand-in
  for greetd's program.
- `grubby` as above, on made-up menu entries.

Not here: anything on a screen (login, startup, session, lock screen), a
restart, SELinux, a fingerprint reader, `grub2-editenv`, x86_64.
