// Locks the screens of dev/bench.sh's session in black, for dev/bench/switcher.py. Says
// "locked", and unlocks at the first line on stdin. No password: only for tests.
#define _GNU_SOURCE
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

#include <wayland-client.h>

#include "ext-session-lock-v1.h"

static struct wl_compositor *compositor;
static struct wl_shm *shm;
static struct wl_output *outputs[8];
static int output_count, is_locked;
static struct ext_session_lock_manager_v1 *manager;

static void add(void *data, struct wl_registry *registry, uint32_t name, const char *interface, uint32_t version)
{
    if (!strcmp(interface, "wl_compositor")) {
        compositor = wl_registry_bind(registry, name, &wl_compositor_interface, 4);
    } else if (!strcmp(interface, "wl_shm")) {
        shm = wl_registry_bind(registry, name, &wl_shm_interface, 1);
    } else if (!strcmp(interface, "wl_output") && output_count < 8) {
        outputs[output_count++] = wl_registry_bind(registry, name, &wl_output_interface, 1);
    } else if (!strcmp(interface, "ext_session_lock_manager_v1")) {
        manager = wl_registry_bind(registry, name, &ext_session_lock_manager_v1_interface, 1);
    }
}

static void gone(void *data, struct wl_registry *registry, uint32_t name) {}
static const struct wl_registry_listener registry_listener = {add, gone};

static void locked(void *data, struct ext_session_lock_v1 *lock) { is_locked = 1; }
static void finished(void *data, struct ext_session_lock_v1 *lock)
{
    puts("refused");
    exit(1);
}
static const struct ext_session_lock_v1_listener lock_listener = {locked, finished};

static void configure(void *data, struct ext_session_lock_surface_v1 *lock_surface, uint32_t serial,
    uint32_t width, uint32_t height)
{
    struct wl_surface *surface = data;
    const int size = width * height * 4;
    int fd = memfd_create("locker", MFD_CLOEXEC);
    if (fd < 0 || ftruncate(fd, size) < 0) {
        exit(1);
    }
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, size);
    struct wl_buffer *buffer = wl_shm_pool_create_buffer(pool, 0, width, height, width * 4, WL_SHM_FORMAT_XRGB8888);
    wl_shm_pool_destroy(pool);
    close(fd);
    ext_session_lock_surface_v1_ack_configure(lock_surface, serial);
    wl_surface_attach(surface, buffer, 0, 0);
    wl_surface_damage_buffer(surface, 0, 0, width, height);
    wl_surface_commit(surface);
}
static const struct ext_session_lock_surface_v1_listener surface_listener = {configure};

int main(void)
{
    struct wl_display *display = wl_display_connect(NULL);
    if (!display) {
        return 1;
    }
    wl_registry_add_listener(wl_display_get_registry(display), &registry_listener, NULL);
    wl_display_roundtrip(display);
    if (!manager || !compositor || !shm) {
        return 1;
    }
    struct ext_session_lock_v1 *lock = ext_session_lock_manager_v1_lock(manager);
    ext_session_lock_v1_add_listener(lock, &lock_listener, NULL);
    for (int i = 0; i < output_count; i++) {
        struct wl_surface *surface = wl_compositor_create_surface(compositor);
        ext_session_lock_surface_v1_add_listener(
            ext_session_lock_v1_get_lock_surface(lock, surface, outputs[i]), &surface_listener, surface);
    }
    while (!is_locked) {
        if (wl_display_dispatch(display) < 0) {
            return 1;
        }
    }
    puts("locked");
    fflush(stdout);
    struct pollfd fds[] = {{.fd = 0, .events = POLLIN}, {.fd = wl_display_get_fd(display), .events = POLLIN}};
    for (;;) {
        wl_display_flush(display);
        poll(fds, 2, -1);
        if (fds[0].revents) {
            break;
        }
        if (wl_display_dispatch(display) < 0) {
            return 1;
        }
    }
    ext_session_lock_v1_unlock_and_destroy(lock);
    wl_display_roundtrip(display);
    return 0;
}
