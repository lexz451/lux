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
- OSD (volume, brightness): done 2026-12-22. The media keys run
  `lux-shell volume up` and the like, handled by the running shell.
- Notifications (`lux-notifications`): done 2026-12-22. Banners, and a pane
  with a calendar that opens from the date. Kept across restarts
  and logins, sounds, and replying from a banner: done 2026-12-23.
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
  (gtklock, swayidle): written 2026-12-22, with a Lock Screen page in Settings.
- Apps that open at login (XDG autostart) and the low battery warning: done
  2026-12-22, with a Startup Apps page in Settings to switch them.
- Portals (`session/portals/`): done 2026-12-22. File picker, screenshots,
  screen sharing, default apps. Sharing one window works, and the panel shows
  every capture (2026-12-23). Still open: the file picker for X11 programs ("Known bugs").
- Display scale (`lux-displays`): done 2026-12-22, chosen for each screen or set
  in `displays.ini`. A Displays page: done 2026-12-23. Mirroring and night light:
  done 2026-12-24. Still open: turning a screen sideways ("Known bugs"), and looking
  at both on real screens, night light's colors first.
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
- Sleep when idle on battery: done 2026-12-24 (`session/README.md`, "Lock screen").
  Still open: trying it on a laptop.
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
- Later, in the notification pane: events in the calendar, once Lux has a calendar
  app, and the weather for a city the user picks.
- A first-start setup of Lux's own. It should teach Cmd/Super+Space, which
  Vicinae's own first window did: new users don't see that one.
- Before the image is shared with anyone:
  - Brave's terms on preinstalling it.
  - Where updates come from (`bootc switch`), and trying one from there.
  - An installer that creates a user. The image has none.
- Wine and Proton, up to date and configured, so Windows games and programs
  (AmpliTube is the test) run out of the box. See `decisions.md`. To solve with it:
  - A guitar or a gamepad doesn't count as input, so the screen locks while
    someone plays.
  - The tray has no XEmbed, which Wine's tray icons use.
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

## Known bugs

### Nothing with blur shows on a screen turned sideways

Found 2026-12-23 with Wayfire 0.11.0. We wait for Wayfire (`decisions.md`,
"Displays page").

- **What is seen:** on a screen turned by 90 or 270 degrees, everything blurred is
  gone. Seen with the dock. The notifications, command center, OSD, dialogs and
  launcher have the same blur, so they should be gone too. The panel and the
  wallpaper are there, and 180 degrees works.
- **Cause:** `render_target_aligned_orthographic_projection` in Wayfire's
  `src/core/opengl.cpp` takes the size before the rotation, so the blur plugin
  draws outside the screen.
- **Fix:** not in Wayfire yet. Tried on 0.11.0, the dock is there again at 90
  degrees:

  ```diff
  --- a/src/core/opengl.cpp
  +++ b/src/core/opengl.cpp
  @@ -366,8 +366,15 @@ glm::mat4 wf::gles::render_target_orthographic_projection(const wf::render_targe
 
   glm::mat4 wf::gles::render_target_aligned_orthographic_projection(const wf::render_target_t& target)
   {
  +    // The size before the output's transform, which gl_to_framebuffer applies.
  +    auto size = target.get_size();
  +    if (target.wl_transform & WL_OUTPUT_TRANSFORM_90)
  +    {
  +        std::swap(size.width, size.height);
  +    }
  +
       return render_target_gl_to_framebuffer(target) *
  -           glm::ortho(0.0f, (float)target.get_size().width, (float)target.get_size().height, 0.0f) *
  +           glm::ortho(0.0f, (float)size.width, (float)size.height, 0.0f) *
              glm::scale(glm::mat4(1.0), glm::vec3(target.scale, target.scale, 1.0)) *
              glm::translate(glm::mat4(1.0), glm::vec3(-target.geometry.x, -target.geometry.y, 1.0));
   }
  ```

- **Is it in a new Wayfire?** Look at that function under the release's tag: it has
  to swap width and height for a sideways `wl_transform`. Then try it: `transform = 90`
  in an `[output:NAME]` section of `wayfire.ini`, which Lux doesn't refuse. The dock
  is there.
- **Once it is,** take out the refusals: `is_transform` in
  `compositor/plugins/lux-displays/settings.cpp`, `quarter` in
  `shell/src/bridge/displays.rs`, and the shorter list of rotations in
  `settings/patches/0009-Set-up-displays-through-Lux.patch`, with their tests and
  the lines in `session/README.md` and `settings/README.md`.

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
