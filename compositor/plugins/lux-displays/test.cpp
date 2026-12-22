// Tests of scale.cpp with the sizes real screens report. Run by meson test.
#include "scale.hpp"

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
        return lux::scale_from_ini(stream, sections).value_or(-1);
    };
    check("monitor first", read({"Dell Inc. DELL U2720Q #ABC", "HDMI-A-1"}), 1.6667);
    check("then connector", read({"Another", "HDMI-A-1"}), 1.5);
    check("set to 1", read({"DP-3"}), 1);
    check("not a number", read({"DP-1"}), -1);
    check("too big", read({"DP-2"}), -1);
    check("not there", read({"eDP-1"}), -1);
    return failures > 0;
}
