// Doors of one's own: an object of a property that turns about an upright edge
// when the player comes to it, and back once they are gone. Not a door of the
// game: those are left alone.
//
//   "props": [ { "model": "...", "offset": [2, 0, 0], "heading": 90,
//                "swing": { "hinge": [-0.5, 0], "edge": [0.5, 0],
//                           "angle": 90, "radius": 2, "both": true } } ]
//
// "offset" and "heading" are the closed door. "hinge" is the edge it turns
// about and "edge" the one that moves, in metres from the model's origin, along
// its own axes. "angle" is how far it opens, in degrees against the clock seen
// from above; below 0 the other way. With "both" it opens away from whoever
// comes, and the sign does not matter. "radius" is how near to the middle of
// the closed door one has to be.
#pragma once

#include <array>
#include <optional>
#include <string>
#include <vector>

#include "vmod/json.h"

namespace leaf {

using Vec = std::array<float, 3>;

constexpr float kDegreesPerSecond = 130.0f;
/// It closes this much farther away than it opens, so that it does not flutter.
constexpr float kMargin = 0.6f;

struct Spec {
    std::array<float, 2> hinge{0, 0};
    std::array<float, 2> edge{0, 0};
    float angle = 90;
    float radius = 2;
    bool both = false;

    bool operator==(const Spec&) const = default;
    float width() const;
};

/// Nothing written: nothing in `out`. False, with the reason, for what cannot be used.
bool parse(const vmod::json::Value& value, std::optional<Spec>* out, std::string* problem = nullptr);

struct Pose {
    Vec at{0, 0, 0};
    float heading = 0;  // degrees
};

/// Where the object stands when the closed door (`closed`) is `open` degrees open.
Pose pose(const Pose& closed, const Spec& spec, float open);

/// How far open it should be for a player at `player` (nothing: not known),
/// when so far it was to be `wanted`.
float wanted(const Pose& closed, const Spec& spec, const std::optional<Vec>& player, float wanted);

/// `now` after `seconds` on the way to `target`.
float step(float now, float target, float seconds);

}  // namespace leaf
