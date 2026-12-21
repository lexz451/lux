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
| `build/gtk-4.0/gtk.css` | Sets libadwaita's CSS variables (`--accent-bg-color` and friends) for light and dark, plus the header bar height rules. Needs libadwaita 1.6+. |
| `build/themes/Lux/openbox-3/` | labwc theme, light: `themerc` plus SVG title bar buttons. |
| `build/themes/Lux-dark/openbox-3/` | Same, dark. labwc has no light/dark switch, so pick one in `rc.xml`. |
| `build/labwc/rc.xml.snippet` | Corner radius, title font and button layout, which labwc keeps in `rc.xml`, not the theme. |

## How the labwc title bar matches libadwaita

The height is `titlebar_height` in the palette (38px; libadwaita's is 46px).
`gtk.css` sets it on libadwaita header bars with a few CSS rules (min-height
and vertical padding, also inside `.collapse-spacing` top bars), and labwc's
title bar uses the same value. From 40px up, buttons keep libadwaita's size:
34px with a 24px circle. Under 40px, they shrink to the size libadwaita uses in
its own compact header bars: 30px with a 22px circle, and `gtk.css` shrinks
the other header bar buttons and entries to 30px too. The rest is libadwaita's
geometry, hard-coded in `generate.py`: buttons 3px apart, 7px from the window
edge. The buttons are SVGs with the circle drawn in,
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

Never copy these into your own `~/.config`. `dev/nested.sh` (see `dev/README.md`)
opens a nested session with the generated theme, from gitignored
`.dev-config/` and `.dev-data/` folders, and `dev/reload.sh` rebuilds and
applies it. For a side-by-side check against libadwaita, open a libadwaita app
(`gnome-text-editor -s`) and an app labwc decorates (`foot`) inside it, for
example from its terminal (Super+Enter).
