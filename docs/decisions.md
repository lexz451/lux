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
