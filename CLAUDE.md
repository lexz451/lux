# Lux

Lux (codename) is a Linux desktop environment: a custom shell running on an
existing stacking compositor, developed on Fedora (any edition or
architecture, e.g. Workstation on x86_64 or Fedora Asahi Remix on Apple
silicon).

Long-term path, in order: shell → session components → bootc image spin of
Fedora Atomic → own repo and installer (only if people use the spin).
Don't build ahead of the current stage.
The phases, what's done and what's next are in `docs/roadmap.md`.

## Settled decisions

The reasons are in `docs/decisions.md`. Don't change these without asking.

- **Compositor:** Wayfire (wlroots, stacking, effects as plugins: blur,
  animations, overview, exposé; IPC). Don't write or fork a compositor;
  extend it with plugins in `compositor/plugins/`. Talk to it through
  standard Wayland protocols first, its IPC second. Lux builds Wayfire
  itself (the release pinned in `compositor/build.sh`) against Fedora's
  wlroots, because Fedora ships an older release. Patches for it only from
  commits Wayfire has merged (`compositor/patches/`), until the next release.
- **Shell UI:** GTK4 + gtk4-layer-shell (panel, dock, OSD, notifications).
- **Launcher:** Vicinae, integrated rather than rebuilt: themes generated
  from the palette, Super+Space and the panel's Apps button toggle it, a
  systemd user unit runs its server. Lux builds it itself with one small patch
  (pastel symbols without tiles); the COPR's package is what to fall back on.
- **Keyboard:** shortcuts as on a Mac are the default, in every app: the `lux-mac-keys` plugin turns
  Cmd+C into what the app has for it, after Toshy. Where Lux used a Mac key itself, macOS wins. A switch
  under Keyboard shortcuts turns it off. On other keyboards the key next to the space bar is Cmd;
  Keychron's have a Mac/Windows switch for that and are left as they are.
- **Default apps:** what opens mail, the calendar and the weather is the user's default app
  (`session/lux-mimeapps.list`, Default Apps in Settings), never a name in the code. For the weather the
  type is `x-scheme-handler/weather`.
- **Location:** on by default for the weather, looked up by Kiwi Weather alone and passed to `lux-weather`.
  A switch on the Weather page turns it off for both.
- **Processes:** the desktop runs as several processes, so one crash can't
  take the rest down: the panel shell (`lux-shell`), the dock (`lux-dock`)
  and the notifications (`lux-notifications`), and `lux-bridge`, without a
  window, which applies the input settings, passes on the accent color, turns see-through
  windows on and off (also the terminal's), answers the Displays page, runs night light and IBus's input methods, and keeps
  the screen on for apps and while someone plays with a gamepad or guitar. `lux-weather` and `lux-events` read the forecast and the
  calendars for the panel and the notifications; both parts are hidden without them.
  `lux-tiles` draws app icons at login and when apps come and go, and ends.
  Each one restarts on its own:
  in the real session as a systemd user unit (`session/systemd/`), nested in
  `dev/nested.sh`'s loops. `lux-welcome` isn't kept running: it shows a new user around, once.
- **Ending the session:** the power button, Ctrl+Alt+Backspace, the power menu and the
  launcher ask, then the apps are asked to close (`shell/src/power.rs`). The panel holds
  logind's lock on the power button, only in the real session. There must always be a way
  to log out, also with a stuck app or without the panel.
- **Password prompts and lock screen:** `lux-polkit` (GTK4, polkit's agent), gtklock
  and swayidle (`session/lux-lock`), only in the real session. Nested, they
  must never reach the host's login session. Lux builds gtklock itself, as
  `lux-gtklock`, with patches so that it never locks the user out (`apps/patches/gtklock/`), and
  because Fedora ships an older release. Fedora's stays installed beside
  it: it brings the PAM file and takes over when Lux's fails. `lux-locker`, our own in GTK4, is on trial behind
  `new-lock-screen=1` in `lock.ini`; gtklock stays the default and what it falls back to.
- **Language:** Rust for the shell (gtk4-rs, libadwaita-rs, `gtk4-layer-shell`
  crate; `wayland-client` and `wayland-protocols-wlr` for compositor protocols
  GTK doesn't expose). C++17 for Wayfire plugins, whose API is C++. Python
  standard library only for the theme generator.
  Crates may be added without asking when they're widely used and
  maintained, and they replace code we'd otherwise write by hand (e.g.
  `zbus`, `system-tray`, a PipeWire binding); record each in
  `docs/decisions.md`. Ask before adding a crate that brings its own async
  runtime or UI framework, and before any Python package.
- **Styling:** libadwaita CSS variables in a user `gtk.css`, generated from one
  palette file in `theme/`. Not the accent color: the user picks it in
  Settings, and libadwaita gets it from the settings portal (`lux-bridge`).
  The one thing `gtk.css` does to it is make it a pastel, with one formula for all
  nine. One look only: a near black dark style, no light one. App windows can be
  see-through over blur, behind a switch that is off by default.
  CSS rules there only for what variables can't set, and only for
  these: header bar height, the size of buttons and button groups there, no background for them, smaller titles with a
  second line, switch size, list row height, the height of lines in titles and list rows, the
  text and button size of alert dialogs and menus, the outline of windows, dialogs
  and menus, the lines between list rows, and, only with see-through windows, a solid
  background for a sidebar that slides over the content, for dialogs and for the knobs
  of sliders and switches, and the window's color for Files, Text Editor's page and Penguin Mail. They name parts inside
  libadwaita, which may change in any release: measure them again at each one
  (`theme/README.md`). Any other rule needs asking. Don't patch libadwaita.
  GTK 3 and Qt programs get adw-gtk3 with the same palette and accent color, which
  `lux-bridge` puts in place, under adw-gtk3's name: keep that name.
- **Fonts:** Geist for the interface and documents, Geist Serif where a serif is asked for, Geist Mono
  for code and the terminal, from `[font]` in `theme/palette.toml`: name a font nowhere else. As
  defaults only: who picked a font keeps it. A weak fontconfig rule gives them to programs that ask for
  `sans-serif` and the like. Adwaita's fonts stay installed, for Greek and other letters Geist lacks.
- **Icons:** app icons on tiles of one shape, a theme called Tiles that `lux-tiles` makes on the
  user's computer from the icons there are, by a rule and not by a list. MoreWaita is below it (fetched
  pinned by `apps/build-icons.sh`), then Adwaita. As a default only: who picked an icon theme keeps it.
  `[icons]` in `theme/palette.toml` has its name and its numbers; another name there is the way back.
  Symbols are Lucide's lines, a little thicker, in the same theme (`theme/icons/symbols.txt`, made when Lux is built);
  every name our code asks for has one there, which a test checks. Names we don't list are Adwaita's, thinner.
  Folders, files, drives and the trash are ours in the same theme (`theme/icons/files.txt`): folders in the user's accent
  color, which `lux-bridge` follows, files in the pastels of `[pages]`. No type may show another theme's look.
  Icon files may be anything: only `lux-tiles draw`, a process with limits, reads them.
- **Login and startup screens:** `lux-greeter` (GTK4, speaks greetd's protocol),
  in a Wayfire of its own, only on the image; gtkgreet and a text login when it
  fails (`image/files/usr/libexec/lux-login`). Plymouth's `two-step` engine
  shows Lux's name. No drawn logo and none of Fedora's.
- **Image:** `fedora-bootc` plus packages, with greetd for logging in. The same session scripts and units serve `luxdev`'s home and `/usr`:
  never write either path into them.
- **Window decorations:** every window looks like a libadwaita one. Apps that
  draw their own title bars do (libadwaita header bars from the palette);
  for apps that ask the compositor, the `lux-decoration` plugin draws the
  same header bar, from the same palette.
- **Sound:** PipeWire and WirePlumber as Fedora ships them, plus the drop-in
  files in `session/sound/`: music at its own rate, a short buffer for JACK
  programs. Settings > Sound stores its rate and buffer size as WirePlumber
  settings, for every program to follow. Real-time priority for users is in the
  image only. Each setting has a measured reason in `docs/decisions.md`.
- **AirPods:** Pods, built by Lux and a process of its own (`lux-pods.service`), reads their battery and sets noise control
  for the command center. Its microphone, notifications and tray icon stay off. Never start it outside the real session: it would
  reach the real AirPods. `lux-bridge` asks for the music connection when headphones come back for calls only.
- **Tray:** the panel shows StatusNotifierItems. Icons of Wine and old X11 programs become such through xembsni, built by Lux with a patch
  (`lux-x11-tray.service`, only where Wine or Steam is installed); the `lux-x11-menus` plugin closes their menus.
- **Apps:** native packages only, from Fedora, another repository or built by Lux.
  Flathub is only a list to find apps in. No Flatpak on the image, and none suggested to
  users. Users can always install any RPM package they want: choose nothing that stops
  that.
- **Planned for the image, not started:** Wine and Proton ready to use for
  games and programs. Don't choose anything that would get in their way.
- **Naming:** app ID `io.github.lexz451.Lux`. Binaries are prefixed `lux-`
  (`lux-shell`, `lux-panel`). Never ship a bare `lux` command, because LuxOS
  already uses that name. Keep the name in one place (meson project name plus an
  app ID constant), since the codename may change before the first public
  release. The shell has no Meson yet, so for now that means the Cargo package
  name (`lux-shell`) and `APP_ID` in `shell/src/lib.rs`.
  **Nothing people see is named after Lux:** it's Settings, not Lux Settings; Dock, Weather. That
  goes for app names, window titles, texts, notifications and descriptions of services. Only where the
  whole desktop needs a name does it have one: in the login screen's list of sessions, on
  the startup screen and in the RPM packages' names and descriptions.

## Repo layout

- `shell/`: panel, OSD, dock, notifications, screen capture, password window and the image's
  login screen (GTK4)
- `theme/`: palette file → generated gtk.css, title bar settings and GTK 3 theme (Qt takes its colors); the symbols (`theme/icons/`)
- `apps/`: build scripts for other people's apps Lux uses that Fedora doesn't
  package (Satty, the screenshot editor; Pods, for AirPods; the MoreWaita icons) or has only an older release of (gtklock), and
  Vicinae with one patch.
  Also Din, Penguin Mail and Kiwi Weather with Lux's patches (`apps/README.md`), and
  Google Drive in Files (`apps/google-drive.md`, behind a switch), all on the image: never start
  them on the host or in a toolbox, where they would reach the real accounts. The
  `luxdev` user can have them too (`apps/build-luxdev.sh`)
- `compositor/`: Wayfire build script, patches and Lux's Wayfire plugins (`compositor/README.md`)
- `settings/`: the settings app, GNOME Settings with patches, a trial (`settings/README.md`)
- `session/`: session `.desktop` file, startup script, systemd user units,
  Wayfire config and sound settings
- `image/`: Containerfile for the bootc spin, and scripts to build it and start
  it in a VM (`image/README.md`)
- `docs/`: decisions and notes
- `dev/`: scripts for the nested dev session (`dev/README.md`)

## How the code fits together

- **One crate, twelve programs.** `shell/` builds every `lux-*` program in Rust. `src/lib.rs`
  lists the shared modules. The panel's own are declared in `main.rs`, the other
  programs' are in their folders (`dock/`, `bridge/`, ...).
- **Settings pages compile the shell's files.** `settings/pages/src/lib.rs` includes
  `ini.rs`, `wayfire.rs`, `shortcuts.rs`, `key_names.rs` and the `*_config.rs` files, among others, by `#[path]`.
  After changing one, check `settings/pages` too. A new `crate::` import in one must also exist there.
- **Settings are files.** Most of Lux's own are in `~/.config/lux/*.ini`: the settings
  pages write them, and programs follow them with `ini::watch`.
- **Between programs:** GApplication actions and D-Bus (names in `lib.rs`).
  **With Wayfire:** `src/wayfire.rs` calls the plugins' IPC methods (`lux-capture/view`,
  `lux-displays/...`), so a renamed method changes on both sides.
- **Real or nested:** check `real_session()` before anything that must not reach the host's
  system services, and `own_settings()` before changing GNOME settings.
- **A new plugin** needs its `subdir` in `compositor/plugins/meson.build` and, to be loaded,
  its name in `plugins` in `session/wayfire.ini`.
- **The top bar** opens panes (`shell/src/side_pane.rs`), one at a time: a new one also goes in `Services` in
  `panel.rs` and by its namespace in `session/wayfire.ini` (blur, and no fade). Try changes with `dev/bench/topbar.py`.
- **Look:** shared colors, sizes and shapes of the shell are in `src/surface.rs`; those of
  apps come from `theme/palette.toml`.

## Dev environment rules

The host is whichever of Alex's daily-driver Fedora machines this runs on
(GNOME, KDE or another Wayland desktop). Never disrupt it. The rules below
apply the same on every machine.

- Build inside the Toolbx container `lux-dev`. Never install build
  dependencies on the host.
- Never install to `/usr`. Run from the build directory, or install under the
  `luxdev` user's home.
- Iterate nested: run Wayfire + the shell as a window inside the host's
  desktop session.
- Never write to the main user's `~/.config/gtk-4.0/gtk.css` or change their
  desktop settings (gsettings, KDE config files). For theme tests, set
  `XDG_CONFIG_HOME` to a folder in the repo (e.g. `.dev-config/`), or use the
  `luxdev` user.
- Real-session tests run as the separate Linux user `luxdev`, never as the main user.
- Allowed host changes, nothing else without asking: the `luxdev` user;
  runtime packages for the `luxdev` session, not build deps: `wlroots`,
  `yyjson`, `dbus-tools`, `wayland-logout`, `ptyxis`, `gtk4-layer-shell`,
  `adw-gtk3-theme`, `vercel-geist-vf-fonts`, `vercel-geist-serif-vf-fonts`, `vercel-geist-mono-vf-fonts`, `libgweather`, `python3-lxml`, `gtklock`, `swayidle`, `grim`, `wl-clipboard`,
  `wf-recorder`, `xdg-desktop-portal-wlr`, `wlsunset`, and `ibus` with `ibus-panel`,
  `ibus-gtk3`, `ibus-gtk4`, `ibus-libpinyin`, `ibus-anthy` and `ibus-hangul` from
  Fedora, and `vicinae` from
  its COPR (`quadratech188/vicinae`); the "Lux (dev)" session `.desktop` file
  in `/usr/share/wayland-sessions`. `session/install-dev.sh` puts the session
  file and the current build in place. On a computer with a
  fingerprint reader also `session/install-finger.sh`, for the lock screen (`--remove` takes it back). Fedora's `gtklock` is there for its PAM file and
  a library, and in case Lux's own build of it fails.
- Nested Vicinae must never reach a Vicinae on the host: the toolbox shares
  the host's `XDG_RUNTIME_DIR`, where its socket lives. Run it through
  `dev/bin/vicinae` (`dev/README.md`).
- Distro-level work (greeter, Plymouth, bootc image, installer) happens only
  in a VM: `image/build.sh`, then `image/vm.sh`. Never push the image to a
  registry: it contains Brave, whose terms on that are open.
- Ask before running anything with `sudo` on the host, also where the account has admin
  rights and no password would be asked.

### Working from Lux itself

Since 2026-12-27 Alex also works on Lux from inside it: logged in as `luxdev`, in the
"Lux (dev)" session, with a clone of its own. `whoami` and `echo $LUX_SESSION` (`1`) tell. Then:

- **`luxdev` is no longer only for tests.** It has Alex's logins and their work, and
  admin rights on the laptop. On the AMD workstation it has none: there `pkexec` asks for the other
  account's password, which Alex types. What the rules above say of the main user's settings holds for `luxdev`'s too: change
  them only through `session/install-dev.sh` or when asked. The other account, with GNOME, is the way back
  when Lux doesn't start: never touch it.
- **Toolboxes belong to one user.** `luxdev` needs its own `lux-dev` (and `lux-settings`): the other
  account's aren't visible here.
- **The desktop around you is the one being worked on.** Nested sessions stay apart from it:
  the toolbox doesn't pass on `LUX_SESSION` and `WAYFIRE_SOCKET`, and `dev/nested.sh` has a bus of its own.
  So start Lux's programs only through `dev/nested.sh`, `dev/in-nested.sh` or `dev/bench.sh`, never straight
  from a build folder on the host: there they'd lock, change or replace the real session.
- **Never restart or end the session, its Wayfire or its units** without asking: that closes
  Alex's apps, and the terminal this runs in. A crash does the same, so long work belongs in `tmux`, with
  `loginctl enable-linger luxdev`.
- **A build that wasn't tried nested first isn't installed.** For the compositor's plugins that
  includes `dev/bench/drag.py`, for the lock screen `dev/check-lock.sh`.
- `sudo session/install-dev.sh` always installs for `luxdev`, whichever clone it's run from. Ask first;
  it takes effect at the next login. Before that, build gtklock (`apps/build-gtklock.sh`): Fedora's
  older one can lock the user out.

## Commands

All commands run from the repo root on the host. Nothing is installed on the
host: `toolbox run` executes inside the container.

Setup (once):

```sh
toolbox create -y lux-dev
toolbox run -c lux-dev sudo dnf copr enable -y quadratech188/vicinae
toolbox run -c lux-dev sudo dnf install -y vicinae wayland-logout ptyxis gtk4-layer-shell-devel \
  cargo rust gtk4-devel libadwaita-devel rustfmt clippy \
  gnome-text-editor foot xorg-x11-server-Xwayland dbus-daemon \
  network-manager-applet ShellCheck wlrctl wtype grim wl-clipboard wf-recorder \
  git meson gcc-c++ wlroots-devel wayland-devel wayland-protocols-devel \
  libinput-devel libevdev-devel libxml2-devel cairo-devel pango-devel \
  libdrm-devel mesa-libEGL-devel mesa-libGLES-devel pixman-devel \
  libxkbcommon-devel systemd-devel libjpeg-turbo-devel libpng-devel \
  libxcb-devel xcb-util-wm-devel yyjson-devel glm-devel pipewire-utils \
  adw-gtk3-theme gstreamer1-plugins-good pipewire-gstreamer \
  vercel-geist-vf-fonts vercel-geist-serif-vf-fonts vercel-geist-mono-vf-fonts \
  wlsunset gnome-settings-daemon gtk3-devel gtk-session-lock-devel pam-devel \
  libgweather-devel evolution-data-server-devel libical-glib-devel \
  pipewire-devel clang-devel python3-gobject-base
```

Vicinae (the launcher) isn't in Fedora; its docs point to that COPR. The
second half builds Wayfire and its plugins. `wlrctl` drives a virtual
pointer and keyboard, to click in the nested session from scripts.

Ptyxis is the session's terminal (Ctrl+Cmd+Enter, Super+Enter without Mac shortcuts). `gnome-text-editor`
(libadwaita header bar) and `foot` (a terminal that draws a plain title bar
of its own, like most non-libadwaita apps) are test apps for the theme
check in `theme/README.md`.
`dbus-daemon` gives the nested session its own session bus, and
`network-manager-applet` (nm-applet) is a real tray app to test the panel's
tray with. `pipewire-utils` has `pw-dump`, which the list of sound outputs
reads, and `pw-top`, which the Sound page reads. `gstreamer1-plugins-good` and
`pipewire-gstreamer` are for recording a window. `adw-gtk3-theme` is what Lux's
GTK 3 theme stands on. `wlsunset` is night light, and `gnome-settings-daemon` is
only there for its settings. `gtk3-devel`, `gtk-session-lock-devel` and `pam-devel`
build gtklock. The next three are for weather and calendar events, and the two after them for
the volume (the `pipewire` crate); the whole shell needs them to build. `python3-gobject-base` is for
`dev/check-lock.sh`.

### Setting up another machine

Lux is worked on from more than one Fedora machine, e.g. Fedora Workstation on
x86_64 and Fedora Asahi Remix (aarch64) on a Mac. On a machine where
`toolbox list` shows no `lux-dev` yet, set it up in this order, checking each
step with Alex:

1. Check the host: `uname -m`, `cat /etc/fedora-release` (Asahi says
   "Fedora Asahi Remix") and `echo $XDG_SESSION_TYPE` (must be `wayland`, or
   nested Wayfire can't open a window). The steps are the same on x86_64 and
   aarch64: Fedora ships every package for both, the Vicinae COPR builds for
   both, Wayfire builds from source, and the crates have no
   architecture-specific code.
2. Create the toolbox and install the packages: the setup commands above.
   `toolbox` and `podman` come with Workstation and Asahi; if they're missing,
   ask before installing them on the host. If the host user's shell isn't
   bash, install it in the toolbox too (see the foot note below).
3. GitHub: `gh auth status`. Push with
   `git -c credential.helper= -c credential.helper='!gh auth git-credential' push`
   (the remote is HTTPS with no stored credentials). If the host has no `gh`,
   ask Alex: either install it on the host or inside the toolbox (`sudo dnf
   install gh` there, then `gh auth login` in the toolbox).
4. Build: the theme, `compositor/build.sh` (a few minutes the first time),
   `apps/build-gtklock.sh`, `apps/build-icons.sh`, then the shell and `theme/build-symbols.sh`. Run the lint and test commands below.
5. Start the everyday loop (`dev/nested.sh` and `dev/reload.sh --watch`,
   below) and ask Alex to confirm the panel, background and title bars show
   up.
6. Optional: the real `luxdev` session (end of this section), same host steps
   on every machine, each run by Alex. On an aarch64 host, `dev/vm.sh` runs
   a Fedora VM with Lux instead, nothing installed on the host (QEMU with
   KVM; it only supports aarch64).

What differs between machines and isn't a bug:

- Icons follow the host's icon theme (the nested session adds
  `~/.local/share` to `XDG_DATA_DIRS` for user-installed themes), so they may
  look different between machines.
- The battery indicator and the keyboard backlight slider only show on
  machines that have them (a MacBook has both).
- Nested, Alt stands in for Super, which the host desktop keeps, on GNOME and
  KDE alike.
- Asahi on a MacBook with a notch keeps the strip next to the notch unused by
  default, so the panel sits below it. If the notch area is turned on
  (`apple_dcp.show_notch=1`), the panel's center lands behind the notch: tell
  Alex, it needs handling in the shell.
- Session memory doesn't move between machines; this file and `docs/` do.
  Pull main before starting on a machine.

foot starts the shell in `$SHELL`, which the toolbox takes from the host
user. If that isn't bash (e.g. zsh), install it in the toolbox too, or foot
can't open: `toolbox run -c lux-dev sudo dnf install -y zsh`.

Generate the theme (gtk.css) into `theme/build/`, see
`theme/README.md`:

```sh
python3 theme/generate.py
```

Build Wayfire and Lux's Wayfire plugins into `compositor/build/prefix`
(a few minutes the first time; see `compositor/README.md`):

```sh
compositor/build.sh
```

Build Satty, which `lux-capture` edits screenshots with (once, about a
minute; optional):

```sh
apps/build-satty.sh
```

Build Pods, for the battery and noise control of AirPods (once, about a minute; optional):

```sh
apps/build-pods.sh
```

Build xembsni, for the tray icons of Windows programs (once, about 20 seconds; optional):

```sh
apps/build-xembsni.sh
```

Get MoreWaita, the icons under the tiles (once, a few seconds; without it more apps
keep Adwaita's plain icon):

```sh
apps/build-icons.sh
```

Make the symbols, folders and file icons of the icon theme (half a second; after the shell and MoreWaita, and again after a change in
`theme/icons/`; `dev/reload.sh` does it by itself):

```sh
theme/build-symbols.sh
```

Build gtklock, the lock screen's program (once, a few seconds; without it `luxdev`'s
session uses Fedora's older one):

```sh
apps/build-gtklock.sh
```

Build Vicinae, the launcher, with symbols without tiles (once, about 16 minutes and
1.6 GB; optional, without it the packaged one runs). It needs more packages in `lux-dev`:
see `apps/README.md`:

```sh
apps/build-vicinae.sh            # for the nested session
apps/build-vicinae.sh --luxdev   # for luxdev: it needs the host's Qt
```

Build the settings app, optional, in its own toolbox `lux-settings` (see
`settings/README.md`):

```sh
settings/build.sh
```

Build the shell (plain Cargo, no Meson yet):

```sh
toolbox run -c lux-dev sh -c 'cd shell && cargo build'
```

Format and lint check. Call Fedora's `cargo-fmt` and `cargo-clippy` directly:
if the host user has rustup, `cargo fmt` would pick up its proxies in
`~/.cargo/bin` (the home folder is shared with the toolbox) and fail. With rustup there, also put
`PATH=/usr/bin:$PATH` in front inside the toolbox, or its `rustc` is mixed with Fedora's clippy ("compiled by an incompatible version of rustc"):

```sh
toolbox run -c lux-dev sh -c 'cd shell && /usr/bin/cargo-fmt fmt --check && /usr/bin/cargo-clippy clippy --locked --all-targets -- -D warnings'
```

Everyday loop: a nested session that stays open, updated on every change
(see `dev/README.md`):

```sh
dev/nested.sh
dev/reload.sh --watch      # in another terminal
dev/in-nested.sh nm-applet --indicator   # an app inside the session
```

`dev/nested.sh` runs the Wayfire `compositor/build.sh` built, in the toolbox,
with a private `/tmp/.X11-unix`
(Xwayland refuses the host's, which looks owned by `nobody` there) and its
own D-Bus session bus, so it never touches the host session. Wayfire reads
`.dev-config/wayfire.ini`, which `dev/reload.sh` writes from
`session/wayfire.ini` with Alt in place of Super (Vicinae on Alt+Shift+Space),
plus the generated `[lux-decoration]` section. A rebuilt plugin needs a new
nested session.

Tests: unit tests in the shell, run with the lint check above, and the
plugin's drawing (renders previews; see `compositor/README.md`):

```sh
toolbox run -c lux-dev sh -c 'cd shell && cargo test'
toolbox run -c lux-dev meson test -C compositor/build/plugins
```

Only some of them:

```sh
toolbox run -c lux-dev sh -c 'cd shell && cargo test --lib app_ids_share_a_name'   # one test, shared code
toolbox run -c lux-dev sh -c 'cd shell && cargo test --bin lux-dock'               # one program's tests
toolbox run -c lux-dev meson test -C compositor/build/plugins lux-mac-keys         # or lux-displays, preview
```

CI's checks of the settings pages, and of what the image copies (after adding or moving files):

```sh
toolbox run -c lux-dev sh -c 'export CARGO_TARGET_DIR=$PWD/shell/target; cd settings/pages && /usr/bin/cargo-fmt fmt --check && /usr/bin/cargo-clippy clippy --locked --all-targets -- -D warnings && cargo test --locked'
toolbox run -c lux-dev image/check-copies.sh
```

What may go wrong to the lock screen, in a container without a screen, about a minute and a half (`dev/README.md`):

```sh
dev/check-lock.sh
```

Whether the dock, Cmd+Tab and notifications follow the app icons, 11 seconds (`dev/README.md`):

```sh
dev/bench.sh --shell shell/target/debug --run python3 dev/bench/tiles.py shell/target/debug
```

How fast Wayfire draws with the shell's glass, before and after a change to either
(`dev/README.md`; needs `cargo build --release`):

```sh
dev/bench.sh
```

Build the image and start it in a VM, without root and with nothing installed
on the host (`image/README.md`):

```sh
image/build.sh
image/vm.sh
```

CI (`.github/workflows/ci.yml`) runs the same checks on every push and pull
request in a Fedora 45 container: format, clippy and tests of the shell and the
settings pages, the theme generator, `shellcheck --severity=warning` on the
scripts, the patches for GNOME Settings and Google Drive, and the compositor build with its
tests. It doesn't build the image; `image/check-copies.sh` checks that
`image/Containerfile` copies all that the compositor, the shell, the settings pages,
the apps and `lux-image-install` need.

Real session as `luxdev` (see `session/README.md`). One-time host setup, each
step run by Alex since sudo needs a password:

```sh
sudo dnf copr enable quadratech188/vicinae
sudo dnf install wlroots yyjson dbus-tools wayland-logout ptyxis gtk4-layer-shell \
  adw-gtk3-theme libgweather python3-lxml gtklock swayidle grim wl-clipboard wf-recorder \
  xdg-desktop-portal-wlr vicinae wlsunset \
  ibus ibus-panel ibus-gtk3 ibus-gtk4 ibus-libpinyin ibus-anthy ibus-hangul \
  vercel-geist-vf-fonts vercel-geist-serif-vf-fonts vercel-geist-mono-vf-fonts
sudo useradd -m luxdev && sudo passwd luxdev
```

After building the shell, the theme and the compositor, install them for
`luxdev` (rerun after every rebuild), then log in as `luxdev` and pick
"Lux (dev)" on the login screen. If the calendar, mail and weather apps are installed already, build them
in this clone first: `install-dev.sh` takes out those it doesn't find in `apps/build/luxdev`.

```sh
apps/build-luxdev.sh           # optional: calendar, mail, weather, Google Drive and calendar events
sudo session/install-dev.sh
```

## Working agreements

- Prefer the simplest thing that works. Push back on overengineering.
- Lean about 70% cutting-edge, 30% stable when choosing between options. Say which
  side a proposal is on.
- **Stable means there's always a way back.** Something is risky only if it can lose
  what nothing can bring back: a file deleted from a drive that keeps it in its trash
  isn't at risk, one overwritten with no older version anywhere is. This goes for
  everything: files, settings, updates, logins. What has no way back gets one, or
  passes tests before it's on by default.
- Alex's priorities come first. If nothing ready-made does the job, propose
  building it, with what that takes. "Wait" is never the whole answer.
- **Always search for apps beyond what Fedora offers:** upstream projects, new ones,
  Flathub's catalog as a list to find them in, GitHub, GNOME's and KDE's GitLab. A choice made from
  Fedora's packages alone isn't finished. Lux builds what isn't packaged itself, as
  it does Wayfire, Satty and gtklock.
- New, unmerged or unfinished is a reason to test something, not to reject it.
- When a decision is made or changed, add an entry to `docs/decisions.md`
  (date, decision, why, alternatives) and update this file if it affects the
  rules above.
