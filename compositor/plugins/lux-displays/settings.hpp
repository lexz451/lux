#pragma once
/*
 * What the user set for each screen, from an ini file, and what holds for all of
 * them together: at least one is lit, and none are apart. No Wayfire types, so
 * test.cpp can test it.
 */
#include <istream>
#include <optional>
#include <string>
#include <vector>

namespace lux
{
/** Of one screen. What isn't set is Wayfire's or automatic. */
struct settings_t
{
    std::optional<double> scale;
    /** As Wayfire has it, "1920x1080@60000" (in mHz), "highrr" and so on. */
    std::optional<std::string> mode;
    /** "x,y", where its top left corner is among the other screens. */
    std::optional<std::string> position;
    /** Wayfire's names: "normal", "180", "flipped"... */
    std::optional<std::string> transform;
    std::optional<bool> off;
    /** The screen whose picture it shows, by connector or monitor name.
     * "none" for its own. */
    std::optional<std::string> mirror;

    /** Set one from its text. False, and nothing changes, if it isn't valid.
     * Quarter turns only count from wayfire.ini, @wayfire: Wayfire 0.11 draws
     * nothing that has blur on a screen turned like that (docs/roadmap.md).
     * Wayfire's own "mode = mirror DP-1" is a mirror from there too. */
    bool set(const std::string& key, const std::string& value, bool wayfire = false);
    /** Take what isn't set here from @other. */
    void fill(const settings_t& other);
};

/** The settings in the @sections of an ini file. The first one wins. */
settings_t read_ini(std::istream& ini, const std::vector<std::string>& sections, bool wayfire = false);

/** Whether an ini file has this section. */
bool has_section(std::istream& ini, const std::string& section);

struct wish_t
{
    /** Turned off by the user. */
    bool off;
    /** The laptop's own, and its lid is closed. */
    bool covered;
};

/** Which screens are lit. Always at least one, if there is any. */
std::vector<bool> lit(const std::vector<wish_t>& screens);

struct picture_t
{
    bool lit;
    /** Not upright. Wayfire would copy its picture as it is, turned. */
    bool turned;
    /** Which of the screens it's to mirror, if that one is there. */
    std::optional<size_t> mirror;
};

/** For each screen the one whose picture it shows, itself for its own. That one
 * is lit and always has its own: of a circle, the first screen does. */
std::vector<size_t> pictures(std::vector<picture_t> screens);

struct resolution_t
{
    int width, height;
};

/** The largest of @modes in the shape of @picture, the first of those. Wayfire
 * stretches a mirrored picture to the whole screen. */
std::optional<size_t> same_shape(const std::vector<resolution_t>& modes, resolution_t picture);

struct box_t
{
    int x, y, width, height;
};

/** Whether the pointer can get to every screen, and none covers another. */
bool fits_together(const std::vector<box_t>& screens);
}
