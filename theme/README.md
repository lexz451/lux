# Theme

`palette.toml` is the only file to edit. `generate.py` turns it into everything
else: the libadwaita header bar apps draw for themselves, and the same header
bar Wayfire draws (the `lux-decoration` plugin, see `compositor/README.md`)
for apps that ask the compositor for a title bar.

Lux has one style, a dark one: near black, neutral grays, pastel accents. Nothing
light is generated.

The accent color isn't in the palette: the user picks one of libadwaita's nine
on the Appearance page in Settings. libadwaita gives it to apps, the panel, the
dock and the notifications. `gtk.css` doesn't pick one either, it makes a pastel
of the one picked, `oklch(from @accent_bg_color 0.80 min(c, 0.09) h)`, and the
same of the status colors. For what isn't libadwaita, `generate.py` has the same
nine colors (`[accents]` in the palette), works out the same pastels and writes a folder for each.
Text on a pastel is white in apps and `#0a0a0a` in the shell, the launcher, the
lock screen and, in high contrast, everywhere. White on a pastel is about 1.9:1,
a known trade-off (`docs/decisions.md`, 2026-12-26).

The colors sit behind `prefers-color-scheme: dark`: a program that forces the
light style on itself keeps libadwaita's plain one. `lux-session` and the image
set the style to dark; without that, `gtk.css` leaves colors alone.

```sh
python3 theme/generate.py            # writes theme/build/
python3 theme/generate.py --out DIR  # somewhere else
```

Needs Python 3.11+ (for `tomllib`), standard library only.

## Fonts

`[font]` in the palette names them: Geist for the interface and documents, Geist Serif where
a serif is asked for, Geist Mono for code and terminals. Everything takes them from there:

- **GTK, libadwaita, Qt and the terminal** follow GNOME's three font settings, whose
  defaults change (`build/gschema/`). Who picked a font keeps it.
- **Programs that ask for a kind of font** (`sans-serif`, `system-ui`, `serif`,
  `monospace`: browsers, some GTK 3 and Qt programs) get it from a fontconfig rule
  (`build/fontconfig/`). A font asked for by name stays, and the user's own
  `~/.config/fontconfig/fonts.conf` wins.
- **The rest** has it written in: the title bars and the app switcher, the launcher, the lock and
  login screens (`shell/src/fonts.rs`), and the startup screen (`image/stage/lux-image-plymouth`).

Geist has no Greek, Hebrew, Arabic, Chinese, Japanese or Korean, few rare Latin letters and
no ⌘ or ✓. The `*_fallback` fonts have some of it, Greek among them; other languages get the font
Fedora has for them, as the rule is a weak one. To see what a language gets:
`fc-match -s sans-serif:lang=el family | head -3`. Geist Serif has one weight and no
italic, so both are made from it, and no Cyrillic (Noto Serif stands in).

Geist's lines are 1.30 of the text's size, Adwaita Sans's 1.21. `line_height` evens that
out, to the pixel at all sizes in use: in the shell for all text (`shell/src/fonts.rs`), in apps only
for titles in header bars and for list rows. Two things in GTK to know: a label that
is cut to a natural width (`max-width-chars` with an ellipsis) ignores it, and GTK 3 has no line heights.

To go back to GNOME's fonts: `Adwaita Sans`, `Noto Serif`, `Adwaita Mono`, and `line_height = 1`.

## Icons

`[icons]` in the palette names the icon theme and has the numbers of its tiles. The theme is
called Tiles, and `lux-tiles` (`shell/src/tiles/`) makes it on each user's computer, in
`~/.local/share/icons/Tiles`, from the icons of the apps that are there:

- **An icon that is a plate already**, square or round, fills the tile. Its own ground is carried
  on into the corners, and thin edges in another tone are cut off.
- **Any other** goes on a plate in a dark shade of its own main color, gray for orange, yellow and many
  colors. What can't be seen on a dark plate gets a light one.
- **A dark plate** is made as light as `plate` says, with a thin light line around it (`edge`), to be
  seen on the dock.
- **At 16px on a screen with a scale of 1** there is no tile: too little of the icon would be left.
- **No tile**, and the app's own icon as before, for a file that can't be read, is smaller than 32px, or is an SVG with
  text in it (fonts aren't read).

Symbols, folders, files and devices are Lux's own (below). All other icons come from `base` (MoreWaita, `apps/build-icons.sh`) and then Adwaita. It is a default
(`build/gschema/23_lux-icons.gschema.override`): who picked an icon theme keeps it. After a change of a number, build the
shell again: programs have the palette built in, and `lux-tiles` then draws all tiles anew. After a change to the rule
itself raise `RULE` in `shell/src/tiles/main.rs`.

**The way back:** another theme's name in `theme`, `MoreWaita` or `Adwaita`. Then build and install: `lux-tiles` takes
its folder away at the next login, and `install-dev.sh` puts no symbols there. One user alone: `gsettings set org.gnome.desktop.interface icon-theme Adwaita`.

To look at one: `lux-tiles show FILE.svg OUT.png` prints what the rule made of it. Of about 150 apps looked at, none
needs an exception. The least good ones: mpv, Spotifast and qBittorrent (the edge of the old circle can still be seen
faintly), Vicinae and Rygel (a hard outline on a light plate).

### Symbols

The one-colored symbols of the panel, menus and buttons are Lucide's lines, 2.4 wide instead of 2 (1.6px at 16px).
GTK colors only what is filled, so `lux-tiles symbols` (`shell/src/tiles/symbols.rs`) turns the lines into shapes. It
runs when Lux is built, not on the user's computer:

```sh
theme/build-symbols.sh     # after the shell and apps/build-icons.sh, half a second
```

- `icons/symbols.txt` says which drawing each name gets; how to write a line is at its top. Edit it, build, look.
- `icons/lucide/` has the drawings used, unchanged from Lucide 1.96.0, with its license (ISC, some from Feather under
  MIT). `icons/drawn/` has our own in the same manner, for what Lucide lacks: levels of batteries, Wi-Fi and
  volume, window buttons, the marks in a corner, and play, pause, skip and record filled. They are plain SVGs with lines, to edit by hand: a box of 24, lines of 2
  with round ends. White cuts away what is below; red, yellow and lime become GTK's error, warning and success colors;
  `opacity=".35"` is for the part of a level that is off.
- **All of Adwaita's other symbols** are in it too, 0.2px thinner on each side and rounder, so that nothing is empty.
- **Colored icons** that MoreWaita or Adwaita have under the name of a symbol, and we don't, are in it as well (`colored/`):
  GTK tries all names of an icon in one theme before it goes to the next, and would show a line drawing.
- The result, `build/icons/Tiles`, goes to `/usr/share/icons` on the image and to `~/.local/share/icons` for `luxdev`.
  `lux-tiles` puts its tiles in a folder of the same name, and GTK takes both for one theme.
- Tests in `symbols.rs` fail when `shell/`, `settings/`, `session/`, UPower or the weather ask for a name that isn't in the
  list, when two states look alike at 16px, or when Adwaita mirrors a symbol and we don't.

Three symbols are elsewhere and need changing by hand to stay alike: those in `shell/assets/` and the window buttons
that `lux-decoration` draws (`draw_glyph` in `draw.cpp`).

**A new GNOME, Adwaita or MoreWaita** (measured with adwaita-icon-theme 51.0 and MoreWaita 50.1): build the symbols and run the
shell's tests, which name what is new in Adwaita's mirrored ones and in our code. Then look at Files, Settings and Text Editor
for symbols thicker than the rest: an app may have new ones of its own (built into it, a theme's go before them only
under the same name), or ask for a new name. Such a name gets a line in `symbols.txt`.

### Folders and files

`theme/build-symbols.sh` makes these too, from the same drawings (`shell/src/tiles/files.rs`). `icons/files.txt` says which name
gets what; how to write a line is at its top. Edit it, build, look.

- **Folders** are in the accent color, as a pastel, with a symbol for the known ones. **Files** are a sheet in a color of `[pages]` in the
  palette, with a symbol. **Drives, devices and the trash** are dark tiles like those of apps, with `[icons]`' numbers. The full
  trash is filled and in the accent color.
- **A type that isn't in the list** gets the page of its kind, as the system's list of types has it (`x-office-document`, `text-x-generic`).
  Files takes the first of a type's names that any theme has, so MoreWaita's other type names are links to our pages:
  otherwise its own would show between ours. An app that brings an icon for its own type keeps it.
- **The accent color:** `accents/` has the folders and the full trash in all nine, and `accent`, a link, leads to those in use. The
  link is in the user's part of the theme, which comes before the system's; `lux-tiles` sets it at login and `lux-bridge` after a
  change (`icons::set_accent`). Open programs read a theme again only when its name changes, so `lux-bridge` sets `icon-theme`
  for 0.3 s to `lux-reload`, a theme with no icons that stands on Tiles: nothing looks different in between. Then the setting is
  reset. After a crash in that moment all looks right too, and the next start resets it.
- Tests in `files.rs` fail when a name has no picture, when Adwaita has a folder, type or device that the list lacks, or when the empty and
  the full trash look alike at 36px. `dev/bench/tiles.py` goes through all types the system knows.

## Output

| File | What it is |
| --- | --- |
| `build/gschema/22_lux-fonts.gschema.override` | The fonts as defaults of GNOME's settings. |
| `build/gschema/23_lux-icons.gschema.override` | The icon theme, in the same way. |
| `build/icons/Tiles/` | The symbols, folders, files and devices of the icon theme, and the colored icons that go with them (`build-symbols.sh`, not `generate.py`). |
| `build/fontconfig/50-lux-fonts.conf` | The fontconfig rule. `lux-session` links to it while Lux runs; the image has it in `/etc/fonts/conf.d`. |
| `build/gtk-4.0/gtk.css` | libadwaita's CSS variables (`--window-bg-color` and friends) for the dark style and the pastels, the outline of windows, dialogs and menus, no lines between list rows, and rules for sizes no variable sets: header bars, switches, list rows, alert dialogs and menus. Needs libadwaita 1.6+; checked with 1.9.4 and GTK 4.22.5. |
| `build/gtk-4.0/gtk-see-through.css`, `gtk-solid.css` | What `gtk.css` imports at its end, as `lux-windows.css`: nothing (`gtk-solid.css`), or see-through windows: the window at 80%, what lies on it a light tint, menus and dialogs solid, and so is a sidebar that slides over the content. For the switch that is off by default: only with Wayfire's blur and brightness limit behind the window. |
| `build/vicinae/themes/lux.toml` | The theme for Vicinae, the launcher: its bundled dark libadwaita theme with the shell's surface, lines and text colors and the pastels (translucent colors flattened, since Vicinae takes Qt's `#aarrggbb`). |
| `build/vicinae/lux.json` | Vicinae settings: that theme for both of Vicinae's slots, the font, corners and border, no tray icon (the panel's Apps button and Super+Space open it), no usage statistics sent (`telemetry.system_info`), a systemd scope for each app it starts (`launchPrefix`), and Lux's own questions for Log Out, Reboot and Power Off. It imports `lux-clock.json` and `lux-surface.json` (how see-through the window is), which `lux-bridge` writes, and so sets neither. The user's `settings.json` imports it and overrides it. |
| `build/gtklock/dark.css`, `picture.css` | The lock screen's styles (GTK3 CSS), for the layout in `session/lock/lock.ui`, and the user's own picture in the background. The login screen loads `dark.css` too. |
| `build/accents/<name>/` | What an accent color changes: `lux.toml`, which `lux-bridge` puts in place of Vicinae's theme; `gtk3-dark.css`, the GTK 3 theme (below), which it puts in place too; `lock.css`, which `session/lux-lock` adds to the lock screen's styles; and `color`, which `lux-bridge` tells apps. |
| `build/wayfire/lux-decoration.ini` | The `[lux-decoration]` section of `wayfire.ini`: title bar height, corner radius, font and the `headerbar_*` colors, with `sidebar_backdrop` for an unfocused window. `dev/reload.sh` and `session/install-dev.sh` append it to the Wayfire config. |

## See-through windows

`gtk-see-through.css` has rules for what its variables don't reach, all in the dark, not
high-contrast query. The first three keep things solid, the others reach apps with a
background of their own. They name parts inside libadwaita and these apps, which may
change in any release: measure them again at each one, with see-through windows on. In
1.10 the sidebar's name changed.

- **A sidebar that slides over the content** in a narrow window:
  `overlay-split-view > widget.overlay-pane` (`.background` before libadwaita 1.10). With the window see-through (70% when measured) the text
  behind it showed through (2.67:1 against its surroundings).
- **Dialogs:** `dialog-host > dialog sheet` gets the background variables of
  solid windows back, so libadwaita's own rules paint it solid. Without that a
  dialog with the `background` class is as see-through as the window.
- **The knobs of sliders and switches:** `scale > trough > slider` and
  `switch > slider` get the solid `--view-bg-color` back, which libadwaita mixes
  their color from, also for hover and pressed.
- **Files:** `window.view`. Its window has the view's color instead of the window's, so
  without this rule it was a tint of 30% with neither blur nor the brightness limit.
- **The page of Text Editor:** `textview.sourceview`, which paints the background of its
  color scheme. Its other colors stay.
- **Penguin Mail:** `window.app-surfaces.app-dark`, on which it sets its own grays.

Measured with libadwaita 1.9.4 and GTK 4.22.5 against a magenta background,
for `AdwDialog`, `AdwAlertDialog`, `AdwPreferencesDialog` and `AdwAboutDialog`,
wide and narrow, at 100% and 167%. Two differences to solid windows remain, both
left alone: dimmed text is a little brighter (`--dim-opacity`), and a disabled
slider or switch, which libadwaita fades as a whole, lets the window behind show
through like the rest of the window does.

## Header bar height

The height is `titlebar_height` in the palette (38px; libadwaita's is 46px).
`gtk.css` sets it on libadwaita header bars with a few CSS rules (min-height
and vertical padding, also inside `.collapse-spacing` top bars). From 40px up,
buttons keep libadwaita's size: 34px with a 24px circle. Under 40px, they
shrink to the size libadwaita uses in its own compact header bars: 30px with a
22px circle, and `gtk.css` shrinks the other header bar buttons, groups of buttons and
entries to 30px too, also where an app makes them higher itself (Din): the highest
one stretches the bar.

Buttons that apps put there have no background until they're hovered, pressed or
checked, also in groups; those with a color of their own keep it. The rules go by the
place inside the header bar (`headerbar > windowhandle > box > widget > box`), so that the
buttons of a popover aren't meant: check that path at a new libadwaita. A title with a second
line is smaller, 13px and 11px at normal text size, as both fill the 38px otherwise.

Apps that aren't libadwaita and draw their own title bars do so in their own
style: GTK 3 apps follow the GTK 3 theme, whose header bars have the same height.
Apps that ask the compositor for a title bar (foot, many Qt and X11 apps) get
`lux-decoration`'s, which uses the same height, radius and colors.

## GTK 3 and Qt

GTK 3 programs, and Qt programs through Qt's `gtk3` plugin, get adw-gtk3 (6.5)
with Lux's palette, the accent color and a few sizes: `gtk3_css()`, on top of
adw-gtk3's dark theme. `lux-bridge`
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
version (`rpm -q libadwaita` in the toolbox; last measured with 1.10.0, and the
colors, outlines, switches and rows with 1.9.4, where a row with a subtitle is
55 high and a number row 45).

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

The outlines and the row lines name parts inside libadwaita too: `window.csd`,
`floating-sheet > sheet`, `popover > contents`, `.boxed-list > row`, and the rows
inside an expander (`row.expander row.header`, `list.nested > row`). Look for a
line around a window, a dialog and a menu, and none between rows; with high
contrast on, libadwaita's own lines are back.

Colors need a look too, if the release notes mention them: the pastels override
`--accent-bg-color` and the status colors. For blue, a suggested button is
`#97c1f7`.

## Trying it without touching your own config

Never copy these into your own `~/.config`. `dev/nested.sh` (see `dev/README.md`)
opens a nested session with the generated theme, from gitignored
`.dev-config/` and `.dev-data/` folders, and `dev/reload.sh` rebuilds and
applies it. Open a libadwaita app inside it to check, for example
`dev/in-nested.sh gnome-text-editor -s`.
