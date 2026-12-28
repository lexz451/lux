/*
 * Windows shrink into their app's icon in the dock when they're minimized, and
 * grow out of it.
 *
 * Wayfire's zoom animation goes to a view's "minimize hint". The protocol for it
 * (wlr-foreign-toplevel-management) needs a surface of the same connection, which the dock
 * doesn't have: GTK draws its window, and a connection of its own lists the
 * windows. Without a hint windows shrink into their own middle. So the dock tells
 * this plugin, over Wayfire's IPC:
 *
 *   lux-minimize/targets {"screen": "eDP-1", "size": 48,
 *       "targets": [{"app-id": "org.gnome.Nautilus", "x": 640, "up": 42}]}
 *
 * with the middle of each icon, from the left and the bottom edge of the screen.
 * A window the dock said nothing about goes to the middle of the bottom edge.
 *
 * Hints are set ahead, not when a window is minimized: the animation may hear of
 * that first.
 */
#include <map>
#include <string>

#include <wayfire/core.hpp>
#include <wayfire/output-layout.hpp>
#include <wayfire/output.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/plugins/common/shared-core-data.hpp>
#include <wayfire/plugins/ipc/ipc-helpers.hpp>
#include <wayfire/plugins/ipc/ipc-method-repository.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/toplevel-view.hpp>
#include <wayfire/view.hpp>

static constexpr int DEFAULT_SIZE = 48;

struct target_t
{
    int x, up;
};

struct dock_t
{
    int size = DEFAULT_SIZE;
    std::map<std::string, target_t> targets;
};

class lux_minimize_t : public wf::plugin_interface_t
{
    wf::shared_data::ref_ptr_t<wf::ipc::method_repository_t> ipc;
    // By the screen's name.
    std::map<std::string, dock_t> docks;

    void aim(wayfire_view any)
    {
        auto view = wf::toplevel_cast(any);
        if (!view || !view->get_output())
        {
            return;
        }

        const auto screen = view->get_output()->get_screen_size();
        target_t target{int(screen.width / 2), DEFAULT_SIZE / 2};
        int size = DEFAULT_SIZE;
        auto dock = docks.find(view->get_output()->to_string());
        if (dock != docks.end())
        {
            size = dock->second.size;
            auto found = dock->second.targets.find(view->get_app_id());
            if (found != dock->second.targets.end())
            {
                target = found->second;
            }
        }

        view->set_minimize_hint({target.x - size / 2,
            int(screen.height) - target.up - size / 2, size, size});
    }

    void aim_all()
    {
        for (auto& view : wf::get_core().get_all_views())
        {
            aim(view);
        }
    }

    wf::ipc::method_callback on_targets = [=] (const wf::json_t& data) -> wf::json_t
    {
        const auto screen = wf::ipc::json_get_string(data, "screen");
        dock_t dock;
        dock.size = wf::ipc::json_get_int64(data, "size");
        if ((dock.size <= 0) || (dock.size > 1024))
        {
            return wf::ipc::json_error("no such size");
        }

        if (!data.has_member("targets") || !data["targets"].is_array())
        {
            return wf::ipc::json_error("targets: a list is needed");
        }

        const auto& targets = data["targets"];
        for (size_t i = 0; i < targets.size(); i++)
        {
            const auto& target = targets[i];
            dock.targets[wf::ipc::json_get_string(target, "app-id")] = {
                int(wf::ipc::json_get_int64(target, "x")),
                int(wf::ipc::json_get_int64(target, "up")),
            };
        }

        docks[screen] = std::move(dock);
        aim_all();
        return wf::ipc::json_ok();
    };

    wf::signal::connection_t<wf::view_mapped_signal> on_mapped = [=] (wf::view_mapped_signal *ev)
    {
        aim(ev->view);
    };

    wf::signal::connection_t<wf::view_app_id_changed_signal> on_app_id =
        [=] (wf::view_app_id_changed_signal *ev)
    {
        aim(ev->view);
    };

    wf::signal::connection_t<wf::view_set_output_signal> on_output = [=] (wf::view_set_output_signal *ev)
    {
        aim(ev->view);
    };

    // Another mode or scale: the bottom edge is elsewhere.
    wf::signal::connection_t<wf::output_layout_configuration_changed_signal> on_layout = [=] (auto)
    {
        aim_all();
    };

  public:
    void init() override
    {
        ipc->register_method("lux-minimize/targets", on_targets);
        wf::get_core().connect(&on_mapped);
        wf::get_core().connect(&on_app_id);
        wf::get_core().connect(&on_output);
        wf::get_core().output_layout->connect(&on_layout);
        aim_all();
    }

    void fini() override
    {
        ipc->unregister_method("lux-minimize/targets");
        on_mapped.disconnect();
        on_app_id.disconnect();
        on_output.disconnect();
        on_layout.disconnect();
    }
};

DECLARE_WAYFIRE_PLUGIN(lux_minimize_t);
