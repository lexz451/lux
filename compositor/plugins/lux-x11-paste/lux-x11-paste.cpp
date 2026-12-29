// lux-x11-paste: pasting works in Wine programs.
//
// Wine asks once what there is to paste: when it's told that something was copied. At that
// moment another program has the keyboard, and wlroots gives X11 programs nothing then, so
// that they can't read along. Wine never asks again and has nothing to paste.
//
// So X11 programs are told once more when the keyboard comes to one of them. wlroots then
// answers whoever asks, as it always did. Nothing copied is read here.
//
// wlroots has one signal for this, which clipboard histories (Vicinae) follow too. They're
// left out of it: they heard of the copy already, and would take it for another one.
//
// To be rid of this: wlroots would have to tell them itself (xwm_set_focused_window), or
// Wine ask again when it gets the focus.
#include <utility>

#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/seat.hpp>
#include <wayfire/view.hpp>

extern "C"
{
#include <wlr/xwayland.h>
}

class lux_x11_paste_t : public wf::plugin_interface_t
{
    bool in_x11 = false;

    static bool is_x11(wf::scene::node_ptr node)
    {
        auto view    = node ? wf::node_to_view(node) : nullptr;
        auto surface = view ? view->get_wlr_surface() : nullptr;
        return surface && wlr_xwayland_surface_try_from_wlr_surface(surface);
    }

    // Takes the listeners of clipboard histories off the signal.
    template<class Device>
    static void set_aside(wl_list *devices, wl_list *aside)
    {
        Device *device;
        wl_list_for_each(device, devices, link)
        {
            wl_list_remove(&device->WLR_PRIVATE.seat_set_selection.link);
            wl_list_insert(aside, &device->WLR_PRIVATE.seat_set_selection.link);
        }
    }

    static void tell_x11()
    {
        auto seat = wf::get_core().get_current_seat();
        // Without one, X11 programs know: nothing is offered, or an X11 program offers it.
        if (!seat->selection_source)
        {
            return;
        }

        auto& protocols = wf::get_core().protocols;
        wl_list aside;
        wl_list_init(&aside);
        set_aside<wlr_data_control_device_v1>(&protocols.data_control->devices, &aside);
        set_aside<wlr_ext_data_control_device_v1>(&protocols.ext_data_control->devices, &aside);
        // What an X11 program copied isn't announced: wlroots sees to that.
        wl_signal_emit_mutable(&seat->events.set_selection, seat);
        wl_list_insert_list(&seat->events.set_selection.listener_list, &aside);
    }

    // From one X11 window to the next they could ask all the time.
    wf::signal::connection_t<wf::keyboard_focus_changed_signal> on_focus =
        [=] (wf::keyboard_focus_changed_signal *ev)
    {
        bool was_in_x11 = std::exchange(in_x11, is_x11(ev->new_focus));
        if (in_x11 && !was_in_x11)
        {
            tell_x11();
        }
    };

  public:
    void init() override
    {
        wf::get_core().connect(&on_focus);
    }
};

DECLARE_WAYFIRE_PLUGIN(lux_x11_paste_t);
