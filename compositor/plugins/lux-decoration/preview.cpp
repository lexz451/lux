// Composes a window the way lux-decoration draws it (shadow, title bar,
// title, buttons, a plain client area) into PNGs, focused and unfocused,
// light and dark, at scale 1 and 2:
//
//   lux-decoration-preview OUT_DIR
#include "draw.hpp"

#include <cmath>
#include <cstdio>
#include <string>

namespace
{
void paint(cairo_t *cr, cairo_surface_t *s, double x, double y, double w, double h)
{
    double sx, sy;
    cairo_surface_get_device_scale(s, &sx, &sy);
    double sw = cairo_image_surface_get_width(s) / sx;
    double sh = cairo_image_surface_get_height(s) / sy;
    cairo_save(cr);
    cairo_translate(cr, x, y);
    cairo_scale(cr, w / sw, h / sh);
    cairo_set_source_surface(cr, s, 0, 0);
    cairo_pattern_set_filter(cairo_get_source(cr), CAIRO_FILTER_BILINEAR);
    // Stretched one-pixel edges: repeat the edge pixel, as GL clamps.
    cairo_pattern_set_extend(cairo_get_source(cr), CAIRO_EXTEND_PAD);
    cairo_rectangle(cr, 0, 0, sw, sh);
    cairo_fill(cr);
    cairo_restore(cr);
}

void window(cairo_t *cr, const lux::style_t& style, bool active, double scale,
    double x0, double y0, double w, double h, lux::rgba client)
{
    auto s = lux::draw_shadow(style.radius, active, scale);
    double e = s.extent, k = s.corner, in = k - e;
    paint(cr, s.corners[0], x0 - e, y0 - e, k, k);
    paint(cr, s.corners[1], x0 + w - in, y0 - e, k, k);
    paint(cr, s.corners[2], x0 - e, y0 + h - in, k, k);
    paint(cr, s.corners[3], x0 + w - in, y0 + h - in, k, k);
    paint(cr, s.edges[0], x0 + in, y0 - e, w - 2 * in, e);
    paint(cr, s.edges[1], x0 + in, y0 + h, w - 2 * in, e);
    paint(cr, s.edges[2], x0 - e, y0 + in, e, h - 2 * in);
    paint(cr, s.edges[3], x0 + w, y0 + in, e, h - 2 * in);
    s.destroy();

    double t = style.titlebar_height, r = style.radius;
    auto bg  = active ? style.bg : style.backdrop;
    auto c1  = lux::draw_corner(style, active, false, scale);
    auto c2  = lux::draw_corner(style, active, true, scale);
    paint(cr, c1, x0, y0, r, r);
    paint(cr, c2, x0 + w - r, y0, r, r);
    cairo_surface_destroy(c1);
    cairo_surface_destroy(c2);
    cairo_set_source_rgba(cr, bg.r, bg.g, bg.b, bg.a);
    cairo_rectangle(cr, x0 + r, y0, w - 2 * r, r);
    cairo_rectangle(cr, x0, y0 + r, w, t - r);
    cairo_fill(cr);
    cairo_set_source_rgba(cr, client.r, client.g, client.b, client.a);
    cairo_rectangle(cr, x0, y0 + t, w, h - t);
    cairo_fill(cr);
    // Over the client area.
    cairo_set_source_rgba(cr, style.shade.r, style.shade.g, style.shade.b, style.shade.a);
    cairo_rectangle(cr, x0, y0 + t, w, 1);
    cairo_fill(cr);
    if (style.outline)
    {
        auto o1 = lux::draw_outline_corner(style, false, scale);
        auto o2 = lux::draw_outline_corner(style, true, scale);
        paint(cr, o1, x0, y0, r, r);
        paint(cr, o2, x0 + w - r, y0, r, r);
        cairo_surface_destroy(o1);
        cairo_surface_destroy(o2);
        auto c = lux::OUTLINE;
        cairo_set_source_rgba(cr, c.r, c.g, c.b, c.a);
        cairo_rectangle(cr, x0 + r, y0, w - 2 * r, 1);
        cairo_rectangle(cr, x0, y0 + r, 1, h - r);
        cairo_rectangle(cr, x0 + w - 1, y0 + r, 1, h - r);
        cairo_rectangle(cr, x0 + 1, y0 + h - 1, w - 2, 1);
        cairo_fill(cr);
    }

    auto bs = lux::button_size(style.titlebar_height);
    double bx = x0 + w - bs.side;
    lux::glyph_t glyphs[] = {lux::glyph_t::close, lux::glyph_t::maximize, lux::glyph_t::minimize};
    for (int i = 0; i < 3; i++)
    {
        bx -= bs.box;
        auto state = i == 0 ? lux::button_state_t::hover : lux::button_state_t::normal;
        auto b     = lux::draw_button(style, glyphs[i], state, active, scale);
        paint(cr, b, bx, y0 + (t - bs.box) / 2, bs.box, bs.box);
        cairo_surface_destroy(b);
        bx -= bs.spacing;
    }

    double side = x0 + w - bx;
    int width;
    bool truncated;
    auto title = lux::draw_title(style, "lexz@toolbx:~/Projects/lux", (int)(w - 2 * side - 24),
        active, scale, width, truncated);
    paint(cr, title, x0 + std::round((w - width) / 2), y0, width, t);
    cairo_surface_destroy(title);
}
}

int main(int argc, char **argv)
{
    if (argc != 2)
    {
        std::fprintf(stderr, "usage: %s OUT_DIR\n", argv[0]);
        return 2;
    }

    for (bool dark : {false, true})
    {
        lux::style_t style;
        lux::rgba desktop = {0.21, 0.52, 0.89, 1};
        lux::rgba client  = {0.14, 0.14, 0.14, 1};
        if (dark)
        {
            style.bg       = {0.18, 0.18, 0.196, 1};
            style.backdrop = {0.133, 0.133, 0.149, 1};
            style.fg = {1, 1, 1, 1};
            style.shade = {0, 0, 0.024, 0.36};
            style.outline = true;
        }

        for (double scale : {1.0, 2.0})
        {
            double W = 1100, H = 300;
            auto surface = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, W * scale, H * scale);
            cairo_surface_set_device_scale(surface, scale, scale);
            auto cr = cairo_create(surface);
            cairo_set_source_rgba(cr, desktop.r, desktop.g, desktop.b, 1);
            cairo_paint(cr);
            window(cr, style, true, scale, 40, 40, 480, 200, client);
            window(cr, style, false, scale, 580, 40, 480, 200, client);
            cairo_destroy(cr);
            auto path = std::string(argv[1]) + "/" + (dark ? "dark" : "light") + "@" +
                std::to_string((int)scale) + "x.png";
            cairo_surface_write_to_png(surface, path.c_str());
            cairo_surface_destroy(surface);
            std::printf("%s\n", path.c_str());
        }
    }

    return 0;
}
