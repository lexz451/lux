#pragma once
/*
 * Which scale a screen gets from its size and resolution. No Wayfire types, so
 * test.cpp can test it with real screens' sizes.
 */
#include <vector>

namespace lux
{
struct screen_t
{
    // Its resolution, not rotated.
    int width, height;
    // Its size from the EDID, 0 when it doesn't say.
    int width_mm, height_mm;
};

/** The scale a screen gets when the user didn't set one. */
double automatic_scale(const screen_t& screen);

/** Those to choose from, smallest first: they make the screen a whole number of
 * logical pixels wide and high. 1 is always one. */
std::vector<double> scales(int width, int height);
}
