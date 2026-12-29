#!/usr/bin/env python3
"""Generate Lux theme files from theme/palette.toml.

Outputs (under --out, default theme/build/):
  gtk-4.0/gtk.css            user stylesheet setting libadwaita CSS variables
                             and the header bar height
  wayfire/lux-decoration.ini the [lux-decoration] section of wayfire.ini: the
                             same header bar for windows the compositor
                             decorates (compositor/plugins/lux-decoration)
  gtk-4.0/gtk-see-through.css, gtk-solid.css
                             what gtk.css imports at its end, as lux-windows.css:
                             see-through app windows, or nothing, the default
  vicinae/themes/lux.toml    Vicinae (the launcher) theme from the palette
  vicinae/lux.json           Vicinae settings: Lux's theme, no tray icon,
                             no usage statistics;
                             imported by the user's settings.json
  gschema/22_lux-fonts.gschema.override
                             the fonts, as defaults of GNOME's settings
  gschema/23_lux-icons.gschema.override
                             the icon theme, in the same way
  fontconfig/50-lux-fonts.conf
                             the fonts for who asks for "sans-serif" and the like,
                             and what has the letters they don't
  gtklock/dark.css, picture.css
                             the lock screen's styles (session/lux-lock)
  accents/<name>/            what each accent color changes outside libadwaita:
                             the Vicinae theme, the GTK 3 theme and the lock
                             screen's colors, as pastels like in gtk.css, and
                             the color itself

Lux has one style, a dark one: no light file is generated.

Python standard library only (tomllib needs Python 3.11+).
"""

import argparse
import json
import re
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent

# libadwaita header bar geometry (src/stylesheet/widgets/_header-bar.scss).
# These are fixed by libadwaita, not themable through CSS variables, so they
# live here rather than in the palette. The height
# is the exception: it's `titlebar_height` in the palette, and gtk.css sets it
# with rules (libadwaita's is 46px).
# A box with .collapse-spacing (header bar plus search bar and the like in a
# toolbar view) pads 3px above and below, and its header bar shrinks to match.
COLLAPSE_PADDING = 3
# Header bar buttons, as (button box, window control circle) in px. Header
# bars 40px and taller keep libadwaita's regular buttons: 34px, with a 24px
# circle (16px icon + 4px padding). Thinner ones use the compact size
# libadwaita gives .default-decoration header bars: 30px, with a 22px circle
# (16px icon + 3px padding); gtk.css then shrinks the other header bar
# buttons and entries to 30px as well.
REGULAR_BUTTONS = (34, 24)
COMPACT_BUTTONS = (30, 22)
COMPACT_BELOW = 40
# Lowest titlebar_height: compact buttons plus the .collapse-spacing padding.
MIN_TITLEBAR_HEIGHT = COMPACT_BUTTONS[0] + 2 * COLLAPSE_PADDING
BUTTON_SPACING = 3    # windowcontrols { border-spacing: 3px }
SIDE_PADDING = 7      # headerbar box padding left/right
CIRCLE_ALPHA = 0.10   # $button_color: currentColor 10%
CIRCLE_HOVER_ALPHA = 0.15  # $button_hover_color: currentColor 15%
BACKDROP_OPACITY = 0.5  # headerbar:backdrop > windowhandle { filter: opacity(0.5) }

# libadwaita's accent colors (AdwAccentColor), by their name in GNOME's
# `accent-color` setting. The user picks one in Settings. Apps, the panel, the
# dock and the notifications get it from libadwaita, so gtk.css must not set it:
# it only makes a pastel of it. lux-bridge and the lock screen need the same
# values (accents/).
ACCENTS = ("blue", "teal", "green", "yellow", "orange", "red", "pink", "purple", "slate")
DEFAULT_ACCENT = "blue"  # the setting's own default
# The pastel: every accent and status color at this lightness (Oklab), with no
# more than this chroma.
PASTEL_LIGHTNESS = 0.80
PASTEL_CHROMA = 0.09
# The lightness libadwaita gives an accent used on a dark background: its focus
# ring, links and standalone accent color. The lock screen's ring is the same.
RING_LIGHTNESS = 0.85
ACCENT_FG = "#ffffff"  # text on a pastel in apps
ON_ACCENT = "#0a0a0a"  # text on a pastel in the shell, and in high contrast
# Status colors that are pastels too, with dark text.
STATUS_COLORS = ("destructive", "success", "warning", "error")
# Secondary text behind a see-through window (glass_css). Elsewhere it is
# libadwaita's own.
GLASS_DIM_OPACITY = 0.65
# See-through windows. The terminal's is in shell/src/bridge/terminal.rs.
GLASS_OPACITY = 0.80

# Palette keys libadwaita knows. Each maps to `--<key with dashes>-color`.
# Not the accent: see ACCENTS.
KNOWN_COLORS = {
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
    "overview_bg", "overview_fg",
    "shade", "scrollbar_outline",
}
# [icons] in the palette: what each number may be (Look in shell/src/tiles/draw.rs).
ICONS = {"tile": (0.5, 1), "corner": (0, 0.5), "fill": (0.3, 1), "plate": (0, 1), "edge": (0, 1)}
# [font] in the palette, each with a <name>_fallback.
FONTS = ("sans", "serif", "mono")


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


def to_hex(c):
    """Opaque hex, or #rrggbbaa when translucent (CSS accepts both)."""
    s = "#{:02x}{:02x}{:02x}".format(*c[:3])
    if c[3] < 1.0:
        s += "{:02x}".format(round(c[3] * 255))
    return s


def pastel(color, lightness=PASTEL_LIGHTNESS):
    """A color as a pastel: what CSS's
    oklch(from color lightness min(c, PASTEL_CHROMA) h) shows."""
    def linear(v):
        v /= 255
        return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4

    def encode(v):
        v = min(max(v, 0), 1)
        return round(255 * (v * 12.92 if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055))

    r, g, b = (linear(v) for v in parse_hex(color, "accent")[:3])
    # https://bottosson.github.io/posts/oklab/
    l, m, s = (v ** (1 / 3) for v in (
        0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b,
        0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b,
        0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b))
    a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s
    b = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
    chroma = (a * a + b * b) ** 0.5
    if chroma > PASTEL_CHROMA:
        a, b = a * PASTEL_CHROMA / chroma, b * PASTEL_CHROMA / chroma
    l, m, s = (v ** 3 for v in (
        lightness + 0.3963377774 * a + 0.2158037573 * b,
        lightness - 0.1055613458 * a - 0.0638541728 * b,
        lightness - 0.0894841775 * a - 1.2914855480 * b))
    return to_hex((
        encode(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
        encode(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
        encode(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s), 1.0))


# ---------------------------------------------------------------- palette

def load_palette(path):
    with open(path, "rb") as f:
        data = tomllib.load(f)

    window = data.get("window", {})
    for key, kind in (("radius", int), ("titlebar_height", int)):
        if not isinstance(window.get(key), kind):
            raise PaletteError(f"[window] {key}: missing or not a {kind.__name__}")
    height = window["titlebar_height"]
    if height < MIN_TITLEBAR_HEIGHT or height % 2:
        raise PaletteError(
            f"[window] titlebar_height: must be even and at least {MIN_TITLEBAR_HEIGHT}, "
            f"got {height}")

    # The size stays out of it: it's in the places that use the font.
    font = data.get("font", {})
    for key in FONTS + tuple(f"{key}_fallback" for key in FONTS):
        if not re.fullmatch(r"[A-Za-z0-9 ]+", str(font.get(key, ""))):
            raise PaletteError(f"[font] {key}: missing or not a font's name")
    if not 0.5 <= font.get("line_height", 0) <= 2:
        raise PaletteError("[font] line_height: missing or not between 0.5 and 2")

    section = data.get("dark")
    if not isinstance(section, dict):
        raise PaletteError("missing [dark] section")
    unknown = set(section) - KNOWN_COLORS
    if unknown:
        raise PaletteError(f"[dark] unknown color keys: {', '.join(sorted(unknown))}")
    colors = {k: parse_hex(v, f"[dark] {k}") for k, v in section.items()}

    # The numbers are for lux-tiles, which has the palette built in.
    icons = data.get("icons", {})
    for key in ("theme", "base"):
        if not re.fullmatch(r"[A-Za-z0-9_-]+", str(icons.get(key, ""))):
            raise PaletteError(f"[icons] {key}: missing or not an icon theme's name")
    for key, (least, most) in ICONS.items():
        if not least <= icons.get(key, -1) <= most:
            raise PaletteError(f"[icons] {key}: missing or not between {least} and {most}")

    accents = data.get("accents", {})
    if set(accents) != set(ACCENTS):
        raise PaletteError(f"[accents] must have just these: {', '.join(ACCENTS)}")
    # The pages are for lux-tiles too.
    for section in ("accents", "pages"):
        for key, value in data.get(section, {}).items():
            if parse_hex(value, f"[{section}] {key}")[3] < 1:
                raise PaletteError(f"[{section}] {key}: must be opaque")

    extra = set(data) - {"window", "font", "icons", "accents", "pages", "dark"}
    if extra:
        raise PaletteError(f"unknown sections: {', '.join(sorted(extra))}")

    return window, font, icons, accents, colors

# ---------------------------------------------------------------- geometry

def button_geometry(height):
    """(button box, window control circle) for a header bar of this height."""
    return REGULAR_BUTTONS if height >= COMPACT_BELOW else COMPACT_BUTTONS


# ---------------------------------------------------------------- gtk.css

def to_rgb_css(color, alpha):
    return f"rgb({color[0]} {color[1]} {color[2]} / {alpha:.0%})"


def css_var(key):
    return "--" + key.replace("_", "-") + "-color"


def compact_buttons_css(font):
    """Rules that shrink header bar buttons and entries from 34px to 30px."""
    return """
/* Compact header bar buttons, for header bars under 40px: 30px instead of
   libadwaita's 34px. Buttons lose 2px of padding above and below (icon
   buttons on the sides too, so they stay square). Window controls take the
   size libadwaita uses in its own compact header bars: a 22px circle in a
   30px button. */
headerbar button {
  padding-top: 3px;
  padding-bottom: 3px;
}

headerbar button.image-button,
headerbar menubutton.image-button > button,
headerbar splitbutton.image-button > button {
  padding-left: 3px;
  padding-right: 3px;
}

headerbar button.circular,
headerbar menubutton.circular > button {
  min-width: 30px;
  min-height: 30px;
  padding: 0;
}

/* Also where an app makes them higher itself, as Din does: the highest one
   stretches all others. */
headerbar button {
  margin-top: 0;
  margin-bottom: 0;
}

headerbar button.text-button,
headerbar :not(windowcontrols) > button.image-button:not(.circular) {
  min-height: 24px;
}

headerbar :not(windowcontrols) > button.image-button:not(.circular) {
  min-width: 24px;
}

/* Groups of buttons: 3px of padding around them. */
headerbar toggle-group {
  padding: 3px;
}

headerbar toggle-group > toggle {
  min-height: 24px;
}

headerbar entry,
headerbar spinbutton {
  min-height: 30px;
}

/* Buttons apps put there have no background of their own until they're used, as
   libadwaita's icon buttons: boxes of 30px came close to the edges of the bar. Not
   those with a color, which say what to do next. By their place, because the
   buttons of a popover opened from the bar are inside it too. */
headerbar > windowhandle > box > widget > box > button:not(.suggested-action):not(.destructive-action):not(.opaque):not(:hover):not(:active):not(:checked),
headerbar > windowhandle > box > widget > box > :not(windowcontrols) > button:not(.suggested-action):not(.destructive-action):not(.opaque):not(:hover):not(:active):not(:checked),
headerbar > windowhandle > box > widget > box > * > * > button:not(.suggested-action):not(.destructive-action):not(.opaque):not(:hover):not(:active):not(:checked),
headerbar > windowhandle > box > widget > box > * > splitbutton > menubutton > button:not(.suggested-action):not(.destructive-action):not(.opaque):not(:hover):not(:active):not(:checked) {
  background: none;
  box-shadow: none;
}

headerbar > windowhandle > box > widget > box > box,
headerbar > windowhandle > box > widget > box > toggle-group {
  background: none;
  box-shadow: none;
}

/* A title with a second line: smaller, for some room above and below. */
headerbar windowtitle .title:not(:only-child) {
  font-size: 0.886rem;
}

headerbar windowtitle .subtitle {
  font-size: 0.75rem;
}

/* And lines no higher than there is room for, also in Text Editor's own title. */
headerbar label {
  line-height: @LINE_HEIGHT@;
}

headerbar windowcontrols > button {
  min-width: 22px;
  min-height: 22px;
  padding: 4px;
}

headerbar windowcontrols > button > image {
  padding: 3px;
}

/* Popovers opened from the header bar are its children in CSS; their
   buttons keep libadwaita's size. */
headerbar popover button {
  padding-top: 5px;
  padding-bottom: 5px;
}

headerbar popover button.image-button {
  padding-left: 5px;
  padding-right: 5px;
}
""".replace("@LINE_HEIGHT@", f"{font['line_height']:g}")


def widgets_css(font):
    """Rules for parts of libadwaita's widgets that no variable sets. They name
    parts inside libadwaita: measure them again at each of its releases
    (README.md, "A new libadwaita")."""
    return """
/* Below, sizes no variable sets. Text is in rem (11pt), so that Large Text
   still works. */

/* Switches: 34x20px instead of 46x26. The on and off symbols are images
   inside, which would keep the knob at 16px. */
switch > slider {
  min-width: 14px;
  min-height: 14px;
}

switch > image {
  -gtk-icon-size: 14px;
}

/* List rows of one line: 44px instead of 55. Padding and a border add 5px. */
row > box.header {
  min-height: 39px;
}

/* Rows with a second line: as high as with GNOME's font. */
row > box.header label.title,
row > box.header label.subtitle {
  line-height: @LINE_HEIGHT@;
}

/* The number in a row would keep it at 55px. */
row.spin spinbutton {
  min-height: 0;
}

row.spin spinbutton > text,
row.spin spinbutton > button.up,
row.spin spinbutton > button.down {
  margin-top: 5px;
  margin-bottom: 4px;
}

/* Alert dialogs: 13px text under the title, and answers 28px high instead of
   44, with 14px text and the corners of other buttons. */
dialog.alert .body {
  font-size: 0.886rem;
}

dialog.alert .response-area > button {
  min-height: 24px;
  padding: 2px 12px;
  font-size: 0.955rem;
  border-radius: 9px;
}

/* Menus, and the lists of dropdowns: 13px text, 12px shortcuts. */
popover.menu > contents {
  font-size: 0.886rem;
}

popover.menu accelerator {
  font-size: 0.818rem;
}
""".replace("@LINE_HEIGHT@", f"{font['line_height']:g}")


def css_pastel(color):
    return f"oklch(from {color} {PASTEL_LIGHTNESS:g} min(c, {PASTEL_CHROMA:g}) h)"


def dark_css(colors):
    """The palette and the pastels. Behind prefers-color-scheme: a program that
    forces the light style on itself keeps libadwaita's plain one."""
    lines = [
        f"    --accent-bg-color: {css_pastel('@accent_bg_color')};",
        f"    --accent-fg-color: {ON_ACCENT};",
    ]
    for key, color in colors.items():
        name, _, kind = key.rpartition("_")
        value = to_hex(color)
        if name in STATUS_COLORS and kind == "bg":
            value = css_pastel(value)
        lines.append(f"    {css_var(key)}: {value};")
    variables = "\n".join(lines)
    line = to_rgb_css(colors["window_fg"], 0.14)
    return f"""\
@media (prefers-color-scheme: dark) {{
  :root {{
{variables}
  }}
}}

/* Not in high contrast, which keeps libadwaita's stronger outlines and lines,
   and dark text on the pastels. */
@media (prefers-color-scheme: dark) and (not (prefers-contrast: more)) {{
  :root {{
    --accent-fg-color: {ACCENT_FG};
  }}

  /* Near black casts hardly any shadow: a line shows where a window, a dialog
     or a menu ends. */
  window.csd,
  floating-sheet > sheet {{
    outline-color: {line};
  }}

  popover > contents {{
    box-shadow: 0 0 0 1px {line}, 0 1px 5px 1px rgb(0 0 0 / 9%), 0 2px 14px 3px rgb(0 0 0 / 5%);
  }}

  /* No lines between the rows of a list. */
  .boxed-list > row,
  .boxed-list > row.expander row.header,
  .boxed-list row.expander list.nested > row {{
    border-bottom-color: transparent;
  }}
}}
"""


# gtk.css imports this at its end. It's a link beside the user's gtk.css, to one of
# the two files below (shell/src/bridge/windows.rs). GTK reads gtk.css once, but what
# it imports again whenever a setting for media queries changes.
WINDOWS_CSS = "lux-windows.css"
SOLID_CSS = "/* Generated by theme/generate.py. App windows are solid: gtk.css has it all. */\n"


def glass_css(colors):
    """See-through app windows, on top of gtk.css.
    Only the window carries the surface's opacity, and what lies on it adds a
    light tint, or their opacities would add up differently in every place.
    Wayfire blurs and darkens what is behind them (compositor/plugins/lux-glass):
    without that, this must not be loaded."""
    window = to_rgb_css(colors["window_bg"], GLASS_OPACITY)
    backdrop = "rgb(0 0 0 / 17%)"
    # The variables changed below, as they are in solid windows.
    solid = "\n".join(
        f"    {css_var(key)}: {to_hex(colors[key])};"
        for key in (
            "window_bg",
            "view_bg",
            "headerbar_bg",
            "sidebar_bg",
            "sidebar_backdrop",
            "secondary_sidebar_bg",
            "secondary_sidebar_backdrop",
        )
    )
    return f"""\
/* Generated by theme/generate.py from theme/palette.toml. Do not edit. */
/* See-through windows. */
@media (prefers-color-scheme: dark) and (not (prefers-contrast: more)) {{
  :root {{
    --window-bg-color: {window};
    --view-bg-color: rgb(0 0 0 / 30%);
    --headerbar-bg-color: transparent;
    --sidebar-bg-color: transparent;
    --sidebar-backdrop-color: {backdrop};
    --secondary-sidebar-bg-color: transparent;
    --secondary-sidebar-backdrop-color: {backdrop};
    --dim-opacity: {GLASS_DIM_OPACITY:.0%};
  }}

  /* Files' window has the view's color, which alone is too thin: neither its text
     nor the blur would hold over a bright picture. */
  window.view {{
    background-color: var(--window-bg-color);
  }}

  /* The page of Text Editor has a background of its own, from its color scheme. */
  textview.sourceview,
  textview.sourceview > text {{
    background-color: transparent;
  }}

  /* Penguin Mail gives its windows grays of its own. */
  window.app-surfaces.app-dark {{
    --window-bg-color: {window};
    --view-bg-color: rgb(0 0 0 / 30%);
    --sidebar-bg-color: transparent;
  }}

  /* A sidebar that slides over the content, in a narrow window, is solid: the
     text behind it would show through. The second name is libadwaita 1.9's. */
  overlay-split-view > widget.overlay-pane,
  overlay-split-view > widget.background {{
    background-color: {to_hex(colors["window_bg"])};
  }}

  /* Dialogs are solid. */
  dialog-host > dialog sheet {{
{solid}
  }}

  /* The knobs too: libadwaita mixes their color with the view's. */
  scale > trough > slider,
  switch > slider {{
    --view-bg-color: {to_hex(colors["view_bg"])};
  }}
}}
"""


def gtk_css(window, font, colors):
    height = window["titlebar_height"]
    box, _ = button_geometry(height)
    padding = (height - box) // 2
    collapsed_height = height - 2 * COLLAPSE_PADDING
    collapsed_padding = padding - COLLAPSE_PADDING

    return f"""\
/* Generated by theme/generate.py from theme/palette.toml. Do not edit. */
/* Needs libadwaita 1.6+ (CSS variables). Media queries with "and" and "not":
   checked with GTK 4.22.5. */

:root {{
  --window-radius: {window["radius"]}px;
}}

{dark_css(colors)}
/* Square corners on maximized, tiled and fullscreen windows. libadwaita
   already sets this, but :root is the window itself in GTK, so the radius
   above would override it. */
window.csd.maximized,
window.csd.fullscreen,
window.csd.tiled,
window.csd.tiled-top,
window.csd.tiled-left,
window.csd.tiled-right,
window.csd.tiled-bottom,
window.solid-csd {{
  --window-radius: 0px;
}}

/* Header bar height: {height}px instead of libadwaita's 46px: {box}px buttons
   with {padding}px above and below. User gtk.css outranks libadwaita's stylesheet, so
   these plain selectors win over its more specific ones. Header bars with
   .default-decoration (dialogs without content in the header) keep
   libadwaita's compact 36px. */
headerbar:not(.default-decoration) {{
  min-height: {height}px;
}}

headerbar:not(.default-decoration) > windowhandle > box {{
  padding-top: {padding}px;
  padding-bottom: {padding}px;
}}

/* Inside .collapse-spacing (e.g. Text Editor's top bar) the box around the
   header bar adds {COLLAPSE_PADDING}px above and below, so the header bar takes that much
   less, and the total is still {height}px. */
.collapse-spacing headerbar:not(.default-decoration) {{
  min-height: {collapsed_height}px;
}}

.collapse-spacing headerbar:not(.default-decoration) > windowhandle > box {{
  padding-top: {collapsed_padding}px;
  padding-bottom: {collapsed_padding}px;
}}
{compact_buttons_css(font) if box == COMPACT_BUTTONS[0] else ""}{widgets_css(font)}
/* Solid or see-through windows. Last, to win over the colors above. */
@import url("{WINDOWS_CSS}");
"""


# ---------------------------------------------------------------- wayfire

# Plugin option prefix -> palette color. An unfocused title bar is darker, as an
# unfocused window's sidebar is.
DECORATION_COLORS = {
    "bg": "headerbar_bg",
    "backdrop": "sidebar_backdrop",
    "fg": "headerbar_fg",
    "shade": "headerbar_shade",
}


def wayfire_color(c):
    """Wayfire's 'r g b a' form: '#' starts a comment in its config files."""
    return " ".join(f"{v / 255:.4g}" for v in c[:3]) + f" {c[3]:.4g}"


def decoration_ini(window, font, colors):
    lines = [
        "# Generated by theme/generate.py from theme/palette.toml. Do not edit.",
        "[lux-decoration]",
        f"titlebar_height = {window['titlebar_height']}",
        f"radius = {window['radius']}",
        f"font = {font['sans']},{font['sans_fallback']} Bold 11",
    ]
    for option, key in DECORATION_COLORS.items():
        if key not in colors:
            raise PaletteError(f"[dark] {key}: needed for window title bars")
        lines.append(f"dark_{option} = {wayfire_color(colors[key])}")
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------- GNOME's settings

def font_override(font):
    """Defaults for GNOME's font settings, which GTK, libadwaita, Qt and the terminal
    follow. Compiled with the schemas, beside session/20_lux.gschema.override."""
    return f"""\
# Generated by theme/generate.py from theme/palette.toml. Do not edit.
[org.gnome.desktop.interface]
font-name='{font["sans"]} 11'
document-font-name='{font["sans"]} 12'
monospace-font-name='{font["mono"]} 11'
"""


def icon_override(icons):
    """The default icon theme, in the same way."""
    return f"""\
# Generated by theme/generate.py from theme/palette.toml. Do not edit.
[org.gnome.desktop.interface]
icon-theme='{icons["theme"]}'
"""


def fontconfig_rule(font):
    """The fonts for programs that ask for a kind of font and not for one by name:
    browsers, GTK 3, Qt. Weak, as Fedora's own rules: a language the font doesn't have
    still gets the font Fedora has for it. And after each font its fallback, for single
    letters it lacks."""
    def match(asked, mode, *names):
        # What was asked for with a font's own name stays first.
        return "\n".join([
            '  <match target="pattern">',
            f'    <test name="family"><string>{asked}</string></test>',
            f'    <edit name="family" mode="{mode}" binding="weak">',
            *(f"      <string>{name}</string>" for name in names),
            "    </edit>",
            "  </match>",
        ])

    rules = [match(font[kind], "append", font[f"{kind}_fallback"]) for kind in FONTS]
    rules += [
        match(asked, "prepend", font[kind], font[f"{kind}_fallback"])
        for asked, kind in (
            ("sans-serif", "sans"), ("system-ui", "sans"), ("serif", "serif"), ("monospace", "mono"))
    ]
    rules = "\n".join(rules)
    return f"""\
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<!-- Generated by theme/generate.py from theme/palette.toml. Do not edit. -->
<fontconfig>
  <description>The desktop's fonts for sans-serif, serif and monospace</description>
  <!-- The user's own rules first, which makes them win. Fontconfig reads no file twice. -->
  <include ignore_missing="yes" prefix="xdg">fontconfig/fonts.conf</include>
{rules}
</fontconfig>
"""


# ---------------------------------------------------------------- vicinae

def flatten(fg, bg):
    """fg (with its alpha) over opaque bg: Vicinae takes Qt's #aarrggbb, so
    translucent palette colors are given as the opaque color they show."""
    a = fg[3]
    return tuple(round(f * a + b * (1 - a)) for f, b in zip(fg[:3], bg[:3])) + (1.0,)


def vicinae_theme(colors, accents, accent):
    """A Vicinae theme on top of its bundled dark libadwaita one, with the
    palette's colors and the pastels, and the panes' lines and fills
    (shell/src/surface.rs)."""
    bg = colors["window_bg"]

    def tint(opacity):  # the text color over the window's: dim text, lines, fills
        return to_hex(flatten(colors["window_fg"][:3] + (opacity,), bg))

    nine = {name: pastel(color) for name, color in accents.items()}
    accent = pastel(accents[accent])
    dim = tint(0.68)
    line = tint(0.14)
    return f"""\
# Generated by theme/generate.py from theme/palette.toml. Do not edit.
# Vicinae's libadwaita-dark theme, with Lux's palette.

[meta]
name = "Pastel"
description = "Near black with pastel accents"
variant = "dark"
inherits = "libadwaita-dark"

# The colors of the symbols, the same whatever the accent.
[colors.accents]
blue = "{nine["blue"]}"
cyan = "{nine["teal"]}"
green = "{nine["green"]}"
yellow = "{nine["yellow"]}"
orange = "{nine["orange"]}"
red = "{nine["red"]}"
magenta = "{nine["pink"]}"
purple = "{nine["purple"]}"

[colors.core]
accent = "{accent}"
accent_foreground = "{ON_ACCENT}"
background = "{to_hex(bg)}"
foreground = "{to_hex(colors["window_fg"])}"
secondary_background = "{tint(0.06)}"
border = "{line}"

[colors.main_window]
border = "{line}"
footer = {{ background = "{tint(0.06)}" }}

[colors.settings_window]
border = "{line}"

[colors.shortcut]
border = "{line}"

[colors.input]
border = "{line}"

[colors.text]
default = "colors.core.foreground"
muted = "{dim}"
placeholder = "{dim}"
danger = "{pastel(to_hex(colors["destructive_bg"]), RING_LIGHTNESS)}"
selection = {{ background = "colors.core.accent", foreground = "{ON_ACCENT}" }}

[colors.list.item.hover]
secondary_foreground = "{dim}"

[colors.list.item.selection]
background = "{tint(0.10)}"
secondary_foreground = "{dim}"
"""


# Merged into Vicinae's settings through settings.json's "imports"; the
# user's own settings.json wins over it.
VICINAE_SETTINGS = {
    # What lux-bridge writes: the clock's format, 12 or 24 hours
    # (bridge/clock.rs), and how see-through the window is, which depends on
    # what Wayfire draws behind it. This file sets neither, or theirs would
    # not count.
    "imports": ["~/.config/vicinae/lux-clock.json", "~/.config/vicinae/lux-surface.json"],
    # One theme for both, so that the launcher is never light.
    "theme": {
        "light": {"name": "lux"},
        "dark": {"name": "lux"},
    },
    # The panel's Apps button and Super+Space open Vicinae; no tray icon too.
    "tray": {"enabled": False},
    # Lux picked the launcher, so sending usage statistics is for the user to
    # turn on.
    "telemetry": {"system_info": False},
    "providers": {
        # Each app in a systemd scope of its own, as from the dock
        # (shell/src/scope.rs). dev/reload.sh turns it off for the nested session.
        "applications": {"preferences": {"launchPrefix": (
            "systemd-run --user --scope --quiet --collect --slice=app.slice"
            " --property=PartOf=lux-session.target --property=TimeoutStopSec=5"
            " --property=OOMPolicy=continue --"
        )}},
        # Lux's own questions, which have the apps close first (shell/src/power.rs).
        # Vicinae's would end them at once.
        "power": {"entrypoints": {
            entry: {"preferences": {"confirm": False, "customProgram": f"lux-shell {word}"}}
            for entry, word in [
                ("logout", "log-out"), ("reboot", "restart"), ("power-off", "power-off")]
        }},
    },
    # As the panes (shell/src/surface.rs): their corners and see-through
    # surface, which Wayfire blurs ([blur] in session/wayfire.ini). main() adds the font.
    "launcher_window": {
        "rounding": 20,
        "client_side_decorations": {"enabled": True, "border_width": 1},
    },
}


# ---------------------------------------------------------------- gtklock

def rgba(c, alpha):
    """GTK3's CSS doesn't take #rrggbbaa."""
    return "rgba({}, {}, {}, {:.3g})".format(*c[:3], c[3] * alpha)


# The picture behind the lock and login screens is darkened, for the white text
# on it: by as much as white text needs on a white picture (4.5:1), which is also
# what the snow on Lux's own needs. lux-lock has a lighter value for the user's
# picture when lux-shell measured one (shell/src/veil.rs, whose test reads this).
# The picture lux-curtain (compositor/plugins/) shows after login has it too.
VEIL = 0.54


def veiled(picture, veil):
    """The background: `picture` darkened by `veil`, 0 to 1."""
    color = f"rgba(0, 0, 0, {veil})"
    return f'background-image: linear-gradient({color}, {color}), url("{picture}");'


def gtklock_picture_css():
    return f"""\
/* Generated by theme/generate.py. Do not edit. lux-lock fills in the user's own
   picture and how much it's darkened. */
window {{
  {veiled("@PICTURE@", "@VEIL@")}
}}
"""


def gtklock_css(font, colors):
    """The lock screen (gtklock, GTK3), for the layout in session/lock/lock.ui.
    Text on the wallpaper is white; the password field stands on the shell's
    surface (shell/src/surface.rs), in the palette's colors. Text sizes are in rem, for Large Text. lux-lock adds the accent color
    (gtklock_accent_css) and the user's own picture (gtklock_picture_css).
    lux-greeter loads this too."""
    for key in ("window_bg", "window_fg"):
        if key not in colors:
            raise PaletteError(f"{key}: needed for the lock screen")
    fg = colors["window_fg"]
    solid_fg = (*fg[:3], 1)
    surface = f"""background-color: {rgba(colors["window_bg"], 0.92)};
  background-image: none;
  border: none;
  border-radius: 12px;
  box-shadow: inset 0 0 0 1px {rgba(solid_fg, 0.14)}, 0 1px 5px 1px rgba(0, 0, 0, 0.09),
    0 2px 14px 3px rgba(0, 0, 0, 0.05);
  color: {rgba(fg, 1)};"""
    return f"""\
/* Generated by theme/generate.py from theme/palette.toml. Do not edit. */

window {{
  font-family: "{font["sans"]}", "{font["sans_fallback"]}";
  background-color: #000000;
  {veiled("wallpaper.jpg", VEIL)}
  background-size: cover;
  background-position: center;
  color: #ffffff;
}}

#window-box,
#window-box scrolledwindow,
#window-box viewport {{
  background: none;
  border: none;
}}

#info-box {{
  margin-top: 66px;
}}

#date-label,
#clock-label,
#user-label,
#error-label,
#warning-label,
#finger,
#layout-label {{
  color: #ffffff;
  text-shadow: 0 0 2px rgba(0, 0, 0, 0.35), 0 1px 5px rgba(0, 0, 0, 0.65);
}}

/* gtklock shrinks both on the screen with the password field. */
window #date-label,
window.focused:not(.hidden) #date-label {{
  font-size: 1.5rem;
  font-weight: 600;
}}

window #clock-label,
window.focused:not(.hidden) #clock-label {{
  font-size: 104px;
  font-weight: 700;
  font-feature-settings: "tnum";
}}

/* An account: 120px wide. */
.lux-account {{
  min-width: 104px;
  padding: 10px 8px;
  border-radius: 12px;
}}

#avatar {{
  min-width: 56px;
  min-height: 56px;
  border-radius: 50%;
  background-color: rgba(70, 70, 70, 0.75);
  background-size: cover;
  background-position: center;
  color: #ffffff;
}}

#user-label {{
  margin-top: 8px;
  font-size: 1.02rem;
  font-weight: 700;
}}

/* 240px wide and 36px high. */
#password {{
  {surface}
  min-width: 234px;
  margin-top: 16px;
  padding-right: 6px;
}}

#input-field,
#input-field:disabled {{
  min-height: 36px;
  padding: 0 6px 0 12px;
  border: none;
  outline: none;
  box-shadow: none;
  background: none;
  color: {rgba(fg, 1)};
  caret-color: @accent_bg;
}}

#placeholder {{
  margin-left: 12px;
  margin-right: 6px;
  color: {rgba(fg, 1)};
  opacity: 0.75;
}}

/* An eye that gtklock adds when the field moves to another screen. Lux's layout has
   none, and it would do nothing. */
#input-field image.right {{
  color: transparent;
}}

#input-field selection {{
  background-color: @accent_bg;
  color: @accent_fg;
}}

#unlock-button {{
  min-width: 24px;
  min-height: 24px;
  padding: 0;
  border: none;
  border-radius: 6px;
  box-shadow: none;
  background: {rgba(solid_fg, 0.08)};
  color: {rgba(fg, 1)};
}}

#unlock-button:hover {{
  background: {rgba(solid_fg, 0.12)};
}}

#unlock-button:active {{
  background: {rgba(solid_fg, 0.2)};
}}

#unlock-button:focus {{
  outline: 2px solid @accent_ring;
  outline-offset: -2px;
}}

#finger {{
  margin-top: 14px;
}}

/* A line under the field is always there, so that nothing moves. */
#said {{
  min-height: 20px;
  margin-top: 8px;
}}

#error-label,
#warning-label,
#finger-label,
#layout-label {{
  font-size: 0.955rem;
  font-weight: 500;
}}

#layout-label {{
  min-height: 36px;
  margin: 0 16px 16px;
}}

/* What PAM says, e.g. about an expired password. */
#messages {{
  margin-bottom: 16px;
}}

#messages scrolledwindow,
#messages viewport,
#messages infobar,
#messages infobar > revealer > box {{
  background: none;
  border: none;
  box-shadow: none;
  color: #ffffff;
}}

#messages label {{
  color: #ffffff;
  text-shadow: 0 0 2px rgba(0, 0, 0, 0.35), 0 1px 5px rgba(0, 0, 0, 0.65);
}}
"""


def gtklock_accent_css(accent):
    return (f"@define-color accent_bg {pastel(accent)};\n"
            f"@define-color accent_fg {ON_ACCENT};\n"
            f"@define-color accent_ring {pastel(accent, RING_LIGHTNESS)};\n")


# ---------------------------------------------------------------- GTK 3

# The theme Lux's stands on, as Fedora installs it (adw-gtk3-theme).
ADW_GTK3 = "/usr/share/themes/adw-gtk3-dark/gtk-3.0/gtk.css"
# Brave and other Chromium browsers: the strip behind the tabs, and the current tab
# with the toolbar.
TAB_STRIP = "#000000"
CURRENT_TAB = "#303030"
# The file window's width in px. GTK 3 takes 60 times its font size, in px and
# rounded, and three quarters of that as the height. Files' is 890x550.
FILE_WINDOW_WIDTH = 900


def gtk3_colors(colors, accent):
    """adw-gtk3's named colors, which are libadwaita's, from the palette. It mixes
    text colors with backgrounds, and Qt and Brave read them: so they're given as
    the opaque color they show."""
    values = {}
    for key, color in colors.items():
        if key.endswith("_fg"):
            under = colors.get(key[:-2] + "bg", colors["window_bg"])
            color = flatten(color, flatten(under, colors["window_bg"]))
        values[key] = rgba(color, 1) if color[3] < 1 else to_hex(color)
    for name in STATUS_COLORS:
        key = f"{name}_bg"
        if key in colors:
            values[key] = pastel(to_hex(colors[key]))
    values["accent_bg"] = pastel(accent)
    values["accent_fg"] = ACCENT_FG
    return "\n".join(f"@define-color {key}_color {value};" for key, value in values.items())


def gtk3_css(window, colors, accent):
    """A GTK 3 theme: adw-gtk3 with the palette, the accent color and the sizes
    that differ from libadwaita's most. lux-bridge puts it in place."""
    height = window["titlebar_height"]
    radius = window["radius"]
    box, circle = button_geometry(height)
    margin = (height - box) // 2
    # Buttons have 24px inside, and a border of 1px.
    padding = (box - 24 - 2) // 2
    font = (FILE_WINDOW_WIDTH / 60 - 0.5) * 72 / 96
    return f"""\
/* Generated by theme/generate.py from theme/palette.toml. Do not edit. */
@import url("{ADW_GTK3}");

{gtk3_colors(colors, accent)}

/* Header bars and their buttons, as in gtk-4.0/gtk.css. */
headerbar:not(.default-decoration) {{
  min-height: {height}px;
}}

headerbar:not(.default-decoration) button:not(.titlebutton) {{
  margin-top: {margin}px;
  margin-bottom: {margin}px;
  padding-top: {padding}px;
  padding-bottom: {padding}px;
}}

headerbar:not(.default-decoration) entry {{
  min-height: {box - 2}px;
}}

/* GTK 3 has no line heights, and keeps room for a second line under each title. It
   measures that with a label that is in no header bar. */
label.subtitle {{
  margin-top: -2px;
}}

headerbar:not(.default-decoration) button.titlebutton {{
  min-width: {circle}px;
  min-height: {circle}px;
}}

/* Brave's tabs: a black strip, and on it the current tab, lighter. Chromium gives the
   current tab and the toolbar one color, the window's, so the toolbar has it too. Only
   Chromium asks for parts with these classes: GTK's own never have them. */
headerbar.header-bar,
headerbar.header-bar:backdrop {{
  background: {TAB_STRIP};
}}

window.background.chromium {{
  background-color: {CURRENT_TAB};
}}

/* Dialogs have round corners at the bottom too. */
dialog.csd:not(.maximized):not(.tiled):not(.fullscreen) {{
  border-radius: 0 0 {radius}px {radius}px;
}}

dialog.csd:not(.maximized):not(.tiled):not(.fullscreen) > decoration {{
  border-radius: {radius}px;
}}

/* The file window: its size, which GTK takes from this font size, and its rows. */
filechooser {{
  font-size: {font:.3g}px;
}}

filechooser > * {{
  font-size: 1rem;
}}

filechooser treeview {{
  -GtkTreeView-vertical-separator: 10;
}}
"""


# ---------------------------------------------------------------- main

def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--palette", type=Path, default=HERE / "palette.toml")
    ap.add_argument("--out", type=Path, default=HERE / "build")
    args = ap.parse_args(argv)

    try:
        window, font, icons, accents, colors = load_palette(args.palette)
    except (PaletteError, tomllib.TOMLDecodeError, OSError) as e:
        print(f"{args.palette}: {e}", file=sys.stderr)
        return 1

    out = args.out
    try:
        ini = decoration_ini(window, font, colors)
        lock = gtklock_css(font, colors)
    except PaletteError as e:
        print(f"{args.palette}: {e}", file=sys.stderr)
        return 1
    write(out / "gtk-4.0" / "gtk.css", gtk_css(window, font, colors))
    write(out / "gtk-4.0" / "gtk-see-through.css", glass_css(colors))
    write(out / "gtk-4.0" / "gtk-solid.css", SOLID_CSS)
    write(out / "wayfire" / "lux-decoration.ini", ini)
    write(out / "vicinae" / "themes" / "lux.toml",
          vicinae_theme(colors, accents, DEFAULT_ACCENT))
    write(out / "gtklock" / "dark.css", lock)
    for accent, color in accents.items():
        write(out / "accents" / accent / "lux.toml", vicinae_theme(colors, accents, accent))
        write(out / "accents" / accent / "gtk3-dark.css", gtk3_css(window, colors, color))
    write(out / "gtklock" / "picture.css", gtklock_picture_css())
    for accent, color in accents.items():
        write(out / "accents" / accent / "lock.css", gtklock_accent_css(color))
        # As the user picked it: apps look for the nearest of the nine.
        write(out / "accents" / accent / "color", color + "\n")
    vicinae = VICINAE_SETTINGS | {"font": {"normal": {"family": font["sans"]}}}
    write(out / "vicinae" / "lux.json", json.dumps(vicinae, indent=2) + "\n")
    write(out / "gschema" / "22_lux-fonts.gschema.override", font_override(font))
    write(out / "gschema" / "23_lux-icons.gschema.override", icon_override(icons))
    write(out / "fontconfig" / "50-lux-fonts.conf", fontconfig_rule(font))
    print(f"wrote theme files to {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
