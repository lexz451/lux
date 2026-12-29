// The cards stay on the screen, whatever its size and however many there are, and the
// drawing runs through at several scales.
#include "draw.hpp"
#include "layout.hpp"

#include <cstdio>

static int failed = 0;

static void check(bool fine, const char *what, int count = 0, double width = 0)
{
    if (!fine)
    {
        failed++;
        fprintf(stderr, "failed: %s (%d cards, %g wide)\n", what, count, width);
    }
}

int main()
{
    using namespace lux;
    const double screens[][2] = {{1440, 900}, {1280, 800}, {2560, 1440}, {1080, 1920}, {3840, 2160}, {800, 600}};
    for (const auto& [width, height] : screens)
    {
        for (int count = 1; count <= 150; count++)
        {
            layout_t layout{count, width, height};
            check(layout.columns * layout.rows >= count, "room for all", count, width);
            check((layout.panel.x >= 0) && (layout.panel.y >= 0), "on the screen", count, width);
            for (int i = 0; i < count; i++)
            {
                const auto card = layout.card(i);
                check(layout.at(card.x + 1, card.y + 1) == i, "the card under the pointer", count, width);
                check((card.x >= layout.panel.x) && (card.y >= layout.panel.y) &&
                    (card.x + card.width <= layout.panel.x + layout.panel.width + 0.01) &&
                    (card.y + card.height <= layout.panel.y + layout.panel.height + 0.01), "in the panel", count, width);
                for (int step : {-1, 1})
                {
                    const int next = layout.next_row(i, step);
                    check((next >= 0) && (next < count), "a card above or below", count, width);
                }
            }
        }
    }

    layout_t twelve{12, 1440, 900};
    check((twelve.columns == 6) && (twelve.rows == 2) && (twelve.shrunk == 1), "12 in two rows");
    check((twelve.next_row(1, 1) == 7) && (twelve.next_row(7, -1) == 1) && (twelve.next_row(1, -1) == 1), "rows");
    check(twelve.at(0, 0) == -1, "outside");
    layout_t eight{8, 1440, 900};
    check((eight.next_row(0, 1) == 6) && (eight.next_row(5, 1) == 7), "a shorter last row");

    icon_t icon{2, std::vector<uint8_t>(16, 255)}, broken{64, {1, 2, 3}};
    for (double scale : {1.0, 1.25, 1.67, 2.0, 3.0})
    {
        for (auto surface : {draw_panel(PANEL_RADIUS, {0.09, 0.09, 0.09, 1}, {1, 1, 1, 0.14}, scale),
            draw_mark(CARD_RADIUS, {1, 1, 1, 0.14}, scale),
            draw_label(200, 22, &icon, "Files", "3 windows", {1, 1, 1, 1}, "Adwaita Sans 9.7", scale),
            draw_label(200, 22, &broken, std::string(5000, 'x'), "3 windows", {1, 1, 1, 1}, "", scale),
            draw_label(20, 22, nullptr, "two\nlines \xff\xfe", "", {1, 1, 1, 1}, "Adwaita Sans 9.7", scale)})
        {
            check(cairo_surface_status(surface) == CAIRO_STATUS_SUCCESS, "drawing");
            cairo_surface_destroy(surface);
        }
    }

    return failed ? 1 : 0;
}
