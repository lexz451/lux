#include "scale.hpp"

#include <algorithm>
#include <charconv>
#include <cmath>
#include <map>
#include <numeric>

// The scale makes everything as big as it is, unscaled, on a screen with this
// many dots per inch. Laptops are looked at from closer. Mutter, whose method
// this is (calculate_scale in its meta-monitor.c), has 135 and 110: 110 gives
// a 27 inch 4K monitor 1.5, which is small; 100 gives it 1.67.
static constexpr double LAPTOP_DPI  = 135;
static constexpr double DESK_DPI    = 100;
static constexpr double DESK_INCHES = 20;

// Shorter screens (1080p) have no room to give away.
static constexpr int MIN_SHORT_SIDE = 1200;
// No real screen is smaller; projectors make up such sizes.
static constexpr double MIN_INCHES = 5;

// Mutter's fractions: up to quarters, from 1 to 4, leaving some room.
static constexpr int MAX_DENOMINATOR  = 4;
static constexpr int MAX_SCALE = 4;
static constexpr int MIN_LOGICAL_AREA = 600 * 600;

// Some screens put their aspect ratio where the size belongs.
static bool is_aspect_ratio(int width, int height)
{
    for (auto [w, h] : {std::pair{16, 9}, {16, 10}, {160, 90}, {160, 100}, {1600, 900}, {1600, 1000}})
    {
        if ((width == w) && (height == h))
        {
            return true;
        }
    }

    return false;
}

double lux::automatic_scale(const screen_t& screen)
{
    if ((screen.width_mm <= 0) || (screen.height_mm <= 0) ||
        is_aspect_ratio(screen.width_mm, screen.height_mm) ||
        (std::min(screen.width, screen.height) < MIN_SHORT_SIDE))
    {
        return 1.0;
    }

    const double inches = std::hypot(screen.width_mm, screen.height_mm) / 25.4;
    if (inches < MIN_INCHES)
    {
        return 1.0;
    }

    const double dpi     = std::hypot(screen.width, screen.height) / inches;
    const double perfect = dpi / (inches < DESK_INCHES ? LAPTOP_DPI : DESK_DPI);

    // The nearest one, by ratio, that makes the screen a whole number of
    // logical pixels wide and high: others blur or leave a gap at an edge.
    double best = 1.0;
    for (int denominator = 1; denominator <= MAX_DENOMINATOR; denominator++)
    {
        for (int numerator = denominator; numerator <= MAX_SCALE * denominator; numerator++)
        {
            const int width = screen.width * denominator, height = screen.height * denominator;
            const double scale = double(numerator) / denominator;
            if ((std::gcd(numerator, denominator) == 1) &&
                (width % numerator == 0) && (height % numerator == 0) &&
                ((width / numerator) * (height / numerator) >= MIN_LOGICAL_AREA) &&
                (std::abs(std::log(scale / perfect)) < std::abs(std::log(best / perfect))))
            {
                best = scale;
            }
        }
    }

    return best;
}

static std::string trim(const std::string& text)
{
    const char *space = " \t\r";
    auto start = text.find_first_not_of(space);
    return start == std::string::npos ? "" :
           text.substr(start, text.find_last_not_of(space) - start + 1);
}

// Our own few lines and not Wayfire's parser, which takes a # anywhere for a
// comment: some monitors' serial numbers start with one.
std::optional<double> lux::scale_from_ini(std::istream& ini, const std::vector<std::string>& sections)
{
    std::map<std::string, double> scales;
    std::string line, section;
    while (std::getline(ini, line))
    {
        line = trim(line);
        if (line.empty() || (line[0] == '#') || (line[0] == ';'))
        {
            continue;
        }

        if ((line.front() == '[') && (line.back() == ']'))
        {
            section = trim(line.substr(1, line.size() - 2));
            continue;
        }

        auto equals = line.find('=');
        if ((equals == std::string::npos) || (trim(line.substr(0, equals)) != "scale"))
        {
            continue;
        }

        // Not strtod, which wants a comma in some languages.
        auto value = trim(line.substr(equals + 1));
        double scale = 0;
        auto [end, error] = std::from_chars(value.data(), value.data() + value.size(), scale);
        if ((error == std::errc{}) && (end == value.data() + value.size()) &&
            (scale >= 0.5) && (scale <= MAX_SCALE))
        {
            scales[section] = scale;
        }
    }

    for (auto& name : sections)
    {
        if (auto it = scales.find(name); it != scales.end())
        {
            return it->second;
        }
    }

    return {};
}
