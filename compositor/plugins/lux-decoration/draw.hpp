// Drawing for lux-decoration: libadwaita's header bar look, in Cairo and
// Pango only (no Wayfire types), so it can be tested and previewed on its own.
//
// Every function draws at a scale (1 on a normal screen, 2 on HiDPI) and
// returns an ARGB32 surface the caller owns; sizes in arguments are logical.
#pragma once

#include <cairo.h>
#include <string>

namespace lux
{
struct rgba
{
    double r = 0, g = 0, b = 0, a = 1;
};

// Colors and sizes from theme/palette.toml, through the plugin's options.
struct style_t
{
    int titlebar_height = 38;
    int radius = 15;
    std::string font    = "Adwaita Sans Bold 11";
    rgba bg       = {1, 1, 1, 1};
    rgba backdrop = {0.98, 0.98, 0.984, 1};
    rgba fg = {0, 0, 0.024, 0.8};
    rgba shade = {0, 0, 0.024, 0.12};
    bool outline = false; // dark style
};

// libadwaita's header bar geometry (src/stylesheet/widgets/_header-bar.scss
// and _window.scss), with the header bar rules in theme/generate.py's gtk.css.
constexpr double CIRCLE_ALPHA = 0.10;  // window control circle: currentColor 10%
constexpr double CIRCLE_HOVER_ALPHA   = 0.15;
constexpr double CIRCLE_PRESSED_ALPHA = 0.30;
constexpr double BACKDROP_OPACITY     = 0.5; // title and buttons of unfocused windows
// How far the window shadow reaches out of the window: its widest layer's
// spread + blur.
constexpr int SHADOW_EXTENT = 19;
// The light line just inside a window's edge, in dark style only.
constexpr rgba OUTLINE = {1, 1, 1, 0.07};

struct button_size_t
{
    int box;     // the button, square
    int circle;  // the circle drawn in it
    int spacing; // to the next button
    int side;    // from the window's edge to the first one
};

// Header bars 40px and taller have libadwaita's regular 34px buttons with a
// 24px circle; thinner ones the compact 30px buttons with a 22px circle.
button_size_t button_size(int titlebar_height);

enum class glyph_t { minimize, maximize, restore, close };
enum class button_state_t { normal, hover, pressed };

// A window control: circle and symbolic icon, box x box.
cairo_surface_t *draw_button(const style_t& style, glyph_t glyph,
    button_state_t state, bool active, double scale);

// The title, ellipsized to max_width, as wide as the text and as tall as the
// title bar. Sets width to the logical width used and truncated to whether
// the text didn't fit.
cairo_surface_t *draw_title(const style_t& style, const std::string& text,
    int max_width, bool active, double scale, int& width, bool& truncated);

// A rounded top corner of the title bar, radius x radius, in the background
// color. right picks the top-right corner instead of the top-left one.
cairo_surface_t *draw_corner(const style_t& style, bool active, bool right,
    double scale);

// The outline in a rounded top corner, radius x radius.
cairo_surface_t *draw_outline_corner(const style_t& style, bool right, double scale);

// libadwaita's window shadow around a window with rounded top corners, cut
// into nine-patch parts so any window size can use it: four corners and four
// edges one pixel long, stretched along the window's sides.
struct shadow_t
{
    // Top-left, top-right, bottom-left, bottom-right; corner x corner.
    cairo_surface_t *corners[4] = {};
    // Top and bottom: 1 x extent; left and right: extent x 1.
    cairo_surface_t *edges[4] = {};
    // Logical sizes: how far the shadow reaches out of the window, and the
    // size of a corner part (it also reaches into the window by
    // corner - extent).
    double extent = 0;
    double corner = 0;

    void destroy();
};

shadow_t draw_shadow(int radius, bool active, double scale);
}
