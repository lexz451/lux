// lux-decoration: title bars for windows that ask the compositor for one
// (server-side decorations), drawn to look like a libadwaita header bar:
// background, centered bold title, circular window controls, rounded top
// corners and libadwaita's window shadow. Colors and sizes come from
// theme/palette.toml through this plugin's options.
//
// Apps that draw their own title bars (all GTK and libadwaita apps) are left
// alone. Based on Wayfire's own decoration plugin (plugins/decor, MIT).
#include <map>
#include <memory>
#include <optional>
#include <sstream>
#include <tuple>
#include <vector>

#include <linux/input-event-codes.h>

#include <wayfire/core.hpp>
#include <wayfire/matcher.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/output.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/plugins/common/cairo-util.hpp>
#include <wayfire/scene-input.hpp>
#include <wayfire/scene-operations.hpp>
#include <wayfire/scene-render.hpp>
#include <wayfire/scene.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/toplevel-view.hpp>
#include <wayfire/toplevel.hpp>
#include <wayfire/txn/transaction-manager.hpp>
#include <wayfire/util.hpp>
#include <wayfire/window-manager.hpp>
#include <wayfire/workarea.hpp>

#include "draw.hpp"

namespace
{
// Invisible resize handles around the window, out of its edges, in px.
constexpr int RESIZE_MARGIN = 8;
// Two presses on the title bar within this many ms toggle maximize.
constexpr uint32_t DOUBLE_CLICK_MS = 400;
// libadwaita's .title padding on each side.
constexpr int TITLE_PADDING = 12;

wf::color_t premultiplied(lux::rgba c)
{
    return {c.r * c.a, c.g * c.a, c.b * c.a, c.a};
}

lux::rgba to_rgba(const wf::color_t& c)
{
    return {c.r, c.g, c.b, c.a};
}

// The style now in effect, and textures every window shares. Rebuilt when an
// option changes; `version` tells windows to drop what they drew before.
struct shared_t
{
    lux::style_t style;
    uint64_t version = 0;
    std::vector<std::string> left, right; // button names, from button_layout

    struct shadow_textures_t
    {
        wf::owned_texture_t corners[4], edges[4];
        double extent, corner;
    };

    std::map<std::tuple<bool, double>, shadow_textures_t> shadows;
    std::map<std::tuple<bool, bool, double>, wf::owned_texture_t> corners;
    std::map<std::tuple<bool, double>, wf::owned_texture_t> outline_corners;

    shadow_textures_t& shadow(bool active, double scale)
    {
        auto key = std::make_tuple(active, scale);
        auto it  = shadows.find(key);
        if (it == shadows.end())
        {
            auto parts = lux::draw_shadow(style.radius, active, scale);
            shadow_textures_t t;
            for (int i = 0; i < 4; i++)
            {
                t.corners[i] = wf::owned_texture_t{parts.corners[i]};
                t.edges[i]   = wf::owned_texture_t{parts.edges[i]};
            }

            t.extent = parts.extent;
            t.corner = parts.corner;
            parts.destroy();
            it = shadows.emplace(key, std::move(t)).first;
        }

        return it->second;
    }

    wf::owned_texture_t& corner(bool active, bool right, double scale)
    {
        auto key = std::make_tuple(active, right, scale);
        auto it  = corners.find(key);
        if (it == corners.end())
        {
            auto surface = lux::draw_corner(style, active, right, scale);
            it = corners.emplace(key, wf::owned_texture_t{surface}).first;
            cairo_surface_destroy(surface);
        }

        return it->second;
    }

    wf::owned_texture_t& outline_corner(bool right, double scale)
    {
        auto key = std::make_tuple(right, scale);
        auto it  = outline_corners.find(key);
        if (it == outline_corners.end())
        {
            auto surface = lux::draw_outline_corner(style, right, scale);
            it = outline_corners.emplace(key, wf::owned_texture_t{surface}).first;
            cairo_surface_destroy(surface);
        }

        return it->second;
    }
};

shared_t *shared = nullptr;

std::vector<std::string> split(const std::string& s, char sep)
{
    std::vector<std::string> out;
    std::stringstream stream(s);
    std::string item;
    while (std::getline(stream, item, sep))
    {
        out.push_back(item);
    }

    return out;
}

// Places a frame's parts (w x h, with a title bar of t) in the picture.
//
// The parts share one grid of pixels, or at fractional scales they'd miss or
// overlap each other by one: Wayfire rounds each by itself. It starts where
// Wayfire draws the app's surface (rounded down on the left and top, up on the
// right), whole pixels away from there.
struct grid_t
{
    const wf::scene::render_instruction_t& data;
    double w, h, t;
    double scale = data.target.scale;
    double left, right, top, bottom;

    grid_t(const wf::scene::render_instruction_t& data, double w, double h, double t) :
        data(data), w(w), h(h), t(t)
    {
        auto origin = data.target.geometry;
        const double epsilon = 1e-3;
        left   = std::floor(-origin.x * scale + epsilon);
        right  = std::ceil((w - origin.x) * scale - epsilon);
        top    = std::floor(-origin.y * scale + epsilon) - px(t);
        bottom = std::ceil((h - t - origin.y) * scale - epsilon);
        // Exactly as large as the surface when that's whole pixels.
        if (std::abs(w * scale - px(w)) < epsilon)
        {
            right = left + px(w);
        }

        if (std::abs((h - t) * scale - px(h - t)) < epsilon)
        {
            bottom = top + px(t) + px(h - t);
        }
    }

    double px(double length) const
    {
        return std::round(length * scale);
    }

    double x(double x) const
    {
        return x <= w / 2 ? left + px(x) : right - px(w - x);
    }

    double y(double y) const
    {
        return y <= std::max(t, h / 2) ? top + px(y) : bottom - px(h - y);
    }

    wf::geometry_t place(double x1, double y1, double x2, double y2) const
    {
        auto origin = data.target.geometry;
        return {x1 / scale + origin.x, y1 / scale + origin.y, (x2 - x1) / scale, (y2 - y1) / scale};
    }

    void rect(lux::rgba c, double rx, double ry, double rw, double rh) const
    {
        // A small picture of the window has no pixel for a thin line, and wlroots takes an
        // empty box for all of the picture.
        const auto box = place(x(rx), y(ry), x(rx + rw), y(ry + rh));
        if ((box.width > 0) && (box.height > 0))
        {
            data.pass->add_rect(premultiplied(c), data.target, box, data.damage);
        }
    }

    void tex(const wf::owned_texture_t& texture, double tx, double ty, double tw, double th) const
    {
        const auto box = place(x(tx), y(ty), x(tx + tw), y(ty + th));
        if (texture.get_texture() && (box.width > 0) && (box.height > 0))
        {
            data.pass->add_texture(texture.get_texture(), data.target, box, data.damage);
        }
    }
};

struct button_t
{
    lux::glyph_t glyph;
    wf::geometry_t box; // in frame coordinates
    lux::button_state_t state = lux::button_state_t::normal;
    wf::owned_texture_t texture;
    std::tuple<lux::button_state_t, bool, double, uint64_t> drawn{};
};
}

// The title bar and shadow of one window, a node in the scene graph behind
// the window's surface. Its coordinates are the surface's: the frame (title
// bar plus surface) starts at (0, -titlebar height).
class lux_decoration_node_t : public wf::scene::node_t, public wf::pointer_interaction_t,
    public wf::touch_interaction_t
{
    std::weak_ptr<wf::toplevel_view_interface_t> view_ref;
    wf::dimensions_t size{0, 0}; // the frame
    bool shadowed = false;       // shadow and rounded corners: not tiled
    bool fullscreen = false;
    bool has_minimize = true;
    bool resizable    = true; // one of a fixed size has no maximize button
    std::vector<button_t> buttons;

    struct
    {
        wf::owned_texture_t texture;
        std::string text;
        int width = 0, max_width = 0;
        bool truncated = false, active = false;
        double scale = 0;
        uint64_t version = 0;
    } title;

    // Input state
    std::optional<wf::pointf_t> pointer; // frame coordinates
    int pressed_button = -1;
    bool move_armed     = false;
    bool double_click   = false;
    uint32_t last_title_press = 0;

    wf::signal::connection_t<wf::view_title_changed_signal> on_title_changed =
        [=] (wf::view_title_changed_signal*)
    {
        damage_title();
    };

    int titlebar() const
    {
        return fullscreen ? 0 : shared->style.titlebar_height;
    }

    wf::pointf_t offset() const
    {
        return {0.0, (double)-titlebar()};
    }

    void damage_all()
    {
        wf::scene::damage_node(shared_from_this(), get_bounding_box());
    }

    // Only where the title is drawn, which a terminal may change many times a second.
    void damage_title()
    {
        auto view = view_ref.lock();
        const int width = title_space();
        if (!view || (width <= 0) || (title.texture.get_texture() && (view->get_title() == title.text)))
        {
            return;
        }

        // One pixel more on each side: it's placed on whole pixels of the screen.
        damage_frame_rect({(size.width - width) / 2.0 - 1, 0, width + 2.0, (double)titlebar()});
    }

    void damage_frame_rect(wf::geometry_t g)
    {
        wf::scene::damage_node(shared_from_this(), g + offset());
    }

    bool is_active()
    {
        auto view = view_ref.lock();
        return view && view->activated;
    }

    void layout_buttons()
    {
        buttons.clear();
        if (fullscreen)
        {
            return;
        }

        int t = titlebar();
        auto bs = lux::button_size(t);
        double y = (t - bs.box) / 2;
        auto glyph_of = [this] (const std::string& name) -> std::optional<lux::glyph_t>
        {
            if (name == "close")
            {
                return lux::glyph_t::close;
            }

            if ((name == "maximize") && resizable)
            {
                return shadowed ? lux::glyph_t::maximize : lux::glyph_t::restore;
            }

            if ((name == "minimize") && has_minimize)
            {
                return lux::glyph_t::minimize;
            }

            return {};
        };

        double x = bs.side;
        for (auto& name : shared->left)
        {
            if (auto g = glyph_of(name))
            {
                buttons.push_back({*g, {x, y, (double)bs.box, (double)bs.box}});
                x += bs.box + bs.spacing;
            }
        }

        x = size.width - bs.side;
        for (auto it = shared->right.rbegin(); it != shared->right.rend(); ++it)
        {
            if (auto g = glyph_of(*it))
            {
                x -= bs.box;
                buttons.push_back({*g, {x, y, (double)bs.box, (double)bs.box}});
                x -= bs.spacing;
            }
        }
    }

    // Space the buttons take on the wider side, so the title stays centered.
    double side_width() const
    {
        double left = 0, right = 0;
        for (auto& b : buttons)
        {
            if (b.box.x < size.width / 2.0)
            {
                left = std::max(left, b.box.x + b.box.width);
            } else
            {
                right = std::max(right, size.width - b.box.x);
            }
        }

        return std::max({left, right, (double)lux::button_size(titlebar()).side});
    }

    // The most a title may take, centered on the bar.
    int title_space() const
    {
        return fullscreen ? 0 : std::max(0, (int)(size.width - 2 * side_width() - 2 * TITLE_PADDING));
    }

  public:
    lux_decoration_node_t(wayfire_toplevel_view view) : node_t(false)
    {
        view_ref = view->weak_from_this();
        view->connect(&on_title_changed);
        // Dialogs get no minimize button, like Wayfire's own decorations.
        has_minimize = !view->parent;
        read_state();
    }

    // Re-read the view's state (size, tiling, fullscreen) and re-layout,
    // damaging what it covered before and after.
    void update()
    {
        damage_all();
        read_state();
        damage_all();
    }

  private:
    // Not from the constructor's damage: shared_from_this() isn't ready yet.
    void read_state()
    {
        auto view = view_ref.lock();
        if (!view)
        {
            return;
        }

        auto& state = view->toplevel()->current();
        fullscreen = state.fullscreen;
        shadowed   = !fullscreen && !state.tiled_edges;
        size = wf::dimensions(view->get_geometry());
        resizable = can_resize(view);
        layout_buttons();
    }

    static bool can_resize(wayfire_toplevel_view view)
    {
        auto min = view->toplevel()->get_min_size(), max = view->toplevel()->get_max_size();
        return (max.width <= 0) || (max.height <= 0) || (min != max);
    }

  public:
    // ------------------------------------------------------------ render

    void render(const wf::scene::render_instruction_t& data)
    {
        if (fullscreen)
        {
            return;
        }

        auto& style = shared->style;
        bool active = is_active();
        double scale = data.target.scale;
        double w = size.width, h = size.height, t = titlebar();
        grid_t grid{data, w, h, t};
        auto rect = [&] (lux::rgba c, double x, double y, double rw, double rh)
        {
            grid.rect(c, x, y, rw, rh);
        };
        auto tex = [&] (const wf::owned_texture_t& t, double x, double y, double tw, double th)
        {
            grid.tex(t, x, y, tw, th);
        };
        // The same for the title and the buttons, which must keep their size
        // in pixels: from the left, or on the right half from the right.
        auto sharp = [&] (const wf::owned_texture_t& t, double x, double y, double tw, double th)
        {
            if (t.get_texture())
            {
                double x1 = x + tw / 2 <= w / 2 ? grid.x(x) : grid.x(x + tw) - grid.px(tw);
                data.pass->add_texture(t.get_texture(), data.target,
                    grid.place(x1, grid.y(y), x1 + grid.px(tw), grid.y(y) + grid.px(th)), data.damage);
            }
        };

        // Shadow, as nine parts around the frame (skipped for windows too
        // small for its corners).
        if (shadowed)
        {
            auto& s = shared->shadow(active, scale);
            double e = s.extent, k = s.corner, in = k - e;
            if ((w >= 2 * in) && (h >= 2 * in))
            {
                tex(s.corners[0], -e, -e, k, k);
                tex(s.corners[1], w - in, -e, k, k);
                tex(s.corners[2], -e, h - in, k, k);
                tex(s.corners[3], w - in, h - in, k, k);
                tex(s.edges[0], in, -e, w - 2 * in, e);
                tex(s.edges[1], in, h, w - 2 * in, e);
                tex(s.edges[2], -e, in, e, h - 2 * in);
                tex(s.edges[3], w, in, e, h - 2 * in);
            }
        }

        // Background, rounded at the top.
        auto bg = active ? style.bg : style.backdrop;
        double r = shadowed ? std::min<double>(style.radius, t - 1) : 0;
        if (r > 0)
        {
            tex(shared->corner(active, false, scale), 0, 0, r, r);
            tex(shared->corner(active, true, scale), w - r, 0, r, r);
            rect(bg, r, 0, w - 2 * r, r);
        }

        rect(bg, 0, r, w, t - r);

        // Title, centered on the bar.
        int max_width = title_space();
        update_title(max_width, active, scale);
        if (max_width > 0)
        {
            sharp(title.texture, std::round((w - title.width) / 2), 0, title.width, t);
        }

        for (auto& b : buttons)
        {
            auto key = std::make_tuple(b.state, active, scale, shared->version);
            if (!b.texture.get_texture() || (b.drawn != key))
            {
                auto surface = lux::draw_button(style, b.glyph, b.state, active, scale);
                b.texture = wf::owned_texture_t{surface};
                cairo_surface_destroy(surface);
                b.drawn = key;
            }

            sharp(b.texture, b.box.x, b.box.y, b.box.width, b.box.height);
        }
    }

    // Over the app's surface, as in a libadwaita window: the shade line under
    // the title bar and the light line around the window.
    void render_front(const wf::scene::render_instruction_t& data)
    {
        if (fullscreen)
        {
            return;
        }

        auto& style = shared->style;
        double w = size.width, h = size.height, t = titlebar();
        grid_t grid{data, w, h, t};
        grid.rect(style.shade, 0, t, w, 1);
        if (!shadowed)
        {
            return;
        }

        double r = std::min<double>(style.radius, t - 1);
        if (r > 0)
        {
            grid.tex(shared->outline_corner(false, grid.scale), 0, 0, r, r);
            grid.tex(shared->outline_corner(true, grid.scale), w - r, 0, r, r);
        }

        grid.rect(lux::OUTLINE, r, 0, w - 2 * r, 1);
        grid.rect(lux::OUTLINE, 0, r, 1, h - r);
        grid.rect(lux::OUTLINE, w - 1, r, 1, h - r);
        grid.rect(lux::OUTLINE, 1, h - 1, w - 2, 1);
    }

    void update_title(int max_width, bool active, double scale)
    {
        auto view = view_ref.lock();
        if (!view || (max_width <= 0))
        {
            return;
        }

        auto text = view->get_title();
        bool same = text == title.text && active == title.active && scale == title.scale &&
            shared->version == title.version && title.texture.get_texture();
        // A title that fits stays as it is while the window resizes.
        bool fits = same && (title.max_width == max_width ||
            (!title.truncated && title.width <= max_width));
        if (fits)
        {
            return;
        }

        int width;
        bool truncated;
        auto surface = lux::draw_title(shared->style, text, max_width, active, scale, width, truncated);
        title.texture   = wf::owned_texture_t{surface};
        cairo_surface_destroy(surface);
        title.text      = text;
        title.width     = width;
        title.max_width = max_width;
        title.truncated = truncated;
        title.active    = active;
        title.scale     = scale;
        title.version   = shared->version;
    }

    class render_instance_t : public wf::scene::render_instance_t
    {
        std::shared_ptr<lux_decoration_node_t> self;
        wf::scene::damage_callback push_damage;
        wf::signal::connection_t<wf::scene::node_damage_signal> on_damage =
            [=] (wf::scene::node_damage_signal *ev)
        {
            push_damage(ev->region);
        };

      public:
        render_instance_t(lux_decoration_node_t *self, wf::scene::damage_callback push_damage)
        {
            this->self = std::dynamic_pointer_cast<lux_decoration_node_t>(self->shared_from_this());
            this->push_damage = push_damage;
            self->connect(&on_damage);
        }

        void schedule_instructions(std::vector<wf::scene::render_instruction_t>& instructions,
            const wf::render_target_t& target, wf::regionf_t& damage) override
        {
            wf::regionf_t ours = damage & self->get_bounding_box();
            if (!ours.empty())
            {
                instructions.push_back(wf::scene::render_instruction_t{
                    .instance = this,
                    .target   = target,
                    .damage   = std::move(ours),
                });
            }
        }

        void render(const wf::scene::render_instruction_t& data) override
        {
            self->render(data);
        }
    };

    void gen_render_instances(std::vector<wf::scene::render_instance_uptr>& instances,
        wf::scene::damage_callback push_damage, wf::output_t *output = nullptr) override
    {
        instances.push_back(std::make_unique<render_instance_t>(this, push_damage));
    }

    // Title bar and surface.
    wf::geometry_t frame() const
    {
        return wf::geometry_t{0, 0, (double)size.width, (double)size.height} + offset();
    }

    wf::geometry_t get_bounding_box() override
    {
        double out = shadowed ? std::max(RESIZE_MARGIN, lux::SHADOW_EXTENT + 1) : 0;
        return wf::geometry_t{-out, -out, size.width + 2 * out, size.height + 2 * out} + offset();
    }

    // ------------------------------------------------------------- input

    // Resize edges for a point in frame coordinates, out of the frame.
    uint32_t edges_at(wf::pointf_t p) const
    {
        if (!shadowed)
        {
            return 0;
        }

        uint32_t edges = 0;
        double m = RESIZE_MARGIN;
        if ((p.x < 0) && (p.x >= -m))
        {
            edges |= WLR_EDGE_LEFT;
        }

        if ((p.x >= size.width) && (p.x < size.width + m))
        {
            edges |= WLR_EDGE_RIGHT;
        }

        if ((p.y < 0) && (p.y >= -m))
        {
            edges |= WLR_EDGE_TOP;
        }

        if ((p.y >= size.height) && (p.y < size.height + m))
        {
            edges |= WLR_EDGE_BOTTOM;
        }

        bool in_x = p.x >= -m && p.x < size.width + m;
        bool in_y = p.y >= -m && p.y < size.height + m;
        return (in_x && in_y) ? edges : 0;
    }

    bool in_titlebar(wf::pointf_t p) const
    {
        return p.x >= 0 && p.x < size.width && p.y >= 0 && p.y < titlebar();
    }

    int button_at(wf::pointf_t p) const
    {
        for (size_t i = 0; i < buttons.size(); i++)
        {
            if (buttons[i].box & p)
            {
                return i;
            }
        }

        return -1;
    }

    std::optional<wf::scene::input_node_t> find_node_at(const wf::pointf_t& at) override
    {
        auto view = view_ref.lock();
        if (!view || !view->is_mapped() || fullscreen)
        {
            return {};
        }

        wf::pointf_t local = at - offset();
        if (in_titlebar(local) || edges_at(local))
        {
            return wf::scene::input_node_t{.node = this, .local_coords = local};
        }

        return {};
    }

    pointer_interaction_t& pointer_interaction() override
    {
        return *this;
    }

    touch_interaction_t& touch_interaction() override
    {
        return *this;
    }

    void set_button_state(int i, lux::button_state_t state)
    {
        if ((i >= 0) && (i < (int)buttons.size()) && (buttons[i].state != state))
        {
            buttons[i].state = state;
            damage_frame_rect(buttons[i].box);
        }
    }

    void motion(wf::pointf_t p)
    {
        auto view = view_ref.lock();
        int before = pointer ? button_at(*pointer) : -1;
        pointer = p;
        int now = button_at(p);
        if (before != now)
        {
            set_button_state(before, lux::button_state_t::normal);
            if (pressed_button < 0)
            {
                set_button_state(now, lux::button_state_t::hover);
            }
        }

        if (move_armed && view)
        {
            move_armed = false;
            wf::get_core().default_wm->move_request(view);
            return;
        }

        uint32_t edges = edges_at(p);
        wf::get_core().set_cursor(edges ? wlr_xcursor_get_resize_name((wlr_edges)edges) : "default");
    }

    void press(uint32_t button)
    {
        auto view = view_ref.lock();
        if (!view || !pointer)
        {
            return;
        }

        auto p = *pointer;
        if (uint32_t edges = edges_at(p))
        {
            if (button == BTN_LEFT)
            {
                wf::get_core().default_wm->resize_request(view, edges);
            }

            return;
        }

        int b = button_at(p);
        if (b >= 0)
        {
            pressed_button = b;
            set_button_state(b, lux::button_state_t::pressed);
            return;
        }

        if ((button == BTN_LEFT) && in_titlebar(p))
        {
            uint32_t now = wf::get_current_time();
            double_click = now - last_title_press < DOUBLE_CLICK_MS;
            last_title_press = double_click ? 0 : now;
            move_armed = !double_click;
        }
    }

    void release(uint32_t button)
    {
        auto view = view_ref.lock();
        move_armed = false;
        if (double_click)
        {
            double_click = false;
            if (view && (button == BTN_LEFT))
            {
                toggle_maximize(view);
            }

            return;
        }

        int b = pressed_button;
        pressed_button = -1;
        if (b < 0)
        {
            return;
        }

        bool still_over = pointer && button_at(*pointer) == b;
        set_button_state(b, still_over ? lux::button_state_t::hover : lux::button_state_t::normal);
        if (!view || !still_over || (button != BTN_LEFT))
        {
            return;
        }

        switch (buttons[b].glyph)
        {
          case lux::glyph_t::close:
            view->close();
            break;

          case lux::glyph_t::maximize:
          case lux::glyph_t::restore:
            toggle_maximize(view);
            break;

          case lux::glyph_t::minimize:
            wf::get_core().default_wm->minimize_request(view, true);
            break;
        }
    }

    static void toggle_maximize(wayfire_toplevel_view view)
    {
        if (!can_resize(view))
        {
            return;
        }

        bool maximized = view->pending_tiled_edges() == wf::TILED_EDGES_ALL;
        wf::get_core().default_wm->tile_request(view, maximized ? 0 : wf::TILED_EDGES_ALL);
    }

    void leave()
    {
        if (pointer)
        {
            set_button_state(button_at(*pointer), lux::button_state_t::normal);
        }

        if (pressed_button >= 0)
        {
            set_button_state(pressed_button, lux::button_state_t::normal);
        }

        pressed_button = -1;
        move_armed     = false;
        pointer.reset();
    }

    // Input events come in the node's coordinates; motion() takes the
    // frame's.
    void handle_pointer_enter(wf::pointf_t point) override
    {
        // Wayfire doesn't tell when an app changes its size limits.
        if (auto view = view_ref.lock(); view && (can_resize(view) != resizable))
        {
            update();
        }

        motion(point - offset());
    }

    void handle_pointer_leave() override
    {
        leave();
    }

    void handle_pointer_motion(wf::pointf_t to, uint32_t) override
    {
        motion(to - offset());
    }

    void handle_pointer_button(const wlr_pointer_button_event& ev) override
    {
        if (ev.state == WL_POINTER_BUTTON_STATE_PRESSED)
        {
            press(ev.button);
        } else
        {
            release(ev.button);
        }
    }

    void handle_touch_down(uint32_t, int, wf::pointf_t position) override
    {
        motion(position - offset());
        press(BTN_LEFT);
    }

    void handle_touch_up(uint32_t, int, wf::pointf_t) override
    {
        release(BTN_LEFT);
        leave();
    }

    void handle_touch_motion(uint32_t, int, wf::pointf_t position) override
    {
        motion(position - offset());
    }
};

// What lies over the app's surface. It takes no input, and what changes it also
// damages the node behind.
class lux_front_node_t : public wf::scene::node_t
{
    std::shared_ptr<lux_decoration_node_t> main;

  public:
    lux_front_node_t(std::shared_ptr<lux_decoration_node_t> main) : node_t(false), main(main)
    {}

    class render_instance_t : public wf::scene::render_instance_t
    {
        std::shared_ptr<lux_front_node_t> self;

      public:
        render_instance_t(lux_front_node_t *self) :
            self(std::dynamic_pointer_cast<lux_front_node_t>(self->shared_from_this()))
        {}

        void schedule_instructions(std::vector<wf::scene::render_instruction_t>& instructions,
            const wf::render_target_t& target, wf::regionf_t& damage) override
        {
            wf::regionf_t ours = damage & self->get_bounding_box();
            if (!ours.empty())
            {
                instructions.push_back(wf::scene::render_instruction_t{
                    .instance = this,
                    .target   = target,
                    .damage   = std::move(ours),
                });
            }
        }

        void render(const wf::scene::render_instruction_t& data) override
        {
            self->main->render_front(data);
        }
    };

    void gen_render_instances(std::vector<wf::scene::render_instance_uptr>& instances,
        wf::scene::damage_callback, wf::output_t*) override
    {
        instances.push_back(std::make_unique<render_instance_t>(this));
    }

    wf::geometry_t get_bounding_box() override
    {
        return main->frame();
    }
};

// Kept on the toplevel while it's decorated.
class lux_decorator_t : public wf::custom_data_t
{
    wayfire_toplevel_view view;
    std::shared_ptr<lux_decoration_node_t> node;
    std::shared_ptr<lux_front_node_t> front;

    wf::signal::connection_t<wf::view_activated_state_signal> on_activated = [=] (auto)
    {
        node->update();
    };
    wf::signal::connection_t<wf::view_geometry_changed_signal> on_geometry = [=] (auto)
    {
        node->update();
    };
    wf::signal::connection_t<wf::view_fullscreen_signal> on_fullscreen = [=] (auto)
    {
        node->update();
    };
    wf::signal::connection_t<wf::view_tiled_signal> on_tiled = [=] (auto)
    {
        node->update();
    };

  public:
    lux_decorator_t(wayfire_toplevel_view view) : view(view)
    {
        node = std::make_shared<lux_decoration_node_t>(view);
        wf::scene::add_back(view->get_surface_root_node(), node);
        front = std::make_shared<lux_front_node_t>(node);
        wf::scene::add_front(view->get_surface_root_node(), front);
        view->connect(&on_activated);
        view->connect(&on_geometry);
        view->connect(&on_fullscreen);
        view->connect(&on_tiled);
    }

    ~lux_decorator_t()
    {
        wf::scene::remove_child(front);
        wf::scene::remove_child(node);
    }

    static wf::decoration_margins_t margins(const wf::toplevel_state_t& state)
    {
        double top = state.fullscreen ? 0 : shared->style.titlebar_height;
        return {.left = 0, .right = 0, .bottom = 0, .top = top};
    }
};

class lux_decoration_t : public wf::plugin_interface_t
{
    wf::view_matcher_t ignore_views{"lux-decoration/ignore_views"};

    wf::option_wrapper_t<int> titlebar_height{"lux-decoration/titlebar_height"};
    wf::option_wrapper_t<int> radius{"lux-decoration/radius"};
    wf::option_wrapper_t<std::string> font{"lux-decoration/font"};
    wf::option_wrapper_t<std::string> button_layout{"lux-decoration/button_layout"};
    wf::option_wrapper_t<wf::color_t> dark_bg{"lux-decoration/dark_bg"};
    wf::option_wrapper_t<wf::color_t> dark_backdrop{"lux-decoration/dark_backdrop"};
    wf::option_wrapper_t<wf::color_t> dark_fg{"lux-decoration/dark_fg"};
    wf::option_wrapper_t<wf::color_t> dark_shade{"lux-decoration/dark_shade"};

    shared_t state;

    void load_style()
    {
        auto& s = state.style;
        s.titlebar_height = std::max(1, (int)titlebar_height);
        s.radius = std::clamp((int)radius, 0, s.titlebar_height - 1);
        s.font   = font;
        s.bg       = to_rgba(dark_bg);
        s.backdrop = to_rgba(dark_backdrop);
        s.fg    = to_rgba(dark_fg);
        s.shade = to_rgba(dark_shade);

        // GTK's decoration-layout syntax: "left buttons:right buttons".
        auto sides = split(button_layout, ':');
        state.left  = sides.size() > 1 ? split(sides[0], ',') : std::vector<std::string>{};
        state.right = split(sides.empty() ? "" : sides.back(), ',');
        state.shadows.clear();
        state.corners.clear();
        state.outline_corners.clear();
        state.version++;
    }

    // Any option change: restyle, and redecorate every window so new
    // margins (title bar height) take effect.
    std::function<void()> on_option = [=] ()
    {
        for (auto& view : wf::get_core().get_all_views())
        {
            if (auto toplevel = wf::toplevel_cast(view); toplevel && is_decorated(toplevel))
            {
                remove_decoration(toplevel);
                wf::get_core().tx_manager->schedule_object(toplevel->toplevel());
            }
        }

        load_style();
        for (auto& view : wf::get_core().get_all_views())
        {
            update_view(view);
        }
    };

    wf::signal::connection_t<wf::txn::new_transaction_signal> on_new_tx =
        [=] (wf::txn::new_transaction_signal *ev)
    {
        for (const auto& obj : ev->tx->get_objects())
        {
            auto toplevel = std::dynamic_pointer_cast<wf::toplevel_t>(obj);
            if (!toplevel)
            {
                continue;
            }

            if (toplevel->has_data<lux_decorator_t>())
            {
                toplevel->pending().margins = lux_decorator_t::margins(toplevel->pending());
                continue;
            }

            // Only a transaction that maps the window decorates it here.
            if (toplevel->current().mapped || !toplevel->pending().mapped)
            {
                continue;
            }

            auto view = wf::find_view_for_toplevel(toplevel);
            if (view && should_decorate(view))
            {
                add_decoration(view);
            }
        }
    };

    wf::signal::connection_t<wf::view_decoration_state_updated_signal> on_decoration_state =
        [=] (wf::view_decoration_state_updated_signal *ev)
    {
        update_view(ev->view);
    };

    bool should_decorate(wayfire_toplevel_view view)
    {
        return !ignore_views.matches(view) && view->should_be_decorated();
    }

    bool is_decorated(wayfire_toplevel_view view)
    {
        return view->toplevel()->has_data<lux_decorator_t>();
    }

    void add_decoration(wayfire_toplevel_view view)
    {
        auto toplevel = view->toplevel();
        toplevel->store_data(std::make_unique<lux_decorator_t>(view));
        auto& pending = toplevel->pending();
        pending.margins = lux_decorator_t::margins(pending);
        if (!pending.fullscreen && !pending.tiled_edges)
        {
            pending.geometry = wf::expand_geometry_by_margins(pending.geometry, pending.margins);
            if (view->get_output())
            {
                pending.geometry = wf::clamp(pending.geometry, view->get_output()->workarea->get_workarea());
            }
        }
    }

    void remove_decoration(wayfire_toplevel_view view)
    {
        view->toplevel()->erase_data<lux_decorator_t>();
        auto& pending = view->toplevel()->pending();
        if (!pending.fullscreen && !pending.tiled_edges)
        {
            pending.geometry = wf::shrink_geometry_by_margins(pending.geometry, pending.margins);
        }

        pending.margins = {0, 0, 0, 0};
    }

    void update_view(wayfire_view view)
    {
        auto toplevel = wf::toplevel_cast(view);
        if (!toplevel)
        {
            return;
        }

        bool wanted = should_decorate(toplevel);
        if (wanted != is_decorated(toplevel))
        {
            if (wanted)
            {
                add_decoration(toplevel);
            } else
            {
                remove_decoration(toplevel);
            }

            wf::get_core().tx_manager->schedule_object(toplevel->toplevel());
        }
    }

  public:
    void init() override
    {
        shared = &state;
        load_style();
        auto watch = [this] (auto&... opts) { (opts.set_callback(on_option), ...); };
        watch(titlebar_height, radius, font, button_layout,
            dark_bg, dark_backdrop, dark_fg, dark_shade);

        wf::get_core().connect(&on_decoration_state);
        wf::get_core().tx_manager->connect(&on_new_tx);
        for (auto& view : wf::get_core().get_all_views())
        {
            update_view(view);
        }
    }

    void fini() override
    {
        for (auto& view : wf::get_core().get_all_views())
        {
            if (auto toplevel = wf::toplevel_cast(view); toplevel && is_decorated(toplevel))
            {
                remove_decoration(toplevel);
                wf::get_core().tx_manager->schedule_object(toplevel->toplevel());
            }
        }

        state.shadows.clear();
        state.corners.clear();
        state.outline_corners.clear();
        shared = nullptr;
    }
};

DECLARE_WAYFIRE_PLUGIN(lux_decoration_t);
