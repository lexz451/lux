# Theme

`palette.toml` is the only file to edit. `generate.py` turns it into everything
else: the libadwaita header bar apps draw for themselves, and the same header
bar Wayfire draws (the `lux-decoration` plugin, see `compositor/README.md`)
for apps that ask the compositor for a title bar.

The accent color isn't in the palette: the user picks one of libadwaita's nine
on the Appearance page in Settings. libadwaita gives it to apps, the panel, the
dock and the notifications. `gtk.css` doesn't pick one either, it only caps the
lightness of the one picked, so that white text on it can be read. For what isn't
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
| `build/gtk-4.0/gtk.css` | Sets libadwaita's CSS variables (`--window-bg-color` and friends) for light and dark, the accent's cap and how faint dim text is, plus rules for sizes no variable sets: header bars, switches, list rows, alert dialogs and menus. Needs libadwaita 1.6+. |
| `build/vicinae/themes/lux-light.toml`, `lux-dark.toml` | Themes for Vicinae, the launcher: its bundled libadwaita themes with the shell's surface, borders and text colors and the default accent, blue (translucent colors flattened, since Vicinae takes Qt's `#aarrggbb`). |
| `build/vicinae/lux.json` | Vicinae settings: the two themes, the font, the window's opacity, corners and border, no tray icon (the panel's Apps button and Super+Space open it), no usage statistics sent (`telemetry.system_info`), a systemd scope for each app it starts (`launchPrefix`), and Lux's own questions for Log Out, Reboot and Power Off. The user's `settings.json` imports it and overrides it. |
| `build/gtklock/light.css`, `dark.css`, `picture.css` | The lock screen's styles (GTK3 CSS), for the layout in `session/lock/lock.ui`, and the user's own picture in the background. The login screen loads `light.css` too. |
| `build/accents/<name>/` | What an accent color changes: `lux-light.toml` and `lux-dark.toml`, which `lux-bridge` puts in place of Vicinae's; `gtk3-light.css` and `gtk3-dark.css`, the GTK 3 themes (below), which it puts in place too; `lock.css`, which `session/lux-lock` adds to the lock screen's styles; and `color`, which `lux-bridge` tells apps. |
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
style: GTK 3 apps follow the GTK 3 theme, whose header bars have the same height.
Apps that ask the compositor for a title bar (foot, many Qt and X11 apps) get
`lux-decoration`'s, which uses the same height, radius and colors.

## GTK 3 and Qt

GTK 3 programs, and Qt programs through Qt's `gtk3` plugin, get adw-gtk3 (6.5)
with Lux's palette, the accent color and a few sizes: `gtk3_css()`. `lux-bridge`
writes it to `lux/gtk3/themes` in the user's data folder, under adw-gtk3's own
name; `lux-session` and `dev/nested.sh` put that folder first in `XDG_DATA_DIRS`.
Without `adw-gtk3-theme` installed it does nothing.

After a new adw-gtk3 or a change here, open the file window of a GTK 3 program.
Expected at normal text size: header bar 39 high with its line (47 without the
rules), rows 33 (25), and 902x676 the first time (1203x900). To see that again:
`gsettings reset-recursively org.gtk.Settings.FileChooser`, in Lux or the nested
session, never on the host.

## A new libadwaita

The rules for sizes (`widgets_css()` and the header bar's) name parts inside
libadwaita. A release can rename one: then the rule does nothing, without an
error, and that part is back to libadwaita's size. So measure them at each new
libadwaita, which comes with a new Fedora or with an update to its next minor
version (`rpm -q libadwaita` in the toolbox; last measured with 1.10.0).

In a nested session, open an app with GTK's inspector and pick the widget with
the button at the top left. Its size is under Miscellaneous, "Bounds":

```sh
dev/in-nested.sh env GTK_DEBUG=interactive gnome-text-editor -s
```

Text Editor's preferences have rows and switches, its menu is a menu, and
closing an unsaved document asks with an alert dialog. Lux's Settings have the
rest.

| Part | Expected | Without the rule |
| --- | --- | --- |
| Switch | 34x20 | 46x26 |
| Row of one line: plain, with a switch, button, menu, entry or number | 44 high (expander 43) | 55 |
| Row with a subtitle | 53 high | 55 |
| Alert dialog, answers | 28 high | 44 |
| Alert dialog, text under the title | 13px | 14.7px |
| Menu item | 32 high, 13px text, shortcut 12px | 14.7px text |
| Header bar | 38 high | 46 |

Then the same with Large Text on: nothing may be cut. Expected are 44 for plain
rows, 49 to 50 with a number or an entry, 62 with a subtitle, 28 for the answers.

Colors need a look too, if the release notes mention them: the accent's cap
overrides `--accent-bg-color`, and dim text `--dim-opacity`. Fainter text in a
settings page should be about #646468 in light style (5.6:1).

## Trying it without touching your own config

Never copy these into your own `~/.config`. `dev/nested.sh` (see `dev/README.md`)
opens a nested session with the generated theme, from gitignored
`.dev-config/` and `.dev-data/` folders, and `dev/reload.sh` rebuilds and
applies it. Open a libadwaita app inside it to check, for example
`dev/in-nested.sh gnome-text-editor -s`.
