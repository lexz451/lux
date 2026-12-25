/*
 * Applies the user's settings for each screen, from ~/.config/lux/displays.ini:
 * scale, mode, position, turned, off, or another's picture. Without them a
 * screen gets a scale that suits its size and resolution (scale.cpp), where
 * Wayfire's default is 1 for all, and Wayfire's own choice for the rest.
 *
 * Nothing on screen jumps: at login plugins load before the first frame and
 * the first app, and a screen plugged in gets its settings in the same step in
 * which Wayfire adds it.
 *
 * At least one screen is always lit (settings.cpp). One that is off comes back
 * when the last other one is unplugged or its lid closes.
 *
 * One that shows another's picture (Wayfire's mirroring) has its own when that
 * one is gone, off, turned or covered by its lid.
 *
 * For the Displays page, by way of lux-bridge, it adds to Wayfire's IPC:
 *
 *   lux-displays/list    the screens, what they can do and what they have
 *   lux-displays/try     {"screens": {"DP-1": {"mode": ..., ...}, ...},
 *                         "seconds": 20, "test": false}
 *                        have these settings, in the file's words, without
 *                        writing them. Without a "keep" the old ones come back
 *                        by themselves. "test" only asks if it could work.
 *   lux-displays/keep    hold on to them for the moment it takes to write them
 *   lux-displays/reload  what is in the file holds, now
 */
#include "scale.hpp"
#include "settings.hpp"

#include <algorithm>
#include <cerrno>
#include <climits>
#include <cmath>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <map>
#include <string>
#include <sys/inotify.h>
#include <unistd.h>

#include <wayfire/config-backend.hpp>
#include <wayfire/config/section.hpp>
#include <wayfire/core.hpp>
#include <wayfire/input-device.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/output-layout.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/plugins/common/shared-core-data.hpp>
#include <wayfire/plugins/ipc/ipc-helpers.hpp>
#include <wayfire/plugins/ipc/ipc-method-repository.hpp>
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
// To write the file in, after "keep".
static constexpr uint32_t KEEP_SECONDS = 5;

static std::string text(const char *text, const char *otherwise = "")
{
    return text ? text : otherwise;
}

// The monitor whatever it's plugged into, as sway and kanshi name it.
static std::string monitor_name(wlr_output *output)
{
    auto name = text(output->make, "Unknown") + " " + text(output->model, "Unknown") + " " +
        text(output->serial, "Unknown");
    // The file's names have no space at the end.
    name.erase(name.find_last_not_of(" \t\r") + 1);
    return name;
}

static bool is_internal(wlr_output *output)
{
    std::string name = output->name;
    return !name.rfind("eDP", 0) || !name.rfind("LVDS", 0) || !name.rfind("DSI", 0);
}

static const std::map<std::string, wl_output_transform> TRANSFORMS = {
    {"normal", WL_OUTPUT_TRANSFORM_NORMAL},
    {"90", WL_OUTPUT_TRANSFORM_90},
    {"180", WL_OUTPUT_TRANSFORM_180},
    {"270", WL_OUTPUT_TRANSFORM_270},
    {"flipped", WL_OUTPUT_TRANSFORM_FLIPPED},
    {"90_flipped", WL_OUTPUT_TRANSFORM_FLIPPED_90},
    {"180_flipped", WL_OUTPUT_TRANSFORM_FLIPPED_180},
    {"270_flipped", WL_OUTPUT_TRANSFORM_FLIPPED_270},
};

using wanted_mode_t = wf::output_config::mode_t;
using position_t    = wf::output_config::position_t;

// What Wayfire makes of this mode (load_configured_state in its
// output-layout.cpp): the same, or it would change it at the next reload.
static wlr_output_mode find_mode(wlr_output *output, const wanted_mode_t& wanted)
{
    wlr_output_mode result{}, *mode, *best = nullptr;
    const bool any = !wlr_output_is_drm(output);
    if (wanted.get_type() == wf::output_config::MODE_RESOLUTION)
    {
        result.width   = wanted.get_width();
        result.height  = wanted.get_height();
        result.refresh = wanted.get_refresh();
        bool known = any;
        wl_list_for_each(mode, &output->modes, link)
        {
            known |= (mode->width == result.width) && (mode->height == result.height);
        }

        if (known)
        {
            return result;
        }
    }

    int fastest = 0;
    wl_list_for_each(mode, &output->modes, link)
    {
        fastest = std::max(fastest, mode->refresh);
    }

    wl_list_for_each(mode, &output->modes, link)
    {
        const auto larger = [&]
        {
            return !best || (mode->width * mode->height > best->width * best->height);
        };
        switch (wanted.get_type())
        {
          case wf::output_config::MODE_HIGHRES:
            best = larger() ? mode : best;
            break;

          case wf::output_config::MODE_HIGHRR:
            best = (mode->refresh == fastest) && larger() ? mode : best;
            break;

          default:
            best = !best && mode->preferred ? mode : best;
        }
    }

    if (!best && !wl_list_empty(&output->modes))
    {
        best = wl_container_of(output->modes.prev, best, link);
    }

    if (best)
    {
        return *best;
    }

    result.width   = output->width > 0 ? output->width : 1200;
    result.height  = output->height > 0 ? output->height : 720;
    result.refresh = std::max(output->refresh, 0);
    return result;
}

static lux::box_t box_of(const wf::output_state_t& state)
{
    const bool turned = state.transform & WL_OUTPUT_TRANSFORM_90;
    const int width   = turned ? state.mode.height : state.mode.width;
    const int height  = turned ? state.mode.width : state.mode.height;
    return {state.position.get_x(), state.position.get_y(), int(width / state.scale), int(height / state.scale)};
}

// Wayfire doesn't compare a mirror's mode.
static bool same(const wf::output_state_t& a, const wf::output_state_t& b)
{
    return (a == b) && ((a.source != wf::OUTPUT_IMAGE_SOURCE_MIRROR) || ((a.mode.width == b.mode.width) &&
        (a.mode.height == b.mode.height) && (a.mode.refresh == b.mode.refresh)));
}

class lux_displays_t : public wf::plugin_interface_t
{
    wf::shared_data::ref_ptr_t<wf::ipc::method_repository_t> ipc;
    wf::wl_listener_wrapper on_new_output;
    // Not at once: when Wayfire reads its options again, it frees the cursor's
    // pictures and hands over the new ones only when idle. Another scale in
    // between would use the freed ones. This runs after that.
    wf::wl_idle_call idle_apply;
    void apply_soon()
    {
        idle_apply.run_once([=] () { apply(); });
    }

    // Also a way to have displays.ini read again without the watch below.
    wf::signal::connection_t<wf::reload_config_signal> on_reload = [=] (auto) { apply_soon(); };
    // The last one lit may be gone.
    wf::signal::connection_t<wf::output_removed_signal> on_removed = [=] (auto) { apply_soon(); };
    // A screen that was dark, to save power, while its settings changed.
    wf::signal::connection_t<wf::output_layout_configuration_changed_signal> on_changed = [=] (auto)
    {
        if (waiting)
        {
            apply_soon();
        }
    };
    bool waiting = false;

    bool lid_closed = false;
    wf::signal::connection_t<wf::switch_signal> on_switch = [=] (wf::switch_signal *ev)
    {
        // A tablet's keyboard is a switch too. Wayfire doesn't say which it is.
        std::string name = text(ev->device->get_wlr_handle()->name);
        if ((name.find("Lid") != std::string::npos) || (name.find("lid") != std::string::npos))
        {
            lid_closed = ev->state;
            apply_soon();
        }
    };

    int inotify = -1;
    wl_event_source *inotify_source = nullptr;

    // What the Displays page tries, by the screen's connector.
    std::map<std::string, lux::settings_t> trial;
    wf::wl_timer<false> trial_end;

    // The connector goes first where the monitor's name is another one's too.
    std::vector<std::string> sections(wlr_output *output, const wf::output_configuration_t& all)
    {
        auto name  = monitor_name(output);
        auto same  = [&] (auto& other) { return monitor_name(other.first) == name; };
        bool twins = std::count_if(all.begin(), all.end(), same) > 1;
        return twins ? std::vector<std::string>{output->name, name} :
               std::vector<std::string>{name, output->name};
    }

    lux::settings_t settings_for(wlr_output *output, const wf::output_configuration_t& all)
    {
        lux::settings_t settings;
        if (auto tried = trial.find(output->name); tried != trial.end())
        {
            settings = tried->second;
        }

        std::ifstream displays(config_dir() / CONFIG_FILE);
        std::ifstream wayfire(env("WAYFIRE_CONFIG_FILE"));
        settings.fill(lux::read_ini(displays, sections(output, all)));
        settings.fill(lux::read_ini(wayfire, {std::string("output:") + output->name}, true));
        return settings;
    }

    // As Wayfire's default too: it goes back to that when it reads wayfire.ini
    // again and finds nothing there. False if it was set over Wayfire's IPC:
    // Wayfire 0.11 locks that for good.
    static bool set_option(wlr_output *output, const char *name, const std::string& value)
    {
        auto section = wf::get_core().config_backend->get_output_section(output);
        auto option  = section->get_option_or(name);
        if (!option || option->is_locked())
        {
            return false;
        }

        option->set_default_value_str(value);
        if (option->get_value_str() != option->get_default_value_str())
        {
            option->set_value_str(value);
        }

        return true;
    }

    struct screen_t
    {
        lux::settings_t settings;
        wf::output_state_t state;
        // The one whose picture it shows, null for its own.
        wlr_output *mirror = nullptr;
    };

    // By connector first: twins have the same name.
    static std::optional<size_t> find_screen(const std::vector<wlr_output*>& screens, const std::string& name)
    {
        for (bool connector : {true, false})
        {
            for (size_t i = 0; i < screens.size(); i++)
            {
                if ((connector ? screens[i]->name : monitor_name(screens[i])) == name)
                {
                    return i;
                }
            }
        }

        return {};
    }

    // Make @state that of a screen with the picture of @source.
    static void show(wlr_output *output, wlr_output *source, const wf::output_state_t& picture,
        const lux::settings_t& settings, wf::output_state_t& state)
    {
        state.mirror_from = source->name;
        state.position    = position_t{};
        // One that's dark to save power stays so until it's lit.
        if (state.source != wf::OUTPUT_IMAGE_SOURCE_DPMS)
        {
            state.source = wf::OUTPUT_IMAGE_SOURCE_MIRROR;
        }

        if (settings.mode)
        {
            return;
        }

        std::vector<wlr_output_mode*> modes;
        std::vector<lux::resolution_t> sizes;
        wlr_output_mode *mode;
        wl_list_for_each(mode, &output->modes, link)
        {
            modes.push_back(mode);
            sizes.push_back({mode->width, mode->height});
        }

        if (auto best = lux::same_shape(sizes, {picture.mode.width, picture.mode.height}))
        {
            state.mode = *modes[*best];
        }
    }

    // What the settings make of all screens together.
    std::map<wlr_output*, screen_t> plan(const wf::output_configuration_t& current)
    {
        std::map<wlr_output*, screen_t> screens;
        // By name: the order in which one is chosen to stay lit.
        std::vector<wlr_output*> order;
        for (auto& [output, state] : current)
        {
            auto& screen = screens[output];
            screen.state    = state;
            screen.settings = settings_for(output, current);
            order.push_back(output);
        }

        std::sort(order.begin(), order.end(), [] (auto a, auto b)
        {
            return strcmp(a->name, b->name) < 0;
        });
        std::vector<lux::wish_t> wishes;
        for (auto output : order)
        {
            wishes.push_back({screens[output].settings.off.value_or(false), lid_closed && is_internal(output)});
        }

        auto lit = lux::lit(wishes);
        std::vector<lux::picture_t> wanted;
        for (size_t i = 0; i < order.size(); i++)
        {
            auto output = order[i];
            auto& [settings, state, _] = screens[output];
            wanted.push_back({lit[i], settings.transform.value_or("normal") != "normal",
                find_screen(order, settings.mirror.value_or("none"))});
            auto mode = wf::option_type::from_string<wanted_mode_t>(settings.mode.value_or("auto"));
            state.mode = find_mode(output, mode.value_or(wanted_mode_t{wf::output_config::MODE_AUTO}));
            state.transform = TRANSFORMS.at(settings.transform.value_or("normal"));
            const double scale = settings.scale.value_or(lux::automatic_scale({
                state.mode.width, state.mode.height, output->phys_width, output->phys_height}));
            // In 1/120 steps and a float, exactly as Wayfire reads the
            // option, or it would see a change at the next reload.
            settings.scale = scale;
            state.scale    = (float)std::round(scale * 120) / 120.0f;
            auto position = wf::option_type::from_string<position_t>(settings.position.value_or("auto"));
            state.position = position.value_or(position_t{});
            if (!lit[i])
            {
                state.source = wf::OUTPUT_IMAGE_SOURCE_NONE;
                continue;
            }

            if (state.source != wf::OUTPUT_IMAGE_SOURCE_DPMS)
            {
                state.source = wf::OUTPUT_IMAGE_SOURCE_SELF;
            }
        }

        auto pictures = lux::pictures(wanted);
        std::vector<lux::box_t> placed;
        for (size_t i = 0; i < order.size(); i++)
        {
            auto& [settings, state, mirror] = screens[order[i]];
            if (pictures[i] != i)
            {
                mirror = order[pictures[i]];
                show(order[i], mirror, screens[mirror].state, settings, state);
            } else if (lit[i] && !state.position.is_automatic_position())
            {
                placed.push_back(box_of(state));
            }
        }

        // Places from another set of screens, or another scale: next to each
        // other then, as Wayfire does without any.
        if (!lux::fits_together(placed))
        {
            for (auto output : order)
            {
                screens[output].state.position = position_t{};
            }
        }

        return screens;
    }

    void apply()
    {
        auto layout  = wf::get_core().output_layout.get();
        auto current = layout->get_current_configuration();
        auto config  = current;
        bool changed = false;
        waiting = false;
        for (auto& [output, screen] : plan(current))
        {
            auto& wanted = screen.state;
            const bool off = wanted.source == wf::OUTPUT_IMAGE_SOURCE_NONE;
            auto position  = wf::option_type::to_string(wanted.position);
            bool ours = set_option(output, "scale", std::to_string(*screen.settings.scale));
            ours &= set_option(output, "mode", off ? "off" :
                screen.mirror ? std::string("mirror ") + screen.mirror->name :
                screen.settings.mode.value_or("auto"));
            ours &= set_option(output, "position", position);
            ours &= set_option(output, "transform", screen.settings.transform.value_or("normal"));
            if (!ours)
            {
                continue;
            }

            if (wanted.source == wf::OUTPUT_IMAGE_SOURCE_DPMS)
            {
                // Dark to save power, as when locked: changing it now would
                // light it up. Once it's lit again.
                waiting |= screen.mirror || !(wanted.mode.width == config[output].mode.width &&
                    wanted.mode.height == config[output].mode.height &&
                    wanted.mode.refresh == config[output].mode.refresh &&
                    wanted.scale == config[output].scale &&
                    wanted.position == config[output].position &&
                    wanted.transform == config[output].transform);
                continue;
            }

            if (!same(wanted, config[output]))
            {
                // Not the monitor's name, which has its serial number.
                LOGI("lux-displays: ", output->name, " (", wanted.mode.width, "x", wanted.mode.height, ", ",
                    output->phys_width, "x", output->phys_height, " mm): ",
                    off ? "off" : screen.mirror ? std::string("picture of ") + screen.mirror->name :
                    "scale " + std::to_string(wanted.scale));
                config[output] = wanted;
                changed = true;
            }
        }

        if (changed)
        {
            layout->apply_configuration(config);
        }
    }

    void end_trial()
    {
        trial.clear();
        trial_end.disconnect();
    }

    // The screens that didn't take what Wayfire was told to give them.
    // Wayfire only logs that.
    std::string refused()
    {
        std::string names;
        auto current = wf::get_core().output_layout->get_current_configuration();
        for (auto& [output, state] : current)
        {
            const bool same = output->enabled && (output->width == state.mode.width) &&
                (output->height == state.mode.height) &&
                (wl_list_empty(&output->modes) || !state.mode.refresh || !output->current_mode ||
                    // Wayfire takes the nearest there is.
                    (std::abs(output->refresh - state.mode.refresh) < 1000));
            // A mirror is as dark as its source.
            auto from = [&, &state = state] (auto& other) { return other.first->name == state.mirror_from; };
            auto source = std::find_if(current.begin(), current.end(), from);
            const bool lit = (state.source == wf::OUTPUT_IMAGE_SOURCE_SELF) ||
                ((state.source == wf::OUTPUT_IMAGE_SOURCE_MIRROR) && (source != current.end()) &&
                    (source->second.source == wf::OUTPUT_IMAGE_SOURCE_SELF));
            if (lit && !same)
            {
                names += (names.empty() ? "" : ", ") + std::string(output->name);
            }
        }

        return names;
    }

    // Whether the driver would take it, without showing anything.
    static bool would_take(wlr_output *output, const wf::output_state_t& wanted)
    {
        if (wl_list_empty(&output->modes))
        {
            return true;
        }

        wlr_output_mode *mode, *best = nullptr;
        wl_list_for_each(mode, &output->modes, link)
        {
            if ((mode->width == wanted.mode.width) && (mode->height == wanted.mode.height) &&
                (!wanted.mode.refresh || (std::abs(mode->refresh - wanted.mode.refresh) < 1000)))
            {
                best = mode;
                break;
            }
        }

        if (!best || (output->enabled && (output->current_mode == best)))
        {
            return best;
        }

        wlr_output_state state;
        wlr_output_state_init(&state);
        wlr_output_state_set_enabled(&state, true);
        wlr_output_state_set_mode(&state, best);
        bool taken = wlr_output_test_state(output, &state);
        wlr_output_state_finish(&state);
        return taken;
    }

    wf::ipc::method_callback on_try = [=] (const wf::json_t& data) -> wf::json_t
    {
        if (!data.has_member("screens") || !data["screens"].is_object())
        {
            return wf::ipc::json_error("no screens");
        }

        auto layout  = wf::get_core().output_layout.get();
        auto current = layout->get_current_configuration();
        std::map<std::string, lux::settings_t> wanted;
        for (auto& name : data["screens"].get_member_names())
        {
            auto known = [&] (auto& screen) { return screen.first->name == name; };
            if (std::none_of(current.begin(), current.end(), known))
            {
                return wf::ipc::json_error("no screen " + name);
            }

            for (auto& key : data["screens"][name].get_member_names())
            {
                auto value = data["screens"][name][key];
                if (!value.is_string() || !wanted[name].set(key, value.as_string()))
                {
                    return wf::ipc::json_error(name + ": not a valid " + key);
                }
            }
        }

        auto before = std::move(trial);
        trial = wanted;
        auto planned = plan(current);
        std::string problem;
        for (auto& [output, screen] : planned)
        {
            const bool lit = screen.state.source != wf::OUTPUT_IMAGE_SOURCE_NONE;
            auto asked = wanted.find(output->name);
            if (lit && screen.settings.off.value_or(false))
            {
                problem = "no screen would be on";
            } else if (lit && !screen.mirror && (asked != wanted.end()) &&
                       (asked->second.mirror.value_or("none") != "none"))
            {
                problem = std::string(output->name) + " can't show the picture of " + *asked->second.mirror;
            } else if (lit && !would_take(output, screen.state))
            {
                problem = std::string(output->name) + " refused";
            }
        }

        if (!problem.empty() || (data.has_member("test") && data["test"].is_bool() && data["test"].as_bool()))
        {
            trial = std::move(before);
            return problem.empty() ? wf::ipc::json_ok() : wf::ipc::json_error(problem);
        }

        auto seconds = std::clamp<uint64_t>(
            wf::ipc::json_get_optional_uint64(data, "seconds").value_or(20), 1, 120);
        trial_end.disconnect();
        trial_end.set_timeout(seconds * 1000, [=] ()
        {
            LOGI("lux-displays: nobody kept the new settings: back to the old ones");
            end_trial();
            apply_soon();
        });
        apply();
        if (auto names = refused(); !names.empty())
        {
            end_trial();
            apply();
            return wf::ipc::json_error(names + " refused");
        }

        return wf::ipc::json_ok();
    };

    wf::ipc::method_callback on_keep = [=] (const wf::json_t&) -> wf::json_t
    {
        if (!trial_end.is_connected())
        {
            return wf::ipc::json_error("the old settings are back already");
        }

        trial_end.disconnect();
        trial_end.set_timeout(KEEP_SECONDS * 1000, [=] ()
        {
            end_trial();
            apply_soon();
        });
        return wf::ipc::json_ok();
    };

    wf::ipc::method_callback on_reload_call = [=] (const wf::json_t&) -> wf::json_t
    {
        end_trial();
        apply();
        return wf::ipc::json_ok();
    };

    wf::ipc::method_callback on_list = [=] (const wf::json_t&) -> wf::json_t
    {
        auto layout  = wf::get_core().output_layout.get();
        auto current = layout->get_current_configuration();
        auto result  = wf::ipc::json_ok();
        auto screens = wf::json_t::array();
        auto planned = plan(current);
        for (auto& [output, state] : current)
        {
            wf::json_t screen;
            screen["name"]     = std::string(output->name);
            screen["make"]     = text(output->make);
            screen["model"]    = text(output->model);
            screen["serial"]   = text(output->serial);
            screen["internal"] = is_internal(output);
            screen["width_mm"]  = output->phys_width;
            screen["height_mm"] = output->phys_height;
            // The connector of the one whose picture it shows.
            const bool mirrors = state.source == wf::OUTPUT_IMAGE_SOURCE_MIRROR;
            screen["mirror"]   = mirrors ? state.mirror_from : "";
            // Also while it's dark to save power.
            screen["on"] = mirrors || (state.source & wf::OUTPUT_IMAGE_SOURCE_SELF);

            // Where to write its settings: by monitor, if that can be told
            // from others, or where they are already.
            auto name    = monitor_name(output);
            auto by      = sections(output, current);
            std::ifstream displays(config_dir() / CONFIG_FILE);
            // A section can't have these in its name.
            const bool sayable = std::none_of(name.begin(), name.end(), [] (unsigned char c)
            {
                return (c == '[') || (c == ']') || (c < ' ') || (c == 127);
            });
            const bool monitor = sayable && (by.front() == name) &&
                (!text(output->serial).empty() || lux::has_section(displays, name));
            screen["section"] = monitor ? name : std::string(output->name);

            wlr_box box{};
            auto shown = layout->find_output(mirrors ? state.mirror_from : std::string(output->name));
            if (shown)
            {
                wlr_output_layout_get_box(layout->get_handle(), shown->handle, &box);
            }

            screen["x"] = box.x;
            screen["y"] = box.y;
            // Of one that is off, what it would have.
            auto& has = screen["on"].as_bool() ? state : planned[output].state;
            screen["width"]     = has.mode.width;
            screen["height"]    = has.mode.height;
            screen["refresh"]   = output->enabled ? output->refresh : has.mode.refresh;
            screen["scale"]     = has.scale;
            screen["transform"] = (int)has.transform;

            auto modes = wf::json_t::array();
            auto add   = [&] (int width, int height, int refresh, bool preferred)
            {
                wf::json_t mode;
                mode["width"]     = width;
                mode["height"]    = height;
                mode["refresh"]   = refresh;
                mode["preferred"] = preferred;
                mode["scale"]     = lux::automatic_scale({width, height, output->phys_width, output->phys_height});
                auto scales = wf::json_t::array();
                for (double scale : lux::scales(width, height))
                {
                    scales.append(scale);
                }

                mode["scales"] = scales;
                modes.append(mode);
            };
            wlr_output_mode *mode;
            wl_list_for_each(mode, &output->modes, link)
            {
                add(mode->width, mode->height, mode->refresh, mode->preferred);
            }

            // A nested or virtual one has none.
            if (wl_list_empty(&output->modes))
            {
                add(has.mode.width, has.mode.height, output->refresh, true);
            }

            screen["modes"] = modes;
            screens.append(screen);
        }

        result["screens"] = screens;
        return result;
    };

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
            static_cast<lux_displays_t*>(data)->apply_soon();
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
        apply();
        // Wayfire listens to this too, since before: it has added the screen.
        on_new_output.set_callback([=] (void*) { apply(); });
        on_new_output.connect(&wf::get_core().backend->events.new_output);
        wf::get_core().connect(&on_reload);
        wf::get_core().connect(&on_switch);
        wf::get_core().output_layout->connect(&on_removed);
        wf::get_core().output_layout->connect(&on_changed);
        ipc->register_method("lux-displays/list", on_list);
        ipc->register_method("lux-displays/try", on_try);
        ipc->register_method("lux-displays/keep", on_keep);
        ipc->register_method("lux-displays/reload", on_reload_call);
        watch_config();
    }

    void fini() override
    {
        for (auto method : {"list", "try", "keep", "reload"})
        {
            ipc->unregister_method(std::string("lux-displays/") + method);
        }

        on_new_output.disconnect();
        on_reload.disconnect();
        on_switch.disconnect();
        on_removed.disconnect();
        on_changed.disconnect();
        idle_apply.disconnect();
        trial_end.disconnect();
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
