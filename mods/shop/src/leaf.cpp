#include "leaf.h"

#include <algorithm>
#include <cmath>

namespace leaf {

using vmod::json::Value;

namespace {

constexpr float kPi = 3.14159265358979f;
/// A player this much higher or lower than the door's origin is on another floor.
constexpr float kStorey = 2.2f;

std::array<float, 2> turned(const std::array<float, 2>& v, float degrees) {
    const float a = degrees * kPi / 180.0f, s = std::sin(a), c = std::cos(a);
    return {v[0] * c - v[1] * s, v[0] * s + v[1] * c};
}

bool point(const Value& value, std::array<float, 2>* out) {
    if (!value.is_array() || value.a.size() != 2) return false;
    for (size_t k = 0; k < 2; ++k) {
        const Value& part = value.a[k];
        if (!part.is_number() || !std::isfinite(part.as_num()) || std::fabs(part.as_num()) > 20.0) return false;
        (*out)[k] = static_cast<float>(part.as_num());
    }
    return true;
}

/// Missing: as it is.
bool number(const Value& value, double low, double high, float* out) {
    if (value.is_null()) return true;
    if (!value.is_number() || !(value.as_num() >= low && value.as_num() <= high)) return false;
    *out = static_cast<float>(value.as_num());
    return true;
}

}  // namespace

float Spec::width() const { return std::hypot(edge[0] - hinge[0], edge[1] - hinge[1]); }

bool parse(const Value& value, std::optional<Spec>* out, std::string* problem) {
    const auto fail = [&](const char* why) {
        if (problem) *problem = std::string("\"swing\": ") + why;
        return false;
    };
    if (value.is_null()) {
        if (out) out->reset();
        return true;
    }
    if (!value.is_object()) return fail("not a JSON object");
    Spec s;
    if (!point(value["hinge"], &s.hinge) || !point(value["edge"], &s.edge))
        return fail("\"hinge\" and \"edge\" are not [x, y]");
    if (s.width() < 0.3f || s.width() > 10.0f) return fail("the door is not between 0.3 and 10 metres wide");
    if (!number(value["angle"], -170, 170, &s.angle) || std::fabs(s.angle) < 10)
        return fail("\"angle\" is not between 10 and 170 degrees");
    if (!number(value["radius"], 0.5, 15, &s.radius)) return fail("\"radius\" is not between 0.5 and 15 metres");
    if (!value["both"].is_null() && !value["both"].is_bool()) return fail("\"both\" is neither true nor false");
    s.both = value["both"].as_bool(false);
    if (out) *out = s;
    return true;
}

Pose pose(const Pose& closed, const Spec& spec, float open) {
    const auto before = turned(spec.hinge, closed.heading), after = turned(spec.hinge, closed.heading + open);
    return {{closed.at[0] + before[0] - after[0], closed.at[1] + before[1] - after[1], closed.at[2]},
            closed.heading + open};
}

float wanted(const Pose& closed, const Spec& spec, const std::optional<Vec>& player, float wanted) {
    if (!player) return wanted;
    const auto hinge = turned(spec.hinge, closed.heading), edge = turned(spec.edge, closed.heading);
    const float x = (*player)[0] - closed.at[0] - (hinge[0] + edge[0]) / 2,
                y = (*player)[1] - closed.at[1] - (hinge[1] + edge[1]) / 2;
    const bool near = std::hypot(x, y) <= spec.radius + (wanted != 0 ? kMargin : 0.0f) &&
                      std::fabs((*player)[2] - closed.at[2]) <= kStorey + (wanted != 0 ? kMargin : 0.0f);
    if (!near) return 0;
    // Once it opens, it does not change its mind about the side.
    if (wanted != 0) return wanted;
    if (!spec.both) return spec.angle;
    // Against the clock the free edge goes to the left of hinge -> edge.
    const float left = (edge[0] - hinge[0]) * y - (edge[1] - hinge[1]) * x;
    return left > 0 ? -std::fabs(spec.angle) : std::fabs(spec.angle);
}

float step(float now, float target, float seconds) {
    const float most = kDegreesPerSecond * std::clamp(seconds, 0.0f, 0.2f);
    return now + std::clamp(target - now, -most, most);
}

}  // namespace leaf
