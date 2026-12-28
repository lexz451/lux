// The Wayland protocol ext-background-effect-v1: programs say where on their surfaces
// what's behind should be blurred. GTK does it by itself for CSS's `backdrop-filter`,
// and Vicinae (Qt) too. The place changes together with the picture, in one commit.
#pragma once

#include <functional>
#include <memory>
#include <optional>

#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/region.hpp>

namespace lux
{
class background_effects_t
{
  public:
    // `on_changed` is called when a surface gets another region, with the old and the
    // new one, in the surface's coordinates.
    using changed_t = std::function<void (wlr_surface*, const wf::region_t&, const wf::region_t&)>;

    background_effects_t(wl_display *display, changed_t on_changed);
    ~background_effects_t();
    background_effects_t(const background_effects_t&) = delete;
    background_effects_t& operator =(const background_effects_t&) = delete;

    // Where a surface wants the blur. Nothing when its program never asked for the
    // protocol: then it isn't known where.
    std::optional<wf::region_t> region_of(wlr_surface *surface) const;

    struct impl_t;

  private:
    std::unique_ptr<impl_t> impl;
};
}
