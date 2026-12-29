// Where the cards go. No Wayfire types, so test.cpp can test it.
#pragma once

#include <algorithm>

namespace lux
{
// As the dock's previews (shell/src/dock/previews.rs), in logical pixels.
constexpr double PICTURE_WIDTH  = 200, PICTURE_HEIGHT = 125;
constexpr double CARD_PADDING   = 6;
constexpr double PANEL_PADDING  = 8;
constexpr double LABEL_HEIGHT   = 22, LABEL_GAP = 4;
constexpr double PANEL_RADIUS   = 20, CARD_RADIUS = 12;
// From the panel to the screen's edges at least.
constexpr double SCREEN_MARGIN = 40;
constexpr int MOST_ROWS = 3;

struct rect_t
{
    double x, y, width, height;
};

struct layout_t
{
    int count = 0, columns = 1, rows = 1;
    // How much smaller than usual the pictures are, when there are many.
    double shrunk = 1;
    double card_width = 0, card_height = 0;
    rect_t panel{0, 0, 0, 0};

    layout_t() = default;

    layout_t(int count, double screen_width, double screen_height) : count(std::max(count, 1))
    {
        const double width  = screen_width - 2 * SCREEN_MARGIN - 2 * PANEL_PADDING;
        const double height = screen_height - 2 * SCREEN_MARGIN - 2 * PANEL_PADDING;
        for (;; shrunk *= 0.92)
        {
            card_width  = PICTURE_WIDTH * shrunk + 2 * CARD_PADDING;
            card_height = PICTURE_HEIGHT * shrunk + 2 * CARD_PADDING + LABEL_GAP + LABEL_HEIGHT;
            columns     = std::max(1, int(width / card_width));
            // More rows only when the pictures would be tiny.
            const int fit = std::max(1, int(height / card_height));
            rows = shrunk < 0.4 ? fit : std::min(fit, MOST_ROWS);
            if ((columns * rows >= this->count) || (shrunk < 0.1))
            {
                break;
            }
        }

        columns = std::min(columns, this->count);
        rows    = (this->count + columns - 1) / columns;
        panel.width  = columns * card_width + 2 * PANEL_PADDING;
        panel.height = rows * card_height + 2 * PANEL_PADDING;
        panel.x = (screen_width - panel.width) / 2;
        panel.y = (screen_height - panel.height) / 2;
    }

    // The last row is in the middle.
    rect_t card(int i) const
    {
        const int row    = i / columns, column = i % columns;
        const int in_row = std::min(columns, count - row * columns);
        return {panel.x + PANEL_PADDING + (columns - in_row) * card_width / 2 + column * card_width,
            panel.y + PANEL_PADDING + row * card_height, card_width, card_height};
    }

    // The card at a place on the screen, or -1.
    int at(double x, double y) const
    {
        for (int i = 0; i < count; i++)
        {
            const auto c = card(i);
            if ((x >= c.x) && (y >= c.y) && (x < c.x + c.width) && (y < c.y + c.height))
            {
                return i;
            }
        }

        return -1;
    }

    // A row up or down. In a shorter last row, its nearest card.
    int next_row(int i, int step) const
    {
        const int row = i / columns + step;
        if ((row < 0) || (row >= rows))
        {
            return i;
        }

        const auto from = card(i);
        int best = i;
        double least = 1e9;
        for (int j = row * columns; j < std::min(count, (row + 1) * columns); j++)
        {
            const double away = std::max(card(j).x - from.x, from.x - card(j).x);
            if (away < least)
            {
                least = away;
                best  = j;
            }
        }

        return best;
    }
};
}
