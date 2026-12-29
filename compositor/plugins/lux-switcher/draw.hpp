// What lux-switcher draws itself, in Cairo and Pango only (no Wayfire types), so it can be
// tested on its own. Each function returns an ARGB32 surface that the caller owns, drawn at
// a scale; sizes in arguments are logical.
#pragma once

#include <cairo.h>
#include <cstdint>
#include <string>
#include <vector>

namespace lux
{
struct color_t
{
    double r = 0, g = 0, b = 0, a = 1;
};

// An app's icon: rows of size pixels, B, G, R, A, premultiplied.
struct icon_t
{
    int size = 0;
    std::vector<uint8_t> pixels;
};

// How far the panel's shadow reaches: libadwaita's for menus, as in shell/src/surface.rs.
constexpr int SHADOW = 17;

// A panel or the mark behind a card, as small as it can be: the four corners, each `corner`
// large, and between them a middle of MIDDLE that is stretched.
constexpr int MIDDLE = 4;
cairo_surface_t *draw_panel(double radius, color_t bg, color_t line, double scale);
cairo_surface_t *draw_mark(double radius, color_t color, double scale);

// Icon and name in the middle, and after it something paler. What doesn't fit gets an
// ellipsis. Both are one line, whatever is in them.
cairo_surface_t *draw_label(double width, double height, const icon_t *icon, const std::string& name,
    const std::string& more, color_t fg, const std::string& font, double scale);
}
