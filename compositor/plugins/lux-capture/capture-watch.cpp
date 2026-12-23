#include "capture-watch.hpp"
#include "window-source.hpp"

#include <algorithm>
#include <cstring>
#include <fstream>
#include <list>

#include <wayfire/core.hpp>
#include <wayfire/plugins/ipc/ipc-helpers.hpp>

extern "C"
{
#include <wlr/types/wlr_ext_image_copy_capture_v1.h>
}

namespace lux
{
/** Milliseconds from the first picture to one that isn't part of the same screenshot: a
 * program takes those of all screens at once. */
static constexpr int64_t AGAIN = 100;
/** A capture that's open this long counts, even without a second picture. */
static constexpr int64_t OPEN = 3000;
/** Pictures asked for one by one have ended when none comes for this long. */
static constexpr int64_t ENDED = 3000;

/** A wl_listener that calls a function. Unlike Wayfire's wrapper, it can be given to the
 * functions of libwayland that take a listener. */
struct listener_t
{
    wl_listener listener;
    std::function<void(void*)> call;

    listener_t(std::function<void(void*)> call) : call(call)
    {
        listener.notify = [] (wl_listener *listener, void *data)
        {
            // It may remove itself.
            auto call = reinterpret_cast<listener_t*>(listener)->call;
            call(data);
        };
        wl_list_init(&listener.link);
    }

    listener_t(const listener_t&) = delete;
    listener_t& operator =(const listener_t&) = delete;

    ~listener_t()
    {
        wl_list_remove(&listener.link);
    }
};

struct capture_watch_t::program_t
{
    int id;
    pid_t pid;
    std::string name;

    struct session_t
    {
        wlr_ext_image_copy_capture_session_v1 *session;
        int64_t since;
        bool window;
        std::unique_ptr<listener_t> destroyed;
    };

    /** Of ext-image-copy-capture, the protocol with sessions. */
    std::list<session_t> sessions;
    int sessions_ever = 0, session_pictures = 0;

    /** Of the older ones, which ask for every picture by itself. */
    std::map<wl_resource*, std::unique_ptr<listener_t>> pictures;
    int64_t last_picture = 0;

    int64_t first_picture = 0;
    bool again = false;

    std::unique_ptr<listener_t> resource_created, destroyed;

    bool is_capturing(int64_t now) const
    {
        bool open = std::any_of(sessions.begin(), sessions.end(),
            [=] (auto& session) { return now - session.since >= OPEN; });
        bool asking = !pictures.empty() || (last_picture && (now - last_picture < ENDED));
        return open || (again && (!sessions.empty() || asking));
    }

    /** Not only windows. The older protocols have only screens. */
    bool sees_screen() const
    {
        return sessions.empty() || !pictures.empty() ||
               std::any_of(sessions.begin(), sessions.end(),
            [] (auto& session) { return !session.window; });
    }

    bool is_idle(int64_t now) const
    {
        return sessions.empty() && pictures.empty() && (now - last_picture >= ENDED);
    }
};

struct capture_watch_t::hooks_t
{
    std::unique_ptr<listener_t> client_created;
};

static std::string name_of(pid_t pid)
{
    std::string name;
    std::getline(std::ifstream("/proc/" + std::to_string(pid) + "/comm"), name);
    return name;
}

capture_watch_t::capture_watch_t()
{
    auto display = wf::get_core().display;
    hooks = std::make_unique<hooks_t>();
    hooks->client_created = std::make_unique<listener_t>([=] (void *data)
    {
        add_client(static_cast<wl_client*>(data));
    });
    wl_display_add_client_created_listener(display, &hooks->client_created->listener);
    wl_client *client;
    wl_client_for_each(client, wl_display_get_client_list(display))
    {
        add_client(client);
    }

    on_session.set_callback([=] (void *data)
    {
        session_started(static_cast<wlr_ext_image_copy_capture_session_v1*>(data));
    });
    on_session.connect(&wf::get_core().protocols.image_copy_capture->events.new_session);

    ipc->register_method("lux-capture/watch",
        [=] (wf::json_t, wf::ipc::client_interface_t *client) -> wf::json_t
    {
        if (client)
        {
            watchers.insert(client);
        }

        return state();
    });
    ipc->register_method("lux-capture/end", [=] (wf::json_t data) -> wf::json_t
    {
        int id = wf::ipc::json_get_int64(data, "id");
        for (auto& [_, program] : programs)
        {
            if (program->id != id)
            {
                continue;
            }

            // Each one is taken from the list as it ends.
            while (!program->sessions.empty())
            {
                // As when what it captures goes away: the program is told that it's over,
                // and gets no more pictures.
                auto session  = program->sessions.front().session;
                auto listener = &session->WLR_PRIVATE.source_destroy;
                listener->notify(listener, nullptr);
            }

            return wf::ipc::json_ok();
        }

        return wf::ipc::json_error("no such program");
    });
    on_watcher_gone = [=] (wf::ipc::client_disconnected_signal *ev) { watchers.erase(ev->client); };
    ipc->connect(&on_watcher_gone);
}

capture_watch_t::~capture_watch_t()
{
    ipc->unregister_method("lux-capture/watch");
    ipc->unregister_method("lux-capture/end");
}

void capture_watch_t::add_client(wl_client *client)
{
    auto program = std::make_unique<program_t>();
    auto raw     = program.get();
    program->id  = ++last_id;
    wl_client_get_credentials(client, &program->pid, nullptr, nullptr);

    program->resource_created = std::make_unique<listener_t>([=] (void *data)
    {
        auto resource = static_cast<wl_resource*>(data);
        auto type     = wl_resource_get_class(resource);
        if (!strcmp(type, "ext_image_copy_capture_frame_v1"))
        {
            ++raw->session_pictures;
            picture_asked(*raw, true);
        } else if (!strcmp(type, "zwlr_screencopy_frame_v1") ||
                   !strcmp(type, "zwlr_export_dmabuf_frame_v1"))
        {
            auto done = std::make_unique<listener_t>([=] (void*)
            {
                raw->last_picture = wf::get_current_time();
                raw->pictures.erase(resource);
            });
            wl_resource_add_destroy_listener(resource, &done->listener);
            raw->pictures[resource] = std::move(done);
            picture_asked(*raw, false);
        }
    });
    wl_client_add_resource_created_listener(client, &program->resource_created->listener);

    // The late one: its resources are gone by then.
    program->destroyed = std::make_unique<listener_t>([=] (void*)
    {
        programs.erase(client);
        update();
    });
    wl_client_add_destroy_late_listener(client, &program->destroyed->listener);
    programs[client] = std::move(program);
}

void capture_watch_t::session_started(wlr_ext_image_copy_capture_session_v1 *session)
{
    auto it = programs.find(wl_resource_get_client(session->resource));
    if (it == programs.end())
    {
        return;
    }

    auto program = it->second.get();
    program->sessions.emplace_back();
    auto entry = std::prev(program->sessions.end());
    entry->session = session;
    entry->since   = wf::get_current_time();
    entry->window  = session->source && is_window_source(session->source);
    entry->destroyed = std::make_unique<listener_t>([=] (void*)
    {
        program->sessions.erase(entry);
        update();
    });
    wl_signal_add(&session->events.destroy, &entry->destroyed->listener);
    ++program->sessions_ever;
    update();
}

void capture_watch_t::picture_asked(program_t& program, bool in_session)
{
    auto now = wf::get_current_time();
    if (!program.first_picture)
    {
        program.first_picture = now;
    }

    if (!in_session)
    {
        program.last_picture = now;
    }

    if (!program.again)
    {
        // More pictures than captures: it doesn't stop after one.
        program.again = (now - program.first_picture >= AGAIN) ||
            (in_session && (program.session_pictures > program.sessions_ever));
        update();
    }
}

/** Tell the watchers if something has changed, and look again later while there's
 * something to wait for. */
void capture_watch_t::update()
{
    auto message = state();
    auto text    = message.serialize();
    if (text != told)
    {
        told = text;
        message["event"] = "lux-capture";
        for (auto watcher : watchers)
        {
            watcher->send_json(message);
        }
    }

    auto is_busy = [=] ()
    {
        auto now = wf::get_current_time();
        return std::any_of(programs.begin(), programs.end(),
            [=] (auto& entry) { return !entry.second->is_idle(now); });
    };
    if (!timer.is_connected() && is_busy())
    {
        timer.set_timeout(500, [=] ()
        {
            update();
            return is_busy();
        });
    }
}

wf::json_t capture_watch_t::state()
{
    auto now = wf::get_current_time();
    wf::json_t reply;
    reply["programs"] = wf::json_t::array();
    for (auto& [_, program] : programs)
    {
        if (program->is_capturing(now))
        {
            if (program->name.empty())
            {
                program->name = name_of(program->pid);
            }

            wf::json_t entry;
            entry["id"]   = program->id;
            entry["pid"]  = (int)program->pid;
            entry["name"] = program->name;
            entry["screen"] = program->sees_screen();
            // The older protocols can't tell a program to stop, and it would ask on.
            entry["can-end"] = !program->sessions.empty() && program->pictures.empty();
            reply["programs"].append(entry);
        }
    }

    return reply;
}
}
