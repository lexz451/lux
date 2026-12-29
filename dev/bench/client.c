// One window that says on stdout what it's told, for dev/bench/switcher.py: keys, and what
// becomes of a drag.
//
//   client TITLE [APP-ID [drag]]    with "drag", pressing a button on it starts one
#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

#include <wayland-client.h>

#include "xdg-shell.h"

static struct wl_compositor *compositor;
static struct wl_shm *shm;
static struct xdg_wm_base *shell;
static struct wl_seat *seat;
static struct wl_data_device_manager *drags;
static struct wl_data_device *device;
static struct wl_data_offer *offer;
static struct wl_surface *surface;
static int width = 600, height = 400, starts_drags;

// ---------------------------------------------------------------- the window

static void released(void *data, struct wl_buffer *buffer) { wl_buffer_destroy(buffer); }
static const struct wl_buffer_listener buffer_listener = {released};

static void configure(void *data, struct xdg_surface *xdg, uint32_t serial)
{
    const int size = width * height * 4;
    int fd = memfd_create("client", MFD_CLOEXEC);
    if (fd < 0 || ftruncate(fd, size) < 0) {
        exit(1);
    }
    uint32_t *pixels = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    for (int i = 0; i < width * height; i++) {
        pixels[i] = i / width / 20 % 2 ? 0xff303840 : 0xff404850;
    }
    munmap(pixels, size);
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, size);
    struct wl_buffer *buffer = wl_shm_pool_create_buffer(pool, 0, width, height, width * 4, WL_SHM_FORMAT_XRGB8888);
    wl_buffer_add_listener(buffer, &buffer_listener, NULL);
    wl_shm_pool_destroy(pool);
    close(fd);
    xdg_surface_ack_configure(xdg, serial);
    wl_surface_attach(surface, buffer, 0, 0);
    wl_surface_damage_buffer(surface, 0, 0, width, height);
    wl_surface_commit(surface);
}
static const struct xdg_surface_listener xdg_listener = {configure};

static void resize(void *data, struct xdg_toplevel *top, int32_t w, int32_t h, struct wl_array *states)
{
    if (w > 0 && h > 0) {
        width = w;
        height = h;
    }
}
static void asked_to_close(void *data, struct xdg_toplevel *top) { exit(0); }
static const struct xdg_toplevel_listener top_listener = {resize, asked_to_close};

static void ping(void *data, struct xdg_wm_base *base, uint32_t serial) { xdg_wm_base_pong(base, serial); }
static const struct xdg_wm_base_listener shell_listener = {ping};

// ------------------------------------------------------------------ the keys

static void keymap(void *data, struct wl_keyboard *k, uint32_t format, int32_t fd, uint32_t size) { close(fd); }
static void enter(void *data, struct wl_keyboard *k, uint32_t serial, struct wl_surface *s, struct wl_array *keys)
{
    printf("enter");
    uint32_t *key;
    wl_array_for_each(key, keys) { printf(" %u", *key); }
    printf("\n");
}
static void leave(void *data, struct wl_keyboard *k, uint32_t serial, struct wl_surface *s) { puts("leave"); }
static void key(void *data, struct wl_keyboard *k, uint32_t serial, uint32_t time, uint32_t code, uint32_t state)
{
    printf("%s %u\n", state ? "down" : "up", code);
}
static void modifiers(void *data, struct wl_keyboard *k, uint32_t serial, uint32_t held, uint32_t latched,
    uint32_t locked, uint32_t group)
{
    printf("modifiers %u\n", held | latched);
}
static void repeat(void *data, struct wl_keyboard *k, int32_t rate, int32_t delay) {}
static const struct wl_keyboard_listener keyboard_listener = {keymap, enter, leave, key, modifiers, repeat};

// ------------------------------------------------------------------ the drag

static void target(void *data, struct wl_data_source *s, const char *type) {}
static void send_it(void *data, struct wl_data_source *s, const char *type, int32_t fd) { close(fd); }
static void cancelled(void *data, struct wl_data_source *s) { puts("cancelled"); }
static void let_go(void *data, struct wl_data_source *s) { puts("let go"); }
static void finished(void *data, struct wl_data_source *s) {}
static void action(void *data, struct wl_data_source *s, uint32_t which) {}
static const struct wl_data_source_listener source_listener = {target, send_it, cancelled, let_go, finished, action};

static void offered(void *data, struct wl_data_device *d, struct wl_data_offer *o) { offer = o; }
static void drag_enter(void *data, struct wl_data_device *d, uint32_t serial, struct wl_surface *s, wl_fixed_t x,
    wl_fixed_t y, struct wl_data_offer *o)
{
    if (o) {
        wl_data_offer_accept(o, serial, "text/plain");
        wl_data_offer_set_actions(o, WL_DATA_DEVICE_MANAGER_DND_ACTION_COPY, WL_DATA_DEVICE_MANAGER_DND_ACTION_COPY);
    }
}
static void drag_leave(void *data, struct wl_data_device *d) {}
static void drag_motion(void *data, struct wl_data_device *d, uint32_t time, wl_fixed_t x, wl_fixed_t y) {}
static void drop(void *data, struct wl_data_device *d)
{
    puts("got it");
    if (offer) {
        wl_data_offer_finish(offer);
    }
}
static void selection(void *data, struct wl_data_device *d, struct wl_data_offer *o) {}
static const struct wl_data_device_listener device_listener = {offered, drag_enter, drag_leave, drag_motion, drop,
    selection};

static void pointer_enter(void *data, struct wl_pointer *p, uint32_t serial, struct wl_surface *s, wl_fixed_t x,
    wl_fixed_t y) {}
static void pointer_leave(void *data, struct wl_pointer *p, uint32_t serial, struct wl_surface *s) {}
static void motion(void *data, struct wl_pointer *p, uint32_t time, wl_fixed_t x, wl_fixed_t y) {}
static void button(void *data, struct wl_pointer *p, uint32_t serial, uint32_t time, uint32_t which, uint32_t state)
{
    if (state && starts_drags) {
        struct wl_data_source *source = wl_data_device_manager_create_data_source(drags);
        wl_data_source_add_listener(source, &source_listener, NULL);
        wl_data_source_offer(source, "text/plain");
        wl_data_source_set_actions(source, WL_DATA_DEVICE_MANAGER_DND_ACTION_COPY);
        wl_data_device_start_drag(device, source, surface, NULL, serial);
        puts("drags");
    }
}
static void axis(void *data, struct wl_pointer *p, uint32_t time, uint32_t which, wl_fixed_t value) {}
static const struct wl_pointer_listener pointer_listener = {pointer_enter, pointer_leave, motion, button, axis};

// ---------------------------------------------------------------------- start

static void capabilities(void *data, struct wl_seat *s, uint32_t has)
{
    static int has_keyboard, has_pointer;
    if ((has & WL_SEAT_CAPABILITY_KEYBOARD) && !has_keyboard++) {
        wl_keyboard_add_listener(wl_seat_get_keyboard(s), &keyboard_listener, NULL);
    }
    if ((has & WL_SEAT_CAPABILITY_POINTER) && !has_pointer++) {
        wl_pointer_add_listener(wl_seat_get_pointer(s), &pointer_listener, NULL);
    }
}
static const struct wl_seat_listener seat_listener = {capabilities};

static void add(void *data, struct wl_registry *r, uint32_t name, const char *interface, uint32_t version)
{
    if (!strcmp(interface, "wl_compositor")) {
        compositor = wl_registry_bind(r, name, &wl_compositor_interface, 4);
    } else if (!strcmp(interface, "wl_shm")) {
        shm = wl_registry_bind(r, name, &wl_shm_interface, 1);
    } else if (!strcmp(interface, "xdg_wm_base")) {
        shell = wl_registry_bind(r, name, &xdg_wm_base_interface, 1);
        xdg_wm_base_add_listener(shell, &shell_listener, NULL);
    } else if (!strcmp(interface, "wl_seat") && !seat) {
        seat = wl_registry_bind(r, name, &wl_seat_interface, 1);
        wl_seat_add_listener(seat, &seat_listener, NULL);
    } else if (!strcmp(interface, "wl_data_device_manager")) {
        drags = wl_registry_bind(r, name, &wl_data_device_manager_interface, 3);
    }
}
static void gone(void *data, struct wl_registry *r, uint32_t name) {}
static const struct wl_registry_listener registry_listener = {add, gone};

int main(int argc, char **argv)
{
    setvbuf(stdout, NULL, _IOLBF, 0);
    struct wl_display *display = wl_display_connect(NULL);
    if (argc < 2 || !display) {
        return 1;
    }
    wl_registry_add_listener(wl_display_get_registry(display), &registry_listener, NULL);
    wl_display_roundtrip(display);
    if (!compositor || !shm || !shell || !seat || !drags) {
        return 1;
    }
    starts_drags = argc > 3;
    device = wl_data_device_manager_get_data_device(drags, seat);
    wl_data_device_add_listener(device, &device_listener, NULL);
    surface = wl_compositor_create_surface(compositor);
    struct xdg_surface *xdg = xdg_wm_base_get_xdg_surface(shell, surface);
    xdg_surface_add_listener(xdg, &xdg_listener, NULL);
    struct xdg_toplevel *top = xdg_surface_get_toplevel(xdg);
    xdg_toplevel_add_listener(top, &top_listener, NULL);
    xdg_toplevel_set_title(top, argv[1]);
    if (argc > 2 && *argv[2]) {
        xdg_toplevel_set_app_id(top, argv[2]);
    }
    wl_surface_commit(surface);
    while (wl_display_dispatch(display) >= 0) {
    }
    return 1;
}
