# Theme

`palette.toml` is the only file to edit. `generate.py` turns it into everything
else, so libadwaita apps and labwc-decorated windows (Qt, GTK3, Electron) share
one look.

```sh
python3 theme/generate.py            # writes theme/build/
python3 theme/generate.py --out DIR  # somewhere else
```

Needs Python 3.11+ (for `tomllib`), standard library only.

## Output

| File | What it is |
| --- | --- |
| `build/gtk-4.0/gtk.css` | Sets libadwaita's CSS variables (`--accent-bg-color` and friends) for light and dark. Needs libadwaita 1.6+. |
| `build/themes/Lux/openbox-3/` | labwc theme, light: `themerc` plus SVG title bar buttons. |
| `build/themes/Lux-dark/openbox-3/` | Same, dark. labwc has no light/dark switch, so pick one in `rc.xml`. |
| `build/labwc/rc.xml.snippet` | Corner radius, title font and button layout, which labwc keeps in `rc.xml`, not the theme. |

## How the labwc title bar matches libadwaita

The geometry is libadwaita's header bar, hard-coded in `generate.py` because CSS
variables can't change it: 46px tall, 34px buttons with a 24px circle, 3px
apart, 7px from the window edge. The buttons are SVGs with the circle drawn in,
so they look like libadwaita's `windowcontrols` (10% circle, 15% on hover).
The glyphs copy GTK's built-in `window-*-symbolic` icons, which libadwaita
header bars use instead of the icon theme's (2px round strokes, GTK 4.24).
`appmenu` in the button layout draws nothing, as in libadwaita.
Inactive windows use the backdrop header bar color with content faded to 50%,
as libadwaita does. Translucent palette colors are flattened onto the color
behind them, since labwc draws opaque.

Known gaps: labwc has no pressed state for buttons and draws no 1px shade line
under the title bar.

## Trying it without touching your own config

Never copy these into your own `~/.config`. Using the nested labwc setup from
CLAUDE.md:

```sh
toolbox run -c lux-dev python3 theme/generate.py
mkdir -p .dev-config/labwc .dev-config/labwc-dark .dev-data/themes
cp -r theme/build/gtk-4.0 .dev-config/
cp -r theme/build/themes/* .dev-data/themes/
# wrap the snippet in <labwc_config> as rc.xml, plus a copy naming Lux-dark
{ echo '<?xml version="1.0"?>'; echo '<labwc_config>'
  grep -v '^<!--' theme/build/labwc/rc.xml.snippet; echo '</labwc_config>'; } > .dev-config/labwc/rc.xml
sed 's|<name>Lux</name>|<name>Lux-dark</name>|' .dev-config/labwc/rc.xml > .dev-config/labwc-dark/rc.xml
```

Light, with the panel, a libadwaita app and an app labwc decorates (foot) side
by side. `ADW_DEBUG_COLOR_SCHEME` forces libadwaita's light or dark style
without touching GNOME's own setting:

```sh
toolbox run -c lux-dev sh -c 'export XDG_CONFIG_HOME=$PWD/.dev-config XDG_DATA_HOME=$PWD/.dev-data XDG_DATA_DIRS=$HOME/.local/share:$XDG_DATA_DIRS ADW_DEBUG_COLOR_SCHEME=prefer-light; labwc -C $PWD/.dev-config/labwc -s "sh -c \"$PWD/shell/target/debug/lux-shell & gnome-text-editor -s & foot\""'
```

Dark: the same with `prefer-dark` and `-C $PWD/.dev-config/labwc-dark`.
`gnome-text-editor -s` runs its own instance, so it can't hand off to a Text
Editor on the host desktop. `XDG_DATA_DIRS` keeps the host user's
`~/.local/share` readable: GTK takes the icon theme name from GNOME's
settings, and a theme installed there would otherwise not be found, leaving
"missing image" icons. Apps still write only to `.dev-data`. Run one nested
session at a time: a second `lux-shell` on the same D-Bus session hands off to
the first and exits.
