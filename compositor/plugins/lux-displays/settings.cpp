#include "settings.hpp"

#include <algorithm>
#include <charconv>
#include <cmath>
#include <cstring>

static constexpr double MIN_SCALE = 0.5, MAX_SCALE = 4;
// No screen is larger, and sums of a few stay far from overflowing.
static constexpr int MAX_SIZE = 32767;

static std::string trim(const std::string& text)
{
    const char *space = " \t\r";
    auto start = text.find_first_not_of(space);
    return start == std::string::npos ? "" :
           text.substr(start, text.find_last_not_of(space) - start + 1);
}

// Not strtod, which wants a comma in some languages.
template<class T>
static std::optional<T> number(const std::string& text)
{
    auto value = trim(text);
    T result{};
    auto [end, error] = std::from_chars(value.data(), value.data() + value.size(), result);
    if ((error != std::errc{}) || (end != value.data() + value.size()))
    {
        return {};
    }

    return result;
}

// "1920x1080", "1920x1080@59.94" in Hz, or "@59940" in mHz as in wayfire.ini.
static std::optional<std::string> parse_mode(const std::string& text)
{
    if ((text == "auto") || (text == "highres") || (text == "highrr"))
    {
        return text;
    }

    auto x = text.find('x'), at = text.find('@');
    if (x == std::string::npos)
    {
        return {};
    }

    auto width = number<int>(text.substr(0, x));
    auto height = number<int>(text.substr(x + 1, at == std::string::npos ? at : at - x - 1));
    if (!width || !height || (*width <= 0) || (*height <= 0) || (*width > MAX_SIZE) || (*height > MAX_SIZE))
    {
        return {};
    }

    auto mode = std::to_string(*width) + "x" + std::to_string(*height);
    if (at == std::string::npos)
    {
        return mode;
    }

    auto refresh = number<double>(text.substr(at + 1));
    if (!refresh || !(*refresh >= 1) || (*refresh > 1e6))
    {
        return {};
    }

    return mode + "@" + std::to_string(std::lround(*refresh < 1000 ? *refresh * 1000 : *refresh));
}

static std::optional<std::string> parse_position(const std::string& text)
{
    auto comma = text.find(',');
    if ((text == "auto") || (comma == std::string::npos))
    {
        return text == "auto" ? std::optional(text) : std::nullopt;
    }

    auto x = number<int>(text.substr(0, comma)), y = number<int>(text.substr(comma + 1));
    if (!x || !y || (std::abs(*x) > 8 * MAX_SIZE) || (std::abs(*y) > 8 * MAX_SIZE))
    {
        return {};
    }

    return std::to_string(*x) + "," + std::to_string(*y);
}

static bool is_transform(const std::string& text, bool quarter_turns)
{
    auto is = [&] (auto... names) { return ((text == names) || ...); };
    return is("normal", "180", "flipped", "180_flipped") ||
           (quarter_turns && is("90", "270", "90_flipped", "270_flipped"));
}

template<class T>
static bool take(std::optional<T>& setting, const std::optional<T>& value)
{
    if (value)
    {
        setting = value;
    }

    return value.has_value();
}

bool lux::settings_t::set(const std::string& key, const std::string& value, bool wayfire)
{
    if (key == "scale")
    {
        auto wanted = number<double>(value);
        return wanted && (*wanted >= MIN_SCALE) && (*wanted <= MAX_SCALE) && take(scale, wanted);
    }

    if ((key == "mode") && wayfire && !value.rfind("mirror ", 0))
    {
        return set("mirror", trim(value.substr(strlen("mirror "))));
    }

    if (key == "mode")
    {
        return take(mode, parse_mode(value));
    }

    if (key == "position")
    {
        return take(position, parse_position(value));
    }

    if (key == "transform")
    {
        return is_transform(value, wayfire) && take(transform, std::optional(value));
    }

    if (key == "off")
    {
        return ((value == "true") || (value == "false")) && take(off, std::optional(value == "true"));
    }

    if (key == "mirror")
    {
        return !trim(value).empty() && take(mirror, std::optional(trim(value)));
    }

    return false;
}

void lux::settings_t::fill(const settings_t& other)
{
    auto fill = [] (auto& mine, const auto& theirs) { mine = mine ? mine : theirs; };
    fill(scale, other.scale);
    fill(mode, other.mode);
    fill(position, other.position);
    fill(transform, other.transform);
    fill(off, other.off);
    fill(mirror, other.mirror);
}

// Our own few lines and not Wayfire's parser, which takes a # anywhere for a
// comment: some monitors' serial numbers start with one.
template<class Section, class Value>
static void read_lines(std::istream& ini, Section on_section, Value on_value)
{
    std::string line;
    while (std::getline(ini, line))
    {
        line = trim(line);
        if (line.empty() || (line[0] == '#') || (line[0] == ';'))
        {
            continue;
        }

        if ((line.front() == '[') && (line.back() == ']'))
        {
            on_section(trim(line.substr(1, line.size() - 2)));
        } else if (auto equals = line.find('='); equals != std::string::npos)
        {
            on_value(trim(line.substr(0, equals)), trim(line.substr(equals + 1)));
        }
    }
}

lux::settings_t lux::read_ini(std::istream& ini, const std::vector<std::string>& sections, bool wayfire)
{
    std::vector<settings_t> found(sections.size());
    size_t at = sections.size();
    read_lines(ini, [&] (const std::string& name)
    {
        at = std::find(sections.begin(), sections.end(), name) - sections.begin();
    }, [&] (const std::string& key, const std::string& value)
    {
        if (at < sections.size())
        {
            found[at].set(key, value, wayfire);
        }
    });

    settings_t settings;
    for (auto& section : found)
    {
        settings.fill(section);
    }

    return settings;
}

bool lux::has_section(std::istream& ini, const std::string& section)
{
    bool found = false;
    read_lines(ini, [&] (const std::string& name) { found |= name == section; },
        [] (const std::string&, const std::string&) {});
    return found;
}

std::vector<bool> lux::lit(const std::vector<wish_t>& screens)
{
    std::vector<bool> result;
    for (auto& screen : screens)
    {
        result.push_back(!screen.off && !screen.covered);
    }

    if (std::find(result.begin(), result.end(), true) != result.end())
    {
        return result;
    }

    // None would be. One that was turned off comes back, rather than one that
    // can't be seen; with only that one, it stays lit.
    for (bool covered : {false, true})
    {
        for (size_t i = 0; i < screens.size(); i++)
        {
            if (screens[i].covered == covered)
            {
                result[i] = true;
                return result;
            }
        }
    }

    return result;
}

std::vector<size_t> lux::pictures(std::vector<picture_t> screens)
{
    std::vector<size_t> result;
    for (size_t i = 0; i < screens.size(); i++)
    {
        size_t at = i;
        std::vector<bool> seen(screens.size(), false);
        while (screens[at].mirror && screens[*screens[at].mirror].lit)
        {
            seen[at] = true;
            const size_t next = *screens[at].mirror;
            if (seen[next])
            {
                // A circle. The first of its screens breaks it, for the others too.
                size_t first = next;
                for (size_t in = *screens[next].mirror; in != next; in = *screens[in].mirror)
                {
                    first = std::min(first, in);
                }

                screens[first].mirror.reset();
                at = first;
                break;
            }

            at = next;
        }

        result.push_back(screens[at].turned || !screens[i].lit ? i : at);
    }

    return result;
}

std::optional<size_t> lux::same_shape(const std::vector<resolution_t>& modes, resolution_t picture)
{
    std::optional<size_t> best;
    auto area = [] (const resolution_t& mode) { return (int64_t)mode.width * mode.height; };
    for (size_t i = 0; i < modes.size(); i++)
    {
        // By a hundredth they may differ: 1366x768 isn't quite 16:9.
        const double a = (double)modes[i].width * picture.height, b = (double)picture.width * modes[i].height;
        if ((std::abs(a - b) <= b / 100) && (!best || (area(modes[i]) > area(modes[*best]))))
        {
            best = i;
        }
    }

    return best;
}

bool lux::fits_together(const std::vector<box_t>& screens)
{
    // By a pixel they may miss: a scale can leave part of one.
    auto shared = [] (int a, int a_size, int b, int b_size)
    {
        return std::min(a + a_size, b + b_size) - std::max(a, b);
    };
    std::vector<size_t> reached;
    std::vector<bool> seen(screens.size(), false);
    for (size_t i = 0; i < screens.size(); i++)
    {
        for (size_t j = 0; j < i; j++)
        {
            auto &a = screens[i], &b = screens[j];
            if ((shared(a.x, a.width, b.x, b.width) > 1) && (shared(a.y, a.height, b.y, b.height) > 1))
            {
                return false;
            }
        }
    }

    if (!screens.empty())
    {
        reached.push_back(0);
        seen[0] = true;
    }

    for (size_t at = 0; at < reached.size(); at++)
    {
        for (size_t i = 0; i < screens.size(); i++)
        {
            auto &a = screens[reached[at]], &b = screens[i];
            int x = shared(a.x, a.width, b.x, b.width), y = shared(a.y, a.height, b.y, b.height);
            // Side by side: an edge in common, not only a corner.
            if (!seen[i] && (x >= -1) && (y >= -1) && (std::max(x, y) > 1))
            {
                seen[i] = true;
                reached.push_back(i);
            }
        }
    }

    return reached.size() == screens.size();
}
