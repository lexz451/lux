// Tests of scale.cpp, with the sizes real screens report, and settings.cpp.
// Run by meson test.
#include "scale.hpp"
#include "settings.hpp"

#include <cmath>
#include <iostream>
#include <sstream>

static int failures = 0;

static void check(const std::string& what, double got, double expected)
{
    if (std::abs(got - expected) > 0.001)
    {
        std::cerr << what << ": " << got << ", expected " << expected << "\n";
        failures++;
    }
}

static void check(const std::string& what, const std::optional<std::string>& got, const std::string& expected)
{
    if (got.value_or("none") != expected)
    {
        std::cerr << what << ": " << got.value_or("none") << ", expected " << expected << "\n";
        failures++;
    }
}

static void check_lit(const std::string& what, const std::vector<lux::wish_t>& screens, const std::vector<bool>& expected)
{
    if (lux::lit(screens) != expected)
    {
        std::cerr << what << ": not the screens expected\n";
        failures++;
    }
}

static void check_pictures(const std::string& what, const std::vector<lux::picture_t>& screens,
    const std::vector<size_t>& expected)
{
    if (lux::pictures(screens) != expected)
    {
        std::cerr << what << ": not the pictures expected\n";
        failures++;
    }
}

int main()
{
    struct { const char *name; lux::screen_t screen; double scale; } screens[] = {
        {"27in 4K", {3840, 2160, 597, 336}, 5.0 / 3},
        {"24in 4K", {3840, 2160, 527, 296}, 2},
        {"32in 4K", {3840, 2160, 697, 392}, 4.0 / 3},
        {"43in 4K", {3840, 2160, 941, 529}, 1},
        {"55in 4K TV", {3840, 2160, 1210, 680}, 1},
        {"27in 5K", {5120, 2880, 597, 336}, 2},
        {"27in 1440p", {2560, 1440, 597, 336}, 1},
        {"34in ultrawide", {3440, 1440, 797, 334}, 1},
        {"24in 1080p", {1920, 1080, 527, 296}, 1},
        {"27in 1080p", {1920, 1080, 597, 336}, 1},
        {"15in 1080p laptop", {1920, 1080, 344, 194}, 1},
        {"13in 1080p laptop", {1920, 1080, 294, 165}, 1},
        {"14in 1200p laptop", {1920, 1200, 301, 188}, 1.25},
        {"13in 3:2 laptop", {2256, 1504, 285, 190}, 4.0 / 3},
        {"13in 4K laptop", {3840, 2160, 294, 165}, 2.5},
        {"MacBook Air 13, notch hidden", {2560, 1600, 286, 179}, 5.0 / 3},
        {"MacBook Air 13, whole screen", {2560, 1664, 290, 189}, 2},
        {"MacBook Pro 14, notch hidden", {3024, 1890, 302, 189}, 2},
        {"MacBook Pro 16, notch hidden", {3456, 2160, 346, 216}, 2},
        {"no size", {3840, 2160, 0, 0}, 1},
        {"half a size", {3840, 2160, 597, 0}, 1},
        {"aspect ratio as size", {3840, 2160, 16, 9}, 1},
        {"aspect ratio as size, mm", {3840, 2160, 1600, 900}, 1},
        {"projector with a made-up size", {3840, 2160, 40, 30}, 1},
        {"no resolution", {0, 0, 597, 336}, 1},
    };
    for (auto& [name, screen, scale] : screens)
    {
        check(name, lux::automatic_scale(screen), scale);
    }

    const std::string ini =
        "# comment\nscale = 3\n[HDMI-A-1]\nscale=1.5\n\n[ Dell Inc. DELL U2720Q #ABC ]\r\n"
        "other = 1\r\n scale = 1.6667 \r\n[DP-1]\nscale = big\n[DP-2]\nscale = 9\n[DP-3]\nscale = 1\n";
    auto read = [&] (const std::vector<std::string>& sections)
    {
        std::istringstream stream(ini);
        return lux::read_ini(stream, sections).scale.value_or(-1);
    };
    check("monitor first", read({"Dell Inc. DELL U2720Q #ABC", "HDMI-A-1"}), 1.6667);
    check("then connector", read({"Another", "HDMI-A-1"}), 1.5);
    check("set to 1", read({"DP-3"}), 1);
    check("not a number", read({"DP-1"}), -1);
    check("too big", read({"DP-2"}), -1);
    check("not there", read({"eDP-1"}), -1);

    auto all = lux::scales(3840, 2160);
    check("scales of 4K", all.size(), 12);
    check("the smallest", all.front(), 1);
    check("the largest", all.back(), 4);
    check("scales of an odd size", lux::scales(1366, 768).size(), 1);

    auto one = [] (const std::string& key, const std::string& value)
    {
        lux::settings_t settings;
        bool valid = settings.set(key, value);
        auto& text = key == "mode" ? settings.mode : key == "position" ? settings.position :
            key == "mirror" ? settings.mirror : settings.transform;
        return valid == text.has_value() ? text : std::string("set and refused");
    };
    check("size only", one("mode", "1920x1080"), "1920x1080");
    check("Hz", one("mode", "1920x1080@59.94"), "1920x1080@59940");
    check("Wayfire's mHz", one("mode", "1920 x 1080 @ 59940"), "1920x1080@59940");
    check("fastest", one("mode", "highrr"), "highrr");
    check("a mode that isn't one", one("mode", "big"), "none");
    check("half a mode", one("mode", "1920x"), "none");
    check("a negative size", one("mode", "-1920x1080"), "none");
    check("no speed", one("mode", "1920x1080@0"), "none");
    // That has a line of its own.
    check("off as a mode", one("mode", "off"), "none");
    check("position", one("position", "-1920, 0"), "-1920,0");
    check("half a position", one("position", "1920"), "none");
    check("position with more", one("position", "1,2,3"), "none");
    check("upside down", one("transform", "180"), "180");
    check("a quarter turn", one("transform", "90"), "none");
    std::istringstream turned("[output:DP-1]\ntransform=90\n");
    check("a quarter turn in wayfire.ini", lux::read_ini(turned, {"output:DP-1"}, true).transform, "90");
    check("turned a little", one("transform", "45"), "none");

    std::istringstream both("[DP-1]\nmode=800x600\noff=true\n[A B C]\nmode=1024x768\nscale=2\n");
    auto merged = lux::read_ini(both, {"A B C", "DP-1"});
    check("the first section wins", merged.mode, "1024x768");
    check("the second adds to it", merged.off.value_or(false), true);
    std::istringstream again(ini);
    check("has the section", lux::has_section(again, "Dell Inc. DELL U2720Q #ABC"), true);
    std::istringstream missing(ini);
    check("has no such section", lux::has_section(missing, "scale"), false);

    check_lit("both on", {{false, false}, {false, false}}, {true, true});
    check_lit("one off", {{true, false}, {false, false}}, {false, true});
    check_lit("all off", {{true, false}, {true, false}}, {true, false});
    check_lit("lid closed", {{false, true}, {false, false}}, {false, true});
    check_lit("lid closed, the other off", {{false, true}, {true, false}}, {false, true});
    check_lit("lid closed, no other", {{false, true}}, {true});
    check_lit("its own was off, and is alone", {{true, false}}, {true});
    check_lit("no screens", {}, {});

    check("mirror", one("mirror", " Dell Inc. DELL U2720Q #ABC "), "Dell Inc. DELL U2720Q #ABC");
    check("its own picture", one("mirror", "none"), "none");
    check("mirror of nothing", one("mirror", " ").has_value(), false);
    check("a mirror as a mode", one("mode", "mirror DP-1"), "none");
    std::istringstream mirrored("[output:DP-2]\nmode = mirror DP-1\n");
    auto from_wayfire = lux::read_ini(mirrored, {"output:DP-2"}, true);
    check("Wayfire's way to mirror", from_wayfire.mirror, "DP-1");
    check("and no mode", from_wayfire.mode, "none");

    const std::optional<size_t> own;
    check_pictures("no mirrors", {{true, false, own}, {true, false, own}}, {0, 1});
    check_pictures("one mirrors", {{true, false, own}, {true, false, 0}}, {0, 0});
    check_pictures("two mirror", {{true, false, 2}, {true, false, 2}, {true, false, own}}, {2, 2, 2});
    check_pictures("itself", {{true, false, 0}}, {0});
    check_pictures("each other", {{true, false, 1}, {true, false, 0}}, {0, 0});
    check_pictures("a chain", {{true, false, 1}, {true, false, 2}, {true, false, own}}, {2, 2, 2});
    check_pictures("into a circle", {{true, false, 2}, {true, false, 2}, {true, false, 1}}, {1, 1, 1});
    check_pictures("a circle of three", {{true, false, 1}, {true, false, 2}, {true, false, 0}}, {0, 0, 0});
    check_pictures("the source is off", {{false, false, own}, {true, false, 0}}, {0, 1});
    check_pictures("a chain with one off", {{true, false, 1}, {false, false, 2}, {true, false, own}}, {0, 1, 2});
    check_pictures("a chain to one off", {{true, false, 1}, {true, false, 2}, {false, false, own}}, {1, 1, 2});
    check_pictures("the mirror is off", {{true, false, own}, {false, false, 0}}, {0, 1});
    check_pictures("the source is turned", {{true, true, own}, {true, false, 0}}, {0, 1});
    check_pictures("the mirror is turned", {{true, false, own}, {true, true, 0}}, {0, 0});
    check_pictures("no screens", {}, {});

    auto shape = [] (std::vector<lux::resolution_t> modes, lux::resolution_t picture)
    {
        auto found = lux::same_shape(modes, picture);
        return found ? (int)*found : -1;
    };
    check("same shape", shape({{1920, 1200}, {1280, 720}, {1920, 1080}, {1920, 1080}}, {3840, 2160}), 2);
    check("nearly the same shape", shape({{1024, 768}, {1366, 768}}, {1920, 1080}), 1);
    check("no such shape", shape({{1024, 768}, {1280, 1024}}, {1920, 1080}), -1);
    check("no modes", shape({}, {1920, 1080}), -1);

    check("side by side", lux::fits_together({{0, 0, 1920, 1080}, {1920, 200, 1280, 1024}}), true);
    check("a pixel apart", lux::fits_together({{0, 0, 1535, 960}, {1536, 0, 1920, 1080}}), true);
    check("a gap", lux::fits_together({{0, 0, 1280, 800}, {1536, 0, 1920, 1080}}), false);
    check("one over the other", lux::fits_together({{0, 0, 1920, 1080}, {1280, 0, 1920, 1080}}), false);
    check("only a corner", lux::fits_together({{0, 0, 1920, 1080}, {1920, 1080, 1920, 1080}}), false);
    check("three in a row", lux::fits_together({{0, 0, 100, 100}, {200, 0, 100, 100}, {100, 0, 100, 100}}), true);
    check("one alone, anywhere", lux::fits_together({{1536, 40, 1920, 1080}}), true);
    return failures > 0;
}
