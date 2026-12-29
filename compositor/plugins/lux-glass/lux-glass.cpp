// lux-glass: what's behind see-through surfaces, blurred and never brighter than
// 40%, so that white text on them can be read over any picture.
//
// The blur is Wayfire's own (libwayfire-blur-base), with the settings and the surfaces
// of the [blur] section. Only the last step differs, where the blurred picture and the
// surface are put together. Wayfire's blur plugin has no place for a step in between,
// so this plugin takes the surfaces over from it. Without this plugin, or when it can't
// draw, they keep Wayfire's blur.
//
// App windows, when `windows` is on, get it only inside their edges, not under the
// shadow they draw around themselves, and not at all when they say they're opaque.
//
// A surface whose program says where its glass is (background-effect.hpp) gets it only
// there: the dock's window is as wide as the screen, a pane's covers all of it.
//
// The blurred picture is kept and used again until something else changes behind the
// surface (scene_watcher_t), so that a window that only changes itself costs about as
// much as a solid one.
//
// Other programs learn whether the limit is there over Wayfire's IPC:
// `lux-glass/state` and `lux-glass/watch` (README.md).
//
// Based on Wayfire's blur plugin (plugins/blur, MIT).
#include <chrono>
#include <cmath>
#include <deque>
#include <functional>
#include <limits>
#include <list>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <sstream>
#include <typeinfo>
#include <vector>

#include <glm/gtc/matrix_transform.hpp>

#include <wayfire/core.hpp>
#include <wayfire/matcher.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/opengl.hpp>
#include <wayfire/output-layout.hpp>
#include <wayfire/output.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/plugins/blur/blur.hpp>
#include <wayfire/plugins/common/shared-core-data.hpp>
#include <wayfire/plugins/ipc/ipc-method-repository.hpp>
#include <wayfire/region.hpp>
#include <wayfire/render-manager.hpp>
#include <wayfire/scene-operations.hpp>
#include <wayfire/scene-render.hpp>
#include <wayfire/scene.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/toplevel-view.hpp>
#include <wayfire/toplevel.hpp>
#include <wayfire/unstable/translation-node.hpp>
#include <wayfire/util.hpp>
#include <wayfire/util/log.hpp>
#include <wayfire/view-transform.hpp>
#include <wayfire/view.hpp>

#include "background-effect.hpp"
#include "glass-signal.hpp"

namespace
{
// A libadwaita window's corners.
constexpr double WINDOW_RADIUS = 15;

// How far around the glass a program names it's still drawn. A little of the blur shows
// through a shadow (17 px), and GTK doesn't count what a surface draws outside its box: the
// cards behind a stack of notifications (12 px) and the arrow of the dock's previews.
constexpr double GLASS_EDGE = 20;

// How much larger than the glass a single box around it may be to stand in for it.
constexpr double MOSTLY_FULL = 1.3;

// The transformer Wayfire's blur plugin puts on a view goes by the name of its class,
// which no header has.
const std::string WAYFIRES_BLUR = "N2wf5scene11blur_node_tE";

const char *vertex_shader = R"(
#version 100

attribute highp vec2 position;
attribute highp vec2 uv_in;

varying highp vec2 uv;
varying highp vec2 background_uv;
varying highp vec2 in_window;

uniform mat4 mvp;
uniform mat4 background_uv_matrix;
uniform mat4 window_matrix;

void main()
{
    gl_Position = mvp * vec4(position, 0.0, 1.0);
    uv = uv_in;
    background_uv = (background_uv_matrix * vec4(uv_in - 0.5, 0.0, 1.0)).xy + 0.5;
    in_window = (window_matrix * vec4(uv_in, 0.0, 1.0)).xy;
}
)";

const char *fragment_shader = R"(
#version 100
@builtin_ext@
precision highp float;

@builtin@
uniform sampler2D background;
uniform float saturation;
uniform float alpha_threshold;
uniform float alpha_exponent;
// The window's size, or 0 for surfaces that aren't clipped.
uniform vec2 window_size;
// Its corners at the top and at the bottom.
uniform vec2 window_radius;
// How many pixels of the screen one of the window's is.
uniform float window_scale;

varying highp vec2 uv;
varying highp vec2 background_uv;
varying highp vec2 in_window;

// The brightest that what's behind may be.
const float LIMIT = 0.4;

vec3 saturate_color(vec3 rgb)
{
    // As in Wayfire's blur: algorithm from chapter 16 of OpenGL Shading Language.
    vec3 intensity = vec3(dot(rgb, vec3(0.2125, 0.7154, 0.0721)));
    return clamp(mix(intensity, rgb, saturation), 0.0, 1.0);
}

// How much of this pixel is inside the window.
float inside()
{
    if (window_size.x <= 0.0)
    {
        return 1.0;
    }

    vec2 center = window_size * 0.5;
    float radius = in_window.y < center.y ? window_radius.x : window_radius.y;
    vec2 d = abs(in_window - center) - center + radius;
    float outside = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - radius;
    return clamp(0.5 - outside * window_scale, 0.0, 1.0);
}

void main()
{
    vec4 surface = get_pixel(uv);
    vec4 behind = texture2D(background, background_uv);
    behind.rgb = saturate_color(behind.rgb);
    float brightest = max(behind.r, max(behind.g, behind.b));
    behind.rgb *= min(1.0, LIMIT / max(brightest, 0.001));

    float strength = pow(clamp(surface.a / alpha_threshold, 0.0, 1.0), alpha_exponent);
    gl_FragColor = surface + (1.0 - surface.a) * strength * inside() * behind;
}
)";

// What Wayfire's blur keeps to itself, and its own last step reads.
struct blur_result_t : public wf_blur_base
{
    static wf::auxilliary_buffer_t& picture(wf_blur_base& blur)
    {
        return (blur.*(&blur_result_t::fb))[0];
    }

    static wf::geometry_t place(wf_blur_base& blur)
    {
        return blur.*(&blur_result_t::prepared_geometry);
    }

    // As its prepare_blur(), but one pixel of the small picture more on each side. At the
    // right and bottom edge of the screen, Wayfire 0.11 moves the box it blurs back inside,
    // so that it no longer starts where `behind` does. The pixels in between were never
    // drawn, and the blur spread whatever was in them: a purple tint along the other edge.
    static void prepare(wf_blur_base& blur, const wf::render_target_t& target, const wf::regionf_t& behind)
    {
        auto& fb = blur.*(&blur_result_t::fb);
        const auto degrade = (int)(blur.*(&blur_result_t::degrade_opt));
        const auto box = (blur.*(&blur_result_t::copy_region))(fb[0], target, behind);
        const auto size = fb[0].get_size();

        auto region = target.framebuffer_region_from_geometry_region(behind);
        region += -wf::point_t{box.x, box.y};
        region *= 1.0 / degrade;
        region.expand_edges(1);
        region &= wlr_box{0, 0, size.width, size.height};

        if ((blur.*(&blur_result_t::blur_fb0))(region, size.width, size.height) != 0)
        {
            std::swap(fb[0], fb[1]);
        }

        blur.*(&blur_result_t::prepared_geometry) = wf::from_integer_box(box);
    }

    static bool compiled(wf_blur_base& blur)
    {
        return (blur.*(&blur_result_t::program))[0].get_program_id(wf::TEXTURE_TYPE_RGBA) > 0;
    }
};

using moment_t = std::chrono::steady_clock::time_point;

// How long nothing else may have changed before a blurred picture is made to be kept: it
// takes the whole surface, which would be a waste behind a video.
constexpr auto QUIET = std::chrono::milliseconds(100);
// Pictures of windows that aren't drawn are given back after this.
constexpr auto UNUSED = std::chrono::seconds(10);

class glass_node_t;
class scene_watcher_t;

// Drawing, shared by all surfaces. They keep it alive, as some may be drawn once more
// after the plugin is gone.
struct painter_t
{
    std::unique_ptr<wf_blur_base> blur;
    OpenGL::program_t program;
    bool works = false;
    // While the plugin is loaded.
    std::unique_ptr<lux::background_effects_t> effects;

    // All surfaces there are, and what tells them of changes. Without it no picture is kept.
    std::set<glass_node_t*> surfaces;
    std::shared_ptr<scene_watcher_t> watcher;

    wf::option_wrapper_t<std::string> method{"blur/method"};
    wf::option_wrapper_t<double> saturation{"blur/saturation"};
    wf::option_wrapper_t<double> alpha_threshold{"blur/alpha_threshold"};
    wf::option_wrapper_t<double> alpha_exponent{"blur/alpha_exponent"};

    painter_t()
    {
        wf::gles::run_in_context_if_gles([&]
        {
            program.compile(vertex_shader, fragment_shader);
        });
        choose_blur();
    }

    ~painter_t()
    {
        wf::gles::run_in_context_if_gles([&]
        {
            program.free_resources();
        });
    }

    void choose_blur()
    {
        blur  = create_blur_from_name(method);
        works = blur_result_t::compiled(*blur);
        for (auto type : {wf::TEXTURE_TYPE_RGBA, wf::TEXTURE_TYPE_RGBX, wf::TEXTURE_TYPE_EXTERNAL})
        {
            works &= program.get_program_id(type) > 0;
        }
    }

    // From how far away a pixel's blur takes its color, in the target's logical pixels.
    int reach(const wf::render_target_t& target) const
    {
        double scale = target.scale;
        if (target.subbuffer)
        {
            scale *= std::max(target.subbuffer->width / target.geometry.width,
                target.subbuffer->height / target.geometry.height);
        }

        return std::ceil(blur->calculate_blur_radius() / scale);
    }
};

// Where a window is inside its own picture. Coordinates are its parent node's, or, after
// `transformed`, those the surface is drawn in.
struct window_shape_t
{
    // Its top left corner, and where one pixel to the right and one down lead.
    glm::dvec2 origin, right, down;
    wf::dimensionsf_t size;
    double top_radius, bottom_radius;

    wf::geometry_t bounding_box() const
    {
        auto a = origin, b = origin + right * size.width;
        auto c = origin + down * size.height, d = b + down * size.height;
        double x1 = std::min({a.x, b.x, c.x, d.x}), x2 = std::max({a.x, b.x, c.x, d.x});
        double y1 = std::min({a.y, b.y, c.y, d.y}), y2 = std::max({a.y, b.y, c.y, d.y});
        return {x1, y1, x2 - x1, y2 - y1};
    }
};

class glass_node_t : public wf::scene::transformer_base_node_t
{
  public:
    std::shared_ptr<painter_t> painter;

    struct saved_pixels_t
    {
        wf::auxilliary_buffer_t pixels;
        wf::region_t region;
        bool taken = false;
    };

    std::list<saved_pixels_t> saved_pixels;

    glass_node_t(wayfire_view view, std::shared_ptr<painter_t> painter) :
        transformer_base_node_t(false), painter(painter), view(view->weak_from_this()),
        is_window(wf::toplevel_cast(view) != nullptr)
    {
        painter->surfaces.insert(this);
    }

    // Behind what another plugin draws (glass-signal.hpp).
    glass_node_t(const window_shape_t& shape, std::shared_ptr<painter_t> painter) :
        transformer_base_node_t(false), painter(painter), is_window(true), fixed(shape)
    {
        painter->surfaces.insert(this);
    }

    ~glass_node_t()
    {
        painter->surfaces.erase(this);
    }

    // The blurred picture of what's behind all of the surface, and where it was made.
    struct kept_t
    {
        wf::auxilliary_buffer_t picture;
        wf::geometry_t place;
        bool valid = false;
        moment_t used;

        // When anything else last changed in `area`, which is in global coordinates.
        moment_t changed = std::chrono::steady_clock::now();
        wf::regionf_t area;

        wf::output_t *output = nullptr;
        wf::geometry_t bbox = {0, 0, 0, 0}, glass = {0, 0, 0, 0}, screen = {0, 0, 0, 0};
        wf::dimensions_t size = {0, 0};
        wl_output_transform transform = WL_OUTPUT_TRANSFORM_NORMAL;
    } kept;

    void forget()
    {
        kept.valid   = false;
        kept.changed = std::chrono::steady_clock::now();
    }

    // The part of the scene this is in: the view itself with its subsurfaces.
    const wf::scene::node_t *get_part() const
    {
        if (fixed)
        {
            return this;
        }

        auto v = view.lock();
        return v ? v->get_transformed_node().get() : nullptr;
    }

    // Before `kept` is looked at: it's for one place on one screen.
    void look_at_place(wf::output_t *output, const wf::render_target_t& target, wf::geometry_t bbox,
        wf::geometry_t glass)
    {
        const auto size = target.get_size();
        if ((kept.output == output) && (kept.bbox == bbox) && (kept.glass == glass) &&
            (kept.screen == target.geometry) && (kept.size == size) && (kept.transform == target.wl_transform))
        {
            return;
        }

        forget();
        kept.output = output;
        kept.bbox   = bbox;
        kept.glass  = glass;
        kept.screen = target.geometry;
        kept.size   = size;
        kept.transform = target.wl_transform;
        kept.area = wf::regionf_t{glass};
        // Twice, for what gets here through the blur of another surface behind this one.
        kept.area.expand_edges(2 * painter->reach(target) + 1);
        kept.area += wf::origin(output->get_layout_geometry());
    }

    std::string stringify() const override
    {
        return "lux-glass";
    }

    void gen_render_instances(std::vector<wf::scene::render_instance_uptr>& instances,
        wf::scene::damage_callback push_damage, wf::output_t *shown_on) override;

    saved_pixels_t *take_saved_pixels()
    {
        for (auto& buffer : saved_pixels)
        {
            if (!buffer.taken)
            {
                buffer.taken = true;
                return &buffer;
            }
        }

        saved_pixels.emplace_back();
        saved_pixels.back().taken = true;
        return &saved_pixels.back();
    }

    // Whether it's a window that has nothing to see through. Then it's drawn as if this
    // node weren't there.
    bool is_solid()
    {
        look();
        return solid;
    }

    // The same, and when it changed, tell the windows below: hidden ones aren't asked
    // for new pictures.
    bool is_solid_now()
    {
        bool before = solid;
        if (is_solid() != before)
        {
            on_solid_changed.run_once([this]
            {
                wf::scene::update(shared_from_this(), wf::scene::update_flag::GEOMETRY);
            });
        }

        return solid;
    }

    // The window as it's drawn, after the transformers below this one. Nothing for the
    // shell's surfaces, and a size of 0 when there's nothing to draw behind.
    std::optional<window_shape_t> get_shape()
    {
        if (fixed)
        {
            return fixed;
        }

        if (!is_window)
        {
            return {};
        }

        look();
        auto v = view.lock();
        if (!v)
        {
            return window_shape_t{};
        }

        auto a = wf::origin(geometry);
        auto b = a + wf::pointf_t{geometry.width, 0};
        auto c = a + wf::pointf_t{0, geometry.height};
        for (auto node = v->get_surface_root_node()->parent(); node && (node != this); node = node->parent())
        {
            a = node->to_global(a);
            b = node->to_global(b);
            c = node->to_global(c);

            // The drag helper's transformer also moves the window to the pointer, but its
            // to_global() leaves that out: without it the blur stays where the drag began.
            auto drag = dynamic_cast<wf::scene::transformer_base_node_t*>(node);
            if (drag && (node->stringify() == "move-drag"))
            {
                const auto from = node->to_global(wf::origin(drag->get_children_bounding_box()));
                const auto to   = wf::origin(node->get_bounding_box());
                const wf::pointf_t moved{to.x - from.x, to.y - from.y};
                a = a + moved;
                b = b + moved;
                c = c + moved;
            }
        }

        window_shape_t shape = {};
        if ((geometry.width <= 0) || (geometry.height <= 0))
        {
            return shape;
        }

        shape.origin = {a.x, a.y};
        shape.right  = glm::dvec2{b.x - a.x, b.y - a.y} / geometry.width;
        shape.down   = glm::dvec2{c.x - a.x, c.y - a.y} / geometry.height;
        // Zoomed or turned until nothing is left of it.
        if (std::abs(shape.right.x * shape.down.y - shape.right.y * shape.down.x) < 1e-6)
        {
            return window_shape_t{};
        }

        shape.size = {geometry.width, geometry.height};
        shape.top_radius    = square ? 0 : WINDOW_RADIUS;
        shape.bottom_radius = (square || decorated) ? 0 : WINDOW_RADIUS;
        return shape;
    }

    // Where the program says its glass is, in the coordinates the surface is drawn in.
    // Nothing when it doesn't say, and for app windows: those have it all over.
    std::optional<wf::regionf_t> get_glass()
    {
        auto v = view.lock();
        if (is_window || !painter->effects || !v || !v->get_wlr_surface())
        {
            return {};
        }

        auto region = painter->effects->region_of(v->get_wlr_surface());
        if (!region)
        {
            return {};
        }

        return place(simplify(*region));
    }

    // GTK names a rounded corner row by row, and each row would be drawn by itself in
    // every step of the blur. One box instead, when it's hardly larger: the surface isn't
    // drawn in the corners, so nothing shows there.
    static wf::region_t simplify(const wf::region_t& region)
    {
        const auto all = region.get_extents();
        double inside = 0;
        for (const auto& box : region)
        {
            inside += 1.0 * (box.x2 - box.x1) * (box.y2 - box.y1);
        }

        const double box = 1.0 * (all.x2 - all.x1) * (all.y2 - all.y1);
        return inside * MOSTLY_FULL >= box ? wf::region_t{wlr_box_from_pixman_box(all)} : region;
    }

    // From the surface's own coordinates to those it's drawn in.
    wf::regionf_t place(const wf::region_t& region)
    {
        wf::regionf_t placed;
        auto v = view.lock();
        if (!v)
        {
            return placed;
        }

        for (const auto& box : region)
        {
            double x1 = INFINITY, y1 = INFINITY, x2 = -INFINITY, y2 = -INFINITY;
            for (wf::pointf_t corner : {wf::pointf_t{1.0 * box.x1, 1.0 * box.y1},
                {1.0 * box.x2, 1.0 * box.y1}, {1.0 * box.x1, 1.0 * box.y2}, {1.0 * box.x2, 1.0 * box.y2}})
            {
                for (wf::scene::node_t *node = v->get_surface_root_node().get(); node && (node != this);
                     node = node->parent())
                {
                    corner = node->to_global(corner);
                }

                x1 = std::min(x1, corner.x);
                y1 = std::min(y1, corner.y);
                x2 = std::max(x2, corner.x);
                y2 = std::max(y2, corner.y);
            }

            placed |= wf::geometry_t{x1 - GLASS_EDGE, y1 - GLASS_EDGE,
                x2 - x1 + 2 * GLASS_EDGE, y2 - y1 + 2 * GLASS_EDGE};
        }

        return placed;
    }

    // What's opaque, in the coordinates the surface is drawn in. Empty when a
    // transformer is in between.
    wf::regionf_t get_opaque_region()
    {
        if (get_children().size() == 1)
        {
            auto child = dynamic_cast<wf::scene::opaque_region_node_t*>(get_children().front().get());
            if (child)
            {
                return child->get_opaque_region();
            }
        }

        return {};
    }

  private:
    std::weak_ptr<wf::view_interface_t> view;
    bool is_window;
    // The shape of what has no view.
    std::optional<window_shape_t> fixed;
    wf::wl_idle_call on_solid_changed;

    // As it was when last seen open: closing windows fade out without these.
    wf::geometry_t geometry = {0, 0, 0, 0};
    bool square = false, decorated = false, solid = false;

    void look()
    {
        auto toplevel = wf::toplevel_cast(view.lock().get());
        if (!toplevel || !toplevel->is_mapped())
        {
            return;
        }

        const auto& state = toplevel->toplevel()->current();
        const auto& m     = state.margins;
        geometry  = state.geometry;
        square    = state.fullscreen || state.tiled_edges;
        // lux-decoration's title bars round only the top.
        decorated = m.left || m.right || m.top || m.bottom;

        auto root = dynamic_cast<wf::scene::opaque_region_node_t*>(toplevel->get_surface_root_node().get());
        if (!root)
        {
            solid = false;
            return;
        }

        // What the program itself draws, without its edges. A program can only name
        // rectangles: with rounded corners, GTK leaves out all of the left and right
        // edge, as wide as the corners. One pixel more, for sizes that are rounded.
        const double edge = (square ? 0 : WINDOW_RADIUS) + 1;
        auto box = wf::shrink_geometry_by_margins(geometry, m);
        box = {box.x + edge, box.y + edge, box.width - 2 * edge, box.height - 2 * edge};
        if ((box.width <= 0) || (box.height <= 0))
        {
            solid = false;
            return;
        }

        wf::regionf_t open{box};
        open ^= root->get_opaque_region();
        solid = open.empty();
    }
};

// Tells the surfaces when something changes behind them. It listens to what every part of the scene has to draw again, as an output does,
// but knows which part it was. What it can't tell counts as a change.
class scene_watcher_t
{
    std::set<glass_node_t*>& surfaces;
    std::vector<wf::scene::render_instance_uptr> parts;
    std::list<wf::signal::connection_t<wf::scene::node_damage_signal>> inner_nodes;
    bool outdated = true;

    // Each part's place in the scene, from front to back. Only for comparing.
    std::map<const wf::scene::node_t*, size_t> places;

    // What was told, for each output's last frames. An output draws again also what
    // changed since the buffer it draws to was last shown.
    static constexpr size_t FRAMES = 6;
    std::map<wf::output_t*, std::deque<wf::regionf_t>> told;

    wf::signal::connection_t<wf::scene::root_node_update_signal> on_scene_changed =
        [=] (wf::scene::root_node_update_signal *ev)
    {
        constexpr uint32_t parts_changed =
            wf::scene::update_flag::CHILDREN_LIST | wf::scene::update_flag::ENABLED;
        if ((ev->flags & parts_changed) && !(ev->flags & wf::scene::update_flag::MASKED))
        {
            // Let go of the parts now, as Wayfire's own renderer does, not at the next
            // frame: their node may be gone by then, and they'd still listen to what's in
            // it. The end of dragging a window crashed on that.
            let_go();
        }
    };

    wf::signal::connection_t<wf::output_removed_signal> on_output_removed = [=] (wf::output_removed_signal *ev)
    {
        // The parts know their output.
        let_go();
        told.erase(ev->output);
    };

    // Until the next frame, which listens again.
    void let_go()
    {
        parts.clear();
        inner_nodes.clear();
        places.clear();
        outdated = true;
        forget_all();
    }

    // At `place` or anywhere behind it.
    void changed(wf::regionf_t region, wf::output_t *output, size_t place)
    {
        if (output)
        {
            region += wf::origin(output->get_layout_geometry());
        }

        for (auto& [_, frames] : told)
        {
            frames.back() |= region;
        }

        for (auto surface : surfaces)
        {
            // What's above isn't in the picture: it's drawn later.
            auto own = places.find(surface->get_part());
            if ((own != places.end()) && (place <= own->second))
            {
                continue;
            }

            if (!(surface->kept.area & region).empty())
            {
                surface->forget();
            }
        }
    }

    // Nodes that only hold others. Any other kind is one part, with all that's in it.
    static bool only_holds(wf::scene::node_t *node)
    {
        if (typeid(*node) == typeid(wf::scene::floating_inner_node_t))
        {
            return true;
        }

        if (auto tag = dynamic_cast<wf::view_node_tag_t*>(node))
        {
            auto view = tag->get_view();
            return view && (view->get_root_node().get() == node);
        }

        return (node == wf::get_core().scene().get()) || (node->stringify().rfind("workspace-set id=", 0) == 0);
    }

    void listen_to(wf::scene::node_t *node, wf::output_t *output)
    {
        if (!node->is_enabled())
        {
            return;
        }

        auto screen = dynamic_cast<wf::scene::output_node_t*>(node);
        if (screen)
        {
            output = screen->get_output();
            if (!output)
            {
                return;
            }
        } else if (!only_holds(node))
        {
            const size_t place = places.size();
            places[node] = place;
            node->gen_render_instances(parts, [=] (const wf::regionf_t& region)
            {
                changed(region, output, place);
            }, nullptr);
            return;
        }

        inner_nodes.emplace_back([=] (wf::scene::node_damage_signal *ev)
        {
            changed(ev->region, output, std::numeric_limits<size_t>::max());
        });
        node->connect(&inner_nodes.back());
        for (auto& child : node->get_children())
        {
            listen_to(child.get(), output);
        }
    }

  public:
    scene_watcher_t(std::set<glass_node_t*>& surfaces) : surfaces(surfaces)
    {
        wf::get_core().scene()->connect(&on_scene_changed);
        wf::get_core().output_layout->connect(&on_output_removed);
    }

    void forget_all()
    {
        for (auto surface : surfaces)
        {
            surface->forget();
        }
    }

    // The output this is the picture of, if it's no other: a workspace in the overview, say.
    static wf::output_t *get_output(const wf::render_target_t& target, wf::pointf_t offset_of(wf::output_t*))
    {
        for (auto output : wf::get_core().output_layout->get_outputs())
        {
            const auto screen = output->render->get_target_framebuffer();
            if (target.get_buffer() && (target.get_buffer() == screen.get_buffer()) && !target.subbuffer &&
                (target.geometry == output->get_relative_geometry() + offset_of(output)))
            {
                return output;
            }
        }

        return nullptr;
    }

    // Before anything is drawn. `damage` is what will be, in global coordinates.
    void start_frame(const wf::render_target_t& target, const wf::regionf_t& damage, int reach)
    {
        auto output = get_output(target, [] (wf::output_t *o) { return wf::origin(o->get_layout_geometry()); });
        if (!output)
        {
            return;
        }

        if (outdated)
        {
            // Also what was kept since: nothing told of changes.
            let_go();
            outdated = false;
            listen_to(wf::get_core().scene().get(), nullptr);
        }

        // Plugins can have an output draw again without any part of the scene saying so.
        auto& frames = told[output];
        wf::regionf_t untold = damage;
        for (auto region : frames)
        {
            region.expand_edges(2 * reach + 4);
            untold ^= region;
        }

        frames.push_back({});
        while (frames.size() > FRAMES)
        {
            frames.pop_front();
        }

        const auto now = std::chrono::steady_clock::now();
        for (auto surface : surfaces)
        {
            auto& kept = surface->kept;
            if (!(kept.area & untold).empty())
            {
                surface->forget();
            }

            if (kept.picture.get_buffer() && (now - kept.used > UNUSED))
            {
                kept.valid = false;
                kept.picture.free();
            }
        }
    }
};

class glass_render_instance_t : public wf::scene::transformer_render_instance_t<glass_node_t>
{
    glass_node_t::saved_pixels_t *saved_pixels = nullptr;

    // Blur what's drawn again, or all of it to keep the picture, or use the one kept.
    enum class way_t { BLUR, KEEP, KEPT };
    way_t way = way_t::BLUR;
    moment_t scheduled;

  public:
    using transformer_render_instance_t::transformer_render_instance_t;

    ~glass_render_instance_t()
    {
        release_saved_pixels();
    }

    void release_saved_pixels()
    {
        if (saved_pixels)
        {
            saved_pixels->region.clear();
            saved_pixels->taken = false;
            saved_pixels = nullptr;
        }
    }

    void schedule_instructions(std::vector<wf::scene::render_instruction_t>& instructions,
        const wf::render_target_t& target, wf::regionf_t& damage) override
    {
        // Without any glass, as the panel over the wallpaper, it's a surface like others.
        const auto named = self->get_glass();
        if (self->is_solid_now() || (named && named->empty()))
        {
            for (auto& child : children)
            {
                child->schedule_instructions(instructions, target, damage);
            }

            return;
        }

        const auto bbox = self->get_bounding_box();
        wf::regionf_t repaint = damage & bbox;
        repaint &= target.geometry;
        if (repaint.empty())
        {
            return;
        }

        const auto shape = self->get_shape();
        const auto glass = shape ? shape->bounding_box() : named ? around(*named, target, bbox) : bbox;
        way = choose_way(target, bbox, glass);
        if (way == way_t::KEPT)
        {
            instructions.push_back(wf::scene::render_instruction_t{
                        .instance = this,
                        .target   = target,
                        .damage   = repaint,
                    });
            return;
        }

        // The blur of a pixel needs those around it, which therefore are drawn again
        // too. But their own blur is wrong then, for the same reason. So they're kept as
        // they are now, and put back afterwards.
        wf::regionf_t padded = repaint & glass;
        if (way == way_t::KEEP)
        {
            padded = wf::regionf_t{glass};
            padded &= bbox;
            padded &= target.geometry;
        } else if (named)
        {
            padded &= *named;
        }

        if ((way != way_t::KEEP) && !padded.empty())
        {
            padded.expand_edges(self->painter->reach(target));
            padded &= glass;
            padded &= bbox;
            padded &= target.geometry;
        }

        release_saved_pixels();
        saved_pixels = self->take_saved_pixels();
        saved_pixels->region = target.framebuffer_region_from_geometry_region(padded) ^
            target.framebuffer_region_from_geometry_region(damage);

        damage  |= padded;
        repaint |= padded;

        if (!saved_pixels->region.empty())
        {
            saved_pixels->pixels.allocate(target.get_size());
            wf::gles::run_in_context_if_gles([&]
            {
                copy_saved_pixels(target, saved_pixels->pixels.get_renderbuffer());
            });
        }

        instructions.push_back(wf::scene::render_instruction_t{
                    .instance = this,
                    .target   = target,
                    .damage   = repaint,
                });
    }

    void render(const wf::scene::render_instruction_t& data) override
    {
        const auto bbox = self->get_bounding_box();
        data.pass->custom_gles_subpass([&]
        {
            wf::dimensionsf_t size;
            auto contents = get_texture(data.target.scale, &size);
            if (contents && !data.damage.empty())
            {
                draw(data, wf::gles_texture_t{contents}, wf::construct_box(wf::origin(bbox), size));
            }

            GL_CALL(glDisable(GL_SCISSOR_TEST));
            if (saved_pixels && !saved_pixels->region.empty())
            {
                copy_saved_pixels(saved_pixels->pixels.get_renderbuffer(), data.target);
            }

            wf::gles::bind_render_buffer(data.target);
        });
        release_saved_pixels();
    }

    wf::scene::direct_scanout try_scanout(wf::output_t *output) override
    {
        if (self->is_solid())
        {
            return wf::scene::try_scanout_from_list(children, output);
        }

        // It can't be shown without what's behind it, and nothing behind it alone.
        const bool visible = self->get_bounding_box() & output->get_relative_geometry();
        return visible ? wf::scene::direct_scanout::OCCLUSION : wf::scene::direct_scanout::SKIP;
    }

    void compute_visibility(wf::output_t *output, wf::regionf_t& visible) override
    {
        if (self->is_solid())
        {
            // It hides what's below, as without this node.
            wf::scene::compute_visibility_from_list(children, output, visible, {0, 0});
        } else
        {
            transformer_render_instance_t::compute_visibility(output, visible);
        }
    }

  private:
    // One box around all of the glass, with what its blur needs next to it: without that
    // the blur has another color at the edges.
    wf::geometry_t around(wf::regionf_t glass, const wf::render_target_t& target, wf::geometry_t surface)
    {
        glass.expand_edges(self->painter->reach(target));
        glass &= surface;
        const auto box = glass.get_extents();
        return {box.x1, box.y1, box.x2 - box.x1, box.y2 - box.y1};
    }

    way_t choose_way(const wf::render_target_t& target, wf::geometry_t bbox, wf::geometry_t glass)
    {
        if (!self->painter->watcher || (glass.width <= 0) || (glass.height <= 0))
        {
            return way_t::BLUR;
        }

        auto output = scene_watcher_t::get_output(target, [] (wf::output_t*) { return wf::pointf_t{0, 0}; });
        if (!output)
        {
            return way_t::BLUR;
        }

        auto& kept = self->kept;
        scheduled = std::chrono::steady_clock::now();
        self->look_at_place(output, target, bbox, glass);
        if (kept.valid)
        {
            kept.used = scheduled;
            return way_t::KEPT;
        }

        return scheduled - kept.changed > QUIET ? way_t::KEEP : way_t::BLUR;
    }

    void copy_saved_pixels(const wf::render_buffer_t& from, const wf::render_buffer_t& to)
    {
        GLuint from_fb = wf::gles::ensure_render_buffer_fb_id(from);
        wf::gles::bind_render_buffer(to);
        GL_CALL(glBindFramebuffer(GL_READ_FRAMEBUFFER, from_fb));
        for (const auto& box : saved_pixels->region)
        {
            GL_CALL(glBlitFramebuffer(box.x1, box.y1, box.x2, box.y2,
                box.x1, box.y1, box.x2, box.y2, GL_COLOR_BUFFER_BIT, GL_NEAREST));
        }
    }

    // `box` is where the texture goes, before it's fitted to the screen's pixels.
    void draw(const wf::scene::render_instruction_t& data, const wf::gles_texture_t& texture,
        wf::geometry_t box)
    {
        auto& painter = *self->painter;
        auto& target  = data.target;
        const auto shape = self->get_shape();

        // Nothing shows through what's opaque. At its edge the blur still needs it.
        wf::regionf_t behind = data.damage;
        if (shape)
        {
            behind &= shape->bounding_box();
        }

        // One that's kept is needed there too: later it may not be opaque.
        if (way != way_t::KEEP)
        {
            auto opaque = self->get_opaque_region();
            opaque.expand_edges(-painter.reach(target));
            behind ^= opaque;
        }

        // In the screen's pixels, so that the two parts don't overlap where they meet.
        auto with_glass = target.framebuffer_region_from_geometry_region(data.damage);
        wf::region_t without_glass;
        if (const auto named = self->get_glass())
        {
            without_glass = with_glass ^ target.framebuffer_region_from_geometry_region(*named);
            with_glass   ^= without_glass;
            if (with_glass.empty())
            {
                behind.clear();
            } else
            {
                // All between the parts too when it's kept: they may move in there.
                auto needed = *named;
                needed.expand_edges(painter.reach(target));
                behind &= way == way_t::KEEP ?
                    wf::regionf_t{around(*named, target, self->get_bounding_box())} : needed;
            }
        }

        glm::mat4 background_matrix{1.0};
        wf::geometry_t place;
        const auto quad = target.aligned_geometry_from_geometry_box(box);
        const auto on_screen = target.framebuffer_box_from_geometry_box(quad);
        if (!behind.empty())
        {
            auto& kept = self->kept;
            if (way != way_t::KEPT)
            {
                blur_result_t::prepare(*painter.blur, target, behind);
                place = blur_result_t::place(*painter.blur);
            } else
            {
                place = kept.place;
            }

            if (way == way_t::KEEP)
            {
                std::swap(kept.picture, blur_result_t::picture(*painter.blur));
                kept.place = place;
                kept.used  = scheduled;
                // Unless something changed since.
                kept.valid = kept.changed < scheduled;
            }

            background_matrix = get_background_matrix(target, on_screen, place);
        }

        auto& picture = way == way_t::BLUR ? blur_result_t::picture(*painter.blur) : self->kept.picture;

        const float vertices[] = {
            (float)quad.x, (float)(quad.y + quad.height),
            (float)(quad.x + quad.width), (float)(quad.y + quad.height),
            (float)(quad.x + quad.width), (float)quad.y,
            (float)quad.x, (float)quad.y,
        };
        static const float uvs[] = {0, 0, 1, 0, 1, 1, 0, 1};

        auto& program = painter.program;
        program.use(texture.type);
        program.attrib_pointer("position", 2, 0, vertices);
        program.attrib_pointer("uv_in", 2, 0, uvs);
        program.uniformMatrix4f("mvp", wf::gles::render_target_aligned_orthographic_projection(target));
        program.uniformMatrix4f("background_uv_matrix", background_matrix);
        program.uniform1i("background", 1);
        program.uniform1f("saturation", painter.saturation);
        program.uniform1f("alpha_threshold", painter.alpha_threshold);
        program.uniform1f("alpha_exponent", painter.alpha_exponent);

        glm::mat4 window_matrix{1.0};
        double window_scale = 1;
        wf::dimensionsf_t window_size{0, 0};
        if (behind.empty())
        {
            // All of it opaque or outside: a window of no size around nothing.
            window_size   = {1e-3, 1e-3};
            window_matrix = nowhere();
        } else if (shape)
        {
            window_size   = shape->size;
            window_matrix = get_window_matrix(*shape, box);
            const double pixels = 1.0 * on_screen.width * on_screen.height / (quad.width * quad.height);
            window_scale = std::sqrt(pixels *
                std::abs(shape->right.x * shape->down.y - shape->right.y * shape->down.x));
        }

        program.uniformMatrix4f("window_matrix", window_matrix);
        program.uniform2f("window_size", window_size.width, window_size.height);
        program.uniform2f("window_radius", shape ? shape->top_radius : 0, shape ? shape->bottom_radius : 0);
        program.uniform1f("window_scale", window_scale);

        program.set_active_texture(texture);
        GL_CALL(glActiveTexture(GL_TEXTURE1));
        GL_CALL(glBindTexture(GL_TEXTURE_2D, behind.empty() ? 0 :
            wf::gles_texture_t::from_aux(picture).tex_id));

        wf::gles::bind_render_buffer(target);
        GL_CALL(glEnable(GL_BLEND));
        GL_CALL(glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA));
        draw_quad(target, with_glass);
        if (!without_glass.empty())
        {
            program.uniformMatrix4f("window_matrix", nowhere());
            program.uniform2f("window_size", 1e-3, 1e-3);
            draw_quad(target, without_glass);
        }

        GL_CALL(glBindTexture(GL_TEXTURE_2D, 0));
        GL_CALL(glActiveTexture(GL_TEXTURE0));
        GL_CALL(glBindTexture(texture.target, 0));
        program.deactivate();
    }

    static void draw_quad(const wf::render_target_t& target, const wf::region_t& region)
    {
        for (const auto& box : region)
        {
            wf::gles::scissor_render_buffer(target, wlr_box_from_pixman_box(box));
            GL_CALL(glDrawArrays(GL_TRIANGLE_FAN, 0, 4));
        }
    }

    // Puts every pixel outside the window.
    static glm::mat4 nowhere()
    {
        return glm::translate(glm::mat4(1.0), glm::vec3{-1e4, -1e4, 0});
    }

    // From the surface's texture coordinates, minus 0.5, to those of the blurred picture,
    // which is only as large as what's drawn again. As in Wayfire's blur, with the
    // screen's rotation.
    static glm::mat4 get_background_matrix(const wf::render_target_t& target, wlr_box surface,
        wf::geometry_t blurred)
    {
        const glm::vec3 scale{surface.width / blurred.width, surface.height / blurred.height, 1.0};
        const glm::vec3 offset{
            (surface.x + surface.width / 2.0 - blurred.x - blurred.width / 2.0) / surface.width,
            (surface.y + surface.height / 2.0 - blurred.y - blurred.height / 2.0) / surface.height,
            0.0};
        return glm::scale(glm::mat4(1.0), scale) * glm::translate(glm::mat4(1.0), offset) *
               wf::gles::output_transform(target);
    }

    // From the surface's texture coordinates, which start at the bottom, to the window's
    // own, which start at its top left corner.
    static glm::mat4 get_window_matrix(const window_shape_t& shape, wf::geometry_t box)
    {
        glm::dmat4 to_place{1.0};
        to_place[0] = {box.width, 0, 0, 0};
        to_place[1] = {0, -box.height, 0, 0};
        to_place[3] = {box.x, box.y + box.height, 0, 1};

        glm::dmat4 window{1.0};
        window[0] = {shape.right.x, shape.right.y, 0, 0};
        window[1] = {shape.down.x, shape.down.y, 0, 0};
        window[3] = {shape.origin.x, shape.origin.y, 0, 1};
        return glm::mat4(glm::inverse(window) * to_place);
    }
};

void glass_node_t::gen_render_instances(std::vector<wf::scene::render_instance_uptr>& instances,
    wf::scene::damage_callback push_damage, wf::output_t *shown_on)
{
    auto instance = std::make_unique<glass_render_instance_t>(this, push_damage, shown_on);
    if (instance->has_instances())
    {
        instances.push_back(std::move(instance));
    }
}

class lux_glass_t : public wf::plugin_interface_t
{
    std::shared_ptr<painter_t> painter;
    wf::view_matcher_t surfaces{"blur/blur_by_default"};
    wf::option_wrapper_t<bool> windows{"lux-glass/windows"};
    wf::option_wrapper_t<bool> keep{"lux-glass/keep"};
    wf::option_wrapper_t<std::string> plugins{"core/plugins"};

    wf::shared_data::ref_ptr_t<wf::ipc::method_repository_t> ipc;
    std::set<wf::ipc::client_interface_t*> watchers;

    // From the start: what was kept before may be out of date.
    void watch()
    {
        painter->watcher.reset();
        if (keep)
        {
            painter->watcher = std::make_shared<scene_watcher_t>(painter->surfaces);
            painter->watcher->forget_all();
        }
    }

    bool works() const
    {
        return painter && painter->works;
    }

    // Wayfire's blur plugin already makes room for the blur in every frame.
    bool has_wayfires_blur = false;

    void look_for_wayfires_blur()
    {
        std::istringstream list{(std::string)plugins};
        std::string name;
        has_wayfires_blur = false;
        while (list >> name)
        {
            has_wayfires_blur |= name == "blur";
        }
    }

    wf::signal::connection_t<wf::render_pass_begin_signal> on_render_pass_begin =
        [=] (wf::render_pass_begin_signal *ev)
    {
        const auto target = ev->pass.get_target();
        if (works() && painter->watcher)
        {
            painter->watcher->start_frame(target, ev->damage, painter->reach(target));
        }

        // What changes next to a surface changes the blur in it, too.
        if (works() && !has_wayfires_blur)
        {
            ev->damage.expand_edges(painter->reach(target));
            ev->damage &= target.geometry;
        }
    };

    wf::signal::connection_t<wf::view_mapped_signal> on_view_mapped = [=] (wf::view_mapped_signal *ev)
    {
        update(ev->view);
    };

    wf::signal::connection_t<lux::glass_request_signal> on_request = [=] (lux::glass_request_signal *ev)
    {
        if (works())
        {
            const auto& at = ev->place;
            ev->node = std::make_shared<glass_node_t>(window_shape_t{{at.x, at.y}, {1, 0}, {0, 1},
                {at.width, at.height}, ev->radius, ev->radius}, painter);
        }
    };

    wf::signal::connection_t<wf::ipc::client_disconnected_signal> on_watcher_gone =
        [=] (wf::ipc::client_disconnected_signal *ev)
    {
        watchers.erase(ev->client);
    };

    // The glass moved or changed its size. The picture's own damage may leave some out.
    void on_glass_changed(wlr_surface *surface, const wf::region_t& before, const wf::region_t& now)
    {
        auto view = wf::wl_surface_to_wayfire_view(surface->resource);
        if (!view || (view->get_wlr_surface() != surface))
        {
            return;
        }

        if (auto node = view->get_transformed_node()->get_transformer<glass_node_t>())
        {
            wf::scene::damage_node(node, node->place(before) | node->place(now));
        }
    }

    void update(wayfire_view view)
    {
        const bool wanted = works() && (surfaces.matches(view) || (windows && wf::toplevel_cast(view)));
        auto transformers = view->get_transformed_node();
        auto ours = transformers->get_transformer<glass_node_t>();
        if (wanted)
        {
            transformers->rem_transformer<wf::scene::floating_inner_node_t>(WAYFIRES_BLUR);
            if (!ours)
            {
                transformers->add_transformer(std::make_shared<glass_node_t>(view, painter),
                    wf::TRANSFORMER_BLUR);
            }
        } else if (ours)
        {
            transformers->rem_transformer(ours);
        }
    }

    void update_all()
    {
        for (auto& view : wf::get_core().get_all_views())
        {
            if (view->is_mapped())
            {
                update(view);
            }
        }
    }

    wf::json_t state() const
    {
        wf::json_t state;
        state["limit"]   = works();
        state["windows"] = works() && windows;
        return state;
    }

    void tell_watchers()
    {
        // One that's gone is taken from the list while it's written to.
        for (auto watcher : std::set{watchers})
        {
            if (watchers.count(watcher))
            {
                watcher->send_json(state());
            }
        }
    }

  public:
    void init() override
    {
        ipc->register_method("lux-glass/state", [=] (wf::json_t) { return state(); });
        ipc->register_method("lux-glass/watch",
            [=] (wf::json_t, wf::ipc::client_interface_t *client)
        {
            if (client)
            {
                watchers.insert(client);
            }

            return state();
        });
        ipc->connect(&on_watcher_gone);

        if (!wf::get_core().is_gles2())
        {
            LOGE("lux-glass: needs the GLES renderer; nothing gets a limit");
            return;
        }

        painter = std::make_shared<painter_t>();
        if (!painter->works)
        {
            LOGE("lux-glass: the shaders don't compile; nothing gets a limit");
        }

        if (painter->works)
        {
            painter->effects = std::make_unique<lux::background_effects_t>(wf::get_core().display,
                [=] (wlr_surface *surface, const wf::region_t& before, const wf::region_t& now)
            {
                on_glass_changed(surface, before, now);
            });
        }

        watch();
        keep.set_callback([=]
        {
            watch();
            wf::scene::damage_node(wf::get_core().scene(), wf::get_core().scene()->get_bounding_box());
        });
        look_for_wayfires_blur();
        plugins.set_callback([=] { look_for_wayfires_blur(); });
        painter->method.set_callback([=]
        {
            painter->choose_blur();
            watch();
            update_all();
            wf::scene::damage_node(wf::get_core().scene(), wf::get_core().scene()->get_bounding_box());
            tell_watchers();
        });
        windows.set_callback([=]
        {
            update_all();
            tell_watchers();
        });
        wf::get_core().connect(&on_render_pass_begin);
        wf::get_core().connect(&on_view_mapped);
        wf::get_core().connect(&on_request);
        update_all();
    }

    void fini() override
    {
        ipc->unregister_method("lux-glass/state");
        ipc->unregister_method("lux-glass/watch");
        if (!painter)
        {
            return;
        }

        // No surface may be in use from here on; those still drawn keep the painter.
        painter->works = false;
        painter->effects.reset();
        painter->watcher.reset();
        painter->method.set_callback(nullptr);
        for (auto& view : wf::get_core().get_all_views())
        {
            update(view);
        }

        tell_watchers();
        painter.reset();
    }
};
}

DECLARE_WAYFIRE_PLUGIN(lux_glass_t);
