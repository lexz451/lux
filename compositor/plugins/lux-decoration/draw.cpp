#include "draw.hpp"

#include <algorithm>
#include <cmath>
#include <vector>

#include <pango/pangocairo.h>

namespace lux
{
namespace
{
// Rounded as lux-decoration.cpp places the parts, so that each texture is
// drawn pixel for pixel, at fractional scales too.
cairo_surface_t *new_surface(double width, double height, double scale)
{
    auto surface = cairo_image_surface_create(CAIRO_FORMAT_ARGB32,
        std::max(1, (int)std::round(width * scale)),
        std::max(1, (int)std::round(height * scale)));
    cairo_surface_set_device_scale(surface, scale, scale);
    return surface;
}

void set_color(cairo_t *cr, rgba c, double opacity = 1.0)
{
    cairo_set_source_rgba(cr, c.r, c.g, c.b, c.a * opacity);
}

// The lines of the icon theme's window symbols (theme/icons/drawn/window-*.svg and
// x-small.svg), which header bars have: 24 units on 16px, 2.4 of them wide.
void draw_glyph(cairo_t *cr, glyph_t glyph)
{
    auto rounded = [cr] (double x, double y, double size, double r)
    {
        cairo_new_sub_path(cr);
        cairo_arc(cr, x + r, y + r, r, M_PI, 3 * M_PI / 2);
        cairo_arc(cr, x + size - r, y + r, r, 3 * M_PI / 2, 2 * M_PI);
        cairo_arc(cr, x + size - r, y + size - r, r, 0, M_PI / 2);
        cairo_arc(cr, x + r, y + size - r, r, M_PI / 2, M_PI);
        cairo_close_path(cr);
    };
    cairo_save(cr);
    cairo_scale(cr, 16.0 / 24, 16.0 / 24);
    cairo_set_line_width(cr, 2.4);
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);
    switch (glyph)
    {
      case glyph_t::close:
        cairo_move_to(cr, 7, 7);
        cairo_line_to(cr, 17, 17);
        cairo_move_to(cr, 17, 7);
        cairo_line_to(cr, 7, 17);
        break;

      case glyph_t::minimize:
        cairo_move_to(cr, 6.5, 12);
        cairo_line_to(cr, 17.5, 12);
        break;

      case glyph_t::maximize:
        rounded(6.5, 6.5, 11, 2);
        break;

      case glyph_t::restore:
        // A smaller one, and the edge of another behind it.
        rounded(6, 9.5, 8.5, 1.7);
        cairo_move_to(cr, 10, 6);
        cairo_line_to(cr, 16, 6);
        cairo_arc(cr, 16, 8, 2, 3 * M_PI / 2, 2 * M_PI);
        cairo_line_to(cr, 18, 14);
        break;
    }

    cairo_stroke(cr);
    cairo_restore(cr);
}

// --------------------------------------------------------------- shadow

struct layer_t
{
    double blur, spread, alpha;
};

// libadwaita's window.csd box-shadow (all offsets 0): two blurred layers and
// a 1px ring. Unfocused windows keep one, lighter, layer and the ring.
const std::vector<layer_t> ACTIVE_SHADOW = {{14, 5, 0.15}, {5, 2, 0.10}, {0, 1, 0.05}};
const std::vector<layer_t> BACKDROP_SHADOW = {{10, 5, 0.08}, {0, 1, 0.05}};
// The shadow's color, libadwaita's rgb(0 0 0).
constexpr double SHADOW_RGB[3] = {0, 0, 0};

// The window's outline: top corners rounded, bottom ones square, grown by
// spread (CSS grows the radius with it).
void window_path(cairo_t *cr, double x, double y, double w, double h,
    double radius, double spread)
{
    x -= spread;
    y -= spread;
    w += 2 * spread;
    h += 2 * spread;
    double r = radius > 0 ? radius + spread : 0;
    cairo_new_path(cr);
    cairo_move_to(cr, x, y + h);
    cairo_line_to(cr, x, y + r);
    if (r > 0)
    {
        cairo_arc(cr, x + r, y + r, r, M_PI, 3 * M_PI / 2);
        cairo_arc(cr, x + w - r, y + r, r, 3 * M_PI / 2, 2 * M_PI);
    } else
    {
        cairo_line_to(cr, x, y);
        cairo_line_to(cr, x + w, y);
    }

    cairo_line_to(cr, x + w, y + h);
    cairo_close_path(cr);
}

// Coverage of a path, as one float per pixel.
template<class Draw>
std::vector<float> coverage(int size, Draw draw)
{
    auto surface = cairo_image_surface_create(CAIRO_FORMAT_A8, size, size);
    auto cr = cairo_create(surface);
    draw(cr);
    cairo_fill(cr);
    cairo_destroy(cr);
    cairo_surface_flush(surface);

    std::vector<float> out(size * size);
    auto data   = cairo_image_surface_get_data(surface);
    int stride  = cairo_image_surface_get_stride(surface);
    for (int y = 0; y < size; y++)
    {
        for (int x = 0; x < size; x++)
        {
            out[y * size + x] = data[y * stride + x] / 255.0f;
        }
    }

    cairo_surface_destroy(surface);
    return out;
}

// One pass of a box blur, radius r, along rows (step 1) or columns.
void box_pass(std::vector<float>& v, int size, int r, bool rows)
{
    std::vector<float> line(size), out(size);
    float norm = 1.0f / (2 * r + 1);
    for (int i = 0; i < size; i++)
    {
        for (int j = 0; j < size; j++)
        {
            line[j] = rows ? v[i * size + j] : v[j * size + i];
        }

        float sum = 0;
        for (int j = -r; j <= r; j++)
        {
            sum += (j >= 0 && j < size) ? line[j] : 0;
        }

        for (int j = 0; j < size; j++)
        {
            out[j] = sum * norm;
            int add = j + r + 1, sub = j - r;
            sum += (add < size ? line[add] : 0) - (sub >= 0 ? line[sub] : 0);
        }

        for (int j = 0; j < size; j++)
        {
            (rows ? v[i * size + j] : v[j * size + i]) = out[j];
        }
    }
}

// A gaussian blur with CSS's sigma (blur / 2), as three box blurs.
void blur(std::vector<float>& v, int size, double css_blur)
{
    double sigma = css_blur / 2;
    if (sigma < 0.5)
    {
        return;
    }

    int r = std::max(1, (int)std::floor(std::sqrt(4 * sigma * sigma + 1) / 2));
    for (int pass = 0; pass < 3; pass++)
    {
        box_pass(v, size, r, true);
        box_pass(v, size, r, false);
    }
}

cairo_surface_t *crop(cairo_surface_t *src, int x, int y, int w, int h, double scale)
{
    auto out = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, w, h);
    auto cr  = cairo_create(out);
    cairo_set_source_surface(cr, src, -x, -y);
    cairo_set_operator(cr, CAIRO_OPERATOR_SOURCE);
    cairo_paint(cr);
    cairo_destroy(cr);
    cairo_surface_set_device_scale(out, scale, scale);
    return out;
}
}

button_size_t button_size(int titlebar_height)
{
    return titlebar_height >= 40 ? button_size_t{34, 24, 3, 6} : button_size_t{30, 22, 1, 5};
}

cairo_surface_t *draw_button(const style_t& style, glyph_t glyph,
    button_state_t state, bool active, double scale)
{
    auto size    = button_size(style.titlebar_height);
    auto surface = new_surface(size.box, size.box, scale);
    auto cr = cairo_create(surface);
    double opacity = active ? 1.0 : BACKDROP_OPACITY;

    double circle_alpha = state == button_state_t::pressed ? CIRCLE_PRESSED_ALPHA :
        state == button_state_t::hover ? CIRCLE_HOVER_ALPHA : CIRCLE_ALPHA;
    set_color(cr, style.fg, circle_alpha * opacity);
    cairo_arc(cr, size.box / 2.0, size.box / 2.0, size.circle / 2.0, 0, 2 * M_PI);
    cairo_fill(cr);

    double offset = (size.box - 16) / 2.0;
    cairo_translate(cr, offset, offset);
    set_color(cr, style.fg, opacity);
    draw_glyph(cr, glyph);

    cairo_destroy(cr);
    return surface;
}

cairo_surface_t *draw_title(const style_t& style, const std::string& text,
    int max_width, bool active, double scale, int& width, bool& truncated)
{
    // Measure on a scratch surface first: the result is as wide as the text.
    auto scratch = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, 1, 1);
    auto cr = cairo_create(scratch);
    auto layout = pango_cairo_create_layout(cr);
    auto font   = pango_font_description_from_string(style.font.c_str());
    pango_layout_set_font_description(layout, font);
    pango_font_description_free(font);
    pango_layout_set_text(layout, text.c_str(), -1);
    pango_layout_set_single_paragraph_mode(layout, true);
    pango_layout_set_ellipsize(layout, PANGO_ELLIPSIZE_END);
    pango_layout_set_width(layout, std::max(1, max_width) * PANGO_SCALE);

    PangoRectangle logical;
    pango_layout_get_pixel_extents(layout, nullptr, &logical);
    truncated = pango_layout_is_ellipsized(layout);
    width     = std::min(std::max(1, logical.width), std::max(1, max_width));

    auto surface = new_surface(width, style.titlebar_height, scale);
    auto out     = cairo_create(surface);
    pango_cairo_update_context(out, pango_layout_get_context(layout));
    pango_layout_context_changed(layout);
    set_color(out, style.fg, active ? 1.0 : BACKDROP_OPACITY);
    cairo_move_to(out, -logical.x, (style.titlebar_height - logical.height) / 2.0);
    pango_cairo_show_layout(out, layout);

    cairo_destroy(out);
    g_object_unref(layout);
    cairo_destroy(cr);
    cairo_surface_destroy(scratch);
    return surface;
}

cairo_surface_t *draw_corner(const style_t& style, bool active, bool right,
    double scale)
{
    auto surface = new_surface(style.radius, style.radius, scale);
    // As large as the picture: one ending within a pixel leaves a faint seam.
    double r = cairo_image_surface_get_width(surface) / scale;
    auto cr = cairo_create(surface);
    set_color(cr, active ? style.bg : style.backdrop);
    cairo_move_to(cr, right ? 0 : r, r);
    cairo_arc(cr, right ? 0 : r, r, r, right ? 3 * M_PI / 2 : M_PI, right ? 2 * M_PI : 3 * M_PI / 2);
    cairo_close_path(cr);
    cairo_fill(cr);
    cairo_destroy(cr);
    return surface;
}

cairo_surface_t *draw_outline_corner(const style_t& style, bool right, double scale)
{
    auto surface = new_surface(style.radius, style.radius, scale);
    double r     = cairo_image_surface_get_width(surface) / scale;
    // As wide as the straight parts, which are whole pixels.
    double line  = std::max(1.0, std::round(scale)) / scale;
    auto cr = cairo_create(surface);
    set_color(cr, OUTLINE);
    cairo_set_line_width(cr, line);
    cairo_arc(cr, right ? 0 : r, r, r - line / 2, right ? 3 * M_PI / 2 : M_PI,
        right ? 2 * M_PI : 3 * M_PI / 2);
    cairo_stroke(cr);
    cairo_destroy(cr);
    return surface;
}

void shadow_t::destroy()
{
    for (auto& s : corners)
    {
        if (s)
        {
            cairo_surface_destroy(s);
        }

        s = nullptr;
    }

    for (auto& s : edges)
    {
        if (s)
        {
            cairo_surface_destroy(s);
        }

        s = nullptr;
    }
}

shadow_t draw_shadow(int radius, bool active, double scale)
{
    // Draw a small window (just big enough for both rounded corners and one
    // pixel between them) with its shadow, then cut it into nine parts.
    // In pixels: e reaches out of the window, c into it, k = e + c.
    int e = (int)std::ceil(SHADOW_EXTENT * scale);
    // The corner parts reach into the window until the blur has settled
    // (spread plus three box blurs past the rounded corner), or the seams
    // where they meet the edges show.
    int c = (int)std::ceil((radius + 2 * SHADOW_EXTENT + 8) * scale);
    int k = e + c;
    int window = 2 * c + 1;
    int size   = window + 2 * e;

    std::vector<float> alpha(size * size, 0.0f);
    for (auto& layer : active ? ACTIVE_SHADOW : BACKDROP_SHADOW)
    {
        auto v = coverage(size, [&] (cairo_t *cr)
        {
            window_path(cr, e, e, window, window, radius * scale, layer.spread * scale);
        });
        blur(v, size, layer.blur * scale);
        for (int i = 0; i < size * size; i++)
        {
            float a = v[i] * layer.alpha;
            alpha[i] = a + alpha[i] * (1 - a);
        }
    }

    // No shadow under the window itself: it may be translucent.
    auto inside = coverage(size, [&] (cairo_t *cr)
    {
        window_path(cr, e, e, window, window, radius * scale, 0);
    });

    auto full = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, size, size);
    cairo_surface_flush(full);
    auto data  = cairo_image_surface_get_data(full);
    int stride = cairo_image_surface_get_stride(full);
    for (int y = 0; y < size; y++)
    {
        auto row = (uint32_t*)(data + y * stride);
        for (int x = 0; x < size; x++)
        {
            float a = alpha[y * size + x] * (1 - inside[y * size + x]);
            auto ch = [a] (double v) { return (uint32_t)std::lround(v * a * 255); };
            row[x] = (ch(1) << 24) | (ch(SHADOW_RGB[0]) << 16) | (ch(SHADOW_RGB[1]) << 8) | ch(SHADOW_RGB[2]);
        }
    }

    cairo_surface_mark_dirty(full);

    shadow_t out;
    out.extent = e / scale;
    out.corner = k / scale;
    out.corners[0] = crop(full, 0, 0, k, k, scale);
    out.corners[1] = crop(full, size - k, 0, k, k, scale);
    out.corners[2] = crop(full, 0, size - k, k, k, scale);
    out.corners[3] = crop(full, size - k, size - k, k, k, scale);
    out.edges[0]   = crop(full, k, 0, 1, e, scale);
    out.edges[1]   = crop(full, k, size - e, 1, e, scale);
    out.edges[2]   = crop(full, 0, k, e, 1, scale);
    out.edges[3]   = crop(full, size - e, k, e, 1, scale);
    cairo_surface_destroy(full);
    return out;
}
}
