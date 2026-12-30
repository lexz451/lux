// A Wayfire plugin for dev/bench.sh only: how long each frame takes, on the GPU and to
// put together, and how much of the screen it draws again. `bench/read` in Wayfire's IPC
// replies the medians since the last call, `bench/key` how long after the last key the
// first and the last frame were that changed anything, `bench/changes` when each such frame was.
#include <algorithm>
#include <chrono>
#include <deque>
#include <vector>

#include <wayfire/core.hpp>
#include <wayfire/opengl.hpp>
#include <wayfire/output-layout.hpp>
#include <wayfire/output.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/plugins/common/shared-core-data.hpp>
#include <wayfire/plugins/ipc/ipc-method-repository.hpp>
#include <wayfire/render-manager.hpp>
#include <wayfire/signal-definitions.hpp>

// After Wayfire's, which has the types it needs.
#include <EGL/egl.h>
#include <GLES2/gl2ext.h>

namespace
{
class bench_frame_times_t : public wf::plugin_interface_t
{
    using clock = std::chrono::steady_clock;
    struct query_t
    {
        GLuint start = 0, end = 0;
    };

    wf::shared_data::ref_ptr_t<wf::ipc::method_repository_t> ipc;
    wf::output_t *output = nullptr;
    PFNGLGENQUERIESEXTPROC gen_queries;
    PFNGLDELETEQUERIESEXTPROC delete_queries;
    PFNGLQUERYCOUNTEREXTPROC query_counter;
    PFNGLGETQUERYOBJECTUIVEXTPROC get_uint;
    PFNGLGETQUERYOBJECTUI64VEXTPROC get_uint64;

    query_t now;
    std::deque<query_t> waiting;
    clock::time_point started;
    std::vector<double> gpu, cpu;
    double pixels = 0;
    clock::time_point key;
    double first_after_key = -1, last_after_key = -1;
    // When each frame that changed anything was done, since `bench/changes` was asked last.
    clock::time_point asked = clock::now();
    std::vector<double> changes;

    wf::signal::connection_t<wf::input_event_signal<wlr_keyboard_key_event>> on_key = [=] (auto)
    {
        key = clock::now();
        first_after_key = last_after_key = -1;
    };

    wf::effect_hook_t on_start = [=]
    {
        started = clock::now();
        wf::gles::run_in_context([&]
        {
            if (now.start)
            {
                delete_queries(2, &now.start);
            }

            gen_queries(2, &now.start);
            query_counter(now.start, GL_TIMESTAMP_EXT);
        });
    };

    wf::effect_hook_t on_done = [=]
    {
        cpu.push_back(std::chrono::duration<double, std::milli>(clock::now() - started).count());
        if (!output->render->get_swap_damage().empty())
        {
            last_after_key = std::chrono::duration<double, std::milli>(clock::now() - key).count();
            changes.push_back(std::chrono::duration<double, std::milli>(clock::now() - asked).count());
            if (first_after_key < 0)
            {
                first_after_key = last_after_key;
            }
        }

        for (const auto& box : output->render->get_swap_damage())
        {
            pixels += 1.0 * (box.x2 - box.x1) * (box.y2 - box.y1);
        }

        wf::gles::run_in_context([&]
        {
            query_counter(now.end, GL_TIMESTAMP_EXT);
            waiting.push_back(now);
            now = {};
            collect();
        });
    };

    void collect()
    {
        while (!waiting.empty())
        {
            GLuint ready = 0;
            get_uint(waiting.front().end, GL_QUERY_RESULT_AVAILABLE_EXT, &ready);
            if (!ready)
            {
                return;
            }

            GLuint64 from = 0, to = 0;
            get_uint64(waiting.front().start, GL_QUERY_RESULT_EXT, &from);
            get_uint64(waiting.front().end, GL_QUERY_RESULT_EXT, &to);
            gpu.push_back((to - from) / 1e6);
            delete_queries(2, &waiting.front().start);
            waiting.pop_front();
        }
    }

    static double median(std::vector<double> values)
    {
        std::sort(values.begin(), values.end());
        return values.empty() ? 0.0 : values[values.size() / 2];
    }

    wf::json_t read()
    {
        wf::json_t reply;
        wf::gles::run_in_context([&]
        {
            collect();
            reply["renderer"] = std::string((const char*)glGetString(GL_RENDERER));
        });
        reply["frames"] = (int)cpu.size();
        reply["gpu"]    = median(gpu);
        reply["cpu"]    = median(cpu);
        reply["megapixels"] = cpu.empty() ? 0.0 : pixels / cpu.size() / 1e6;
        gpu.clear();
        cpu.clear();
        pixels = 0;
        return reply;
    }

    template<class T>
    static void load(T& function, const char *name)
    {
        function = reinterpret_cast<T>(eglGetProcAddress(name));
    }

  public:
    void init() override
    {
        if (!wf::get_core().is_gles2())
        {
            return;
        }

        load(gen_queries, "glGenQueriesEXT");
        load(delete_queries, "glDeleteQueriesEXT");
        load(query_counter, "glQueryCounterEXT");
        load(get_uint, "glGetQueryObjectuivEXT");
        load(get_uint64, "glGetQueryObjectui64vEXT");
        output = wf::get_core().output_layout->get_outputs().front();
        output->render->add_effect(&on_start, wf::OUTPUT_EFFECT_PRE);
        output->render->add_effect(&on_done, wf::OUTPUT_EFFECT_PASS_DONE);
        ipc->register_method("bench/read", [=] (wf::json_t) { return read(); });
        ipc->register_method("bench/key", [=] (wf::json_t)
        {
            wf::json_t reply;
            reply["first"] = first_after_key;
            reply["last"]  = last_after_key;
            return reply;
        });
        ipc->register_method("bench/changes", [=] (wf::json_t)
        {
            wf::json_t reply, times = wf::json_t::array();
            for (double time : changes)
            {
                times.append(time);
            }

            reply["times"] = times;
            changes.clear();
            asked = clock::now();
            return reply;
        });
        wf::get_core().connect(&on_key);
    }

    void fini() override
    {
        if (output)
        {
            ipc->unregister_method("bench/read");
            ipc->unregister_method("bench/key");
            ipc->unregister_method("bench/changes");
            output->render->rem_effect(&on_start);
            output->render->rem_effect(&on_done);
        }
    }
};
}

DECLARE_WAYFIRE_PLUGIN(bench_frame_times_t);
