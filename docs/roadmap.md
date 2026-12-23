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
- Wallpaper: one built-in image, and choosing your own or an accent color on
  the Appearance page in Settings, done 2026-12-22. Still open: more built-in
  wallpapers, one per monitor.
- Launcher: Vicinae, with themes from the palette, Super+Space and the Apps
  button (replaced our own launcher on 2026-12-21).
- Dock (`lux-dock`): done 2026-12-22. Still open: window previews, a trash.
- Several screens: done 2026-12-22. A background, a panel and a dock on each,
  also when screens come and go. Still open: trying it on real monitors.
- OSD (volume, brightness): done 2026-12-22. The media keys run
  `lux-shell volume up` and the like, handled by the running shell.
- Notifications (`lux-notifications`): done 2026-12-22. Banners, and a pane
  with a calendar that opens from the date. Still open: keeping them across
  restarts, sounds, replying from a banner.
- Command center and notification pane: one look and one kind of window, done
  2026-12-22. Still open: asking for a new Wi-Fi network's password, a card
  for what's playing.
- Screenshots and recordings (`lux-capture`): done 2026-12-22, with Satty as
  the editor, and a page in Settings. Still open: a recording that follows its
  window, one capture across several screens.

## Phase 2 · Session components (done, but for what is still open below)

- Session `.desktop` file and startup script in `session/` that start Wayfire
  and `lux-shell` together. Started early, 2026-12-20: a "Lux (dev)" session
  for `luxdev` (`session/install-dev.sh`), alongside the Phase 1 work.
- Crash recovery: the panel, the dock, the notifications and Vicinae run as
  systemd user units that restart (`session/systemd/`), written 2026-12-22.
  Still open: a scope of its own for each app the dock starts.
- Password prompts (mate-polkit) and the lock screen (gtklock, swayidle):
  written 2026-12-22, with a Lock Screen page in Settings. Still open: an agent
  of our own with libadwaita.
- Apps that open at login (XDG autostart) and the low battery warning: done
  2026-12-22. Still open: a page in Settings to list and switch the apps.
- Portals (`session/portals/`): done 2026-12-22. File picker, screenshots,
  screen sharing, default apps. Still open: sharing one window, showing that the
  screen is being shared, and the file picker for X11 programs ("Known bugs").
- Display scale (`lux-displays`): done 2026-12-22, chosen for each screen or set
  in `displays.ini`. A Displays page: done 2026-12-23. Still open: quarter
  turns ("Known bugs"), mirroring, night light.
- Settings app: a trial of a patched GNOME Settings (`settings/`), written
  2026-12-22, with Dock, Lock Screen and Screen Capture pages. It goes on
  (`settings-trial.md`).
- Mouse, touchpad and keyboard settings (`lux-bridge`): done 2026-12-22. Still
  open: a page for shortcuts, input methods.
- Real-session tests as the separate `luxdev` user, never the main account.
- Host changes for it: the `luxdev` user, the session's runtime packages and
  the session `.desktop` file (the list is in the root `CLAUDE.md`).
- Likely the point where Meson wraps Cargo, once there are data files to
  install (see the plain Cargo decision).

## Phase 3 · bootc image on Fedora Atomic (current)

- A first image: done 2026-12-23. `image/Containerfile` puts all of Lux on
  `fedora-bootc`, and it starts in a VM to a login screen and a working session
  (`image/README.md`). Still open: aarch64, real hardware, updating an
  installed system.
- The login screen (`lux-greeter`, which looks like the lock screen) and the
  startup screen (Plymouth): done 2026-12-23. Still open: the user's own
  wallpaper on the login screen, turning its screens off after a while,
  fingerprints, a screen reader, trying both on real hardware.
- From the login screen to the desktop without a gap: done 2026-12-23, in a VM. To
  look at on real hardware: whether the screen flickers when the session's Wayfire
  takes it over, NVIDIA's driver, two graphics cards.
- A first-start setup of Lux's own. It should teach Cmd/Super+Space, which
  Vicinae's own first window did: new users don't see that one.
- Before the image is shared with anyone:
  - Brave's terms on preinstalling it.
  - Where updates come from (`bootc switch`), and trying one.
  - An installer that creates a user. The image has none.
  - Sleep when idle on battery: today the screen locks and goes dark, and the
    computer stays on.
- Wine and Proton, up to date and configured, so Windows games and programs
  (AmpliTube is the test) run out of the box. See `decisions.md`. To solve with it:
  - A guitar or a gamepad doesn't count as input, so the screen locks while
    someone plays.
  - The tray has no XEmbed, which Wine's tray icons use.
  - X11 windows are soft on scaled screens (`session/README.md`, Displays).
- Sound for hi-fi listening and musicians' work: done 2026-12-23
  (`session/sound/`, Settings > Sound). Still open: trying it on a real interface
  and Bluetooth headset, and full processor speed by itself while a musician's
  program runs. qpwgraph and Guitarix are in the image. See `decisions.md`.
- Build and test only in a VM: `image/build.sh`, then `image/vm.sh`.

## Phase 4 · Own repo and installer (only if people use the spin)

- Own package repo and installer.
- Before the first public package or image: settle the final name, since IDs,
  config paths and package names need migration code after that.

## Known bugs

### Nothing with blur shows on a screen turned by a quarter

Found 2026-12-23 with Wayfire 0.11.0.

- **What is seen:** on a screen turned by 90 or 270 degrees the dock is gone. The
  notifications, command center, OSD, dialogs and launcher have the same blur, so
  they should be too; only the dock was tried. The panel and the wallpaper are
  there. 180 degrees works.
- **Cause:** `render_target_aligned_orthographic_projection` in Wayfire's
  `src/core/opengl.cpp` takes the buffer's width and height as they are before the
  turn, so the blur plugin draws outside the screen.
- **Fix:** swap the two for a quarter turn. A few lines, tried: the dock is there
  again. Lux doesn't carry patches for Wayfire so far.
- **Until then** the Displays page, `lux-bridge` and `displays.ini` take no quarter
  turns. `transform` in `wayfire.ini` still does.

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
