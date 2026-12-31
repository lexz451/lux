// lux-x11-menus: menus that Wine programs open from a tray icon close again.
//
// A menu closes when something else is clicked. X11 programs hear of a click only in X11
// windows, and mostly take the pointer or the keyboard while their menu is open. From a tray
// icon neither works: the program has no window there. The menu then stays until something
// in it is picked.
//
// So at a click elsewhere, or Escape, the menu gets a click just outside of it, sent to that
// window alone. No other program hears of it, and what was clicked still gets its own.
//
// To be rid of this: Wine would have to give its icons to the panel itself, with their menus
// (https://bugs.winehq.org/show_bug.cgi?id=53572).
#include <algorithm>
#include <cstdlib>
#include <linux/input-event-codes.h>
#include <thread>
#include <vector>

#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/seat.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/toplevel-view.hpp>
#include <wayfire/view.hpp>
#include <xcb/xcb.h>

extern "C"
{
#include <wlr/xwayland.h>
}

class lux_x11_menus_t : public wf::plugin_interface_t
{
    struct menu_t
    {
        wf::view_interface_t *view;
        xcb_window_t window;
        int x, y;
    };
    // A menu, and those opened from it.
    std::vector<menu_t> menus;

    static wlr_xwayland_surface *x11(wayfire_view view)
    {
        auto surface = view ? view->get_wlr_surface() : nullptr;
        return surface ? wlr_xwayland_surface_try_from_wlr_surface(surface) : nullptr;
    }

    // Windows that come by themselves, and have to stay.
    static bool is_no_menu(wlr_xwayland_surface *window)
    {
        for (auto type : {WLR_XWAYLAND_NET_WM_WINDOW_TYPE_TOOLTIP, WLR_XWAYLAND_NET_WM_WINDOW_TYPE_NOTIFICATION,
            WLR_XWAYLAND_NET_WM_WINDOW_TYPE_DND, WLR_XWAYLAND_NET_WM_WINDOW_TYPE_SPLASH})
        {
            if (wlr_xwayland_surface_has_window_type(window, type))
            {
                return true;
            }
        }

        // What holds the icons is out of sight.
        return !window->override_redirect || (window->x + window->width <= 0);
    }

    wf::signal::connection_t<wf::view_mapped_signal> on_map = [=] (wf::view_mapped_signal *ev)
    {
        auto window = x11(ev->view);
        if (!window || is_no_menu(window))
        {
            return;
        }

        // With the keyboard in one of its windows, the program sees for itself.
        auto active = wf::toplevel_cast(wf::get_core().seat->get_active_view());
        auto other  = active ? x11(active) : nullptr;
        if (!other || (other->pid != window->pid))
        {
            menus.push_back({ev->view.get(), window->window_id, window->x, window->y});
        }
    };

    wf::signal::connection_t<wf::view_unmapped_signal> on_unmap = [=] (wf::view_unmapped_signal *ev)
    {
        auto gone = [&] (const menu_t& menu) { return menu.view == ev->view.get(); };
        menus.erase(std::remove_if(menus.begin(), menus.end(), gone), menus.end());
    };

    void close()
    {
        // In a thread: Xwayland may be waiting for Wayfire at this moment.
        std::thread([display = wf::get_core().get_xwayland_display(), menu = menus.front()]
        {
            auto connection = xcb_connect(display.c_str(), nullptr);
            if (!xcb_connection_has_error(connection))
            {
                xcb_button_press_event_t click{};
                click.response_type = XCB_BUTTON_PRESS;
                click.detail = XCB_BUTTON_INDEX_1;
                click.root   = xcb_setup_roots_iterator(xcb_get_setup(connection)).data->root;
                click.event  = menu.window;
                click.root_x = click.root_y = -1;
                click.event_x = -1 - menu.x;
                click.event_y = -1 - menu.y;
                click.same_screen = true;
                xcb_send_event(connection, false, menu.window, 0, reinterpret_cast<const char*>(&click));
                click.response_type = XCB_BUTTON_RELEASE;
                click.state = XCB_BUTTON_MASK_1;
                xcb_send_event(connection, false, menu.window, 0, reinterpret_cast<const char*>(&click));
                xcb_flush(connection);
                // Waits until they have arrived.
                free(xcb_get_input_focus_reply(connection, xcb_get_input_focus(connection), nullptr));
            }

            xcb_disconnect(connection);
        }).detach();
    }

    wf::signal::connection_t<wf::input_event_signal<wlr_pointer_button_event>> on_button =
        [=] (wf::input_event_signal<wlr_pointer_button_event> *ev)
    {
        if (!menus.empty() && (ev->event->state == WL_POINTER_BUTTON_STATE_PRESSED) &&
            !x11(wf::get_core().get_cursor_focus_view()))
        {
            close();
        }
    };

    wf::signal::connection_t<wf::input_event_signal<wlr_keyboard_key_event>> on_key =
        [=] (wf::input_event_signal<wlr_keyboard_key_event> *ev)
    {
        if (!menus.empty() && (ev->event->keycode == KEY_ESC) &&
            (ev->event->state == WL_KEYBOARD_KEY_STATE_PRESSED))
        {
            // Not for the window that has the keyboard.
            ev->mode = wf::input_event_processing_mode_t::NO_CLIENT;
            close();
        }
    };

  public:
    void init() override
    {
        wf::get_core().connect(&on_map);
        wf::get_core().connect(&on_unmap);
        wf::get_core().connect(&on_button);
        wf::get_core().connect(&on_key);
    }
};

DECLARE_WAYFIRE_PLUGIN(lux_x11_menus_t);
