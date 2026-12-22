# session

The session `.desktop` file for the login screen, the startup script, the
systemd user units and the Wayfire config.

- `lux-session`: starts Wayfire (the copy of `compositor/build/prefix` in
  `~/.local/lib/lux-compositor`) with `~/.config/lux/wayfire.ini`, and stops
  the units and clears the session's variables when Wayfire ends. Installed
  per user in `~/.local/bin`. Wayfire's autostart runs `lux-session --ready`,
  which hands those variables to systemd and D-Bus, then starts the units.
- `systemd/`: `lux-session.target` and a unit each for the panel
  (`lux-shell`), the dock (`lux-dock`), the notifications
  (`lux-notifications`) and Vicinae's server. See below.
- `wayfire.ini`: Wayfire's settings for a Lux session: plugins (including
  `lux-decoration` for title bars), four workspaces, `lux-session --ready` as
  autostart, Super+Space for Vicinae (the launcher) and
  Super+Enter for Ptyxis, the terminal. Wayfire's defaults
  cover the rest: Super+E overview, Super+P exposé, Super+arrows to tile,
  Alt+Tab to switch windows.
- `portals/`: which program answers the desktop portals' requests
  (`lux-portals.conf`), and the screen sharing settings. See below.
- `lux-mimeapps.list`: which app opens links, folders, PDFs and so on.
- `io.github.lexz451.Lux.Dev.desktop`: the "Lux (dev)" login session. It runs
  `/home/luxdev/.local/bin/lux-session`, so only the `luxdev` test user can
  start it.
- `install-dev.sh`: copies the current toolbox build of `lux-shell`, the
  generated `gtk.css`, `lux-session`, the systemd units, the built Wayfire and `wayfire.ini`
  (with the generated `[lux-decoration]` section) and Vicinae's Lux themes
  and settings into `luxdev`'s home,
  and installs the session file. Rerun after every rebuild. See the root
  `CLAUDE.md`.

The host needs these Fedora packages at run time: `wlroots` and `yyjson`
(Wayfire links to both), `gtk4-layer-shell`, `wayland-logout` and `ptyxis`.
The install command is in the root `CLAUDE.md`.

In the session: Super+Enter opens a terminal (Ptyxis), and Log
Out is in the command center's power menu.

## Crash recovery

The panel, the dock, the notifications and Vicinae's server are systemd user
units, so each one comes back a second after it crashes. After five starts within a minute it
stays down. A clean exit isn't a crash and also stays down.

```sh
systemctl --user status 'lux-*'          # what runs, what failed
journalctl --user -u lux-shell -b        # its output
systemctl --user reset-failed lux-shell  # after a crash loop, then:
systemctl --user start lux-shell
```

**Adding a process:** copy `systemd/lux-dock.service` to
`systemd/lux-<name>.service`, change its description and `ExecStart=`, and add
its name to `Wants=` in `systemd/lux-session.target`. `install-dev.sh` installs
every file in `systemd/`, but the binary needs its own line there. The nested
session needs its own line too, in `dev/reload.sh`.

## Portals

Browsers and Flatpak apps open files, share the screen, take screenshots and
read the light or dark style through `xdg-desktop-portal`. D-Bus starts it on
the first request, and it ends with the session.

They need `xdg-desktop-portal`, `xdg-desktop-portal-gtk` and
`xdg-desktop-portal-wlr`; `xdg-desktop-portal-gnome` and `nautilus` for the
Files picker (without the GNOME backend it's a GTK3 one); and
`adw-gtk3-theme` for the GTK3 dialogs.

Options, for a settings page later:

- `~/.config/xdg-desktop-portal-wlr/Lux`: `max_fps`, the frame limit when
  sharing the screen. `install-dev.sh` overwrites it.
- `~/.config/mimeapps.list`: the user's default apps, as every desktop keeps
  them.
- `flatpak permission-show`, `flatpak permission-reset`: what apps were
  allowed, such as screenshots.

```sh
systemctl --user status 'xdg-desktop-portal*'
journalctl --user -u xdg-desktop-portal -b
```
