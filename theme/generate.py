#!/usr/bin/env python3
"""Generate Lux theme files from theme/palette.toml.

Outputs (under --out, default theme/build/):
  gtk-4.0/gtk.css            user stylesheet setting libadwaita CSS variables
                             and the header bar height
  wayfire/lux-decoration.ini the [lux-decoration] section of wayfire.ini: the
                             same header bar for windows the compositor
                             decorates (compositor/plugins/lux-decoration)

Python standard library only (tomllib needs Python 3.11+).
"""

import argparse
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
{block(variants["light"], 2)}
}}

@media (prefers-color-scheme: dark) {{
  :root {{
{block(variants["dark"], 4)}
  }}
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
{compact_buttons_css() if box == COMPACT_BUTTONS[0] else ""}"""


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
    except PaletteError as e:
        print(f"{args.palette}: {e}", file=sys.stderr)
        return 1
    write(out / "gtk-4.0" / "gtk.css", gtk_css(window, variants))
    write(out / "wayfire" / "lux-decoration.ini", ini)
    print(f"wrote theme files to {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
