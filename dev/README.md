# dev

Scripts for working on Lux in a nested session that stays open: labwc runs in
a window on the GNOME desktop, and changes show up in it without restarting.

```sh
dev/nested.sh              # open it (light theme); dev/nested.sh dark for dark
dev/reload.sh --watch      # in another terminal: rebuild and apply on every change
dev/reload.sh              # or once, by hand
```

- `nested.sh` builds the shell and the theme, then opens labwc with
  `lux-shell` in a loop: when the panel exits, the newest build starts.
- `reload.sh` builds in the `lux-dev` toolbox, regenerates the theme into
  `.dev-config/` and `.dev-data/`, sends labwc SIGHUP to reload its config and
  theme, and stops the panel so the loop restarts it (picking up `gtk.css`).
  `--watch` polls `shell/` and `theme/` every second.

How the nested session is kept apart from GNOME:

- `XDG_CONFIG_HOME` and `XDG_DATA_HOME` point at `.dev-config/` and
  `.dev-data/`, so nothing is written to your own config or data.
- `XDG_DATA_DIRS` starts with your `~/.local/share`, read only: GTK takes the
  icon theme name from GNOME's settings, and a theme installed there would
  otherwise be missing.
- `ADW_DEBUG_COLOR_SCHEME` sets light or dark without touching GNOME's setting.
- `LUX_SESSION` stays unset, so the power menu only prints what it would do.
- One nested session at a time: they share the D-Bus session bus, and a
  second `lux-shell` would exit.

Inside: Super+Enter opens a terminal (foot), `gnome-text-editor -s` gives a
libadwaita app to compare title bars with. Close the window to end it.
