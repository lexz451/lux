/*
 * What Wayfire's input-method-v1 plugin lacks for IBus, which types Chinese,
 * Japanese and Korean. Nothing here does anything without an input method.
 *
 * Passwords: when a program enables its text input, Wayfire tells the input
 * method, but what kind of field it is only at the program's next commit. The
 * first letter of a password would be composed as text by then, and be lost.
 * So the commit is announced once more right after the enabling: Wayfire then
 * sends the kind of field before it can send any key.
 *
 * X11 programs: IBus shows its candidates for them in an ordinary window, which
 * would take the keyboard from the program. That window gets no view here, only
 * its picture above the others: nothing that lists, focuses, moves or decorates
 * windows knows of it. Clicks still reach it.
 */
#include <algorithm>
#include <cmath>
#include <map>
#include <memory>

extern "C"
{
#include <wlr/types/wlr_xdg_shell.h>
}

#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/output.hpp>
#include <wayfire/output-layout.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/plugins/input-method-v1/input-method-v1.hpp>
#include <wayfire/scene-operations.hpp>
#include <wayfire/seat.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/toplevel-view.hpp>
#include <wayfire/unstable/translation-node.hpp>
#include <wayfire/unstable/wlr-surface-node.hpp>
#include <wayfire/unstable/wlr-view-events.hpp>
#include <wayfire/util.hpp>
#include <wayfire/workarea.hpp>

static constexpr const char *CANDIDATES = "ibus-ui-gtk3";
// Between the candidates and the edge of the window they're for.
static constexpr double MARGIN = 12;

// IBus's window with the candidates, while it's shown.
class candidates_t
{
    wlr_surface *surface;
    std::shared_ptr<wf::scene::translation_node_t> node;
    wf::output_t *output = nullptr;
    wf::wl_listener_wrapper on_commit;

  public:
    // Its listeners for the end are the plugin's to act on: they delete this.
    wf::wl_listener_wrapper on_unmap, on_destroy;

    candidates_t(wlr_surface *surface) : surface(surface)
    {
        node = std::make_shared<wf::scene::translation_node_t>();
        node->set_children_list({std::make_shared<wf::scene::wlr_surface_node_t>(surface, true)});
        // Or GTK draws it greyed out. Only its look: the keyboard stays away.
        if (auto toplevel = wlr_xdg_toplevel_try_from_wlr_surface(surface))
        {
            wlr_xdg_toplevel_set_activated(toplevel, true);
        }

        on_commit.set_callback([=] (void*) { place(); });
        on_commit.connect(&surface->events.commit);
        place();
    }

    ~candidates_t()
    {
        hide();
    }

    candidates_t(const candidates_t&) = delete;
    candidates_t& operator =(const candidates_t&) = delete;

    void hide()
    {
        if (output)
        {
            wf::scene::remove_child(node);
            output = nullptr;
        }
    }

    void output_goes(wf::output_t *going)
    {
        if (output == going)
        {
            hide();
        }
    }

    // At the bottom center of the window that's typed in: X11 programs tell
    // nobody on Wayland where their text cursor is.
    void place()
    {
        auto view   = wf::toplevel_cast(wf::get_core().seat->get_active_view());
        auto wanted = view && view->get_output() ? view->get_output() : wf::get_core().seat->get_active_output();
        if (!wanted)
        {
            hide();
            return;
        }

        auto area   = wanted->workarea->get_workarea();
        auto window = view && view->get_output() ? view->get_geometry() : area;
        // Without the shadow around it.
        wlr_box box{0, 0, surface->current.width, surface->current.height};
        if (auto xdg = wlr_xdg_surface_try_from_wlr_surface(surface); xdg && !wlr_box_empty(&xdg->geometry))
        {
            box = xdg->geometry;
        }

        const double right  = std::max<double>(area.x, area.x + area.width - box.width);
        const double bottom = std::max<double>(area.y, area.y + area.height - box.height);
        const double x = std::clamp<double>(window.x + (window.width - box.width) / 2, area.x, right);
        const double y = std::clamp<double>(window.y + window.height - box.height - MARGIN, area.y, bottom);
        wf::pointf_t offset{std::round(x) - box.x, std::round(y) - box.y};

        if (wanted != output)
        {
            hide();
            node->set_offset(offset);
            // Where Wayfire has input methods' own windows: above all, but
            // under the lock screen.
            wf::scene::add_front(wanted->node_for_layer(wf::scene::layer::UNMANAGED), node);
            output = wanted;
        } else if (auto old = node->get_offset(); (old.x != offset.x) || (old.y != offset.y))
        {
            wf::scene::damage_node(node, node->get_bounding_box());
            node->set_offset(offset);
            wf::scene::damage_node(node, node->get_bounding_box());
            wf::scene::update(node, wf::scene::update_flag::GEOMETRY);
        }
    }
};

class lux_input_method_t : public wf::plugin_interface_t
{
    struct text_input_t
    {
        wf::wl_listener_wrapper on_enable, on_destroy;
    };

    std::map<wlr_text_input_v3*, std::unique_ptr<text_input_t>> text_inputs;
    wf::wl_listener_wrapper on_new_text_input;

    // Wayfire's own listener was there first, as this plugin starts after it:
    // the input method knows of the text input already.
    static void tell_kind(wlr_text_input_v3 *input)
    {
        wl_signal_emit_mutable(&input->events.commit, input);
    }

    void add_text_input(wlr_text_input_v3 *input)
    {
        auto& listeners = text_inputs[input];
        listeners = std::make_unique<text_input_t>();
        listeners->on_enable.set_callback([=] (void*)
        {
            idle_tell.disconnect();
            tell_kind(input);
        });
        listeners->on_destroy.set_callback([=] (void*) { text_inputs.erase(input); });
        listeners->on_enable.connect(&input->events.enable);
        listeners->on_destroy.connect(&input->events.destroy);
    }

    // Those there are, and all to come. input-method-v1 makes their manager when
    // it's loaded, which may be after this plugin.
    void find_text_inputs()
    {
        auto manager = wf::get_core().protocols.text_input;
        if (!manager || on_new_text_input.is_connected())
        {
            return;
        }

        wlr_text_input_v3 *input;
        wl_list_for_each(input, &manager->text_inputs, link)
        {
            add_text_input(input);
        }

        on_new_text_input.set_callback([=] (void *data)
        {
            add_text_input(static_cast<wlr_text_input_v3*>(data));
        });
        on_new_text_input.connect(&manager->events.new_text_input);
    }

    // An input method that starts, or comes back after a crash, while a field
    // is in use already. Wayfire says so just before it tells the input method.
    // Where a program enabled the field, the listener above was faster.
    wf::wl_idle_call idle_tell;
    wf::signal::connection_t<wf::input_method_v1_activate_signal> on_activate = [=] (auto)
    {
        find_text_inputs();
        idle_tell.run_once([=] ()
        {
            for (auto& [input, _] : text_inputs)
            {
                if (input->current_enabled && input->focused_surface)
                {
                    // Only the one in use counts for Wayfire.
                    tell_kind(input);
                }
            }
        });
    };

    std::map<wlr_surface*, std::unique_ptr<candidates_t>> candidates;
    wf::signal::connection_t<wf::view_pre_map_signal> on_pre_map = [=] (wf::view_pre_map_signal *ev)
    {
        auto toplevel = dynamic_cast<wf::toplevel_view_interface_t*>(ev->view);
        if (ev->override_implementation || !toplevel || toplevel->parent || (ev->view->get_app_id() != CANDIDATES))
        {
            return;
        }

        ev->override_implementation = true;
        auto surface = ev->surface;
        auto& shown  = candidates[surface];
        shown = std::make_unique<candidates_t>(surface);
        auto gone = [=] (void*) { candidates.erase(surface); };
        shown->on_unmap.set_callback(gone);
        shown->on_destroy.set_callback(gone);
        shown->on_unmap.connect(&surface->events.unmap);
        shown->on_destroy.connect(&surface->events.destroy);
    };

    wf::signal::connection_t<wf::output_pre_remove_signal> on_output_goes = [=] (wf::output_pre_remove_signal *ev)
    {
        for (auto& [_, shown] : candidates)
        {
            shown->output_goes(ev->output);
        }
    };

  public:
    void init() override
    {
        wf::get_core().connect(&on_pre_map);
        wf::get_core().output_layout->connect(&on_output_goes);
        find_text_inputs();
        wf::get_core().connect(&on_activate);
    }

    void fini() override
    {
        on_pre_map.disconnect();
        on_output_goes.disconnect();
        on_activate.disconnect();
        on_new_text_input.disconnect();
        idle_tell.disconnect();
        text_inputs.clear();
        candidates.clear();
    }

    // As input-method-v1, which stays when it's taken off the list: without
    // this one, passwords would lose their first letter then.
    bool is_unloadable() override
    {
        return false;
    }

    // After input-method-v1, in whichever order they're listed.
    int get_order_hint() const override
    {
        return 1;
    }
};

DECLARE_WAYFIRE_PLUGIN(lux_input_method_t);
