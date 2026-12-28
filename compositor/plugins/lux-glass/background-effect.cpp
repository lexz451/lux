#include "background-effect.hpp"

#include <map>

#include "ext-background-effect-v1-protocol.h"

namespace lux
{
namespace
{
struct region_state_t
{
    pixman_region32_t region;
};

void init_state(void *state)
{
    pixman_region32_init(&static_cast<region_state_t*>(state)->region);
}

void finish_state(void *state)
{
    pixman_region32_fini(&static_cast<region_state_t*>(state)->region);
}

// A region stays set until it's changed, so the pending one is copied, not moved.
void move_state(void *to, void *from)
{
    pixman_region32_copy(&static_cast<region_state_t*>(to)->region,
        &static_cast<region_state_t*>(from)->region);
}

struct surface_t
{
    background_effects_t::impl_t *owner;
    wlr_surface *surface;
    // The program's object. It may be gone while the surface is still there.
    wl_resource *resource = nullptr;

    // First, so that wlroots' pointer to it is one to `synced_t`.
    struct synced_t
    {
        wlr_surface_synced base;
        surface_t *self;
    } synced;
    region_state_t pending, current;
    wf::region_t last;

    struct listener_t
    {
        wl_listener base;
        surface_t *self;
    } on_destroy;

    surface_t(background_effects_t::impl_t *owner, wlr_surface *surface);
    ~surface_t();
    void committed();
};

void committed(wlr_surface_synced *synced)
{
    reinterpret_cast<surface_t::synced_t*>(synced)->self->committed();
}

const wlr_surface_synced_impl synced_impl = {
    .state_size   = sizeof(region_state_t),
    .init_state   = init_state,
    .finish_state = finish_state,
    .move_state   = move_state,
    .commit = committed,
};
}

struct background_effects_t::impl_t
{
    changed_t on_changed;
    wl_global *global = nullptr;
    std::map<wlr_surface*, std::unique_ptr<surface_t>> surfaces;
    wl_list managers;
};

namespace
{
surface_t::surface_t(background_effects_t::impl_t *owner, wlr_surface *surface) :
    owner(owner), surface(surface)
{
    synced.self = this;
    wlr_surface_synced_init(&synced.base, surface, &synced_impl, &pending, &current);
    on_destroy.self = this;
    on_destroy.base.notify = [] (wl_listener *listener, void*)
    {
        auto self = reinterpret_cast<listener_t*>(listener)->self;
        self->owner->surfaces.erase(self->surface);
    };
    wl_signal_add(&surface->events.destroy, &on_destroy.base);
}

surface_t::~surface_t()
{
    if (resource)
    {
        wl_resource_set_user_data(resource, nullptr);
    }

    wl_list_remove(&on_destroy.base.link);
    wlr_surface_synced_finish(&synced.base);
}

void surface_t::committed()
{
    wf::region_t now{&current.region};
    if (pixman_region32_equal(now.to_pixman(), last.to_pixman()))
    {
        return;
    }

    auto before = last;
    last = now;
    owner->on_changed(surface, before, now);
}

void destroy_resource(wl_client*, wl_resource *resource)
{
    wl_resource_destroy(resource);
}

void set_blur_region(wl_client*, wl_resource *resource, wl_resource *region)
{
    auto self = static_cast<surface_t*>(wl_resource_get_user_data(resource));
    if (!self)
    {
        // The surface is gone, which the protocol calls an error, or the plugin is, which
        // the program can't know. An error would end the program, so neither is one.
        return;
    }

    if (region)
    {
        pixman_region32_copy(&self->pending.region, wlr_region_from_resource(region));
    } else
    {
        pixman_region32_clear(&self->pending.region);
    }
}

const struct ext_background_effect_surface_v1_interface surface_impl = {
    .destroy = destroy_resource,
    .set_blur_region = set_blur_region,
};

void get_background_effect(wl_client *client, wl_resource *manager, uint32_t id, wl_resource *on)
{
    auto owner   = static_cast<background_effects_t::impl_t*>(wl_resource_get_user_data(manager));
    auto surface = wlr_surface_from_resource(on);
    if (owner && owner->surfaces.count(surface) && owner->surfaces[surface]->resource)
    {
        wl_resource_post_error(manager, EXT_BACKGROUND_EFFECT_MANAGER_V1_ERROR_BACKGROUND_EFFECT_EXISTS,
            "the surface has a background effect object");
        return;
    }

    auto resource = wl_resource_create(client, &ext_background_effect_surface_v1_interface,
        wl_resource_get_version(manager), id);
    if (!resource)
    {
        wl_client_post_no_memory(client);
        return;
    }

    surface_t *state = nullptr;
    if (owner)
    {
        auto& entry = owner->surfaces[surface];
        if (!entry)
        {
            entry = std::make_unique<surface_t>(owner, surface);
        }

        state = entry.get();
        state->resource = resource;
    }

    wl_resource_set_implementation(resource, &surface_impl, state, [] (wl_resource *resource)
    {
        // The surface keeps its (now empty) region: it's one that said where.
        if (auto self = static_cast<surface_t*>(wl_resource_get_user_data(resource)))
        {
            pixman_region32_clear(&self->pending.region);
            self->resource = nullptr;
        }
    });
}

const struct ext_background_effect_manager_v1_interface manager_impl = {
    .destroy = destroy_resource,
    .get_background_effect = get_background_effect,
};

void bind(wl_client *client, void *data, uint32_t version, uint32_t id)
{
    auto resource = wl_resource_create(client, &ext_background_effect_manager_v1_interface, version, id);
    if (!resource)
    {
        wl_client_post_no_memory(client);
        return;
    }

    auto owner = static_cast<background_effects_t::impl_t*>(data);
    wl_resource_set_implementation(resource, &manager_impl, owner, [] (wl_resource *resource)
    {
        wl_list_remove(wl_resource_get_link(resource));
    });
    if (owner)
    {
        wl_list_insert(&owner->managers, wl_resource_get_link(resource));
    } else
    {
        wl_list_init(wl_resource_get_link(resource));
    }

    ext_background_effect_manager_v1_send_capabilities(resource,
        owner ? EXT_BACKGROUND_EFFECT_MANAGER_V1_CAPABILITY_BLUR : 0);
}
}

background_effects_t::background_effects_t(wl_display *display, changed_t on_changed) :
    impl(std::make_unique<impl_t>())
{
    impl->on_changed = std::move(on_changed);
    wl_list_init(&impl->managers);
    impl->global = wl_global_create(display, &ext_background_effect_manager_v1_interface, 1, impl.get(), bind);
}

// Programs keep their objects, which do nothing from here on. That needs this code to stay
// in memory after the plugin is unloaded (`nodelete` in meson.build). The global is only
// taken off the list: a program may be about to use it.
background_effects_t::~background_effects_t()
{
    if (impl->global)
    {
        wl_global_set_user_data(impl->global, nullptr);
        wl_global_remove(impl->global);
    }

    wl_resource *manager, *next;
    wl_resource_for_each_safe(manager, next, &impl->managers)
    {
        ext_background_effect_manager_v1_send_capabilities(manager, 0);
        wl_resource_set_user_data(manager, nullptr);
        wl_list_remove(wl_resource_get_link(manager));
        wl_list_init(wl_resource_get_link(manager));
    }

    impl->surfaces.clear();
}

std::optional<wf::region_t> background_effects_t::region_of(wlr_surface *surface) const
{
    auto found = impl->surfaces.find(surface);
    if (found == impl->surfaces.end())
    {
        return {};
    }

    return found->second->last;
}
}
