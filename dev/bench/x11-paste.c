// An X11 program for dev/bench/x11-paste.py. It learns what can be pasted as Wine does: it
// asks once, when it's told that something was copied, and never again. It prints
//
//   offered N       at each such time: how many types it got, 0 when it was refused
//   pasted TEXT     at any key: what it gets when it asks only then, as most programs do
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <xcb/xcb.h>
#include <xcb/xfixes.h>

static xcb_connection_t *display;

static xcb_atom_t atom(const char *name)
{
    xcb_intern_atom_reply_t *reply =
        xcb_intern_atom_reply(display, xcb_intern_atom(display, 0, strlen(name), name), NULL);
    xcb_atom_t result = reply->atom;
    free(reply);
    return result;
}

int main(void)
{
    display = xcb_connect(NULL, NULL);
    if (xcb_connection_has_error(display))
    {
        return 1;
    }

    setvbuf(stdout, NULL, _IOLBF, 0);
    xcb_screen_t *screen = xcb_setup_roots_iterator(xcb_get_setup(display)).data;
    xcb_atom_t clipboard = atom("CLIPBOARD"), targets = atom("TARGETS"), text = atom("UTF8_STRING"),
               answer = atom("ANSWER");

    xcb_window_t window = xcb_generate_id(display);
    xcb_create_window(display, XCB_COPY_FROM_PARENT, window, screen->root, 900, 200, 400, 300, 0,
        XCB_WINDOW_CLASS_INPUT_OUTPUT, screen->root_visual, XCB_CW_BACK_PIXEL | XCB_CW_EVENT_MASK,
        (uint32_t[]){screen->white_pixel, XCB_EVENT_MASK_KEY_PRESS});
    xcb_change_property(display, XCB_PROP_MODE_REPLACE, window, XCB_ATOM_WM_CLASS, XCB_ATOM_STRING, 8, 20,
        "x11-paste\0x11-paste");
    xcb_map_window(display, window);

    free(xcb_xfixes_query_version_reply(display, xcb_xfixes_query_version(display, 5, 0), NULL));
    uint8_t copied = xcb_get_extension_data(display, &xcb_xfixes_id)->first_event + XCB_XFIXES_SELECTION_NOTIFY;
    xcb_xfixes_select_selection_input(display, window, clipboard, XCB_XFIXES_SELECTION_EVENT_MASK_SET_SELECTION_OWNER);
    xcb_flush(display);

    xcb_generic_event_t *event;
    while ((event = xcb_wait_for_event(display)))
    {
        uint8_t type = event->response_type & 0x7f;
        if ((type == copied) || (type == XCB_KEY_PRESS))
        {
            xcb_convert_selection(display, window, clipboard, (type == copied) ? targets : text, answer,
                XCB_CURRENT_TIME);
            xcb_flush(display);
        } else if (type == XCB_SELECTION_NOTIFY)
        {
            xcb_selection_notify_event_t *reply = (xcb_selection_notify_event_t*)event;
            bool given = reply->property != XCB_NONE;
            xcb_get_property_reply_t *data = xcb_get_property_reply(display,
                xcb_get_property(display, 1, window, answer, XCB_GET_PROPERTY_TYPE_ANY, 0, 4096), NULL);
            int length = (given && data) ? xcb_get_property_value_length(data) : 0;
            if (reply->target == targets)
            {
                printf("offered %d\n", length / 4);
            } else
            {
                printf("pasted %.*s\n", length, length ? (char*)xcb_get_property_value(data) : "");
            }
            free(data);
        }
        free(event);
    }
    return 0;
}
