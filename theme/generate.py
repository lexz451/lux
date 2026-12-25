#!/usr/bin/env python3
"""Generate Lux theme files from theme/palette.toml.

Outputs (under --out, default theme/build/):
  gtk-4.0/gtk.css            user stylesheet setting libadwaita CSS variables
                             and the header bar height
  wayfire/lux-decoration.ini the [lux-decoration] section of wayfire.ini: the
                             same header bar for windows the compositor
                             decorates (compositor/plugins/lux-decoration)
  vicinae/themes/lux-light.toml, lux-dark.toml
                             Vicinae (the launcher) themes from the palette
  vicinae/lux.json           Vicinae settings: Lux's themes, no tray icon,
                             no usage statistics;
                             imported by the user's settings.json
  gtklock/light.css, dark.css, picture.css
                             the lock screen's styles (session/lux-lock)
  accents/<name>/            what each accent color changes outside libadwaita:
                             the two Vicinae themes, the two GTK 3 themes and
                             the lock screen's colors, capped as in gtk.css,
                             and the color itself

Python standard library only (tomllib needs Python 3.11+).
"""

import argparse
import json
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
# it only caps the lightness. lux-bridge and the lock screen need the same
# values (accents/). Text on them is white.
ACCENTS = {
    "blue": "#3584e4",
    "teal": "#2190a4",
    "green": "#3a944a",
    "yellow": "#c88800",
    "orange": "#ed5b00",
    "red": "#e62d42",
    "pink": "#d56199",
    "purple": "#9141ac",
    "slate": "#6f8396",
}
DEFAULT_ACCENT = "blue"  # the setting's own default
ACCENT_FG = "#ffffff"
# The highest lightness (Oklab) an accent keeps where white text is on it: that
# text then has a contrast of 4.5 or more with all nine.
ACCENT_LIGHTNESS = 0.55
# Opacity of secondary text (--dim-opacity). libadwaita's is 0.55, a contrast of
# 3.2 in light style, where 0.75 gives 5.7. Dark style and high contrast keep
# libadwaita's values.
DIM_OPACITY = {"light": 0.75, "dark": 0.55, "contrast": 0.90}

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
    "shade", "scrollbar_outline",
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


def to_hex(c):
    """Opaque hex, or #rrggbbaa when translucent (CSS accepts both)."""
    s = "#{:02x}{:02x}{:02x}".format(*c[:3])
    if c[3] < 1.0:
        s += "{:02x}".format(round(c[3] * 255))
    return s


def capped_accent(color):
    """An accent color as gtk.css caps it: what CSS's
    oklab(from color min(l, ACCENT_LIGHTNESS) a b) shows."""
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
    lightness = min(0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s, ACCENT_LIGHTNESS)
    a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s
    b = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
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

    variants = {}
    for name in ("light", "dark"):
        section = data.get(name)
        if not isinstance(section, dict):
            raise PaletteError(f"missing [{name}] section")
        unknown = set(section) - KNOWN_COLORS
        if unknown:
            raise PaletteError(f"[{name}] unknown color keys: {', '.join(sorted(unknown))}")
        variants[name] = {k: parse_hex(v, f"[{name}] {k}") for k, v in section.items()}

    extra = set(data) - {"window", "light", "dark"}
    if extra:
        raise PaletteError(f"unknown sections: {', '.join(sorted(extra))}")

    return window, variants


# ---------------------------------------------------------------- geometry

def button_geometry(height):
    """(button box, window control circle) for a header bar of this height."""
    return REGULAR_BUTTONS if height >= COMPACT_BELOW else COMPACT_BUTTONS


# ---------------------------------------------------------------- gtk.css

def css_var(key):
    return "--" + key.replace("_", "-") + "-color"


def compact_buttons_css():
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

headerbar entry,
headerbar spinbutton {
  min-height: 30px;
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
"""


def widgets_css():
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
"""


def gtk_css(window, variants):
    def block(colors, indent):
        pad = " " * indent
        lines = [f"{pad}{css_var(k)}: {to_hex(v)};" for k, v in colors.items()]
        return "\n".join(lines)

    height = window["titlebar_height"]
    box, _ = button_geometry(height)
    padding = (height - box) // 2
    collapsed_height = height - 2 * COLLAPSE_PADDING
    collapsed_padding = padding - COLLAPSE_PADDING

    return f"""\
/* Generated by theme/generate.py from theme/palette.toml. Do not edit. */
/* Needs libadwaita 1.6+ (CSS variables) and GTK 4.16+ (prefers-color-scheme). */

:root {{
  --window-radius: {window["radius"]}px;
  /* The user's accent color, dark enough for white text. */
  --accent-bg-color: oklab(from @accent_bg_color min(l, {ACCENT_LIGHTNESS}) a b);
  --dim-opacity: {DIM_OPACITY["light"]:.0%};
{block(variants["light"], 2)}
}}

@media (prefers-color-scheme: dark) {{
  :root {{
    --dim-opacity: {DIM_OPACITY["dark"]:.0%};
{block(variants["dark"], 4)}
  }}
}}

/* libadwaita's own value, which the ones above would weaken. */
@media (prefers-contrast: more) {{
  :root {{
    --dim-opacity: {DIM_OPACITY["contrast"]:.0%};
  }}
}}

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
{compact_buttons_css() if box == COMPACT_BUTTONS[0] else ""}{widgets_css()}"""


# ---------------------------------------------------------------- wayfire

# Plugin option prefix -> palette color.
DECORATION_COLORS = {
    "bg": "headerbar_bg",
    "backdrop": "headerbar_backdrop",
    "fg": "headerbar_fg",
    "shade": "headerbar_shade",
}


def wayfire_color(c):
    """Wayfire's 'r g b a' form: '#' starts a comment in its config files."""
    return " ".join(f"{v / 255:.4g}" for v in c[:3]) + f" {c[3]:.4g}"


def decoration_ini(window, variants, color_scheme="light"):
    lines = [
        "# Generated by theme/generate.py from theme/palette.toml. Do not edit.",
        "[lux-decoration]",
        f"titlebar_height = {window['titlebar_height']}",
        f"radius = {window['radius']}",
        f"color_scheme = {color_scheme}",
    ]
    for name in ("light", "dark"):
        for option, key in DECORATION_COLORS.items():
            if key not in variants[name]:
                raise PaletteError(f"[{name}] {key}: needed for window title bars")
            lines.append(f"{name}_{option} = {wayfire_color(variants[name][key])}")
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------- vicinae

def flatten(fg, bg):
    """fg (with its alpha) over opaque bg: Vicinae takes Qt's #aarrggbb, so
    translucent palette colors are given as the opaque color they show."""
    a = fg[3]
    return tuple(round(f * a + b * (1 - a)) for f, b in zip(fg[:3], bg[:3])) + (1.0,)


def vicinae_theme(name, colors, accent):
    """A Vicinae theme on top of its bundled libadwaita one, with the accent
    color and the palette's colors where the palette has them, and the panes'
    lines and fills (shell/src/surface.rs). Text colors for errors and
    success stay libadwaita's: the palette only has their background
    colors."""
    bg = colors["window_bg"]

    def c(key, over=bg):
        return to_hex(flatten(colors[key], over))

    def tint(opacity):  # the text color over the window's: dim text, lines, fills
        fg = colors["window_fg"][:3]
        return to_hex(flatten(fg + (opacity,), bg))

    accent = capped_accent(accent)
    dim = tint(colors["window_fg"][3] * 0.75)
    line = tint({"light": 0.08, "dark": 0.10}[name])
    pretty = name.capitalize()
    return f"""\
# Generated by theme/generate.py from theme/palette.toml. Do not edit.
# Vicinae's libadwaita-{name} theme, with Lux's palette.

[meta]
name = "Lux {pretty}"
description = "Lux's palette ({name})"
variant = "{name}"
inherits = "libadwaita-{name}"

[colors.accents]
blue = "{accent}"
green = "{c("success_bg")}"
red = "{c("destructive_bg")}"
orange = "{c("warning_bg")}"
yellow = "{c("warning_bg")}"

[colors.core]
accent = "{accent}"
accent_foreground = "{ACCENT_FG}"
background = "{c("window_bg")}"
foreground = "{c("window_fg")}"
secondary_background = "{tint(0.07)}"
border = "{line}"

[colors.main_window]
border = "{line}"
footer = {{ background = "{tint(0.07)}" }}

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
selection = {{ background = "colors.core.accent", foreground = "{ACCENT_FG}" }}

[colors.list.item.hover]
secondary_foreground = "{dim}"

[colors.list.item.selection]
background = "{tint({"light": 0.08, "dark": 0.10}[name])}"
secondary_foreground = "{dim}"
"""


# Merged into Vicinae's settings through settings.json's "imports"; the
# user's own settings.json wins over it.
VICINAE_SETTINGS = {
    # The clock's format, 12 or 24 hours: lux-bridge writes it (bridge/clock.rs).
    "imports": ["~/.config/vicinae/lux-clock.json"],
    "theme": {
        "light": {"name": "lux-light"},
        "dark": {"name": "lux-dark"},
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
    # As the panes (shell/src/surface.rs): their font, corners and see-through
    # surface, which Wayfire blurs ([blur] in session/wayfire.ini).
    "font": {"normal": {"family": "Adwaita Sans"}},
    "launcher_window": {
        "opacity": 0.92,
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


def gtklock_css(colors):
    """The lock screen (gtklock, GTK3), for the layout in session/lock/lock.ui.
    Text on the wallpaper is white in both styles; the account and the password
    field stand on the shell's surface (shell/src/surface.rs), in the palette's
    colors. Text sizes are in rem, for Large Text. lux-lock adds the accent color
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
  box-shadow: inset 0 0 0 1px {rgba(solid_fg, 0.1)}, 0 1px 5px 1px rgba(0, 0, 0, 0.09),
    0 2px 14px 3px rgba(0, 0, 0, 0.05);
  color: {rgba(fg, 1)};"""
    return f"""\
/* Generated by theme/generate.py from theme/palette.toml. Do not edit. */

window {{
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

.lux-card {{
  {surface}
}}

#avatar {{
  min-width: 56px;
  min-height: 56px;
  border-radius: 50%;
  background-color: rgba(70, 70, 78, 0.75);
  background-size: cover;
  background-position: center;
  color: #ffffff;
}}

#user-label {{
  margin-top: 8px;
  font-size: 1.02rem;
  font-weight: 600;
}}

.lux-card #user-label {{
  color: {rgba(fg, 1)};
  font-weight: 700;
  text-shadow: none;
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
  outline: 2px solid @accent_bg;
  outline-offset: -2px;
}}

/* A line under the field is always there, so that nothing moves. */
#said {{
  min-height: 20px;
  margin-top: 8px;
}}

#error-label,
#warning-label,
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
    return f"@define-color accent_bg {capped_accent(accent)};\n@define-color accent_fg {ACCENT_FG};\n"


# ---------------------------------------------------------------- GTK 3

# The theme Lux's stands on, as Fedora installs it (adw-gtk3-theme).
ADW_GTK3 = {
    "light": "/usr/share/themes/adw-gtk3/gtk-3.0/gtk.css",
    "dark": "/usr/share/themes/adw-gtk3-dark/gtk-3.0/gtk.css",
}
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
    values["accent_bg"] = capped_accent(accent)
    values["accent_fg"] = ACCENT_FG
    return "\n".join(f"@define-color {key}_color {value};" for key, value in values.items())


def gtk3_css(name, window, colors, accent):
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
@import url("{ADW_GTK3[name]}");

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

headerbar:not(.default-decoration) button.titlebutton {{
  min-width: {circle}px;
  min-height: {circle}px;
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
        window, variants = load_palette(args.palette)
    except (PaletteError, tomllib.TOMLDecodeError, OSError) as e:
        print(f"{args.palette}: {e}", file=sys.stderr)
        return 1

    out = args.out
    try:
        ini = decoration_ini(window, variants)
        lock = {name: gtklock_css(variants[name]) for name in ("light", "dark")}
    except PaletteError as e:
        print(f"{args.palette}: {e}", file=sys.stderr)
        return 1
    write(out / "gtk-4.0" / "gtk.css", gtk_css(window, variants))
    write(out / "wayfire" / "lux-decoration.ini", ini)
    for name in ("light", "dark"):
        write(out / "vicinae" / "themes" / f"lux-{name}.toml",
              vicinae_theme(name, variants[name], ACCENTS[DEFAULT_ACCENT]))
        write(out / "gtklock" / f"{name}.css", lock[name])
        for accent, color in ACCENTS.items():
            write(out / "accents" / accent / f"lux-{name}.toml",
                  vicinae_theme(name, variants[name], color))
            write(out / "accents" / accent / f"gtk3-{name}.css",
                  gtk3_css(name, window, variants[name], color))
    write(out / "gtklock" / "picture.css", gtklock_picture_css())
    for accent, color in ACCENTS.items():
        write(out / "accents" / accent / "lock.css", gtklock_accent_css(color))
        # As the user picked it: apps look for the nearest of the nine.
        write(out / "accents" / accent / "color", color + "\n")
    write(out / "vicinae" / "lux.json", json.dumps(VICINAE_SETTINGS, indent=2) + "\n")
    print(f"wrote theme files to {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
