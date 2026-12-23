/*
 * Who is capturing the screen or a window right now, over any of the protocols
 * Wayfire has for it. Seen here, where the pictures are handed out, so that no
 * program is missed, however it was started. The panel shows it.
 *
 * Two methods in Wayfire's IPC:
 *
 *   lux-capture/watch   replies with the state below, and sends it again at
 *                       every change, with `event`: "lux-capture"
 *   lux-capture/end     {"id": <a program's>}: end what it captures
 *
 *   {"programs": [{"id": 3, "pid": 4711, "name": "wf-recorder",
 *                 "screen": true, "can-end": false}]}
 *
 * `screen` is false for one that captures only windows.
 *
 * A single picture doesn't count: a program is in the list from its second one,
 * or when it has kept a capture open for a while.
 */
#pragma once

#include <map>
#include <memory>
#include <set>
#include <string>

#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/plugins/common/shared-core-data.hpp>
#include <wayfire/plugins/ipc/ipc-method-repository.hpp>
#include <wayfire/util.hpp>

struct wlr_ext_image_copy_capture_session_v1;

namespace lux
{
class capture_watch_t
{
  public:
    capture_watch_t();
    ~capture_watch_t();

  private:
    struct program_t;
    struct hooks_t;

    wf::shared_data::ref_ptr_t<wf::ipc::method_repository_t> ipc;
    std::unique_ptr<hooks_t> hooks;
    std::map<wl_client*, std::unique_ptr<program_t>> programs;
    std::set<wf::ipc::client_interface_t*> watchers;
    /** What the watchers were told last. */
    std::string told;
    int last_id = 0;
    wf::wl_timer<true> timer;
    wf::wl_listener_wrapper on_session;
    wf::signal::connection_t<wf::ipc::client_disconnected_signal> on_watcher_gone;

    void add_client(wl_client *client);
    void session_started(wlr_ext_image_copy_capture_session_v1 *session);
    void picture_asked(program_t& program, bool in_session);
    void update();
    wf::json_t state();
};
}
