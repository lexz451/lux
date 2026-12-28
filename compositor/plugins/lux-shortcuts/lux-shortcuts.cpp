/*
 * Tells Settings which keys were pressed, to set a shortcut with them, without
 * doing what they do now. Settings can't see those itself: Wayfire takes them.
 *
 * It adds one method to Wayfire's IPC, `lux-shortcuts/record`, with the
 * program's {"pid": ...}: it needs to have the keyboard focus. The next key
 * that isn't a modifier goes nowhere but into an event for the program that
 * asked, once:
 *
 *   {"event": "lux-shortcut", "binding": "<super> <shift> KEY_5"}
 *
 * or without a "binding" when it ended before: the program lost the focus, the
 * screen was locked, or 10 seconds went by. It also ends when the program
 * closes its connection, as when it crashes.
 *
 * Shortcuts are never turned off: this only takes a key before Wayfire looks
 * for one. Locking, leaving the session, Ctrl+Alt+F1 to F12, and the volume,
 * brightness, media and power keys aren't taken and work as always.
 */
#include <linux/input-event-codes.h>

#include <wayfire/config-backend.hpp>
#include <wayfire/config/compound-option.hpp>
#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/option-wrapper.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/plugins/common/shared-core-data.hpp>
#include <wayfire/plugins/ipc/ipc-helpers.hpp>
#include <wayfire/plugins/ipc/ipc-method-repository.hpp>
#include <wayfire/seat.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/util.hpp>
#include <wayfire/view.hpp>

static constexpr uint32_t SECONDS = 10;

// Also in shell/src/shortcuts.rs, which refuses them.
static bool is_hardware_key(uint32_t key)
{
    switch (key)
    {
      case KEY_MUTE:
      case KEY_VOLUMEDOWN:
      case KEY_VOLUMEUP:
      case KEY_MICMUTE:
      case KEY_BRIGHTNESSDOWN:
      case KEY_BRIGHTNESSUP:
      case KEY_KBDILLUMTOGGLE:
      case KEY_KBDILLUMDOWN:
      case KEY_KBDILLUMUP:
      case KEY_PLAYPAUSE:
      case KEY_PLAY:
      case KEY_PAUSECD:
      case KEY_PLAYCD:
      case KEY_STOPCD:
      case KEY_NEXTSONG:
      case KEY_PREVIOUSSONG:
      case KEY_FASTFORWARD:
      case KEY_REWIND:
      case KEY_POWER:
      case KEY_POWER2:
      case KEY_SLEEP:
      case KEY_SUSPEND:
      case KEY_WAKEUP:
      case KEY_RFKILL:
        return true;

      default:
        return false;
    }
}

static bool is_console_key(const wf::keybinding_t& pressed)
{
    const uint32_t key = pressed.get_key();
    return (pressed.get_modifiers() == (WLR_MODIFIER_CTRL | WLR_MODIFIER_ALT)) &&
           (((key >= KEY_F1) && (key <= KEY_F10)) || (key == KEY_F11) || (key == KEY_F12));
}

class lux_shortcuts_t : public wf::plugin_interface_t
{
    wf::shared_data::ref_ptr_t<wf::ipc::method_repository_t> ipc;
    wf::option_wrapper_t<wf::config::compound_list_t<std::string, wf::activatorbinding_t>> always_bindings{
        "command/always_bindings"};
    wf::option_wrapper_t<wf::keybinding_t> exit_binding{"core/exit"};

    // Who asked. Null while nothing is recorded.
    wf::ipc::client_interface_t *client = nullptr;
    wf::scene::node_ptr focus;
    wf::wl_timer<false> timeout;

    void end(const std::string& binding = "")
    {
        if (!client)
        {
            return;
        }

        wf::json_t event;
        event["event"] = "lux-shortcut";
        if (!binding.empty())
        {
            event["binding"] = binding;
        }

        auto asked = client;
        stop();
        asked->send_json(event);
    }

    void stop()
    {
        client = nullptr;
        focus  = nullptr;
        timeout.disconnect();
        on_key.disconnect();
        on_focus.disconnect();
    }

    // The lock's and Ctrl+Alt+Backspace, or what wayfire.ini has for them.
    bool leaves_or_locks(const wf::keybinding_t& pressed)
    {
        if (exit_binding.value() == pressed)
        {
            return true;
        }

        for (const auto& [name, _, binding] : always_bindings.value())
        {
            if (((name == "lock") || (name == "log_out")) && binding.has_match(pressed))
            {
                return true;
            }
        }

        return false;
    }

    wf::signal::connection_t<wf::input_event_signal<wlr_keyboard_key_event>> on_key =
        [=] (wf::input_event_signal<wlr_keyboard_key_event> *ev)
    {
        auto& seat = wf::get_core().seat;
        const uint32_t key = ev->event->keycode;
        if ((ev->event->state != WL_KEYBOARD_KEY_STATE_PRESSED) || seat->modifier_from_keycode(key) ||
            is_hardware_key(key))
        {
            return;
        }

        const wf::keybinding_t pressed{seat->get_keyboard_modifiers(), key};
        if (is_console_key(pressed) || leaves_or_locks(pressed))
        {
            end();
            return;
        }

        ev->mode = wf::input_event_processing_mode_t::IGNORE;
        end(wf::option_type::to_string(pressed));
    };

    // Also when the screen is locked: the lock screen takes it.
    wf::signal::connection_t<wf::keyboard_focus_changed_signal> on_focus =
        [=] (wf::keyboard_focus_changed_signal *ev)
    {
        if (ev->new_focus != focus)
        {
            end();
        }
    };

    wf::signal::connection_t<wf::ipc::client_disconnected_signal> on_disconnected =
        [=] (wf::ipc::client_disconnected_signal *ev)
    {
        if (ev->client == client)
        {
            stop();
        }
    };

    wf::ipc::method_callback_full on_record =
        [=] (const wf::json_t& data, wf::ipc::client_interface_t *asking) -> wf::json_t
    {
        if (client || !asking)
        {
            return wf::ipc::json_error("a shortcut is being recorded already");
        }

        // Not get_active_view(): with a locked screen that is still the window
        // from before, and this would take keys of the password.
        auto node = wf::get_core().seat->get_active_node();
        auto view = wf::node_to_view(node);
        pid_t pid = 0;
        if (view && view->get_client())
        {
            wl_client_get_credentials(view->get_client(), &pid, nullptr, nullptr);
        }

        if (!node || (pid <= 0) || (wf::ipc::json_get_uint64(data, "pid") != uint64_t(pid)))
        {
            return wf::ipc::json_error("the program doesn't have the keyboard focus");
        }

        client = asking;
        focus  = node;
        timeout.set_timeout(SECONDS * 1000, [=] () { end(); });
        wf::get_core().connect(&on_key);
        wf::get_core().connect(&on_focus);
        return wf::ipc::json_ok();
    };

  public:
    void init() override
    {
        ipc->connect(&on_disconnected);
        ipc->register_method("lux-shortcuts/record", on_record);
    }

    void fini() override
    {
        ipc->unregister_method("lux-shortcuts/record");
        stop();
        on_disconnected.disconnect();
    }
};

DECLARE_WAYFIRE_PLUGIN(lux_shortcuts_t);
