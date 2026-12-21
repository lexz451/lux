# Lux

Lux (codename) is a Linux desktop environment: a custom shell running on an
existing stacking compositor, developed on Fedora Workstation.

Long-term path, in order: shell → session components → bootc image spin of
Fedora Atomic → own repo and installer (only if people use the spin).
Don't build ahead of the current stage.
The phases, what's done and what's next are in `docs/roadmap.md`.

## Settled decisions

The reasons are in `docs/decisions.md`. Don't change these without asking.

- **Compositor:** labwc (wlroots, stacking). Don't write a compositor. Patch
  or fork labwc only when we hit a real limit.
- **Shell UI:** GTK4 + gtk4-layer-shell (panel, launcher, OSD, notifications).
- **Processes:** the desktop runs as several processes, so one crash can't
  take the rest down: the panel shell (`lux-shell`) and separate services
  such as the notification daemon. Each one restarts on its own.
- **Language:** Rust for the shell (gtk4-rs, libadwaita-rs, `gtk4-layer-shell`
  crate; `wayland-client` and `wayland-protocols-wlr` for compositor protocols
  GTK doesn't expose). Python standard library only for the theme generator.
  Crates may be added without asking when they're widely used and
  maintained, and they replace code we'd otherwise write by hand (e.g.
  `zbus`, `system-tray`, a PipeWire binding); record each in
  `docs/decisions.md`. Ask before adding a crate that brings its own async
  runtime or UI framework, and before any Python package.
- **Styling:** libadwaita CSS variables in a user `gtk.css`, generated from one
  palette file in `theme/`. CSS rules there only for what variables can't
  set (header bar height and button size). Don't patch libadwaita.
- **Window decorations:** libadwaita apps always draw their own header bar, so
  labwc's server-side decoration theme must match it: same height, colors and
  button layout, all from the same palette.
- **Naming:** app ID `io.github.lexz451.Lux`. Binaries are prefixed `lux-`
  (`lux-shell`, `lux-panel`). Never ship a bare `lux` command, because LuxOS
  already uses that name. Keep the name in one place (meson project name plus an
  app ID constant), since the codename may change before the first public
  release. The shell has no Meson yet, so for now that means the Cargo package
  name (`lux-shell`) and `APP_ID` in `shell/src/main.rs`.

## Repo layout

- `shell/`: panel, launcher, OSD (GTK4)
- `theme/`: palette file → generated gtk.css, labwc theme, later GTK3/Qt
- `session/`: session `.desktop` file and startup script
- `image/`: Containerfile for the bootc spin
- `docs/`: decisions and notes
- `dev/`: scripts for the nested dev session (`dev/README.md`)

## Dev environment rules

The host is Alex's daily-driver Fedora GNOME machine. Never disrupt it.

- Build inside the Toolbx container `lux-dev`. Never install build
  dependencies on the host.
- Never install to `/usr`. Run from the build directory, or install under the
  `luxdev` user's home.
- Iterate nested: run labwc + the shell as a window inside the GNOME session.
- Never write to the main user's `~/.config/gtk-4.0/gtk.css` or change their
  gsettings. For theme tests, set `XDG_CONFIG_HOME` to a folder in the repo
  (e.g. `.dev-config/`), or use the `luxdev` user.
- Real-session tests run as the separate Linux user `luxdev`.
- Allowed host changes, nothing else without asking: the `luxdev` user;
  `labwc` and `gtk4-layer-shell` from Fedora (runtime packages for the
  `luxdev` session, not build deps); the "Lux (dev)" session `.desktop` file
  in `/usr/share/wayland-sessions`. `session/install-dev.sh` puts the session
  file and the current build in place.
- Distro-level work (greeter, Plymouth, bootc image, installer) happens only
  in a VM: podman build → bootc-image-builder → GNOME Boxes.
- Ask before running anything with `sudo` on the host.

## Commands

All commands run from the repo root on the host. Nothing is installed on the
host: `toolbox run` executes inside the container.

Setup (once):

```sh
toolbox create -y lux-dev
toolbox run -c lux-dev sudo dnf install -y labwc gtk4-layer-shell-devel \
  cargo rust gtk4-devel libadwaita-devel rustfmt clippy \
  gnome-text-editor foot xorg-x11-server-Xwayland dbus-daemon \
  network-manager-applet ShellCheck
```

`gnome-text-editor` (libadwaita header bar) and `foot` (title bar drawn by
labwc) are test apps for the theme check in `theme/README.md`.
`dbus-daemon` gives the nested session its own session bus, and
`network-manager-applet` (nm-applet) is a real tray app to test the panel's
tray with.

foot starts the shell in `$SHELL`, which the toolbox takes from the host
user. If that isn't bash (e.g. zsh), install it in the toolbox too, or foot
can't open: `toolbox run -c lux-dev sudo dnf install -y zsh`.

Run labwc nested (opens as a window in the GNOME session; close the window
or Ctrl+C to stop). `XDG_CONFIG_HOME` keeps labwc and its clients off the
host user's `~/.config`:

```sh
mkdir -p .dev-config
toolbox run -c lux-dev sh -c 'XDG_CONFIG_HOME=$PWD/.dev-config labwc'
```

To start a client inside it, add `-s` to the labwc command (labwc only
exists inside the toolbox):

```sh
toolbox run -c lux-dev sh -c 'XDG_CONFIG_HOME=$PWD/.dev-config labwc -s "<command>"'
```

Add `-d` for debug logs. Nested labwc serves its own socket (`wayland-1`) to
its children.

labwc 0.9.6 exits if Xwayland can't start, and inside the toolbox the host's
`/tmp/.X11-unix` looks owned by `nobody`, which Xwayland refuses. `dev/nested.sh`
handles this with a private `/tmp/.X11-unix` (`unshare` mount namespace); the
plain `labwc` commands above need the same wrapper:
`toolbox run -c lux-dev unshare --user --map-current-user --mount --keep-caps sh -c 'mount -t tmpfs -o mode=1777 tmpfs /tmp/.X11-unix && XDG_CONFIG_HOME=$PWD/.dev-config labwc'`.

Generate the theme (gtk.css, labwc themes) into `theme/build/`, see
`theme/README.md`:

```sh
python3 theme/generate.py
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

Run the panel nested inside labwc by hand:

```sh
toolbox run -c lux-dev sh -c 'XDG_CONFIG_HOME=$PWD/.dev-config labwc -s "$PWD/shell/target/debug/lux-shell"'
```

Tests: unit tests in the shell, run with the lint check above:

```sh
toolbox run -c lux-dev sh -c 'cd shell && cargo test'
```

CI (`.github/workflows/ci.yml`) runs the same checks on every push and pull
request in a Fedora container: format, clippy, tests, the theme generator,
and `shellcheck --severity=warning` on the dev and session scripts.

Real session as `luxdev` (see `session/README.md`). One-time host setup, each
step run by Alex since sudo needs a password:

```sh
sudo dnf install labwc gtk4-layer-shell
sudo useradd -m luxdev && sudo passwd luxdev
```

After building the shell and the theme, install them for `luxdev` (rerun after
every rebuild), then log in as `luxdev` and pick "Lux (dev)" on the login
screen:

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
