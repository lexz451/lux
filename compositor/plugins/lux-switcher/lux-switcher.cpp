/*
 * Cmd+Tab: cards with a picture of each open app, the last used first. Without the
 * shortcuts of a Mac, Alt+Tab and one card for each window (`apps`).
 *
 * A short press goes to the last one as soon as Cmd is let go, and nothing shows. The cards
 * come when it's held for `delay`, or with a second press. All windows count, also
 * minimized ones and those of other workspaces and screens.
 *
 * The keys are the options of Wayfire's own switcher (switcher/next_view and prev_view),
 * which this plugin replaces: only one of the two may be in the list of plugins.
 *
 * Until the cards show, the app keeps the keyboard, so that its window doesn't look
 * unfocused for a moment. From then on a grab has all input. Wayfire refuses both while the
 * screen is locked, and cancels them when it locks (activate_plugin).
 *
 * Names and icons come from the dock over Wayfire's IPC, so that no icon file is read here:
 *
 *   lux-switcher/app {"app": "org.gnome.Nautilus.desktop", "name": "Files",
 *       "app-ids": ["org.gnome.Nautilus"], "size": 64, "icon": <pixels in base64>}
 *
 * The pixels are B, G, R, A, premultiplied. `lux-switcher/state` says which apps it was told
 * of, for the dock, and what is shown, for dev/bench/switcher.py.
 */
#include <algorithm>
#include <cmath>
#include <map>
#include <memory>
#include <set>
#include <string>
#include <vector>

#include <glib.h>
#include <linux/input-event-codes.h>

#include <wayfire/bindings-repository.hpp>
#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/option-wrapper.hpp>
#include <wayfire/output-layout.hpp>
#include <wayfire/output.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/plugins/common/cairo-util.hpp>
#include <wayfire/plugins/common/input-grab.hpp>
#include <wayfire/plugins/common/shared-core-data.hpp>
#include <wayfire/plugins/common/util.hpp>
#include <wayfire/plugins/ipc/ipc-helpers.hpp>
#include <wayfire/plugins/ipc/ipc-method-repository.hpp>
#include <wayfire/render.hpp>
#include <wayfire/scene-operations.hpp>
#include <wayfire/scene-render.hpp>
#include <wayfire/seat.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/toplevel-view.hpp>
#include <wayfire/util.hpp>
#include <wayfire/view-helpers.hpp>
#include <wayfire/window-manager.hpp>

#include "../lux-glass/glass-signal.hpp"
#include "draw.hpp"
#include "layout.hpp"

namespace
{
// From one picture of a card to its next, as in the dock's previews.
constexpr uint32_t AGAIN = 1000;
// See-through app windows (GLASS_OPACITY in theme/generate.py).
constexpr double SEE_THROUGH = 0.80;
// Minimized ones, as in the dock's previews.
constexpr float PALE = 0.55;
// --lux-line and --lux-fill-active's neighbour in shell/src/surface.rs.
constexpr double LINE = 0.14, MARK = 0.14;
constexpr double FONT_SIZE = 9.7;
// The largest icon taken from the dock.
constexpr int LARGEST_ICON = 256;

struct app_t
{
    std::string id, name;
    lux::icon_t icon;
};

struct card_t
{
    // What it stands for: an app, or one window.
    std::string key;
    // The last used first. Never empty.
    std::vector<wayfire_toplevel_view> windows;

    wf::auxilliary_buffer_t picture;
    wf::dimensionsf_t picture_size{0, 0};
    std::string name, more;
    wf::owned_texture_t label;

    wayfire_toplevel_view front() const
    {
        return windows.front();
    }
};

wf::owned_texture_t to_texture(cairo_surface_t *surface)
{
    cairo_surface_flush(surface);
    wf::owned_texture_t texture{surface};
    cairo_surface_destroy(surface);
    // Without memory for it there is one with nothing in it, which can't be drawn.
    if (!texture.get_texture() || !texture.get_texture()->get_wlr_texture())
    {
        return {};
    }

    return texture;
}

// What is on the screen while it's open.
struct shown_t
{
    wf::output_t *output;
    double scale;
    lux::layout_t layout;
    std::vector<card_t> cards;
    size_t selected = 0;
    wf::owned_texture_t panel, mark;

    // Whole pixels, or the parts would be blurred at fractional scales.
    double snap(double length) const
    {
        return std::round(length * scale) / scale;
    }

    wf::geometry_t snap(lux::rect_t r) const
    {
        const double x = snap(r.x), y = snap(r.y);
        return {x, y, snap(r.x + r.width) - x, snap(r.y + r.height) - y};
    }

    wf::geometry_t bounding_box() const
    {
        const auto box = snap(layout.panel);
        const double edge = snap(lux::SHADOW);
        return {box.x - edge, box.y - edge, box.width + 2 * edge, box.height + 2 * edge};
    }
};

class cards_node_t : public wf::scene::node_t
{
  public:
    std::shared_ptr<shown_t> shown;

    cards_node_t(std::shared_ptr<shown_t> shown) : node_t(false), shown(shown)
    {}

    std::string stringify() const override
    {
        return "lux-switcher";
    }

    wf::geometry_t get_bounding_box() override
    {
        return shown->bounding_box();
    }

    void gen_render_instances(std::vector<wf::scene::render_instance_uptr>& instances,
        wf::scene::damage_callback push_damage, wf::output_t *output) override;
};

class cards_render_instance_t : public wf::scene::render_instance_t
{
    std::shared_ptr<cards_node_t> self;
    wf::scene::damage_callback push_damage;
    wf::signal::connection_t<wf::scene::node_damage_signal> on_damage =
        [=] (wf::scene::node_damage_signal *ev)
    {
        push_damage(ev->region);
    };

    static void draw(const wf::scene::render_instruction_t& data, const std::shared_ptr<wf::texture_t>& texture,
        wf::geometry_t box, float alpha = 1)
    {
        if (texture && (box.width > 0) && (box.height > 0))
        {
            data.pass->add_texture(texture, data.target, box, data.damage, alpha);
        }
    }

    // A small picture with corners of this size, stretched to the box.
    void draw_stretched(const wf::scene::render_instruction_t& data, const wf::owned_texture_t& texture,
        wf::geometry_t box, double corner)
    {
        auto picture = texture.get_texture();
        if (!picture)
        {
            return;
        }

        const double scale = self->shown->scale;
        const double size  = picture->get_width();
        const double c     = std::round(corner * scale);
        const double middle = std::floor(size / 2);
        // From, how much, to, how much.
        struct part_t
        {
            double from, length, to, wide;
        };

        auto parts = [&] (double start, double length)
        {
            const double edge = c / scale;
            return std::vector<part_t>{{0, c, start, edge},
                {middle, 1, start + edge, length - 2 * edge},
                {size - c, c, start + length - edge, edge}};
        };

        for (const auto& row : parts(box.y, box.height))
        {
            for (const auto& column : parts(box.x, box.width))
            {
                picture->set_source_box(wlr_fbox{column.from, row.from, column.length, row.length});
                draw(data, picture, {column.to, row.to, column.wide, row.wide});
            }
        }
    }

  public:
    cards_render_instance_t(cards_node_t *node, wf::scene::damage_callback push_damage) :
        self(std::dynamic_pointer_cast<cards_node_t>(node->shared_from_this())), push_damage(push_damage)
    {
        node->connect(&on_damage);
    }

    void schedule_instructions(std::vector<wf::scene::render_instruction_t>& instructions,
        const wf::render_target_t& target, wf::regionf_t& damage) override
    {
        auto ours = damage & self->get_bounding_box();
        if (!ours.empty())
        {
            instructions.push_back({.instance = this, .target = target, .damage = ours});
        }
    }

    void render(const wf::scene::render_instruction_t& data) override
    {
        const auto& shown = *self->shown;
        draw_stretched(data, shown.panel, shown.bounding_box(), lux::SHADOW + lux::PANEL_RADIUS);
        for (size_t i = 0; i < shown.cards.size(); i++)
        {
            const auto& card = shown.cards[i];
            const auto place = shown.layout.card(i);
            if (i == shown.selected)
            {
                draw_stretched(data, shown.mark, shown.snap(place), lux::CARD_RADIUS);
            }

            const float alpha = card.front()->minimized ? PALE : 1;
            auto& buffer = const_cast<wf::auxilliary_buffer_t&>(card.picture);
            if (buffer.get_buffer())
            {
                const auto size   = card.picture_size;
                const double room = place.height - 2 * lux::CARD_PADDING - lux::LABEL_GAP - lux::LABEL_HEIGHT;
                draw(data, wf::texture_t::from_aux(buffer), {
                    shown.snap(place.x + (place.width - size.width) / 2),
                    shown.snap(place.y + lux::CARD_PADDING + (room - size.height) / 2),
                    size.width, size.height}, alpha);
            }

            if (auto label = card.label.get_texture())
            {
                draw(data, label, {shown.snap(place.x + lux::CARD_PADDING),
                    shown.snap(place.y + place.height - lux::CARD_PADDING - lux::LABEL_HEIGHT),
                    label->get_width() / shown.scale, label->get_height() / shown.scale}, alpha);
            }
        }
    }
};

void cards_node_t::gen_render_instances(std::vector<wf::scene::render_instance_uptr>& instances,
    wf::scene::damage_callback push_damage, wf::output_t *output)
{
    // Without one, it's lux-glass that listens.
    if (!output || (output == shown->output))
    {
        instances.push_back(std::make_unique<cards_render_instance_t>(this, push_damage));
    }
}

class lux_switcher_t : public wf::plugin_interface_t, public wf::pointer_interaction_t
{
    wf::option_wrapper_t<wf::keybinding_t> next_key{"switcher/next_view"}, previous_key{"switcher/prev_view"};
    wf::option_wrapper_t<bool> by_app{"lux-switcher/apps"}, see_through{"lux-switcher/see_through"};
    wf::option_wrapper_t<int> delay{"lux-switcher/delay"};
    // The palette's, which theme/generate.py writes for the title bars.
    wf::option_wrapper_t<wf::color_t> bg{"lux-decoration/dark_bg"}, fg{"lux-decoration/dark_fg"};
    wf::option_wrapper_t<std::string> font{"lux-decoration/font"};
    wf::shared_data::ref_ptr_t<wf::ipc::method_repository_t> ipc;

    // By the app ID of its windows.
    std::map<std::string, std::shared_ptr<app_t>> apps;

    // From the first press until it's over. `node` only once the cards show.
    std::shared_ptr<shown_t> shown;
    std::shared_ptr<cards_node_t> node;
    wf::scene::floating_inner_ptr glass;
    std::unique_ptr<wf::input_grab_t> grab;
    uint32_t held = 0;
    wf::pointf_t pointer{0, 0};
    int pressed_card = -1;
    bool pressed = false;
    wf::wl_timer<false> show_timer;
    wf::wl_timer<true> again_timer;
    size_t again = 0;
    int64_t last_again = 0;
    wf::wl_idle_call later;

    wf::plugin_activation_data_t activation = {
        .name = "lux-switcher",
        // Not during a drag or in the overview, but while a workspace still slides in: that
        // may be from the press before.
        .capabilities = wf::CAPABILITY_GRAB_INPUT,
        .cancel = [=] () { close(); },
    };

    // ------------------------------------------------------------------ windows

    static bool is_window(wayfire_toplevel_view view)
    {
        return view && view->is_mapped() && (view->role == wf::VIEW_ROLE_TOPLEVEL) && view->get_output();
    }

    static uint64_t last_used(wayfire_toplevel_view view)
    {
        uint64_t last = wf::get_focus_timestamp(view);
        for (auto& child : view->children)
        {
            last = std::max(last, last_used(child));
        }

        return last;
    }

    // Empty without one, for which Wayfire has a word.
    static std::string id_of(wayfire_toplevel_view view)
    {
        const auto id = view->get_app_id();
        return id == "nil" ? "" : id;
    }

    std::shared_ptr<app_t> app_of(wayfire_toplevel_view view) const
    {
        const auto id = id_of(view);
        auto found    = id.empty() ? apps.end() : apps.find(id);
        return found == apps.end() ? nullptr : found->second;
    }

    std::string key_of(wayfire_toplevel_view view) const
    {
        const auto id = id_of(view);
        if (!by_app || id.empty())
        {
            return "window:" + std::to_string(view->get_id());
        }

        const auto app = app_of(view);
        return "app:" + (app ? app->id : id);
    }

    // Dialogs come along with their window.
    std::vector<card_t> collect() const
    {
        std::vector<std::pair<uint64_t, wayfire_toplevel_view>> windows;
        for (auto& any : wf::get_core().get_all_views())
        {
            auto view = wf::toplevel_cast(any);
            if (is_window(view) && !view->parent)
            {
                windows.push_back({last_used(view), view});
            }
        }

        std::stable_sort(windows.begin(), windows.end(),
            [] (auto& a, auto& b) { return a.first > b.first; });
        std::vector<card_t> cards;
        for (auto& [_, view] : windows)
        {
            const auto key = key_of(view);
            auto card = std::find_if(cards.begin(), cards.end(), [&] (auto& c) { return c.key == key; });
            if (card == cards.end())
            {
                cards.emplace_back();
                cards.back().key = key;
                card = std::prev(cards.end());
            }

            card->windows.push_back(view);
        }

        return cards;
    }

    // Whether the first card is what the user has in front of them: the press goes on from
    // there. Not after minimizing it, or on another workspace without windows. The keyboard
    // alone doesn't tell: for a moment around a change of workspace no window has it, and
    // the window's place is still that from before.
    static bool is_current(const card_t& card)
    {
        auto window = card.front();
        auto output = window->get_output();
        return !window->minimized && (output->is_plugin_active("vswitch") ||
            (window->get_geometry() & output->get_relative_geometry()));
    }

    // ------------------------------------------------------------------ opening

    bool start(bool back)
    {
        if (shown)
        {
            // Only when the key got past on_key.
            step(back ? -1 : 1);
            return true;
        }

        auto output = wf::get_core().seat->get_active_output();
        if (!output)
        {
            return false;
        }

        auto cards = collect();
        if (cards.empty() || !output->activate_plugin(&activation))
        {
            return false;
        }

        shown = std::make_shared<shown_t>();
        shown->output = output;
        shown->cards  = std::move(cards);
        const size_t count = shown->cards.size();
        shown->selected = back ? count - 1 : is_current(shown->cards[0]) ? 1 % count : 0;

        // Shift only turns it around: letting go of it doesn't choose.
        held = wf::get_core().seat->get_keyboard_modifiers() & ~WLR_MODIFIER_SHIFT;
        wf::get_core().connect(&on_key);
        wf::get_core().connect(&on_modifiers);
        wf::get_core().connect(&on_unmapped);
        wf::get_core().connect(&on_mapped);
        wf::get_core().connect(&on_other_output);
        wf::get_core().output_layout->connect(&on_output_gone);
        wf::get_core().output_layout->connect(&on_layout);
        show_timer.set_timeout(std::max(1, (int)delay), [=] () { show(); });
        return true;
    }

    void show()
    {
        if (!shown || node)
        {
            return;
        }

        show_timer.disconnect();
        if (!still_held())
        {
            // It was let go where this didn't hear of it.
            choose();
            return;
        }

        // An app would take the grab for the end of the drag, and drop what is dragged.
        if (wf::get_core().get_current_seat()->drag)
        {
            return;
        }

        grab = std::make_unique<wf::input_grab_t>("lux-switcher", shown->output, nullptr, this, nullptr);
        pointer = wf::get_core().get_cursor_position();
        again = 0;
        last_again = wf::get_current_time();
        lay_out();
        grab->grab_input(wf::scene::layer::OVERLAY);
    }

    void remove_nodes()
    {
        if (!node)
        {
            return;
        }

        wf::scene::damage_node(node, node->get_bounding_box());
        wf::scene::remove_child(glass ? wf::scene::node_ptr{glass} : wf::scene::node_ptr{node});
        node  = nullptr;
        glass = nullptr;
    }

    // Everything anew: at the start, when cards come or go, and for another scale.
    void lay_out()
    {
        remove_nodes();
        const auto screen = shown->output->get_relative_geometry();
        shown->scale  = shown->output->handle->scale;
        shown->layout = lux::layout_t(shown->cards.size(), screen.width, screen.height);
        const wf::color_t back = bg, front = fg;

        const auto place = shown->snap(shown->layout.panel);
        if (see_through)
        {
            lux::glass_request_signal request;
            request.place  = place;
            request.radius = lux::PANEL_RADIUS;
            wf::get_core().emit(&request);
            glass = request.node;
        }

        shown->panel = to_texture(lux::draw_panel(lux::PANEL_RADIUS,
            {back.r, back.g, back.b, glass ? SEE_THROUGH : 1}, {front.r, front.g, front.b, LINE}, shown->scale));
        shown->mark = to_texture(lux::draw_mark(lux::CARD_RADIUS,
            {front.r, front.g, front.b, MARK}, shown->scale));
        for (auto& card : shown->cards)
        {
            card.name.clear();
            write_label(card);
            take_picture(card, false);
        }

        // Where it was: with windows coming and going, the later cards would never have their turn.
        const uint32_t every = std::max<uint32_t>(1, AGAIN / shown->cards.size());
        again %= shown->cards.size();
        if (wf::get_current_time() - last_again >= every)
        {
            renew_next();
        }

        free_scratch();
        again_timer.set_timeout(every, [=] () { return refresh(); });
        node = std::make_shared<cards_node_t>(shown);
        auto layer = shown->output->node_for_layer(wf::scene::layer::OVERLAY);
        if (glass)
        {
            glass->set_children_list({node});
            wf::scene::add_front(layer, glass);
        } else
        {
            wf::scene::add_front(layer, node);
        }

        wf::scene::damage_node(node, node->get_bounding_box());
    }

    // Whether it changed.
    bool write_label(card_t& card)
    {
        const auto app = app_of(card.front());
        const auto title = card.front()->get_title();
        const auto id    = id_of(card.front());
        std::string name = by_app && app ? app->name : title;
        for (const auto& other : {title, app ? app->name : "", id})
        {
            name = name.empty() ? other : name;
        }

        const size_t count = card.windows.size();
        const std::string more = count > 1 ? std::to_string(count) + " windows" : "";
        if ((name == card.name) && (more == card.more) && card.label.get_texture())
        {
            return false;
        }

        card.name = name;
        card.more = more;
        // The family is the title bars'.
        std::string family = font;
        auto description   = pango_font_description_from_string(family.c_str());
        if (auto plain = pango_font_description_get_family(description))
        {
            family = plain;
        }

        pango_font_description_free(description);
        gchar size[G_ASCII_DTOSTR_BUF_SIZE];
        g_ascii_dtostr(size, sizeof(size), FONT_SIZE);
        const wf::color_t front = fg;
        card.label = to_texture(lux::draw_label(shown->layout.card_width - 2 * lux::CARD_PADDING,
            lux::LABEL_HEIGHT, app ? &app->icon : nullptr, name, more,
            {front.r, front.g, front.b, front.a}, family + " " + size, shown->scale));
        return true;
    }

    // ----------------------------------------------------------------- pictures

    wf::auxilliary_buffer_t scratch[2];

    void free_scratch()
    {
        scratch[0].free();
        scratch[1].free();
    }

    // The window without its shadow, as the graphics card has it. Made smaller by halves:
    // in one step, most of the window's pixels wouldn't count and text would be ragged.
    // Not `anew`, one of the same size stays.
    void take_picture(card_t& card, bool anew)
    {
        auto view = card.front();
        const auto window = view->get_geometry();
        if (!view->is_mapped() || !view->get_output() || (window.width < 1) || (window.height < 1))
        {
            card.picture.free();
            return;
        }

        const double fits = std::min({1.0, lux::PICTURE_WIDTH * shown->layout.shrunk / window.width,
            lux::PICTURE_HEIGHT * shown->layout.shrunk / window.height});
        const wf::dimensions_t wanted{
            std::max(1, (int)std::round(window.width * fits * shown->scale)),
            std::max(1, (int)std::round(window.height * fits * shown->scale))};
        card.picture_size = {wanted.width / shown->scale, wanted.height / shown->scale};
        if (!anew && card.picture.get_buffer() && (card.picture.get_size() == wanted))
        {
            return;
        }

        if (card.picture.allocate(wanted) == wf::buffer_reallocation_result_t::FAILED)
        {
            card.picture.free();
            return;
        }

        // Twice the size, four times and so on, up to half of the window's own pixels.
        const double full = view->get_output()->handle->scale * window.width;
        int halves = 0;
        while (wanted.width * double(2 << halves) <= full / 2 + 1)
        {
            halves++;
        }

        auto size = wf::dimensions_t{wanted.width << halves, wanted.height << halves};
        int at    = 0;
        for (int left = halves; left >= 0; left--)
        {
            auto& to = left ? scratch[at] : card.picture;
            if (left && (to.allocate(size) == wf::buffer_reallocation_result_t::FAILED))
            {
                card.picture.free();
                return;
            }

            if (left == halves)
            {
                draw_window(view, window, to);
            } else
            {
                auto& from = scratch[1 - at];
                const wf::geometry_t all{0, 0, 1.0 * from.get_size().width, 1.0 * from.get_size().height};
                to.get_renderbuffer().blit(from, all, {0, 0, 1.0 * size.width, 1.0 * size.height});
            }

            at   = 1 - at;
            size = {size.width / 2, size.height / 2};
        }
    }

    void draw_window(wayfire_toplevel_view view, wf::geometry_t window, wf::auxilliary_buffer_t& to)
    {
        std::vector<wf::scene::render_instance_uptr> instances;
        view->get_surface_root_node()->gen_render_instances(instances, [] (auto) {}, view->get_output());

        wf::render_target_t target{to};
        target.geometry = window;
        target.scale    = to.get_size().width / window.width;
        wf::render_pass_params_t params;
        params.background_color = {0, 0, 0, 0};
        params.damage    = window;
        params.target    = target;
        params.instances = &instances;
        params.flags     = wf::RPASS_CLEAR_BACKGROUND;
        wf::render_pass_t::run(params);
    }

    // One card at a time: twelve pictures at once take longer than a frame.
    bool refresh()
    {
        if (!still_held())
        {
            later.run_once([=] () { choose(); });
            return false;
        }

        wf::scene::damage_node(node, wf::regionf_t{shown->snap(shown->layout.card(again))});
        renew_next();
        free_scratch();
        return true;
    }

    void renew_next()
    {
        auto& card = shown->cards[again];
        write_label(card);
        take_picture(card, true);
        again = (again + 1) % shown->cards.size();
        last_again = wf::get_current_time();
    }

    // ----------------------------------------------------------------- choosing

    bool still_held() const
    {
        return (wf::get_core().seat->get_keyboard_modifiers() & held) == held;
    }

    void select(size_t card)
    {
        if (!shown || (card >= shown->cards.size()) || (card == shown->selected))
        {
            return;
        }

        const auto before = shown->selected;
        shown->selected = card;
        if (node)
        {
            wf::regionf_t changed;
            changed |= shown->snap(shown->layout.card(before));
            changed |= shown->snap(shown->layout.card(card));
            wf::scene::damage_node(node, changed);
        }
    }

    void step(int by)
    {
        const int count = shown->cards.size();
        select((shown->selected + count + by) % count);
        show();
    }

    // Nothing of it stays. `last` runs before the keyboard goes back to the windows.
    void close(std::function<void()> last = {})
    {
        if (!shown)
        {
            return;
        }

        // First of all: what follows may call back.
        auto output = shown->output;
        remove_nodes();
        shown = nullptr;
        show_timer.disconnect();
        again_timer.disconnect();
        later.disconnect();
        on_key.disconnect();
        on_modifiers.disconnect();
        on_unmapped.disconnect();
        on_mapped.disconnect();
        on_other_output.disconnect();
        on_output_gone.disconnect();
        on_layout.disconnect();
        free_scratch();
        pressed = false;
        pressed_card = -1;
        output->deactivate_plugin(&activation);

        auto had = std::move(grab);
        if (last)
        {
            last();
        }

        if (had)
        {
            had->ungrab_input();
        }
    }

    void choose()
    {
        if (!shown)
        {
            return;
        }

        auto window = shown->cards[shown->selected].front();
        close([=]
        {
            // The dialog that was last used, if it has one.
            auto view = window;
            for (bool deeper = true; deeper;)
            {
                deeper = false;
                for (auto& child : view->children)
                {
                    if (is_window(child) && (last_used(child) == last_used(view)))
                    {
                        view   = child;
                        deeper = true;
                        break;
                    }
                }
            }

            if (is_window(view))
            {
                wf::get_core().default_wm->focus_raise_view(view, true);
            }
        });
    }

    // -------------------------------------------------------------------- input

    // Before Wayfire looks for shortcuts: arrows may be some. Other keys go on as always.
    wf::signal::connection_t<wf::input_event_signal<wlr_keyboard_key_event>> on_key =
        [=] (wf::input_event_signal<wlr_keyboard_key_event> *ev)
    {
        if (ev->event->state != WL_KEYBOARD_KEY_STATE_PRESSED)
        {
            return;
        }

        const uint32_t key  = ev->event->keycode;
        const uint32_t mods = wf::get_core().seat->get_keyboard_modifiers();
        const wf::keybinding_t next = next_key, previous = previous_key;
        const wf::keybinding_t now{mods, key};
        int by = 0;
        if (now == previous)
        {
            by = -1;
        } else if ((now == next) || (key == next.get_key()))
        {
            by = now == next || !(mods & WLR_MODIFIER_SHIFT) ? 1 : -1;
        } else if (key == previous.get_key())
        {
            by = -1;
        }

        if (by)
        {
            step(by);
        } else if (key == KEY_ESC)
        {
            // Ctrl+Cmd+Esc and the like are other shortcuts.
            if ((mods & ~WLR_MODIFIER_SHIFT) != held)
            {
                return;
            }

            later.run_once([=] () { close(); });
        } else if (!node)
        {
            return;
        } else if ((key == KEY_ENTER) || (key == KEY_KPENTER))
        {
            later.run_once([=] () { choose(); });
        } else if ((key == KEY_LEFT) || (key == KEY_RIGHT))
        {
            step(key == KEY_LEFT ? -1 : 1);
        } else if ((key == KEY_UP) || (key == KEY_DOWN))
        {
            select(shown->layout.next_row(shown->selected, key == KEY_UP ? -1 : 1));
        } else
        {
            return;
        }

        ev->mode = wf::input_event_processing_mode_t::IGNORE;
    };

    // By now the keyboard knows what is still held.
    wf::signal::connection_t<wf::post_input_event_signal<mwlr_keyboard_modifiers_event>> on_modifiers =
        [=] (wf::post_input_event_signal<mwlr_keyboard_modifiers_event>*)
    {
        if (!still_held())
        {
            choose();
        }
    };

    int card_at(wf::pointf_t global) const
    {
        const auto at = global - wf::origin(shown->output->get_layout_geometry());
        return shown->layout.at(at.x, at.y);
    }

    // One that only rests where the cards come changes nothing.
    void handle_pointer_motion(wf::pointf_t, uint32_t) override
    {
        const auto now = wf::get_core().get_cursor_position();
        if (!node || ((std::abs(now.x - pointer.x) < 1) && (std::abs(now.y - pointer.y) < 1)))
        {
            return;
        }

        pointer = now;
        const int card = card_at(now);
        if (card >= 0)
        {
            select(card);
        }
    }

    void handle_pointer_button(const wlr_pointer_button_event& event) override
    {
        if (!node || (event.button != BTN_LEFT))
        {
            return;
        }

        const int card = card_at(wf::get_core().get_cursor_position());
        if (event.state == WL_POINTER_BUTTON_STATE_PRESSED)
        {
            pressed = true;
            pressed_card = card;
            return;
        }

        // Not from in here: it takes away the node that gets the click.
        if (pressed && (card == pressed_card))
        {
            select(card >= 0 ? card : shown->selected);
            const auto at = wf::get_core().get_cursor_position() - wf::origin(shown->output->get_layout_geometry());
            const bool inside = shown->snap(shown->layout.panel) & at;
            if (card >= 0)
            {
                later.run_once([=] () { choose(); });
            } else if (!inside)
            {
                later.run_once([=] () { close(); });
            }
        }

        pressed = false;
    }

    // -------------------------------------------------- what changes meanwhile

    wf::signal::connection_t<wf::view_unmapped_signal> on_unmapped = [=] (wf::view_unmapped_signal *ev)
    {
        auto& cards = shown->cards;
        for (size_t i = 0; i < cards.size(); i++)
        {
            auto& windows = cards[i].windows;
            auto window   = std::find_if(windows.begin(), windows.end(),
                [&] (auto& view) { return wayfire_view{view} == ev->view; });
            if (window == windows.end())
            {
                continue;
            }

            windows.erase(window);
            // It may be of this window. And Wayfire doesn't free it when another card moves here.
            cards[i].picture.free();
            if (windows.empty())
            {
                cards.erase(cards.begin() + i);
                if (again > i)
                {
                    again--;
                }

                if (cards.empty())
                {
                    close();
                    return;
                }

                if ((shown->selected > i) || (shown->selected == cards.size()))
                {
                    shown->selected--;
                }
            }

            if (node)
            {
                lay_out();
            }

            return;
        }
    };

    // At the end, so that no card moves from under the pointer or the next press.
    wf::signal::connection_t<wf::view_mapped_signal> on_mapped = [=] (wf::view_mapped_signal *ev)
    {
        auto view = wf::toplevel_cast(ev->view);
        if (!is_window(view) || view->parent)
        {
            return;
        }

        const auto key = key_of(view);
        auto& cards    = shown->cards;
        auto card = std::find_if(cards.begin(), cards.end(), [&] (auto& c) { return c.key == key; });
        if (card == cards.end())
        {
            cards.emplace_back();
            cards.back().key = key;
            card = std::prev(cards.end());
        }

        card->windows.push_back(view);
        if (node)
        {
            lay_out();
        }
    };

    wf::signal::connection_t<wf::output_pre_remove_signal> on_output_gone =
        [=] (wf::output_pre_remove_signal *ev)
    {
        if (ev->output == shown->output)
        {
            close();
        }
    };

    // A click there, for one: the keyboard is with that screen's windows now, and stays there.
    wf::signal::connection_t<wf::output_gain_focus_signal> on_other_output =
        [=] (wf::output_gain_focus_signal *ev)
    {
        if (ev->output != shown->output)
        {
            later.run_once([=] () { close(); });
        }
    };

    // Another scale or size.
    wf::signal::connection_t<wf::output_layout_configuration_changed_signal> on_layout = [=] (auto)
    {
        if (node)
        {
            lay_out();
        }
    };

    // ---------------------------------------------------------------------- IPC

    wf::ipc::method_callback on_app = [=] (const wf::json_t& data) -> wf::json_t
    {
        auto app  = std::make_shared<app_t>();
        app->id   = wf::ipc::json_get_string(data, "app");
        app->name = wf::ipc::json_get_string(data, "name");
        const auto size = wf::ipc::json_get_int64(data, "size");
        const auto text = wf::ipc::json_get_string(data, "icon");
        if (!data.has_member("app-ids") || !data["app-ids"].is_array())
        {
            return wf::ipc::json_error("app-ids: a list is needed");
        }

        if (!text.empty())
        {
            gsize length = 0;
            auto pixels  = g_base64_decode(text.c_str(), &length);
            if ((size > 0) && (size <= LARGEST_ICON) && (length == gsize(size * size * 4)))
            {
                app->icon.size = size;
                app->icon.pixels.assign(pixels, pixels + length);
            }

            g_free(pixels);
            if (!app->icon.size)
            {
                return wf::ipc::json_error("icon: not as many pixels as size says");
            }
        }

        const auto& ids = data["app-ids"];
        for (size_t i = 0; i < ids.size(); i++)
        {
            if (ids[i].is_string())
            {
                apps[ids[i].as_string()] = app;
            }
        }

        return wf::ipc::json_ok();
    };

    wf::ipc::method_callback on_state = [=] (const wf::json_t&) -> wf::json_t
    {
        auto reply = wf::ipc::json_ok();
        reply["open"]  = bool(shown);
        reply["shown"] = bool(node);
        reply["glass"] = bool(glass);
        reply["apps"]  = wf::json_t::array();
        std::set<std::string> known;
        for (const auto& [_, app] : apps)
        {
            if (known.insert(app->id).second)
            {
                reply["apps"].append(app->id);
            }
        }

        reply["cards"] = wf::json_t::array();
        if (shown)
        {
            reply["selected"] = (int)shown->selected;
            reply["output"]   = shown->output->to_string();
            for (size_t i = 0; i < shown->cards.size(); i++)
            {
                const auto& card = shown->cards[i];
                const auto place = shown->layout.card(i);
                wf::json_t one;
                one["window"]  = (int)card.front()->get_id();
                one["windows"] = (int)card.windows.size();
                one["name"]    = card.name;
                one["x"] = place.x + place.width / 2;
                one["y"] = place.y + place.height / 2;
                reply["cards"].append(one);
            }
        }

        return reply;
    };

    wf::key_callback on_next = [=] (auto) { return start(false); };
    wf::key_callback on_previous = [=] (auto) { return start(true); };

  public:
    void init() override
    {
        wf::get_core().bindings->add_key(next_key, &on_next);
        wf::get_core().bindings->add_key(previous_key, &on_previous);
        ipc->register_method("lux-switcher/app", on_app);
        ipc->register_method("lux-switcher/state", on_state);
    }

    void fini() override
    {
        close();
        wf::get_core().bindings->rem_binding(&on_next);
        wf::get_core().bindings->rem_binding(&on_previous);
        ipc->unregister_method("lux-switcher/app");
        ipc->unregister_method("lux-switcher/state");
    }
};
}

DECLARE_WAYFIRE_PLUGIN(lux_switcher_t);
