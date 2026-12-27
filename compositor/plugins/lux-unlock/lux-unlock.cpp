// lux-unlock: after unlocking, the lock screen fades out instead of vanishing.
//
// Locking and unlocking stay Wayfire's own (its session-lock plugin): this only puts
// something on top. When the locker's surface on a screen goes away and Wayfire has
// already unlocked that screen, the surface's last picture stays there and fades.
// So nothing here can show the desktop earlier than Wayfire does:
//
// - Wayfire takes a screen's `inhibited` mark away only in its answer to the locker's
//   unlock request, and before the locker's surfaces go. A surface that goes while the
//   mark is there (the locker crashed, the screen was unplugged) gets no picture, and
//   Wayfire's own cover stays.
// - The picture has no input: that's the desktop's from the moment of unlocking, or a new
//   lock screen's.
// - A screen that's locked again loses the picture with its next frame.
//
// It also closes a gap of Wayfire 0.11: when a new locker takes over from one that
// crashed, Wayfire removes its own cover before the new one has drawn anything, and the
// desktop shows until it has. So there's a black cover under everything that belongs to
// the lock screen, drawn only while Wayfire has the screen locked. It's there from the
// start: Wayfire tells the locker that the screen is locked before it has drawn, and the
// computer may go to sleep on that.
#include <list>
#include <map>
#include <memory>

#include <wayfire/config/config-manager.hpp>
#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/option-wrapper.hpp>
#include <wayfire/output-layout.hpp>
#include <wayfire/output.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/render-manager.hpp>
#include <wayfire/scene-operations.hpp>
#include <wayfire/scene-render.hpp>
#include <wayfire/scene.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/unstable/wlr-surface-node.hpp>
#include <wayfire/util.hpp>
#include <wayfire/util/duration.hpp>

extern "C"
{
#include <wlr/types/wlr_session_lock_v1.h>
}

namespace
{
// The lock screen's last picture, over one whole screen. It has no input functions:
// input goes to what's below.
class picture_node_t : public wf::scene::node_t
{
    class render_instance_t : public wf::scene::simple_render_instance_t<picture_node_t>
    {
      public:
        using simple_render_instance_t::simple_render_instance_t;

        void render(const wf::scene::render_instruction_t& data) override
        {
            data.pass->add_texture(self->texture, data.target, self->get_bounding_box(),
                data.damage, self->alpha);
        }
    };

  public:
    wf::output_t *const output;
    const std::shared_ptr<wf::texture_t> texture;
    float alpha = 1.0;

    picture_node_t(wf::output_t *output, std::shared_ptr<wf::texture_t> texture) :
        node_t(false), output(output), texture(texture)
    {}

    void gen_render_instances(std::vector<wf::scene::render_instance_uptr>& instances,
        wf::scene::damage_callback push_damage, wf::output_t *shown_on) override
    {
        if (!shown_on || (shown_on == output))
        {
            instances.push_back(std::make_unique<render_instance_t>(this, push_damage, shown_on));
        }
    }

    wf::geometry_t get_bounding_box() override
    {
        return output->get_relative_geometry();
    }

    std::string stringify() const override
    {
        return "lux-unlock " + stringify_flags();
    }
};

// Black, over one whole screen, while that is locked. It's always in the scene, below all
// of the lock screen, and looks at the mark itself, so it can't stay after unlocking.
class cover_node_t : public wf::scene::node_t
{
    class render_instance_t : public wf::scene::simple_render_instance_t<cover_node_t>
    {
      public:
        using simple_render_instance_t::simple_render_instance_t;

        void schedule_instructions(std::vector<wf::scene::render_instruction_t>& instructions,
            const wf::render_target_t& target, wf::regionf_t& damage) override
        {
            if (self->covers())
            {
                simple_render_instance_t::schedule_instructions(instructions, target, damage);
                damage ^= self->get_bounding_box();
            }
        }

        void render(const wf::scene::render_instruction_t& data) override
        {
            data.pass->add_rect({0, 0, 0, 1}, data.target, self->get_bounding_box(), data.damage);
        }

        wf::scene::direct_scanout try_scanout(wf::output_t*) override
        {
            return self->covers() ? wf::scene::direct_scanout::OCCLUSION : wf::scene::direct_scanout::SKIP;
        }
    };

    bool was_locked = false;

  public:
    wf::output_t *const output;

    cover_node_t(wf::output_t *output) : node_t(false), output(output)
    {}

    bool covers() const
    {
        return output->is_inhibited();
    }

    // After anything that may have come with locking or unlocking.
    void look()
    {
        const bool locked = output->is_inhibited();
        if (locked != was_locked)
        {
            was_locked = locked;
            wf::scene::damage_node(shared_from_this(), get_bounding_box());
        }
    }

    void gen_render_instances(std::vector<wf::scene::render_instance_uptr>& instances,
        wf::scene::damage_callback push_damage, wf::output_t *shown_on) override
    {
        if (!shown_on || (shown_on == output))
        {
            instances.push_back(std::make_unique<render_instance_t>(this, push_damage, shown_on));
        }
    }

    // Clicks don't go to the desktop below it either.
    std::optional<wf::scene::input_node_t> find_node_at(const wf::pointf_t& at) override
    {
        if (!covers() || !(get_bounding_box() & at))
        {
            return {};
        }

        wf::scene::input_node_t result;
        result.node = this;
        result.local_coords = at;
        return result;
    }

    wf::geometry_t get_bounding_box() override
    {
        return output->get_layout_geometry();
    }

    std::string stringify() const override
    {
        return "lux-unlock cover " + stringify_flags();
    }
};

// Fades the picture on one screen, from its construction on. It's gone with this.
class fade_t
{
    std::shared_ptr<picture_node_t> picture;
    wf::animation::simple_animation_t progress;
    std::function<void()> on_end;
    wf::wl_timer<false> timeout;
    wf::wl_idle_call idle_end;

    wf::effect_hook_t before_frame = [=] ()
    {
        // Locked again: this frame already has none of it.
        const bool over = picture->output->is_inhibited() || !progress.running();
        picture->alpha = over ? 0.0 : (double)progress;
        wf::scene::damage_node(picture, picture->get_bounding_box());
        if (over)
        {
            // Not while the frame is being made.
            idle_end.run_once([=] () { on_end(); });
        }
    };

  public:
    fade_t(wf::output_t *output, std::shared_ptr<wf::texture_t> texture,
        std::shared_ptr<wf::config::option_t<wf::animation_description_t>> duration,
        std::function<void()> on_end) :
        picture(std::make_shared<picture_node_t>(output, texture)), progress(duration), on_end(on_end)
    {
        progress.animate(1, 0);
        wf::scene::add_front(output->node_for_layer(wf::scene::layer::LOCK), picture);
        output->render->add_effect(&before_frame, wf::OUTPUT_EFFECT_PRE);
        output->render->set_redraw_always();
        // Also if the screen is off and draws no frames.
        timeout.set_timeout(duration->get_value().length_ms + 100, [=] () { this->on_end(); });
    }

    ~fade_t()
    {
        picture->output->render->rem_effect(&before_frame);
        picture->output->render->set_redraw_always(false);
        wf::scene::damage_node(picture, picture->get_bounding_box());
        wf::scene::remove_child(picture);
    }

    fade_t(const fade_t&) = delete;
    fade_t& operator =(const fade_t&) = delete;
};

class lux_unlock_t : public wf::plugin_interface_t
{
    std::shared_ptr<wf::config::option_t<wf::animation_description_t>> duration;
    std::map<wf::output_t*, std::unique_ptr<fade_t>> fades;
    std::map<wf::output_t*, std::shared_ptr<cover_node_t>> covers;

    // The locker's surfaces, each until it's gone.
    struct lock_surface_t
    {
        std::shared_ptr<wf::scene::wlr_surface_node_t> node;
        wf::wl_listener_wrapper on_destroy;
    };

    std::map<wlr_session_lock_surface_v1*, std::unique_ptr<lock_surface_t>> surfaces;
    // Those whose listener may still be running.
    std::list<std::unique_ptr<lock_surface_t>> gone;
    std::list<std::unique_ptr<fade_t>> ended;
    wf::wl_idle_call idle_clean;

    void clean_later()
    {
        idle_clean.run_once([=] ()
        {
            gone.clear();
            ended.clear();
        });
    }

    // Wayfire's plugin shows a new surface of the locker by adding it to the scene.
    wf::signal::connection_t<wf::scene::root_node_update_signal> on_scene_update =
        [=] (wf::scene::root_node_update_signal *ev)
    {
        for (auto& [_, cover] : covers)
        {
            cover->look();
        }

        if (!(ev->flags & wf::scene::update_flag::CHILDREN_LIST))
        {
            return;
        }

        // Not Wayfire's own list: one that's being made is in it already, as a nullptr.
        for (auto& [output, _] : covers)
        {
            for (auto& node : output->node_for_layer(wf::scene::layer::LOCK)->get_children())
            {
                for (auto& child : node->get_children())
                {
                    watch(std::dynamic_pointer_cast<wf::scene::wlr_surface_node_t>(child));
                }
            }
        }
    };

    void add_cover(wf::output_t *output)
    {
        auto& cover = covers[output];
        cover = std::make_shared<cover_node_t>(output);
        cover->look();
        // Behind what the screens themselves have in the layer: the lock screens.
        wf::scene::add_back(wf::get_core().scene()->layers[(size_t)wf::scene::layer::LOCK], cover);
    }

    void watch(std::shared_ptr<wf::scene::wlr_surface_node_t> node)
    {
        auto surface = node ? node->get_surface() : nullptr;
        auto lock    = surface ? wlr_session_lock_surface_v1_try_from_wlr_surface(surface) : nullptr;
        if (!lock || surfaces.count(lock))
        {
            return;
        }

        auto& entry = surfaces[lock];
        entry = std::make_unique<lock_surface_t>();
        entry->node = node;
        entry->on_destroy.set_callback([=] (void*) { handle_gone(lock); });
        entry->on_destroy.connect(&lock->events.destroy);
    }

    void handle_gone(wlr_session_lock_surface_v1 *lock)
    {
        auto it   = surfaces.find(lock);
        auto node = it->second->node;
        it->second->on_destroy.disconnect();
        gone.push_back(std::move(it->second));
        surfaces.erase(it);
        clean_later();

        auto output = wf::get_core().output_layout->find_output(lock->output);
        if (!output || output->is_inhibited())
        {
            // Still locked, or no longer there.
            return;
        }

        const auto length = duration->get_value().length_ms;
        auto texture = length > 0 ? node->to_texture() : nullptr;
        if (texture)
        {
            fades.erase(output);
            fades[output] = std::make_unique<fade_t>(output, texture, duration,
                [=] () { end(output); });
        }
    }

    // From the fade itself, so it's freed later.
    void end(wf::output_t *output)
    {
        auto it = fades.find(output);
        if (it != fades.end())
        {
            ended.push_back(std::move(it->second));
            fades.erase(it);
            clean_later();
        }
    }

    wf::signal::connection_t<wf::output_added_signal> on_output_added = [=] (wf::output_added_signal *ev)
    {
        add_cover(ev->output);
    };

    wf::signal::connection_t<wf::output_pre_remove_signal> on_output_removed =
        [=] (wf::output_pre_remove_signal *ev)
    {
        ended.clear();
        fades.erase(ev->output);
        remove_cover(ev->output);
    };

    void remove_cover(wf::output_t *output)
    {
        auto it = covers.find(output);
        if (it != covers.end())
        {
            // Out of the map first: removing it from the scene is an update of that, too.
            auto cover = it->second;
            covers.erase(it);
            wf::scene::damage_node(cover, cover->get_bounding_box());
            wf::scene::remove_child(cover);
        }
    }

    wf::signal::connection_t<wf::core_shutdown_signal> on_shutdown = [=] (auto) { clear(); };

    void clear()
    {
        idle_clean.disconnect();
        on_scene_update.disconnect();
        fades.clear();
        ended.clear();
        surfaces.clear();
        gone.clear();
        while (!covers.empty())
        {
            remove_cover(covers.begin()->first);
        }
    }

  public:
    void init() override
    {
        duration = wf::get_core().config->get_option<wf::animation_description_t>("lux-unlock/duration");
        wf::get_core().scene()->connect(&on_scene_update);
        wf::get_core().output_layout->connect(&on_output_added);
        wf::get_core().output_layout->connect(&on_output_removed);
        for (auto output : wf::get_core().output_layout->get_outputs())
        {
            add_cover(output);
        }

        wf::get_core().connect(&on_shutdown);
    }

    void fini() override
    {
        clear();
    }
};
}

DECLARE_WAYFIRE_PLUGIN(lux_unlock_t);
