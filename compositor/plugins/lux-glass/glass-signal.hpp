// How another plugin gets the glass behind something it draws itself: it emits this on
// Wayfire's core, and puts what it draws into `node`. Without lux-glass, or when that can't
// draw, there is none.
#pragma once

#include <wayfire/geometry.hpp>
#include <wayfire/scene.hpp>

namespace lux
{
struct glass_request_signal
{
    // Where the glass is, in the coordinates of the node's parent, and its corners.
    wf::geometry_t place;
    double radius = 0;

    wf::scene::floating_inner_ptr node = nullptr;
};
}
