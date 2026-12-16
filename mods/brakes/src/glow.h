// Discs that are hot enough glow: the light they give, for the game to draw at
// the wheel (dllmain.cpp). What a disc looks like inside the wheel is the game's
// own model; the light is ours. No game in here.
#pragma once

#include <optional>

namespace glow {

struct Light {
    int r = 0, g = 0, b = 0;
    float strength = 0;  // 0 to 1
};
/// Nothing below the temperature at which iron can be seen to glow.
std::optional<Light> of(double celsius);

}  // namespace glow
