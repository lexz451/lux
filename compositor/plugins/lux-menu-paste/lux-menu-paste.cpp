// lux-menu-paste: Paste in an app's menu pastes.
//
// A GTK app closes its menu first, and asks for what was copied right after that. The
// menu had the keyboard, so Wayfire gives it back to the window, and wlroots tells the
// app about the clipboard anew at every such change, also within one app. With that it
// drops what it offered before. The app's question is about the old offer and is already
// on its way: it gets nothing, and nothing is pasted.
//
// So when a menu closes, the offers are kept out of wlroots' list for a moment. Nobody
// sees more than before: they are the focused app's own, and wlroots still drops them when
// something else is copied, or the app goes.
//
// To be rid of this: wlroots would have to leave the offers alone when the keyboard
// stays with the same client (wlr_seat_keyboard_enter).
#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/util.hpp>
#include <wayfire/view.hpp>

extern "C"
{
#include <wlr/types/wlr_xdg_shell.h>
}

// Longer than an app takes to ask.
static constexpr uint32_t KEPT_MS = 1000;

class lux_menu_paste_t : public wf::plugin_interface_t
{
    wl_list kept;
    wf::wl_timer<false> timer;

    void give_back()
    {
        wl_list_insert_list(&wf::get_core().get_current_seat()->selection_offers, &kept);
        wl_list_init(&kept);
    }

    // Before the keyboard goes back to the window.
    wf::signal::connection_t<wf::view_pre_unmap_signal> on_unmap = [=] (wf::view_pre_unmap_signal *ev)
    {
        auto surface = ev->view->get_wlr_surface();
        auto seat    = wf::get_core().get_current_seat();
        auto focused = seat->keyboard_state.focused_client;
        if (!surface || !wlr_xdg_popup_try_from_wlr_surface(surface) ||
            !focused || (focused->client != wl_resource_get_client(surface->resource)))
        {
            return;
        }

        wl_list_insert_list(&kept, &seat->selection_offers);
        wl_list_init(&seat->selection_offers);
        timer.set_timeout(KEPT_MS, [=] () { give_back(); });
    };

  public:
    void init() override
    {
        wl_list_init(&kept);
        wf::get_core().connect(&on_unmap);
    }

    void fini() override
    {
        on_unmap.disconnect();
        timer.disconnect();
        give_back();
    }
};

DECLARE_WAYFIRE_PLUGIN(lux_menu_paste_t);
