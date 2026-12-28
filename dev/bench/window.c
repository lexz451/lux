// A window for dev/bench.sh with bright stripes, which move or stay.
//
//   window WIDTH HEIGHT moving|still
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES2/gl2.h>
#include <wayland-client.h>
#include <wayland-egl.h>

#include "xdg-shell.h"

#define SCALE 2
#define STRIPES 8

static struct wl_compositor *compositor;
static struct xdg_wm_base *shell;
static int configured;

static void ping(void *data, struct xdg_wm_base *base, uint32_t serial)
{
    xdg_wm_base_pong(base, serial);
}

static const struct xdg_wm_base_listener shell_listener = {ping};

static void add(void *data, struct wl_registry *registry, uint32_t name, const char *interface, uint32_t version)
{
    if (strcmp(interface, "wl_compositor") == 0) {
        compositor = wl_registry_bind(registry, name, &wl_compositor_interface, 4);
    } else if (strcmp(interface, "xdg_wm_base") == 0) {
        shell = wl_registry_bind(registry, name, &xdg_wm_base_interface, 1);
        xdg_wm_base_add_listener(shell, &shell_listener, NULL);
    }
}

static void gone(void *data, struct wl_registry *registry, uint32_t name) {}
static const struct wl_registry_listener registry_listener = {add, gone};

static void configure(void *data, struct xdg_surface *surface, uint32_t serial)
{
    xdg_surface_ack_configure(surface, serial);
    configured = 1;
}

static const struct xdg_surface_listener surface_listener = {configure};

static void resize(void *data, struct xdg_toplevel *window, int32_t width, int32_t height, struct wl_array *states) {}
static void closed(void *data, struct xdg_toplevel *window) { exit(0); }
static const struct xdg_toplevel_listener window_listener = {resize, closed};

static double seconds(void)
{
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return now.tv_sec + now.tv_nsec / 1e9;
}

static void draw(int width, int height, double time)
{
    glDisable(GL_SCISSOR_TEST);
    glClearColor(1, 1, 1, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    glEnable(GL_SCISSOR_TEST);
    for (int i = 0; i < STRIPES; i++) {
        glScissor((int)(time * 300 + i * width / STRIPES) % width, 0, width / STRIPES / 2, height);
        glClearColor(i / (float)STRIPES, 0.9f - i / 9.0f, 0.5f, 1);
        glClear(GL_COLOR_BUFFER_BIT);
    }
}

int main(int argc, char **argv)
{
    if (argc != 4) {
        fprintf(stderr, "usage: window WIDTH HEIGHT moving|still\n");
        return 2;
    }

    int width = atoi(argv[1]), height = atoi(argv[2]);
    int moving = strcmp(argv[3], "moving") == 0;

    struct wl_display *display = wl_display_connect(NULL);
    if (!display) {
        return 1;
    }

    wl_registry_add_listener(wl_display_get_registry(display), &registry_listener, NULL);
    wl_display_roundtrip(display);
    struct wl_surface *surface = wl_compositor_create_surface(compositor);
    wl_surface_set_buffer_scale(surface, SCALE);
    struct wl_region *all = wl_compositor_create_region(compositor);
    wl_region_add(all, 0, 0, width, height);
    wl_surface_set_opaque_region(surface, all);

    struct xdg_surface *xdg = xdg_wm_base_get_xdg_surface(shell, surface);
    xdg_surface_add_listener(xdg, &surface_listener, NULL);
    struct xdg_toplevel *window = xdg_surface_get_toplevel(xdg);
    xdg_toplevel_add_listener(window, &window_listener, NULL);
    xdg_toplevel_set_app_id(window, "bench-window");
    wl_surface_commit(surface);
    while (!configured) {
        wl_display_dispatch(display);
    }

    EGLDisplay egl = eglGetPlatformDisplay(EGL_PLATFORM_WAYLAND_KHR, display, NULL);
    eglInitialize(egl, NULL, NULL);
    eglBindAPI(EGL_OPENGL_ES_API);
    EGLint count, wanted[] = {EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8,
        EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT, EGL_NONE};
    EGLConfig config;
    if (!eglChooseConfig(egl, wanted, &config, 1, &count) || count < 1) {
        fprintf(stderr, "window: no EGL config\n");
        return 1;
    }

    EGLint version[] = {EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE};
    EGLContext context = eglCreateContext(egl, config, EGL_NO_CONTEXT, version);
    struct wl_egl_window *buffer = wl_egl_window_create(surface, width * SCALE, height * SCALE);
    EGLSurface target = eglCreateWindowSurface(egl, config, (EGLNativeWindowType)buffer, NULL);
    eglMakeCurrent(egl, target, target, context);

    double start = seconds();
    do {
        draw(width * SCALE, height * SCALE, moving ? seconds() - start : 0);
        eglSwapBuffers(egl, target);
    } while (moving);

    while (wl_display_dispatch(display) != -1) {
    }

    return 0;
}
