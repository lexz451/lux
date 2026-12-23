/*
 * One window as something to capture, for ext-image-copy-capture-v1: Wayfire
 * 0.11 only offers whole screens there. xdg-desktop-portal-wlr shares a single
 * window with it.
 *
 * What is captured: the window alone, with the title bar lux-decoration draws,
 * without its shadow, wherever it is: under other windows, on another
 * workspace, minimized. Its menus and its dialogs are windows of their own and
 * not in it. The picture keeps its size while it's captured: a window that
 * grows is scaled down to fit, one that shrinks has nothing around it. It ends
 * when the window closes.
 */
#pragma once

#include <map>
#include <memory>
#include <string>

#include <wayfire/signal-definitions.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/toplevel-view.hpp>
#include <wayfire/util.hpp>

struct wlr_ext_image_capture_source_v1;

namespace lux
{
class window_source_t;

/** Offers the protocol, and keeps a source for each window captured. */
class window_sources_t
{
  public:
    window_sources_t();
    ~window_sources_t();

  private:
    std::map<wf::view_interface_t*, std::unique_ptr<window_source_t>> sources;
    wf::wl_listener_wrapper on_request;
    wf::signal::connection_t<wf::view_unmapped_signal> on_unmapped;
};

/** Whether it's one of these, not a screen. */
bool is_window_source(const wlr_ext_image_capture_source_v1 *source);

/**
 * What `ext-foreign-toplevel-list` calls a window, or nothing. Wayfire's plugin
 * for that list keeps it to itself, so it's read from the programs that hold the
 * list: empty when none does.
 */
std::string window_identifier(wf::view_interface_t *view);
}
