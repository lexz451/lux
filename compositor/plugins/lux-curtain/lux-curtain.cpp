/*
 * From the login screen to the desktop without a gap: the login screen's
 * picture, darkened as there, covers every screen from Wayfire's first frame
 * until the wallpaper, the panel and the dock are drawn, then fades out.
 *
 * Wayfire loads it as its config backend, before there are screens, and it
 * leaves the configuration to Wayfire's own one. A plugin would come too late:
 * Wayfire turns the screens on, black, before it loads them.
 *
 * lux-session sets it up, with the environment:
 *   WAYFIRE_DEFAULT_CONFIG_BACKEND  this file, next to Wayfire's own
 *   LUX_CURTAIN                     the picture, a JPEG
 *   LUX_CURTAIN_VEIL                by how many percent it's darkened, if not
 *                                   by as much as Lux's own
 *   LUX_CURTAIN_AT_ONCE             if set, no fade: animations are off
 *
 * Only when Wayfire starts: not again when one of Lux's programs starts later,
 * and a screen that's plugged in meanwhile gets none. It takes no input, stays
 * below the lock screen, and goes by its own clock, whatever the programs do.
 */
#include <algorithm>
#include <cmath>
#include <csetjmp>
#include <cstdio>
#include <cstdlib>
#include <dlfcn.h>
#include <exception>
#include <filesystem>
#include <fstream>
#include <future>
#include <malloc.h>
#include <memory>
#include <set>
#include <string>
#include <utility>
#include <vector>

#include <drm_fourcc.h>
#include <jpeglib.h>

#include <wayfire/config-backend.hpp>
#include <wayfire/config/config-manager.hpp>
#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/opengl.hpp>
#include <wayfire/output-layout.hpp>
#include <wayfire/output.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/render-manager.hpp>
#include <wayfire/scene-operations.hpp>
#include <wayfire/scene-render.hpp>
#include <wayfire/scene.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/util.hpp>
#include <wayfire/util/duration.hpp>
#include <wayfire/util/log.hpp>
#include <wayfire/view.hpp>

namespace
{
// The layer-shell names of what has to be there. Each maps its window only
// once it has something to show.
const std::set<std::string> AWAITED = {"lux-background", "lux-panel", "lux-dock"};

constexpr int FADE_MS = 250;
// The most it stays, with the fade.
constexpr int LIMIT_MS = 4000;
// How long after the last one that came the others may take. One that is
// missing or broken shouldn't cost the whole limit.
constexpr int OTHERS_MS = 1000;

// VEIL in theme/generate.py, which darkens Lux's own picture on the login
// screen, in percent.
constexpr int VEIL = 54;
// Without the picture: its average, darkened.
const wf::color_t PLAIN = {0.067, 0.110, 0.161, 1.0};

struct picture_t
{
    int width = 0, height = 0;
    std::vector<unsigned char> pixels; // R, G, B, X
};

struct jpeg_error_t
{
    jpeg_error_mgr base; // first: libjpeg hands back a pointer to it
    jmp_buf jump;
};

// Decode into `picture`, no larger than needed to cover `sizes`. In plain C
// types where longjmp may pass; false for a broken file.
bool decode_jpeg(FILE *file, const std::vector<wf::dimensions_t>& sizes, picture_t& picture)
{
    jpeg_decompress_struct jpeg;
    jpeg_error_t error;
    jpeg.err = jpeg_std_error(&error.base);
    // The default ends the process.
    error.base.error_exit = [] (j_common_ptr jpeg)
    {
        longjmp(reinterpret_cast<jpeg_error_t*>(jpeg->err)->jump, 1);
    };
    error.base.output_message = [] (j_common_ptr) {};
    if (setjmp(error.jump))
    {
        jpeg_destroy_decompress(&jpeg);
        return false;
    }

    jpeg_create_decompress(&jpeg);
    jpeg_stdio_src(&jpeg, file);
    jpeg_read_header(&jpeg, TRUE);
    double scale = sizes.empty() ? 1 : 0;
    for (auto& size : sizes)
    {
        scale = std::max({scale, 1.0 * size.width / jpeg.image_width,
            1.0 * size.height / jpeg.image_height});
    }

    jpeg.scale_num   = std::clamp((int)std::ceil(scale * 8), 1, 8);
    jpeg.scale_denom = 8;
    jpeg.out_color_space = JCS_EXT_RGBX;
    jpeg_start_decompress(&jpeg);
    picture.width  = jpeg.output_width;
    picture.height = jpeg.output_height;
    picture.pixels.resize((size_t)picture.width * picture.height * 4);
    while (jpeg.output_scanline < jpeg.output_height)
    {
        JSAMPROW row = picture.pixels.data() + (size_t)jpeg.output_scanline * picture.width * 4;
        jpeg_read_scanlines(&jpeg, &row, 1);
    }

    jpeg_finish_decompress(&jpeg);
    jpeg_destroy_decompress(&jpeg);
    return true;
}

picture_t load(const std::string& path, int veil, const std::vector<wf::dimensions_t>& sizes)
{
    picture_t picture;
    if (FILE *file = fopen(path.c_str(), "rbe"))
    {
        if (!decode_jpeg(file, sizes, picture))
        {
            picture = {};
        }

        fclose(file);
    }

    const int light = (100 - veil) * 256 / 100.0 + 0.5;
    for (auto& value : picture.pixels)
    {
        value = value * light >> 8;
    }

    return picture;
}

// The sizes of the screens' best modes: the kernel lists them first. Wayfire
// doesn't know its screens yet.
std::vector<wf::dimensions_t> screen_sizes()
{
    std::vector<wf::dimensions_t> sizes;
    std::error_code error;
    for (auto& entry : std::filesystem::directory_iterator("/sys/class/drm", error))
    {
        std::ifstream modes(entry.path() / "modes");
        wf::dimensions_t size;
        char x;
        if (modes >> size.width >> x >> size.height)
        {
            sizes.push_back(size);
        }
    }

    return sizes;
}

// As much of the picture's middle as has the shape of the screen.
wlr_fbox visible_part(wlr_texture *texture, double width, double height)
{
    double scale = std::min(texture->width / width, texture->height / height);
    width  *= scale;
    height *= scale;
    return {(texture->width - width) / 2, (texture->height - height) / 2, width, height};
}

// Covers one screen. It has no input functions: input goes to what's below.
class curtain_node_t : public wf::scene::node_t
{
    class render_instance_t : public wf::scene::simple_render_instance_t<curtain_node_t>
    {
      public:
        using simple_render_instance_t::simple_render_instance_t;

        void render(const wf::scene::render_instruction_t& data) override
        {
            auto box = self->get_bounding_box();
            if (!self->texture)
            {
                const double a = self->alpha;
                const wf::color_t color{PLAIN.r * a, PLAIN.g * a, PLAIN.b * a, a};
                data.pass->add_rect(color, data.target, box, data.damage);
                return;
            }

            self->texture->set_source_box(
                visible_part(self->texture->get_wlr_texture(), box.width, box.height));
            data.pass->add_texture(self->texture, data.target, box, data.damage, self->alpha);
        }
    };

  public:
    wf::output_t *const output;
    std::shared_ptr<wf::texture_t> texture;
    float alpha = 1.0;

    curtain_node_t(wf::output_t *output) : node_t(false), output(output)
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
        return output->get_layout_geometry();
    }

    std::string stringify() const override
    {
        return "lux-curtain " + stringify_flags();
    }
};
}

class lux_curtain_t : public wf::config_backend_t
{
    std::unique_ptr<wf::config_backend_t> own;

    std::future<picture_t> picture;
    std::shared_ptr<wf::texture_t> texture;
    std::vector<std::shared_ptr<curtain_node_t>> curtains;
    // The windows that aren't there yet.
    std::set<std::pair<wf::output_t*, std::string>> missing;
    bool fading = false;
    int fade_ms = FADE_MS;
    wf::animation::simple_animation_t fade{wf::create_option<int>(FADE_MS),
        wf::animation::smoothing::linear};
    wf::wl_timer<false> limit, others, faded;
    wf::wl_idle_call idle_end;

    // Wayfire's own fade from black when a screen starts, for which it also
    // draws nothing for 400 ms. Off until the curtain is gone.
    std::shared_ptr<wf::config::option_base_t> startup;
    std::string startup_value;

    // Turn a screen on with the picture. Wayfire does it with a black one, but
    // leaves a screen as it is that has the right mode already.
    void show_first(wlr_output *output)
    {
        load_texture();
        auto mode = wlr_output_preferred_mode(output);
        if (!texture || !mode)
        {
            return;
        }

        wlr_output_state state;
        wlr_output_state_init(&state);
        wlr_output_state_set_enabled(&state, true);
        wlr_output_state_set_mode(&state, mode);
        if (auto pass = wlr_output_begin_render_pass(output, &state, nullptr))
        {
            wlr_render_texture_options options{};
            options.texture = texture->get_wlr_texture();
            options.src_box = visible_part(options.texture, mode->width, mode->height);
            options.dst_box = {0, 0, mode->width, mode->height};
            wlr_render_pass_add_texture(pass, &options);
            bool drawn = wlr_render_pass_submit(pass);
            // Without a graphics driver nothing else waits for the drawing, and
            // a half-drawn picture would be shown.
            wf::gles::run_in_context_if_gles([] { glFinish(); });
            if (!drawn || !wlr_output_commit_state(output, &state))
            {
                LOGW("lux-curtain: ", output->name, " starts black");
            }
        }

        wlr_output_state_finish(&state);
    }

    void load_texture()
    {
        if (!picture.valid())
        {
            return;
        }

        try {
            auto decoded = picture.get();
            if (!decoded.pixels.empty())
            {
                if (auto made = wlr_texture_from_pixels(wf::get_core().renderer, DRM_FORMAT_XBGR8888,
                    decoded.width * 4, decoded.width, decoded.height, decoded.pixels.data()))
                {
                    texture = wf::texture_t::from_texture(made);
                }
            }
        } catch (const std::exception& e)
        {
            LOGE("lux-curtain: ", e.what());
        }

        if (!texture)
        {
            LOGE("lux-curtain: no picture; a plain color instead");
        }
    }

    wf::signal::connection_t<wf::core_startup_finished_signal> on_started = [=] (auto)
    {
        load_texture();
        auto& core = wf::get_core();
        auto layer = core.scene()->layers[(size_t)wf::scene::layer::OVERLAY];
        for (auto output : core.output_layout->get_outputs())
        {
            auto curtain = std::make_shared<curtain_node_t>(output);
            curtain->texture = texture;
            // In front of all the screens' own nodes in the layer.
            wf::scene::add_front(layer, curtain);
            output->render->add_effect(&before_frame, wf::OUTPUT_EFFECT_PRE);
            curtains.push_back(curtain);
            for (auto& name : AWAITED)
            {
                missing.insert({output, name});
            }
        }

        // The curtains have it.
        texture = nullptr;
        core.connect(&on_mapped);
        core.output_layout->connect(&on_removed);
        limit.set_timeout(LIMIT_MS - fade_ms, [=] () { start_fade(); });
    };

    wf::signal::connection_t<wf::core_shutdown_signal> on_shutdown = [=] (auto) { end(); };

    wf::signal::connection_t<wf::view_mapped_signal> on_mapped = [=] (wf::view_mapped_signal *ev)
    {
        if (!missing.erase({ev->view->get_output(), ev->view->get_app_id()}))
        {
            return;
        }

        if (missing.empty())
        {
            start_fade();
        } else
        {
            others.disconnect();
            others.set_timeout(OTHERS_MS, [=] () { start_fade(); });
        }
    };

    wf::signal::connection_t<wf::output_pre_remove_signal> on_removed =
        [=] (wf::output_pre_remove_signal *ev)
    {
        auto gone = [=] (auto& curtain) { return curtain->output == ev->output; };
        for (auto& curtain : curtains)
        {
            if (gone(curtain))
            {
                take_down(curtain);
            }
        }

        curtains.erase(std::remove_if(curtains.begin(), curtains.end(), gone), curtains.end());
        for (auto& name : AWAITED)
        {
            missing.erase({ev->output, name});
        }

        if (missing.empty())
        {
            start_fade();
        }
    };

    wf::effect_hook_t before_frame = [=] ()
    {
        for (auto& curtain : curtains)
        {
            // The lock screen covers it, and is all there is to see after it.
            if (curtain->output->is_inhibited())
            {
                idle_end.run_once([=] () { end(); });
            }

            if (fading)
            {
                curtain->alpha = fade;
                wf::scene::damage_node(curtain, curtain->get_bounding_box());
            }
        }
    };

    void start_fade()
    {
        if (fading)
        {
            return;
        }

        if (fade_ms == 0)
        {
            // Not from within a signal about the outputs or windows.
            idle_end.run_once([=] () { end(); });
            return;
        }

        fading = true;
        fade.animate(1, 0);
        for (auto& curtain : curtains)
        {
            curtain->output->render->set_redraw_always();
        }

        // Also if no frame is drawn anymore.
        faded.set_timeout(fade_ms, [=] () { end(); });
    }

    void take_down(const std::shared_ptr<curtain_node_t>& curtain)
    {
        curtain->output->render->rem_effect(&before_frame);
        if (fading)
        {
            curtain->output->render->set_redraw_always(false);
        }

        wf::scene::remove_child(curtain);
        curtain->texture = nullptr;
    }

    // They're gone, with the picture.
    void end()
    {
        limit.disconnect();
        others.disconnect();
        faded.disconnect();
        idle_end.disconnect();
        on_mapped.disconnect();
        on_removed.disconnect();
        for (auto& curtain : curtains)
        {
            take_down(curtain);
        }

        curtains.clear();
        missing.clear();
        if (startup)
        {
            startup->set_value_str(startup_value);
            startup = nullptr;
        }
    }

  public:
    lux_curtain_t(wf::config_backend_t *own) : own(own)
    {
        if (auto path = getenv("LUX_CURTAIN"))
        {
            // glibc's own start value, but fixed: after freeing something as large
            // as the picture, it would keep more of what Wayfire frees later.
            mallopt(M_MMAP_THRESHOLD, 128 * 1024);
            auto veil = getenv("LUX_CURTAIN_VEIL");
            picture = std::async(load, std::string(path),
                veil ? std::clamp(atoi(veil), 0, 100) : VEIL, screen_sizes());
        }

        fade_ms = getenv("LUX_CURTAIN_AT_ONCE") ? 0 : FADE_MS;
        // Not for the programs that Wayfire starts.
        unsetenv("LUX_CURTAIN");
        unsetenv("LUX_CURTAIN_VEIL");
        unsetenv("LUX_CURTAIN_AT_ONCE");
    }

    void init(wl_display *display, wf::config::config_manager_t& config,
        const std::string& file) override
    {
        own->init(display, config, file);
        if (picture.valid())
        {
            startup = config.get_option("animate/startup_duration");
            if (startup)
            {
                startup_value = startup->get_value_str();
                startup->set_value_str("0ms");
            }

            wf::get_core().connect(&on_started);
            wf::get_core().connect(&on_shutdown);
        }
    }

    // Wayfire asks for it right before it turns the screen on.
    std::shared_ptr<wf::config::section_t> get_output_section(wlr_output *output) override
    {
        if ((output->commit_seq == 0) && (picture.valid() || texture) && wlr_output_is_drm(output))
        {
            show_first(output);
        }

        return own->get_output_section(output);
    }

    std::shared_ptr<wf::config::section_t> get_input_device_section(
        std::string const& prefix, wlr_input_device *device) override
    {
        return own->get_input_device_section(prefix, device);
    }

    bool reload_config_metadata(wf::config::config_manager_t& config) override
    {
        return own->reload_config_metadata(config);
    }

    bool reload_config(wf::config::config_manager_t& config) override
    {
        return own->reload_config(config);
    }
};

extern "C"
{
wf::config_backend_t *newInstance()
{
    // Wayfire's own, from the same folder.
    Dl_info here;
    if (!dladdr((void*)&newInstance, &here))
    {
        return nullptr;
    }

    auto path   = std::filesystem::path(here.dli_fname).replace_filename("libdefault-config-backend.so");
    auto handle = dlopen(path.c_str(), RTLD_NOW | RTLD_GLOBAL);
    auto make   = handle ? (wf::config_backend_t*(*)())dlsym(handle, "newInstance") : nullptr;
    if (!make)
    {
        LOGE("lux-curtain: ", dlerror());
        return nullptr;
    }

    return new lux_curtain_t(make());
}

uint32_t getWayfireVersion()
{
    return WAYFIRE_API_ABI_VERSION;
}
}
