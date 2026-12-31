# Decisions

Newest last. Each entry: date, decision, why, alternatives considered.

## 2026-12-20 · Build a shell on labwc, not a compositor

- **Why:** stacking (not tiling), a small C codebase we can realistically fork
  later, themeable server-side decorations, and support for layer-shell for
  panels and docks.
- **Alternatives:** our own compositor on Smithay or wlroots (full control, but
  months before a usable desktop); GNOME Shell extensions (run in the current
  session, but tied to GNOME's shell and release cycle).

## 2026-12-20 · GTK4 + gtk4-layer-shell for the shell UI

- **Why:** what we know about libadwaita and GTK CSS carries straight over,
  and the shell looks consistent with the apps users run.

## 2026-12-20 · Theme through libadwaita CSS variables, not a patched libadwaita

- **Why:** a user `gtk.css` loads at the highest priority and can override
  almost anything in the built-in stylesheet. A patched libadwaita has to be
  rebuilt on every update, distro updates overwrite it, and it never reaches
  Flatpak or Snap apps, which bring their own runtime.
- **Limits:** CSS changes looks only (colors, radius, spacing, header bar
  height, button styling), not layouts or behavior. `GTK_THEME` is a debug
  tool and breaks libadwaita, so don't use it.
- **Revisit if:** we hit something the CSS really can't reach.

## 2026-12-20 · Match the SSD theme to libadwaita's header bar

- **Why:** libadwaita apps always draw their own header bar (client-side
  decorations). labwc decorates Qt, GTK3 and Electron apps itself. Without a
  match, two title bar styles sit side by side.
- **How:** one palette drives both. Use the same height, colors and button
  shapes, and set the button layout once
  (`org.gnome.desktop.wm.preferences button-layout`).

## 2026-12-20 · Distro base: bootc image on Fedora Atomic

- **Why:** CI builds the OS image from a Containerfile. Users get atomic
  updates and rollback, and our own patches get baked into the image.
- **Alternatives:** Arch + archiso + own repo (native packages and newest GTK,
  but we run a repo and fix breakage); Fedora Workstation (stable native RPMs,
  but no atomic rollback by default).
- **Against:** Atomic is built around Flatpak apps.

## 2026-12-20 · Isolated dev workflow on the daily-driver machine

- **Why:** the host is a work machine. Builds go in Toolbx (`lux-dev`),
  iteration runs nested inside GNOME, real-session tests use a separate user
  (`luxdev`), and distro-level work happens only in a VM.

## 2026-12-20 · Naming

- **Decision:** codename Lux, app ID `io.github.lexz451.Lux`, binaries
  prefixed `lux-`.
- **Why:** an Arch-based LuxOS already ships a `lux` command. The codename can
  change cheaply until the first COPR package or image is published. After
  that, IDs, config paths and package names need migration code.

## 2026-12-20 · Rust for the shell, Python for the theme generator

- **Decision:** the shell (`lux-shell`, panel, launcher, OSD, notifications)
  is written in Rust on gtk4-rs, libadwaita-rs and the `gtk4-layer-shell`
  crate. The palette-to-theme generator in `theme/` is a Python script that
  uses only the standard library (`tomllib` for the palette file).
- **Why:** Rust gives memory safety and speed for a long-running session
  process, and the GTK4 and layer-shell bindings are well maintained (Ironbar
  is a working example). The generator is a small text-in, text-out build
  step. Python already runs Meson, so it adds nothing and needs no compile.
- **Costs:** GObject subclassing in Rust is verbose and compiles are slower.
  Every crate is a dependency, so each one needs approval.
- **Alternatives:** Python + PyGObject for everything (fewest dependencies and
  fastest iteration, but weaker typing and more RAM); Vala (most natural fit
  for GObject, but a small community and an uncertain future); C (same
  language as labwc, but slow UI work and easy crash bugs).

## 2026-12-20 · Plain Cargo for the shell, no Meson yet

- **Decision:** build `lux-shell` with Cargo alone. First crates:
  `gtk4` 0.11, `libadwaita` 0.9, `gtk4-layer-shell` 0.9.
- **Why:** Meson wrapping Cargo only pays off once we install data files
  (`.desktop`, icons, session files, GSettings schemas). Until then it is an
  extra layer with nothing to do. libadwaita is in from the start because
  the libadwaita stylesheet is what reads the CSS variables our generated
  `gtk.css` sets.
- **Alternatives:** Meson driving Cargo (one build entry point and standard
  install paths, but more setup now); skipping libadwaita (fewer crates, but
  the panel would ignore the theme).
- **Revisit when:** the shell needs installed data files, or the session and
  image work needs `meson install`.

## 2026-12-20 · Real `luxdev` session on the host, with labwc installed there

- **Decision:** test Lux as a real login session ("Lux (dev)") for the
  `luxdev` user on Alex's machine, ahead of Phase 2. Install `labwc` and
  `gtk4-layer-shell` on the host from Fedora; `session/install-dev.sh` copies
  the toolbox build and the theme into `luxdev`'s home and installs the
  session file. Nested runs stay the everyday loop.
- **Why:** nested sessions share the host's D-Bus session bus, GNOME's
  settings (through the portal) and the home folder, which hid or caused
  problems (a second panel, missing icons, `cargo fmt`). A real session on
  real hardware shows Lux without GNOME underneath. labwc and
  gtk4-layer-shell are two small runtime packages, removable with
  `dnf remove`, and the host already has the same GTK and libadwaita as the
  toolbox, so the toolbox build runs there.
- **Alternatives:** start labwc from a `luxdev` toolbox at login (no host
  packages, but a compositor on the real seat from a container is unproven);
  a VM (isolated, but slow to iterate, weak graphics, virtual hardware);
  running Lux as Alex's own user (would share `~/.config` and restyle GNOME
  apps).

## 2026-12-20 · Keep windows below the panel with labwc settings, not a patch

- **Decision:** `session/labwc-rc.xml` holds labwc behavior settings the shell
  needs, apart from the generated theme settings. It sets the outer snap range
  to 36px (panel plus labwc's default 10px), so dropping a window just below
  the panel maximizes it, and screen edge resistance to 100px, so a window
  dragged by its title bar can't go up under the panel.
- **Why:** labwc measures the snap range from the screen edge, but resistance
  from the usable area (below the panel); with the pointer stopped at the top
  of the screen, a strong enough resistance can't be crossed there. Both are
  stock settings, no fork needed.
- **Cost:** both settings are one value for every outer edge, so the sides and
  bottom snap 36px in and need a 100px push to go off screen. Accepted.
- **Alternatives:** patching labwc to measure snapping from the usable area
  and clamp moves at the top (exact, but a fork for a small gain).

## 2026-12-20 · Add the gio-unix crate for the launcher's search

- **Decision:** add `gio-unix` (0.22, the same gtk-rs release as `gio`) to the
  shell. The launcher uses its `DesktopAppInfo` to read each app's Keywords,
  so searching "browser" finds Firefox.
- **Why:** since GLib 2.86, `GDesktopAppInfo` lives in gio-unix, and gtk-rs
  moved it out of `gio` into this crate. It's a thin binding from the same
  project, already linked through GLib, and brings only its own `gio-unix-sys`.
- **Alternatives:** matching on the app name and command name only (no
  crate, but misses Keywords); parsing `.desktop` files ourselves (duplicates
  what GIO already does).

## 2026-12-20 · Header bar height through CSS rules in the generated gtk.css

- **Decision:** header bars and labwc title bars are 38px instead of
  libadwaita's 46px, set by `titlebar_height` in `theme/palette.toml`. The
  generated `gtk.css` adds plain CSS rules for it (header bar `min-height` and
  vertical padding, with a variant for `.collapse-spacing` top bars), next to
  the CSS variables. Under 40px, header bar buttons and entries shrink from
  34px to 30px, and window controls take libadwaita's own compact size (a
  22px circle in a 30px button, as in its `.default-decoration` header bars).
  labwc's title bar padding and button SVGs come from the same values.
- **Why:** libadwaita has no variable for header bar height or button size.
  User `gtk.css` outranks libadwaita's stylesheet, so a few small rules are
  enough. Stays within "don't patch libadwaita".
- **Cost:** the rules follow libadwaita's selectors and spacing (button
  padding, the 3px `.collapse-spacing` padding), which can change between
  releases; check after libadwaita updates. `headerbar button` also matches
  buttons in popovers opened from the header bar, so a rule puts those back.
  Heights under 36px aren't supported.
- **Alternatives:** keep 46px (no rules, but heavier than wanted); 40px with
  libadwaita's 34px buttons (fewer rules, but not as thin).

## 2026-12-20 · Command center talks to existing system services

- **Decision:** the system icons on the panel are one button that opens a
  command center (like GNOME's quick settings): the power menu; volume,
  screen brightness and keyboard backlight sliders; and tiles for Wi-Fi,
  Bluetooth, power mode, dark style, airplane mode and do not disturb. It uses what the system already runs, with no new crates:
  volume through WirePlumber's `wpctl`; brightness read from
  `/sys/class/backlight` and set through logind's `Session.SetBrightness`;
  keyboard backlight through UPower's `KbdBacklight`; Wi-Fi through
  NetworkManager, Bluetooth through BlueZ and power mode
  through power-profiles-daemon, all over D-Bus with GIO; airplane mode
  switches off Wi-Fi, mobile broadband and Bluetooth through those same
  services (and restores Bluetooth only if it turned it off); dark style
  through GNOME's `color-scheme` setting plus switching labwc's theme in
  rc.xml; do not disturb through GNOME's `show-banners` setting, for the
  notification server Lux doesn't have yet.
- **Why:** these are the services Fedora Workstation and Fedora Atomic ship,
  and what GNOME uses. `wpctl` avoids a PipeWire or PulseAudio binding crate.
- **Nested:** the controls act on the host for real (they share its audio,
  backlight and system bus), since they're easy to undo and can't be tested
  otherwise. Dark style and do not disturb only print nested, because they
  would change the host user's GNOME settings. Power actions still only
  print nested.
- **Limits for now:** state is read when the command center opens, not
  followed live; joining a new secured Wi-Fi network needs a password prompt
  and pairing Bluetooth devices needs an agent, neither of which Lux has yet.
- **Alternatives:** PipeWire or PulseAudio crates for volume (live updates,
  but a new dependency); writing the backlight in sysfs directly (needs root
  or a udev rule).

## 2026-12-20 · System tray through StatusNotifierItem

- **Decision:** the panel is a StatusNotifierItem host: apps' tray icons
  show left of the system status icons, with left click activating the app,
  right click opening its menu (read over `com.canonical.dbusmenu` into a
  GTK popover menu), middle click and scrolling passed on. The shell runs
  the `org.kde.StatusNotifierWatcher` itself only when no one else on the
  session bus does; otherwise it registers with that one.
- **Why:** StatusNotifierItem is what current tray apps speak (Qt, Electron
  and libappindicator apps) and what other panels host (KDE, waybar). All
  of it is D-Bus, done with GIO, so no new crate. Using an existing watcher
  keeps the shell from fighting another tray over the name.
- **Nested:** the session runs on its own D-Bus session bus
  (`dev/nested.sh`), so the tray shows only apps started in it
  (`dev/in-nested.sh`), not the host desktop's.
- **Limits for now:** no icons or shortcuts in tray menu items; legacy
  XEmbed tray icons aren't supported.
- **Alternatives:** the libdbusmenu or appindicator C libraries (bindings
  plus a dependency, for a small protocol); leaving tray icons out, as GNOME
  does (but many apps then lose their only window).

## 2026-12-20 · Lean 60% cutting-edge, 40% stable

- **Decision:** when choosing between options, lean about 60/40 toward
  cutting-edge solutions over stable ones. Proposals say which side they're
  on.
- **Why:** Lux is early and needs room to iterate, including on better
  tooling for building it. Newer approaches often give that; stable ones
  keep the foundation from breaking under us.
- **Alternatives:** stable-first (safer, but locks in today's tooling early);
  cutting-edge everywhere (fast, but too much churn at once).

## 2026-12-20 · Relax the crate policy

- **Decision:** crates may be added without asking when they're widely used
  and maintained and replace code we'd otherwise write by hand (for example
  `zbus` for typed D-Bus, `system-tray`, a PipeWire binding). Each new crate
  gets an entry here. Still ask before a crate that brings its own async
  runtime or UI framework, and before any Python package.
- **Why:** the review of `main` (`docs/review-2026-12-20.md`) found the
  hand-written D-Bus code (tray, Wi-Fi, Bluetooth, brightness) is where most
  of the risky code is, and notifications, media controls, a polkit agent
  and Bluetooth pairing would each be written by hand again.
- **Alternatives:** keep asking for every crate (slower, more hand-written
  protocol code); GIO only with a typed internal layer (no new
  dependencies, but we'd maintain that layer ourselves).

## 2026-12-20 · Several processes, not one shell

- **Decision:** the desktop runs as several processes: `lux-shell` for the
  panel, launcher and command center, and separate services for parts that
  must survive a panel crash, starting with notifications. Each runs
  supervised and restarts on its own.
- **Why:** today a panic anywhere in `lux-shell` takes the whole desktop UI
  down. KDE (plasmashell as a systemd unit) and COSMIC (applets and the tray
  watcher as their own processes) split for the same reason.
- **Alternatives:** one process (simplest, but no crash isolation); a
  process per applet like COSMIC (most isolation, but much more IPC).

## 2026-12-20 · Switch the compositor from labwc to Wayfire

- **Decision:** Lux runs on Wayfire instead of labwc. The session config is
  `session/wayfire.ini` (plugins, Super for the launcher, the panel as
  autostart); log out goes through `wayland-logout`.
- **Why:** labwc rules out the effects the desktop should have: its
  maintainer declined blur in October 2026 as against the project's
  direction, and it says no to animations and has no control IPC. Forking it
  would mean writing those in C and rebasing on every wlroots release (as
  SwayFX does with a team). Wayfire is stacking-first and wlroots-based like
  labwc, so the shell's protocols (layer-shell, wlr-foreign-toplevel) work
  unchanged, and blur, animations, an overview (expo), exposé (scale) and an
  IPC are maintained plugins. A nested test on 2026-12-20 ran the unchanged
  shell on it: panel, launcher with keyboard focus, blur, overview, exposé,
  libadwaita apps. The cutting-edge pick under the 60/40 rule.
- **Costs:** Fedora ships Wayfire 0.10.1 (0.11 would need a COPR); a smaller
  team than labwc's; snapping and edge resistance from the old labwc config
  are replaced by Wayfire's own move snapping.
- **Alternatives:** stay on labwc 0.20 (stable, no effects ever); fork labwc
  with SceneFX (blur only comes cheap); KWin standalone (full effects, but
  heavy Qt dependencies and no wlr-foreign-toplevel); cosmic-comp (built
  around COSMIC's session); niri (not stacking); Hyprland (dropped from
  Fedora, frequent breakage).

## 2026-12-20 · Client-side window decorations only

Replaced the same day by "Title bars from our own Wayfire plugin" below.

- **Decision:** every app draws its own title bar, as on GNOME. Wayfire runs
  without its decoration plugin, with `preferred_decoration_mode = client`
  and `force_preferred_decoration_mode`, so apps that ask for server-side
  title bars (foot, Qt apps) draw their own too. The theme generator no
  longer writes a compositor theme; this replaces "labwc's server-side
  decoration theme must match libadwaita".
- **Why:** Wayfire's decoration plugin can't match a libadwaita header bar:
  it sizes the title from the bar height, left-aligns it, has no rounded
  corners and draws its own buttons. libadwaita, GTK3, Chromium and Electron
  apps draw their own title bars anyway, and Qt apps can with Fedora's
  `qadwaitadecorations`.
- **Alternatives:** Wayfire's decoration plugin themed from the palette (as
  above, it can't match); the pixdecor plugin (more themable, not packaged
  in Fedora); writing a decoration plugin (C++ compositor code).

## 2026-12-20 · Title bars from our own Wayfire plugin

- **Decision:** apps that draw their own title bars keep doing so
  (`preferred_decoration_mode = client`, no longer forced). Apps that ask the
  compositor for one (foot, many Qt and X11 apps) get it from
  `lux-decoration`, a Wayfire plugin in `compositor/plugins/` that draws a
  libadwaita header bar: background and shade line, centered bold title,
  circular window controls with Adwaita's icons, rounded top corners, and
  libadwaita's own window shadow (from its compiled stylesheet: `0 0 14px
  5px`, `0 0 5px 2px`, a 1px ring; lighter when unfocused). Colors and sizes
  come from `theme/palette.toml`: `theme/generate.py` writes the plugin's
  `[lux-decoration]` section. The dark style tile switches it over Wayfire's
  IPC. This replaces "Client-side window decorations only" and brings back
  matching title bars for every app, which labwc's generated theme gave.
- **Why:** the owner's goal is that every window looks like the libadwaita
  ones. Client-side-only left apps with homemade title bars (foot) looking
  off. pixdecor, tried first, got about 85% there, but its bar height is
  computed from the font and fixed in code, it rounds every corner, and it
  only takes PNG button images; matching would mean carrying patches to a
  6,000-line plugin. Our plugin is about 900 lines, starts from Wayfire's
  own decoration plugin (MIT) and draws only this look. Square bottom
  corners match libadwaita's own `.ssd-frame` rule, which is how GNOME
  draws server-side frames. The cutting-edge side of 60/40.
- **Costs:** C++ we maintain against Wayfire's plugin API, which changes
  between releases (0.10 → 0.11 did). Its drawing is plain Cairo and Pango
  with no Wayfire types (`draw.cpp`), tested by rendering previews.
- **Alternatives:** client-side only (above); pixdecor with patches;
  Wayfire's decoration plugin themed from the palette (can't match).

## 2026-12-20 · Build Wayfire from source

- **Decision:** Lux runs Wayfire 0.11.0, the current release, built by
  `compositor/build.sh` in the toolbox against Fedora's wlroots 0.20, into
  `compositor/build/prefix` (never `/usr`). Its binaries find their
  libraries relative to themselves, so `session/install-dev.sh` copies the
  folder into `luxdev`'s home. The host needs Fedora's `wlroots` package
  instead of `wayfire`.
- **Why:** Fedora 44 and 45 ship Wayfire 0.10.1, a release behind, and our
  plugin is written against 0.11's API. Plugins must be built against the
  exact Wayfire they load into, so building both together keeps them in
  step. Fedora's wlroots 0.20 is what 0.11 wants, so only Wayfire and its
  small helper libraries are built.
- **Costs:** a few minutes of build on a fresh checkout (cached in CI);
  updates are a version bump in `build.sh`. Later, the bootc image or a COPR
  package replaces the copy in a home folder.
- **Alternatives:** Fedora's Wayfire 0.10.1 (a release behind, and the
  plugin would follow it); a COPR now (packaging work before there are
  users).

## 2026-12-20 · C++ for compositor plugins

- **Decision:** code that runs inside Wayfire is C++17, in
  `compositor/plugins/`, built with Meson. Everything else stays Rust (the
  shell) or Python (the theme generator).
- **Why:** Wayfire's plugin API is C++ headers; there is no C or Rust
  binding to write against. Plugins stay small, and drawing is kept apart
  from Wayfire types so it can be tested on its own.
- **Alternatives:** none that keep the title bars in the compositor.

## 2026-12-21 · Vicinae as the launcher

- **Decision:** Lux's own launcher (`shell/src/launcher.rs`) is removed, and
  Vicinae is the launcher, integrated as a first-class part of the session:
  Wayfire starts its server (`session/wayfire.ini`), Super and the panel's
  Apps button run `vicinae toggle`, and `theme/generate.py` writes Lux light
  and dark themes for it from the palette (on top of Vicinae's bundled
  libadwaita themes) plus a `lux.json` settings file that picks them and
  hides Vicinae's tray icon. The user's `settings.json` imports `lux.json`
  and can override it. The `gio-unix` crate went with the launcher.
- **Why:** the owner's call. Vicinae is a maintained, Raycast-style launcher
  (GPL-3.0, active releases, about 11k stars) with apps, files, clipboard
  history, calculator and extensions, far beyond the app search Lux had. It
  runs as its own process, as the several-processes decision wants. The
  cutting-edge side of 60/40.
- **Costs:** not in Fedora: the toolbox uses the `quadratech188/vicinae` COPR
  its docs name, and a host or image needs it too. It's a Qt app with a
  Node runtime for extensions, so its look comes from its own theme files,
  not `gtk.css`. Its server isn't supervised yet (Wayfire's autostart
  doesn't restart it); its systemd user unit fits the supervised session
  planned next. Anonymous telemetry is on by default in Vicinae.
- **Nested development:** Vicinae keeps its socket in `$XDG_RUNTIME_DIR`,
  which the toolbox shares with the host, so a nested `vicinae server
  --replace` replaced a Vicinae running on the host (found on 2026-12-21).
  Nested sessions now run it through `dev/bin/vicinae`, with a runtime folder
  of their own, and turn off its power commands.
- **Alternatives:** keep our launcher (small, but a whole product to grow);
  Walker or Anyrun (GTK/Rust launchers with fewer features); Ulauncher
  (GTK3, older); fuzzel or wofi (plain menus).

## 2026-12-22 · OSD through lux-shell's command line

- **Decision:** the volume and brightness OSD lives in `lux-shell`
  (`shell/src/osd.rs`). Wayfire's `command` plugin binds the media keys
  (`session/wayfire.ini`) to `lux-shell volume up|down|mute` and
  `lux-shell brightness up|down`. GApplication forwards those arguments over
  D-Bus to the running shell, which changes the level (`wpctl`, logind) and
  shows the OSD. The OSD is a layer-shell overlay that takes no input.
- **Why:** the simplest path. Something has to bind the keys under Wayfire
  anyway, and the shell already sets volume and brightness for the command
  center (now shared in `audio.rs` and `backlight.rs`). No new crate, no
  new process: the roadmap puts the OSD in the shell, and it shows only
  what the shell itself just changed. The stable side of 60/40.
- **Costs:** changes made elsewhere (an app's own volume slider, `wpctl`
  in a terminal) show no OSD, as in GNOME. Each key press starts a short
  `lux-shell` process to forward it; with no shell running, the key is
  dropped. Wayfire's repeatable bindings can't be `always_` ones, so volume
  and brightness up and down do nothing while the overview, exposé or a
  drag holds input, or the screen is locked (mute still works).
- **Alternatives:** watch PipeWire and the backlight for any change (needs
  a PipeWire binding or `pactl subscribe`, and the keys still need
  binding); a separate OSD daemon such as SwayOSD (another process and
  theme to keep in step); a D-Bus call from the binding (`gdbus call ...`,
  harder to read in `wayfire.ini`).

## 2026-12-22 · Super+Space opens the launcher, not Super alone

- **Decision:** `session/wayfire.ini` binds Vicinae to Super+Space
  (Cmd+Space on a Mac keyboard). Super alone does nothing. Replaces the
  Super key from "Vicinae as the launcher". The panel's Apps button stays.
- **Why:** the owner's call, after trying the single-key binding.
- **Nested development:** Alt+Shift+Space, since GNOME keeps both
  Super+Space (input source) and Alt+Space (window menu).

## 2026-12-22 · A CC0 wallpaper built into lux-shell

- **Decision:** the desktop shows `shell/assets/wallpaper.jpg`, a photo under
  CC0 (source in `shell/assets/README.md`), compiled into `lux-shell` and
  drawn by the existing background window. The accent gradient stays behind
  it as a fallback.
- **Why:** the simplest path: no new process, and no data file for the
  session installs to place. CC0 lets the repo and a later image ship it
  without conditions. Needs GTK 4.8 (`GtkPicture`'s cover fit).
- **Costs:** the binary grows by 1.1 MB, and changing the wallpaper means a
  rebuild. A user setting can load a file instead once there are settings.
- **Alternatives:** swaybg or Wayfire's own background client (another
  process for what the shell already does); GNOME's or Fedora's wallpapers
  (CC BY-SA, which asks for credit and the same licence on changes).

## 2026-12-22 · The dock is our own, in its own process

- **Decision:** `lux-dock`, a second program in the shell's crate
  (`shell/src/dock/`), sharing window tracking with the panel through
  `src/lib.rs`. Windows come from wlr-foreign-toplevel-management. Their
  positions, which that protocol doesn't have, come from Wayfire's IPC, only
  to know when a window overlaps the dock; without it the dock makes way for
  maximized windows.
- **Crates:** `gio-unix` (desktop files; it left with our own launcher and is
  back) and `serde_json` (Wayfire's IPC, replacing hand-written JSON). Both
  are widely used and bring no runtime.
- **Session environment:** Wayfire's autostart now runs
  `dbus-update-activation-environment`, since D-Bus starts most GNOME apps
  and didn't know the session's display.
- **Why:** the libadwaita look from the same palette, and full control of
  its behavior. The cutting-edge side of 60/40.
- **Costs:** one dock, on the monitor the compositor picks. No window
  previews (they need a capture protocol) and no trash yet.
- **Alternatives:** an existing dock (another toolkit and theme to keep in
  step); the dock inside `lux-shell` (a crash in either would take both).

## 2026-12-22 · The dock follows macOS's

- **Decision:** the dock looks and behaves like macOS's default one: compact,
  floating off the bottom edge, one dot under running apps, name bubbles, no
  magnification and no hiding (windows stop above it). Both can be turned on
  in its menu. It's made of glass: translucent palette colors, with
  Wayfire's blur plugin on for `lux-dock` only.
- **Why:** Alex's choice. The blur was already loaded and costs one setting.
- **Costs:** the space the dock reserves. Blur needs Wayfire's GLES renderer;
  without it the dock is plainly translucent. A dot no longer says how many
  windows an app has; its menu does.

## 2026-12-22 · A small plugin keeps dragged windows below the panel

- **Decision:** `lux-move`, a Wayfire plugin (`compositor/plugins/`), stops a
  dragged window's top edge at the panel's bottom edge. Pushing the pointer on
  into the panel maximizes it, which Wayfire already did. It also draws the
  window behind the panel and the dock during the drag, not only after it.
- **Why:** labwc did this with its edge resistance setting, which was lost in
  the switch; Wayfire has no such option. The plugin only answers a signal of
  the drag helper that Wayfire's plugins share.
- **Costs:** it uses that helper's API, which may change between Wayfire
  releases (we pin one).
- **Alternatives:** patching or replacing Wayfire's move plugin (a fork to
  keep up).

## 2026-12-22 · Dark style works in the nested session

- **Decision:** the dark style tile also acts when `LUX_NESTED=1`, which only
  `dev/nested.sh` sets, together with the session's own D-Bus bus and
  settings. `nested.sh` puts the starting style in those settings instead of
  `ADW_DEBUG_COLOR_SCHEME`, which would override the tile. This changes
  "Nested" in "Command center talks to existing system services": there the
  setting was still the host user's.
- **Why:** switching styles is part of the everyday loop. An explicit marker,
  because without it (`lux-shell` run by hand) the setting is the host's.
- **Alternatives:** act whenever `LUX_SESSION` is unset (could change the
  host's setting).

## 2026-12-22 · systemd user units restart the panel, the dock and Vicinae

- **Decision:** in the real session, `lux-shell`, `lux-dock` and Vicinae's
  server are systemd user units, grouped by `lux-session.target`, which is
  bound to `graphical-session.target`. Wayfire's autostart runs
  `lux-session --ready`: it gives systemd and D-Bus the session's variables,
  then starts the target. When Wayfire ends, for whatever reason,
  `lux-session` stops the target and removes the variables again.
- **Restarts:** `Restart=on-failure`, one second later, at most five starts a
  minute. Not `always`: the shell and the dock exit cleanly only when another
  copy already runs or the compositor can't show them, and starting again
  fixes neither.
- **Why:** the user manager is there anyway and gives ordering, limits, clean
  shutdown and logs per process. KDE and GNOME do the same. The stable side
  of 60/40.
- **Costs:** apps opened from the dock or Vicinae belong to that unit, so
  `KillMode=process` leaves them running when it restarts. Memory pressure
  that makes systemd-oomd act on the unit would still take them all; a scope
  per app fixes that later. The units get only the variables `lux-session`
  lists, not everything the login set. Vicinae's package has a unit of its
  own, but it waits a minute before restarting.
- **Host package:** `yyjson`, approved by Alex and installed on 2026-12-22.
  The Wayfire we build links to it, so the session can't start without it;
  the toolbox has it through `yyjson-devel`.
- **Alternatives:** the shell loop the nested session uses (no limits, no
  logs, and it has to notice the session's end itself); uwsm (does this for
  any compositor, but it's one more dependency for what a short script does).

## 2026-12-22 · Notifications are our own, in their own process

- **Decision:** `lux-notifications`, a third program in the shell's crate
  (`shell/src/notifications/`), is the notification server, its banners and
  the pane. No new crates: D-Bus goes through GIO. It looks and behaves like
  macOS's Notification Center: banners at the top right, and a pane of glass
  cards that opens from the date in the panel, grouped by app, with a month
  calendar (GTK's) as its only widget.
- **Panel and pane:** the panel toggles the pane through a GApplication
  action, which GIO already carries over D-Bus, and its state highlights the
  date. If the process isn't running, a click does nothing.
- **Do Not Disturb** belongs to that process, and the command center's tile is
  a switch for it. In a real session it's GNOME's `show-banners` setting.
  Nested, it's only kept in memory, so the tile works there too without
  touching the host's setting.
- **When a banner's time is up** the notification stays in the pane, still
  open for the app, as in GNOME. With a time limit of the app's own, the app
  is told it expired and the pane keeps it as history. Transient ones go.
- **Restarting:** a systemd user unit like the dock's
  (`session/systemd/lux-notifications.service`), with `KillMode=process` for
  the same reason: a click on a notification can start an app from it.
- **Why:** the libadwaita look from the same palette, and one design with the
  dock. The cutting-edge side of 60/40.
- **Costs:** history is lost when it restarts. While the pane is open, its
  invisible window covers the screen, so the click that closes it doesn't
  reach the window under it. No links in bodies, sounds or inline replies.
- **Alternatives:** SwayNotificationCenter or mako (another toolkit or look
  and theme to keep in step); inside `lux-shell` (any app's bad notification
  could take the panel down); `zbus` (an async runtime for what GIO does).

## 2026-12-22 · Vicinae sends no usage statistics unless the user turns it on

- **Decision:** the generated `lux.json` sets `telemetry.system_info` to
  `false`. Vicinae's own default is on: once a day, at its start, a
  description of the system with an ID made for the install.
- **Why:** Lux picks the launcher and starts it, so the user never got to
  choose.
- **Turning it on:** in Vicinae's settings, or with
  `"telemetry": {"system_info": true}` in the user's own `settings.json`,
  which wins over the imported `lux.json`.
- **Alternatives:** leave Vicinae's default (sends without asking); ask at the
  first start (fairer to Vicinae, but there is no first-run screen yet).

## 2026-12-22 · Settings is a patched GNOME Settings

- **Decision:** Lux's settings app will be GNOME Settings with patches of our
  own: pages that do nothing on Lux are removed, and Lux's pages (dock,
  shortcuts, screenshots and recording, lock screen, and what comes later)
  are in the same sidebar and search. Not built yet.
- **No dead options:** a page or an option shows only once it does something
  on Lux. Displays, Keyboard and Notifications stay hidden until they do.
- **Settings come with the feature:** a new feature that can be configured
  adds its options in the same pull request.
- **First a trial:** take out the GNOME-only pages and add one real page, for
  the dock. It shows how hard the patches are to carry, and whether our pages
  can be in Rust although the app is C.
- **Why:** the pages everyone expects (network, printers, users, sound) come
  finished and in the right look, tens of thousands of lines we'd otherwise
  write. Its pages are compiled in, from one list in `cc-panel-loader.c`, so
  hiding or adding any needs a patch. The cutting-edge side of 60/40.
- **Costs:** the patches move to each GNOME release, about twice a year, and
  we build and package it. A patch doesn't make mouse, keyboard or display
  settings reach Wayfire: a service of ours still has to apply them.
- **Alternatives:** GNOME Settings unpatched with a small Lux window beside
  it (what the review in `review-2026-12-22.md` advised; it would show dead
  pages, in two windows); an app of our own (full control, but it rebuilds
  the standard pages).

## 2026-12-22 · mate-polkit asks for the admin password, for now

- **Decision:** `lux-polkit.service` runs mate-polkit's agent in the real
  session, so apps that need admin rights show a password window. It is GTK3,
  so `lux-shell` keeps `gtk-theme` on `adw-gtk3` or `adw-gtk3-dark`, following
  `color-scheme`; a theme the user picked is left alone. The stable side of
  60/40.
- **Only in Lux:** the unit belongs to `lux-session.target` and has
  `ConditionEnvironment=LUX_SESSION=1`, so it can't start in another desktop
  of the same user. The nested session has no systemd units, and nothing in
  `dev/` starts the agent: it would register for the host's login session.
- **Power menu:** Suspend, Restart and Power Off are now also offered when
  logind wants a password.
- **Alternatives:** an agent of our own with libadwaita (matches better, and
  can come later); lxqt-policykit or polkit-kde (Qt).

## 2026-12-22 · gtklock and swayidle lock the screen

- **Decision:** the lock screen is gtklock with a layout of ours
  (`session/lock/lock.ui`, after macOS's) and styles generated from the
  palette. swayidle locks when idle, before sleep and on
  `loginctl lock-session`. One script, `session/lux-lock`, holds both, run by
  `lux-lock.service` and `lux-idle.service`. The stable side of 60/40: what
  guards the computer stays on proven parts.
- **As a unit:** a crash leaves the screen locked (ext-session-lock
  guarantees it) and systemd starts another locker, without limit, which
  takes over. After a crash it comes back with gtklock's plain look, in case
  our layout or picture is the reason. `KillSignal=SIGKILL`, because gtklock
  unlocks on SIGTERM and stopping a unit must not unlock.
- **Locked means locked:** the unit counts as started once the compositor
  says the screen is locked, and swayidle holds the sleep until then.
- **Screen off** is `lux-shell screen off`, a small wlr-output-power-management
  client, so no extra package is needed. Only a locked screen goes dark. It
  watches for input itself (the `wayland-protocols` crate, already a
  dependency of `wayland-protocols-wlr`): with swayidle's `resume`, the screen
  stayed dark if something began to hold off idle meanwhile.
- **The password field shows on every screen,** from the start
  (`reveal-child` in `lock.ui`). gtklock 4 shows it only on the screen it
  picked. Many monitors drop off for a second when they wake; Wayfire stands in
  a placeholder screen, gtklock moves the field there, and it was gone with
  the placeholder. gtklock 5 fixes that, but Fedora has 4.0.0. With several
  screens gtklock still hides the field on the ones it leaves. **Changed
  2026-12-25:** see "gtklock 5.0.1, built by Lux".
- **Settings:** `~/.config/lux/lock.ini`, see `session/README.md`. Locking
  before sleep has no setting.
- **Wayfire's idle plugin** no longer starts its cube screensaver after an
  hour, and a fullscreen window alone no longer counts as activity: players
  ask for that themselves.
- **Nested:** `lux-lock` only prints. The toolbox shares the host's logind and
  user systemd.
- **Alternatives:** swaylock (no widgets, so no layout like macOS's); a
  locker of our own (nice later, but it is the wrong place to learn);
  wlopm for the screen (one more host package).

## 2026-12-22 · Portals: gtk, wlr, and Files as the file picker

- **Decision:** `session/portals/lux-portals.conf` names a backend for every
  request. gtk by default, wlr for screenshots and screen sharing, GNOME's for
  the file picker only, no Inhibit. Installed in
  `~/.local/share/xdg-desktop-portal/`, so the user's own file in `~/.config`
  wins, and later in `/usr/share` on the image.
- **File picker:** the one of Files (Nautilus): libadwaita, and the same as in
  the file manager. `xdg-desktop-portal-gnome` only passes the request on to
  Nautilus. Tested without GNOME Shell and Mutter: open, save, cancel, live
  dark style, and a crash of either program (the app gets an error, the next
  request works). It needs both packages; without the GNOME backend the gtk
  picker takes over. The cutting-edge side of 60/40.
- **Not Nautilus directly:** a `.portal` file naming Nautilus itself works
  too, but the portal then starts Nautilus at its own start and waits for it,
  while Nautilus waits for the portal's settings: 25 seconds without portals
  at each login.
- **Screen sharing:** Vicinae asks which monitor (`vicinae dmenu`, set in
  `session/portals/xdg-desktop-portal-wlr.ini`, installed as the file the
  backend reads only on Lux). Escape, or no Vicinae, shares nothing. slurp,
  the backend's default, only tints the screen without saying why. Stable
  side: wlr is what wlroots desktops use.
- **No Inhibit:** the gtk backend answers "done" to an app that wants the
  screen kept on, and does nothing without a session manager. Firefox then
  believes it and the screen locks during a video (ran). With no answer,
  Firefox uses Wayland's idle-inhibit, which holds the lock off; Brave does so
  for video anyway (ran both).
- **Gap:** apps that ask only `org.freedesktop.ScreenSaver` on D-Bus don't
  hold the lock off, such as pages that use the Wake Lock API in Brave. No
  backend in Fedora serves it for a session like ours. The smallest fix is
  for `lux-shell` to own that name and hold a logind idle inhibitor, which
  swayidle respects, for each request. Then the gtk Inhibit can be on too.
- **GTK3 dialogs** (app chooser, permission questions, printing) follow light
  and dark through the `gtk-theme` that `lux-shell` keeps (see mate-polkit
  above). `lux-session` puts the old value back at logout, since the setting
  is shared with other desktops.
- **Default apps:** `session/lux-mimeapps.list`, the apps chosen in
  `review-2026-12-22.md`. The user's `~/.config/mimeapps.list` wins.
- **Limits:** only whole monitors can be shared: Wayfire 0.11 doesn't have the
  protocols for one window. Apps ask again each time. Nothing on screen says
  that it is being shared. The screenshot question mentions privacy settings,
  which Lux doesn't have yet.
- **Alternatives:** the gtk picker everywhere (GTK3); GNOME's backend for more
  than files (it needs GNOME Shell).

## 2026-12-22 · The settings trial: patches, a toolbox and Rust pages

- **Decision:** `settings/` builds GNOME Settings 51.2.1 from its release
  archive with three patches, in a toolbox of its own (`lux-settings`). It is
  a separate app, `io.github.lexz451.Lux.Settings` (`lux-settings`). It goes
  on after the trial, whose numbers are in `settings-trial.md`.
- **Hidden things are one list**, `lux-hidden.c`, not edits in each page, so
  there is less to redo per release.
- **Lux's pages are in Rust**, one static library linked into the C app
  (cutting-edge side), and share the code that reads the settings they change.
- **Mouse & Touchpad stays hidden** until a service passes its options to
  Wayfire: today none of them does anything.
- **`gsd-rfkill` runs in the session** (`lux-rfkill.service`), GNOME's small
  daemon for radio switches: the Bluetooth page and Airplane Mode need it. The
  stable side: it exists and runs without GNOME.
- **The dock follows `dock.ini`** when something else changes it, and pins
  Lux's settings by default instead of GNOME's, which don't start on Lux.
- **Alternatives:** a fork (GNOME's source in our repo, harder to update);
  pages in C (no reason left once Rust linked); an app of our own (see
  `settings-trial.md`).

## 2026-12-22 · Screenshots and recordings: lux-capture over grim, wf-recorder and Satty

- **Decision:** one small program, `lux-capture`, with a toolbar like macOS's.
  grim takes the pictures, wl-copy keeps them on the clipboard, wf-recorder
  records and Satty edits. A key starts it and it isn't kept running. A
  screenshot is saved and copied at once; an edit replaces it and is copied
  again. **Changed 2026-12-25:** see "An edited screenshot is a file of its own".
- **Our own overlay, not slurp:** slurp can't have a toolbar, a sound menu or
  the shell's look. About 700 lines of GTK, part of which the toolbar
  needs anyway. The cutting-edge side of 60/40; grim, wl-copy and wf-recorder are
  the stable one.
- **A Wayfire plugin for windows:** Wayfire 0.11 gives other programs only
  whole screens. Cutting a window out of one takes whatever covers it and
  square corners. The plugin asks Wayfire for the window alone. Cutting-edge.
- **Recordings are WebM with VP9**, wf-recorder's default in
  Fedora, which needs nothing from outside it. Encoded on the processor:
  about 0.6 of a core for a busy 1080p screen at 60 frames a second, on
  x86_64; Lux records 30 unless told otherwise. wf-recorder 0.6.0 needs
  three options to behave: a full-range filter (its colors look washed out
  without), frames all the time (or it can't stop on a still screen), and the
  PipeWire backend (its PulseAudio one crashes on the computer's own sound).
- **Satty, pinned at v0.23.1:** a GTK4 and libadwaita app, so it takes our
  theme. Its Copy button saves too, but its Save button doesn't copy, so
  `lux-capture` copies the file when Satty closes. Built from source by
  `apps/build-satty.sh`, as Fedora doesn't package it. MPL-2.0, and a program
  of its own, so its licence doesn't touch Lux's. Cutting-edge.
- **Keys:** Print, and macOS's 3, 4 and 5 with Super+Shift, for keyboards
  without a Print key.
- **Costs:** one more app to build and update. A window's recording is of the
  place it was in and doesn't follow it. A capture is of one screen. If
  wf-recorder is killed, a recording can lose its last seconds, or all of it
  on a still screen.
- **Alternatives:** GNOME's own screenshot tool (part of GNOME Shell); Flameshot
  or Spectacle (Qt, another look); swappy (GTK3, fewer tools); gpu-screen-recorder
  (light on the processor, but depends on the GPU's encoder);
  an editor of our own (the largest part of the work, for no gain).

## 2026-12-22 · Screens get their scale from a small Wayfire plugin

- **Decision:** `lux-displays` (`compositor/plugins/`) sets each screen's scale
  when Wayfire adds it: the user's from `~/.config/lux/displays.ini`, or one
  chosen from the screen's size and resolution. Our own, so the cutting-edge
  side of 60/40; the way of choosing is Mutter's, the stable one.
- **Why a plugin:** it runs before the first frame and before any app, so
  nothing changes size at login or when a screen is plugged in. A program that
  sets the scale from outside (over IPC or wlr-output-management) comes after
  the first frames, and needs to be running for every screen plugged in.
- **100 dots per inch for monitors, not Mutter's 110:** a 27 inch 4K monitor
  gets 1.67. Mutter 51 gives it 1.5, and Alex had set 1.67 in GNOME. A 24
  inch 4K one gets 2 (Mutter 1.67) and a 32 inch one 1.33 (Mutter 1.25).
  Laptops keep Mutter's 135.
- **Two more differences:** the nearest scale is found by ratio, not by
  difference, which gives a 13 inch MacBook Air 2 rather than 1.33 when the
  strip next to its notch is in use. And screens with fewer than 1200 lines
  stay at 1, small 1080p laptops too: they'd have too little room.
- **A file of its own:** `wayfire.ini` is Lux's and gets replaced. A monitor
  goes by its name, so its scale follows it to another port. The future
  Displays page only has to write the file.
- **X11 apps stay enlarged by Wayfire**, the right size but soft. The other
  way is sharp, but apps come out at 60% of their size on such a monitor
  unless something tells each one the scale, which nothing on Lux does yet.
- **Alternatives:** kanshi (needs a rule written for each monitor, chooses
  nothing itself); a config backend for Wayfire (even earlier, but it would
  replace Wayfire's own, for no gain); fixed scales in `wayfire.ini`.

## 2026-12-22 · Panes, banners, OSD and dialogs: one blurred surface, not glass

- **Decision:** they share one look, after GNOME's with blur: a surface of the
  window color at 88%, blurred by Wayfire, with a hairline and a soft shadow,
  and lighter cards, rows and pills on it. `shell/src/surface.rs` has all the
  values. The dock stays glass. The panel's buttons are pills in every state.
- **Why:** glass let too much through to read over a busy window. At 88% the
  text keeps its contrast over pure white and pure black, in both styles.
- **The command center is a window like the notification pane**, not a popover
  (`shell/src/side_pane.rs`). On Wayfire a popover of the panel gets no
  keyboard, so Escape did nothing, and a click on the wallpaper, which belongs
  to the same program, didn't close it.
- **The wallpaper takes clicks**, so that one on it closes other apps' menus.
- **Both panes slide in and out once, just off the screen, two seconds after
  the start.** The first opening used to stand still for 0.14 to 0.21 seconds
  while GTK built its shaders. That left 111 MB of freed memory with the
  process, so `malloc_trim` gives it back afterwards. The stable side of 60/40:
  GTK's Cairo renderer needs neither, but is slower on large screens.
- **Power actions ask when something blocks them.** logind's inhibitors are
  listed with who and why; going ahead uses its skip-inhibitors flag (systemd
  257 and later, the cutting-edge side), which leaves the lock before sleep
  alone. A menu that only greys Suspend out says neither.
- **Alternatives:** glass everywhere (hard to read); an opaque popover (closes
  badly, looks like another program); a library for the blur (Wayfire has it).

## 2026-12-22 · Sound outputs: pw-dump and wpctl, no PipeWire crate

- **Decision:** the volume slider's arrow lists the outputs. `pw-dump
  --monitor` runs while the command center is open and says what there is and
  what changes; `wpctl set-default` switches, and WirePlumber moves what's
  playing. The stable side of 60/40.
- **Why pw-dump:** `wpctl` doesn't tell an output's port, so its names aren't
  the ones people know ("Headphones"), nor whether something is plugged in.
- **Costs:** `pw-dump` is in Fedora's `pipewire-utils`; without it there's no
  arrow. An output that needs another profile of its card first (HDMI on some
  computers) isn't listed. An app tied to an output by a mixer stays there.
- **Alternatives:** the `pipewire` crate (its own main loop and C headers, for
  the same data); `pactl` (one more package, and PulseAudio's view of it).

## 2026-12-22 · Lux ships Wine and Proton, ready to use (planned)

- **Decision (Alex):** the Lux image comes with Wine and Proton, kept up to
  date and carefully configured, so that Windows games *and* programs run out
  of the box. The test program for the second half is AmpliTube, a guitar
  amplifier: it needs its installer, its license activation and low-latency
  sound to work. Not started; it belongs to Phase 3, where there is an image
  to ship it in.
- **What it means, to check when it's built:** double-clicking an `.exe` or
  `.msi` installs or runs it, and the program shows up in Vicinae and the dock
  with its icon; games get Proton and its graphics layers without setup; no
  terminal and no choice of versions for the user, though one can be made per
  program.
- **What Fedora 45 has:** Wine 11.23, DXVK, winetricks, Lutris, Bottles,
  gamescope, GameMode and MangoHud. Not in its repositories: Proton,
  umu-launcher (runs Proton outside Steam), Steam, a Direct3D 12 layer
  (vkd3d-proton) and an ASIO driver for Wine.
- **To settle then:** the app people see (Bottles and Lutris exist; choose
  one rather than build one); how Proton gets updates faster than the image
  does (umu downloads it on first use, about 2.5 GB); the licences of what we
  would redistribute.
- **Limits to be honest about:** games whose anti-cheat refuses Linux won't
  run. AmpliTube works on Alex's machine, with a start script and packages
  from a COPR: `amplitube-reference.md` describes it, the setup to match. On
  aarch64 (Asahi) it needs x86 emulation as well, so that comes second.

## 2026-12-22 · Sound for hi-fi listening and for musicians (planned)

- **Decision (Alex):** sound on Lux is state of the art and complete out of
  the box, for hi-fi output and for musicians' work: recording, live effects,
  plugins, several interfaces. Not started.
- **Base:** PipeWire and WirePlumber, which Fedora already uses, with their
  PulseAudio and JACK interfaces. No second sound server.
- **Hi-fi, to check when it's built:** music plays at its own sample rate when
  the device can do it. Fedora's default doesn't: PipeWire may only use
  48 kHz, so a 44.1 or 96 kHz file is converted. Also bit depth, exclusive or
  bit-perfect output for players that ask for it, and good Bluetooth codecs
  as far as their licences allow.
- **Musicians, to check when it's built:** a guitar played through an effect
  without noticeable delay or dropouts, with a measured round trip; real-time
  priority without the user editing files or joining groups (on Fedora
  only the `pipewire` group gets the full limits); the Pro Audio profile for
  interfaces; JACK apps as they are; and Windows software through Wine at the
  same low latency (an ASIO driver, and yabridge for plugins), which is where
  this meets the decision above. `amplitube-reference.md` has a working setup:
  256 samples at 48 kHz on Fedora's normal kernel.
- **Two needs that pull apart:** small buffers for playing, large ones for
  battery life and safe playback. So it adapts to what runs, and what the user
  can choose (device, rate, buffer) gets a page in Lux Settings.
- **To settle then:** whether Fedora's normal kernel stays enough below
  that (the real-time one isn't in Fedora), which tools ship by default
  (a patchbay, an equalizer), and which are only suggested, such as a DAW.

## 2026-12-22 · lux-bridge passes input settings to Wayfire

- **Decision:** a small process without a window, `lux-bridge`, follows GNOME's
  mouse, touchpad and keyboard settings and sets Wayfire's `[input]` options
  over IPC. The settings app shows both pages, with what works. The
  cutting-edge side of 60/40: the settings are GNOME's, the glue is ours.
- **A process of its own, not lux-shell:** the panel is the largest program and
  talks to the most services, so it is the likeliest to crash, and what the
  bridge holds for apps shouldn't go with it. It costs about 4 MB of memory of
  its own. The settings themselves would survive either way: Wayfire keeps
  them, also when it reloads its config.
- **Wayfire gets one layout, the active one**, with US behind it for shortcuts
  on layouts without Latin letters. With the whole list, Wayfire goes back to
  the first layout whenever any option changes (dark style, for one), and each
  keyboard has an active layout of its own.
- **Which is active** is the first of GNOME's `mru-sources`, so it lasts across
  crashes and logins, and the panel reads it without asking the bridge.
- **Super+Shift+Space switches:** GNOME's Super+Space is the launcher here, and
  XKB's own switching keys need the list in Wayfire. A Wayfire binding also
  works on the lock screen, where a line says so when there are several.
- **No layouts yet:** the system's are written to the settings, as GNOME does at
  a first login, because the settings app shows only what is there. The other
  defaults are GNOME's: tap to click, two-finger and natural scrolling on
  touchpads, traditional on mice.
- **Limits:** no input methods (Chinese, Japanese, Korean). A touchpad can't be
  turned off for good. A pointing stick shares the mouse's options: Wayfire
  takes options for one device only from its config file.
- **Alternatives:** gnome-settings-daemon (its input part moved into Mutter);
  a Wayfire plugin that reads the settings (GSettings inside the compositor, for
  no gain); writing `wayfire.ini` (it is Lux's and gets replaced).

## 2026-12-22 · Apps can keep the screen on through org.freedesktop.ScreenSaver

- **Decision:** `lux-bridge` owns that name in the real session and holds a
  logind idle inhibitor for each request, until the app lets go or leaves the
  bus. swayidle already respects those. This closes the gap noted under
  "Portals": Chromium's Wake Lock now holds the lock off (tried in a VM). The
  stable side of 60/40: an old interface that every desktop offers.
- **The gtk Inhibit portal is on**, for Flatpak apps: without GNOME's session
  manager it asks `org.freedesktop.ScreenSaver`. It takes requests about the
  idle screen only, and tells an app that also wants to hold off suspend or
  logout that it failed. This replaces "No Inhibit" there.
- **Never nested:** the toolbox shares the host's logind.
- **Limits:** if `lux-bridge` crashes, requests are lost and apps don't ask
  again. Only `Inhibit` and `UnInhibit` are answered, not whether the screen is
  locked, so the portal always says it isn't.
- **Alternatives:** in `lux-shell` (it would take the requests along when the
  panel crashes); a request to Wayfire (needs a window).

## 2026-12-22 · systemd opens the apps that start at login

- **Decision:** `lux-session.target` wants systemd's
  `xdg-desktop-autostart.target`, and systemd's generator makes a unit of each
  autostart file. No code of ours. The stable side of 60/40; KDE and GNOME
  use the same.
- **After the tray:** many apps look for a tray only when they start.
  `lux-tray.service` waits for it with `gdbus wait`, at most 10 seconds, and a
  drop-in for all these units (`app-@autostart.service.d`) puts them after it.
  Other desktops never start `lux-tray`, so the drop-in does nothing there. Our
  tray now says from its first moment that it shows icons: Qt apps ask once.
- **Not `lux-shell` as `Type=dbus` or `notify`:** systemd would then stop the
  panel when the tray's name changes hands or doesn't come. Nor the panel
  before `graphical-session.target`: the portals wait for that target, and the
  panel for the portals.
- **What starts on a Fedora Workstation:** geoclue's agent, which asks with a
  notification before an app may know where you are; nothing else in Lux does.
  The helpers for VirtualBox, VMware and the live image end at once outside
  of those. GNOME's, the keyring, the screen reader and mate-polkit's own
  entry stay out by their `OnlyShowIn=` or because they have systemd units.
- **Crashes:** systemd doesn't restart these apps.
- **Logging out during login** also stops them: `lux-session` looks for the
  target's pending job, since a target isn't active until all it wants is.
- **Flatpak apps** ask the Background portal. gtk's backend doesn't have it,
  so GNOME's answers. It needs no GNOME Shell for this; it can't tell which apps
  run without a window, so nobody is told about those.
- **Settings:** GNOME Settings 51 has no list of these apps. Its Apps page has
  "Run in Background", hidden with the other permissions, and "Media
  Autostart", for plugged-in drives, hidden too. A page of ours can follow
  `session/README.md`.
- **Reminders of GNOME Calendar** come from `evolution-alarm-notify.service`
  outside GNOME. Fedora doesn't enable it, so `lux-session.target` wants it;
  without the package systemd skips it.
- **Alternatives:** `dex` (one more package for what systemd does); a list of
  our own in `lux-session`.

## 2026-12-22 · lux-shell warns about a low battery, at UPower's levels

- **Decision:** `lux-shell`, which already watches UPower for the panel, sends
  a notification at UPower's low level (20 percent) and an urgent one at its
  critical level (5), once each until the battery charges, with the time left
  when UPower knows it. Plugging in removes it. The stable side of 60/40.
- **UPower's levels, not our own:** they are the system's, can be changed in one
  place, and what UPower does at 2 percent goes by the same numbers.
- **When it runs empty** UPower acts by itself, with or without a desktop: it
  asks logind to sleep, or turns off a computer that can't. The screen locks
  first: swayidle's delay still counts. Without hibernation, as on a standard
  Fedora, sleep is a plain suspend, and what isn't saved is lost if the battery
  then runs out. Open for the image: `CriticalPowerAction=PowerOff`. **Corrected
  2026-12-25:** without hibernation UPower turns the computer off, by its own
  `UPower.conf` and `upower -d` on a Fedora 45 laptop. Nothing is left to set.
- **Found on the way:** the panel's battery never changed after login, as its
  D-Bus proxy was dropped. Fixed.
- **Alternatives:** gnome-settings-daemon's power plugin (needs GNOME's session
  manager); a daemon such as batsignal (one more process, its own levels).

## 2026-12-22 · Brave Origin is the default browser

- **Decision:** Alex chose Brave Origin over Firefox, which the review before
  Phase 2 had proposed. It's pinned in the dock by default
  (`brave-origin.desktop`; `com.brave.Origin.desktop` is a hidden copy for
  portals). For web links it's first in `session/lux-mimeapps.list`.
- **Without it,** the dock pins the browser that opens web links instead, which
  is Firefox where it's installed. Pins the user already has aren't changed.
- **What it is:** Brave without its AI, rewards, wallet and VPN, keeping the
  ad and tracker blocking. Free on Linux.
- **Costs:** it isn't in Fedora. It comes from Brave's own RPM repo, for
  x86_64 and aarch64, so the image needs that repo and its updates depend on
  Brave. It draws its own title bar, not a libadwaita one.
- **Open before the image (Phase 3):** Brave's terms give a personal licence
  to use the browser and none for its name and logo, and say nothing about
  preinstalling it. Ask Brave, or have the user install it on first start.
- **Alternatives:** Firefox (in Fedora, no extra repo); GNOME Web (looks
  libadwaita).

## 2026-12-22 · More runtime packages allowed on the host

- **Decision:** the allowed host changes now also cover these programs the
  `luxdev` session uses: `dbus-tools`, `mate-polkit`, `adw-gtk3-theme`, `gtklock`, `swayidle`, `grim`,
  `wl-clipboard`, `wf-recorder` and `xdg-desktop-portal-wlr` from Fedora, and
  `vicinae` from its COPR.
- **Why:** without them the real session can't ask for a password, lock, take
  screenshots, share the screen or open the launcher, so those can't be tested.
  Without `dbus-tools` it can't start its units at all: Fedora 45 doesn't
  always have it, and a first login showed only a gray screen.
- **Costs:** a third-party repository (the COPR) on the host. Build
  dependencies still stay in the toolbox.

## 2026-12-22 · Settings pages for the lock screen and screen capture

- **Decision:** two more pages in `settings/pages`, over the files that were
  already there (`lock.ini`, `capture.ini`). A page writes only the values that
  change and keeps the rest of the file, comments too. What isn't in the file
  follows Lux's defaults.
- **`lux-idle` restarts on a change** through a systemd path unit
  (`lux-idle-reload.path`), so an edit by hand counts too and the page needs
  nothing from systemd. It clears `lux-idle`'s start limit first: restarts count
  toward it, and the fifth change within a minute left the screen without its
  automatic lock.
- **The sound of recordings isn't on the page:** the capture toolbar asks for it
  and remembers it.
- **Alternatives:** the page restarts `lux-idle` itself (misses edits by hand,
  and could reach the host's systemd from a nested session); `lux-bridge`
  watches the file (code for what systemd does).

## 2026-12-22 · Every screen has a background, a panel and a dock

- **Decision:** each of them exists once per screen, and what they show exists
  once per program. `shell/src/monitors.rs` opens and closes the windows as
  GTK's list of monitors changes. The panels' buttons and the docks follow one
  set of services, so there is still one tray watcher, one low battery warning
  and one owner of each D-Bus name.
- **The dock on every screen, the same on each:** all pinned apps and all
  windows, in the same order, so Super+1 to 9 mean the same everywhere. macOS
  moves its one dock to the screen where the pointer pushes the bottom edge;
  that needs a gesture people have to know, and windows would change size each
  time, since ours reserves its space. Each dock hides only for windows on its
  own screen.
- **One command center and one notification pane,** opened on the screen whose
  panel was clicked. The `pane` action of `lux-notifications` carries that
  screen's name, and its state says where it's open, so that only that panel's
  date is highlighted.
- **The OSD, banners and dialogs name no screen:** Wayfire then takes the one in
  use, the one last clicked or with the focused window.
- **The panel turns solid per screen.** The screens a window is on come from
  wlr-foreign-toplevel-management, not Wayfire's IPC.
- **Why:** the simplest design that covers plugging and unplugging, and what
  Windows and KDE's docks can do. The stable side of 60/40.
- **Costs:** a screen adds its windows' memory. Banners already on screen don't
  follow when another screen becomes the one in use; new ones do once they're
  gone. A window that moved because its screen went doesn't move back: Wayfire
  doesn't do that.
- **Alternatives:** the panel and the dock on a main screen only (needs a
  setting for which, and a rule for when it goes); one process per screen
  (several tray hosts and D-Bus names); a dock with only its screen's windows
  (Super+1 to 9 would depend on the screen).

## 2026-12-22 · Wallpaper and accent color follow GNOME's settings

- **Decision:** the Appearance page of GNOME Settings is shown whole, and Lux
  follows what it writes: `picture-uri` and `picture-uri-dark`, and
  `accent-color`. No page of our own. Changes the wallpaper built into
  `lux-shell` from the only one to the default.
- **Wallpaper:** `lux-shell` decodes the picture once for all monitors, scaled
  down to cover a 5K screen at most, in a process of its own (`lux-shell
  decode-wallpaper`). GTK's image loader never returns for some files, nor does
  a network folder that stopped answering: a process can be ended, with its
  loader and its memory, a thread can't. It has 15 seconds, and ends when
  another picture is chosen. Pictures over 250 megapixels aren't decoded: the
  largest camera sensors have 200, and 576 took 1.8 GB. A picture that is
  missing, unreadable, too large, too slow or not on this computer gives way to Lux's own, also when
  it's deleted later, and comes back with its file. Only a value the user set
  counts: the setting's default is GNOME's wallpaper. A patch makes the page
  start from Lux's too (`settings/patches/0004`).
- **Panel text stays white:** a shade is drawn under the panel when the picture
  is bright there.
- **Accent color:** libadwaita takes it from the settings portal and nowhere
  else, and `xdg-desktop-portal-gtk` 1.15.3 doesn't have it. `lux-bridge` is a
  portal backend for that one value. An app that gets no answer when it starts
  never follows it, so D-Bus starts `lux-bridge` for the portal.
- **`gtk.css` no longer sets the accent:** it would win over the user's. So the
  accent left the palette. It's one of libadwaita's nine, kept in
  `theme/generate.py` for Vicinae and the lock screen. Vicinae loads a theme
  again when its file changes, so `lux-bridge` replaces its two Lux themes.
- **Lock screen:** the same picture and accent color. `lux-shell` keeps a scaled
  JPEG copy of the picture for it, so a huge or slow file can't delay the lock.
- **Costs:** all pictures fill the screen, whatever `picture-options` says (the
  page has no choice for it), and GNOME's pictures that change with the time of
  day (XML) aren't supported. A palette with an accent of its own isn't possible
  while users pick one.
- **Alternatives:** a page of our own (rebuilds what works);
  `ADW_DISABLE_PORTAL=1`, with which libadwaita reads the setting itself (leaves
  out Flatpak apps, and is meant for debugging); `xdg-desktop-portal-gnome` for
  the settings (most of it needs GNOME Shell); `lux-bridge` rewriting `gtk.css`
  (apps read it only when they start).

## 2026-12-23 · The panes open and close as GNOME Shell's menus

- **Decision:** the command center and the notification pane no longer slide in
  from the right. They take GNOME Shell 51's numbers (`js/ui/boxpointer.js`):
  150 ms, fading, from 96% of the size and 6 px higher. Banners still slide.
- **Wayfire's own fade is off for them,** or two fades would add up. So the
  notification pane has a layer-shell namespace of its own,
  `lux-notification-center`: `lux-notifications` is the banners'.
- **The list of sound outputs is read after drawing.** `pw-dump` prints
  thousands of lines just as the command center opens, which held up its
  drawing for about 100 ms. The longer slide had hidden that.

## 2026-12-23 · Vicinae's first window, and title bars nobody asks for

- **Decision:** `preferred_decoration_mode = server`. Apps that leave the title
  bar to the compositor, as Qt before 6.11 does, get lux-decoration's instead
  of drawing one of their own. GTK apps with a header bar and Brave still draw
  theirs. Changes "client" in "Title bars from our own Wayfire plugin".
- **No maximize button on windows of a fixed size,** as in GTK.
- **Light or dark:** Vicinae was always dark. Qt asks for the style only on
  desktops it knows, so Vicinae runs with `QT_QPA_PLATFORMTHEME=gnome`. And
  GNOME's setting for light is "default", which the GTK portal backend passes
  on as "no preference" and Vicinae takes for dark: `lux-bridge` answers
  "light" for it. Title bars now follow a style chosen in Settings too, not only
  the command center's tile.
- **Text on Vicinae's accent buttons is white.** It had the accent color itself,
  as in Vicinae's libadwaita theme, so the first window's button looked empty.
- **Costs:** Qt apps opened from Vicinae inherit the variable, and so follow the
  style; opened from the dock they don't yet. Changed the same day: see "Qt
  programs look like the GTK 3 ones".
- **Alternatives:** the variable for the whole session (changes every Qt app,
  untested); skipping Vicinae's first window (it teaches the shortcut).
- **Changed later that day:** new users don't see the first window.
  `lux-session` marks it as done when there's no state yet, in the image and in
  "Lux (dev)". Its theme menu can leave the launcher dark in light style, and
  Lux has set the rest. Teaching the shortcut is left to Lux's own first-start
  setup (`roadmap.md`).

## 2026-12-23 · Brave starts with GTK's look

- **Decision:** a new Brave profile starts with "Use GTK" on
  (`session/brave-preferences.json`), so that its colors and window buttons are
  adw-gtk3's. Only the start of a profile: the user can change it, and existing
  profiles stay as they are.
- **For the image:** the same file is Brave's `initial_preferences`, next to
  its program. Tried on 2026-12-23: a new profile starts with it.
- **Alternatives:** `XDG_CURRENT_DESKTOP=Lux:GNOME` for Brave (tried: it keeps
  its own look).

## 2026-12-23 · The image: fedora-bootc plus packages

- **Decision:** the image starts from `quay.io/fedora/fedora-bootc:45` and adds
  the packages in `image/packages`. Wayfire, the shell, the theme, Satty and the
  settings app are built in stages of the same Containerfile, so the image has
  no build tools.
- **Why:** nothing to remove. It's 1.07 GB to download, against 2.1 GB for
  `base-atomic`, 2.3 for Sway Atomic and 2.5 to 2.7 for Silverblue, which bring
  a desktop or its parts. GNOME Settings among them, whose files clash with
  Lux's. It's Fedora's own image, for x86_64 and aarch64, and was rebuilt the
  day it was chosen. The stable side of 60/40.
- **Costs:** it's meant for servers as well: hardware support, fonts, codecs and
  the like are ours to list, and what's missing shows only on real hardware. It
  has parts a desktop doesn't need.
- **One set of files:** `lux-session` and `lux-lock` work out where they're
  installed, and units and key bindings find programs through `PATH`. Changes
  "%h/.local/bin" and "$HOME/.local/bin" in them. Lux's settings stay in
  `/usr/share/lux`; only a link (`gtk.css`) and one small file (Vicinae) are made
  in a user's home, because those programs look nowhere else.
- **Building:** rootless podman, and `bcvk` for the disk: it runs `bootc install`
  in a VM of its own. The cutting-edge side. Changes "bootc-image-builder" in the
  roadmap, which needs root on the host.
- **Alternatives:** `base-atomic` (Fedora's desktop base; hardware support comes
  with it, worth another look if ours falls short); Silverblue (remove GNOME at
  each build); one image layer per package group (faster updates, not needed yet);
  `/etc/skel` for the settings (copies that no update reaches).

## 2026-12-23 · greetd and gtkgreet as the login screen, for now

- **Decision:** greetd starts gtkgreet inside cage. Plain, not styled.
- **Why:** GDM needs GNOME Shell, which needs GNOME Settings: its files clash with
  those of Lux's settings app, and it's a second desktop to keep. greetd is only
  the login itself. The screen is a program of its own, so a later one can be in
  GTK4 with Lux's palette. Its PAM file already opens the keyring.
- **Costs:** the user name is typed, no list of users, no fingerprint or keyboard
  choice, and Automatic Login in Settings, which writes GDM's settings, does
  nothing.
- **Alternatives:** GDM (complete, see above); SDDM (lists users, but Qt with
  themes of its own, and Plasma has moved off it); plasma-login-manager (KDE's).

## 2026-12-23 · Brave Origin is in the image

- **Decision (Alex):** the image includes Brave Origin, from Brave's own RPM
  repository, for x86_64 and aarch64. The repository stays in the image, so
  building the image again updates Brave. No second browser.
- **Open, before the image is shared or published with anyone:** Brave's terms
  don't say whether it may be preinstalled. The image is for personal use until
  that is settled.
- **Signing key:** a copy in `image/repos/`, so a changed key stops the build
  rather than being trusted by itself.
- **`/opt`:** Brave installs there. On `fedora-bootc` that is a normal folder of
  the image, read-only while it runs, so it needs no change. Brave doesn't
  write there.

## 2026-12-23 · Our own login screen, in Lux's Wayfire

- **Decision:** `lux-greeter` (`shell/src/greeter/`) replaces gtkgreet as the
  login screen of the image, over greetd as before. A program of the shell's
  crate: it shares D-Bus, logind, keyboard layouts and the handling of screens
  with the shell. Changes "greetd and gtkgreet as the login screen, for now".
- **The lock screen's look, from the same file:** it loads the CSS
  `theme/generate.py` writes for gtklock, and its widgets have the names of
  `session/lock/lock.ui`. A change to one shows in both.
- **Light, with the blue accent color and Lux's wallpaper:** that is the lock
  screen of a new user. The login screen runs as greetd's own user and must not
  read anyone's home. A copy could work later: Settings hands the picture to
  AccountsService, which already keeps the users' portraits where everyone can
  read them.
- **A shade over the lower part of the picture,** on the lock screen too, instead
  of a box round each name: it gives white text 4.5:1 even on a white picture.
  Over the user's own picture there is a lighter one above it, for the date and
  time.
- **Everything on every screen,** with one text in all the fields. Nothing has
  to move when a screen goes or comes back, which is what cost the lock screen
  its password field.
- **Lux's Wayfire, not cage,** for `lux-displays`: cage has no scale of its own.
  With settings of its own (`share/lux/greeter.ini`): no plugin that starts
  programs or handles windows, no key bindings. Ctrl+Alt+F2 to F6 stay, for a
  text login, which asks for a password too.
- **greetd's protocol by hand,** some 60 lines: the framing was there already for
  Wayfire, and `greetd_ipc` (GPL-3.0-only, last release in June 2024) would add
  serde's macros and more for four messages. The stable side: the protocol
  hasn't changed in years.
- **The password goes to PAM's first secret question only.** All others are shown
  and answered one by one, so codes from a phone work. An expired password can't be changed there:
  Fedora's greetd (0.10.3) refuses it without asking for a new one, which its
  newer source does. The login screen points to the text login, which asks.
- **Fallbacks, in `lux-login`:** three crashes of the greeter, or a Wayfire that
  ends or shows nothing for 40 seconds twice, lead to gtkgreet in cage; if that
  fails, to greetd's text login; if greetd fails, to a plain console login. They
  hold until the next logout, which tries lux-greeter again.
- **Alternatives:** ReGreet (GTK4 and maintained, but another look, and in cage);
  tuigreet (text); styling gtkgreet (it takes CSS, but no layout as gtklock does).

## 2026-12-23 · Plymouth's own engine for the startup screen

- **Decision:** a theme for Plymouth's `two-step` engine: "Lux" in Adwaita Sans
  and a spinner, on black, at startup, shutdown and restart. The stable side: it
  asks for the disk's password, and Fedora uses the same engine.
- **No logo:** there is none for Lux yet. The name is text, drawn when the image
  is built. The spinner and the password field are Plymouth's; its watermark,
  Fedora's logo on Fedora, stays out: Lux isn't an official Fedora.
- **GRUB's menu is hidden** (`bootupd/grub2-static/configs.d/05_lux.cfg`), and
  with it the lines that name Fedora. F4 in the first second shows it, to
  start the version before an update. Disks made before keep the menu.
- **Costs:** the initramfs is made again when the image is built, and grows from
  116 to 278 MB. Most of that is firmware for graphics cards, 105 MB for Nvidia's
  alone. Leaving it out would risk the screen of those computers.
- **Alternatives:** the `script` engine (free layout, but the password prompt
  would be our own code); the `bgrt` theme (keeps the computer maker's logo, and
  shows Fedora's).

## 2026-12-23 · Sound: what Lux sets, and what it leaves

Carries out the plan of 2026-12-22. Checked against PipeWire 1.6.12 and
WirePlumber 0.5.19, and measured in a VM with stand-ins for sound cards.

- **Rates:** PipeWire may use 44.1, 48, 88.2, 96, 176.4 and 192 kHz, not only 48.
  Music then reaches the device at its own rate. PipeWire changes rate only while
  nothing plays, so a call or video is never interrupted; what starts later is
  converted. A device without the rate stays at one it has.
- **Musicians' buffer:** JACK programs ask for 256 samples (5.3 ms) instead of
  1024. Only while one runs: other sound keeps the long buffer and its battery
  life. `pipewire-jack-audio-connection-kit` is in the image; without it such
  programs got the original JACK, which FFmpeg brings, and found no server.
- **Settings > Sound** can fix the rate and the buffer for everything. They are
  two settings of WirePlumber's (`lux.sample-rate`, `lux.buffer-size`), which
  keeps them in its own state, and a script of 30 lines hands them to PipeWire
  (`clock.force-rate`, `clock.force-quantum`), so every program follows, WineASIO
  too. No file of ours to write, none of the user's touched. If the script fails
  with a new WirePlumber, sound goes on without the two settings.
- **Real-time priority** through PAM limits for user IDs 1000 to 60000 (70, nice
  -11, 4 GB locked memory), only in the image. The stable side.
  - *Why not rtkit alone:* it gives 20 at most, the same for PipeWire and its
    programs, and little locked memory; it stays for what has no limits.
  - *Why not a group:* whoever adds an account later, in Settings or by hand,
    would have to know of it.
  - *What it costs:* any program of a logged-in user can take a processor for
    itself, or 4 GB of memory for each of its processes, and make the computer
    slow. The kernel keeps 5% of each processor for normal programs, so it can
    be ended. It gives no access to files or other users. For a computer shared
    with people one doesn't trust, remove `50-lux-sound.conf`.
- **Left as they are, with reasons:**
  - *Resampler quality (4):* flat to 18 kHz, 0.6 dB down at 19 kHz, errors 144 dB
    below the music. 10 is flat to 20 kHz, with three times the work and more
    delay, and with the rates above little is converted.
  - *Sample format:* PipeWire opens devices at their best one already.
  - *Passthrough (AC3, DTS):* it depends on the receiver at the other end.
  - *Bluetooth:* PipeWire already takes the best codec the headset has, in the
    order LDAC, AAC, Opus, SBC, and WirePlumber changes to the headset profile
    while something records, then back. Fedora doesn't ship aptX. LE Audio is
    still experimental in BlueZ.
  - *MIDI:* PipeWire passes ALSA's MIDI ports, USB ones among them, to JACK
    programs, and has Bluetooth MIDI built in. Nothing to add.
  - *`preempt=full`:* no kernel argument. Fedora's default (lazy) already lets
    real-time threads interrupt at once. In the VM under load the longest delay
    was 0.07 and 0.15 ms with it, 0.50 and 0.18 ms with full, and full started
    27 to 45% fewer processes. Changes what `amplitube-reference.md` asks.
  - *Power mode:* Balanced stays the default. If it crackles, Performance in the
    command center, or `powerprofilesctl launch -p performance PROGRAM`, which
    goes back by itself. Doing that automatically needs a measurement on real
    hardware first.
  - *Pro Audio profile:* not the default: it has no volume of the hardware's and
    no names for its channels.
- **Pro Audio is a switch in Settings > Sound.** GNOME's Configuration row can't
  offer it: it lists the profiles of a port, and that one has no ports. It shows
  for the current output's card, not for the computer's own. It keeps that card
  the default. Reading `pw-dump` brings `serde_json` to the pages, as in the
  shell.
- **Known limit:** the Sound page's input meter keeps its card running, so an
  interface that both plays and records may stay at its rate until the page is
  closed. The output's meter no longer does (`patches/0005`).
- **Programs for musicians:** see the next entry.
- **Alternatives:** a drop-in file written by Settings (PipeWire reads it only at
  the start, and has no `force` values in files); GSettings and `lux-bridge` (one
  more process that must run for sound to be right); always a short buffer
  (battery); one fixed high rate (converts everything).

## 2026-12-23 · The visual change list: what Lux takes from it

Alex's answers to the nine questions in `visual-changes.md`, which has the
measurements, the tested rules and the state of each change.

- **Accent colors are capped at a lightness of 0.55** (L-01), with one line in
  the generated `gtk.css`. White text on them then passes 4.5:1 for all nine;
  before, for one. The user still picks the color. *Costs:* on hover six fall to
  3.9 to 4.4, and in dark style switches and checks stand out less (blue 3.2:1
  instead of 4.2). An app that sets its own accent on its window loses it. A cap
  at 0.50 fixes hover, but dark style gets worse.
- **CSS rules for app widgets, for four things** (L-16, L-17, L-18, L-20):
  smaller switches, tighter list rows, and smaller text in alert dialogs and
  menus. No variable sets these. Changes "Theme through libadwaita CSS
  variables", which allowed rules for header bars only. *Costs:* the rules name
  parts inside libadwaita, so they must be measured again at every libadwaita
  release (`theme/README.md`); when one no longer fits, that part goes back to
  libadwaita's size. Flatpak apps don't read them and keep libadwaita's sizes.
  Switches and dialog buttons are smaller targets. Sizes of text are in `rem`,
  so Large Text still works. The thinner focus ring (L-21) is dropped: the ring
  is faint already.
- **The dock stays glass,** as decided on 2026-12-22, not the panes' surface.
  *Costs:* it's the one surface that differs, and text over it isn't measured.
- **The top bar's text follows the wallpaper** (L-06): black or white, by the
  picture behind the text, and the solid bar where neither can be read. It
  replaces the shade under the bar, which left white text under 4.5:1 on 15 of
  55 wallpapers. *Costs:* 17 of those 55 get the solid bar, and the picture has
  to be measured for each screen.
- **The panes keep GNOME Shell's motion** (L-10), decided earlier the same day.
  *Costs:* none; the list's slide isn't built.
- **No AM or PM on the lock screen.** gtklock can only show it as large as the
  time. The time there follows the 12 or 24-hour choice. *Costs:* at 7:00 it
  doesn't say which one.
- **Login and lock screen: a dark veil with white text, in both styles** (L-09),
  as dark as the picture needs, and an account card and field on the shell's
  surface. The list's light veil washed the picture out. No switching accounts
  from the lock screen: gtklock can't, and greetd runs one session at a time.
  *Costs:* the light style looks dark there, and a second user has to wait for
  the first to unlock or log out.
- **Calendar events later** (L-14), with a calendar app. *Costs:* the calendar
  shows days only until then. Now it would cost about 110 MB of memory for
  events there's no app to add.
- **Weather later** (L-19), off until the user picks a city, and never by
  automatic location: every request tells a weather service where one is.
  *Costs:* it takes a setup step.
- **Alternatives:** the list as it was written; several of its rules didn't give
  the sizes it names. Leaving apps as libadwaita has them: nothing to recheck,
  but faint text and an accent that white can't be read on.

## 2026-12-23 · qpwgraph and Guitarix in the image

- **Decision:** both come with the image, from Fedora: qpwgraph shows and changes
  the connections between programs and devices, Guitarix is a guitar amplifier
  with effects. Chosen by Alex. Neither has weak dependencies.
- **Size:** 68 MiB installed, 73 MB in the image. Guitarix is 38 MiB of it, and
  brings GTK 2 (13 MiB) for a theme its package asks for but Lux doesn't use.
- **Tried in a VM:** Guitarix runs on PipeWire's JACK at 256 samples and passes
  sound from a stand-in guitar to an output. It starts without connections; they
  are made once, in qpwgraph or its own menu, and it remembers them.
- **How they look:** both get Lux's title bar and have sharp text at 167%.
  Guitarix (GTK 3) keeps its own dark look, like a piece of equipment, in light
  style too, and its drawn knobs are a little soft at 167%.
- **Guitarix's first start** showed a "banklist.js parse error": it makes that
  file empty, then can't read it. New users on the image get one with an empty
  list (`image/files/etc/skel`).
- **Alternatives:** Carla (135 MiB) waits for the Wine step; Ardour (145 MiB) is
  better installed by those who want it.

## 2026-12-23 · Panes and tiles on Adwaita's corners: what the list left open

- **Decision:** the panes, tiles, banners, dialogs and lux-capture's toolbar
  follow L-03, L-04 and L-07 of `visual-changes.md`. Beyond that page:
  - The fills are 8, 12 and 20% of the text color in both styles, not a pair
    per style. That is the list's dark column; light comes out at 6.4, 9.6 and
    16%. One rule each, and text stays at 4.5:1 or more in every state.
  - What a tile opens keeps its title ("Wi-Fi Networks"). The one that is
    chosen has a check and a bolder name; the others have no empty circle.
  - Focus is a solid 2px ring of the accent color, not libadwaita's half
    see-through one, which is hard to see on a tile. On a tile that is on, and
    on a red button, it's white and 2px further in.
  - lux-capture's toolbar and thumbnail are solid: Wayfire doesn't blur there.
  - The brightness icons are pictures now. They were buttons that did nothing.
- **Why:** one place for every value, and high contrast and Large Text follow
  libadwaita's variables and `rem` without rules of their own.
- **Known limit:** a pane opened again while it still fades out (150 ms) gets no
  keyboard from Wayfire, so Escape does nothing until a click. Not new.

## 2026-12-23 · Top bar text that follows the picture: how it's measured

- **Decision:** L-06 and L-15 of `visual-changes.md`. Beyond that page:
  - `lux-shell` measures, not the process that decodes the picture, as the page
    said first. The width of the text and the screens change without a new
    picture; that process would read the file again each time, up to 2 seconds
    for a large photo, and couldn't once its disk is gone. `lux-shell` has the
    pixels anyway, shared with the background's texture. The strips behind the
    text of a 5K picture take 0.5 ms at most.
  - It measures 24px beside the text too, and again only when the text outgrows
    that or gets much shorter: the clock and the battery can't change the color
    back and forth.
  - Below a contrast of 7, a button's fill is the opposite of the text's color.
    A fill of the text's color would bring the text under 4.5.
  - Solid also with high contrast, and where a picture is see-through.
  - The Apps icon is drawn by GTK's own `GtkSvg` (4.22), from the binary.
- **Result:** at 1280x800, 17 of the 64 pictures that Fedora Workstation 45
  installs give the solid bar. Lux's own gives white text, on every shape of
  screen; a test checks it, so nothing is measured for it.
- **Panes:** one opened again while it fades out asks for the keyboard
  exclusively until it's there: Wayfire gives it for nothing less to a window
  that is already up. This ends the known limit of the entry before.
- **Known limit:** tray icons that bring their own colors keep them, on any
  picture.

## 2026-12-23 · 12 or 24 hours, and animations off

- **Decision:** Lux's default, 12 hours, is a default of GNOME's setting
  (`session/20_lux.gschema.override`), not a value written at first login: it can't
  overwrite a choice. The image compiles it with the system's schemas. "Lux
  (dev)" and the nested session, which can't change `/usr`, get a copy of that one
  schema with the override in the user's data folder, where GLib looks first.
- **Costs:** the copy is as old as the last `session/install-dev.sh`. If a
  Fedora update adds a key to that schema, install again.
- **Vicinae's clock:** `lux-bridge` writes its format to
  `~/.config/vicinae/lux-clock.json`, which Lux's settings import. Vicinae reads
  it again when it changes. A format of the user's own wins.
- **Animations:** with GNOME's switch off, `lux-bridge` sets Wayfire's durations
  to 0, and afterwards to those in `session/wayfire.ini` again, built into the
  program. It keeps each curve: Wayfire 0.11 compares a cubic-bezier with
  itself, so a change to another curve is lost.
- **Alternatives:** writing the setting at first login (a choice made
  before would need detecting); a format in Vicinae's `settings.json` (the
  user's file).

## 2026-12-23 · Qt programs look like the GTK 3 ones

- **Decision:** `QT_QPA_PLATFORMTHEME=gtk3` for the whole session, in
  `session/lux-session` (nested in `dev/nested.sh`). Qt 5 and Qt 6 programs take
  the GTK 3 theme's colors and accent (next entry), Adwaita Sans and the Adwaita
  icons. The plugin comes with Qt. A value the user's login already has wins.
- **Why this one,** with Qt 6.12 and 5.15 in a VM:

  | Value | Dark at the start | Follows a change | Font | File window |
  | --- | --- | --- | --- | --- |
  | none | no | no | Noto Sans 9 | Qt's |
  | `gnome` | no | no | Noto Sans 9 | Qt's |
  | `xdgdesktopportal` | Qt 6 only | no | Noto Sans 9 | Files' |
  | `gtk3` | Qt 5 and 6 | Qt 5 and 6 | Adwaita Sans 11 | GTK 3's |

- **Vicinae's own value is gone.** It draws its own colors, only asks for the
  style, and looks and changes the same with `gtk3`. Programs opened from it, the
  dock or a terminal now all get the same.
- **Flatpak apps don't get the variable.** In a sandbox GTK 3's file window shows
  only what the app may see already: empty, for most. Without it Qt takes the
  portal's window there. `lux-session` has `flatpak override --user` keep it out,
  once. That is in the user's own overrides
  (`~/.local/share/flatpak/overrides/global`): the system's don't hold for apps a
  user installed. It stays there on other desktops too.
- **Costs:** a Qt program starts about 30 ms later and takes 22 MB more memory,
  Vicinae too. Its file window is GTK 3's, not Files'. X11 programs stay light, as
  GTK 3's do there. qpwgraph's canvas follows a change only at its next start.
- **Alternatives:** `qt6ct` and `qt5ct` (settings of their own to keep in step);
  Kvantum with a theme of ours (closer to libadwaita, but one more theme to
  maintain); `XDG_CURRENT_DESKTOP=Lux:GNOME` (Qt then does all this by itself,
  but every other program takes Lux for GNOME).

## 2026-12-23 · GTK 3 programs take Lux's palette and accent color

- **Decision:** a GTK 3 theme of Lux's, generated by `theme/generate.py` for each
  accent color and style. It imports adw-gtk3 and sets its named colors from the
  palette, the accent capped as in `gtk.css`. Qt programs, their file window and
  Brave's title bar get the same.
- **Few rules for sizes:** header bars and the buttons and fields in them, round
  corners at the bottom of dialogs, and in the file window the rows and the size
  it first opens with (902x676 instead of 1203x900; Files' is 890x550). GTK
  remembers the size a user gives it.
- **It is called adw-gtk3 too,** in a folder that only a Lux session looks in,
  before the system's: `~/.local/share/lux/gtk3`, first in `XDG_DATA_DIRS`.
  Flatpak goes by the name for the theme of its GTK 3 apps, which would have none
  under another. Other desktops of the same user don't see it. A theme in the
  user's own folder and their `gtk-3.0/gtk.css` come before it, and any other
  theme they choose stays, High Contrast too.
- **`lux-bridge` puts it there** and replaces it when the accent color changes.
  Running programs load a theme again only when its name changes, so `gtk-theme`
  is `lux-reload`, a link to the same theme, for 0.3 seconds.
- **The real Files window** would be better, and has to wait for a fix in Files:
  - `GTK_USE_PORTAL=1` only reaches programs that use `GtkFileChooserNative`. No
    GTK 3 program on the image does, and Qt's plugin doesn't: it uses
    `GtkFileChooserDialog`. Colors, font and start time stayed the same with it.
  - Qt can have it, with `gtk3`'s look: `QT_QPA_PLATFORMTHEME=xdgdesktopportal`,
    and `X-GTK3` as a second name in `XDG_CURRENT_DESKTOP`. But Files 51.2 crashes
    when a program names an X11 window as the parent, which Qt 5 always does.
    The program then gets no window and no message. That holds on Lux today for
    every program that does so.
  - The cause: Files gets its Wayland connection from a D-Bus service of Mutter's,
    `org.gnome.Mutter.ServiceChannel`, and only then looks for Mutter's
    `mutter_x11_interop` protocol. Lux has neither. Files uses the protocol
    without checking that it has it. Offering only the protocol, from a trial
    Wayfire plugin, changed nothing.
  - Lux won't offer the two itself: it would have to take Mutter's name on the bus,
    for an interface private to GNOME, and the crash is already fixed in the
    library Files uses. `roadmap.md`, "Known bugs", has the fix, how to tell that
    it's there, and what Qt gets then.
- **Costs:** the rules name parts of GTK 3 and adw-gtk3 and need a look at a new
  adw-gtk3. Sandboxed GTK 3 apps get plain adw-gtk3, always blue. A file window
  without a list of file types keeps square corners at the bottom, and so do
  windows that aren't dialogs: GTK 3 doesn't clip what is in them.
- **Alternatives:** `gtk-3.0/gtk.css` (it would be the user's own file, holds for
  every theme, High Contrast too, and programs read it only once); a theme for
  each color, called `lux-teal` and so on (no `lux-bridge` needed, but Flatpak
  doesn't know the names).

## 2026-12-23 · Login and lock screen: one veil, and a lock that always comes up

- **Decision:** `lux-shell` measures the picture when it makes the lock screen's
  copy, for eleven shapes of screen and each place with text by itself, and keeps
  the darkest value in a file beside the copy (20 to 54%). `lux-lock` reads it.
- **Why one for all screens:** gtklock has one style for all of them, and
  which will be there when it locks isn't known. It only ever errs towards too
  dark.
- **Without a value: 54%**, which is what a white picture needs, so it does for any.
  Lux's own picture needs the same, so the login screen has it as a constant.
  A new copy removes the old value first: a picture never gets another's.
- **Measured** on 32 of the pictures Fedora Workstation 45 installs, on the
  locked screen, without counting the text's shadow: on all but the brightest
  2% behind it, white text has a contrast of 4.5 or more on 31 of them, and
  4.35 on the other.
- **The look is prepared apart** in `lux-lock`. Before, a missing layout
  file failed the first start: the screen stayed open for half a second,
  and the lock before sleep gave up. Now the plain gtklock starts at once.
- **The layout** (`session/lock/lock.ui`) asks for no room, so a small screen
  can't make the compositor end it. Where it doesn't fit, the user moves
  up. Widths of the user and the field are in it too, for when the style is broken.
  PAM's messages are above the user, where there's always room.
- **On the picture, dark fills in both styles** (hover, "Other User…", the
  corners' buttons): the text there is white, so light ones would hide it.
- **Alternatives:** measuring when it locks (slower, and could fail then); a value
  per screen (gtklock can't); tracking the monitors (a new one would be wrong
  until measured).

## 2026-12-23 · Fixes from a review of main

- **Asking before the apps end:** Log Out, Restart and Power Off ask when a
  window is open, minimized and on other workspaces too. No question with none
  open. If a program blocks it as well, it's one dialog. It doesn't wait
  for apps to save. (The reason given here, that Wayland has no way to ask them, was
  wrong. Since 2026-12-25 they are asked: "The apps close before the session ends".)
- **`~/.config/lux` always exists.** Without it GIO looks for a watched file
  only every 4 seconds, which was the dock's delay: 0 to 4 seconds, and under 0.2 with
  the folder there.
- **The lock before a sleep:** `lux-lock --wait` takes 0.4 s in the VM, 1.1 with four
  times as many busy programs as processors, and 2.4 with nothing in the file cache
  as well. logind's limit is 5 s, and this was a fast disk: 10 on the image. Not
  on the host for "Lux (dev)".
- **After a sleep** the idle watch starts again, which turns the screen on.
  Tried with real suspends in the VM: PCs do it already, since the kernel's driver
  for the power button sends a key when it wakes. Without that driver, as on Apple
  silicon, the screen stayed dark. Not just `lux-shell screen on`: nothing would turn it
  off again if nobody is there.
- **`gtk-theme`'s original** is in `~/.local/state/lux/gtk-theme` while a session
  runs, so the next one can give it back after a crash.
- **CI on Fedora 45 with `--locked`,** as the image. It doesn't build the image:
  `image/check-copies.sh` follows the Containerfile's own lines in an empty folder,
  with `cargo check` in place of the builds, and lays out the files with empty
  programs. **Alternative:** building the image in CI (many minutes and gigabytes).

## 2026-12-23 · From the login screen to the desktop without a gap

- **What showed before:** black from 0.07 s after Enter to 0.9 (1.3 with nothing in the
  file cache), Wayfire's fade from black, then the wallpaper, the panel and the dock one
  by one. Now the login screen's picture stays until all are drawn, then fades
  to the desktop. No black frame in the VM's recordings (about 220 a second).
- **Between the two compositors** the last picture can stay: the kernel only goes
  back to its black console when nobody has the graphics card open. `lux-login --done`
  leaves a `sleep` that has, for 15 s, as greetd's user. **Alternatives:** ending it
  when the session's Wayfire has the screen (that user can't see it); Plymouth in
  between (another program that has to take the screen and give it back).
- **In the session,** `lux-curtain` covers every screen from the first frame. It's in
  Wayfire's config backend, an interface made to be replaced: Wayfire's plugins come
  after it has turned the screens on, and left about 0.1 s of black. **Alternatives:** a
  layer-shell window (later still, and the panel could come first); a patch
  for Wayfire (to keep up with each release).
- **It ends by its own clock:** when all three are there, 1 s after the last one
  that came, or 4 s after Wayfire's start. Apps that open at login appear with the
  fade.
- **Cost:** the finished desktop comes 0.26 s later, the time of the fade: 1.54 s after
  Enter instead of 1.28, and 2.38 instead of 2.11 at the first login. While it's up the
  picture takes 4 bytes a pixel of the screen, about 33 MB on a 4K one, and nothing
  afterwards.
- **Only real hardware can show** whether a monitor flickers when the session's
  Wayfire takes over, and how NVIDIA's driver and a second graphics card do.

## 2026-12-23 · Flatpak programs don't get the compositor's own controls

- **Decision:** Wayfire's `security-context-v1` plugin is on, with a longer
  list than its own (`session/wayfire.ini`). Sandboxed programs no longer see
  the protocols for taking pictures of the screen, reading the clipboard in the
  background, typing and clicking for the user, reading all typing as an input
  method does, listing windows, locking, drawing over everything and changing
  the screens.
- **Why:** without it any Flatpak program with Wayland access could take
  pictures of the screen and never ask (seen from inside Chromium's sandbox).
  Wayfire's own list has only the older protocols of each kind.
- **Tried** with Chromium from Flathub, headless: starts, typing, copy and
  paste both ways, and sharing the screen through the portal.
- **Limits:** only what Flatpak marks as sandboxed. X11 programs still see each
  other's windows. A Flatpak input method or clipboard history can't work.
- **Not on the list:** lending a VR headset to a program (`wp_drm_lease`), which
  games need and which shows nothing of the screen.

## 2026-12-23 · A systemd scope for each app the dock and Vicinae start

- **Decision:** the dock asks systemd for a scope (`shell/src/scope.rs`) as soon as
  GIO has started an app, named `app-lux-<app ID>-<number>.scope` as systemd
  recommends. Vicinae starts apps through `systemd-run --scope`, its own setting for
  this (`launchPrefix`). Apps that D-Bus starts, most of GNOME's, had a unit already.
- **Why:** they belonged to `lux-dock.service` and `lux-vicinae.service`, so
  systemd-oomd would have ended all of them for the one that ate the memory.
- **`OOMPolicy=continue`:** when the kernel ends one process, such as a browser's
  tab, the rest of the app stays. systemd's default would end the whole app.
- **Costs:** what an app starts before systemd answers stays in the dock's
  unit, which is why that keeps `KillMode=process`. Vicinae's scopes have a number
  for a name, and its commands and scripts get none.
- **Not nested:** the user's systemd is the host's there.
- **Checked in the image's VM:** apps stay when the dock or Vicinae is killed, and what
  is left in a scope ends with the session. For an app D-Bus starts, GIO reports the
  process 0, which systemd takes for the program that asks: skipped.
- **Alternatives:** `systemd-run` from the dock too (GIO builds the command line, and
  the focus token goes with it); a wrapper script for Vicinae's names (it isn't told
  the app's ID).

## 2026-12-23 · The dock's trash leaves the work to Files

- **Decision:** the dock shows whether something is in the trash, from GVfs
  (`trash:///`, every drive's). Files opens it, asks before emptying it, and moves
  dropped files there, over its own D-Bus interface
  (`org.gnome.Nautilus.FileOperations2`).
- **Why:** Files already has the question, the progress, undo, and an answer for files
  on a drive that has no trash. It's on the image, and the dock pins it.
- **Hiding it:** `trash=false` in `dock.ini`, or the dock's menu. It isn't one of the
  apps that Super+1 to 9 count.
- **Costs:** without Files, only the icon works. Without GVfs there's no trash, so the
  nested session has none.
- **Alternatives:** GIO alone (a question, progress and errors of our own); a desktop
  file for the trash as a pinned app (one icon for full and empty, no menu).

## 2026-12-23 · One window can be captured, by a source in lux-capture's plugin

- **Decision:** the plugin offers `ext-foreign-toplevel-image-capture-source`,
  the one protocol Wayfire 0.11 lacks for sharing a window through
  `xdg-desktop-portal-wlr` 0.9.0. Wayfire's `ext-toplevel` plugin, now on, lists
  the windows for it. Cutting-edge side: the protocol is a staging one, and
  wlroots calls its interface for it unstable.
- **What is in it:** the window alone with its title bar and the pointer, also
  under others, minimized or on another workspace. Not its shadow, its menus and
  its dialogs, which are windows of their own to Wayfire. Closing it ends it.
- **The size stays what it was at the start.** Another one would be more natural,
  but the portal's backend sends nothing more after a change of size, for whole
  screens too (tried, with PipeWire 1.6.12). A window that grows is scaled down.
- **Cost**, headless with a graphics card: 11% of a core for a 4K window at 60
  frames a second copied into memory, nothing while nobody captures.
- **Alternatives:** the backends of GNOME, KDE and COSMIC (each needs its own
  compositor); a patch for Wayfire (to keep up with each release).

## 2026-12-23 · Joining a new Wi-Fi network from the command center

- **Decision:** a network with a password (WPA2, WPA3) asks for it under its row in
  the list. One that needs more (802.1X, WEP) opens Settings > Wi-Fi.
- **Closing the command center doesn't end an attempt:** a click outside is easily made
  while waiting. If it fails, the list says so the next time it's opened. One
  attempt at a time.
- **Nothing half-made stays, also after a crash:** a new connection is "volatile" for
  NetworkManager, which forgets it when it fails, and is saved once it works. A saved
  one whose password no longer works keeps the old until a new one does: that is tried
  in a copy.
- **For all users if this one may,** else only for this one, as in GNOME.
- **NetworkManager keeps the password,** in its own files that only root reads. Lux
  hands it over D-Bus, never logs it, and has no secret agent that would keep it in
  the user's keyring instead.
- **Fixed with it:** a click on a saved or open network did nothing. Lux sent the
  object paths as a wrong D-Bus type.
- **Checked** against NetworkManager 1.58 in a VM with simulated radios, not on
  a real network.
- **Alternatives:** a dialog (covers the list); a secret agent (NetworkManager would
  ask us, also when Settings connects: more to get right, for no gain here).

## 2026-12-23 · A card for what's playing in the command center

- **Decision:** the last thing in the command center, under the tiles, only while a
  player plays or is paused: picture, title, artist, previous, play or pause, next.
  Through MPRIS with GIO, no new crate. Of several players, the one that played last.
- **Why there:** nothing else moves when it comes and goes.
- **Pictures** only from `file:` and `data:` addresses, up to 20 MB and 4096 pixels a
  side. Lux gets nothing from the internet by itself, so for a player that names a
  web address (Spotify) it's the app's icon. Read off the main thread, one at a time, so
  a slow folder holds up nothing.
- **Alternatives:** at the top, where the sliders and tiles would jump; in the
  notification pane, as GNOME has it (further from the volume).

## 2026-12-23 · The panel shows every capture, seen in the compositor

- **Decision:** lux-capture's plugin sees every request for a picture where
  Wayfire hands them out, and the panel shows a red button while a program
  captures. A click ends what goes through `ext-image-copy-capture`, so all of
  the portal's, and the app is told. The older protocols can't tell a program to
  stop: the button then names the program to quit.
- **Why there:** the portal knows only its own sharing, PipeWire only what is
  sent through it. Both would miss a program like wf-recorder.
- **A single screenshot isn't shown:** a program counts from its second picture,
  or after 3 seconds with a capture open.
- **Left out:** lux-dock's captures of windows, and lux-capture's recording while
  its own button is there. Both are known by their file next to `lux-shell`'s
  (`is_ours` in `shell/src/sharing.rs`).
- **Not seen:** X11 programs reading other X11 windows, a program started anew for
  each picture, and pictures over Wayfire's IPC, which only programs outside a
  sandbox reach. A fullscreen window covers the panel, and the sign with it.

## 2026-12-23 · Displays page

- **GNOME's page, asking `lux-bridge`** for what it asks Mutter for, on D-Bus under
  Lux's own name, so no program takes Lux for GNOME. **Alternatives:** a page of our
  own (the arrangement of screens is most of the work, and it's there);
  wlr-output-management, as wlr-randr uses (Wayfire puts its own options back at the
  next change of any).
- **The plugin applies, tries and goes back,** not Settings: a choice that can't be
  seen must end without anyone's help. 20 seconds, as in GNOME. Return doesn't mean
  Keep.
- **`displays.ini` stays the only place.** Only Keep writes it, and only what was
  changed, so the rest stays automatic.
- **Not offered:** a primary display (the reason is in `settings/README.md`).
  Mirroring and night light came later ("Mirroring is Wayfire's own", "Night light
  with wlsunset").
- **No sideways rotation, and no patch for Wayfire:** Wayfire 0.11 draws nothing
  blurred on such a screen (`roadmap.md`, "Known bugs"). Alex decided to wait for a
  release with the fix. **Alternative:** a patch of a few lines in
  `compositor/build.sh`, tried and working. It would be the first one for Wayfire,
  and have to keep up with each release. **Changed 2026-12-25:** see "Sideways
  screens, with Wayfire's own fix".

## 2026-12-23 · Notifications are kept across restarts and logins

- **Decision:** `lux-notifications` stores them in
  `~/.local/state/lux/notifications.json` (mode 0600), as JSON with the
  `serde_json` that's there already. Transient ones and pictures are never stored, and
  clearing the last one deletes the file.
- **Actions** come back only if the program that sent the notification is still on
  the same session bus; the others are history.
- **A notification that makes it crash** must not do so forever: the file counts the
  starts that didn't run for 10 seconds, and is dropped after two.
- **Alternative:** only in memory of another process (gone at the next login, and one
  more process to keep running).

## 2026-12-23 · Window previews are the dock's own, a picture a second

- **Decision:** resting on an app's icon for 0.4 s shows its windows as small
  pictures (`shell/src/dock/previews.rs`), also minimized ones and those of other
  workspaces. A click goes to the window, the button on it closes it.
- **How:** Wayfire's IPC lists the windows and tells which one a picture belongs to
  (`lux-capture/identifier`), never the title: two windows may have the same one. The
  dock copies one window after the other through ext-image-copy-capture and scales it
  down while reading it, so there is one full-size copy at a time.
- **A new picture each second, not a live one:** a capture that stays open makes Wayfire
  copy the window at full size each time it draws.
- **The picture never delays the card,** which opens with the app's icon and keeps it if
  the window can't be captured.
- **Cost**, headless with a graphics card and ten 4K windows: 19 ms for a picture; while
  open 5% of a core for the dock and 8% for Wayfire, 4 MB and 30 MB of memory; nothing
  when closed.
- **Hiding them:** `previews=false` in `dock.ini`, or the dock's menu.
- **Alternatives:** `lux-capture/view` (a full-size file for each picture); a Wayfire
  plugin that draws them (live for free, but a pane, its text and buttons in C++).

## 2026-12-23 · `lux-capture source` asks what to share

- **Decision:** the portal's backend asks `lux-capture source`, which lists the
  screens and then the windows in Vicinae, and prints the choice. Before, the
  backend's own lines went to Vicinae.
- **Why:** those showed a window's identifier, 32 letters and digits, and a
  program with a line break in its title could add a line of its own. Now titles
  are cleaned and only shown: the choice comes back as a number, and the backend
  gets the identifier.
- **Costs:** the list has windows also for an app that asked for screens only.
  The backend doesn't say what the app asked for to a chooser of this kind.
- **Alternatives:** a script in `session/portals` (one more thing to install, and
  it would need Python on the image or fragile shell for JSON).

## 2026-12-23 · Sounds of notifications

- **Decision:** a notification has a sound only when its program asks for one with
  `sound-name` or `sound-file`, as in GNOME Shell. Never with `suppress-sound`, in Do
  Not Disturb (critical ones too), or with GNOME's `event-sounds` setting off.
- **How:** names from the freedesktop sound theme (`sound-theme-freedesktop`, on the
  image already as a dependency, now named in `image/packages`). `pw-play` plays them,
  started for each sound with the media role Notification. A file has to be an
  ordinary local one.
- **Limits:** one sound at a time with a second of quiet after it, and five seconds at
  most.
- **Alternatives:** GStreamer or libcanberra in the process (a new crate, and code
  reading sound files where a crash takes the notifications along); a sound for every
  notification (more than GNOME does, and programs that play their own would have two).

## 2026-12-23 · Six more wallpaper pictures, beside the settings app

- **Decision:** two pairs for light and dark (Dunes, Waves) and two single ones (Desert,
  Valley), chosen by Alex from thirteen. They are files of the settings app
  (`settings/pages/data/backgrounds/`, 6 MB), not built into the shell, which has
  only the one it starts with.
- **Why these:** CC0 photos, as the first one, with their sources recorded there.
- **One per monitor: no.** The shell has one picture in memory for all screens and
  measures the panel's text color from it, and GNOME's page and setting know only one.
- **Alternatives:** the Unsplash of today (its license is its own, no longer CC0); GNOME's
  own wallpapers (CC BY-SA, and GNOME's look).

## 2026-12-23 · Replying from a notification

- **Decision:** `lux-notifications` offers `inline-reply`, which isn't in the
  freedesktop specification but in KDE's server: an action of that name, the hint
  `x-kde-reply-placeholder-text`, and the signal `NotificationReplied`.
- **Why:** Brave Origin, Lux's default browser, uses it when it's offered, so web chats
  can be answered; tried with a web page. Programs with KDE's notification library
  (KDE Connect, NeoChat) should too, not tried.
- **How it looks:** a Reply button like the others, in the banner and the pane, that
  puts a one-line field in the buttons' place.
- **The keyboard** goes to the banners only when Reply is pressed, and a click
  elsewhere gives it away again. A banner with an open field stays.
- **The answer** goes only to the program that sent the notification, not to everyone
  on the session bus.
- **What is typed** outlives a new version of the notification, if that can be
  answered too. It's never in the file with the kept notifications.

## 2026-12-23 · Shortcuts page

- **A page of our own,** opened from GNOME's Keyboard page. GNOME's has GNOME Shell's
  shortcuts, which nothing on Lux reads.
- **`shortcuts.ini` has only the changed ones,** and only keys. `wayfire.ini` is never
  written: an update of Lux can change it. **Alternative:** writing `wayfire.ini`
  (it's the user's or the system's, with comments and commands in it).
- **Locking and leaving the session can't be changed** or lose their keys to another
  shortcut, nor can the text consoles, and the volume, brightness, media and power
  keys.
- **`lux-shortcuts` takes one key** while a shortcut is recorded. **Alternatives:**
  Wayfire's `shortcuts-inhibit` or turning its bindings off for that time: both stop
  the lock's key too, and may stay on if Settings crashes.
- **Settings applies its own changes** with the same code as `lux-bridge`. That one
  only hears of a change seconds later when the system has no file watch left.
- **No shortcuts for own commands** on the page so far.

## 2026-12-23 · A window's recording goes through GStreamer

- **Decision:** lux-capture takes the window's pictures over
  `ext-image-copy-capture` and pipes them raw to `gst-launch-1.0`, which encodes
  the same VP9 in WebM. Screens and areas stay with wf-recorder.
- **Why:** wf-recorder only knows places on a screen, so whatever came in front was
  recorded, and the window could leave. GStreamer is on the image already.
- **Measured** on 24 threads, the encoder using four: a 4K window at 60 a second gave
  57 different pictures a second, for 2.4 cores in GStreamer, 0.65 in lux-capture and
  0.9 GB of memory. When it falls behind, pictures are left out and the length
  stays right. Sound starts within 0.1 seconds of the picture.
- **When it's cut off:** killing GStreamer leaves a file that plays to there, without
  its length in it. Killing lux-capture ends the file properly.
- **Without the plugins** (`gstreamer1-plugins-good`, `pipewire-gstreamer`): the
  window's place is recorded, as before.
- **Alternatives:** GStreamer's crates (seven or so, for one pipeline); a patched
  wf-recorder.

## 2026-12-23 · No capture across several screens

- **Decision:** an area stays on the screen it began on.
- **Why:** it isn't small. The toolbar has a window of its own on each screen, so the
  dragged area would have to be drawn over all of them, wf-recorder takes one
  screen only, and with different scales one of them comes out blurred or too
  large. A screenshot of each screen does for the rare case.

## 2026-12-23 · A font for Chinese, Japanese and Korean

- **Decision:** `google-noto-sans-cjk-vf-fonts` is on the image (31 MiB). Without it,
  web pages, titles and file names in these languages can't be read.
- **Typing them:** "Typing Chinese, Japanese and Korean with IBus".

## 2026-12-23 · The login screen turns its screens off

- **Decision:** after 5 minutes without input, GNOME's default, with the code that
  `lux-shell screen off` has. A thread of `lux-greeter` waits for it.
- **The key or click that wakes them does nothing else,** and a held key doesn't
  repeat into the field. Moving the mouse only wakes them.
- **What was typed before stays** in the field.
- **Limit:** a screen plugged in while the others are dark is on.
- **Checked** in the VM, with a key, the mouse and a click on a button. Not on a real
  monitor.
- **Alternatives:** swayidle, as in the session (it can't keep the key from the field).

## 2026-12-23 · Full processor speed for music waits for a real interface

- **Decision:** not built yet. If Balanced crackles with Guitarix on a real
  interface, this is how, as tried in the VM:
- **What tells:** a node in PipeWire with `client.api = "jack"` in the state
  "running", as Guitarix has. A WirePlumber script can note it in a state file, and
  `lux-bridge` watch that. Programs that use ALSA or PulseAudio aren't seen.
- **What switches:** `HoldProfile` of power-profiles-daemon. The profile from before
  comes back when the program that holds it lets go or ends. A profile the user picks
  meanwhile ends the hold, and stays (tried with the daemon's fake driver).
- **Limits to build in:** only when plugged in. Not over Power Saver, which a hold
  would override. After the user picked one, no new hold until all such
  programs have ended.

## 2026-12-23 · The notification pane as separate groups

- **Decision:** the notification pane has no surface around it. Each notification or
  stack, "Clear All" and the calendar is a surface by itself, as on macOS. This
  changes "one surface" (`visual-changes.md`, L-03 and L-04) for this pane only: the
  command center stays as it is.
- **A banner becomes the top card.** Banners and the pane are one list in one window,
  so it doesn't move, and an answer being typed goes on. Several from one app fold into
  their stack; one with an answer in it stands alone.
- **The window only grows down.** When its width or corner changes, Wayfire moves it a
  frame before the program has drawn the new size, and the banner would jump. So a
  second, empty window catches the clicks beside it. While only banners show, the
  height is a whole number of the screen's pixels, or fractional scales blur the text.
- **No notifications:** a card that says so, above the calendar, that can't be clicked.
- **Low screens:** the calendar scrolls with the list when there isn't room for both.
- **Measured,** 50 notifications of 50 apps: the first picture after 35 ms, as before;
  with a banner showing after 40 ms instead of 33, but all in place after 175 ms
  instead of 254. Nothing runs while it's open and still, or closed.
- **Alternatives:** two windows with the banner handed over (a frame with both or
  neither); one window over the whole screen (jumps as it grows to the left).

## 2026-12-23 · The user's wallpaper on the login screen

- **Decision:** `lux-shell` leaves a copy of the picture in `/var/lib/lux/login`, the
  same JPEG as for the lock screen. The login screen shows it once that person is
  chosen. Lux's own picture chosen, or one that can't be read: no copy. Changes
  "Our own login screen", which thought of AccountsService: that has no field for it.
- **Who sees it:** whoever is in front of the computer sees the wallpaper of everyone
  listed there, before anyone has logged in, and at first that of the last one who
  did. Alex agreed to that. Over the file system nobody but its owner, root and the
  login screen: the folder can't be listed, and new files in it get the group `greetd`
  and no rights for others (mode 3753).
- **For a typed name** it's always Lux's: the picture would tell that there is such an
  account.
- **What a user could do there:** fill the disk, as in `/var/tmp`, or take another
  one's file name first, which costs that one the picture here.
- **The login screen trusts none of it:** an ordinary file, no link, that belongs to the
  account it's named after, of 32 MB at most. It's decoded as every wallpaper is, by a
  process that can be ended, and only as a JPEG. The darkening is measured there too.
- **To the desktop without a jump:** the login screen passes the file and the
  darkening on to the session through greetd, for `lux-curtain`.
- **Only on the image:** without the folder nothing is written.
- **Alternatives:** a folder all can read (no simpler); reading the home (closed to
  others, and should stay so).
- **`libc`** is a direct dependency now, for the flags that open the file. GTK's crates
  had it already.

## 2026-12-23 · Fingerprints on the login and lock screens

- **Decision (Alex):** `fprintd-pam` on the image, with fprintd and libfprint (2 MB).
  Password first; Enter on the empty field asks for the finger. PAM lines of our own
  for greetd and gtklock only. sudo and polkit stay with the password.
- **Not authselect's `with-fingerprint`:** it puts the reader first, everywhere, so
  a typed password would wait until the reader gives up.
- **An empty Enter that asked for the reader ends there,** whatever the reader says.
  It never reaches the password's steps, where faillock would count it, or an
  account without a password would let anyone in.
- **Without a reader or an enrolled finger** all is as before. That includes that
  Fedora's `nullok` lets an account without a password in at the login screen.
- **The login screen says so only for the people it lists,** not for a typed name,
  which would tell that the account exists. For that its user may ask fprintd who has
  a finger enrolled (a polkit rule); enrolling takes another right.
- **faillock,** which is off on the image, wouldn't stop a finger.
- **Limits:** the lock screen doesn't say that a finger works, and gtklock lists each
  of the reader's messages. A finger doesn't open the keyring.
- **Enrolling is in Settings > Users,** with a patch: GNOME shows it only with a setting
  that GDM brings.

## 2026-12-23 · Our own password window, in place of mate-polkit

- **Decision (Alex):** `lux-polkit`, a program of its own in GTK4 that looks like the
  lock screen's field on Lux's dialogs. `mate-polkit` leaves the image and the packages
  for `luxdev`, where it can be uninstalled.
- **polkit's helper checks the password,** as for every agent. A mistake here can't
  let anyone in.
- **D-Bus by hand:** it's two methods and one call, fewer than another C library and
  its binding would be worth.
- **What is believed:** only polkit's calls. The message is shown as plain text and
  cut. The program under Details is the file of the process that polkit names, not a
  name it gave itself. For pkexec that is the program that ran it.
- **One window at a time,** the others wait. polkit restarting ends all of them.
- **The password starts the attempt.** PAM isn't asked before, so what it says
  first, such as that an account is locked, comes after Enter.
- **Only in a real session,** as the lock screen: nested it would answer for the host's.
- **Alternatives:** mate-polkit with Lux's GTK3 theme (looks foreign, takes no
  keyboard for itself); libadwaita's alert dialog (needs a window under it).

## 2026-12-24 · A computer on battery sleeps when idle

- **Decision:** after 15 minutes without input, once locked. Settings > Lock Screen
  changes the time or turns it off. Plugged in it never sleeps by itself. **Changed
  2026-12-25:** off by default, see "Sleep on battery is off until a laptop wakes from it".
- **`lux-lock` looks again each minute** from then until the next input. A single look
  would miss a computer unplugged later, which would run empty.
- **Through logind's Suspend,** and not while a program holds off idle or sleep.
- **Alternative:** logind's `IdleAction`. It knows neither the power source nor the
  user's `lock.ini`.

## 2026-12-24 · Mirroring is Wayfire's own

- **Decision:** `lux-displays` sets it, from one key in `displays.ini`, `mirror`. The
  Displays page offers GNOME's Join and Mirror.
- **The file stays as it is** when the other screen is gone: the screen has its own
  picture until that one is back.
- **Limits:** Wayfire stretches the picture to the whole screen, so the page offers only
  resolutions that all screens have. A screen that's turned can't be mirrored, so the
  page hides that choice meanwhile. Night light doesn't reach the screen that shows
  the other's picture (read in Wayfire's source).
- **Alternative:** wl-mirror, a program with a window on the other screen (not tried).

## 2026-12-24 · Night light with wlsunset

- **Decision:** `lux-bridge` follows GNOME's settings and runs wlsunset at one
  temperature during the night.
- **Not wlsunset's own schedule:** it takes a night that starts after midnight for a
  whole day, and misses a change to summer time.
- **Limits:** the colors change at once, not slowly. The screen flashes when the
  temperature changes. There's no location, so no sunset. The colors weren't seen
  yet: neither a nested session nor the VM can change them.
- **Alternatives:** gammastep (larger, no better here); the protocol in `lux-bridge`
  itself (about 150 lines, no flash and a slow change: the next step if the flash
  bothers).

## 2026-12-24 · Typing Chinese, Japanese and Korean with IBus

- **Decision:** IBus with Intelligent Pinyin, Anthy and Hangul on the image (233 MiB),
  through Wayfire's `input-method-v1` plugin and a small one of ours. In a trial it
  worked in GTK 3 and 4, Qt, Brave and X11 programs.
- **Only for who chose an input method:** then `lux-bridge` loads both plugins and
  starts IBus, about 108 MB of memory. With the plugin but without IBus, GTK 4 loses
  dead keys, so neither may be in `wayfire.ini`, and both stay until logging out.
- **One list and one key** for layouts and input methods, in GNOME's own setting.
  IBus's own switcher would be a second list, and takes Super+Space.
- **Our plugin, `lux-input-method`,** is for two faults. Password fields lost their
  first letter while an input method was on: now 540 of 540 arrived whole (GTK 3, GTK 4,
  Brave). And the candidates for X11 programs took the keyboard. It relies on
  Wayfire 0.11's insides: check it at each release (`compositor/README.md`).
- **The daemon starts before the panel program** (`session/lux-ibus`). The other way
  around, the first words after 24 of 33 starts came out as plain letters.
- **The lock screen's password** never goes through it: only layouts can be switched there.
- **Limits:** X11 programs show the candidates at the bottom of the window. A layout
  IBus doesn't know types pinyin with US letters. A window open while IBus crashes
  composes again only once it gets the focus anew.
- **Alternatives:** Fcitx 5 (without the two faults, but 396 MiB, and Settings would
  need a list of its own); a patch for Wayfire.

## 2026-12-25 · Night light and input methods in the `luxdev` session

- **Decision (Alex):** `wlsunset`, IBus and its three engines join the host packages
  for `luxdev`. Night light's colors and typing on a real keyboard can only be tried
  on real hardware. Without them the session works, and lacks just these two.

## 2026-12-25 · No Flatpak, native packages first

- **Decision (Alex):** the image comes without Flatpak, and apps are chosen from
  native packages, Fedora's first. Nothing on the image needs it, and it takes 14 MB
  with what only it uses. **Changed 2026-12-25 (Alex):** from Fedora, another repository
  or built by Lux. Flathub is only a list to find apps in.
- **Users can always install any RPM package they want (Alex).** It's a condition for the
  base system, not an extra. The image's system part can't be changed while it runs, so
  whether an image can meet it is open: `rpm-ostree install` is on it, but wasn't tried.
- **What it costs:** apps that are only on Flathub are out. **Not since that change:** Lux
  can build them.
- **What stays:** the rules for sandboxed programs in `session/wayfire.ini` and the
  override in `lux-session`. They do nothing without Flatpak, and are there for who
  installs it.

## 2026-12-25 · Lean 70/30, and stable means a way back

- **Decision (Alex):** 70% cutting-edge, 30% stable, in place of 60/40. And what counts
  as stable: that there's always a way back. Risky is only what can't be recovered
  by any means. It goes for files, settings, updates and logins alike.
- **With it:** Alex's priorities first, building what isn't there; candidates from
  beyond Fedora's packages; new or unmerged code gets tested, not turned down.
- **Why:** proposals had leaned more careful than 60/40. Stamp, a new mail app, was
  left out because Fedora doesn't package it, and Google Drive in Files, Alex's first
  priority, was only named as possible because its code isn't merged.
- **What follows:** a way back is a condition for the base system too, beside
  installing any RPM package ("No Flatpak, native packages first").

## 2026-12-25 · Online Accounts page, from GNOME Online Accounts

- **Decision:** Settings has GNOME's Online Accounts page, after Startup Apps, and the
  image GNOME Online Accounts (GOA) with `gvfs-goa`: 3 MB on disk, and about 11 MB of
  memory once Files is open, also without an account (`goa-daemon` 7, `goa-identity-service`
  3, `gvfs-goa-volume-monitor` 1). Google comes first for Alex, then Apple and Microsoft.
  Mail, calendar, contacts and Google Drive build on it, whichever apps win.
- **Why GOA:** Calendar, Contacts, Geary, Evolution and Stamp read their accounts
  from it, and it brings its own registration with Google and Microsoft.
- **Other apps' "Online Accounts" buttons work on the image:** they ask for GNOME Settings
  by name. `lux-settings` answers on D-Bus in its place, both ways GOA and the apps
  ask, but only where GNOME Settings isn't installed, and only the image has the files
  that start it for that. These callers pass no activation token, so Wayfire would leave
  an open Settings window behind the others: it's shown anew instead. Files asks the same
  way for three pages that Lux leaves out: Settings says so, instead of opening just anywhere.
  With GNOME Settings installed the buttons do nothing in a Lux session, as it only runs
  under GNOME.
- **No file in the way of Fedora's GNOME Settings:** rpm-ostree refuses a package that has a
  file of the image with other contents (read in its source, not tried). So the files for
  these buttons are in a D-Bus folder of Lux's, which `session.d` adds, and in
  `applications/gnome/`, which counts as part of the name; a helper program of the About
  page has a name of its own. D-Bus takes the package's file when both are there. 32 more
  files are in both, the same as long as both are of one release.
- **Coming back from the browser:** Google's and Microsoft's sign-in ended behind Brave, with
  nothing to say that it worked. Settings now comes to the front, and Brave hands over
  without its question, whose highlighted button was Cancel. Lux allows it for the three
  sign-in sites only, and only to open GOA's own handler.
- **Logging out and straight back in** left all accounts without their passwords: systemd keeps a
  user's services for 10 seconds, and the old `goa-daemon` can't read the new session's
  password store. `lux-session` stops it at the end of a session, and at the start of one.
  When an app brings Evolution Data Server, check its services for the same.
- **A closed account window is freed a moment later:** with animations off, GOA (3.58.1) freed it
  while it was still at work in it and waited for itself. Settings hung each time a
  Google account signed in again. Our patch gets around it; the fault is GOA's.
- **The password store's question stays above other windows,** with a rule in `wayfire.ini`. It
  belongs to no window, so one click hid it.
- **Evolution Data Server waits for the first app that uses it:** 291 MB with WebKit and
  `evolution-ews-core`, and until then nothing would. The page is complete without
  it. An app brings the server by itself, but not `evolution-ews-core`, which is
  for Microsoft's accounts and only a weak dependency: name it then.
- **Tried** in a container with a local mail server: adding through the form, removing, a
  locked password store, no network, and logging out and in again after 0 and 2 seconds
  through greetd. Google's and Microsoft's real sign-in up to the first form; the whole way
  with a stand-in for their servers: adding, the same account twice, a refusal, and signing
  in again, with animations on and off. No real account.
- **Limits:** no button for Apple. iCloud goes by email and WebDAV, with an app-specific
  password, and its calendar is said not to work (GOA's issue 369). An email account
  can't sign in again, only be removed and added, by a bug of GOA's; that and smaller
  ones are in `settings/README.md`. Nothing on the page reaches Google Drive.
- **Alternatives:** a page of our own over GOA (the same windows, which are GOA's, and
  more to keep); a small service that owns GNOME Settings' name and passes calls on (one more
  program for what 60 lines do in Settings); KDE's accounts (the GNOME apps can't read
  them).

## 2026-12-25 · Sideways screens, with Wayfire's own fix

- **Decision (Alex):** a screen can be turned by 90 and 270 degrees, in Settings and in
  `displays.ini`. Wayfire has merged the fix for blur there (#3171, on 2026-10-24), so
  `compositor/build.sh` applies it to the pinned release, from `compositor/patches/`.
- **Only what Wayfire has merged goes there.** Such a patch goes away with the next
  release. A fix of our own would have to be kept up with every one.
- **Why not wait:** the last releases were in August 2024, August 2025 and July 2026.
- **It can't go wrong unnoticed:** a patch that doesn't fit exactly stops the build, also
  one that the release has already. A changed one starts a fresh build, in CI too, and
  `image/check-copies.sh` sees when the image's build would miss them.
- **Mirroring stays upright.** Wayfire copies a picture as it is, so a turned screen's would
  lie on its side. In Settings, Mirror turns the screen upright; over D-Bus, `lux-bridge`
  refuses and says why.
- **Tried** headless with a graphics card, at 90 and 270 degrees, scales 1, 1.67 and 2:
  panel, dock and its previews, notifications, command center, volume, dialog, windows with
  both kinds of title bars, screenshots and recordings. Settings: turning, going back
  after 20 seconds, keeping it into the next session, and two screens. No real monitor.
- **Way back:** in Settings, 20 seconds without an answer. For the patch, delete it and
  build again.
- **Limits:** at 1.67 a line of a closed pane can stay (`roadmap.md`, "Known bugs"; 180
  degrees had it before). The login screen stays upright.
- **Alternatives:** wait for the release; build Wayfire's main branch (60 more changes,
  and plugins may have to follow).

## 2026-12-25 · The power button and Ctrl+Alt+Backspace ask first

- **Decision (Alex):** the power button opens the Power Off question. Before, logind turned
  the computer off at once, with all that was open. On the lock screen, where no question
  can be seen, a press lets the computer sleep. Ctrl+Alt+Backspace, which ended the
  session at once, opens the Log Out question; pressed again while that is open, it ends it.
  Not within its first second: two quick presses are a slip of the finger, and nobody has
  read the question by then.
- **The panel does it,** as it shows the question: it holds logind's `handle-power-key`
  lock and has Wayfire tell it about the key over IPC. When it dies, both go with it: the
  button turns the computer off by itself again, until the panel is back, seconds later.
- **Asleep, and for 2 seconds after waking, a press does nothing:** it's the one that
  woke the computer. On PCs the kernel sends a key then ("Fixes from a review of main").
- **The same while all screens are dark, and for 2 seconds after:** the press lights them,
  as any key does, and the next one counts. Without this, someone who pressed it to see the
  lock screen sent the computer to sleep. The panel learns it as night light does, through
  wlr-output-management.
- **Always a way out:** Ctrl+Alt+Backspace runs `lux-shell leave`, a process of its own. It
  ends the session when the panel is gone, or hasn't answered after 5 seconds. As before,
  it does nothing on the lock screen.
- **These questions come with no app open too:** a key is pressed by mistake more easily
  than a menu's row.
- **The launcher's Log Out, Reboot and Power Off** open Lux's questions, set in Vicinae's
  settings (`theme/generate.py`). Its own would have ended the apps without asking them.
- **Tried** in a container with systemd, logind and greetd of its own, with Wayfire's
  test plugin for the keys and a stand-in for the sleep: all of the above, the panel
  killed, stopped and gone, and powering off to the end. No real button and no real sleep.
  Dark screens: one, two, and one of two switched off for good, which doesn't count.
- **Limits:** on a text console (Ctrl+Alt+F3) of a running session the button likely does
  nothing, as the lock holds there too. The same while the panel is frozen, not crashed:
  its lock stays, and nothing restarts it. A systemd watchdog would, if it's ever seen.
  Holding the button down until the computer cuts the power isn't Lux's and still works, and
  so does Ctrl+Alt+Backspace. Vicinae's Soft Reboot is still its own.
- **Way back:** in `session/wayfire.ini`, without `exit = none` the key is Wayfire's again.
  For the button, leave out `power_key::run` in `shell/src/main.rs`.
- **Alternatives:** `lux-bridge` holding the lock (while the panel is gone the button would do
  nothing); a key binding in `wayfire.ini` (it outlives the panel); `HandlePowerKey=ignore` for
  logind (on the login screen too, and with nothing to fall back on).

## 2026-12-25 · The apps close before the session ends

- **Decision (Alex):** after Log Out, Restart or Power Off is chosen, every window is asked
  to close, as with its close button, and it goes on once they are gone. An app with unsaved
  work shows its own question. KDE does the same since Plasma 6.
- **After 2 seconds** a card names the apps that are still there, with Cancel and Close
  Anyway. Not after 10: with a question open nothing happens by itself. When the last
  window closes, it goes on, also from the card.
- **The app's question comes to the front,** from another workspace and minimized too, one
  app after the other. A click on a name brings that app's window: one that doesn't answer could
  hide another's question. If it's in front already, the click asks it again.
- **The card stays out of the way:** above the dock, or below the panel when the window in
  front is low. Browsers ask at the top of their window and most other apps in its middle,
  so what counts is a point between the two. At first it was the middle alone, and the
  card covered Brave's question. It takes no keyboard, so what is typed goes to the app. The
  launcher is closed first: it would stay over the questions.
- **Asked once each,** and again only by that click. Windows that open later aren't: they are
  most likely the questions.
- **Closed apps stay closed after Cancel,** and the card says so. Nothing can open them
  again as they were.
- **Always a way out:** Close Anyway, or Ctrl+Alt+Backspace for Log Out. If the windows
  can't be asked, a question says so and offers it at once.
- **Tried** in the same container: gnome-text-editor with unsaved text (saved from its
  question), foot, GTK 3 programs with a question window, one of them on X11, one that
  ignores the request, one that is stopped, a slow one, six at once, minimized, on another
  workspace, and none. Brave with typed text and with two tabs, in a normal window and
  maximized, and gnome-text-editor maximized: the card covers no question.
- **Limits:** a libadwaita app whose question is still open closes that question at the next
  request, after a Cancel on the card and a new Log Out, or at a click on its name. A click
  on the name brings it back. A program without a window isn't asked: systemd ends it, as
  before. If powering off needs a password, that is asked after the apps have closed.
- **Brave doesn't ask "Close all tabs?" (Alex):** it would for each window with more than one
  tab, so most logouts with Brave open would wait for an answer. New profiles start with
  `brave.enable_window_closing_confirm` off (`session/brave-preferences.json`). Typed text is
  still asked about, and the tabs came back after the next login. It doesn't ask either when a
  window is closed by hand. Older profiles keep the question, which has its own "Don't ask me
  again".
- **Alternatives:** asking the apps first, then the user (closed apps for a wrong click);
  ending what is left after a time (loses the work of who went for a coffee); the session
  protocols of X11 and GNOME (more to build, and only for programs that speak them).

## 2026-12-25 · An edited screenshot is a file of its own

- **Decision (Alex):** Satty saves the edit beside the original, "Screenshot … (edited).png",
  and that one is shown and copied. Editing it again gives "(edited) (2)". Closing Satty
  without saving leaves the original alone, on the clipboard too.
- **Why:** an edit replaced the only original, and what was on the screen often can't be
  taken again.
- **Tried** in a container with the real Satty: saving, copying, editing again, drawing,
  and closing without saving. Its Save As wasn't tried: another name or folder there is
  only saved, as before, not shown.
- **Cost:** two files after an edit.
- **Alternative:** the original in the trash (one file left, but the way back is hidden).

## 2026-12-25 · gtklock 5.0.1, built by Lux

- **Decision (Alex):** the lock screen runs gtklock 5.0.1, built by `apps/build-gtklock.sh`,
  on the image and for `luxdev`. Fedora has 4.0.0, from 2024. The cutting-edge side.
- **Fedora's package stays beside it,** so Lux's is called `lux-gtklock`. The package brings the
  PAM file both use, a library and the translations. And it's the way back: `lux-lock`
  takes it when Lux's is missing, can't start or has crashed twice. The first crash still
  brings the plain look. On the host nothing changes in the list of packages.
- **What 5.0 changes:** it no longer uses freed memory when the monitor in use goes away.
  New are a command to run when idle, a preview that any password unlocks (Lux uses
  neither), and SIGUSR1 to unlock; SIGTERM, which `lux-lock --unlock` sends, still does. Layout and
  style files are as before.
- **One new rule in the style:** when the field moves to another screen, gtklock adds an eye
  to show the password, which does nothing in Lux's layout. It's hidden.
- **Tried** in a container with a session of its own: wrong and right password, unlocking by
  command, three crashes in a row, Lux's build missing and without one of its libraries, a
  stopped unit, the screen in use unplugged with half of the password typed (it moves along),
  the only screen gone and back, both many times, and the lock before a stand-in for sleep.
  No real monitor, sleep or fingerprint reader, and the whole image wasn't built with it.
- **Limits:** if the screen goes away just while a wrong password is checked, its dots stay in
  the field, or gtklock crashes and comes back plain. 4.0.0 crashes there too. A module for
  gtklock 4, from a user's own gtklock settings, stops 5 from starting: Fedora's then
  takes over after about a second, too late for a lock right before sleep. Fedora
  packages no such module.
- **It's a stopgap:** its author calls 5.0.0 "probably the last gtklock release" and takes no
  more changes. Next is a locker of Lux's own in GTK4 (`roadmap.md`).
- **Alternatives:** Lux's build under gtklock's own name, without the package (nothing to fall
  back on, and who installs the package on the image gets a conflict); staying with 4.0.0.

## 2026-12-25 · Sleep on battery is off until a laptop wakes from it

- **Decision (Alex):** `sleep-on-battery` is 0 by default. The setting stays in Settings >
  Lock Screen, and who chose another time keeps it.
- **Why:** nobody has seen a laptop wake from it, and a computer that doesn't wake loses what
  wasn't saved. A VM on aarch64 with kernel 7.3.10 didn't. What has no way back passes tests
  before it's on by default.
- **Back on** once Alex's laptop wakes each time (`roadmap.md`, Phase 3).
- **Cost:** a laptop left alone on battery stays on, with its screen off, and UPower turns it off
  at 2 percent. Closing the lid still lets it sleep, as on any Fedora.
- **Alternative:** a marker that notices a failed wake and turns it off (only worth it if a
  laptop fails).

## 2026-12-25 · Din, Penguin Mail and Kiwi Weather, as a trial that is off

**Changed 2026-12-26:** they are on the image ("Calendar, mail, weather and Google Drive are built in").

- **Decision (Alex):** Din for the calendar, Penguin Mail for mail and Kiwi Weather for the
  weather, built by Lux with patches. **Not on the normal image and shown to nobody** until
  signing in with a real Google account was seen to work. The cutting-edge side: all three are
  weeks or a few months old, mostly by one person each, so Lux has to be ready to carry them.
- **Why these:** in hands-on tests they did best what an ordinary user does all day, and took Lux's
  colors. Lux has 22 patches for them, first of all against losing something
  (`apps/README.md`). One gap is left: a task typed in Din while its server is down is lost.
- **Way back:** mail and online calendars stay on their servers. Din's own calendars are plain
  `.ics` files with backups, and Kiwi has only a list of cities.
- **Din's 20 Python packages stay in Din's own folder (Alex),** where no other program sees them.
  Fedora lacks ten of them, and one is too old.
- **Google's calendars go in Din,** through Online Accounts. Penguin Mail's own calendar asks for a
  second sign-in, which Google is said to block.
- **How:** `image/build.sh --preview-apps` builds a second image on top of the normal one, whose
  build doesn't change. `image/vm.sh preview-apps` puts them into a running VM. Both bring Google
  Drive too since 2026-12-26, so one account can be tried with all of them.
- **Reminders come from Evolution Data Server's service,** not from Din's helper: once each, with Din
  open, closed and never opened (tried with online and local events). The helper's look better,
  but it reads the calendars only once a day, so it would miss what the phone added since.
- **Logging out and straight back in:** left over from before, Evolution Data Server no longer got at
  passwords in the password store, and a calendar with a password of its own stopped updating.
  One from Online Accounts went on. `lux-session` stops these services too now.
- **Cost:** about 450 MB on the image, 140 of them the apps; the rest is Evolution Data Server
  and WebKitGTK, in two versions because that server's package needs both. 185 MB of memory
  from the login on, before anything is opened: Penguin Mail waiting in the tray 60,
  Evolution Data Server 125. To settle before they're on for everyone.
- **Tried** in containers and a VM (aarch64), with local servers. **Not tried:** any real account,
  x86_64, and the whole preview image built in one go.
- **Offline, Din refuses to change repeating events** in online calendars (2026-12-26). Evolution Data
  Server sends such a change wrongly, and from then on that calendar never syncs again. The
  other way, a patch for Evolution Data Server, means building that too: only if this gets in
  people's way. By its source (3.62.2) it's one condition in `ecmb_upload_local_changes_sync`:
  an event whose address on the server is known has to be sent as a change, not as new. Not tried.
- **Before it's on for everyone** also: Open-Meteo's terms (free for non-commercial use only). Kiwi's
  forecasts come from there, and Din's weather, which is off until the user turns on its online
  extras; its search for places then asks photon.komoot.io and nominatim.openstreetmap.org.
- **Before an image with them is published:** the licence texts of the Rust libraries inside Kiwi and
  Penguin Mail, one file per program made from its `Cargo.lock`. Satty lacks them too.
- **Alternatives tried:**
  - Mail: Geary 51 (no Microsoft accounts, a web link can attach a local file, mail that sticks
    unnoticed in its outbox), Evolution (the safest, and what to fall back on, but it looks and
    works unlike the rest), Thunderbird (reads no Online Accounts, so a second sign-in, and
    Lux could never show its calendar), Stamp 0.6 (looks right, but doesn't search the text of
    messages and wasn't reliable in the combined inbox; look again around GNOME 52).
  - Calendar: GNOME Calendar 51 (an event soon after midnight can stop it from starting, until a
    waiting change is merged; a new event is lost without a word when the server is down).
  - Weather: GNOME Weather 50 (shows 0° and sun without a network, and lacks towns as large as
    Rostock).

## 2026-12-25 · Google Drive in Files, from GNOME's unmerged backend, as a preview

**Changed 2026-12-26:** it is on the image, still behind its switch.

- **Decision:** `apps/build-google-drive.sh` builds gvfs's new Google Drive backend (merge request
  323, at a fixed commit) with Lux's patches, and the library of GNOME Online Accounts that
  offers it. A switch on Settings' Online Accounts page turns it on. Off by default, and for the
  preview image only, until Alex has tried it with a real account. How it works, its limits and
  that try are in `apps/google-drive.md`.
- **With it:** Alex's first priority among the cloud drives, right in Files, with no program of its own.
- **Why the patches:** as it stands, the merge request loses files for good. It deleted instead of
  using Drive's trash, also the folder in the way of another; took a cut download for a whole one and then
  deleted the original; cut files that had grown on the web; hid the second of two files with one name,
  and deleted both with their folder; left half a file when a program was killed; and stopped the whole
  drive while one answer was missing, or for good with many programs at once. 106 of 225 checks failed
  on it.
- **Trash, never delete:** the request that deletes for good is gone from the code. Shift+Delete in Files
  still says "permanently", and puts it in Drive's trash.
- **Google documents can't be moved off,** only copied: what arrives is an export. The alternative was to
  put the original in the trash after the export, which leaves a lesser file and hides the real one.
- **Saves go in pieces,** as Google's own libraries do it: the last one makes the new version.
- **Lux's own program for gvfs's folder in `/run/user`,** through which programs that don't know gvfs
  write. Fedora's says "saved" also when the upload failed, as seen with Google Drive, WebDAV
  and a Windows share, and on the first two `mv` then deleted the only copy. So it is used for every drive, also with
  Google Drive off. It finishes the upload when nobody has the file open for writing any more. To
  finish at the first close was simpler, and cuts what a shell writes; to make the folder read-only for
  cloud drives was the way out if this hadn't worked. A copy of what failed stays in the home folder
  for programs that don't look at the error. It also no longer ends, with every share in it, when
  many programs use one file at once, as Fedora's can.
- **Beside Fedora's packages, not in their place:** folders of its own, a drop-in for gvfs's unit and a
  D-Bus file in `/usr/local`. When Fedora has other releases than these were built for, Fedora's own
  start, without Google Drive. To replace Fedora's library was simpler, but an update would have
  undone it silently, or left two releases that crash each other.
- **The switch asks for a new sign-in:** an account from before has no right to Drive, and only Google can
  give it. A setting in `/etc/goa.conf` was the alternative: only an administrator can change it.
- **What two reviews found** is fixed and has tests: a recording cut and pasted into My Drive while it was still
  written lost its end; an incomplete list passed for a whole folder; Merge didn't work for copies; a
  move that failed had been done. Left as limits, since the backend can't change them: Undo after Delete in Files does
  nothing, and Text Editor saves over a change from the web without asking.
- **Tried** in a container without a network, with a pretend Google (the backend speaks HTTP/1.1 only, as its author
  chose; the accounts service also HTTP/2), with checks for memory errors, and with a Windows and a WebDAV share (`apps/tests/google-drive/`). No real
  account: whether the real Google does as its documentation says is open.
- **Cutting-edge** side of 70/30: unmerged code. The way back is Drive's trash and its versions.
- **Alternatives:** the author's packages (the same faults); rclone as a mounted folder (a sign-in
  and settings of its own, and no part of Online Accounts); waiting until GNOME takes the merge request.

## 2026-12-26 · One near black look with pastel accents, and four bigger parts

Alex's answers to the second visual change list (`change-list-2026-12-26.md`, as it
was given). `visual-changes.md` has the state of each change and the tested rules.

- **Only a dark style** (L-22): near black, neutral grays, pastel accents. The light style
  goes, with the Dark Style tile and the choice in Settings > Appearance. A program that
  forces light itself keeps Adwaita's plain light look. Replaces the accent cap at 0.55 (L-01)
  and the readable secondary text (L-02) of 2026-12-23. *Costs:* white text on a pastel
  button has a contrast of about 1.9:1, where 4.5 is the usual minimum; high contrast goes
  back to dark text. Who wants a light desktop has none.
- **More CSS rules for apps:** the outline of windows, dialogs and menus, and no lines
  between list rows.
- **The lock screen shows AM or PM, and unlocking fades** (L-09, L-10). Both reverse 2026-12-23.
  The fade is a plugin of Lux's own, not a fork of Wayfire. The desktop must never show
  before the lock is really gone.
- **Kept from 2026-12-23,** against the list: the 2px focus ring (L-21), the panes' motion as
  GNOME Shell's (L-10), and no hover fill in the dock (L-08).
- **See-through app windows** (L-23) behind a switch, off by default until Alex has seen them
  and their cost is measured.
- **Vicinae built by Lux** (L-24), with a patch that takes the tiles off its symbols.
  *Costs:* a patch to carry through each update.
- **Calendar events and weather now** (L-14, L-19), not later. Real data only, each read by a process
  of its own. Weather is off until the user picks a city, never automatic location.
- **The weather library's contact is Lux's GitHub page** (`https://github.com/lexz451/lux`).
  libgweather sends one with each request. *Costs:* it asks for an email or a contact form
  and advises against a bug tracker, and the address has Alex's user name in it.
- **Events only where a calendar app is:** Evolution Data Server doesn't go on the normal
  image (about 125 MB of memory). Events show wherever it's installed, as on the preview image.
  **Changed 2026-12-26:** it is on the image now.
- **Three rules more with see-through windows:** a sidebar that slides over the content is solid,
  which the list has for this case (the text behind showed through at 2.67:1), and so are
  dialogs, whose text had the page behind it, and the knobs of sliders and switches, which
  let the track through.
- **Alternatives:** keeping light beside it (every change checked twice); the list's sample
  data for events and weather (a desktop that shows made-up appointments).

## 2026-12-26 · The brightness limit and see-through windows are a Lux plugin, lux-glass

- **Decision:** a plugin of Lux's own blurs behind the surfaces in `blur_by_default`, and behind
  app windows when asked, and keeps what's behind at 40% brightness at most. It takes the
  surfaces over from Wayfire's blur and uses that blur's library and settings. Programs ask it
  over Wayfire's IPC (`lux-glass/state`, `watch`) and draw their surface at 70% only while it
  says the limit is there, else at 92%. See-through app windows use a second complete style,
  `gtk-glass.css`: `lux-bridge` turns the link `~/.config/gtk-4.0/gtk.css` to it, only when
  that is a link to Lux's and only once the plugin says windows are blurred.
- **Why:** over a white picture, faint text on a 70% surface drops to about 3:1 without the
  limit, and Wayfire's blur has none. A plugin needs no fork and no patch. Any failure leaves
  surfaces at 92% and windows solid. One complete file settles the order of the styles and
  can't fail on a missing import.
- **Costs:** code that follows `plugins/blur/` and uses protected parts of Wayfire's blur, to
  check at each release (`compositor/README.md`). Frame time over a moving picture: 8.2 ms with
  three glass windows, 4.5 without, 14 with Wayfire's blur (headless, M2, one run each); battery
  isn't measured. GTK reads `gtk.css` only when an app starts, so open apps change when started
  again; turning off leaves the plugin on until logout. After a crash of the whole computer the
  link stays see-through, also in the user's other desktops, until Lux has run again.
  Dialogs and the knobs of sliders and switches are kept solid by rules on parts inside
  libadwaita (`theme/README.md`), to measure again at each release.
- **A slow switch** where a user has used up the 128 inotify instances (seen on the development
  host): changes to Lux's settings files are then seen within about 5 s. Nothing changed for it,
  and the limit on the image isn't raised: how many a real session uses isn't measured.
- **Alternatives:** a patch to Wayfire's blur (against the rule to carry only merged ones);
  solid surfaces only (no see-through look); rewriting one `gtk.css` (could lose the user's).

## 2026-12-26 · The unlock fade is a plugin beside Wayfire's session lock, with a black cover

- **Decision:** `lux-unlock` leaves Wayfire's `session-lock` to do all locking and unlocking. When
  a screen is unlocked, it keeps the lock screen's last picture and fades it in 250 ms. While a
  screen is locked it draws black under the lock screen, without a time limit. `lux-lock --wait`
  also waits 0.2 s after "locked" before the computer sleeps, and gives a locker that crashes as it
  starts about four seconds to come back.
- **Why:** the fade needs the compositor, and nothing may show the desktop early. The picture
  starts only for a screen Wayfire has already unlocked. The cover closes a gap in Wayfire 0.11,
  which leaves the desktop visible until the locker has drawn (not reported upstream, Alex's
  choice); without it the wait before sleep didn't help.
- **Costs:** a short black at each lock (42 to 95 ms with `lux-gtklock`); to check at each
  Wayfire and wlroots release. A locker that never starts still lets the computer sleep
  unlocked, and the journal says so: stopping the sleep instead is open. Not tried with a real
  suspend or monitor.
- **Alternatives:** changing Wayfire's plugin (a fork); no fade (the list and Alex want one); no
  cover, keeping locks without a black flash (the desktop stays visible while a slow locker
  starts); waiting for a drawn frame over IPC (more code than the fixed wait).

## 2026-12-26 · Weather through libgweather, in a process of its own

- **Decision:** `lux-weather` asks libgweather, through the crate `libgweather` 4.8, for the city
  the user picked from its offline list, and serves the panel and the notification pane over the
  session bus. It asks nothing without a city. The contact it sends is Lux's GitHub page
  (`2026-12-26`, above).
- **Why:** it is on the image already (`gnome-settings-daemon`), has the services, caching and a
  city list that is searched without sending what one types, and its crate brings no async
  runtime. A process of its own keeps a crash or a slow network away from the bar.
- **Costs:** the list has 4349 cities and misses some (Rostock), and a forecast is for the city's
  airport. MET Norway asks to be credited, and counts all requests of all installs together. A
  US city's forecast comes from the US service, chosen by Lux, since libgweather never falls back
  from it. The whole shell needs `libgweather-devel` to build.
- **Alternatives:** MET Norway directly (the same data, with our own HTTP, parsing and geocoder);
  Open-Meteo (every town and daily high and low, but its free use is non-commercial only, which a
  shared image can't promise).

## 2026-12-26 · Events through libecal, in a process of its own

- **Decision:** `lux-events` reads Evolution Data Server's calendars with its C library `libecal`,
  declared by hand in `shell/src/events/eds.rs`, where all its unsafe code is. It never creates,
  changes or removes. Its unit is skipped where the library is missing or another version
  than it was built with.
- **Why:** libecal works out repeating events with exceptions, moved days and time zones, which
  no Rust crate does together with reading the server; no crate binds it. A process of its own
  can crash without taking the notifications.
- **Costs:** the declarations have to be checked at each new Evolution Data Server (3.60 on
  Fedora 44, 3.62 on 45; tried with 3.60), and the whole shell needs its `-devel` packages to
  build. The server starts at the first opening of the pane and stays until logout: 52 MB with one
  small calendar. With `lux-dev` on another release than the host, `luxdev`'s session has no
  events.
- **Alternatives:** the server's private D-Bus interface with a crate for repeats (more to keep
  right); `gnome-shell-calendar-server` (only in `gnome-shell`'s package, and it watches
  reminders too); Python through gi (a Python package).

## 2026-12-26 · Lux's Vicinae is built from the package's release, and falls back to the package

- **Decision:** `apps/build-vicinae.sh` builds only `vicinae` and `vicinae-server` at the pinned
  release (0.31.2, commit checked) with the patch. The package stays installed for the helpers and
  themes. `lux-vicinae` starts Lux's server only with the package's exact version and all its
  libraries, and not after two crashes in a session; else the packaged one.
- **Why:** a helper needs a file capability a build in a home folder can't have; with the same
  version the two never mix.
- **Costs:** 16 minutes to build with 3 jobs on an M2, 1.6 GB while building, 36 MB installed.
  A COPR update brings the tiles back until the pin moves. The image build only warns of that.
- **Alternatives:** building all of Vicinae (the capability); leaving the tiles; asking upstream
  for a setting (drafted in `apps/patches/vicinae/upstream-request.md`, not sent).

## 2026-12-26 · AM or PM on the lock screen, with gtklock's time format

- **Decision:** `session/lux-lock` gives gtklock a time format with AM or PM in smaller text,
  only when the two words are as long as each other and gtklock has no translation that could
  change them.
- **Why:** no patch to gtklock, and Fedora's still works. A wrong guess shows broken words, and
  a line wider than the screen ends gtklock.
- **Costs:** left out in some 40 languages, and in German though it was right.
- **The login screen** is Lux's own program, so AM or PM is a label of its own there, in the words
  GLib gives, as in the panel, and left out under 400 px of width, where it was cut off. So the
  two screens differ in the languages the lock screen leaves it out in.
- **Alternatives:** a patch to gtklock or a module (more to carry); AM and PM at the time's size
  (too wide on narrow screens).

## 2026-12-26 · Lux never writes the user's color-scheme, but always answers dark

- **Decision:** the schema default is `prefer-dark`, and `lux-bridge` always answers "prefer dark"
  to the settings portal, whatever is stored. Lux's programs don't read the setting.
- **Why:** the setting is shared with the user's other desktops, and there would be no way back
  to what they had.
- **Costs:** a program that reads the stored setting itself stays light for who chose light.
- **Alternatives:** setting it at each login (changes the other desktop).

## 2026-12-26 · Crates glib-unix and libgweather

- **Decision:** `glib-unix` (gtk-rs, as `gio-unix`), for `lux-bridge` to see SIGTERM and turn the
  style link back; `libgweather` (the World/Rust bindings of gtk-rs), for `lux-weather`.
- **Why:** widely used and maintained, and each replaces code we'd write by hand. Neither brings
  an async runtime.

## 2026-12-26 · Nothing people see is named after Lux

- **Decision** (Alex): Lux is a codename, so no feature carries it: Settings, not Lux Settings. Names of
  programs, files, IDs and D-Bus services keep `lux-`; nobody sees them. The desktop as a whole still
  has the name in the list of sessions, on the startup screen and in the packages.
- **Why:** the name may change, and a feature is named after what it does.
- **Costs:** where GNOME Settings is installed too, both are called Settings; each shows only in its own
  desktop. Penguin Mail's "Updates come with the system" is in English in every language.

## 2026-12-26 · The apps on trial also for luxdev

- **Decision** (Alex): Din, Penguin Mail, Kiwi Weather, Google Drive in Files and the calendar events can be
  installed into `luxdev`'s home (`apps/build-luxdev.sh`, `session/install-dev.sh`). They stay off the
  normal image. Google Drive keeps its switch.
- **Why:** to try them on real hardware. `luxdev` has its own accounts and password store; the
  rule against starting them on the host was about Alex's own.
- **How:** paths are written into the programs, so these are builds of their own. `lux-events` is built in
  `lux-settings`, which has the host's release of Evolution Data Server. What was
  installed is listed in `~/.local/share/lux/apps-on-trial`, to take it out again.
- **Costs:** `python3-lxml` on the host. No real account was tried yet: a spare one first, as
  `apps/google-drive.md` says.
- **Din by commit:** its authors moved the tag v2.0.1 (only a line in `.gitignore` differs), which stopped
  the build. The script now fetches the pinned commit itself.

## 2026-12-26 · Calendar, mail, weather and Google Drive are built in

- **Decision** (Alex): Din, Penguin Mail, Kiwi Weather, Google Drive in Files and the calendar events are
  part of the image, not of a second one. "That's the idea": a desktop comes with these. This changes
  the two decisions of 2026-12-25, which waited for a try with a real Google account. That try is
  still to do.
- **How:** their stages in `image/Containerfile` come before the image's. `image/build.sh --preview-apps`
  is gone; `image/vm.sh apps` still puts a new build into a running VM.
- **In the dock** (Alex): Mail and Calendar, after the browser. Who has changed their dock keeps it as it is.
- **Google Drive keeps its switch, off:** turned on, Google is asked for the right to see, change and
  delete everything on the drive, and Lux's patches haven't met the real Google.
- **Way back:** mail, online calendars and the drive stay on their servers, and what is deleted on the
  drive goes to its trash. An image from before has none of it: `bootc rollback`.
- **Costs:** 530 MB on the image (5.38 GB, was 4.85), 9 minutes to build all of it on 12 of 24
  processors, and 185 MB of memory from the login on, as measured on 2026-12-25.
- **Before the image is shared** also: Open-Meteo's terms (non-commercial use only) and the license
  texts of the Rust libraries inside Kiwi and Penguin Mail.

## 2026-12-26 · A Google account from Settings is in every app

- **Decision:** a Google account in Settings > Online Accounts is used by Mail, Calendar and, with its
  switch on, Files, with nothing more to click. The mail app stays in the tray without an account too, so that it
  notices one.
- **Why:** Alex signed in once and no app knew of it. Who signs in there wants it used, and mail can be
  switched off for the account on the same page.
- **Way back:** what was removed in the mail app stays removed. Nothing changes at Google.
- **Google Drive** is allowed by signing in again to the same account, GNOME Online Accounts' own way, not by
  removing it: that would take its mail and calendars along. Google can't be asked for Drive alone.
- **Not included:** mail from Microsoft accounts, which the mail app reads with a sign-in of its own.
- **Alternatives:** a button for the account on the mail app's first page (one more click, and nothing when an account is
  added later).

## 2026-12-26 · Lock and login screens: only the numbers, and no card

- **Decision** (Alex): neither screen shows AM or PM, and picture and name stand on the darkened picture
  without a card. This takes back "AM or PM on the lock screen" of the same day. The setting
  for 12 or 24 hours stays. The password window keeps its cards.
- **Why:** macOS does both, and it looks calmer. The time format with bytes of another size, and its
  exceptions for some 40 languages, are gone with it.
- **Costs:** at 12 hours nothing tells morning from evening there.

## 2026-12-26 · A gray strip behind Brave's tabs

- **Decision** (Alex): `#303030` behind the tabs of Brave and other Chromium browsers (`TAB_STRIP` in
  `theme/generate.py`), the current tab dark and joined to the toolbar. One value for focused and
  unfocused windows.
- **Why:** strip, tab and toolbar were all `#171717`. Chromium takes the tab and the toolbar from the
  window's color, so only the strip can differ. The rule names a class that only Chromium asks
  for (`headerbar.header-bar`), so other GTK 3 programs and Qt keep their look.
- **Costs:** contrast between tab and strip is 1.36:1, less than the 3:1 some guidelines ask for; the
  others' titles in an unfocused window are at 2.6:1. The name may change in a Chromium release.
- **Alternatives:** a black strip (1.17:1); Brave's own theme (loses the accent color).

## 2026-12-26 · Everything in a header bar is 30px

- **Decision:** groups of buttons, text and image buttons in header bars get 30px, also in apps that
  make them higher, so that the bar stays 38px. In Din it was 46px high down to its line.
- **Why:** one high button stretches all others. A patch of one line for Din moves the line under its bar, for 4px above and
  below the buttons.

## 2026-12-26 · See-through windows change at once, and in more apps

- **Decision:** the style that differs is a file of its own, which `gtk.css` imports, and `lux-bridge` has
  open apps read it again by announcing another value for reduced motion for a moment. Files, Text
  Editor and Penguin Mail get rules in `gtk-see-through.css`, and the terminal's profiles 70%. The
  switch stays off by default.
- **Why:** open apps kept the old look until they were started again, and four of the apps people use
  most didn't take part. GTK has no call to read `gtk.css` again; libadwaita keeps the color
  scheme and the contrast to itself, so reduced motion is the only signal left.
- **Way back:** nothing is stored for it. A user's own value is what is announced last, and if
  `lux-bridge` is killed in between, it announces it when it starts again (tried). The terminal's
  profiles are noted: a value the user chose is never touched, and one left behind is put right.
- **Costs:** a program that listens to reduced motion sees it change and change back. It works through
  something GTK does inside, which a release may change: then apps change when they're started
  again, as before.
- **Alternatives:** patching libadwaita or `LD_PRELOAD` (ruled out); telling people to start apps again.

## 2026-12-27 · After the first evening in the real session

What Alex noted after an evening as `luxdev` on a MacBook Air M2.

- **See-through windows at 80%** instead of 70%, the terminal too. The panes, the dock and the launcher
  stay at 70%. The blur also follows a window that is dragged: `lux-glass` left out how far Wayfire's
  drag helper had moved it.
- **Header bars:** apps' buttons have no background until they're used, and a title with a second line is
  smaller. Boxes of 30px and two lines of text were tight in 38px. Colored buttons keep their color.
  **Alternatives:** no second line (it says things like "Connected"); a higher bar.
- **A minimize button by default**, through GNOME's `button-layout`, which apps follow. No maximize
  button there: a double click or the top edge does that. A layout the user chose stays. Title bars that
  `lux-decoration` draws have their own setting and still show all three buttons.
- **Minimizing goes into the dock:** a plugin of our own, `lux-minimize`, because the protocol for the target
  needs the dock's window and its list of windows on one connection, and GTK keeps its own to itself. Without a
  target Wayfire's default animation ended in the middle of the screen. Wayfire's `zoom` replaces it.
  Without the plugin windows shrink into their own middle. **Alternatives:** only a fade (says nothing
  about where the window went); a patch for Wayfire (none merged).
- **The panel as high as the notch** is an option (with a switch since the entry below), off by default:
  it's for one kind of laptop, and only with a kernel that uses the strips.
- **The password store:** the session also starts `oo7`, which some systems have instead of
  gnome-keyring. Nothing did, so signing in to Google failed with "Failed to store credentials in the
  keyring". gnome-keyring stays first where it's there, as on the image.

## 2026-12-27 · A finger on the dev session's lock screen

- **Decision:** `session/install-finger.sh` gives the host's lock screen for `luxdev` the image's PAM lines, where there's
  a reader. The MacBook Air has a working one: Aurora's kernel and libfprint drive Touch ID.
- **Why:** real hardware is what the fingerprint work still had to be tried on. Not part of
  `install-dev.sh`: it changes a system file, so it's a step of its own.
- **The login stays with the password:** a finger holds no secret to open the password store with.
- **Way back:** `--remove` puts the original file back. A typed password never waits for the reader.
- **Alternatives:** authselect's `fingerprint-auth` for gtklock (no password there at all); a key for the
  password store in the security chip (to build, and losing it loses the passwords).

## 2026-12-27 · Shortcuts as on a Mac

- **Decision:** Cmd+C, V, Z, W, Q, T and the rest work in every app as in macOS, by default. In terminals Cmd+C
  copies and Ctrl+C interrupts. Where Lux had the same keys macOS wins: locking is Ctrl+Cmd+Q, tiling
  Ctrl+Cmd+arrows, the dock's apps Ctrl+Cmd+1 to 9, the terminal Ctrl+Cmd+Enter.
- **Why:** Alex wants it on every computer, and uses Toshy on another one. A plugin of our own sees which
  window has the focus and needs no rights; Toshy needs root for its devices, Python packages, and
  a way to ask Wayfire for the window.
- **Way back:** a switch above the shortcuts in Settings brings the earlier ones back at once.
- **Costs:** a table of apps to keep. Two things of Toshy are left out (`compositor/README.md`).
- **Alternatives:** Toshy itself; keyd or a keymap (can't tell a terminal from another app).

## 2026-12-27 · The weather of where the computer is

Changes 2026-12-24's and 2026-12-26's "off until the user picks a city, never automatic location".

- **Decision:** Kiwi Weather starts at login, in the background, and finds the location. It tells
  `lux-weather`, to about 1 km, which shows it in the top bar while no city is chosen. A click on
  the weather opens the default weather app.
- **Why:** Alex asked for it. One program that asks, not two.
- **Costs:** the network's address goes to GeoClue's location service, and the rounded place to two weather
  services. No question is asked first: the portal only asks for sandboxed apps. The top bar and Kiwi use
  different forecasts and may differ by a few degrees.
- **Way back:** "Find My Location" on the Weather page turns it off for both, "Turn Off" the top bar's weather.
- **Found on the way**, fixed in Kiwi's patch 0006: it crashed when its only place was turned off; GeoClue never
  answers a program with a distance threshold when it knows the place already.
- **Alternatives:** GNOME Weather's or `lux-weather`'s own lookup; Kiwi's forecast for the top bar (it has no
  interface for it).

## 2026-12-27 · Calendars of the account from Settings in Penguin Mail

- **Decision:** patch 0009 reads the calendar over CalDAV with Online Accounts' token, as contacts
  already were. Before, the page asked for a Google sign-in the build doesn't have.
- **Not seen with a real account yet.** Reading goes by the calendar's ctag, whole calendars at a time.
- **Way back:** hide the page and leave calendars to Din.

## 2026-12-27 · What see-through windows cost

Measured on the MacBook Air M2 at 2560x1664, Wayfire without a screen, `lux-glass` with its usual settings.

| | Solid | See-through |
| --- | --- | --- |
| Nothing moves | 0% CPU | 0% CPU |
| One line changes | 4% CPU, 0.7 W | 21% CPU, 1.1 W |
| A large window scrolls | 4% CPU, 1.0 W | 25% CPU, 1.5 W |
| Scrolling, one large window | not measured | 47 frames per second |
| Scrolling, four on top of each other | 59 | 25 to 31 |

CPU is of one core at its lowest clock, the compositor alone; watts are the whole computer with the screen off.

- **Why:** every change blurs again what's behind the window, for each window on top of another, even when
  nothing behind them changed.
- **Changed the same day:** see the next entry.

## 2026-12-27 · The blur behind a window is kept until something behind it changes

`lux-glass` keeps each surface's blurred picture and uses it again while nothing behind it changes. What
changes in the window itself or above it doesn't count. Windows of 1200x780, scrolling, measured as above:

| | Solid | Blurred each time | Kept |
| --- | --- | --- | --- |
| One window | 60 fps, 4% CPU | 45 fps, 24% | 58 fps, 7% |
| Four on top of each other | 59 fps, 6% | 26 fps, 42% | 55 fps, 10% |
| Two, the one behind scrolls | 60 fps, 5% | 34 fps, 36% | 44 fps, 25% |

The power readings varied too much from run to run to say what it saves.

- **How it knows:** it listens to what every part of the scene has to draw again, as an output does, and knows
  each part's place from front to back. What it can't tell counts as a change, and then it blurs as before:
  also when windows open, close or change order, and in the overview.
- **Checked** by comparing the screen with one drawn anew, in 34 cases (moving, closing, minimizing,
  workspaces, overview, scale 1.5, a turned screen, a panel): the same but for rounding. With the listening
  broken on purpose, the comparison fails.
- **Costs:** a small picture in the GPU's memory for each surface, given back after 10 seconds unused.
- **Way back:** `[lux-glass] keep = false` blurs at every change again, also while running.
- **Something moving behind a window** (a video) still costs a blur for each frame. The switch in Settings
  still says that it uses more battery.
- **Instead:** fewer blur passes (half the CPU, but a coarser blur everywhere).

## 2026-12-27 · A switch for the notch

- **Decision:** "Match the Notch" under Appearance, only on a computer that has one, off by default. The panel
  follows at once.

## 2026-12-27 · The lock screen can't get stuck, and gtklock has patches

- **What happened:** after a refused finger and a wrong password on the MacBook, the field stayed grey. Only
  holding the power button helped.
- **Why:** gtklock 5.0.1 waits forever when the process that asks PAM crashes or hangs. Reproduced with both; the
  log doesn't say which one it was that evening.
- **Also in 5.0.1:** two attempts that overlap could let a wrong password in (upstream #160).
- **Decision:** `lux-gtklock` is built from upstream's current commit, which fixes the second and stops it from
  using a whole CPU core while it waits. `apps/patches/gtklock/` has the rest: upstream's open pull request 167, and a patch
  of ours. A check ends after 45 seconds at the latest and counts as failed, and only one runs at a time.
- **Typing ends the wait for a finger** and goes on as the password; Escape ends it too.
- **Checked** with a stand-in for the reader and for PAM, on a Wayfire without a screen: a crashed and a hung check, keys
  typed early, Enter pressed several times, the screen off meanwhile. The right password unlocked each time.
- **Not covered:** Fedora's 4.0.0, which takes over only when Lux's can't start or crashed twice, has both faults.
- **Instead:** a locker of our own now (planned, but not in a hurry on the one screen that must work); no finger
  on the lock screen (the fault isn't the reader's).

## 2026-12-27 · One finger, one account

- **What happened:** the finger was refused for `luxdev`. It's also enrolled for the main user, and Apple's reader
  answers with the first one it finds.
- **Decision:** Settings asks for a finger that no other account uses, when there are several accounts.
- **Never:** accepting another account's finger. The reader can't report it while adding, so Settings can't either.

## 2026-12-27 · A new wallpaper shows before the lock screen's copy is made

- **Why:** the picture was ready after half a second, but waited for its copy and the measuring of it: 3 to 6 seconds
  in all. Now it's on the screen after 0.5 to 1.1 seconds, and the copy is ready 0.3 later.
- **`opt-level = 1` for the shell's development builds,** which `luxdev` runs: measuring took 4 seconds
  without. Building again after a change still takes 4 seconds.
- **Instead:** a sign that it's loading (not needed for a second).

## 2026-12-27 · Blur only where the glass is, with ext-background-effect

- **Decision:** `lux-glass` offers the Wayland protocol `ext-background-effect-v1`, and blurs a surface of the
  shell or the launcher only where its program says. The shell says it with `backdrop-filter` in
  CSS. `dev/bench.sh` measures it. Cutting-edge: the protocol is in its testing phase, and GTK has it
  since 4.23.3.
- **Why:** everything that moved near a window of the shell was blurred again, also under its
  invisible parts. GPU time a frame, on an M2 at 2880x1800, before and after: a window near the dock
  8.7 → 0.9 ms (59 → 115 frames a second), beside the open command center 9.0 → 1.1 (57 → 116),
  behind the panel and dock 6.1 → 4.3 (64 → 86), behind banners 7.0 → 4.7 (65 → 84).
- **Looks:** compared with pictures of the build before. The glass of dock, its label and previews,
  banners, command center, launcher and the solid panel is the same, to 1 of 255, and one pixel to 4. Two things
  changed: the panel's text has no dark fringe anymore when a bright window is under it, and
  Vicinae draws a faint shadow, which it does only where it can say where its blur goes.
- **Costs:** GTK blurs its own, empty background there too, each time it draws; that isn't measured. GTK's
  threshold of 10px is inside GTK and may change: then the dock has no blur, which the benchmark
  notices.
- **Way back:** without `backdrop-filter` and the protocol it's as before. A program without the
  protocol is blurred on its whole surface.
- **Alternatives:** the places over Wayfire's IPC (a frame late in every animation); the input region
  (the dock's label and previews aren't in it).

## 2026-12-27 · Volume keys without starting a program, and the pipewire crate

- **Decision:** `lux-shell` asks Wayfire for the volume and brightness keys over its IPC
  (`command/register-binding`) instead of `wayfire.ini` starting `lux-shell volume up` for each press.
  The volume is read and set over a connection to PipeWire (`shell/src/audio/mixer.rs`, crate
  `pipewire` 0.10), not with `wpctl`. Changes "OSD through lux-shell's command line" and, for the
  volume, "no PipeWire crate". The list of outputs still uses `pw-dump` and `wpctl`.
- **Why:** measured with a private PipeWire, medians of 8 presses: the volume changes after 6 ms instead
  of 63, and the pop-up is there after 10 ms instead of 103. The old way lost one of six quick presses and
  went on after a held key was let go. Up and down now also work with the overview open, which
  `wayfire.ini` can't do for keys that repeat.
- **The crate:** PipeWire's own Rust bindings. No async runtime: its loop is one file descriptor in GTK's.
  It needs `pipewire-devel` and `clang-devel` to build, and only `lux-shell` links the library, which
  every system with PipeWire has.
- **Costs:** no keys while the shell isn't running, as before. Like WirePlumber's mixer, it has to know that
  a sound card keeps its volume on the port and other outputs on the node. PipeWire says that a
  card's volume changed, but not to what: it's asked each time.
- **Way back:** `lux-shell volume up` and the like still work, so the lines can return to `wayfire.ini`.
- **Alternatives:** a Wayfire plugin (Wayfire has what's needed); PulseAudio's library (simpler to set a
  volume, but another server in between); WirePlumber's library (its Rust bindings are at 0.0.1).

## 2026-12-27 · What listens to the scene lets go of it at once

- **Decision:** `lux-glass` drops the drawing instances it listens through as soon as the scene changes, and
  makes new ones at the next frame. It used to drop them at the next frame too.
- **Why:** letting go of a dragged window ended the whole session, five times on the first evening with the
  kept blur. Wayfire takes the drag's node out of the scene, frees it and then changes the window
  once more; an instance kept until the next frame asked the freed node for its size. Wayfire's own
  renderer drops its instances at that same moment.
- **Test:** `dev/bench/drag.py` drags with a real pointer. The old build is gone after the first drag, the
  new one is there after 120, also with windows closed and minimized in between. The tests before moved
  windows with a command, which doesn't use Wayfire's drag at all. As fast as before.
- **Way back:** `[lux-glass] keep = false` listens to nothing.

## 2026-12-27 · The top bar is solid over any window under it

- **Decision:** not only over maximized and fullscreen windows. The panel asks Wayfire where windows are, as
  the dock does.
- **Why:** its color is chosen for the wallpaper, so white text on a white window couldn't be read. Rare:
  dragged windows stop at the bar, but one made taller at its top doesn't, nor one its app puts there.
- **Alternatives:** measuring the window's picture (more work, for something rare).

## 2026-12-27 · The lock screen listens for a finger from the start

- **Decision:** the reader waits as soon as the screen is locked, beside the password field, and a fingerprint
  with a line of text is under the field while it does. Changes "Enter on the empty field asks for the
  finger" for the lock screen; the login screen keeps that.
- **How:** a third patch for gtklock, `--finger-service`. The wait has PAM rules of its own
  (`lux-finger-wait`) with nothing in them but the reader, so no empty password is ever checked. PAM does one
  thing at a time, so Enter on a password ends the wait first, and it goes on after a wrong one.
- **The icon tells the truth:** it's there only once PAM has asked for the finger. Nothing has to look for a
  reader or an enrolled finger before the screen locks, which would make locking slower.
- **Five refused fingers,** as on a Mac, then only the password until the next lock.
- **Never in the way:** after a crash, and with Fedora's gtklock, it isn't used. A reader that never answers is
  given up after 45 seconds and asked again; also when the computer slept.
- **Checked** with a stand-in for the reader and for PAM on a Wayfire without a screen, in twelve situations,
  among them a reader that is missing, crashes or refuses everything. Not with sleep.
- **Alternatives:** the PAM line that was there, run from the start (it runs a helper each time and fills the log);
  waiting for our own lock screen (planned, but this is needed now).

## 2026-12-27 · Working on Lux from Lux

- **Decision:** Alex works on Lux from inside it, as `luxdev`, which gets admin rights and a clone of its own. The
  rules for that are in `CLAUDE.md`, "Working from Lux itself".
- **Why:** the first two evenings on real hardware found a lockout and a crash that tests had missed. A whole
  day in it finds more.
- **Not the main account:** Lux changes settings that GNOME uses too. That account stays as the way back.
- **Costs:** a crash of Wayfire ends the work with it, but for what runs in `tmux`. The toolboxes are there twice.
- **Not tried yet:** a nested session inside a real one.

## 2026-12-28 · A maximized window doesn't change the top bar

- **Decision:** the bar keeps the look it has for the wallpaper when a window is maximized. Takes back the
  solid bar from "transparent panel, solid while a window is maximized" (2b2751b).
- **Why:** Alex doesn't want the bar to change color with the windows. It isn't needed for reading either: a
  maximized window ends below the bar, so the wallpaper is still what's behind the text.
- **Stays:** the solid bar over a window that does reach under it ("The top bar is solid over any window under
  it"), with high contrast, and on pictures where neither black nor white can be read.

## 2026-12-28 · Brave's tab strip is black, the current tab lighter

- **Decision** (Alex): the other way round from 2026-12-26. The strip behind the tabs is `#000000`, and
  the current tab and the toolbar are `#303030` (`TAB_STRIP` and `CURRENT_TAB` in `theme/generate.py`).
- **Why:** the current tab stands out, not the strip. Contrast between them goes from 1.36:1 to 1.59:1.
- **How:** Chromium takes the current tab and the toolbar from the window's background and adds a class of
  its own to all it asks for (`window.background.chromium`), so other GTK 3 programs and Qt keep
  their look. The address box stays dark. Tried with Brave Origin 1.101.
- **Costs:** the toolbar is lighter than other apps' header bars: it can't differ from the tab. The names
  may change in a Chromium release.
- **Alternatives:** `#262626` for the tab (1.39:1); Brave's own theme (loses the accent color).

## 2026-12-28 · A welcome window for new users

- **Decision** (Alex, from a mock-up): `lux-welcome` opens once, at a new user's first login. Three pages:
  shortcuts as on a Mac with their switch, the launcher's keys to try, and the accent colors with the way to
  Settings. "Welcome" in the launcher opens it again.
- **Why these:** a new user would miss the launcher, and copy with the wrong key. The keyboard comes first: on a
  PC's the switch also changes the launcher's keys, Alt+Space or Super+Space.
- **The keys on the user's keyboard,** not Lux's names for them: Alt where Settings says Cmd.
- **Who is new:** who has no `~/.config/lux`, which every session makes. So no update shows it to anyone. A note
  in `~/.local/state/lux` goes once the window is up: a failure costs nothing but a try at the next login.
- **A program of its own:** it ends and leaves nothing in memory, and a crash reaches neither the panel nor the
  login.
- **Left out:** a page that only greets, the wallpaper and a list of networks (Settings has both, a click away),
  the dock and workspaces (found by using them), the user, language and keyboard layout (the installer's).
- **Costs:** the launcher opened with the mouse counts as tried too. With an Apple keyboard and another one
  connected, the page shows Apple's keys.
- **Alternatives:** Vicinae's own first window (asks for what Lux has set); GNOME's initial setup and tour
  (GNOME's accounts and gestures); the colors only in Settings (Alex wants them here).

## 2026-12-28 · A lock screen of our own in GTK4, on trial

- **Decision:** `lux-locker` in the shell's crate, with the login screen's look and code. gtklock stays the default
  and is what `lux-lock` starts after a crash. `new-lock-screen=1` in `lock.ini` chooses the new one.
- **Why:** gtklock's author says 5.x is probably the last release, and it's GTK 3. Three patches for it are
  ours already. One look and one piece of code for logging in and unlocking.
- **It fails closed:** Wayfire holds the lock until it's told otherwise. Only the word "right" from our own process
  over a private pipe unlocks, never an exit status, which a PAM module could cause. To systemd a program that
  SIGTERM ended has ended well and isn't started again, which would lock the user out: the unit counts signals
  as crashes. So `loginctl unlock-session` sends SIGUSR1 to this one.
- **It never locks out:** PAM runs in a process of its own, with 45 seconds for each step. The finger has another,
  so a reader never holds up the password. systemd ends a locker that hangs for 30 seconds.
- **A screen reader that hangs doesn't stop the lock,** gtklock's included: GTK asks for the screen readers' bus before it locks, connects to it and
  waits without end, with the desktop in view. `lux-lock` tries both first, for a second each at most, and starts the locker
  without screen readers when nothing answers, and after any crash. Turning them off for good would have been
  simpler, but takes the lock screen from who needs one.
- **Five fingers** in all, also those refused after Enter. No paste into a field that shows its text: it would tell
  what was copied last.
- **`gtk4-session-lock`** (crate, 0.5): by the author of `gtk4-layer-shell`'s crate, over a library Lux uses
  already. No runtime or toolkit of its own.
- **PAM by hand:** four functions of libpam. `pam` and `pam-client` had no release for years; `pam-client2` and `nonstick`
  are maintained, but each makes copies of the password that we'd have to find and wipe.
- **Costs:** GTK 4 takes more memory than GTK 3. The lock screen can have no menus or tooltips. The login screen's code moved, to be
  shared. The styles of both now rank above the user's `gtk.css`, which could make them unreadable.
- **Left as they are in gtklock:** after Enter on the empty field, refused fingers don't count, so there can be more
  than five (14 in a test, and the right one still unlocked). Its plain look, after a crash, has a button that shows
  what is typed, and so probably also what is pasted.
- **Checked** in a container without a screen, in twenty situations (`dev/check-lock.sh`), and by a second reviewer. Not on real
  hardware: sleep, a fingerprint reader, monitors.
- **Which side:** cutting-edge, with gtklock as the way back.
- **Alternatives:** staying with gtklock (no more releases); hyprlock or swaylock (another look, and another toolkit
  to style); making it the default at once (a lockout is the one thing that may not happen).

## 2026-12-28 · Keychron keyboards count as a Mac's

- **Decision:** `lux-mac-keys` doesn't swap Alt and the Windows key on them, and Settings and the welcome window say Cmd.
- **Why:** they have a Mac/Windows switch. On Mac, Cmd is next to the space bar already, and Lux's swap turned it into
  Alt: Cmd+C and V did nothing on Alex's K2 HE. The keyboard doesn't tell where its switch is.
- **Costs:** with the switch on Windows, Cmd is the Windows key.
- **Way back:** the switch itself.
- **Alternatives:** a setting for each keyboard (more to explain; when another brand needs it).

## 2026-12-28 · Paste in an app's menu

- **Decision:** a small plugin, `lux-menu-paste`, keeps what an app was offered from the clipboard for a second after
  its menu closes.
- **Why:** Paste in the terminal's menu pasted nothing, every time. GTK closes the menu and then asks, and wlroots has
  dropped the offer by then, since the keyboard went back to the window. wlroots' newest code does the same.
- **Security:** no app sees more than before. The offers are those of the app with the focus, and are still dropped when
  something else is copied.
- **Alternatives:** a patch for wlroots (Lux uses Fedora's); one for Wayfire (only merged ones). Worth reporting to wlroots.
- **Which side:** stable; without the plugin's name in `wayfire.ini` all is as before.

## 2026-12-28 · Pasting into Wine programs

- **Decision:** a small plugin, `lux-x11-paste`, tells X11 programs again what can be pasted when the keyboard comes
  to one of them. Clipboard histories don't hear of it.
- **Why:** nothing copied elsewhere could be pasted into a Wine program. wlroots 0.20 gives X11 programs nothing while
  another program has the keyboard, and Wine 11.23 asks only once, at the copy. Tested in a headless session: a Wine text
  field got nothing in 7 of 7 tries without the plugin and all of it in 7 of 7 with it.
- **Security:** no program may read more than before. A copy that a password manager marks still stays out of
  Vicinae's history (tested with `wl-copy --sensitive`).
- **Costs:** Wine asks for the list of types at each change to an X11 window, not for the content.
- **Alternatives:** sending wlroots' signal to all (simpler, but histories hear of 8 copies where there were 4, and Vicinae
  reads each again); letting X11 programs read at any time (they could read along); patches for wlroots or Wine (both
  are Fedora's; worth reporting to wlroots).
- **Which side:** stable; without the plugin's name in `wayfire.ini` all is as before.

## 2026-12-28 · AmpliTube under Wine: one command, and a WineASIO of our own

- **Decision:** `lux-amplitube` and one menu entry do whatever comes next: prepare the Wine prefix, run IK's installer
  from the downloads folder, open IK Product Manager, or AmpliTube. Wine comes from the COPR `patrickl/wine-staging-dev`
  for now; WineASIO is built by Lux (`apps/build-wineasio.sh`), with one patch.
- **Why a patch:** WineASIO 1.3.0 can't follow PipeWire. It calls the program from a thread Wine doesn't know, and a
  program that makes a Windows call there crashes: when Settings changes the buffer, and already at the start when
  Settings fixes 128 samples or 44.1 kHz. It also kept the old size and rate. All of it seen with `dev/asio-test.c`. AmpliTube opens the
  driver again on each change, which the patch allows for: without that it got the old size back and stayed silent.
- **Locked memory:** WineASIO locks all memory, also with a limit too low for it. With Fedora's 8 MB every program using
  it hangs at the start. The `pipewire` group hid that on Alex's other setup. The patch locks only from 1 GB up.
- **Rate:** PipeWire tells a JACK program the rate it asked for until it runs, and `jack.conf.d/50-lux.conf` asks for
  44100. WineASIO believed it. The start command asks for the real one. Other JACK programs that read the rate
  only once are open to the same: not looked into yet.
- **Connections:** WineASIO connects itself, the default devices first. The start command only makes the same connections
  again when the interface is back. It doesn't move them to another interface while the program runs.
- **Once only** (2026-12-29): a second start brings up the open window (`lux-focus-window`). A lock tells, not the unit: that one
  lasts as long as any of Wine's programs.
- **Leftovers:** it runs in a systemd unit that is part of the graphical session, so logging out ends all of it.
- **No menu entries from Wine** in this prefix, and no shortcuts on the desktop.
- **Icon:** AmpliTube's own, which the start command reads out of the installed program (`lux-exe-icon`, Python's standard
  library). It's IK's, so it isn't in Lux. Until AmpliTube is installed the entry has a general one.
- **Real-time priority:** 20 through rtkit without any limits, enough so far. The image's limits give 70.
- **Costs:** a patch to carry until WineASIO takes it, and a build that has to match Wine's.
- **Which side:** cutting-edge. The way back is the COPR's WineASIO, still installed.
- **Alternatives:** PipeASIO 1.10.1, in the same COPR: talks to PipeWire directly and doesn't crash, but went on with 256
  samples at a buffer of 128, so the sound was wrong, and reported 640 samples of delay where WineASIO
  has 384 (it takes the default input through a loopback). To look at again. A start script that writes registry keys, as before.

## 2026-12-28 · Cmd+Tab: cards with previews, in a plugin of our own

- **Decision:** `lux-switcher` takes the place of Wayfire's `switcher`. A short press goes to the last app at once, without
  cards or animation; they show after 150 ms or at the second Tab. One card for each app with the Mac shortcuts,
  one for each window without them (Alex). An app's card goes to its window used last.
- **Why:** the old one turned the windows in 3D for 500 ms. Measured in a headless session at 2880x1800, medians in ms:

  | | old, 3 windows | new, 3 | old, 12 | new, 12 |
  |---|---|---|---|---|
  | short press, from letting go to the first change | 5–10 | 3–4 | 14–15 | 4–5 |
  | until the screen is still | 534–543 | 14–16 | 701–706 | 13–14 |
  | second press, until something changes | 10–12 | 28–33 | 17–18 | 40–54 |

  From two runs each on 2026-12-29. The second press is later than before, because all pictures are taken first; what
  shows then is complete.
- **Background (Alex):** solid, and see-through over blur while see-through app windows are on. At 94% without blur the lines
  of the windows behind could be seen through the names.
- **Cost of a frame with 12 cards**, going from card to card: 1.2 ms of the GPU solid, 1.8 see-through. The blur is kept while
  nothing behind it changes; without that it cost three to four times as much.
- **While something is dragged from an app** no cards show, only the short press works: their grab would end the drag, and a
  file could land in the wrong folder. Wayfire's own switcher has that fault.
- **Where:** in the compositor, which has every window's picture already. The dock's previews are copied one after the other,
  too late for this. Icons come from the dock, so that the compositor never reads icon files.
- **Which side:** cutting-edge. The way back is one word in `wayfire.ini`: `switcher` for `lux-switcher`, with the same keys.
- **Alternatives:** Wayfire's `fast-switcher` (quick, but no previews and no names); a shorter animation for `switcher`
  (still turns the windows, and has no names); cards drawn by the shell (one more process between the key and the screen).

## 2026-12-29 · Geist on the whole desktop

- **Decision:** Alex's, after a trial with pictures: Geist for the interface and documents, Geist Mono for code and the
  terminal, Geist Serif where a serif is asked for, also for programs that ask for just `sans-serif`, `serif`, `monospace` or
  `system-ui`. Geist Pixel is for display only and has no place here.
- **Reverses** "Adwaita Sans everywhere" of 2026-12-26 (`docs/change-list-2026-12-26.md`), which had compared Geist and
  kept GNOME's font.
- **How:** one source, `[font]` in `theme/palette.toml` (`theme/README.md`, "Fonts"). Only defaults: who picked a font
  keeps it, and a font that a program or a web page names stays.
- **Languages:** Geist has no Greek (5 of 73 letters), Hebrew, Arabic, Chinese, Japanese or Korean, and few rare Latin
  letters. Greek, those letters and signs such as ⌘ come from Adwaita Sans, the closest in shape, the others from the
  fonts Fedora has for them, as before.
- **Only while Lux runs:** `lux-session` links the fontconfig rule into the user's folder and takes the link away
  at logout. Fontconfig can ask for the desktop's name in a rule, but fills it in only after the rules ran. The image has
  the rule for everyone.
- **Taller lines:** 1.30 of the text's size against 1.21. `line-height: 0.93` gives the old heights to the pixel in the shell,
  in titles of header bars and in list rows. Elsewhere in apps (text, dialogs) lines are 1 to 2px higher: more CSS rules
  aren't worth that.
- **Brave** asks for Arial and Times New Roman where a page names no font. New profiles start with the generic names
  (`session/brave-preferences.json`); one that exists is the user's own.
- **Costs:** three more packages (Fedora's, under 1 MB), and Geist Serif has a single weight without an italic, so bold and italic serif text is made by the
  computer.
- **Way back:** Adwaita's fonts stay installed. Four values in the palette bring them back; without Geist's packages
  `install-dev.sh` leaves all as it was.
- **Which side:** cutting-edge in looks, stable in its way back.
- **Alternatives:** Adwaita Sans, as before (nothing to ship, has Greek); Geist Mono for the terminal alone.

## 2026-12-29 · The top bar: a controls icon that is always there

- **Decision:** Alex's, from three proposals with pictures. The button for the command center always ends in the same
  icon, two switches. On a computer without a battery and Wi-Fi there was only a network icon, and nothing said that power,
  sound and settings are behind it.
- **A wired connection that works has no icon.** It comes back while connecting, without internet or a cable, and as a VPN's when
  one runs over it, also one that isn't for all traffic. The tooltip always says the state: "Wired, connected".
- **A right click** opens a menu: Settings, Lock, Sleep, Restart, Power Off, Log Out. They are the command center's own
  (`power.rs`), with the same questions. Log Out needs no answer from logind. Ctrl+Alt+Backspace stays the way out
  without the panel. "Suspend" is called Sleep now, everywhere.
- **Order:** the weather is before the button, so what comes and goes never moves the button or the clock.
- **The screen's top corners** now belong to Apps and the clock. GTK doesn't count a click in a button's round corner
  (`shell/src/corner.rs`).
- **Taken from:** macOS (an icon that is always there) and GNOME (which shows a power icon without a battery).
- **Alternatives:** a power icon for it, which would say less than what it opens; a power button of its own, for something used
  once a day.

## 2026-12-29 · The weather in the top bar opens a pane

- **Decision:** Alex's, from the same proposals. A click shows now, what it feels like, the next six hours and the days
  ahead. Before, it started the weather app, a whole window for "will it rain at three?".
- **The app is one button away:** "Open Weather" opens the default app for `x-scheme-handler/weather`, and isn't there without
  one. The credit the service asks for is in the pane, with its link.
- **Same data:** `lux-weather` had the hours already and now passes them on. No new requests to any service.
- **The five days under the calendar stay** for now.
- **Panes open under their button** (`shell/src/side_pane.rs`), one at a time with the command center and the notifications.
- **A switch** on the Appearance page, `weather=` in `panel.ini`: only for the bar, the calendar keeps its days.
- **Alternatives:** the hours in the calendar's pane, which is long already; the app as before.

## 2026-12-29 · What's playing is in the top bar

- **Decision:** Alex's, from the same proposals. The picture, "Title – Artist" (30 characters at most) and a sign, on the left
  after Apps, where nothing else is that it could move. A click opens a pane with the position, the buttons and the other
  players; a middle click plays or pauses; the wheel changes the volume, as in KDE.
- **Only while there is something:** gone when the player stops or closes, and after 10 minutes paused. The card in the
  command center shows only while the bar doesn't have it, so it's always in one place. `music=` in `panel.ini` leaves it out.
- **The sign stands still.** Moving, it cost 12 ms of processor time and some 270 wakeups a second at 30 pictures a second.
  Closed, the shell has as many wakeups (7 a second) and as much memory (77 MB, with the unused panes) as before.
- **Volume:** the player's own. Browsers accept a volume and ignore it, so the first change is read back, and
  the computer's is changed from then on for one that did nothing.
- **Covers** come from `file:` and `data:` addresses only. Nothing is fetched from the internet, so Spotify shows its icon.
- **When it gets narrow** the title goes first, then tray icons go behind an arrow (`shell/src/fit.rs`); beside a notch each
  side has its own half.
- **The bar's color** is measured to where a long title ends, also without music, or the bar would change its look with
  it. On Fedora's 64 pictures the bar is solid on 23 instead of 20 at 1440x900, and on 17 instead of 14 at 2560x1440.
- **What players send is checked:** wrong types, a player that hangs and one that crashes with the pane open are in the tests.
- **Alternatives:** only the picture, on the right (less to see, and it moves the tray); in the center (a notch hides it);
  buttons in the bar, which the middle click does without.

## 2026-12-29 · App icons on tiles, made by Lux itself

- **Decision:** Alex's, after trials with pictures: a family of icons of our own, in three steps. This is the first: every
  app's icon on a tile of one shape, as an icon theme called Tiles. Folders and file types, and then symbols, come
  after a yes to the look of this one (`docs/roadmap.md`).
- **How:** `lux-tiles` draws the tiles on the user's computer by a rule (`theme/README.md`, "Icons"). A pack of finished icons
  always lacks some app; a rule has them all, also those installed tomorrow. Below it MoreWaita 50.1, then Adwaita.
- **The look:** a dark tint of the icon's own color. Plates at a lightness of 0.46 with a thin light line: at 0.40, as in the
  first trial, Brave, Terminal and TwinDesk could hardly be told from the dock; at 0.54 colors look washed out. The dock's trash has a tile too.
- **By the rule, not by a list:** the eight apps that looked wrong in the trial (Carla and its control, Hydrogen, foot, 1Password,
  VSCodium, Darktable, Rygel) needed no exceptions: frames are cut off, and a plate counts as one by its outline.
- **Only a default**, as with the fonts: who picked an icon theme keeps it.
- **Safety:** an icon can be any file. Each is read by a process of its own in Rust, without files or network, with 1 GB
  and 5 seconds. Tried: an entity bomb, 20,000 nested groups, 100,000 paths, huge filters, a PNG of 12000x12000, one that
  names another file. None gives a tile, and the app keeps its icon.
- **Crate:** `resvg` 0.51 (with `usvg` and `tiny-skia`; no text, no async, no UI): draws SVGs and PNGs in safe Rust. librsvg would read the
  same files in C libraries, and needs Cairo and Pango in that process.
- **Costs:** 0.8 s of drawing at the first login for 70 apps, 0.05 s after that; about 3 MB for each user, and 32 MB for MoreWaita
  on the image. The dock starts cheaper, since tiles are small PNGs: 180 ms of the processor for 450, and about 80 MB for 150
  (16 apps, scale 2, three runs). Wayfire's frames cost the same as before.
- **Not in it:** the launcher and Settings. Both show tiles by name. For icons given as a file, Settings needs a patch with one
  helper in place of `gtk_image_set_from_gicon` at about ten places. Vicinae needs one where it turns a menu entry into
  an icon, and its source wasn't looked at for this: so an estimate, not a finding.
- **Open, for the image:** apps' logos are their makers' trademarks. A tile changes how they look, and some makers forbid that. Lux ships
  none of the tiles, they are made on the user's computer; but MoreWaita, which the image does ship, has redrawn logos. To be settled before anything is
  published.
- **Which side:** cutting-edge. **The way back** is one name, `theme` in `[icons]` in `theme/palette.toml`: `lux-tiles` then takes its folder
  away. Tried in a headless session.
- **Alternatives:** MoreWaita, Papirus or Hatter alone (none has every app, and each has its own shape); pastel plates and larger icons (Alex
  preferred dark); tiles drawn by the dock (each program would need it); a pack with all tiles made beforehand (shipping others' logos, and new apps have none).

## 2026-12-29 · Keys for the command center and the notifications

- **Decision:** Alex's. Ctrl+Cmd+C opens the command center and Ctrl+Cmd+N the notifications; without Mac shortcuts Super+A and
  Super+N. A second press closes the pane, on whichever screen it is. It opens on the screen in use and has the keyboard.
- **The letters** are macOS's, which has both with its fn key (C, N). Super+A and Super+N are Windows 11's. Mac shortcuts
  with Cmd alone were no choice: Cmd+C copies, Cmd+N opens a window. `lux-mac-keys` leaves Ctrl+Cmd+C alone.
- **How:** `lux-shell command-center` and `lux-shell notifications` tell the running panel, as Ctrl+Alt+Backspace does. They are in the
  list under Keyboard shortcuts, where they can be changed.
- **Not on the lock screen:** plain bindings, which Wayfire keeps from it.
- **A limit of Wayfire's, not new:** after a change of any setting it reads its keymap again and takes held keys for let go. A
  shortcut pressed in that very moment goes to the app. Otherwise none of 180 presses was lost.
- **Alternatives:** GNOME's Super+S and Super+V, which are Save and Paste with Mac shortcuts; fn, which most keyboards keep to themselves.

## 2026-12-29 · Symbols in Lucide's lines

- **Decision:** Alex's, from pictures: the one-colored symbols of the panel, menus and buttons are Lucide's, a little thicker, in
  our icon theme. Step 3 of the family, before folders and file types, because Adwaita's were still in the command center.
- **How:** Lucide draws lines and GTK colors only what is filled. `lux-tiles symbols` turns lines into shapes when Lux is
  built (`theme/README.md`, "Symbols"). 610 names have a drawing of Lucide's (1.96.0, pinned, with its license) or one of ours in
  the same manner; the 80 others of Adwaita are made thinner, so that nothing is empty or stands out.
- **All names, by a test:** what `shell/`, `settings/` and `session/` ask for, and what UPower and the weather name, is
  read from the code. A new name without a drawing fails the build's tests, as do two states that look alike at 16px.
- **Lines of 1.6px** at 16px, for Lucide's 1.33: thinner than Adwaita's 2, and as strong as Geist's letters beside them.
- **Play, pause, stop, skip, seek and record are filled**, as on every player (Alex, 2026-12-29, after the pictures).
- **Colors stay GTK's:** symbols take the text's color, and warnings, errors and charging their classes.
- **In the theme called Tiles**, not one of its own: one name is one switch and one way back. The theme has the colored icons too
  that would otherwise lose to a symbol, since GTK tries all names of an icon in the first theme before the next.
- **The window buttons** of `lux-decoration` and the three symbols built into the shell are drawn in the same lines.
- **Crate:** `i_overlay` 9.5 (MIT or Apache-2.0, about 17 million downloads, the engine under `geo`; no async, no UI): outlines of
  lines, and union and difference of shapes. By hand that is some thousand lines with many corner cases. No Python
  package was needed.
- **Costs:** 5 MB on the image. `lux-shell` has its window after 93 ms for 86, uses 210 ms of the processor for 200 and 91 MB for
  89 (median of nine starts each, in turns, scale 2).
- **Which side:** cutting-edge. **The way back** is `theme` in `[icons]`, as for the tiles. Who picked an icon theme keeps it.
- **Alternatives:** all of Adwaita's made thinner and rounder by a script (the other finalist in the trial); Lucide's own SVGs as
  they are (GTK fills the lines); finished files in the repo (a change of the width would touch 700 files); a patch for GTK (never).

## 2026-12-29 · Our own folders, file types and drives

- **Decision:** Alex's, from pictures: folders in the user's accent color with a symbol, files as sheets in a pastel for each kind, drives,
  devices and the trash as dark tiles. Lucide's symbols on all of them, in the theme that has the app tiles and the symbols.
- **How:** drawn from the symbols' own files when Lux is built (`lux-tiles symbols`; `theme/README.md`, "Folders and files"). The list is
  `theme/icons/files.txt`; the colors are in `theme/palette.toml`, where the nine accent colors are now too.
- **Following the accent color:** all nine sets of folders are in the theme, and one link says which is used. `lux-bridge` turns it and
  has open programs read the theme again. Measured in a headless session: a GTK 4 and a GTK 3 window and the dock have the new
  color within 0.3 s, without a restart. Only folders and the full trash exist nine times (1.6 MB), not the theme.
- **It writes a setting for 0.3 s:** `icon-theme` becomes `lux-reload` and is reset, as `gtk-theme` is already. An announcement through the
  portal alone, with nothing stored, was enough for GTK 4 but not for GTK 3, which reads the setting itself.
- **No type in another look:** GTK looks for all of a type's names in one theme first, but Files takes the first name any theme has.
  So MoreWaita's names that we don't list lead to our page of their kind. None of 1027 types shows anything else, by either way.
- **The trash:** empty is a gray tile with a can in lines, full a filled can on the accent color. Adwaita's two were hard to tell apart at 36px.
- **Costs:** the theme is 9.0 MB on disk for 4.9 (3.7 of content; most files are small links). The dock is as before: its window after
  107 ms, 100 ms of the processor, 62 MB for 61 (median of nine starts each, in turns).
- **Limits:** an app that brings an icon for its own files keeps it. Thumbnails stay. Files' sidebar has symbols, as before.
- **Which side:** cutting-edge. **The way back** is `theme` in `[icons]`, as for the tiles.
- **Alternatives:** nine themes, with the setting switched between them (it would no longer be the default, and who picked a theme
  couldn't be told from who didn't); folders drawn on the user's computer at each change (slower, for 1.6 MB); MoreWaita's folders (blue only,
  and its pages in a look of their own).

## 2026-12-29 · AirPods: battery, noise control and the connection for music

- **Decision:** Alex's, after a trial with their AirPods 4. The Bluetooth list in the command center shows the battery of each bud and the case,
  and has buttons for Off, Transparency, Adaptive and Cancel Noise. Other devices show the battery they report to BlueZ.
- **How:** Pods (`apps/build-pods.sh`, MIT, Rust) speaks Apple's protocol, as `lux-pods.service`, and the panel asks it over D-Bus. It has an async
  runtime of its own (tokio), but in its own process: no crate of Lux's changes, and a crash reaches neither the panel nor the sound. No root.
- **Off in it:** its microphone (it would become the default input), notifications, tray icon and pausing when a bud is taken out.
  Its files, with the AirPods' keys, are in a folder of Lux's own. The pictures of its tray icon are Apple's outlines, which its license
  leaves out: the build puts empty ones in their place.
- **The connection for music:** AirPods sometimes come back for calls only, and music then plays in the quality of a call. `lux-bridge` asks
  BlueZ for the rest, once, 8 seconds later, for all headphones.
- **Range isn't solved, and no setting tried solves it.** In the kitchen no packet got through for up to 8 seconds, while the link stayed up.
  Turning the antenna and packets of half the size (AAC at 128 kb/s) didn't help. What is left to try is another adapter, nearer.
- **Two flaws in PipeWire 1.6.12's AAC,** to be reported: in variable mode the encoder ignores its requests for a lower rate, and in constant mode it
  climbs to 380 kb/s where 256 were agreed on. Lux leaves the default.
- **Which side:** cutting-edge: Pods is a month old, and an update by Apple can break it. **The way back:** without `pods` the unit is skipped and
  AirPods are headphones like any other.
- **Alternatives:** LibrePods, podsd and EarPort (GPL-3, larger or by one author; EarPort for switching with an iPhone, later); a module of
  our own (the protocol would be ours to keep up with); no battery at all.

## 2026-12-29 · Dropping files on Wine programs

- **Decision:** a small plugin, `lux-x11-drop`, keeps wlroots' XdndLeave after a drop from reaching the X11 program.
- **Why:** since the update to Wine 12.0-rc3 of that day, a song dragged from Files to AmpliTube was shown as accepted and never arrived.
  Two things together: wlroots 0.20.3 sends XdndLeave right after XdndDrop (its newest code too), and the COPR's Wine has a patch
  (giang17's) that takes the drop from the message loop, after the XdndLeave. Wine 11.23 takes it at once. Seen with a
  Windows program that takes files through OLE, in a headless session: never with Wine 12, always with 11.23, and always with 12 and the plugin.
- **Not done:** taking wlroots' listener off the signal. It then crashes when the program closes on a drop.
- **Alternatives:** Files on X11 (works, but only for those who know); Fedora's Wine 11.23 (AmpliTube's folder is already converted
  to 12); patches for wlroots or Wine (neither is built by Lux). Worth reporting to both.
- **Which side:** stable; without the plugin's name in `wayfire.ini` all is as before.

## 2026-12-29 · The weather of a day is in the calendar, without a tile

- **Decision (Alex):** the tile with five days under the calendar is gone. Each day with a forecast has its icon left of the number, and
  the chosen day has icon, high and low to the right of its name ("Today"), above its events. A click there opens the weather app.
- **Why:** the weather's own pane in the top bar shows the days ahead, so the tile said it twice.
- **How it behaves:** the name of the day also shows without events or a calendar app, as long as that day has a forecast. The number stays
  in the middle of its column, and all weeks are equally high. That leaves 12px for the icon, beside numbers of two digits.
- **Alternatives:** the icon under the number (room for 16px, but weeks with a forecast are 21px higher than others); only removing the tile.
- **Which side:** stable; the data is the same as before.

## 2026-12-29 · No coding agents in the top bar: built and taken out again

- **Decision (Alex):** the face for open sessions of Claude Code, its pane and `lux-agents` are gone, on the evening they were built (#150).
- **Why:** all of Alex's sessions run in Orca, which shows them, notifies when one is done or needs the user, and answers permission
  requests through a hook of its own. The next steps would have done the same a second time.
- **To build on, if it's wanted again:** commit `013fb86`. It read the files Claude Code keeps for each session, which aren't documented.

## 2026-12-30 · The screen stays on while someone plays

- **Decision:** `lux-bridge` holds off idle at logind while a gamepad moves or an instrument is heard, until a minute after.
- **Why:** Wayfire only knows mice, keyboards and the like, so the screen locked in the middle of a song.
- **For a gamepad:** the kernel's joystick devices, which logind lets the user at the screen read. A stick has to go a quarter of its way.
- **For an instrument:** the peaks of each tenth of a second, where a program already records from. Playing is louder than -50 dB and
  goes up and down by 6 dB within ten seconds; a Scarlett Solo with nobody playing measured -114 dB.
- **What it leaves alone:** it only watches after 30 seconds without mouse and keyboard, so it isn't connected in normal
  work. Its links are passive and its node async, so nobody's sound waits for it. It never opens a microphone that no program uses.
- **What it costs:** talking near a microphone that a program records keeps the screen on too.
- **Alternatives:** no lock for as long as AmpliTube is open (it would never lock when left open); a list of programs (always
  incomplete); gamepads as input in Wayfire (then moving one would also wake apps, and a guitar still wouldn't count).
- **Which side:** stable; without it everything locks as before.

## 2026-12-30 · Stacks of notifications: one glass for the window, and real cards behind the first

- **Seen (Alex):** a stack with many notifications opened in jerks, and the edges under a stack were see-through in different ways.
- **Cause of the jerks:** `backdrop-filter`. GTK passes the place on to the compositor, but also blurs what its own window has there:
  for each card all that was drawn before it, with the blur of those cards. The cost left open on 2026-12-27 ("that isn't measured").
  With 12 cards at 2880x1800 on the Ryzen's small GPU, pictures took up to 0.16 s, and closing began 0.44 s late.
- **Decision:** `lux-notifications` names all its surfaces in one node, before anything is drawn (`glass.rs`). GTK has nothing to blur then, and
  still passes the places on. While cards move it names the whole window, so that `lux-glass` can keep its picture.
- **Result:** a picture every 8 ms (120 a second) while it opens and closes; the longest pause was 74 ms before.
- **Decision:** the cards under a stack are surfaces like the first (`stack.rs`), each drawn only where those above leave it free. They were
  shadows before: without blur, and darker where two lay over each other.
- **How it moves:** each card grows from its top as a low, rounded card, in 250 ms, instead of 150.
- **Also fixed:** a card's small buttons closed the pane. They lie over the card's surface, so a click there counted as one beside it.
- **Depends on:** how GTK finds these places (`gsk/gskblurutils.c`, 4.24.2). If that changes, the notifications have no blur.
- **Way back:** `--lux-glass` for `window.lux-pane` in `notifications/style.rs`.
- **Alternatives:** no fading (as slow); GTK's other renderer (slower); the places over Wayfire's IPC (a picture late).

## 2026-12-30 · Tray icons of Windows programs: xembsni, and a plugin for their menus

- **Decision:** Wine's tray icons (XEmbed, X11's old way) reach the panel through [xembsni](https://github.com/jmylchreest/xembsni), which turns them
  into StatusNotifierItems. Lux builds it, pinned, with one patch. Cutting-edge: it's from July 2026, without a release.
- **Why this one:** Rust, about 2,000 lines, X11 and D-Bus only, tested upstream with a program like Wine's. Read before it was run.
- **The patch:** its hidden windows say what they are. wlroots gave them the keyboard otherwise, and the user typed into nothing.
- **Menus open under the icon.** Upstream calls that impossible on Wayland, but Wine 12 takes the place from the click it's sent. Our panel
  sent every program 0, 0 as the place; now it's the icon's.
- **Menus close again** through a plugin of ours, `lux-x11-menus` (`compositor/README.md`). Giving the menu the keyboard was tried first: Wine declines it.
- **Only where Wine or Steam is installed:** it keeps Xwayland running, about 60 MB (measured); it takes 5 MB itself.
- **Known limits:** the menu looks as Windows draws it. After a crash of xembsni, Wine sometimes offers a window that doesn't exist, and the icon comes
  back only with the program. Wine draws the icon at 20 pixels, a little soft on a scaled screen.
- **Way back:** `systemctl --user mask lux-x11-tray`, and the plugin out of `session/wayfire.ini`.
- **Alternatives:** KDE's xembedsniproxy (needs KWindowSystem and Qt, and knows KWin); a tray of our own in the panel (as much code, for the same);
  waiting for Wine to do it itself (open for years).
