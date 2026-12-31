# Roadmap

The development phases, in order. Finish one before starting the next, and
don't build ahead of the current phase. Settled choices and their reasons are
in `decisions.md`.

## Phase 0 · Foundations (done)

- Repo layout: `shell/`, `theme/`, `session/`, `image/`, `docs/` (PR #1).
- Theme generator: `theme/palette.toml` → `theme/generate.py` (Python,
  standard library only) → `gtk.css` plus labwc light and dark themes (PR #2).
- Language: Rust for the shell (PR #3).
- Dev setup: `lux-dev` Toolbx with labwc running nested in GNOME (PR #4).
- Shell scaffold: `lux-shell`, an empty layer-shell top bar, built with plain
  Cargo and run nested in labwc on Fedora 45 (PR #5).

## Phase 1 · Shell (done, but for what is still open below)

Built nested in the host's desktop session, in `lux-dev`.

- Check the generated theme in the nested session: `gtk.css` is picked up by
  the panel and apps.
- Compositor switched from labwc to Wayfire on 2026-12-20. Wayfire 0.11 is
  built from source (`compositor/build.sh`), and the `lux-decoration` plugin
  draws libadwaita-style title bars for apps that don't draw their own (see
  `decisions.md`).
- Panel: build out the top bar.
- Wallpaper: five built-in ones, two of them with a dark version, and choosing your
  own or an accent color on the Appearance page in Settings, done 2026-12-23. One per
  monitor is left out: it needs a page of its own in Settings, a picture in memory for
  each screen and the panel's text color measured for each, for something few would use.
- Launcher: Vicinae, with themes from the palette, Super+Space and the Apps
  button (replaced our own launcher on 2026-12-21).
- Dock (`lux-dock`): done 2026-12-22, with a trash and previews of an app's windows since
  2026-12-23.
- Several screens: done 2026-12-22. A background, a panel and a dock on each,
  also when screens come and go. Still open: trying it on real monitors.
- OSD (volume, brightness): done 2026-12-22. Since 2026-12-27
  the running shell gets the keys from Wayfire, and no program starts for one.
- Notifications (`lux-notifications`): done 2026-12-22. Banners, and a pane
  with a calendar that opens from the date. Kept across restarts
  and logins, sounds, and replying from a banner: done 2026-12-23.
- Top bar: a controls icon with a menu for power, a pane for the weather, and what's
  playing with a pane of its own, done 2026-12-29 (decisions), also keys for the
  command center and the notifications. Still open: trying it beside a real notch.
- Command center and notification pane: one look and one kind of window, done
  2026-12-22. The notification pane as separate groups, which a banner becomes
  part of: done 2026-12-23. Joining a new Wi-Fi network with its password, and a card for what's
  playing: done 2026-12-23.
- Screenshots and recordings (`lux-capture`): done 2026-12-22, with Satty as
  the editor, and a page in Settings. A window's recording follows it
  (2026-12-23). Not planned: one capture across several screens (decisions).

## Phase 2 · Session components (done, but for what is still open below)

- Session `.desktop` file and startup script in `session/` that start Wayfire
  and `lux-shell` together. Started early, 2026-12-20: a "Lux (dev)" session
  for `luxdev` (`session/install-dev.sh`), alongside the Phase 1 work.
- Crash recovery: the panel, the dock, the notifications and Vicinae run as
  systemd user units that restart (`session/systemd/`), written 2026-12-22.
  Each app the dock or Vicinae starts has a systemd scope of its own, 2026-12-23.
- Password prompts (`lux-polkit`, our own since 2026-12-23) and the lock screen
  (gtklock, swayidle): written 2026-12-22, with a Lock Screen page in Settings. gtklock
  5.0.1, built by Lux: done 2026-12-25.
- **A lock screen of Lux's own in GTK4** (`lux-locker`): written 2026-12-28, behind a line in
  `lock.ini` that is off (`session/README.md`, "The new lock screen"). gtklock's author says that 5.x is probably
  its last release; it stays as what the new one falls back to. Wrong passwords, crashes and
  screens that come and go are tested without a real screen (`dev/check-lock.sh`). On in Alex's session on the
  MacBook since 2026-12-29, where locking and unlocking work. **Before it's the
  default:** a real sleep, fingerprint reader and monitor, and some days of use. Then a decision on whether
  the login screen's styles still have to come from gtklock's.
- Apps that open at login (XDG autostart) and the low battery warning: done
  2026-12-22, with a Startup Apps page in Settings to switch them.
- The power button and Ctrl+Alt+Backspace ask first, and the apps are asked to close
  before the session ends: done 2026-12-25. Still open: trying a real power button, and
  waking a laptop with it.
- Portals (`session/portals/`): done 2026-12-22. File picker, screenshots,
  screen sharing, default apps. Sharing one window works, and the panel shows
  every capture (2026-12-23). Still open: the file picker for X11 programs ("Known bugs").
- Display scale (`lux-displays`): done 2026-12-22, chosen for each screen or set
  in `displays.ini`. A Displays page: done 2026-12-23. Mirroring and night light:
  done 2026-12-24. Turning a screen sideways: done 2026-12-25. Still open: looking at
  all three on real screens, night light's colors first, and the login screen, which
  doesn't know how a user's screen is turned.
- Settings app: a trial of a patched GNOME Settings (`settings/`), written
  2026-12-22, with Dock, Lock Screen, Screen Capture and Startup Apps pages. It
  goes on (`settings-trial.md`).
- Mouse, touchpad and keyboard settings (`lux-bridge`): done 2026-12-22.
  Shortcuts page: done 2026-12-23. Typing Chinese, Japanese and Korean, with IBus:
  done 2026-12-24, on the image. Still open: trying it with a real keyboard.
- Real-session tests as the separate `luxdev` user, never the main account.
- Host changes for it: the `luxdev` user, the session's runtime packages and
  the session `.desktop` file (the list is in the root `CLAUDE.md`).
- Likely the point where Meson wraps Cargo, once there are data files to
  install (see the plain Cargo decision).

## Phase 3 · bootc image on Fedora Atomic (current)

- A first image: done 2026-12-23. `image/Containerfile` puts all of Lux on
  `fedora-bootc`, and it starts in a VM to a login screen and a working session
  (`image/README.md`), on x86_64 and aarch64. Updating an installed
  system and going back: tried in a VM 2026-12-23, with a small change. Still open:
  real hardware, an update with a new kernel, and Macs, which come last (Alex,
  2026-12-23).
- The login screen (`lux-greeter`, which looks like the lock screen) and the
  startup screen (Plymouth): done 2026-12-23, with the screens off after a while, the
  user's own wallpaper on the login screen, and fingerprints there and on the lock
  screen. Still open: trying all of it on real hardware, with a real fingerprint
  reader too.
- Sleep when idle on battery: done 2026-12-24 (`session/README.md`, "Lock screen"), and off
  by default since 2026-12-25, until Alex has seen their laptop wake from it. To try: an evening
  with `sleep-on-battery=60`. If it wakes each time, 900 becomes the default again, in
  `session/lux-lock` and `settings/pages/src/lock_config.rs`.
- A screen reader (Orca), as one piece of work, not started (Alex, 2026-12-23). A
  button on the login screen alone would leave a blind user without one afterwards.
  - Orca on the image: 18 packages with speech and braille, 22 MB to download, 93 MB
    installed. While on, about 130 MB of memory with the speech.
  - Its keys: on Wayland Orca gets the keyboard only through
    `org.freedesktop.a11y.Manager` on the session bus, which Wayfire hasn't. Without
    it, its own commands and reading typed keys shouldn't work (by the code). A
    Wayfire plugin could offer it.
  - The switch in the session: nothing in Lux starts Orca. Its `orca.service` could.
  - The button on the login screen, whose session has an accessibility bus already,
    and sound for the user `greetd` (not tried).
- From the login screen to the desktop without a gap: done 2026-12-23, in a VM. To
  look at on real hardware: whether the screen flickers when the session's Wayfire
  takes it over, NVIDIA's driver, two graphics cards.
- Mail, calendar and weather: Penguin Mail, Din and Kiwi Weather, built with Lux's patches
  2026-12-25, and on the image since 2026-12-26 with calendar events and Google Drive in Files
  (behind its switch). Still open: signing in with a real Google account. What is left to try
  is in `apps/README.md` and `apps/google-drive.md`. Hyperbox in place of Penguin Mail: considered and put on
  hold (Alex, 2026-12-28). It doesn't use the accounts from Settings, and sends usage data unless that's turned off.
- Alex's second visual change list: near black with pastel accents and no light
  style, see-through app windows behind a switch, an unlock fade, Vicinae built by Lux, events in the calendar and the weather for a
  city the user picks. Built 2026-12-26, and seen in nested and headless
  sessions and in the image's VM (`visual-changes.md`). Still open:
  - Trying it in `luxdev`'s session and on a real screen: the look, a real unlock,
    a suspend by lid and from the menu, events and weather with real accounts, and
    the cost of see-through windows on battery.
  - The image: built stage by stage on aarch64 and started in a VM, where login,
    panel, panes, lock, fade and the units work. On x86_64 built in one go
    2026-12-26.
  - For `luxdev`, `lux-events` must be built against the host's release of Evolution
    Data Server: `apps/build-luxdev.sh` does that, with the calendar, mail and weather apps.
- A first-start setup of Lux's own (`lux-welcome`): done 2026-12-28. Three pages at a new
  user's first login: shortcuts as on a Mac and their switch, the launcher's keys, and the
  accent color with the way to Settings. Still open: seeing it at a real first login, on the
  image.
- Before the image is shared with anyone:
  - Brave's terms on preinstalling it.
  - Where updates come from (`bootc switch`), and trying one from there.
  - An installer that creates a user. The image has none.
- Wine and Proton, up to date and configured, so Windows games and programs
  (AmpliTube is the test) run out of the box. See `decisions.md`. To solve with it:
  - A guitar or a gamepad doesn't count as input, so the screen locked while
    someone played: built 2026-12-30 (`session/README.md`, "Lock screen"), and Alex played a
    real guitar past the lock time that day. Still open: a real gamepad, tested only with a made-up one.
  - Tray icons of Windows programs: built 2026-12-30 (`decisions.md`). Still open: a real program with one, the menu's
    look (Windows' own, small on scaled screens), and that an icon may stay away after a crash of the bridge.
  - X11 windows are soft on scaled screens (`session/README.md`, Displays).
- Sound for hi-fi listening and musicians' work: done 2026-12-23
  (`session/sound/`, Settings > Sound). Still open: trying it on a real interface
  and Bluetooth headset, and full processor speed by itself while a musician's
  program runs: Alex first tries Guitarix on a real interface with Balanced
  (`decisions.md`, "Full processor speed for music waits for a real interface").
  qpwgraph and Guitarix are in the image. See `decisions.md`.
- Build and test only in a VM: `image/build.sh`, then `image/vm.sh`.

## Phase 4 · Own repo and installer (only if people use the spin)

- Own package repo and installer.
- Before the first public package or image: settle the final name, since IDs,
  config paths and package names need migration code after that.

## To fix next

Asked for by Alex on 2026-12-28 and 2026-12-29.

### A family of icons

Decided 2026-12-29 (`decisions.md`, "App icons on tiles"). Each step works alone.

1. **App icons on tiles:** built 2026-12-29 (`lux-tiles`). Alex has seen them on a real screen, and they're good. Still open: some days of use, a first login on the image, and the logos, before anything is published.
2. **Folders, file types and drives**, folders in the accent color: built 2026-12-29 (`theme/README.md`, "Folders and
   files"). Alex has seen them on a real screen, and they're good. Still open: real drives and phones.
3. **Symbols** for the panel, menus and buttons, in one line width: built 2026-12-29, before step 2, because Alex saw
   Adwaita's in the command center (`theme/README.md`, "Symbols"). Alex has seen them on a real screen, and
   they're good. Still open: the lock and login screens on the image.

### A faster Alt+Tab: what is left to try

Built 2026-12-28 as the `lux-switcher` plugin (`compositor/README.md`), tested in headless sessions
(`dev/bench/switcher.py`). Alex tried it on the MacBook on 2026-12-29, and it's good. Still open: the
look with see-through windows, two screens, and a real lock while it's open.

### Software: "Restart & Update" does nothing

Seen by Alex on 2026-12-29 (GNOME Software 51.1, with its dnf5 plugin). To do later. The update is downloaded and complete, but a click on
the button neither restarts the computer nor sets the update up for the next start, and Software offers the download again.

- **Likely cause, not proven:** Software asks `org.gnome.SessionManager` on the session bus to restart, and nothing in Lux has that name.
  Xfce has had the same. The program also names logind's `Reboot`; why that doesn't help here wasn't looked into.
- **Idea:** Lux answers that call itself: ask first, close the apps, restart (`shell/src/power.rs`), only in the real session.
- **Until then:** close all apps, then `pkexec dnf5 offline reboot`. It installs what Software downloaded, and worked on 2026-12-29.

### Geist: where nobody has looked yet

On the whole desktop since 2026-12-29 (`decisions.md`), and in Alex's session on the MacBook. Not seen or built with it: the
image and the RPM packages, the startup and login screens on a real start, Settings' own pages, and Din, Penguin Mail
and Kiwi Weather.

### `install-dev.sh` takes out apps this clone didn't build

- **What happens:** it removes Din, Penguin Mail, Kiwi Weather and Google Drive from `luxdev`'s home and puts back only what
  is in `apps/build/luxdev`. From a clone where `apps/build-luxdev.sh` never ran, they're gone, without a word. Mails, events and
  accounts stay.
- **Until then:** run `apps/build-luxdev.sh` first.
- **What could fix it:** keep the installed ones and say so when the folder is missing, with an option to take them out.

### `dev/check-lock.sh` sometimes fails before its first case

Seen once, 2026-12-29: `rpm` ended with status 3 while the container was starting. The next runs were fine. Cause not found.

### AirPods: they don't reach far

- **What is seen:** on the AMD workstation the sound drops out at a short distance. Battery and noise control work since 2026-12-29.
- **Tried:** none of the settings of BlueZ and PipeWire helped.
- **Next:** another Bluetooth adapter, away from the computer's case. That needs buying one.

### AmpliTube: what is left

AmpliTube itself plays on Lux since 2026-12-28 (`amplitube-reference.md`).

- **The plugin in a music program (DAW):** not tried. First choose one, then its VST3 through `yabridge`, which has to match
  Wine's version: does it open, find the license, play without dropouts at 256 and 128, and end with the session.

## Known bugs

### Wayfire 0.11's screen lock leaves a gap

Found 2026-12-26. Lux's `lux-unlock` plugin closes it on our side
(`compositor/README.md`). Not reported upstream (Alex, 2026-12-26). Without that
plugin in Wayfire's list, the gap is back.

### A line of a closed pane stays on a turned screen

Found 2026-12-25 with Wayfire 0.11.0, headless.

- **What is seen:** at scale 1.67 on a screen turned by 180 or 270 degrees, one row of
  pixels of the command center's lower edge stays after it closes, until something
  is drawn there again. Not upright, at 90 degrees or at scale 2.
- **Cause:** not found. It looks like rounding in what Wayfire draws again. Its fix for
  the edges of blur (#3114, merged) was tried and doesn't help.

### A window can hang over the edge after a screen was turned

Found 2026-12-25 with Wayfire 0.11.0, headless.

- **What is seen:** a window on the right side of an upright screen stays where it was when the
  screen gets narrower: Files, 880 wide, at 399 on a screen 960 wide. Its close button
  is out of sight then. Turned back, it's where it was before.
- **Until then:** drag it by its header bar, or close it from the dock.
- **What could fix it:** `lux-displays` moving windows back inside after a screen changed.

### An X11 program's window sometimes stays away after a drop

Found 2026-12-29 with Wayfire 0.11.0 and wlroots 0.20.2, headless, on the MacBook.

- **What is seen:** something is dropped on an X11 program that closes at that moment. The next X11 program then
  sometimes runs without its window: Wayfire lists it, but not as shown. Started once more, it has one.
- **How often:** in 4 of 7 runs of `dev/bench/x11-drop.py` ("no window of x11-drop"), once with
  `lux-x11-drop` turned off, so it isn't that plugin's. Not in 28 starts without a drop before, nor in 16 where the
  program closed on a drop but nothing else was dragged before.
- **Cause:** not found.

### X11 programs get no file window from the portal

Found 2026-12-23 with Files 51.2.

- **Who:** programs that run on X11 (Xwayland) and ask the portal for a file
  window, naming their own window as its parent. Seen with a plain portal call and
  with Qt 5 when set to use the portal. Not affected: Wayland programs, and
  programs with a file window of their own, as Qt and GTK 3 programs have on Lux.
- **What they see:** nothing. No window opens, and the portal answers with code 2, no files,
  and no reason. Files crashes (`coredumpctl list nautilus`).
- **Cause:** the portal passes file windows on to Files. At its start, Files asks
  `org.gnome.Mutter.ServiceChannel` on the session bus for a Wayland connection,
  and looks for the `mutter_x11_interop` protocol only after it got one. Without
  that service it takes an ordinary connection and never looks. For an X11
  parent it uses the protocol all the same, through an empty pointer
  (`gxdp_wayland_set_x11_parent`). A trial Wayfire plugin that offered the
  protocol alone didn't help: Files never asked for it.
- **Fix:** in libgxdp, the library Files has this from: commit `744da20986d9` of
  2026-11-13. It leaves the parent out when the protocol is missing. By its code,
  the window then opens, but nothing keeps it over the program. Not tried.
- **Is it in a new Files?** Files names the libgxdp commit it is built with in
  `subprojects/libgxdp.wrap`, under the release's tag. 51.2 and the main branch
  still had `528966b82cfb`, from before the fix. Then try it: a program on X11 that
  asks the portal gets a window.
- **Once it is, Qt can have the real Files window:**
  `QT_QPA_PLATFORMTHEME=xdgdesktopportal` in place of `gtk3`, and
  `XDG_CURRENT_DESKTOP=Lux:X-GTK3`.
  - Tried: Qt 5 and Qt 6 keep `gtk3`'s colors and follow a new accent color or
    style while they run. In Qt 6, opening, saving and choosing a folder work.
  - It relies on how Qt treats a desktop name it doesn't know, so a Qt update can
    end it. See what Qt programs fall back to then.
  - `Lux` has to stay first in the list. Not checked yet with the longer name:
    which `portals.conf` is found, `OnlyShowIn=` and programs that open at login,
    Brave and Vicinae. Settings looks for `Lux` anywhere in the list.
  - Flatpak programs have `QT_QPA_PLATFORMTHEME` unset by an override. Take that
    out only if it's seen not to be needed.
  - Try Qt 5, Qt 6, a GTK 3 and a plain X11 program, at 100% and 167%.
- **If no Files release has the fix before the image is shared:** `lux-bridge`,
  already a portal backend, could take the `FileChooser` calls itself, drop an X11
  parent and pass them on to GNOME's backend. Not built.
