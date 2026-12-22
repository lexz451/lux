#pragma once
/*
 * Which scale a screen gets: the choice from its size and resolution, and the
 * user's own from an ini file. No Wayfire types, so test.cpp can test it with
 * real screens' sizes.
 */
#include <istream>
#include <optional>
#include <string>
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

/**
 * The scale the ini file sets in the first of @sections that has a valid one.
 */
std::optional<double> scale_from_ini(std::istream& ini, const std::vector<std::string>& sections);
}
