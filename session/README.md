# session

The session `.desktop` file for the login screen, the startup script and the
Wayfire config.

- `lux-session`: starts Wayfire (the copy of `compositor/build/prefix` in
  `~/.local/lib/lux-compositor`) with `~/.config/lux/wayfire.ini`. Installed
  per user in `~/.local/bin`.
- `wayfire.ini`: Wayfire's settings for a Lux session: plugins (including
  `lux-decoration` for title bars), four workspaces, the panel (`lux-shell`), the dock (`lux-dock`),
  the notifications (`lux-notifications`) and Vicinae's server as autostart, Super+Space for Vicinae (the launcher) and
  Super+Enter for Ptyxis, the terminal. Wayfire's defaults
  cover the rest: Super+E overview, Super+P exposé, Super+arrows to tile,
  Alt+Tab to switch windows.
- `io.github.lexz451.Lux.Dev.desktop`: the "Lux (dev)" login session. It runs
  `/home/luxdev/.local/bin/lux-session`, so only the `luxdev` test user can
  start it.
- `install-dev.sh`: copies the current toolbox build of `lux-shell`, the
  generated `gtk.css`, `lux-session`, the built Wayfire and `wayfire.ini`
  (with the generated `[lux-decoration]` section) and Vicinae's Lux themes
  and settings into `luxdev`'s home,
  and installs the session file. Rerun after every rebuild. See the root
  `CLAUDE.md`.

In the session: Super+Enter opens a terminal (Ptyxis), and Log
Out is in the command center's power menu.
