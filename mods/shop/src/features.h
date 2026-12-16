// The switches of shop.json for what this version can do and no session of the
// game has shown to work yet. Each has a capability (capabilities.h), and a
// switch that is off makes that capability unusable in this run, so that
// packages, the report and the editor all see the same.
//
//   "prop_streaming":       { "on": true, "make_within": 120, "remove_beyond": 160, "max_live": 256 }
//   "interior_transitions": true
//   "package_live_reload":  true
//   "package_updates":      true
//   "brake_meter":          false
//
// Each may be written as true, false or an object with "on". A switch that is
// missing is OFF: the mod then does what earlier versions did, which was seen
// to work in the game.
#pragma once

#include <string>
#include <vector>

#include "capabilities.h"
#include "stream.h"
#include "vmod/json.h"

namespace shop::features {

struct Features {
    bool prop_streaming = false;
    stream::Limits streaming;  // `by_distance` follows the switch
    bool transitions = false;
    bool live_reload = false;
    bool updates = false;
    bool brake_meter = false;  // only reads and logs: it has no capability (live.h)
};

/// `settings` is the whole of shop.json. One line in `warnings` for each value
/// that was not usable; the switch is then off.
Features read(const vmod::json::Value& settings, std::vector<std::string>* warnings = nullptr);

/// Makes the capabilities of the switches that are off unusable.
void apply(const Features& features, caps::Table& table);

}  // namespace shop::features
