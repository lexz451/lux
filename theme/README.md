# Theme

`palette.toml` is the only file to edit. `generate.py` turns it into everything
else: the libadwaita header bar apps draw for themselves, and the same header
bar Wayfire draws (the `lux-decoration` plugin, see `compositor/README.md`)
for apps that ask the compositor for a title bar.

The accent color isn't in the palette: the user picks one of libadwaita's nine
on the Appearance page in Settings. libadwaita gives it to apps, the panel, the
dock and the notifications, as long as `gtk.css` doesn't set one. For what isn't
libadwaita, `generate.py` has the same nine colors (`ACCENTS`) and writes a
folder for each.

```sh
python3 theme/generate.py            # writes theme/build/
python3 theme/generate.py --out DIR  # somewhere else
```

Needs Python 3.11+ (for `tomllib`), standard library only.

## Output

| File | What it is |
| --- | --- |
| `build/gtk-4.0/gtk.css` | Sets libadwaita's CSS variables (`--window-bg-color` and friends) for light and dark, plus the header bar height rules. Needs libadwaita 1.6+. |
| `build/vicinae/themes/lux-light.toml`, `lux-dark.toml` | Themes for Vicinae, the launcher: its bundled libadwaita themes with the palette's window, sidebar and text colors and the default accent, blue (translucent colors flattened, since Vicinae takes Qt's `#aarrggbb`). |
| `build/vicinae/lux.json` | Vicinae settings: the two themes, no tray icon (the panel's Apps button and Super+Space open it), and no usage statistics sent (`telemetry.system_info`). The user's `settings.json` imports it and overrides it. |
| `build/gtklock/light.css`, `dark.css`, `picture.css` | The lock screen's styles (GTK3 CSS), for the layout in `session/lock/lock.ui`, and the user's own picture in the background. The login screen loads `light.css` too. |
| `build/accents/<name>/` | What an accent color changes: `lux-light.toml` and `lux-dark.toml`, which `lux-bridge` puts in place of Vicinae's; `lock.css`, which `session/lux-lock` adds to the lock screen's styles; and `color`, which `lux-bridge` tells apps. |
| `build/wayfire/lux-decoration.ini` | The `[lux-decoration]` section of `wayfire.ini`: title bar height, corner radius and the `headerbar_*` colors of both schemes. `dev/reload.sh` and `session/install-dev.sh` append it to the Wayfire config. |

## Header bar height

The height is `titlebar_height` in the palette (38px; libadwaita's is 46px).
`gtk.css` sets it on libadwaita header bars with a few CSS rules (min-height
and vertical padding, also inside `.collapse-spacing` top bars). From 40px up,
buttons keep libadwaita's size: 34px with a 24px circle. Under 40px, they
shrink to the size libadwaita uses in its own compact header bars: 30px with a
22px circle, and `gtk.css` shrinks the other header bar buttons and entries to
30px too.

Apps that aren't libadwaita and draw their own title bars do so in their own
style: GTK3 apps follow the GTK3 theme (later from this palette too).
Apps that ask the compositor for a title bar (foot, many Qt and X11 apps) get
`lux-decoration`'s, which uses the same height, radius and colors.

## Trying it without touching your own config

Never copy these into your own `~/.config`. `dev/nested.sh` (see `dev/README.md`)
opens a nested session with the generated theme, from gitignored
`.dev-config/` and `.dev-data/` folders, and `dev/reload.sh` rebuilds and
applies it. Open a libadwaita app inside it to check, for example
`dev/in-nested.sh gnome-text-editor -s`.
