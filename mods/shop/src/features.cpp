#include "features.h"

#include <cmath>

namespace shop::features {

using vmod::json::Value;

namespace {

void warn(std::vector<std::string>* warnings, const std::string& key, const std::string& what) {
    if (warnings) warnings->push_back("\"" + key + "\": " + what);
}

bool switch_of(const Value& settings, const std::string& key, std::vector<std::string>* warnings) {
    const Value& value = settings[key];
    if (value.is_null()) return false;
    if (value.is_bool()) return value.b;
    if (value.is_object() && value["on"].is_bool()) return value["on"].b;
    warn(warnings, key, "neither true nor false; it stays off");
    return false;
}

}  // namespace

Features read(const Value& settings, std::vector<std::string>* warnings) {
    Features f;
    f.prop_streaming = switch_of(settings, "prop_streaming", warnings);
    f.transitions = switch_of(settings, "interior_transitions", warnings);
    f.leaves = switch_of(settings, "door_leaves", warnings);
    f.live_reload = switch_of(settings, "package_live_reload", warnings);
    f.updates = switch_of(settings, "package_updates", warnings);

    const Value& streaming = settings["prop_streaming"];
    const auto number = [&](const char* key, double fallback) {
        const Value& value = streaming[key];
        if (value.is_null()) return fallback;
        if (value.is_number() && std::isfinite(value.as_num()) && value.as_num() > 0 && value.as_num() < 1e6) return value.as_num();
        warn(warnings, "prop_streaming", std::string("\"") + key + "\" is not a usable number");
        return fallback;
    };
    f.streaming.by_distance = f.prop_streaming;
    f.streaming.make_within = static_cast<float>(number("make_within", f.streaming.make_within));
    f.streaming.remove_beyond = static_cast<float>(number("remove_beyond", f.streaming.remove_beyond));
    f.streaming.max_live = static_cast<size_t>(number("max_live", static_cast<double>(f.streaming.max_live)));
    f.streaming = f.streaming.sane();
    return f;
}

void apply(const Features& f, caps::Table& table) {
    const auto off = [&](bool on, const char* capability, const char* key) {
        if (!on) table.turn_off(capability, std::string("switched off in shop.json (\"") + key + "\")");
    };
    off(f.prop_streaming, "world.prop_streaming", "prop_streaming");
    off(f.transitions, "interior.transition", "interior_transitions");
    off(f.leaves, "door.leaf", "door_leaves");
    off(f.live_reload, "package.live_reload", "package_live_reload");
    off(f.updates, "package.update", "package_updates");
}

}  // namespace shop::features
