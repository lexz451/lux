/*
 * After Toshy (https://github.com/RedBearAK/toshy), which does this for other
 * desktops, so that both feel the same.
 */
#include "rules.hpp"

#include <algorithm>
#include <cctype>
#include <initializer_list>

#include <linux/input-event-codes.h>

namespace mac
{
static bool starts(const std::string& id, std::initializer_list<const char*> with)
{
    return std::any_of(with.begin(), with.end(),
        [&] (const char *start) { return id.rfind(start, 0) == 0; });
}

app_t app_from_id(std::string id)
{
    std::transform(id.begin(), id.end(), id.begin(), [] (unsigned char c) { return std::tolower(c); });
    if (starts(id, {"org.gnome.ptyxis", "foot", "org.gnome.console", "org.gnome.terminal",
        "gnome-terminal", "alacritty", "kitty", "com.mitchellh.ghostty", "org.wezfurlong.wezterm",
        "konsole", "org.kde.konsole", "xterm", "com.gexperts.tilix", "tilix", "contour",
        "org.contourterminal", "rio", "xfce4-terminal", "terminator", "dev.warp"}))
    {
        return app_t::TERMINAL;
    }

    if (starts(id, {"firefox", "org.mozilla.firefox", "librewolf", "io.gitlab.librewolf", "zen",
        "app.zen_browser", "waterfox", "floorp"}))
    {
        return app_t::FIREFOX;
    }

    // Also the web apps they install: "brave-…-Default".
    if (starts(id, {"brave", "com.brave", "google-chrome", "com.google.chrome", "chrome-", "chromium",
        "org.chromium", "vivaldi", "com.vivaldi", "microsoft-edge", "com.microsoft.edge", "opera"}))
    {
        return app_t::CHROME;
    }

    if (starts(id, {"org.gnome.epiphany"}))
    {
        return app_t::BROWSER;
    }

    if (starts(id, {"org.gnome.nautilus", "nemo", "thunar", "org.kde.dolphin", "pcmanfm"}))
    {
        return app_t::FILES;
    }

    if ((id == "code") || starts(id, {"code-", "com.visualstudio.code", "codium", "vscodium",
        "com.vscodium", "cursor", "windsurf", "dev.zed.zed", "jetbrains-", "org.gnome.builder", "emacs",
        "org.gnu.emacs"}))
    {
        return app_t::EDITOR;
    }

    if (starts(id, {"org.gnome.boxes", "gnome-boxes", "org.gnome.connections", "virt-manager",
        "virt-viewer", "remote-viewer", "org.remmina", "remmina", "qemu", "org.qemu", "virtualbox",
        "vmware", "xfreerdp", "wlfreerdp", "sdl-freerdp", "com.moonlight_stream", "moonlight",
        "parsec", "waydroid", "steam_app_", "gamescope"}))
    {
        return app_t::RAW;
    }

    return app_t::OTHER;
}

uint32_t held(app_t app, uint32_t mods)
{
    if ((app == app_t::RAW) || !(mods & CMD))
    {
        return mods;
    }

    // Ctrl and Cmd together are still two keys: Ctrl+Cmd+C is not Ctrl+C.
    return (mods & CTRL) ? mods : ((mods & ~CMD) | CTRL);
}

static meaning_t send(std::vector<chord_t> chords)
{
    return {what_t::SEND, std::move(chords)};
}

static meaning_t in_terminal(uint32_t mods, uint32_t key)
{
    if (mods == ALT)
    {
        switch (key)
        {
          case KEY_LEFT:
          case KEY_RIGHT:
            return send({{CTRL, key}});

          case KEY_BACKSPACE:
            return send({{CTRL, KEY_W}});

          case KEY_DELETE:
            return send({{ALT, KEY_D}});
        }

        return {};
    }

    if ((mods == CTRL) && (key == KEY_TAB))
    {
        return send({{CTRL, KEY_PAGEDOWN}});
    }

    if ((mods == (CTRL | SHIFT)) && (key == KEY_TAB))
    {
        return send({{CTRL, KEY_PAGEUP}});
    }

    if (mods == (CMD | SHIFT))
    {
        switch (key)
        {
          case KEY_LEFTBRACE:
          case KEY_LEFT:
            return send({{CTRL, KEY_PAGEUP}});

          case KEY_RIGHTBRACE:
          case KEY_RIGHT:
            return send({{CTRL, KEY_PAGEDOWN}});
        }

        return send({{CTRL | SHIFT, key}});
    }

    if (mods != CMD)
    {
        return {};
    }

    if ((key >= KEY_1) && (key <= KEY_9))
    {
        return send({{ALT, key}});
    }

    switch (key)
    {
      case KEY_LEFT:
        return send({{0, KEY_HOME}});

      case KEY_RIGHT:
        return send({{0, KEY_END}});

      case KEY_UP:
        return send({{SHIFT, KEY_HOME}});

      case KEY_DOWN:
        return send({{SHIFT, KEY_END}});

      case KEY_BACKSPACE:
        return send({{CTRL, KEY_U}});

      case KEY_DELETE:
        return send({{CTRL, KEY_K}});

      // Clears, as in macOS's Terminal.
      case KEY_K:
        return send({{CTRL, KEY_L}});

      case KEY_DOT:
        return send({{CTRL, KEY_C}});

      case KEY_MINUS:
      case KEY_0:
      case KEY_COMMA:
        return send({{CTRL, key}});
    }

    return send({{CTRL | SHIFT, key}});
}

static bool in_browser(app_t app, uint32_t mods, uint32_t key, meaning_t& result)
{
    if (mods == CMD)
    {
        if ((app != app_t::CHROME) && (key >= KEY_1) && (key <= KEY_9))
        {
            result = send({{ALT, key}});
            return true;
        }

        switch (key)
        {
          case KEY_LEFTBRACE:
            result = send({{ALT, KEY_LEFT}});
            return true;

          case KEY_RIGHTBRACE:
            result = send({{ALT, KEY_RIGHT}});
            return true;

          case KEY_Y:
            result = send({{CTRL, KEY_H}});
            return true;

          case KEY_BACKSPACE:
            if (app == app_t::FIREFOX)
            {
                result = send({{SHIFT, KEY_HOME}, {0, KEY_BACKSPACE}});
                return true;
            }
        }
    } else if (mods == (CMD | ALT))
    {
        switch (key)
        {
          case KEY_LEFT:
            result = send({{CTRL, KEY_PAGEUP}});
            return true;

          case KEY_RIGHT:
            result = send({{CTRL, KEY_PAGEDOWN}});
            return true;

          case KEY_I:
          case KEY_J:
            result = send({{CTRL | SHIFT, key}});
            return true;

          case KEY_U:
            result = send({{CTRL, KEY_U}});
            return true;
        }
    } else if (mods == (CMD | SHIFT))
    {
        if ((app == app_t::FIREFOX) && (key == KEY_N))
        {
            result = send({{CTRL | SHIFT, KEY_P}});
            return true;
        }

        if ((app == app_t::CHROME) && (key == KEY_J))
        {
            result = send({{CTRL, KEY_J}});
            return true;
        }
    }

    return false;
}

static bool in_files(uint32_t mods, uint32_t key, meaning_t& result)
{
    if (mods == (CMD | SHIFT))
    {
        if (key == KEY_DOT)
        {
            result = send({{CTRL, KEY_H}});
            return true;
        }

        return false;
    }

    if (mods != CMD)
    {
        return false;
    }

    switch (key)
    {
      case KEY_I:
        result = send({{ALT, KEY_ENTER}});
        return true;

      case KEY_LEFTBRACE:
        result = send({{ALT, KEY_LEFT}});
        return true;

      case KEY_RIGHTBRACE:
        result = send({{ALT, KEY_RIGHT}});
        return true;

      case KEY_UP:
        result = send({{ALT, KEY_UP}});
        return true;

      case KEY_DOWN:
        result = send({{0, KEY_ENTER}});
        return true;

      // Into the trash.
      case KEY_BACKSPACE:
        result = send({{0, KEY_DELETE}});
        return true;

      // Icons, then the list.
      case KEY_1:
        result = send({{CTRL, KEY_2}});
        return true;

      case KEY_2:
        result = send({{CTRL, KEY_1}});
        return true;
    }

    return false;
}

meaning_t meaning(app_t app, uint32_t mods, uint32_t key, bool dialog)
{
    if (app == app_t::RAW)
    {
        return {};
    }

    // The same everywhere.
    if (mods == CMD)
    {
        switch (key)
        {
          case KEY_Q:
            return {what_t::CLOSE_APP, {}};

          case KEY_H:
            return {what_t::HIDE_APP, {}};

          case KEY_M:
            return {what_t::MINIMIZE, {}};

          case KEY_GRAVE:
            return {what_t::NEXT_WINDOW, {}};
        }
    }

    if ((mods == (CMD | SHIFT)) && (key == KEY_GRAVE))
    {
        return {what_t::PREVIOUS_WINDOW, {}};
    }

    if ((mods == (CMD | CTRL)) && (key == KEY_F))
    {
        return {what_t::FULLSCREEN, {}};
    }

    if (app == app_t::TERMINAL)
    {
        return in_terminal(mods, key);
    }

    meaning_t own;
    if (((app == app_t::FIREFOX) || (app == app_t::CHROME) || (app == app_t::BROWSER)) &&
        in_browser(app, mods, key, own))
    {
        return own;
    }

    if ((app == app_t::FILES) && in_files(mods, key, own))
    {
        return own;
    }

    const uint32_t shift = mods & SHIFT;
    switch (mods & ~SHIFT)
    {
      case CMD:
        switch (key)
        {
          case KEY_LEFT:
            return send({{shift, KEY_HOME}});

          case KEY_RIGHT:
            return send({{shift, KEY_END}});

          case KEY_UP:
            return send({{CTRL | shift, KEY_HOME}});

          case KEY_DOWN:
            return send({{CTRL | shift, KEY_END}});
        }

        if (shift && (key == KEY_LEFTBRACE))
        {
            return send({{CTRL, KEY_PAGEUP}});
        }

        if (shift && (key == KEY_RIGHTBRACE))
        {
            return send({{CTRL, KEY_PAGEDOWN}});
        }

        if (!shift && (key == KEY_BACKSPACE))
        {
            return send({{CTRL | SHIFT, KEY_BACKSPACE}});
        }

        if (!shift && ((key == KEY_DOT) || (dialog && (key == KEY_W))))
        {
            return send({{0, KEY_ESC}});
        }

        return {};

      case ALT:
        switch (key)
        {
          case KEY_LEFT:
          case KEY_RIGHT:
            return send({{CTRL | shift, key}});

          case KEY_BACKSPACE:
          case KEY_DELETE:
            return send({{CTRL, key}});
        }

        return {};

      case CTRL:
        // macOS has them in every text field.
        if (shift || (app == app_t::EDITOR))
        {
            return {};
        }

        switch (key)
        {
          case KEY_A:
            return send({{0, KEY_HOME}});

          case KEY_E:
            return send({{0, KEY_END}});

          case KEY_B:
            return send({{0, KEY_LEFT}});

          case KEY_F:
            return send({{0, KEY_RIGHT}});

          case KEY_N:
            return send({{0, KEY_DOWN}});

          case KEY_P:
            return send({{0, KEY_UP}});

          case KEY_D:
            return send({{0, KEY_DELETE}});

          case KEY_K:
            return send({{SHIFT, KEY_END}, {0, KEY_DELETE}});
        }

        return {};
    }

    return {};
}
}
