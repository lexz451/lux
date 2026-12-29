// client.c for X11: one window that says on stdout what it's told of keys. A button pressed on
// it grabs the pointer until it's let go or Escape comes, as programs do that drag.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <xcb/xcb.h>

int main(int argc, char **argv)
{
    xcb_connection_t *display = xcb_connect(NULL, NULL);
    if (argc < 2 || xcb_connection_has_error(display)) {
        return 1;
    }
    setvbuf(stdout, NULL, _IOLBF, 0);
    xcb_screen_t *screen = xcb_setup_roots_iterator(xcb_get_setup(display)).data;
    xcb_window_t window = xcb_generate_id(display);
    xcb_create_window(display, XCB_COPY_FROM_PARENT, window, screen->root, 0, 0, 600, 400, 0,
        XCB_WINDOW_CLASS_INPUT_OUTPUT, screen->root_visual, XCB_CW_BACK_PIXEL | XCB_CW_EVENT_MASK,
        (uint32_t[]){screen->white_pixel, XCB_EVENT_MASK_KEY_PRESS | XCB_EVENT_MASK_KEY_RELEASE |
            XCB_EVENT_MASK_BUTTON_PRESS | XCB_EVENT_MASK_BUTTON_RELEASE | XCB_EVENT_MASK_FOCUS_CHANGE |
            XCB_EVENT_MASK_KEYMAP_STATE});
    xcb_change_property(display, XCB_PROP_MODE_REPLACE, window, XCB_ATOM_WM_NAME, XCB_ATOM_STRING, 8,
        strlen(argv[1]), argv[1]);
    xcb_change_property(display, XCB_PROP_MODE_REPLACE, window, XCB_ATOM_WM_CLASS, XCB_ATOM_STRING, 8, 8, "x11\0x11");
    xcb_map_window(display, window);
    xcb_flush(display);

    xcb_generic_event_t *event;
    int focused = 0;
    while ((event = xcb_wait_for_event(display))) {
        const uint8_t type = event->response_type & 0x7f;
        const uint8_t detail = ((xcb_key_press_event_t *)event)->detail;
        if (type == XCB_KEY_PRESS || type == XCB_KEY_RELEASE) {
            printf("%s %d\n", type == XCB_KEY_PRESS ? "down" : "up", detail - 8);
        } else if (type == XCB_FOCUS_IN) {
            focused = ((xcb_focus_in_event_t *)event)->mode == XCB_NOTIFY_MODE_NORMAL;
        } else if (type == XCB_FOCUS_OUT && ((xcb_focus_out_event_t *)event)->mode == XCB_NOTIFY_MODE_NORMAL) {
            puts("leave");
        } else if (type == XCB_KEYMAP_NOTIFY && focused) {
            // What is down as the focus comes. Without the first eight keys, of which there are none.
            focused = 0;
            printf("enter");
            for (int key = 8; key < 256; key++) {
                if (((xcb_keymap_notify_event_t *)event)->keys[key / 8 - 1] & (1 << (key % 8))) {
                    printf(" %d", key - 8);
                }
            }
            printf("\n");
        }
        if (type == XCB_BUTTON_PRESS) {
            xcb_grab_pointer(display, 0, window, XCB_EVENT_MASK_BUTTON_RELEASE | XCB_EVENT_MASK_POINTER_MOTION,
                XCB_GRAB_MODE_ASYNC, XCB_GRAB_MODE_ASYNC, XCB_NONE, XCB_NONE, XCB_CURRENT_TIME);
            puts("drags");
        } else if (type == XCB_BUTTON_RELEASE || (type == XCB_KEY_PRESS && detail == 9)) {
            xcb_ungrab_pointer(display, XCB_CURRENT_TIME);
        }
        xcb_flush(display);
        free(event);
    }
    return 0;
}
