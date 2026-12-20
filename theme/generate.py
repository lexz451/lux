#!/usr/bin/env python3
"""Generate Lux theme files from theme/palette.toml.

Outputs (under --out, default theme/build/):
  gtk-4.0/gtk.css                user stylesheet setting libadwaita CSS variables
  themes/<Name>/openbox-3/       labwc theme (light): themerc + title bar button SVGs
  themes/<Name>-dark/openbox-3/  labwc theme (dark)
  labwc/rc.xml.snippet           corner radius, title font and button layout for rc.xml

Python standard library only (tomllib needs Python 3.11+).
"""

import argparse
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent

# libadwaita header bar geometry (src/stylesheet/widgets/_header-bar.scss).
# These are fixed by libadwaita, not themable through CSS variables, so they
# live here rather than in the palette. labwc copies them exactly.
TITLEBAR_HEIGHT = 46  # `.titlebar headerbar { min-height: 46px }`
BUTTON_BOX = 34       # windowcontrols button: 24px circle + 5px padding each side
BUTTON_CIRCLE = 24    # 16px icon + 4px padding, border-radius 100%
BUTTON_SPACING = 3    # windowcontrols { border-spacing: 3px }
SIDE_PADDING = 7      # headerbar box padding left/right
CIRCLE_ALPHA = 0.10   # $button_color: currentColor 10%
CIRCLE_HOVER_ALPHA = 0.15  # $button_hover_color: currentColor 15%
BACKDROP_OPACITY = 0.5  # headerbar:backdrop > windowhandle { filter: opacity(0.5) }

# Palette keys libadwaita knows. Each maps to `--<key with dashes>-color`.
KNOWN_COLORS = {
    "accent_bg", "accent_fg",
    "destructive_bg", "destructive_fg",
    "success_bg", "success_fg",
    "warning_bg", "warning_fg",
    "error_bg", "error_fg",
    "window_bg", "window_fg", "view_bg", "view_fg",
    "headerbar_bg", "headerbar_fg", "headerbar_border", "headerbar_backdrop",
    "headerbar_shade", "headerbar_darker_shade",
    "sidebar_bg", "sidebar_fg", "sidebar_backdrop", "sidebar_shade", "sidebar_border",
    "secondary_sidebar_bg", "secondary_sidebar_fg", "secondary_sidebar_backdrop",
    "secondary_sidebar_shade", "secondary_sidebar_border",
    "card_bg", "card_fg", "card_shade",
    "dialog_bg", "dialog_fg",
    "popover_bg", "popover_fg", "popover_shade",
    "thumbnail_bg", "thumbnail_fg",
    "shade", "scrollbar_outline",
}
# What the labwc theme reads; every variant must define these.
REQUIRED_COLORS = {
    "accent_bg", "accent_fg", "window_bg", "headerbar_bg", "headerbar_fg",
    "headerbar_backdrop", "headerbar_shade", "popover_bg", "popover_fg",
}

# GNOME button-layout name -> labwc button name and icon file stem.
# None means libadwaita draws nothing there, so labwc doesn't either.
BUTTONS = {
    "appmenu": (None, None),         # GTK4/libadwaita header bars show no app menu or icon
    "minimize": ("iconify", "iconify"),
    "maximize": ("max", "max"),
    "close": ("close", "close"),
}


class PaletteError(Exception):
    pass


# ---------------------------------------------------------------- colors

def parse_hex(value, where):
    """'#rrggbb' or '#rrggbbaa' -> (r, g, b, a) with r,g,b in 0-255 and a in 0-1."""
    s = str(value)
    if not s.startswith("#") or len(s) not in (7, 9):
        raise PaletteError(f"{where}: expected #rrggbb or #rrggbbaa, got {value!r}")
    try:
        r, g, b = (int(s[i:i + 2], 16) for i in (1, 3, 5))
        a = int(s[7:9], 16) / 255 if len(s) == 9 else 1.0
    except ValueError:
        raise PaletteError(f"{where}: not a hex color: {value!r}") from None
    return (r, g, b, a)


def over(fg, bg, opacity=1.0):
    """Composite fg (with its own alpha, times opacity) over opaque bg."""
    a = fg[3] * opacity
    return tuple(round(f * a + b * (1 - a)) for f, b in zip(fg[:3], bg[:3])) + (1.0,)


def to_hex(c):
    """Opaque hex, or #rrggbbaa when translucent (both CSS and labwc accept it)."""
    s = "#{:02x}{:02x}{:02x}".format(*c[:3])
    if c[3] < 1.0:
        s += "{:02x}".format(round(c[3] * 255))
    return s


# ---------------------------------------------------------------- palette

def load_palette(path):
    with open(path, "rb") as f:
        data = tomllib.load(f)

    window = data.get("window", {})
    for key, kind in (("radius", int), ("font", str), ("font_size", int),
                      ("button_layout", str)):
        if not isinstance(window.get(key), kind):
            raise PaletteError(f"[window] {key}: missing or not a {kind.__name__}")

    layout = parse_layout(window["button_layout"])

    variants = {}
    for name in ("light", "dark"):
        section = data.get(name)
        if not isinstance(section, dict):
            raise PaletteError(f"missing [{name}] section")
        unknown = set(section) - KNOWN_COLORS
        if unknown:
            raise PaletteError(f"[{name}] unknown color keys: {', '.join(sorted(unknown))}")
        missing = REQUIRED_COLORS - set(section)
        if missing:
            raise PaletteError(f"[{name}] missing color keys: {', '.join(sorted(missing))}")
        variants[name] = {k: parse_hex(v, f"[{name}] {k}") for k, v in section.items()}

    extra = set(data) - {"window", "light", "dark"}
    if extra:
        raise PaletteError(f"unknown sections: {', '.join(sorted(extra))}")

    return window, layout, variants


def parse_layout(spec):
    """'appmenu:minimize,maximize,close' -> (['appmenu'], ['minimize', ...])."""
    if spec.count(":") != 1:
        raise PaletteError(f"[window] button_layout: needs exactly one ':', got {spec!r}")
    sides = []
    for part in spec.split(":"):
        names = [n.strip() for n in part.split(",") if n.strip()]
        for n in names:
            if n not in BUTTONS:
                raise PaletteError(f"[window] button_layout: unknown button {n!r}")
        sides.append(names)
    return sides[0], sides[1]


# ---------------------------------------------------------------- gtk.css

def css_var(key):
    return "--" + key.replace("_", "-") + "-color"


def gtk_css(window, variants):
    def block(colors, indent):
        pad = " " * indent
        lines = [f"{pad}{css_var(k)}: {to_hex(v)};" for k, v in colors.items()]
        return "\n".join(lines)

    return f"""\
/* Generated by theme/generate.py from theme/palette.toml. Do not edit. */
/* Needs libadwaita 1.6+ (CSS variables) and GTK 4.16+ (prefers-color-scheme). */

:root {{
  --window-radius: {window["radius"]}px;
{block(variants["light"], 2)}
}}

@media (prefers-color-scheme: dark) {{
  :root {{
{block(variants["dark"], 4)}
  }}
}}
"""


# ---------------------------------------------------------------- labwc

def labwc_colors(c):
    """Flatten the palette into the opaque colors the title bar actually shows."""
    active_bg = c["headerbar_bg"]
    inactive_bg = c["headerbar_backdrop"]
    fg = c["headerbar_fg"]
    return {
        "active_bg": over(active_bg, c["window_bg"]),
        "inactive_bg": over(inactive_bg, c["window_bg"]),
        "active_fg": over(fg, active_bg),
        # libadwaita fades backdrop header bar content with opacity 0.5.
        "inactive_fg": over(fg, inactive_bg, BACKDROP_OPACITY),
        # Button circle and glyph, per state.
        "active_circle": over(fg, active_bg, CIRCLE_ALPHA),
        "active_circle_hover": over(fg, active_bg, CIRCLE_HOVER_ALPHA),
        "inactive_circle": over(fg, inactive_bg, CIRCLE_ALPHA * BACKDROP_OPACITY),
        "inactive_circle_hover": over(fg, inactive_bg, CIRCLE_HOVER_ALPHA * BACKDROP_OPACITY),
        # Translucent overlay labwc draws on hover for buttons without SVGs.
        "hover_overlay": (*fg[:3], fg[3] * CIRCLE_HOVER_ALPHA),
        "border": over(c["headerbar_shade"], c["window_bg"]),
        "menu_bg": over(c["popover_bg"], c["window_bg"]),
        "menu_fg": over(c["popover_fg"], over(c["popover_bg"], c["window_bg"])),
        "accent_bg": over(c["accent_bg"], c["window_bg"]),
        "accent_fg": over(c["accent_fg"], c["accent_bg"]),
    }


def themerc(colors):
    k = {name: to_hex(v) for name, v in colors.items()}
    padding_height = (TITLEBAR_HEIGHT - BUTTON_BOX) // 2
    return f"""\
# Generated by theme/generate.py from theme/palette.toml. Do not edit.
# Geometry copies libadwaita's header bar: {TITLEBAR_HEIGHT}px tall, {BUTTON_BOX}px buttons
# holding a {BUTTON_CIRCLE}px circle, {BUTTON_SPACING}px apart, {SIDE_PADDING}px from the edges.

border.width: 1
window.active.border.color: {k["border"]}
window.inactive.border.color: {k["border"]}
window.active.indicator.toggled-keybind.color: {k["accent_bg"]}

window.titlebar.padding.width: {SIDE_PADDING}
window.titlebar.padding.height: {padding_height}

window.active.title.bg: Solid
window.active.title.bg.color: {k["active_bg"]}
window.inactive.title.bg: Solid
window.inactive.title.bg.color: {k["inactive_bg"]}
window.active.label.text.color: {k["active_fg"]}
window.inactive.label.text.color: {k["inactive_fg"]}
window.label.text.justify: Center

window.button.width: {BUTTON_BOX}
window.button.height: {BUTTON_BOX}
window.button.spacing: {BUTTON_SPACING}
# Fallbacks for buttons without SVGs (icon, menu, shade, desk).
window.button.hover.bg.color: {k["hover_overlay"]}
window.button.hover.bg.corner-radius: {BUTTON_BOX // 2}
window.active.button.unpressed.image.color: {k["active_fg"]}
window.inactive.button.unpressed.image.color: {k["inactive_fg"]}

menu.border.width: 0
menu.items.bg.color: {k["menu_bg"]}
menu.items.text.color: {k["menu_fg"]}
menu.items.active.bg.color: {k["accent_bg"]}
menu.items.active.text.color: {k["accent_fg"]}
menu.separator.color: {k["border"]}
menu.title.bg.color: {k["menu_bg"]}
menu.title.text.color: {k["menu_fg"]}

osd.bg.color: {k["menu_bg"]}
osd.border.color: {k["border"]}
osd.border.width: 1
osd.label.text.color: {k["menu_fg"]}
osd.window-switcher.style-classic.item.active.bg.color: {k["accent_bg"]}
osd.window-switcher.style-classic.item.active.border.color: {k["accent_bg"]}
osd.window-switcher.style-thumbnail.item.active.bg.color: {k["accent_bg"]}
osd.window-switcher.style-thumbnail.item.active.border.color: {k["accent_bg"]}
"""


# Glyphs in a 16px box. libadwaita header bars use GTK's built-in
# window-*-symbolic icons (libgtk-4 resources, /org/gtk/libgtk/icons/, CC0),
# not the icon theme's, so these copy GTK 4.24's paths: 2px round strokes.
GLYPH_STROKE = 'fill="none" stroke="{fg}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"'
GLYPHS = {
    "close": f'<path {GLYPH_STROKE} d="M5 11L11 5M5 5L11 11"/>',
    "iconify": f'<path {GLYPH_STROKE} d="M4 12L12 12"/>',
    "max": f'<path {GLYPH_STROKE} d="M5 3h6a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H5'
           f'a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/>',
    "max_toggled": f'<path {GLYPH_STROKE} d="M7 5h2a2 2 0 0 1 2 2v2a2 2 0 0 1-2 2H7'
                   f'a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z"/>',
}


def button_svg(glyph, circle, fg):
    size = BUTTON_BOX
    offset = (BUTTON_BOX - 16) / 2
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" '
        f'viewBox="0 0 {size} {size}">'
        f'<circle cx="{size / 2}" cy="{size / 2}" r="{BUTTON_CIRCLE / 2}" fill="{to_hex(circle)}"/>'
        f'<g transform="translate({offset} {offset})">{GLYPHS[glyph].format(fg=to_hex(fg))}</g>'
        f"</svg>\n"
    )


def button_svgs(colors, layout):
    """labwc file names: <stem>[_hover]-<active|inactive>.svg"""
    stems = {BUTTONS[n][1] for side in layout for n in side} - {None}
    if "max" in stems:
        stems.add("max_toggled")
    files = {}
    for stem in sorted(stems):
        for state in ("active", "inactive"):
            fg = colors[f"{state}_fg"]
            files[f"{stem}-{state}.svg"] = button_svg(stem, colors[f"{state}_circle"], fg)
            files[f"{stem}_hover-{state}.svg"] = button_svg(
                stem, colors[f"{state}_circle_hover"], fg)
    return files


def rc_snippet(window, layout, name):
    left = ",".join(BUTTONS[n][0] for n in layout[0] if BUTTONS[n][0])
    right = ",".join(BUTTONS[n][0] for n in layout[1] if BUTTONS[n][0])
    font = "\n".join(
        f'  <font place="{place}"><name>{window["font"]}</name>'
        f'<size>{window["font_size"]}</size><weight>bold</weight></font>'
        for place in ("ActiveWindow", "InactiveWindow")
    )
    return f"""\
<!-- Generated by theme/generate.py from theme/palette.toml. Do not edit. -->
<!-- Merge into ~/.config/labwc/rc.xml. Use <name>{name}-dark</name> for the dark theme. -->
<theme>
  <name>{name}</name>
  <cornerRadius>{window["radius"]}</cornerRadius>
  <dropShadows>yes</dropShadows>
  <titlebar>
    <layout>{left}:{right}</layout>
  </titlebar>
{font}
</theme>
"""


# ---------------------------------------------------------------- main

def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--palette", type=Path, default=HERE / "palette.toml")
    ap.add_argument("--out", type=Path, default=HERE / "build")
    ap.add_argument("--name", default="Lux",
                    help="labwc theme name; the dark theme gets a -dark suffix")
    args = ap.parse_args(argv)

    try:
        window, layout, variants = load_palette(args.palette)
    except (PaletteError, tomllib.TOMLDecodeError, OSError) as e:
        print(f"{args.palette}: {e}", file=sys.stderr)
        return 1

    out = args.out
    write(out / "gtk-4.0" / "gtk.css", gtk_css(window, variants))
    for variant, theme_name in (("light", args.name), ("dark", f"{args.name}-dark")):
        colors = labwc_colors(variants[variant])
        theme_dir = out / "themes" / theme_name / "openbox-3"
        write(theme_dir / "themerc", themerc(colors))
        for filename, svg in button_svgs(colors, layout).items():
            write(theme_dir / filename, svg)
    write(out / "labwc" / "rc.xml.snippet", rc_snippet(window, layout, args.name))
    print(f"wrote theme files to {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
