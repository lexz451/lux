// An X11 program for dev/bench/x11-drop.py. It takes a drop 100 ms late, as Wine does in the
// COPR Lux has it from, and prints
//
//   entered, left      what is dragged came over the window, and went
//   dropped            it was let go here; then "left" should not come any more
//   got TEXT           what was dropped
//
// "closes" as its argument: it closes its window as soon as something is dropped.
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <xcb/xcb.h>

static xcb_connection_t *display;

static xcb_atom_t atom(const char *name)
{
    xcb_intern_atom_reply_t *reply =
        xcb_intern_atom_reply(display, xcb_intern_atom(display, 0, strlen(name), name), NULL);
    xcb_atom_t result = reply->atom;
    free(reply);
    return result;
}

static void tell(xcb_window_t source, xcb_window_t window, xcb_atom_t type, uint32_t flags, uint32_t last, xcb_atom_t copy)
{
    xcb_client_message_event_t event = {.response_type = XCB_CLIENT_MESSAGE, .format = 32, .window = source, .type = type};
    event.data.data32[0] = window;
    event.data.data32[1] = flags;
    event.data.data32[last] = copy;
    xcb_send_event(display, 0, source, XCB_EVENT_MASK_NO_EVENT, (char*)&event);
    xcb_flush(display);
}

int main(int argc, char **argv)
{
    display = xcb_connect(NULL, NULL);
    if (xcb_connection_has_error(display))
    {
        return 1;
    }

    setvbuf(stdout, NULL, _IOLBF, 0);
    xcb_screen_t *screen = xcb_setup_roots_iterator(xcb_get_setup(display)).data;
    xcb_atom_t enter = atom("XdndEnter"), position = atom("XdndPosition"), status = atom("XdndStatus"),
               leave = atom("XdndLeave"), drop = atom("XdndDrop"), finished = atom("XdndFinished"),
               copy = atom("XdndActionCopy"), selection = atom("XdndSelection"), files = atom("text/uri-list"),
               answer = atom("ANSWER");

    xcb_window_t window = xcb_generate_id(display), source = XCB_NONE;
    xcb_create_window(display, XCB_COPY_FROM_PARENT, window, screen->root, 900, 200, 400, 300, 0,
        XCB_WINDOW_CLASS_INPUT_OUTPUT, screen->root_visual, XCB_CW_BACK_PIXEL, &screen->white_pixel);
    xcb_change_property(display, XCB_PROP_MODE_REPLACE, window, XCB_ATOM_WM_CLASS, XCB_ATOM_STRING, 8, 18,
        "x11-drop\0x11-drop");
    xcb_change_property(display, XCB_PROP_MODE_REPLACE, window, atom("XdndAware"), XCB_ATOM_ATOM, 32, 1, (uint32_t[]){5});
    xcb_map_window(display, window);
    xcb_flush(display);

    struct pollfd fd = {.fd = xcb_get_file_descriptor(display), .events = POLLIN};
    int waiting = 0;
    while (!xcb_connection_has_error(display))
    {
        xcb_generic_event_t *event = xcb_poll_for_event(display);
        if (!event)
        {
            if (!poll(&fd, 1, waiting ? 100 : -1) && waiting)
            {
                waiting = 0;
                xcb_convert_selection(display, window, selection, files, answer, XCB_CURRENT_TIME);
                xcb_flush(display);
            }
            continue;
        }

        uint8_t type = event->response_type & 0x7f;
        if (type == XCB_CLIENT_MESSAGE)
        {
            xcb_client_message_event_t *message = (xcb_client_message_event_t*)event;
            if (message->type == enter)
            {
                puts("entered");
            } else if (message->type == position)
            {
                source = message->data.data32[0];
                tell(source, window, status, 1, 4, copy);
            } else if (message->type == leave)
            {
                puts("left");
            } else if (message->type == drop)
            {
                puts("dropped");
                waiting = 1;
                if (argc > 1)
                {
                    return 0;
                }
            }
        } else if (type == XCB_SELECTION_NOTIFY)
        {
            xcb_get_property_reply_t *data = xcb_get_property_reply(display,
                xcb_get_property(display, 1, window, answer, XCB_GET_PROPERTY_TYPE_ANY, 0, 4096), NULL);
            printf("got %.*s\n", data ? (int)strcspn(xcb_get_property_value(data), "\r\n") : 0,
                data ? (char*)xcb_get_property_value(data) : "");
            free(data);
            tell(source, window, finished, 1, 2, copy);
        }
        free(event);
    }
    return 0;
}
