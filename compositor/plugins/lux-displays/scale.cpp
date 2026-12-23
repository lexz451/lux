#include "scale.hpp"

#include <algorithm>
#include <cmath>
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

// Others blur or leave a gap at an edge.
std::vector<double> lux::scales(int screen_width, int screen_height)
{
    std::vector<double> all{1.0};
    for (int denominator = 1; denominator <= MAX_DENOMINATOR; denominator++)
    {
        for (int numerator = denominator + 1; numerator <= MAX_SCALE * denominator; numerator++)
        {
            const int width = screen_width * denominator, height = screen_height * denominator;
            if ((std::gcd(numerator, denominator) == 1) &&
                (width % numerator == 0) && (height % numerator == 0) &&
                ((width / numerator) * (height / numerator) >= MIN_LOGICAL_AREA))
            {
                all.push_back(double(numerator) / denominator);
            }
        }
    }

    std::sort(all.begin(), all.end());
    return all;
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

    // The nearest one, by ratio.
    double best = 1.0;
    for (double scale : scales(screen.width, screen.height))
    {
        if (std::abs(std::log(scale / perfect)) < std::abs(std::log(best / perfect)))
        {
            best = scale;
        }
    }

    return best;
}
