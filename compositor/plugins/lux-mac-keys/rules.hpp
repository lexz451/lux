/*
 * What a key combination means in an app, as on macOS. No Wayfire in here, so that
 * test.cpp can go through it.
 */
#pragma once

#include <cstdint>
#include <string>
#include <vector>

namespace mac
{
// As wlr_keyboard_modifier has them. CMD is the key next to the space bar.
constexpr uint32_t SHIFT = 1 << 0;
constexpr uint32_t CTRL  = 1 << 2;
constexpr uint32_t ALT   = 1 << 3;
constexpr uint32_t CMD   = 1 << 6;

enum class app_t
{
    OTHER,
    TERMINAL,
    FIREFOX,
    CHROME,
    // GNOME Web
    BROWSER,
    FILES,
    // Have a terminal inside, where Ctrl+A or Ctrl+D has to arrive as it is.
    EDITOR,
    // Another computer's screen, or a game: gets the keys as they are.
    RAW,
};

app_t app_from_id(std::string id);

// Keys are those of a US keyboard: KEY_Q is the one that types a q.
struct chord_t
{
    uint32_t mods;
    uint32_t key;

    bool operator ==(const chord_t& other) const
    {
        return (mods == other.mods) && (key == other.key);
    }
};

enum class what_t
{
    // The key as it is, with Ctrl in place of Cmd.
    PASS,
    // These, one after the other.
    SEND,
    CLOSE_APP,
    HIDE_APP,
    MINIMIZE,
    FULLSCREEN,
    NEXT_WINDOW,
    PREVIOUS_WINDOW,
};

struct meaning_t
{
    what_t what = what_t::PASS;
    std::vector<chord_t> chords;
};

// dialog: the window belongs to another one.
meaning_t meaning(app_t app, uint32_t mods, uint32_t key, bool dialog = false);

// What an app sees held while nothing else is pressed.
uint32_t held(app_t app, uint32_t mods);
}
