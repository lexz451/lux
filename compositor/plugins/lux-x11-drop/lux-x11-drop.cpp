// lux-x11-drop: files dropped on Wine programs arrive.
//
// When something dragged from a Wayland program is let go over an X11 window, wlroots sends
// XdndDrop and right after it XdndLeave, since the drag is over. After a drop there should be
// no XdndLeave. Most programs have taken the drop by then. Wine, as patched in the COPR Lux
// has it from, takes it a moment later, and by then the XdndLeave made it forget the files.
//
// wlroots sends it when the drag's focus goes, and has to notice that: its own state depends on
// it. So it does all it did, but for that moment the window has a number that no window
// has, and the X server throws the message away. All other messages stay.
//
// To be rid of this: wlroots would have to leave the message out after a drop
// (seat_handle_drag_focus in xwayland/selection/dnd.c).
#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/seat.hpp>
#include <wayfire/util.hpp>

extern "C"
{
#include <wlr/xwayland.h>
}

class lux_x11_drop_t : public wf::plugin_interface_t
{
    // X11 never gives out numbers with the highest three bits set.
    static constexpr xcb_window_t NOBODY = 0xffffffff;

    // Around wlroots' own listener: one is called before it, one after.
    struct edge_t
    {
        wl_listener listener;
        lux_x11_drop_t *self;
    };
    edge_t before, after;

    wlr_drag *drag = nullptr;
    wlr_xwayland_surface *target = nullptr;
    xcb_window_t number = XCB_WINDOW_NONE;

    wf::wl_listener_wrapper on_start, on_drop, on_end, on_gone;

    static void focus_goes(wl_listener *listener, void*)
    {
        edge_t *edge = wl_container_of(listener, edge, listener);
        auto self    = edge->self;
        if (!self->drag->focus)
        {
            self->number = self->target->window_id;
            self->target->window_id = NOBODY;
        }
    }

    static void focus_went(wl_listener *listener, void*)
    {
        edge_t *edge = wl_container_of(listener, edge, listener);
        auto self    = edge->self;
        if (self->number != XCB_WINDOW_NONE)
        {
            self->target->window_id = self->number;
            self->number = XCB_WINDOW_NONE;
        }

        // Once is all.
        self->let_go();
    }

    void let_go()
    {
        for (auto edge : {&before, &after})
        {
            wl_list_remove(&edge->listener.link);
            wl_list_init(&edge->listener.link);
        }

        on_gone.disconnect();
        target = nullptr;
    }

    void dropped()
    {
        let_go();
        target = drag->focus ? wlr_xwayland_surface_try_from_wlr_surface(drag->focus) : nullptr;
        if (target)
        {
            auto& listeners = drag->events.focus.listener_list;
            wl_list_insert(&listeners, &before.listener.link);
            wl_list_insert(listeners.prev, &after.listener.link);
            // With another button still held, the drag outlives the drop.
            on_gone.connect(&target->events.destroy);
        }
    }

    void ended()
    {
        let_go();
        on_drop.disconnect();
        on_end.disconnect();
        drag = nullptr;
    }

  public:
    void init() override
    {
        before = {{.link = {}, .notify = focus_goes}, this};
        after  = {{.link = {}, .notify = focus_went}, this};
        wl_list_init(&before.listener.link);
        wl_list_init(&after.listener.link);

        on_drop.set_callback([=] (void*) { dropped(); });
        on_gone.set_callback([=] (void*) { let_go(); });
        on_end.set_callback([=] (void*) { ended(); });
        on_start.set_callback([=] (void *data)
        {
            drag = static_cast<wlr_drag*>(data);
            on_drop.connect(&drag->events.drop);
            on_end.connect(&drag->events.destroy);
        });
        on_start.connect(&wf::get_core().get_current_seat()->events.start_drag);
    }

    void fini() override
    {
        on_start.disconnect();
        ended();
    }
};

DECLARE_WAYFIRE_PLUGIN(lux_x11_drop_t);
