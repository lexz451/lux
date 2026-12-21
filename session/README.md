# session

The session `.desktop` file for the login screen and the startup script.

- `lux-session`: starts labwc with `lux-shell` as the panel. Installed per
  user in `~/.local/bin`.
- `io.github.lexz451.Lux.Dev.desktop`: the "Lux (dev)" login session. It runs
  `/home/luxdev/.local/bin/lux-session`, so only the `luxdev` test user can
  start it.
- `labwc-rc.xml`: labwc settings the shell needs, merged into `rc.xml` with
  the generated theme settings: the snap range covers the panel, so dropping
  a window just below it maximizes the window, and edge resistance keeps
  dragged windows from going up under the panel.
- `install-dev.sh`: copies the current toolbox build of `lux-shell`, the
  generated theme (light) and `lux-session` into `luxdev`'s home, and installs
  the session file. Rerun after every rebuild. See the root `CLAUDE.md`.

In the session: Super+Enter opens a terminal (Ptyxis), and right-clicking the
desktop opens labwc's menu with Exit.
