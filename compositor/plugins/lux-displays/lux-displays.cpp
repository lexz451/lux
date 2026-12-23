/*
 * Gives every screen its scale: the user's, from ~/.config/lux/displays.ini,
 * or one that suits its size and resolution (scale.cpp). Wayfire's own default
 * is 1 for all.
 *
 * Nothing on screen jumps: at login plugins load before the first frame and
 * the first app, and a screen plugged in gets its scale in the same step in
 * which Wayfire adds it.
 */
#include "scale.hpp"

#include <cerrno>
#include <climits>
#include <cmath>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <string>
#include <sys/inotify.h>
#include <unistd.h>

#include <wayfire/config-backend.hpp>
#include <wayfire/config/section.hpp>
#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/output-layout.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/util.hpp>
#include <wayfire/util/log.hpp>

static std::string env(const char *name)
{
    auto value = getenv(name);
    return value ? value : "";
}

static std::filesystem::path config_dir()
{
    auto config = env("XDG_CONFIG_HOME");
    return std::filesystem::path(config.empty() ? env("HOME") + "/.config" : config) / "lux";
}

static constexpr const char *CONFIG_FILE = "displays.ini";

// The monitor whatever it's plugged into, as sway and kanshi name it.
static std::string monitor_name(wlr_output *output)
{
    auto part = [] (const char *text) { return std::string(text ? text : "Unknown"); };
    return part(output->make) + " " + part(output->model) + " " + part(output->serial);
}

class lux_displays_t : public wf::plugin_interface_t
{
    wf::wl_listener_wrapper on_new_output;
    // Not at once: when Wayfire reads its options again, it frees the cursor's
    // pictures and hands over the new ones only when idle. Another scale in
    // between would use the freed ones. This runs after that.
    wf::wl_idle_call idle_set_scales;
    void set_scales_soon()
    {
        idle_set_scales.run_once([=] () { set_scales(); });
    }

    // Also a way to have displays.ini read again without the watch below.
    wf::signal::connection_t<wf::reload_config_signal> on_reload = [=] (auto) { set_scales_soon(); };
    int inotify = -1;
    wl_event_source *inotify_source = nullptr;

    void set_scales()
    {
        auto layout = wf::get_core().output_layout.get();
        auto config = layout->get_current_configuration();
        bool changed = false;
        for (auto& [output, state] : config)
        {
            auto section = wf::get_core().config_backend->get_output_section(output);
            auto option  = std::dynamic_pointer_cast<wf::config::option_t<double>>(
                section->get_option_or("scale"));
            // Set over Wayfire's IPC. Wayfire 0.11 locks that for good: nothing
            // unlocks it before Wayfire itself ends.
            if (!option || option->is_locked())
            {
                continue;
            }

            std::ifstream displays(config_dir() / CONFIG_FILE);
            std::ifstream wayfire(env("WAYFIRE_CONFIG_FILE"));
            auto scale = lux::scale_from_ini(displays, {monitor_name(output), output->name});
            if (!scale)
            {
                scale = lux::scale_from_ini(wayfire, {std::string("output:") + output->name});
            }

            const bool automatic = !scale;
            if (automatic)
            {
                scale = lux::automatic_scale({state.mode.width, state.mode.height,
                    output->phys_width, output->phys_height});
            }

            // As Wayfire's default too: it goes back to that when it reads
            // wayfire.ini again and finds no scale there.
            option->set_default_value_str(std::to_string(*scale));
            if (std::abs(option->get_value() - *scale) < 0.001)
            {
                continue;
            }

            LOGI("lux-displays: ", output->name, " (\"", monitor_name(output), "\", ",
                state.mode.width, "x", state.mode.height, ", ",
                output->phys_width, "x", output->phys_height, " mm): scale ", *scale,
                automatic ? "" : ", set by the user");
            option->set_value(*scale);
            if (state.source == wf::OUTPUT_IMAGE_SOURCE_SELF)
            {
                // In 1/120 steps and a float, exactly as Wayfire reads the
                // option, or it would see a change at the next reload.
                state.scale = (float)std::round(*scale * 120) / 120.0f;
                changed     = true;
            }
        }

        if (changed)
        {
            layout->apply_configuration(config);
        }
    }

    static int on_inotify(int fd, uint32_t, void *data)
    {
        alignas(inotify_event) char buffer[4096];
        bool ours = false;
        ssize_t length;
        while ((length = read(fd, buffer, sizeof(buffer))) > 0)
        {
            for (char *at = buffer; at < buffer + length;)
            {
                auto event = reinterpret_cast<inotify_event*>(at);
                ours |= event->len && !strcmp(event->name, CONFIG_FILE);
                at   += sizeof(inotify_event) + event->len;
            }
        }

        if (ours)
        {
            static_cast<lux_displays_t*>(data)->set_scales_soon();
        }

        return 0;
    }

    void watch_config()
    {
        inotify = inotify_init1(IN_CLOEXEC | IN_NONBLOCK);
        if ((inotify < 0) || (inotify_add_watch(inotify, config_dir().c_str(),
            IN_CLOSE_WRITE | IN_MOVED_TO | IN_MOVED_FROM | IN_DELETE) < 0))
        {
            LOGW("lux-displays: changes to ", CONFIG_FILE, " apply at the next login: ", strerror(errno));
            return;
        }

        inotify_source = wl_event_loop_add_fd(wf::get_core().ev_loop, inotify,
            WL_EVENT_READABLE, on_inotify, this);
    }

  public:
    void init() override
    {
        set_scales();
        // Wayfire listens to this too, since before: it has added the screen.
        on_new_output.set_callback([=] (void*) { set_scales(); });
        on_new_output.connect(&wf::get_core().backend->events.new_output);
        wf::get_core().connect(&on_reload);
        watch_config();
    }

    void fini() override
    {
        on_new_output.disconnect();
        on_reload.disconnect();
        idle_set_scales.disconnect();
        if (inotify_source)
        {
            wl_event_source_remove(inotify_source);
        }

        if (inotify >= 0)
        {
            close(inotify);
        }
    }
};

DECLARE_WAYFIRE_PLUGIN(lux_displays_t);
