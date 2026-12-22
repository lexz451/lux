/*
 * Windows dragged with the move plugin stop at the bottom of the panel: their
 * top edge can't leave the work area (the screen without the panel) upwards.
 * The pointer goes on, so reaching the panel with it still maximizes them.
 *
 * Wayfire's drag helper is shared by every plugin that uses it. It tells of
 * each motion, and this answers one that went too far with a corrected one,
 * before anything is drawn. The window is dropped where it was drawn.
 *
 * The helper draws dragged windows in front of everything. This puts them
 * below the panel and the dock, where they are the rest of the time.
 */
#include <wayfire/core.hpp>
#include <wayfire/output.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/plugins/common/move-drag-interface.hpp>
#include <wayfire/plugins/common/shared-core-data.hpp>
#include <wayfire/scene-operations.hpp>
#include <wayfire/scene.hpp>
#include <wayfire/toplevel-view.hpp>
#include <wayfire/view-transform.hpp>
#include <wayfire/workarea.hpp>

class lux_move_t : public wf::plugin_interface_t
{
    wf::shared_data::ref_ptr_t<wf::move_drag::core_drag_t> drag;
    bool correcting = false;

    // Move the helper's node, which it adds in front of all layers and takes
    // out itself when the drag ends, behind everything in the top layer.
    void draw_below_top_layer()
    {
        auto root = wf::get_core().scene();
        for (auto& node : root->get_children())
        {
            if (node->stringify().rfind("move-drag-view", 0) == 0)
            {
                auto dragged = node->shared_from_this();
                wf::scene::remove_child(dragged);
                wf::scene::add_back(root->layers[(size_t)wf::scene::layer::TOP], dragged);
                return;
            }
        }
    }

    wf::signal::connection_t<wf::move_drag::drag_motion_signal> on_motion =
        [=] (wf::move_drag::drag_motion_signal *ev)
    {
        auto view   = drag->view;
        auto output = drag->current_output;
        // Only plain moves: the overview and exposé drag scaled windows.
        if (correcting || !view || !output || !output->is_plugin_active("move") ||
            view->pending_fullscreen())
        {
            return;
        }

        draw_below_top_layer();
        // A maximized window doesn't move until it's pulled off.
        if (drag->is_view_held_in_place())
        {
            return;
        }

        // Where it's drawn, in the layout's coordinates, and where it would be
        // without the drag. Both include the window's shadow; its geometry
        // doesn't.
        auto drawn  = view->get_transformed_node()->get_bounding_box();
        auto box    = view->get_surface_root_node()->get_bounding_box();
        auto shadow = view->get_geometry().y - box.y;
        auto limit  = output->get_layout_geometry().y + output->workarea->get_workarea().y;
        auto above  = limit - (drawn.y + shadow);
        if (above > 0)
        {
            correcting = true;
            drag->handle_motion({ev->current_position.x, ev->current_position.y + above});
            correcting = false;
        }
    };

  public:
    void init() override
    {
        drag->connect(&on_motion);
    }

    void fini() override
    {
        on_motion.disconnect();
    }
};

DECLARE_WAYFIRE_PLUGIN(lux_move_t);
