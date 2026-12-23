#include "window-source.hpp"

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <sys/stat.h>

#include <drm_fourcc.h>
#include <wayfire/core.hpp>
#include <wayfire/debug.hpp>
#include <wayfire/output.hpp>
#include <wayfire/render.hpp>
#include <wayfire/scene-operations.hpp>
#include <wayfire/scene-render.hpp>

extern "C"
{
#include <wlr/interfaces/wlr_ext_image_capture_source_v1.h>
#include <wlr/render/drm_format_set.h>
#include <wlr/render/interface.h>
#include <wlr/render/pass.h>
#include <wlr/types/wlr_ext_foreign_toplevel_list_v1.h>
#include <wlr/types/wlr_ext_image_copy_capture_v1.h>
}

namespace lux
{
/** At most this often, in milliseconds: 60 a second. */
static constexpr int64_t FRAME_TIME = 16;

static void copy_window(wlr_ext_image_capture_source_v1 *source,
    wlr_ext_image_copy_capture_frame_v1 *frame, wlr_ext_image_capture_source_v1_frame_event*);

class window_source_t
{
  public:
    // First, so that wlroots' pointer to it is one to the whole.
    struct base_t
    {
        wlr_ext_image_capture_source_v1 source;
        window_source_t *self;
    } base;

    window_source_t(wayfire_toplevel_view view) : view(view)
    {
        static const wlr_ext_image_capture_source_v1_interface impl = {
            .start = [] (auto *source, bool cursor) { from(source)->start(cursor); },
            .stop  = [] (auto *source) { from(source)->stop(); },
            .request_frame = [] (auto *source, bool schedule)
            {
                from(source)->request_frame(schedule);
            },
            .copy_frame = copy_window,
            .get_pointer_cursor = nullptr,
        };
        wlr_ext_image_capture_source_v1_init(&base.source, &impl);
        base.self = this;
        add_formats();
        set_size();

        on_set_output = [=] (auto)
        {
            if (started)
            {
                watch();
            }
        };
        view->connect(&on_set_output);
    }

    ~window_source_t()
    {
        // Tells who captures it that it has ended.
        wlr_ext_image_capture_source_v1_finish(&base.source);
    }

    static window_source_t *from(wlr_ext_image_capture_source_v1 *source)
    {
        return reinterpret_cast<base_t*>(source)->self;
    }

    void copy_frame(wlr_ext_image_copy_capture_frame_v1 *frame)
    {
        if (wlr_ext_image_copy_capture_frame_v1_copy_buffer(frame, buffer.get_buffer(),
            wf::get_core().renderer))
        {
            timespec now;
            clock_gettime(CLOCK_MONOTONIC, &now);
            wlr_ext_image_copy_capture_frame_v1_ready(frame, WL_OUTPUT_TRANSFORM_NORMAL, &now);
        }
    }

  private:
    wayfire_toplevel_view view;
    int started = 0;
    bool with_cursor = false;
    /** Someone waits for a frame, even if nothing has changed. */
    bool wanted = false;

    wf::auxilliary_buffer_t buffer;
    std::unique_ptr<wf::scene::render_instance_manager_t> instances;
    /** What has changed since the last frame, in the window's coordinates. */
    wf::regionf_t damage;
    /** Where the window was in those coordinates, and at which scale it was drawn. */
    wf::geometry_t drawn_at = {0, 0, 0, 0};
    float drawn_scale = 0;
    int64_t last_frame = 0;
    wf::wl_timer<false> timer;

    /** Where the pointer was drawn, or will be with the next frame. */
    wf::geometry_t cursor_at = {0, 0, 0, 0};
    wf::signal::connection_t<wf::view_set_output_signal> on_set_output;
    wf::signal::connection_t<wf::post_input_event_signal<wlr_pointer_motion_event>> on_motion =
        [=] (auto) { cursor_moved(); };
    wf::signal::connection_t<wf::post_input_event_signal<wlr_pointer_motion_absolute_event>>
    on_motion_absolute = [=] (auto) { cursor_moved(); };

    void start(bool cursor)
    {
        with_cursor |= cursor;
        if (started++ == 0)
        {
            set_size();
            wf::get_core().connect(&on_motion);
            wf::get_core().connect(&on_motion_absolute);
            watch();
        }
    }

    void stop()
    {
        if (--started == 0)
        {
            on_motion.disconnect();
            on_motion_absolute.disconnect();
            timer.disconnect();
            instances.reset();
            buffer.free();
            with_cursor = wanted = false;
        }
    }

    /**
     * Draw it from now on, all of it first. Without a screen there's nothing to
     * draw it for: it begins again when the window gets one.
     */
    void watch()
    {
        instances.reset();
        if (!view->get_output())
        {
            return;
        }

        auto everything = wf::regionf_t{wf::geometry_t{-1e6, -1e6, 2e6, 2e6}};
        instances = std::make_unique<wf::scene::render_instance_manager_t>(
            std::vector<wf::scene::node_ptr>{view->get_surface_root_node()},
            [=] (const wf::regionf_t& region)
        {
            damage |= region;
            schedule();
        }, view->get_output());
        // As if nothing covered it, so that the program goes on drawing.
        instances->set_visibility_region(everything);
        // A hidden program waits for the next frame before it draws, and a
        // screen on which nothing changes has none.
        wlr_output_schedule_frame(view->get_output()->handle);
        damage = everything;
        schedule();
    }

    void request_frame(bool schedule_frame)
    {
        wanted |= schedule_frame;
        schedule();
    }

    void schedule()
    {
        if (!started || timer.is_connected() || (damage.empty() && !wanted))
        {
            return;
        }

        int64_t wait = last_frame + FRAME_TIME - wf::get_current_time();
        timer.set_timeout(std::clamp<int64_t>(wait, 1, FRAME_TIME), [=] () { draw(); });
    }

    /**
     * The picture's size is the window's when capturing starts, and stays:
     * xdg-desktop-portal-wlr 0.9.0 sends nothing more once it has changed.
     */
    void set_size()
    {
        auto box    = view->get_geometry();
        float scale = view->get_output() ? view->get_output()->handle->scale : 1.0;
        base.source.width  = std::max(1.0, std::ceil(box.width * scale));
        base.source.height = std::max(1.0, std::ceil(box.height * scale));
    }

    /** All of the window in the middle of the picture, scaled down if it has grown. */
    wf::render_target_t fit(wf::geometry_t box)
    {
        double width = base.source.width, height = base.source.height;
        double scale = view->get_output()->handle->scale;
        // The size at the start was rounded up.
        if ((std::ceil(box.width * scale) > width) || (std::ceil(box.height * scale) > height))
        {
            scale = std::min(width / box.width, height / box.height);
        }

        double left = std::floor((width - box.width * scale) / 2);
        double top  = std::floor((height - box.height * scale) / 2);
        wf::render_target_t target{buffer};
        target.scale    = scale;
        target.geometry = {box.x - std::max(left, 0.0) / scale, box.y - std::max(top, 0.0) / scale,
            width / scale, height / scale};
        return target;
    }

    void draw()
    {
        auto box = view->get_geometry();
        if (!view->get_output() || !instances || (box.width <= 0) || (box.height <= 0))
        {
            return;
        }

        auto result = buffer.allocate({(int)base.source.width, (int)base.source.height});
        if (result == wf::buffer_reallocation_result_t::FAILED)
        {
            return;
        }

        auto target = fit(box);
        wf::region_t changed;
        if ((result == wf::buffer_reallocation_result_t::REALLOCATED) || (box != drawn_at) ||
            (target.scale != drawn_scale))
        {
            clear();
            damage  |= box;
            changed |= wlr_box{0, 0, (int)base.source.width, (int)base.source.height};
        }

        drawn_at    = box;
        drawn_scale = target.scale;
        if (!damage.empty() && (target.scale != view->get_output()->handle->scale))
        {
            // Scaled, what has changed blends into the pixels next to it.
            damage |= box;
        }

        // Not the shadow, which is around it.
        damage  &= box;
        changed |= target.framebuffer_region_from_geometry_region(damage);
        if (changed.empty() && !wanted)
        {
            return;
        }

        if (!damage.empty())
        {
            wf::render_pass_params_t params;
            params.instances = &instances->get_instances();
            params.target    = target;
            params.damage    = damage;
            params.background_color = {0, 0, 0, 0};
            params.flags = wf::RPASS_CLEAR_BACKGROUND;
            wf::render_pass_t::run(params);
            draw_cursor(target, changed);
        }

        damage.clear();
        wanted     = false;
        last_frame = wf::get_current_time();
        // Who has asked for a frame gets it here (copy_frame).
        wlr_ext_image_capture_source_v1_frame_event event = {.damage = changed.to_pixman()};
        wl_signal_emit_mutable(&base.source.events.frame, &event);
    }

    void clear()
    {
        if (auto pass = wlr_renderer_begin_buffer_pass(wf::get_core().renderer, buffer.get_buffer(),
            nullptr))
        {
            wlr_render_rect_options options{};
            options.box = {0, 0, (int)base.source.width, (int)base.source.height};
            options.blend_mode = WLR_RENDER_BLEND_MODE_NONE;
            wlr_render_pass_add_rect(pass, &options);
            wlr_render_pass_submit(pass);
        }
    }

    /** The pointer's picture while it's over this window, or null. */
    wlr_output_cursor *find_cursor()
    {
        auto output = view->get_output();
        if (!with_cursor || !output || !(wf::get_core().get_cursor_focus_view() == view))
        {
            return nullptr;
        }

        wlr_output_cursor *cursor;
        wl_list_for_each(cursor, &output->handle->cursors, link)
        {
            if (cursor->enabled && cursor->visible && cursor->texture)
            {
                return cursor;
            }
        }

        return nullptr;
    }

    /** Where it is, in the window's coordinates. */
    wf::geometry_t cursor_box(wlr_output_cursor *cursor)
    {
        double scale = view->get_output()->handle->scale;
        return {(cursor->x - cursor->hotspot_x) / scale, (cursor->y - cursor->hotspot_y) / scale,
            cursor->width / scale, cursor->height / scale};
    }

    void cursor_moved()
    {
        auto cursor = find_cursor();
        auto now    = cursor ? cursor_box(cursor) : wf::geometry_t{0, 0, 0, 0};
        if (now != cursor_at)
        {
            damage   |= cursor_at;
            damage   |= now;
            cursor_at = now;
            schedule();
        }
    }

    void draw_cursor(const wf::render_target_t& target, const wf::region_t& clip)
    {
        auto cursor = find_cursor();
        // Also when it's drawn for the first time, to be cleared later.
        cursor_at = cursor ? cursor_box(cursor) : wf::geometry_t{0, 0, 0, 0};
        if (!cursor)
        {
            return;
        }

        auto pass = wlr_renderer_begin_buffer_pass(wf::get_core().renderer, buffer.get_buffer(),
            nullptr);
        if (!pass)
        {
            return;
        }

        wlr_render_texture_options options{};
        options.texture   = cursor->texture;
        options.src_box   = cursor->src_box;
        options.dst_box   = target.framebuffer_box_from_geometry_box(cursor_box(cursor));
        options.transform = cursor->transform;
        options.clip = clip.to_pixman();
        wlr_render_pass_add_texture(pass, &options);
        wlr_render_pass_submit(pass);
    }

    /** What its pictures can be copied into: memory, or the graphics card's. */
    void add_formats()
    {
        base.source.shm_formats     = (uint32_t*)calloc(1, sizeof(uint32_t));
        base.source.shm_formats[0]  = DRM_FORMAT_ARGB8888;
        base.source.shm_formats_len = 1;

        auto renderer = wf::get_core().renderer;
        int fd = wlr_renderer_get_drm_fd(renderer);
        struct stat device;
        if (!(wf::get_core().allocator->buffer_caps & WLR_BUFFER_CAP_DMABUF) || (fd < 0) ||
            (fstat(fd, &device) != 0) || !renderer->WLR_PRIVATE.impl->get_render_formats)
        {
            return;
        }

        base.source.dmabuf_device = device.st_rdev;
        auto formats = renderer->WLR_PRIVATE.impl->get_render_formats(renderer);
        for (uint32_t format : {DRM_FORMAT_ARGB8888, DRM_FORMAT_XRGB8888})
        {
            if (auto found = wlr_drm_format_set_get(formats, format))
            {
                for (size_t i = 0; i < found->len; i++)
                {
                    wlr_drm_format_set_add(&base.source.dmabuf_formats, format, found->modifiers[i]);
                }
            }
        }
    }
};

static void copy_window(wlr_ext_image_capture_source_v1 *source,
    wlr_ext_image_copy_capture_frame_v1 *frame, wlr_ext_image_capture_source_v1_frame_event*)
{
    window_source_t::from(source)->copy_frame(frame);
}

bool is_window_source(const wlr_ext_image_capture_source_v1 *source)
{
    return source->impl->copy_frame == copy_window;
}

window_sources_t::window_sources_t()
{
    auto manager = wlr_ext_foreign_toplevel_image_capture_source_manager_v1_create(
        wf::get_core().display, 1);
    if (!manager)
    {
        LOGE("lux-capture: could not offer windows to capture");
        return;
    }

    on_request.set_callback([=] (void *data)
    {
        auto request =
            static_cast<wlr_ext_foreign_toplevel_image_capture_source_manager_v1_request*>(data);
        // Wayfire's ext-toplevel plugin puts it there.
        auto view = wf::toplevel_cast(
            wayfire_view{static_cast<wf::view_interface_t*>(request->toplevel_handle->data)});
        if (!view || !view->is_mapped())
        {
            wlr_ext_foreign_toplevel_image_capture_source_manager_v1_request_accept(request, nullptr);
            return;
        }

        auto& source = sources[view.get()];
        if (!source)
        {
            source = std::make_unique<window_source_t>(view);
        }

        wlr_ext_foreign_toplevel_image_capture_source_manager_v1_request_accept(request,
            &source->base.source);
    });
    on_request.connect(&manager->events.new_request);

    on_unmapped = [=] (wf::view_unmapped_signal *ev) { sources.erase(ev->view.get()); };
    wf::get_core().connect(&on_unmapped);
}

window_sources_t::~window_sources_t() = default;

static wl_iterator_result find_handle(wl_resource *resource, void *data)
{
    auto& [view, identifier] = *static_cast<std::pair<wf::view_interface_t*, std::string>*>(data);
    if (!strcmp(wl_resource_get_class(resource), "ext_foreign_toplevel_handle_v1"))
    {
        auto handle = wlr_ext_foreign_toplevel_handle_v1_from_resource(resource);
        if (handle && (handle->data == view))
        {
            identifier = handle->identifier;
            return WL_ITERATOR_STOP;
        }
    }

    return WL_ITERATOR_CONTINUE;
}

std::string window_identifier(wf::view_interface_t *view)
{
    std::pair<wf::view_interface_t*, std::string> found{view, ""};
    wl_client *client;
    wl_client_for_each(client, wl_display_get_client_list(wf::get_core().display))
    {
        wl_client_for_each_resource(client, find_handle, &found);
        if (!found.second.empty())
        {
            break;
        }
    }

    return found.second;
}
}
