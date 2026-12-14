#include "premises.h"

#include <atomic>
#include <mutex>
#include <optional>

#include <windows.h>

#include "vmod/log.h"
#include "vmod/native.h"
#include "vmod/world.h"

namespace premises {

namespace {

namespace native = vmod::native;
namespace world = vmod::world;
using native::Vec3;

/// The player is put this far above a property's position, and falls onto it.
/// A position is where a standing ped's middle is, so this is a short drop: a
/// metre made the player land on a knee.
constexpr float kAbove = 0.3f;

struct Place {
    shop::Item item;
    bool owned = false;
    bool put_up = false;  // its props were asked for
    bool hidden = false;  // the editor previews it: nothing is put up
};

struct Made {
    std::string id;
    world::SpawnHandle spawn;
    bool logged = false;
    float heading = 0;  // degrees, from the file; applied once the prop is in the world
};

std::mutex g_mutex;  // guards the lists
std::vector<Place> g_places;
std::vector<Made> g_made;
/// Taken down (`hide`) while the game was still making them: removed once made.
std::vector<world::SpawnHandle> g_unwanted;
/// Removals asked for by `hide`, for `stop` to wait for.
std::vector<world::RemovalHandle> g_removals;

std::atomic<bool> g_player_seen{false};
std::atomic<bool> g_looking{false};
ULONGLONG g_next_look = 0;  // the mod's thread only

Vec3 vec_of(const std::array<float, 3>& v) { return Vec3{v[0], v[1], v[2]}; }

/// Once the player's ped has a position, the world is there to put props in.
void look_for_player() {
    const ULONGLONG now = GetTickCount64();
    if (g_looking.load() || now < g_next_look) return;
    g_next_look = now + 2000;
    g_looking = true;
    const bool queued = native::run_in_script([] {
        const auto ped = world::player_ped();
        const auto at = ped ? world::entity_position(*ped) : std::nullopt;
        if (at && (at->x != 0 || at->y != 0 || at->z != 0)) {
            native::trace("premises: the player is in the world at %.1f %.1f %.1f", at->x, at->y, at->z);
            g_player_seen = true;
        }
        g_looking = false;
    });
    if (!queued) g_looking = false;
}

void put_up_owned() {
    struct Ask {
        std::string id;
        shop::PropSpec prop;
        Vec3 at;
    };
    std::vector<Ask> asks;
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        for (Place& place : g_places) {
            if (!place.owned || place.put_up || place.hidden || !place.item.has_position()) continue;
            place.put_up = true;
            if (place.item.props.empty()) VLOG("premises: %s is owned and has no props", place.item.id.c_str());
            for (const shop::PropSpec& prop : place.item.props) {
                const Vec3 base = vec_of(place.item.position);
                asks.push_back({place.item.id, prop, Vec3{base.x + prop.offset[0], base.y + prop.offset[1], base.z + prop.offset[2]}});
            }
        }
    }
    for (const Ask& ask : asks) {
        VLOG("premises: %s: asking for %s at %.2f %.2f %.2f", ask.id.c_str(), ask.prop.model.c_str(), ask.at.x, ask.at.y,
             ask.at.z);
        world::SpawnHandle spawn = world::spawn_object(ask.prop.model, 0, ask.at);
        std::lock_guard<std::mutex> lock(g_mutex);
        g_made.push_back({ask.id, std::move(spawn), false, ask.prop.heading});
    }
}

void log_finished() {
    std::lock_guard<std::mutex> lock(g_mutex);
    for (Made& made : g_made) {
        if (made.logged || !made.spawn->finished()) continue;
        made.logged = true;
        const world::Spawn& s = *made.spawn;
        if (s.state.load() == world::State::Done) {
            VLOG("premises: %s: %s is in the world (entity %016llX %016llX)", made.id.c_str(), s.model.c_str(),
                 static_cast<unsigned long long>(s.entity.a), static_cast<unsigned long long>(s.entity.b));
            if (made.heading != 0 && world::bound("SET_ENTITY_HEADING").ok()) {
                const native::Entity entity = s.entity;
                const float radians = made.heading * 3.14159265358979f / 180.0f;
                native::run_in_script([entity, radians] { world::set_entity_heading(entity, radians); });
            }
        } else {
            VWARN("premises: %s: %s could not be put up: %s", made.id.c_str(), s.model.c_str(), s.error.c_str());
        }
    }
}

/// The props taken down while they were being made go once they are made.
void take_down_unwanted() {
    std::lock_guard<std::mutex> lock(g_mutex);
    for (auto it = g_unwanted.begin(); it != g_unwanted.end();) {
        const world::SpawnHandle& spawn = *it;
        if (!spawn->finished()) {
            ++it;
            continue;
        }
        if (spawn->state.load() == world::State::Done) g_removals.push_back(world::remove(spawn->entity));
        it = g_unwanted.erase(it);
    }
    for (auto it = g_removals.begin(); it != g_removals.end();) {
        if (!(*it)->finished()) {
            ++it;
            continue;
        }
        if ((*it)->state.load() != world::State::Done) {
            VWARN("premises: a prop could not be taken down: %s", (*it)->error.c_str());
        }
        it = g_removals.erase(it);
    }
}

}  // namespace

void configure(std::vector<shop::Item> properties, const std::set<std::string>& owned) {
    std::lock_guard<std::mutex> lock(g_mutex);
    g_places.clear();
    size_t placed = 0;
    bool headings = false;
    for (shop::Item& item : properties) {
        Place place;
        place.owned = owned.count(item.id) != 0;
        if (item.has_position()) ++placed;
        for (const shop::PropSpec& prop : item.props) headings = headings || prop.heading != 0;
        place.item = std::move(item);
        g_places.push_back(std::move(place));
    }
    VLOG("premises: %zu propert(ies), %zu with a place in the world", g_places.size(), placed);
    if (headings && !world::bound("SET_ENTITY_HEADING").ok()) {
        VLOG("premises: the props' \"heading\" is not applied: SET_ENTITY_HEADING is not bound in this build");
    }
}

void bought(const std::string& id) {
    std::lock_guard<std::mutex> lock(g_mutex);
    for (Place& place : g_places) {
        if (place.item.id == id) place.owned = true;
    }
}

bool go(const std::string& id) {
    std::optional<Vec3> target;
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        for (const Place& place : g_places) {
            if (place.item.id != id) continue;
            if (place.item.has_position()) target = vec_of(place.item.position);
            break;
        }
    }
    if (!target) {
        native::trace_warn("premises: %s has no place in the world yet (\"position\" in catalog.json)", id.c_str());
        return false;
    }
    return go_to(id, {target->x, target->y, target->z});
}

bool go_to(const std::string& what, const std::array<float, 3>& position) {
    if (!native::runner_started()) {
        native::trace_warn("premises: the player cannot be moved to %s: the native runner is not up", what.c_str());
        return false;
    }
    const Vec3 to{position[0], position[1], position[2] + kAbove};
    return native::run_in_script([what, to] {
        const auto ped = world::player_ped();
        if (!ped || !world::set_entity_position(*ped, to)) {
            native::trace_warn("premises: the player could not be moved to %s", what.c_str());
            return;
        }
        native::trace("premises: the player was moved to %s (%.2f %.2f %.2f)", what.c_str(), to.x, to.y, to.z);
    });
}

void hide(const std::string& id) {
    std::lock_guard<std::mutex> lock(g_mutex);
    Place* place = nullptr;
    for (Place& p : g_places) {
        if (p.item.id == id) place = &p;
    }
    if (!place || !place->owned || place->hidden) return;
    place->hidden = true;
    place->put_up = false;  // put up again, all of it, after `show`
    size_t down = 0;
    for (auto it = g_made.begin(); it != g_made.end();) {
        if (it->id != id) {
            ++it;
            continue;
        }
        const world::SpawnHandle& spawn = it->spawn;
        if (!spawn->finished()) {
            g_unwanted.push_back(spawn);
            ++down;
        } else if (spawn->state.load() == world::State::Done) {
            g_removals.push_back(world::remove(spawn->entity));
            ++down;
        }
        it = g_made.erase(it);
    }
    VLOG("premises: %s is previewed by the editor: %zu of its prop(s) taken down until the preview ends", id.c_str(),
         down);
}

void show(const std::string& id) {
    std::lock_guard<std::mutex> lock(g_mutex);
    for (Place& place : g_places) {
        if (place.item.id != id || !place.hidden) continue;
        place.hidden = false;
        VLOG("premises: the editor's preview of %s ended: its props are put up again", id.c_str());
    }
}

void tick() {
    if (!native::runner_started()) return;
    if (!g_player_seen.load()) {
        look_for_player();
    } else {
        put_up_owned();
    }
    log_finished();
    take_down_unwanted();
}

void stop(unsigned timeout_ms) {
    std::vector<world::RemovalHandle> removals;
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        for (const Made& made : g_made) {
            if (made.spawn->state.load() == world::State::Done) removals.push_back(world::remove(made.spawn->entity));
        }
        g_made.clear();
        for (const world::SpawnHandle& spawn : g_unwanted) {
            if (spawn->state.load() == world::State::Done) removals.push_back(world::remove(spawn->entity));
        }
        g_unwanted.clear();
        // Those that `hide` asked for count too: they must be gone as well.
        removals.insert(removals.end(), g_removals.begin(), g_removals.end());
        g_removals.clear();
    }
    if (removals.empty()) return;
    const ULONGLONG deadline = GetTickCount64() + timeout_ms;
    auto all_done = [&] {
        for (const auto& removal : removals) {
            if (!removal->finished()) return false;
        }
        return true;
    };
    while (!all_done() && GetTickCount64() < deadline) {
        native::flush_trace();
        Sleep(20);
    }
    size_t removed = 0;
    for (const auto& removal : removals) removed += removal->state.load() == world::State::Done ? 1 : 0;
    if (removed == removals.size()) VLOG("premises: %zu prop(s) removed", removed);
    else VWARN("premises: %zu of %zu prop(s) removed; the rest stay in the world", removed, removals.size());
}

}  // namespace premises
