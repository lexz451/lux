#include "draw.hpp"

#include <algorithm>
#include <cmath>

#include <pango/pangocairo.h>

namespace lux
{
namespace
{
constexpr double ICON = 20, ICON_GAP = 6, MORE_GAP = 6;
// .lux-dim in shell/src/surface.rs.
constexpr double PALER = 0.75;

cairo_surface_t *new_surface(double width, double height, double scale)
{
    auto surface = cairo_image_surface_create(CAIRO_FORMAT_ARGB32,
        std::max(1, (int)std::round(width * scale)), std::max(1, (int)std::round(height * scale)));
    cairo_surface_set_device_scale(surface, scale, scale);
    return surface;
}

void set_color(cairo_t *cr, color_t c, double opacity = 1)
{
    cairo_set_source_rgba(cr, c.r, c.g, c.b, c.a * opacity);
}

void rounded(cairo_t *cr, double x, double y, double w, double h, double r)
{
    cairo_new_sub_path(cr);
    cairo_arc(cr, x + w - r, y + r, r, -M_PI / 2, 0);
    cairo_arc(cr, x + w - r, y + h - r, r, 0, M_PI / 2);
    cairo_arc(cr, x + r, y + h - r, r, M_PI / 2, M_PI);
    cairo_arc(cr, x + r, y + r, r, M_PI, 3 * M_PI / 2);
    cairo_close_path(cr);
}

PangoLayout *new_text(cairo_t *cr, const std::string& text, const std::string& font)
{
    auto layout = pango_cairo_create_layout(cr);
    auto description = pango_font_description_from_string(font.c_str());
    pango_layout_set_font_description(layout, description);
    pango_font_description_free(description);
    pango_layout_set_single_paragraph_mode(layout, true);
    pango_layout_set_ellipsize(layout, PANGO_ELLIPSIZE_END);
    // Programs may send titles that aren't UTF-8.
    auto valid = g_utf8_make_valid(text.c_str(), text.size());
    pango_layout_set_text(layout, valid, -1);
    g_free(valid);
    return layout;
}

int width_of(PangoLayout *layout)
{
    int width = 0;
    pango_layout_get_pixel_size(layout, &width, nullptr);
    return width;
}

void show(cairo_t *cr, PangoLayout *layout, double x, double height)
{
    int text_height = 0;
    pango_layout_get_pixel_size(layout, nullptr, &text_height);
    cairo_move_to(cr, x, std::round((height - text_height) / 2));
    pango_cairo_show_layout(cr, layout);
}
}

cairo_surface_t *draw_panel(double radius, color_t bg, color_t line, double scale)
{
    const double inner = 2 * radius + MIDDLE, size = inner + 2 * SHADOW;
    auto surface = new_surface(size, size, scale);
    auto cr = cairo_create(surface);

    // Only around the panel: it may be see-through. Many faint ones on top of each other
    // for the two blurred ones of CSS.
    cairo_save(cr);
    cairo_set_fill_rule(cr, CAIRO_FILL_RULE_EVEN_ODD);
    cairo_rectangle(cr, 0, 0, size, size);
    rounded(cr, SHADOW, SHADOW, inner, inner, radius);
    cairo_clip(cr);
    cairo_set_fill_rule(cr, CAIRO_FILL_RULE_WINDING);
    for (int spread = 1; spread <= SHADOW - 2; spread++)
    {
        const double alpha = spread <= 6 ? 0.018 : 0.006;
        cairo_set_source_rgba(cr, 0, 0, 0, alpha);
        rounded(cr, SHADOW - spread, SHADOW - spread + 1, inner + 2 * spread, inner + 2 * spread, radius + spread);
        cairo_fill(cr);
    }

    cairo_restore(cr);

    set_color(cr, bg);
    rounded(cr, SHADOW, SHADOW, inner, inner, radius);
    cairo_fill(cr);
    set_color(cr, line);
    cairo_set_line_width(cr, 1);
    rounded(cr, SHADOW + 0.5, SHADOW + 0.5, inner - 1, inner - 1, radius - 0.5);
    cairo_stroke(cr);
    cairo_destroy(cr);
    return surface;
}

cairo_surface_t *draw_mark(double radius, color_t color, double scale)
{
    const double size = 2 * radius + MIDDLE;
    auto surface = new_surface(size, size, scale);
    auto cr = cairo_create(surface);
    set_color(cr, color);
    rounded(cr, 0, 0, size, size, radius);
    cairo_fill(cr);
    cairo_destroy(cr);
    return surface;
}

cairo_surface_t *draw_label(double width, double height, const icon_t *icon, const std::string& name,
    const std::string& more, color_t fg, const std::string& font, double scale)
{
    auto surface = new_surface(width, height, scale);
    auto cr   = cairo_create(surface);
    auto text = new_text(cr, name, font);
    PangoLayout *extra = more.empty() ? nullptr : new_text(cr, more, font);

    const bool has_icon = icon && (icon->size > 0) &&
        (icon->pixels.size() == size_t(icon->size) * icon->size * 4);
    const double before = has_icon ? ICON + ICON_GAP : 0;
    double after = extra ? width_of(extra) + MORE_GAP : 0;
    if (before + after > width * 0.8)
    {
        // Too narrow for both: the name counts more.
        after = 0;
    }

    const double room = std::max(1.0, width - before - after);
    double used = width_of(text);
    if (used > room)
    {
        pango_layout_set_width(text, int(room * PANGO_SCALE));
        used = std::min<double>(room, width_of(text));
    }

    double x = std::max(0.0, std::round((width - before - used - after) / 2));
    if (has_icon)
    {
        auto picture = cairo_image_surface_create_for_data(const_cast<uint8_t*>(icon->pixels.data()),
            CAIRO_FORMAT_ARGB32, icon->size, icon->size, icon->size * 4);
        cairo_save(cr);
        cairo_translate(cr, x, std::round((height - ICON) / 2));
        cairo_scale(cr, ICON / icon->size, ICON / icon->size);
        cairo_set_source_surface(cr, picture, 0, 0);
        cairo_pattern_set_filter(cairo_get_source(cr), CAIRO_FILTER_BEST);
        cairo_paint(cr);
        cairo_restore(cr);
        cairo_surface_destroy(picture);
        x += before;
    }

    set_color(cr, fg);
    show(cr, text, x, height);
    if (after > 0)
    {
        set_color(cr, fg, PALER);
        show(cr, extra, x + used + MORE_GAP, height);
    }

    if (extra)
    {
        g_object_unref(extra);
    }

    g_object_unref(text);
    cairo_destroy(cr);
    return surface;
}
}
