/*
 * Cmd does in every app what it does on macOS: Cmd+C copies, Cmd+Left goes to the
 * start of the line, Cmd+Q quits. In a terminal too, where Ctrl+C still interrupts.
 *
 * Apps know the keys of other desktops. So with Cmd held an app sees Ctrl, and some
 * combinations become others (rules.cpp). Wayfire's own bindings come first and see
 * the real keys. The app gets a consistent keyboard: for every modifier it is told
 * of, a key goes down and up again, which X11 programs go by.
 *
 * Cmd is the key next to the space bar. On keyboards that aren't Apple's that is
 * Alt, and the Windows key is Option: those two change places there, in the
 * keyboard's layout, so that it holds for Wayfire's bindings too. Keychron's have a
 * switch for that themselves, and are left as they are.
 *
 * lux-bridge turns it on and off (lux-mac-keys/enabled), from a switch in Settings.
 */
#include "rules.hpp"

#include <algorithm>
#include <map>
#include <memory>
#include <optional>
#include <string>
#include <vector>

#include <linux/input-event-codes.h>
#include <strings.h>
#include <xkbcommon/xkbcommon.h>
#include <xkbcommon/xkbcommon-keysyms.h>

#include <wayfire/core.hpp>
#include <wayfire/input-device.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/option-wrapper.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/scene-input.hpp>
#include <wayfire/seat.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/toplevel-view.hpp>
#include <wayfire/util.hpp>
#include <wayfire/view.hpp>
#include <wayfire/window-manager.hpp>

static_assert(mac::SHIFT == WLR_MODIFIER_SHIFT && mac::CTRL == WLR_MODIFIER_CTRL &&
    mac::ALT == WLR_MODIFIER_ALT && mac::CMD == WLR_MODIFIER_LOGO);

static constexpr uint32_t MODIFIERS[] = {mac::SHIFT, mac::CTRL, mac::ALT, mac::CMD};
static constexpr uint32_t ALL = mac::SHIFT | mac::CTRL | mac::ALT | mac::CMD;

// Evdev's keys are 8 less than xkb's.
static constexpr uint32_t XKB = 8;

// The key without Shift, in the layout in use.
static xkb_keysym_t symbol(wlr_keyboard *kbd, uint32_t key)
{
    const xkb_keysym_t *symbols;
    auto layout = xkb_state_key_get_layout(kbd->xkb_state, key + XKB);
    if ((layout == XKB_LAYOUT_INVALID) ||
        (xkb_keymap_key_get_syms_by_level(kbd->keymap, key + XKB, layout, 0, &symbols) < 1))
    {
        return XKB_KEY_NoSymbol;
    }

    return symbols[0];
}

static uint32_t modifier(wlr_keyboard *kbd, uint32_t key)
{
    switch (symbol(kbd, key))
    {
      case XKB_KEY_Shift_L:
      case XKB_KEY_Shift_R:
        return mac::SHIFT;

      case XKB_KEY_Control_L:
      case XKB_KEY_Control_R:
        return mac::CTRL;

      case XKB_KEY_Alt_L:
      case XKB_KEY_Alt_R:
        return mac::ALT;

      case XKB_KEY_Super_L:
      case XKB_KEY_Super_R:
        return mac::CMD;

      default:
        return 0;
    }
}

// The key of a US keyboard that types this, or 0.
static uint32_t us_key(xkb_keysym_t symbol)
{
    static const std::map<xkb_keysym_t, uint32_t> keys = {
        {XKB_KEY_a, KEY_A}, {XKB_KEY_b, KEY_B}, {XKB_KEY_c, KEY_C}, {XKB_KEY_d, KEY_D},
        {XKB_KEY_e, KEY_E}, {XKB_KEY_f, KEY_F}, {XKB_KEY_g, KEY_G}, {XKB_KEY_h, KEY_H},
        {XKB_KEY_i, KEY_I}, {XKB_KEY_j, KEY_J}, {XKB_KEY_k, KEY_K}, {XKB_KEY_l, KEY_L},
        {XKB_KEY_m, KEY_M}, {XKB_KEY_n, KEY_N}, {XKB_KEY_o, KEY_O}, {XKB_KEY_p, KEY_P},
        {XKB_KEY_q, KEY_Q}, {XKB_KEY_r, KEY_R}, {XKB_KEY_s, KEY_S}, {XKB_KEY_t, KEY_T},
        {XKB_KEY_u, KEY_U}, {XKB_KEY_v, KEY_V}, {XKB_KEY_w, KEY_W}, {XKB_KEY_x, KEY_X},
        {XKB_KEY_y, KEY_Y}, {XKB_KEY_z, KEY_Z}, {XKB_KEY_bracketleft, KEY_LEFTBRACE},
        {XKB_KEY_bracketright, KEY_RIGHTBRACE}, {XKB_KEY_period, KEY_DOT}, {XKB_KEY_comma, KEY_COMMA},
        {XKB_KEY_minus, KEY_MINUS},
    };
    auto found = keys.find(symbol);
    return found == keys.end() ? 0 : found->second;
}

class lux_mac_keys_t : public wf::plugin_interface_t
{
    wf::option_wrapper_t<bool> enabled{"lux-mac-keys/enabled"};
    wf::option_wrapper_t<std::string> cmd{"lux-mac-keys/cmd"};

    // What the app with the focus was told.
    uint32_t told = 0;
    std::map<uint32_t, uint32_t> modifier_keys;
    // Alt went down, but its key hasn't been sent: an Alt that comes and goes alone
    // opens the menu bar in some apps, and Option+Left is Ctrl+Left there.
    bool alt_waits = false;
    // A key that went out as another one, and is still held. Without `sent`, it did
    // something here.
    struct held_key_t
    {
        uint32_t pressed;
        std::optional<uint32_t> sent;
    };
    std::optional<held_key_t> held_key;

    static wlr_seat *seat()
    {
        return wf::get_core().get_current_seat();
    }

    static wlr_keyboard *keyboard()
    {
        auto kbd = wlr_seat_get_keyboard(seat());
        return kbd && kbd->xkb_state ? kbd : nullptr;
    }

    // Cmd in a session in a window is Alt there.
    uint32_t as_mac(uint32_t mods)
    {
        if (std::string(cmd) != "alt")
        {
            return mods;
        }

        const uint32_t rest = mods & ~(mac::ALT | mac::CMD);
        return rest | ((mods & mac::ALT) ? mac::CMD : 0) | ((mods & mac::CMD) ? mac::ALT : 0);
    }

    static wayfire_toplevel_view focused()
    {
        auto view = wf::node_to_view(wf::get_core().seat->get_active_node());
        return view ? wf::toplevel_cast(view) : nullptr;
    }

    static mac::app_t app()
    {
        auto view = focused();
        return view ? mac::app_from_id(view->get_app_id()) : mac::app_t::OTHER;
    }

    // Not Wayfire's own, such as the window switcher: they wait for the real keys.
    static bool for_an_app()
    {
        auto node = wf::get_core().seat->get_active_node();
        return node && wf::node_to_view(node);
    }

    // Pressed now, on the keyboard.
    uint32_t pressed(wlr_keyboard *kbd)
    {
        return wlr_keyboard_get_modifiers(kbd) & ALL;
    }

    void send_key(uint32_t key, bool down)
    {
        if (auto node = wf::get_core().seat->get_active_node())
        {
            wlr_keyboard_key_event event{};
            event.time_msec = wf::get_current_time();
            event.keycode   = key;
            event.state     = down ? WL_KEYBOARD_KEY_STATE_PRESSED : WL_KEYBOARD_KEY_STATE_RELEASED;
            node->keyboard_interaction().handle_keyboard_key(wf::get_core().seat.get(), event);
        }
    }

    // The one that's held, right or left, or any.
    uint32_t key_for(wlr_keyboard *kbd, uint32_t wanted)
    {
        for (size_t i = 0; i < kbd->num_keycodes; i++)
        {
            if (modifier(kbd, kbd->keycodes[i]) == wanted)
            {
                return kbd->keycodes[i];
            }
        }

        for (uint32_t key : {KEY_LEFTSHIFT, KEY_LEFTCTRL, KEY_LEFTALT, KEY_LEFTMETA, KEY_CAPSLOCK,
            KEY_RIGHTSHIFT, KEY_RIGHTCTRL, KEY_RIGHTALT, KEY_RIGHTMETA})
        {
            if (modifier(kbd, key) == wanted)
            {
                return key;
            }
        }

        return 0;
    }

    void send_modifiers(wlr_keyboard *kbd, uint32_t mods)
    {
        auto state = kbd->modifiers;
        for (size_t i = 0; i < WLR_MODIFIER_COUNT; i++)
        {
            const uint32_t bit = 1u << i;
            if ((bit & ALL) && (kbd->mod_indexes[i] != XKB_MOD_INVALID))
            {
                const uint32_t mask = 1u << kbd->mod_indexes[i];
                state.depressed = (mods & bit) ? (state.depressed | mask) : (state.depressed & ~mask);
            }
        }

        wlr_seat_keyboard_send_modifiers(seat(), &state);
    }

    void send_waiting_alt()
    {
        auto kbd = keyboard();
        if (alt_waits && kbd && for_an_app())
        {
            alt_waits = false;
            press_modifier(kbd, mac::ALT);
        }
    }

    void press_modifier(wlr_keyboard *kbd, uint32_t bit)
    {
        if (auto key = key_for(kbd, bit))
        {
            modifier_keys[bit] = key;
            send_key(key, true);
        }
    }

    // Have the app see these held. alt_alone: nothing else is pressed yet.
    void tell(wlr_keyboard *kbd, uint32_t mods, bool alt_alone)
    {
        if ((mods & mac::ALT) && !alt_alone)
        {
            send_waiting_alt();
        }

        // Down before up: a Ctrl that comes and goes alone does something in some apps.
        for (uint32_t bit : MODIFIERS)
        {
            if (!(mods & bit) || (told & bit))
            {
                continue;
            }

            if ((bit == mac::ALT) && alt_alone)
            {
                alt_waits = true;
            } else
            {
                press_modifier(kbd, bit);
            }
        }

        for (uint32_t bit : MODIFIERS)
        {
            if ((mods & bit) || !(told & bit))
            {
                continue;
            }

            if (bit == mac::ALT)
            {
                alt_waits = false;
            }

            auto key = modifier_keys.find(bit);
            if (key != modifier_keys.end())
            {
                send_key(key->second, false);
                modifier_keys.erase(key);
            }
        }

        told = mods;
        send_modifiers(kbd, mods);
    }

    // As the keyboard is now, with nothing else pressed.
    void tell_held(wlr_keyboard *kbd)
    {
        tell(kbd, mac::held(app(), as_mac(pressed(kbd))), true);
    }

    void release_held_key()
    {
        if (held_key && held_key->sent)
        {
            send_key(*held_key->sent, false);
        }

        held_key.reset();
    }

    // The key that types what this one of a US keyboard does.
    uint32_t key_of_us_key(wlr_keyboard *kbd, uint32_t wanted, uint32_t pressed_us, uint32_t pressed_key)
    {
        if (wanted == pressed_us)
        {
            return pressed_key;
        }

        if (us_key(symbol(kbd, wanted)) == wanted)
        {
            return wanted;
        }

        for (uint32_t key = KEY_1; key <= KEY_SPACE; key++)
        {
            if (us_key(symbol(kbd, key)) == wanted)
            {
                return key;
            }
        }

        return wanted;
    }

    std::vector<wayfire_toplevel_view> windows_of_app()
    {
        std::vector<wayfire_toplevel_view> windows;
        auto front = focused();
        for (auto& any : wf::get_core().get_all_views())
        {
            auto view = wf::toplevel_cast(any);
            if (front && view && view->is_mapped() && (view->role == wf::VIEW_ROLE_TOPLEVEL) &&
                (view->get_app_id() == front->get_app_id()))
            {
                windows.push_back(view);
            }
        }

        return windows;
    }

    void next_window(bool back)
    {
        auto windows = windows_of_app();
        auto front   = focused();
        // Dialogs come along with their window.
        while (front && front->parent)
        {
            front = front->parent;
        }

        windows.erase(std::remove_if(windows.begin(), windows.end(),
            [] (auto view) { return view->parent || view->minimized; }), windows.end());
        // Not by the last use, or it would only go back and forth between two.
        std::sort(windows.begin(), windows.end(),
            [] (auto a, auto b) { return a->get_id() < b->get_id(); });
        auto at = std::find(windows.begin(), windows.end(), front);
        if ((at == windows.end()) || (windows.size() < 2))
        {
            return;
        }

        const size_t here = at - windows.begin();
        const size_t next = (here + (back ? windows.size() - 1 : 1)) % windows.size();
        wf::get_core().default_wm->focus_raise_view(windows[next], true);
    }

    void act(mac::what_t what)
    {
        auto front = focused();
        if (!front)
        {
            return;
        }

        auto& wm = wf::get_core().default_wm;
        switch (what)
        {
          case mac::what_t::CLOSE_APP:
            for (auto& view : windows_of_app())
            {
                // A window with an open dialog closes only that, or asks.
                view->close();
            }

            break;

          case mac::what_t::HIDE_APP:
            for (auto& view : windows_of_app())
            {
                if (!view->minimized && !view->parent)
                {
                    wm->minimize_request(view, true);
                }
            }

            break;

          case mac::what_t::MINIMIZE:
            wm->minimize_request(front, true);
            break;

          case mac::what_t::FULLSCREEN:
            wm->fullscreen_request(front, front->get_output(), !front->pending_fullscreen());
            break;

          case mac::what_t::NEXT_WINDOW:
          case mac::what_t::PREVIOUS_WINDOW:
            next_window(what == mac::what_t::PREVIOUS_WINDOW);
            break;

          default:
            break;
        }
    }

    // After Wayfire's bindings, before the app.
    wf::signal::connection_t<wf::pre_client_input_event_signal<wlr_keyboard_key_event>> on_key =
        [=] (wf::pre_client_input_event_signal<wlr_keyboard_key_event> *ev)
    {
        auto kbd = keyboard();
        if (!kbd || !for_an_app() || ev->carried_out)
        {
            return;
        }

        const uint32_t key = ev->event->keycode;
        if (modifier(kbd, key))
        {
            // Told once the keyboard has it: on_modifiers.
            ev->carried_out = true;
            return;
        }

        if (ev->event->state == WL_KEYBOARD_KEY_STATE_RELEASED)
        {
            if (held_key && (held_key->pressed == key))
            {
                ev->carried_out = true;
                release_held_key();
                tell_held(kbd);
            }

            return;
        }

        if (held_key)
        {
            release_held_key();
            tell_held(kbd);
        }

        const uint32_t mods = as_mac(pressed(kbd));
        const uint32_t typed = us_key(symbol(kbd, key));
        const uint32_t us    = typed ? typed : key;
        auto view   = focused();
        auto result = mac::meaning(app(), mods, us, view && view->parent);
        switch (result.what)
        {
          case mac::what_t::PASS:
            send_waiting_alt();
            return;

          case mac::what_t::SEND:
            ev->carried_out = true;
            for (size_t i = 0; i < result.chords.size(); i++)
            {
                const auto& chord = result.chords[i];
                const uint32_t send = key_of_us_key(kbd, chord.key, us, key);
                tell(kbd, chord.mods, false);
                send_key(send, true);
                if (i + 1 < result.chords.size())
                {
                    send_key(send, false);
                } else
                {
                    // Held, so that the app repeats it.
                    held_key = held_key_t{key, send};
                }
            }

            return;

          default:
            ev->carried_out = true;
            held_key = held_key_t{key, {}};
            // Not from in here: it may take the focus from the app.
            idle_act.run_once([=] () { act(result.what); });
            return;
        }
    };

    wf::wl_idle_call idle_act;

    // Wayfire has just told the app what is really held.
    wf::signal::connection_t<wf::post_input_event_signal<mwlr_keyboard_modifiers_event>> on_modifiers =
        [=] (wf::post_input_event_signal<mwlr_keyboard_modifiers_event>*)
    {
        auto kbd = keyboard();
        if (!kbd || !for_an_app())
        {
            return;
        }

        release_held_key();
        // Alt alone, pressed and let go: as it would have come.
        if (alt_waits && !(as_mac(pressed(kbd)) & mac::ALT))
        {
            send_waiting_alt();
        }

        tell_held(kbd);
    };

    // The new one was told all the keys that are really held.
    wf::signal::connection_t<wf::keyboard_focus_changed_signal> on_focus =
        [=] (wf::keyboard_focus_changed_signal *ev)
    {
        held_key.reset();
        start_over();
    };

    void start_over()
    {
        alt_waits = false;
        modifier_keys.clear();
        told = 0;
        auto kbd = keyboard();
        if (!kbd || !for_an_app())
        {
            return;
        }

        // The keys too: after a change of its options, Wayfire takes no modifier for held.
        told = pressed(kbd);
        for (uint32_t key : wf::get_core().seat->get_pressed_keys())
        {
            if (auto bit = modifier(kbd, key))
            {
                modifier_keys[bit] = key;
                told |= bit;
            }
        }

        if (told)
        {
            tell_held(kbd);
        }
    }

    // Alt+click, for programs that go by the key.
    wf::signal::connection_t<wf::input_event_signal<wlr_pointer_button_event>> on_button =
        [=] (wf::input_event_signal<wlr_pointer_button_event>*)
    {
        send_waiting_alt();
    };

    // -- Alt and the Windows key change places -------------------------------------

    struct swapped_t
    {
        wlr_keyboard *kbd;
        wf::wl_listener_wrapper on_keymap, on_destroy;
        bool ours = false;
    };

    std::vector<std::unique_ptr<swapped_t>> swapped;
    wf::option_wrapper_t<std::string> rules{"input/xkb_rules"}, model{"input/xkb_model"},
    layout{"input/xkb_layout"}, variant{"input/xkb_variant"}, options{"input/xkb_options"};

    // Apple's, and Keychron's, whose own switch puts Cmd there. It doesn't tell its position.
    static bool has_cmd(wlr_input_device *device)
    {
        if (wlr_input_device_is_libinput(device))
        {
            auto vendor = libinput_device_get_id_vendor(wlr_libinput_get_device_handle(device));
            if ((vendor == 0x05ac) || (vendor == 0x004c) || (vendor == 0x3434))
            {
                return true;
            }
        }

        return device->name && (strcasestr(device->name, "apple") || strcasestr(device->name, "magic keyboard"));
    }

    static xkb_keymap *compile(const wf::option_wrapper_t<std::string>& rules,
        const wf::option_wrapper_t<std::string>& model, const wf::option_wrapper_t<std::string>& layout,
        const wf::option_wrapper_t<std::string>& variant, const std::string& options)
    {
        const std::string r = rules, m = model, l = layout, v = variant;
        xkb_rule_names names{r.c_str(), m.c_str(), l.c_str(), v.c_str(), options.c_str()};
        auto context = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
        auto keymap  = xkb_keymap_new_from_names(context, &names, XKB_KEYMAP_COMPILE_NO_FLAGS);
        xkb_context_unref(context);
        return keymap;
    }

    void swap(swapped_t& one)
    {
        const std::string own = options;
        // AltGr stays where it is: then only the left ones change places.
        auto before = symbol(one.kbd, KEY_RIGHTALT);
        const bool both = (before == XKB_KEY_Alt_R) || (before == XKB_KEY_Alt_L);
        auto keymap = compile(rules, model, layout, variant,
            own + (own.empty() ? "" : ",") + (both ? "altwin:swap_alt_win" : "altwin:swap_lalt_lwin"));
        if (!keymap)
        {
            LOGE("lux-mac-keys: no keymap with Alt and the Windows key swapped");
            return;
        }

        const auto locked = one.kbd->modifiers.locked;
        const auto group  = one.kbd->modifiers.group;
        one.ours = true;
        wlr_keyboard_set_keymap(one.kbd, keymap);
        one.ours = false;
        xkb_keymap_unref(keymap);
        wlr_keyboard_notify_modifiers(one.kbd, 0, 0, locked, group);
    }

    void add(wlr_input_device *device)
    {
        // An input method's and a remote control's have layouts of their own.
        if ((device->type != WLR_INPUT_DEVICE_KEYBOARD) || wlr_input_device_get_virtual_keyboard(device) ||
            has_cmd(device))
        {
            return;
        }

        auto kbd = wlr_keyboard_from_input_device(device);
        for (auto& other : swapped)
        {
            if (other->kbd == kbd)
            {
                return;
            }
        }

        auto one = std::make_unique<swapped_t>();
        auto raw = one.get();
        one->kbd = kbd;
        // Wayfire sets the layout again when one of its options changes.
        one->on_keymap.set_callback([=] (void*)
        {
            if (!raw->ours)
            {
                swap(*raw);
            }
        });
        one->on_destroy.set_callback([=] (void*)
        {
            swapped.erase(std::remove_if(swapped.begin(), swapped.end(),
                [=] (auto& other) { return other.get() == raw; }), swapped.end());
        });
        one->on_keymap.connect(&kbd->events.keymap);
        one->on_destroy.connect(&device->events.destroy);
        if (kbd->keymap)
        {
            swap(*one);
        }

        swapped.push_back(std::move(one));
    }

    wf::signal::connection_t<wf::input_device_added_signal> on_device =
        [=] (wf::input_device_added_signal *ev)
    {
        add(ev->device->get_wlr_handle());
    };

    void swap_back()
    {
        auto keyboards = std::move(swapped);
        swapped.clear();
        for (auto& one : keyboards)
        {
            one->on_keymap.disconnect();
            one->on_destroy.disconnect();
            if (auto keymap = compile(rules, model, layout, variant, options))
            {
                const auto locked = one->kbd->modifiers.locked;
                const auto group  = one->kbd->modifiers.group;
                wlr_keyboard_set_keymap(one->kbd, keymap);
                xkb_keymap_unref(keymap);
                wlr_keyboard_notify_modifiers(one->kbd, 0, 0, locked, group);
            }
        }
    }

    // -- The end of a drag ----------------------------------------------------------

    // Meanwhile no app hears of keys, but the one it began in keeps the keyboard. Wayfire then
    // gives it the keyboard again, which wlroots leaves out as it has it: a key let go during
    // the drag would stay down for it. So take the keyboard away first. Also without the
    // shortcuts of a Mac.
    wf::wl_listener_wrapper on_drag, on_grab_end;
    wlr_surface *drag_from = nullptr;
    bool keys_at_drag = false;

    void watch_drags()
    {
        on_drag.set_callback([=] (void*)
        {
            drag_from    = seat()->keyboard_state.focused_surface;
            keys_at_drag = !wf::get_core().seat->get_pressed_keys().empty();
        });
        // After Wayfire's own, which was there first.
        on_grab_end.set_callback([=] (void *data)
        {
            auto drag = seat()->drag;
            if (!drag || (data != &drag->keyboard_grab))
            {
                return;
            }

            auto& core = wf::get_core();
            const bool same = seat()->keyboard_state.focused_surface == drag_from;
            if (same && !for_an_app())
            {
                wlr_seat_keyboard_clear_focus(seat());
            } else if (same && (keys_at_drag || !core.seat->get_pressed_keys().empty()))
            {
                wlr_seat_keyboard_clear_focus(seat());
                core.seat->get_active_node()->keyboard_interaction().handle_keyboard_enter(core.seat.get());
            }

            if (on)
            {
                held_key.reset();
                start_over();
            }
        });
        on_drag.connect(&seat()->events.start_drag);
        on_grab_end.connect(&seat()->events.keyboard_grab_end);
    }

    // -------------------------------------------------------------------------------

    bool on = false;

    void turn(bool wanted)
    {
        if (on == wanted)
        {
            return;
        }

        on = wanted;
        if (on)
        {
            // In a window, the keyboard is that of the desktop around it.
            if (std::string(cmd) != "alt")
            {
                for (auto& device : wf::get_core().get_input_devices())
                {
                    add(device->get_wlr_handle());
                }

                wf::get_core().connect(&on_device);
            }

            start_over();
            wf::get_core().connect(&on_key);
            wf::get_core().connect(&on_modifiers);
            wf::get_core().connect(&on_focus);
            wf::get_core().connect(&on_button);
            return;
        }

        on_key.disconnect();
        on_modifiers.disconnect();
        on_focus.disconnect();
        on_button.disconnect();
        on_device.disconnect();
        idle_act.disconnect();
        release_held_key();
        if (auto kbd = keyboard(); kbd && for_an_app())
        {
            tell(kbd, pressed(kbd), false);
        }

        swap_back();
    }

  public:
    void init() override
    {
        enabled.set_callback([=] () { turn(enabled); });
        turn(enabled);
        watch_drags();
    }

    void fini() override
    {
        turn(false);
    }
};

DECLARE_WAYFIRE_PLUGIN(lux_mac_keys_t);
