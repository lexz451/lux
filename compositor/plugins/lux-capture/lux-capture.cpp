/*
 * Pictures of one window by itself: for sharing and recording it
 * (window-source.hpp), and here for the lux-capture program. Wayfire 0.11
 * can only be asked for pictures of the screen, where other windows may cover
 * this one and the wallpaper shows at its rounded corners.
 *
 * It adds one method to Wayfire's IPC, `lux-capture/view`:
 *
 *   {"id": <the window's>, "file": <path of a file to make>}
 *
 * The file gets the window as Wayfire draws it, with its title bar and its
 * shadow, on a transparent background: rows of 4-byte pixels (B, G, R, A,
 * premultiplied), without padding. The reply has the picture's `width` and
 * `height`, and where the window without its shadow is in it, all in pixels:
 * `window`: {x, y, width, height}. Encoding it is left to the program, so the
 * compositor doesn't stop for it.
 *
 * `lux-capture/identifier`, {"id": <the window's>}, replies with the `identifier`
 * it has in ext-foreign-toplevel-list, to capture it with. The caller must have
 * that list open.
 */
#include <cerrno>
#include <cmath>
#include <cstring>
#include <fcntl.h>
#include <unistd.h>
#include <vector>

#include <drm_fourcc.h>
#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/output.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/plugins/common/shared-core-data.hpp>
#include <wayfire/plugins/ipc/ipc-helpers.hpp>
#include <wayfire/plugins/ipc/ipc-method-repository.hpp>
#include <wayfire/render.hpp>
#include <wayfire/scene.hpp>
#include <wayfire/toplevel-view.hpp>

#include "capture-watch.hpp"
#include "window-source.hpp"

namespace
{
// Only a new file, so that nothing is ever overwritten.
bool write_new_file(const std::string& path, const std::vector<char>& data)
{
    int fd = open(path.c_str(), O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0600);
    if (fd < 0)
    {
        return false;
    }

    size_t done = 0;
    while (done < data.size())
    {
        ssize_t n = write(fd, data.data() + done, data.size() - done);
        if ((n < 0) && (errno == EINTR))
        {
            continue;
        }

        if (n <= 0)
        {
            break;
        }

        done += n;
    }

    return (close(fd) == 0) && (done == data.size());
}
}

class lux_capture_t : public wf::plugin_interface_t
{
    wf::shared_data::ref_ptr_t<wf::ipc::method_repository_t> ipc;
    std::unique_ptr<lux::window_sources_t> windows;
    std::unique_ptr<lux::capture_watch_t> watch;

    wf::ipc::method_callback identify = [=] (const wf::json_t& data) -> wf::json_t
    {
        auto view = wf::ipc::json_find_view_or_throw(data);
        auto identifier = lux::window_identifier(view.get());
        if (identifier.empty())
        {
            return wf::ipc::json_error("not in the window list, or nobody has the list open");
        }

        auto reply = wf::ipc::json_ok();
        reply["identifier"] = identifier;
        return reply;
    };

    wf::ipc::method_callback capture = [=] (const wf::json_t& data) -> wf::json_t
    {
        auto file = wf::ipc::json_get_string(data, "file");
        auto view = wf::toplevel_cast(wf::ipc::json_find_view_or_throw(data));
        if (!view || !view->is_mapped() || !view->get_output())
        {
            return wf::ipc::json_error("not a window on a screen");
        }

        wf::auxilliary_buffer_t buffer;
        view->take_snapshot(buffer);
        auto texture = buffer.get_texture();
        if (!texture)
        {
            return wf::ipc::json_error("could not draw the window");
        }

        int width = texture->width, height = texture->height;
        std::vector<char> pixels((size_t)width * height * 4);
        wlr_texture_read_pixels_options options{};
        options.data   = pixels.data();
        options.format = DRM_FORMAT_ARGB8888;
        options.stride = width * 4;
        if (!wlr_texture_read_pixels(texture, &options))
        {
            return wf::ipc::json_error("could not read the picture");
        }

        if (!write_new_file(file, pixels))
        {
            return wf::ipc::json_error("could not write " + file + ": " + strerror(errno));
        }

        // Both in the same coordinates, before any effect moves the window.
        auto box    = view->get_surface_root_node()->get_bounding_box();
        auto window = view->get_geometry();
        double scale = view->get_output()->handle->scale;
        auto reply   = wf::ipc::json_ok();
        reply["width"]  = width;
        reply["height"] = height;
        reply["window"]["x"]     = (int)std::round((window.x - box.x) * scale);
        reply["window"]["y"]     = (int)std::round((window.y - box.y) * scale);
        reply["window"]["width"] = (int)std::round(window.width * scale);
        reply["window"]["height"] = (int)std::round(window.height * scale);
        return reply;
    };

  public:
    void init() override
    {
        ipc->register_method("lux-capture/view", capture);
        ipc->register_method("lux-capture/identifier", identify);
        windows = std::make_unique<lux::window_sources_t>();
        watch   = std::make_unique<lux::capture_watch_t>();
    }

    void fini() override
    {
        ipc->unregister_method("lux-capture/view");
        ipc->unregister_method("lux-capture/identifier");
    }

    // Programs may still use the protocol it offers.
    bool is_unloadable() override
    {
        return false;
    }
};

DECLARE_WAYFIRE_PLUGIN(lux_capture_t);
