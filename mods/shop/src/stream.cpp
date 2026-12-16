#include "stream.h"

#include <algorithm>
#include <cmath>
#include <limits>

namespace stream {

namespace {

/// Uses a place in the world, or will in a moment.
bool counts(Phase phase) {
    return phase == Phase::Making || phase == Phase::Live || phase == Phase::Removing || phase == Phase::Stuck;
}

float finite_or(float value, float fallback) { return std::isfinite(value) ? value : fallback; }

}  // namespace

Limits Limits::sane() const {
    const Limits normal;
    Limits out = *this;
    out.make_within = std::clamp(finite_or(make_within, normal.make_within), 10.0f, 1000.0f);
    // A border of no width would make and take away the same object all the time.
    out.remove_beyond = std::clamp(finite_or(remove_beyond, normal.remove_beyond), out.make_within + 10.0f, 2000.0f);
    out.make_per_look = std::clamp<size_t>(make_per_look, 1, 64);
    out.remove_per_look = std::clamp<size_t>(remove_per_look, 1, 64);
    out.max_making = std::clamp<size_t>(max_making, 1, 64);
    out.max_live = std::clamp<size_t>(max_live, 1, 2048);
    return out;
}

float distance(const Vec& a, const Vec& b) {
    const float x = a[0] - b[0], y = a[1] - b[1], z = a[2] - b[2];
    return std::sqrt(x * x + y * y + z * z);
}

Plan plan(const std::vector<Vec>& viewers, const std::vector<Object>& objects, const Limits& limits) {
    struct Far {
        size_t index;
        float metres;
    };
    const auto nearer = [](const Far& a, const Far& b) {
        return a.metres != b.metres ? a.metres < b.metres : a.index < b.index;
    };
    Plan out;
    size_t making = 0;
    std::vector<Far> near_absent;  // to be made
    std::vector<Far> live;         // could give up their place
    std::vector<Far> gone;         // too far away
    for (size_t k = 0; k < objects.size(); ++k) {
        const Object& object = objects[k];
        out.live += counts(object.phase) ? 1 : 0;
        making += object.phase == Phase::Making ? 1 : 0;
        if (!object.wanted) {
            // One that is still being made is taken away once it is there.
            if (object.phase == Phase::Live) out.remove.push_back(k);
            continue;
        }
        if (!limits.by_distance) {
            if (object.phase == Phase::Absent) out.make.push_back(k);
            continue;
        }
        if (viewers.empty()) continue;
        float metres = std::numeric_limits<float>::infinity();
        for (const Vec& viewer : viewers) metres = std::min(metres, distance(viewer, object.at));
        if (object.phase == Phase::Absent && metres < limits.make_within) near_absent.push_back({k, metres});
        if (object.phase == Phase::Live) (metres > limits.remove_beyond ? gone : live).push_back({k, metres});
    }
    // Everything at once, as before: no budget and no limit either.
    if (!limits.by_distance) return out;

    std::sort(gone.begin(), gone.end(), nearer);
    for (size_t k = gone.size(); k-- > 0;) out.remove.push_back(gone[k].index);

    std::sort(near_absent.begin(), near_absent.end(), nearer);
    std::sort(live.begin(), live.end(), nearer);
    const float margin = limits.remove_beyond - limits.make_within;
    size_t room = limits.max_live > out.live ? limits.max_live - out.live : 0;
    size_t may_ask = limits.max_making > making ? limits.max_making - making : 0;
    may_ask = std::min(may_ask, limits.make_per_look);
    // Places that come free by this plan are used at a later look, once the
    // objects are really gone.
    size_t freed = out.remove.size();
    for (const Far& candidate : near_absent) {
        if (room > 0) {
            if (out.make.size() >= may_ask) break;  // later
            out.make.push_back(candidate.index);
            --room;
            continue;
        }
        ++out.held_back;
        if (freed > 0) {
            --freed;
        } else if (!live.empty() && live.back().metres - candidate.metres > margin) {
            out.remove.push_back(live.back().index);
            live.pop_back();
        }
    }
    // What is no longer wanted at all goes first, and within the same budget.
    if (out.remove.size() > limits.remove_per_look) out.remove.resize(limits.remove_per_look);
    return out;
}

}  // namespace stream
