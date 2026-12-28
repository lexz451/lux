// What the combinations mean in the apps (rules.cpp).
#include "rules.hpp"

#include <cstdio>

#include <linux/input-event-codes.h>

using namespace mac;

static int failed = 0;

static void check(bool right, const char *what)
{
    if (!right)
    {
        printf("wrong: %s\n", what);
        ++failed;
    }
}

static bool sends(app_t app, uint32_t mods, uint32_t key, std::vector<chord_t> chords, bool dialog = false)
{
    auto result = meaning(app, mods, key, dialog);
    return (result.what == what_t::SEND) && (result.chords == chords);
}

static bool is(app_t app, uint32_t mods, uint32_t key, what_t what)
{
    return meaning(app, mods, key).what == what;
}

int main()
{
    const auto other = app_t::OTHER, terminal = app_t::TERMINAL;

    check(app_from_id("org.gnome.Ptyxis") == terminal, "Ptyxis is a terminal");
    check(app_from_id("brave-browser") == app_t::CHROME, "Brave");
    check(app_from_id("org.mozilla.firefox") == app_t::FIREFOX, "Firefox");
    check(app_from_id("org.gnome.Nautilus") == app_t::FILES, "Files");
    check(app_from_id("steam_app_220") == app_t::RAW, "a game");
    check(app_from_id("code") == app_t::EDITOR, "VS Code");
    check(app_from_id("codecs") == other, "not VS Code");
    check(app_from_id("") == other, "no name");

    check(held(other, CMD) == CTRL, "Cmd is Ctrl");
    check(held(other, CMD | SHIFT) == (CTRL | SHIFT), "with Shift");
    check(held(other, CMD | CTRL) == (CMD | CTRL), "Ctrl+Cmd stays");
    check(held(other, CTRL) == CTRL, "Ctrl stays");
    check(held(app_t::RAW, CMD) == CMD, "nothing in another computer's screen");

    check(is(other, CMD, KEY_C, what_t::PASS), "copy");
    check(is(other, CTRL, KEY_C, what_t::PASS), "Ctrl+C");
    check(is(other, 0, KEY_C, what_t::PASS), "a letter");
    check(sends(terminal, CMD, KEY_C, {{CTRL | SHIFT, KEY_C}}), "copy in a terminal");
    check(is(terminal, CTRL, KEY_C, what_t::PASS), "interrupt in a terminal");
    check(is(terminal, CTRL, KEY_A, what_t::PASS), "Ctrl+A in a terminal");
    check(is(terminal, 0, KEY_C, what_t::PASS), "a letter in a terminal");
    check(sends(terminal, CMD, KEY_1, {{ALT, KEY_1}}), "first tab in a terminal");
    check(sends(terminal, CMD, KEY_DOT, {{CTRL, KEY_C}}), "Cmd+. in a terminal");

    check(sends(other, CMD, KEY_LEFT, {{0, KEY_HOME}}), "start of the line");
    check(sends(other, CMD | SHIFT, KEY_RIGHT, {{SHIFT, KEY_END}}), "select to the end");
    check(sends(other, CMD | SHIFT, KEY_UP, {{CTRL | SHIFT, KEY_HOME}}), "select to the top");
    check(sends(other, ALT, KEY_LEFT, {{CTRL, KEY_LEFT}}), "a word to the left");
    check(sends(other, ALT | SHIFT, KEY_LEFT, {{CTRL | SHIFT, KEY_LEFT}}), "select a word");
    check(sends(other, CTRL, KEY_A, {{0, KEY_HOME}}), "Ctrl+A");
    check(is(app_t::EDITOR, CTRL, KEY_D, what_t::PASS), "Ctrl+D in an editor's terminal");

    check(is(other, CMD, KEY_W, what_t::PASS), "close the tab");
    check(sends(other, CMD, KEY_W, {{0, KEY_ESC}}, true), "close the dialog");
    check(is(terminal, CMD, KEY_Q, what_t::CLOSE_APP), "quit");
    check(is(other, CMD | CTRL, KEY_F, what_t::FULLSCREEN), "fullscreen");
    check(is(other, CMD, KEY_GRAVE, what_t::NEXT_WINDOW), "next window");
    check(is(app_t::RAW, CMD, KEY_Q, what_t::PASS), "quit in another computer's screen");

    check(is(app_t::CHROME, CMD, KEY_1, what_t::PASS), "first tab in Brave");
    check(sends(app_t::FIREFOX, CMD, KEY_1, {{ALT, KEY_1}}), "first tab in Firefox");
    check(sends(app_t::CHROME, CMD, KEY_LEFTBRACE, {{ALT, KEY_LEFT}}), "back");
    check(is(app_t::CHROME, CMD, KEY_L, what_t::PASS), "address bar");
    check(sends(app_t::FILES, CMD, KEY_BACKSPACE, {{0, KEY_DELETE}}), "into the trash");
    check(sends(app_t::FILES, CMD, KEY_LEFT, {{0, KEY_HOME}}), "Cmd+Left in Files");
    return failed ? 1 : 0;
}
