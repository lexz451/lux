# image/fedora

A trial: Lux on regular Fedora 45 instead of the bootc image. Lux itself comes as
RPM packages. The image and its decision (`docs/decisions.md`) stay as they are.
Two parts: Lux's packages, and [the way back](#the-way-back) after a bad change. Both
run [together in a VM](#both-together-in-the-vm), which is also ready for
[a first sign-in to Google](#a-google-account-in-the-vm).

## A Google account in the VM

Mail, calendar, weather and Google Drive with one account. Use a spare one, not one that
matters: this is a test system.

1. `image/fedora/vm.sh` starts it in a window. Make that as large as you want it before logging
   in; the desktop takes that size.
2. Log in as `test`. The password is in `.fedora-vm/password`.
3. **Sign in.** Settings (the gear in the dock) > Online Accounts. Leave "Google Drive in Files"
   **off** for now. Google > Sign In….
4. Brave opens with a page of its own first: "Proceed with Origin for free on Linux". Then
   comes Google's page. Sign in, and allow what GNOME asks for. Drive shouldn't be among it yet.
5. Settings should then come back by itself and show the account. If Brave asks whether to
   open the answer with another program: allow it.
6. **Open the apps,** with the Apps button at the top left or Super+Space:

   | | |
   | --- | --- |
   | Calendar | **Din**. On its first page choose Start Fresh; Google's calendars should be in the list on the left. Not its "Add an Account". |
   | Mail | **Penguin Mail** > Google. It should offer the account from Settings first. |
   | Weather | **Kiwi Weather**. Search for a city; it needs no account. |

   What to try in them is in `apps/README.md` ("What's left to try"). GNOME's Calendar and Contacts
   are there too, to compare.
7. **Google Drive:** the steps in `apps/google-drive.md`, "Trying it with a real account".
   The first half of its step 1 is done by now: go on with turning the switch on.
8. **Shut down** in Lux, or with `image/fedora/vm.sh stop` from another terminal. Closing the
   window is like pulling the plug. The account and all else stay for the next start.

**Back to before the sign-in,** with the VM off: `image/fedora/vm.sh reset preview`. The account is
gone from it, and the switch is off. Also remove "GNOME" from the account's third-party access at
Google, and files the try put on the drive are still there.

- If the host's desktop takes Super for itself, Ctrl+Alt+G gives the VM the whole keyboard,
  and takes it back.
- **Seen on 2026-12-26,** without an account: the three apps open and stay open, Kiwi shows a
  forecast, the switch goes on and off, and the sign-in gets as far as Google's field for the email
  address, asking for Drive only with the switch on. Nobody has signed in yet: what
  "should" happen above is what the parts did with pretend servers.
- `sudo dnf upgrade` in the VM can bring a newer gvfs or GNOME Online Accounts. Google Drive is then
  left out and its switch gray, until it's built again for those.

To make such a VM, from one with Lux (below):

```sh
image/fedora/build-rpms.sh       # Lux's packages; its Settings has the switch
# and the four builds of apps/README.md, "Trying them"
image/fedora/vm.sh headless && image/fedora/vm.sh wait
image/fedora/vm.sh lux           # restarts
sleep 20; image/fedora/vm.sh wait && image/fedora/vm.sh preview-apps
image/fedora/vm.sh stop && image/fedora/vm.sh save preview
```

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
- **Lock screen:** `lux-desktop` has Lux's own gtklock, `lux-gtklock`, and needs Fedora's
  for its PAM file and in case Lux's fails. gtklock always reads `/etc/pam.d/gtklock`, and gtklock's package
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

Not in containers: anything on a screen, a restart, SELinux. That was tried
[in the VM](#both-together-in-the-vm).

## The way back

Before each change to the packages, by dnf or by a software center, the system
takes a snapshot of itself. One command goes back to it, also after a new kernel,
and also when the computer no longer starts:

```sh
sudo lux-back          # lists the snapshots and asks for a number
sudo systemctl reboot
```

**If it doesn't start:** switch it off and on, tapping F8. Choose the newest
"Snapshot …" at the end of the menu, or an older one if that doesn't start either.
Log in, and do the same. After a failed start the menu
also comes up by itself, for a few seconds. (Esc opens it too, but a second Esc
leaves it for a bare `grub>` prompt.)

- **What goes back:** programs, settings in `/etc`, and all of `/var`, so
  databases and virtual machines too. Passwords, users and saved Wi-Fi networks are
  settings as well: `lux-back` names the users and passwords this concerns before it
  asks. The system as it was is kept as one more snapshot, to go forward to.
- **What stays:** `/home`.
- **What isn't covered:** `rpm` used directly takes no snapshot. Snapshots are on
  the same disk and leave out `/home`, so they don't replace a backup.

### Two packages

`lux-back/build.sh` builds them into `.fedora-vm/rpms/` in a throwaway container,
and runs `lux-back`'s tests.

- **btrfs-patrol 0.8.0**, unchanged, from its author's release (checksum in the
  script). It takes the snapshots, and runs as root: its code was read first, and
  a newer version needs the same. `lux-back` uses its functions and accepts only
  this one.
- **`lux-back`**: a Python program with dnf hooks and a systemd unit. It adds:
  - **A start menu entry for every snapshot**, written before dnf changes
    anything. Without a snapshot, or without its entry, dnf stops and says why;
    `--disable-plugin=actions` is the way around it. The entries are in GRUB's
    `custom.cfg`, apart from Fedora's: `grubby --update-kernel=ALL`, which graphics
    drivers run too, changes all of Fedora's at once, the rescue one included.
  - **Kernel arguments go back too:** `/.snapshots/.lux-back` keeps Fedora's menu
    entries as they were at each snapshot.
  - **Going back without a gap.** btrfs-patrol moves the system away, then puts
    the copy in its place: a power cut in between left no system. `lux-back` makes
    the copy first and lets the two change places in one step. Around that step
    the start menu's default is the chosen snapshot, which finishes the job by
    itself.
  - **The right kernel:** one the snapshot has the modules of, as the new default.
    Only one whose files are whole: `lsinitrd` reads the initramfs to its end, and
    the kernel is compared with the package's. If there is none, nothing is changed.
  - **Spare kernels** in `/boot/lux-back`: each one that has started, for as long
    as a snapshot needs it. `/boot` itself isn't in the snapshots. If 200 MB wouldn't
    stay free there, there is no copy, and a message at login says so.
  - **Not while packages are changing:** going back refuses while dnf, a software center or
    rpm is at work, and the daily snapshot waits.
  - **A message on the desktop,** as at a text login: this is a snapshot, or the last
    update was cut off, and what to type.
  - **Room:** what dnf and software centers download is in subvolumes of its own, which
    snapshots leave out; one had kept 700 MB of it. What a change replaces stays:
    660 MB after a full `dnf upgrade` (172 packages).
  - **Which ones stay:** the first snapshot after each start has the system as it had
    just started. Of those, five stay, and small changes don't push them out. Of the others,
    the last seven changes and three daily ones. Below 4 GB free the oldest go, down to
    three; below 1 GB, all but the newest and two of those first ones. Nothing is
    deleted before someone says yes to dnf. What going back kept stays until
    `sudo lux-back delete NUMBER`.

`sudo lux-back setup`, once after installing, makes the subvolume `snapshots` with
its line in `/etc/fstab` (`nofail`, so the system also starts without it), and turns on the daily one. It needs the disk as
Fedora's installer makes it: Btrfs with the subvolume `root`, and GRUB.

It is Python, and GPL-3.0-or-later, because btrfs-patrol is and it uses its code.

`sudo dnf remove lux-back btrfs-patrol` leaves the snapshots, their menu entries,
`/boot/lux-back`, `/boot/grub2/custom.cfg` and the line in `/etc/fstab`. Delete the snapshots before, with
`lux-back delete`.

### The test VM

Regular Fedora 45, put on an empty disk by Fedora's own installer with
`kickstart.cfg`: the disk layout of Fedora Workstation, text only.

```sh
image/fedora/lux-back/build.sh    # the two packages
image/fedora/vm.sh install        # 6 to 10 minutes; the first start does it too
image/fedora/vm.sh headless && image/fedora/vm.sh wait
image/fedora/vm.sh packages       # install the two in it
image/fedora/vm.sh lux            # Lux, from build/rpms (build-rpms.sh); restarts into it
image/fedora/vm.sh ssh            # user "test", password in .fedora-vm/password
```

`image/fedora/vm.sh help` lists the rest: a window, cutting the power, and keeping
the disk under a name to come back to. Alex's laptop has three: `ready` (Fedora with the
way back), `lux` (updated, with Lux, Calendar and Contacts, nobody logged in yet) and, in a
copy of that VM, `preview` (with the preview apps and Google Drive too). Calendar there is Fedora's
51.0 with one upstream fix (merge request 920), without which it can crash in week view.

### The way back: tried, and not

In this VM, on aarch64. First round, on 2026-12-25, with an older `lux-back`.
Each time `/home` was complete (207 files with checksums), and the system also started untouched the next time.

- **Undo a package; a new kernel and back; a complete `dnf upgrade` (172
  packages), back and forward again; back several times in a row:** one command
  and one restart each.
- **A package that breaks the start** (masked units, half an initramfs), and `rm
  -rf` of `/usr/lib/systemd` and of `/etc`: none of them started. Rescued from the
  menu, by typing only.
- **Power cut before each of the 38 steps of going back** over a new kernel:
  always a whole system, the old one up to step 13 and the chosen one from 14 on.
  Twelve times it started the snapshot first, finished, and restarted by itself.
- **Power cut during an update**, at three moments: the old kernel starts, a
  message at login says what happened, and going back leaves `dnf check` clean.
- **btrfs-patrol's own rollback, cut where no system was left:** an emergency
  shell; rescued from the menu with the same command.
- **No snapshot possible**, six ways (no `/.snapshots`, `/boot` full, broken
  settings, …): dnf refuses. So do dnf5daemon and PackageKit, which software
  centers use, with the reason (tried by their commands, not in a window).
- **A nearly full disk:** old snapshots go first; going back works with 60 MB
  left. At 0 bytes it says to delete files first.
- **The daily snapshot,** by moving the clock: it comes, with its menu entry, and
  three stay.
- **A new `libzstd` without its `zstd`**, which breaks each new initramfs: a
  warning, and the old kernel stays the default. The new kernel then needs `sudo
  dnf reinstall kernel-core` after the repair.

Second round, on 2026-12-26, after someone had tried to break it. Each case below failed
before, and works now. After most of the returns someone also logged in to Lux.

- **A package that puts a wrong kernel argument into every menu entry**: Fedora's three
  entries don't start, the snapshot does, and after going back they all start again.
- **A graphics driver that switches off the built-in one:** its arguments go away with
  it, and come back when going forward again.
- **A damaged initramfs without room for a spare copy:** dnf's output says so, the
  computer starts the older kernel, and going back stays with that one.
- **Going back while dnf runs** is refused. **The daily snapshot during an update** waited
  half a minute, then held the finished one.
- **A bad update and 14 small changes:** the snapshot from before it is still there.
- **700 MB free:** "no" to dnf deletes nothing. After a bad update and two more
  changes, two snapshots from before it were left.
- **A swap file in the system's subvolume:** dnf still refuses, and now says which file and what to
  do. With one made that way, dnf, going back and the swap file itself work.
- **SELinux told to label all files again,** then an update that breaks the start.
- **The snapshots' subvolume deleted:** the system starts, dnf refuses, and `sudo lux-back setup` repairs it.
- **A note about going back that can't be read:** the next restart is into the normal system.

Repeated with the changed `lux-back`: a new kernel and back; two updates in a row that
break the start; and a power cut before 12 of the 52 steps of going back.

Known limits:

- **GRUB itself:** a package that damages it leaves no menu. That needs a USB stick:
  the EFI partition isn't in the snapshots.
- A driver's arguments are in Fedora's entries until going back: "older kernel" in the
  menu isn't a way out then, only a snapshot is.
- "Has started" means as far as the services before the login screen. A desktop that is broken counts too.
- Each time of going back keeps one more whole system until someone deletes it.
- If `lux-back` or Python is broken, dnf refuses every change with a technical message.
  A snapshot from the menu brings the system back.
- dnf in a started snapshot changes nothing, but only speaks of missing rights.
- A user added after the snapshot is gone after going back, and the number is free: a
  new user could get it and with it the old one's files. `lux-back` prints the command that
  adds the same user with the same number.
- The files of a package that deletes something in `/home` are gone: that needs a backup.
- btrfs-patrol is young, by one author, and runs as root.
- In a started snapshot the system can't be written to, and `auditd` fails there.
- On a computer with a second system, going back makes Fedora the default.
- Device tree files of a removed kernel aren't restored (some ARM computers).

Still to decide: whether `/var` should go back with the system.

Not tried: a real computer, x86_64, an encrypted disk, a real Nvidia card, a Fedora
release upgrade, a new version of GRUB or btrfs-patrol, a real `/boot` of 1 GB.
QEMU keeps what the system has written, so a drive that loses its cache in a power cut
wasn't tried either.

## Both together in the VM

Tried on aarch64, on 2026-12-25 and 26, by looking at the VM's screen. Going back was done as a
person would: the start menu, the login screen, a terminal in Lux. Only the power cut while going
back, and undoing a change made while restarting, were done by a script.

**Update everything first,** and restart: `sudo dnf upgrade`. On a Fedora as its installer
leaves it, installing a package that needs a newer kernel (here an akmod of RPM Fusion) brought a new
`libzstd` without its `zstd`, so the new kernel got no initramfs, and only half of the kernel's
packages, without most drivers. `lux-back` kept the old kernel as the default. `sudo dnf upgrade`
and `sudo dnf reinstall kernel-core` repaired it.

What worked:

- **Installing Lux** on a Fedora without a desktop: about 2 minutes, `dnf check` clean, no failed units.
- **The desktop:** startup and shutdown screen, login, panel, dock, launcher, Files,
  terminal, Settings with Online Accounts as far as Google's sign-in page in Brave, password window,
  lock screen, sound, wired network. SELinux enforcing, without denials.
- **A snapshot started from the menu,** which can't be written to: login screen and desktop work.
- **Lux's own gtklock:** the lock screen refuses a wrong password and takes the right one.
  With `lux-gtklock` gone, Fedora's takes over with the same look. Ctrl+Alt+Backspace asks before logging out.
- **A Lux update whose Wayfire doesn't start:** the login falls back to gtkgreet. Back from the menu.
- **An update that breaks the start:** the startup screen stays on for ever and says nothing.
  Switching off and on brings the menu; back from there.
- **A new kernel, and back.** **Power cut during an update,** and once more while going back.
- **Changes made while restarting** (`dnf install --offline`), and back.
- **Any package:** htop, Mullvad from its own repository (`/opt`, a service), a package in RPM's new format 6, an
  akmod (see above; its module loads), and removing `nano`.
- **GNOME Settings beside Lux's:** both open and work. Only Lux's is in the launcher.
- **Removing Lux in a terminal on Lux:** the session goes on, the next start has a text login,
  and `sudo lux-back` there brings Lux back.

Different from the image, besides [the list above](#what-is-different-from-the-image):

- Not here: bootc, rpm-ostree, podman, toolbox, and the server and cloud tools of `fedora-bootc`.
- Only here: compressed swap in memory (zram), the audit service, and packages Fedora
  recommends and the image leaves out (Evolution's data server, `cups-browsed`,
  ImageMagick, …).
- Undoing an update: from the start menu on both. The image goes back as a whole;
  here it's the snapshot, and what `/var` had gained since goes with it.

Not good yet:

- When the start hangs, nothing on the screen says to switch off and on, or tap F8.
- The snapshots' names are what dnf changed first, so "before upgrade dbus-libs, …"
  for a full update.

Not tried: a finished sign-in to Google, a real computer, Wi-Fi, Bluetooth, printers, a fingerprint,
suspend, x86_64, an encrypted disk, a software center's window.
