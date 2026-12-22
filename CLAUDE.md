# Lux

Lux (codename) is a Linux desktop environment: a custom shell running on an
existing stacking compositor, developed on Fedora Workstation.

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
  wlroots, because Fedora ships an older release.
- **Shell UI:** GTK4 + gtk4-layer-shell (panel, OSD, notifications).
- **Launcher:** Vicinae, integrated rather than rebuilt: themes generated
  from the palette, Super and the panel's Apps button toggle it, Wayfire
  starts its server.
- **Processes:** the desktop runs as several processes, so one crash can't
  take the rest down: the panel shell (`lux-shell`) and separate services
  such as the notification daemon. Each one restarts on its own.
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
  palette file in `theme/`. CSS rules there only for what variables can't
  set (header bar height and button size). Don't patch libadwaita.
- **Window decorations:** every window looks like a libadwaita one. Apps that
  draw their own title bars do (libadwaita header bars from the palette);
  for apps that ask the compositor, the `lux-decoration` plugin draws the
  same header bar, from the same palette.
- **Naming:** app ID `io.github.lexz451.Lux`. Binaries are prefixed `lux-`
  (`lux-shell`, `lux-panel`). Never ship a bare `lux` command, because LuxOS
  already uses that name. Keep the name in one place (meson project name plus an
  app ID constant), since the codename may change before the first public
  release. The shell has no Meson yet, so for now that means the Cargo package
  name (`lux-shell`) and `APP_ID` in `shell/src/main.rs`.

## Repo layout

- `shell/`: panel, OSD (GTK4)
- `theme/`: palette file → generated gtk.css and title bar settings, later GTK3/Qt
- `compositor/`: Wayfire build script and Lux's Wayfire plugins (`compositor/README.md`)
- `session/`: session `.desktop` file, startup script and Wayfire config
- `image/`: Containerfile for the bootc spin
- `docs/`: decisions and notes
- `dev/`: scripts for the nested dev session (`dev/README.md`)

## Dev environment rules

The host is Alex's daily-driver Fedora GNOME machine. Never disrupt it.

- Build inside the Toolbx container `lux-dev`. Never install build
  dependencies on the host.
- Never install to `/usr`. Run from the build directory, or install under the
  `luxdev` user's home.
- Iterate nested: run Wayfire + the shell as a window inside the GNOME session.
- Never write to the main user's `~/.config/gtk-4.0/gtk.css` or change their
  gsettings. For theme tests, set `XDG_CONFIG_HOME` to a folder in the repo
  (e.g. `.dev-config/`), or use the `luxdev` user.
- Real-session tests run as the separate Linux user `luxdev`.
- Allowed host changes, nothing else without asking: the `luxdev` user;
  `wlroots`, `wayland-logout`, `ptyxis` and `gtk4-layer-shell` from Fedora (runtime packages for the
  `luxdev` session, not build deps); the "Lux (dev)" session `.desktop` file
  in `/usr/share/wayland-sessions`. `session/install-dev.sh` puts the session
  file and the current build in place.
- Nested Vicinae must never reach a Vicinae on the host: the toolbox shares
  the host's `XDG_RUNTIME_DIR`, where its socket lives. Run it through
  `dev/bin/vicinae` (`dev/README.md`).
- Distro-level work (greeter, Plymouth, bootc image, installer) happens only
  in a VM: podman build → bootc-image-builder → GNOME Boxes.
- Ask before running anything with `sudo` on the host.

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
  network-manager-applet ShellCheck wlrctl \
  git meson gcc-c++ wlroots-devel wayland-devel wayland-protocols-devel \
  libinput-devel libevdev-devel libxml2-devel cairo-devel pango-devel \
  libdrm-devel mesa-libEGL-devel mesa-libGLES-devel pixman-devel \
  libxkbcommon-devel systemd-devel libjpeg-turbo-devel libpng-devel \
  libxcb-devel xcb-util-wm-devel yyjson-devel glm-devel
```

Vicinae (the launcher) isn't in Fedora; its docs point to that COPR. The
second half builds Wayfire and its plugins. `wlrctl` drives a virtual
pointer and keyboard, to click in the nested session from scripts.

Ptyxis is the session's terminal (Super+Enter). `gnome-text-editor`
(libadwaita header bar) and `foot` (a terminal that draws a plain title bar
of its own, like most non-libadwaita apps) are test apps for the theme
check in `theme/README.md`.
`dbus-daemon` gives the nested session its own session bus, and
`network-manager-applet` (nm-applet) is a real tray app to test the panel's
tray with.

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

Build the shell (plain Cargo, no Meson yet):

```sh
toolbox run -c lux-dev sh -c 'cd shell && cargo build'
```

Format and lint check. Call Fedora's `cargo-fmt` and `cargo-clippy` directly:
`cargo fmt` would pick up the host user's rustup proxies in `~/.cargo/bin`
(the home folder is shared with the toolbox) and fail:

```sh
toolbox run -c lux-dev sh -c 'cd shell && /usr/bin/cargo-fmt fmt --check && /usr/bin/cargo-clippy clippy -- -D warnings'
```

Everyday loop: a nested session that stays open, updated on every change
(see `dev/README.md`):

```sh
dev/nested.sh              # or: dev/nested.sh dark
dev/reload.sh --watch      # in another terminal
dev/in-nested.sh nm-applet --indicator   # an app inside the session
```

`dev/nested.sh` runs the Wayfire `compositor/build.sh` built, in the toolbox,
with a private `/tmp/.X11-unix`
(Xwayland refuses the host's, which looks owned by `nobody` there) and its
own D-Bus session bus, so it never touches the host session. Wayfire reads
`.dev-config/wayfire.ini`, which `dev/reload.sh` writes from
`session/wayfire.ini` with Alt in place of Super, plus the generated
`[lux-decoration]` section. A rebuilt plugin needs a new nested session.

Tests: unit tests in the shell, run with the lint check above, and the
plugin's drawing (renders previews; see `compositor/README.md`):

```sh
toolbox run -c lux-dev sh -c 'cd shell && cargo test'
toolbox run -c lux-dev meson test -C compositor/build/plugins
```

CI (`.github/workflows/ci.yml`) runs the same checks on every push and pull
request in a Fedora container: format, clippy, tests, the theme generator,
`shellcheck --severity=warning` on the dev and session scripts, and the
compositor build with its tests.

Real session as `luxdev` (see `session/README.md`). One-time host setup, each
step run by Alex since sudo needs a password:

```sh
sudo dnf install wlroots wayland-logout ptyxis gtk4-layer-shell
sudo useradd -m luxdev && sudo passwd luxdev
```

After building the shell, the theme and the compositor, install them for
`luxdev` (rerun after every rebuild), then log in as `luxdev` and pick
"Lux (dev)" on the login screen:

```sh
sudo session/install-dev.sh
```

## Working agreements

- Prefer the simplest thing that works. Push back on overengineering.
- Lean about 60% cutting-edge, 40% stable when choosing between options:
  take the newer approach where it gives room to iterate and better tooling,
  keep the stable one where breakage would block progress. Say which side a
  proposal is on.
- When a decision is made or changed, add an entry to `docs/decisions.md`
  (date, decision, why, alternatives) and update this file if it affects the
  rules above.
