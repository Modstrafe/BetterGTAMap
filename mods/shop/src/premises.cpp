#include "premises.h"

#include <algorithm>
#include <atomic>
#include <memory>
#include <mutex>

#include <windows.h>

#include "vmod/log.h"
#include "vmod/native.h"
#include "vmod/world.h"

namespace premises {

namespace {

namespace native = vmod::native;
namespace world = vmod::world;
using native::Vec3;
using stream::Phase;

/// The player is put this far above a property's position, and falls onto it.
/// A position is where a standing ped's middle is, so this is a short drop: a
/// metre made the player land on a knee.
constexpr float kAbove = 0.3f;
constexpr uint64_t kLookEveryMs = 250;  // at the player, once they are in the world
constexpr uint64_t kLookForMs = 2000;   // for the player, before that
constexpr uint64_t kPlanEveryMs = 250;  // how often props are made and taken away
constexpr uint64_t kStaleMs = 1500;     // a look older than this tells nothing
constexpr uint64_t kRetryMs = 30000;    // until a removal that failed is tried again
constexpr int kMaxRemovals = 3;         // then the prop is left where it is
constexpr float kAround = 30.0f;        // metres: what a player who is moved somewhere stands on

struct Place {
    shop::Item item;
    bool owned = false;
    bool hidden = false;  // the editor previews it: nothing is put up
};

/// A door of one's own on its way. Its steps run in the game's scripts, one
/// after the other, and end once `gone` is set or it is where it should be.
struct Motion {
    native::Entity entity;
    leaf::Pose closed;
    leaf::Spec spec;
    float wanted = 0;  // the mod's thread only
    std::atomic<float> target{0};
    std::atomic<bool> gone{false};
    std::atomic<bool> under_way{false};
    std::atomic<bool> failed{false};
    float now = 0;  // these two in the scripts only
    uint64_t last = 0;
};

/// One prop of a property, whether or not it is in the world.
struct Slot {
    std::string id;  // the property
    shop::PropSpec prop;
    stream::Object object;
    bool gone = false;  // its property changed or is no longer there: taken away, then forgotten
    world::SpawnHandle spawn;
    world::RemovalHandle removal;
    std::shared_ptr<Motion> motion;  // of a door that is there
    int removals_failed = 0;
    uint64_t retry_at = 0;
};

std::mutex g_mutex;  // guards the five below
std::vector<Place> g_places;
std::vector<Slot> g_slots;
stream::Limits g_limits;
std::optional<stream::Vec> g_focus;
bool g_swing = false;

std::mutex g_player_mutex;
std::optional<Player> g_player;
std::atomic<bool> g_player_seen{false};
std::atomic<bool> g_looking{false};
// The mod's thread only.
uint64_t g_last_look = 0;
uint64_t g_next_plan = 0;
bool g_said_full = false;

Vec3 vec_of(const std::array<float, 3>& v) { return Vec3{v[0], v[1], v[2]}; }

/// Once the player's ped has a position, the world is there to put props in;
/// after that, where the player is decides which ones.
void look_for_player() {
    const uint64_t now = GetTickCount64();
    if (g_looking.load() || now - g_last_look < (g_player_seen.load() ? kLookEveryMs : kLookForMs)) return;
    g_last_look = now;
    g_looking = true;
    const bool queued = native::run_in_script([] {
        const auto ped = world::player_ped();
        const auto at = ped ? world::entity_position(*ped) : std::nullopt;
        const bool there = at && (at->x != 0 || at->y != 0 || at->z != 0);
        {
            std::lock_guard<std::mutex> lock(g_player_mutex);
            if (there)
                g_player = Player{{at->x, at->y, at->z}, GetTickCount64()};
            else
                g_player.reset();
        }
        if (there && !g_player_seen.exchange(true)) {
            native::trace("premises: the player is in the world at %.1f %.1f %.1f", at->x, at->y, at->z);
        }
        g_looking = false;
    });
    if (!queued) g_looking = false;
}

/// The slots of a property. A prop that is there already, the same model in the
/// same place, keeps its slot and so stays in the world; the others are new.
void add_slots(const Place& place) {
    if (!place.item.has_position()) return;
    const size_t before = g_slots.size();
    for (const shop::PropSpec& prop : place.item.props) {
        Slot slot;
        slot.id = place.item.id;
        slot.prop = prop;
        for (size_t k = 0; k < 3; ++k) slot.object.at[k] = place.item.position[k] + prop.offset[k];
        if (prop.swing && !g_swing) {
            const leaf::Pose open = leaf::pose({slot.object.at, prop.heading}, *prop.swing, prop.swing->angle);
            slot.object.at = open.at;
            slot.prop.heading = open.heading;
            slot.prop.swing.reset();
        }
        bool kept = false;
        for (size_t k = 0; k < before && !kept; ++k) {
            Slot& old = g_slots[k];
            if (!old.gone || old.id != slot.id || old.prop.model != prop.model ||
                old.prop.heading != slot.prop.heading || old.prop.swing != slot.prop.swing ||
                old.object.at != slot.object.at) {
                continue;
            }
            old.gone = false;
            kept = true;
        }
        if (!kept) g_slots.push_back(std::move(slot));
    }
}

const Place* place_of(const std::string& id) {
    for (const Place& place : g_places) {
        if (place.item.id == id) return &place;
    }
    return nullptr;
}

void mark_wanted() {
    for (Slot& slot : g_slots) {
        const Place* place = slot.gone ? nullptr : place_of(slot.id);
        slot.object.wanted = place && place->owned && !place->hidden;
    }
}

void turn(const world::Spawn& spawn, float degrees) {
    if (degrees == 0 || !world::bound("SET_ENTITY_HEADING").ok()) return;
    const native::Entity entity = spawn.entity;
    const float radians = native::radians(degrees);
    native::run_in_script([entity, radians] { world::set_entity_heading(entity, radians); });
}

constexpr unsigned kLeafStepMs = 15;

void swing(const std::shared_ptr<Motion>& m) {
    if (m->gone.load()) return;
    const uint64_t time = GetTickCount64();
    m->now = leaf::step(m->now, m->target.load(), static_cast<float>(time - m->last) / 1000.0f);
    m->last = time;
    const leaf::Pose p = leaf::pose(m->closed, m->spec, m->now);
    // The move first: it may turn the object back.
    if (!world::set_entity_position(m->entity, vec_of(p.at)) ||
        !world::set_entity_heading(m->entity, native::radians(p.heading))) {
        m->failed = true;
        return;
    }
    if (m->now == m->target.load()) {
        m->under_way = false;
        // Another wish may have come between the two lines above.
        if (m->now == m->target.load() || m->under_way.exchange(true)) return;
    }
    if (!native::run_in_script([m] { swing(m); }, kLeafStepMs)) m->under_way = false;
}

/// Opens and closes the doors that are there.
void swing_doors() {
    const auto at = player();
    for (Slot& slot : g_slots) {
        if (!slot.motion || slot.object.phase != Phase::Live) continue;
        Motion& m = *slot.motion;
        if (m.failed.load()) {
            VWARN("premises: %s: the door %s cannot be moved; it stays as it is", slot.id.c_str(),
                  slot.prop.model.c_str());
            slot.motion.reset();
            continue;
        }
        const float want = leaf::wanted(m.closed, m.spec, at ? std::optional(at->at) : std::nullopt, m.wanted);
        if (want == m.wanted) continue;
        m.wanted = want;
        m.target = want;
        if (m.under_way.exchange(true)) continue;
        const auto motion = slot.motion;
        if (!native::run_in_script([motion] {
                motion->last = GetTickCount64() - kLeafStepMs;
                swing(motion);
            })) {
            m.under_way = false;
            m.wanted = m.now;
        }
    }
}

/// What was asked of the game and has been answered since.
void take_answers(uint64_t now) {
    for (Slot& slot : g_slots) {
        if (slot.object.phase == Phase::Making && slot.spawn->finished()) {
            const world::Spawn& s = *slot.spawn;
            if (s.state.load() == world::State::Done) {
                slot.object.phase = Phase::Live;
                VLOG("premises: %s: %s is in the world (entity %016llX %016llX)", slot.id.c_str(), s.model.c_str(),
                     static_cast<unsigned long long>(s.entity.a), static_cast<unsigned long long>(s.entity.b));
                turn(s, slot.prop.heading);
                if (slot.prop.swing) {
                    slot.motion = std::make_shared<Motion>();
                    slot.motion->entity = s.entity;
                    slot.motion->closed = {slot.object.at, slot.prop.heading};
                    slot.motion->spec = *slot.prop.swing;
                }
            } else {
                // Not asked for again in this run: a model the game does not
                // have costs it a script task every time.
                slot.object.phase = Phase::Failed;
                VWARN("premises: %s: %s could not be put up: %s", slot.id.c_str(), s.model.c_str(), s.error.c_str());
            }
        } else if (slot.object.phase == Phase::Removing && slot.removal->finished()) {
            if (slot.removal->state.load() == world::State::Done) {
                slot.object.phase = Phase::Absent;
                slot.spawn.reset();
            } else {
                // Still in the world: it counts as there and is never doubled.
                ++slot.removals_failed;
                const bool last = slot.removals_failed >= kMaxRemovals;
                slot.object.phase = last ? Phase::Stuck : Phase::Live;
                slot.retry_at = now + kRetryMs;
                VWARN("premises: %s: %s could not be taken down: %s%s", slot.id.c_str(), slot.prop.model.c_str(),
                      slot.removal->error.c_str(), last ? "; it stays until the game is restarted" : "");
            }
            slot.removal.reset();
        }
    }
    std::erase_if(g_slots, [](const Slot& slot) {
        return slot.gone && (slot.object.phase == Phase::Absent || slot.object.phase == Phase::Failed);
    });
}

void take_down(Slot& slot) {
    if (slot.motion) slot.motion->gone = true;
    slot.motion.reset();
    slot.removal = world::remove(slot.spawn->entity);
    slot.object.phase = Phase::Removing;
}

void make_and_take_down(uint64_t now) {
    std::vector<stream::Vec> viewers;
    if (const auto at = player()) {
        viewers.push_back(at->at);
        if (g_focus) viewers.push_back(*g_focus);
    }
    std::vector<stream::Object> objects;
    objects.reserve(g_slots.size());
    for (const Slot& slot : g_slots) {
        objects.push_back(slot.object);
        // A removal that failed a moment ago: neither made nor taken away now.
        if (slot.object.phase == Phase::Live && now < slot.retry_at) objects.back().phase = Phase::Stuck;
    }
    const stream::Plan plan = stream::plan(viewers, objects, g_limits);
    for (const size_t k : plan.remove) take_down(g_slots[k]);
    for (const size_t k : plan.make) {
        Slot& slot = g_slots[k];
        const Vec3 at = vec_of(slot.object.at);
        VLOG("premises: %s: asking for %s at %.2f %.2f %.2f", slot.id.c_str(), slot.prop.model.c_str(), at.x, at.y,
             at.z);
        slot.spawn = world::spawn_object(slot.prop.model, 0, at);
        slot.object.phase = Phase::Making;
    }
    if (plan.held_back > 0 && !g_said_full) {
        VWARN("premises: %zu prop(s) near the player are not shown: the limit of %zu in the world is reached",
              plan.held_back, g_limits.max_live);
    }
    g_said_full = plan.held_back > 0;
}

void set_places(std::vector<shop::Item> properties, const std::set<std::string>& owned) {
    g_places.clear();
    size_t placed = 0;
    bool headings = false;
    for (shop::Item& item : properties) {
        Place place;
        place.owned = owned.count(item.id) != 0;
        if (item.has_position()) ++placed;
        for (const shop::PropSpec& prop : item.props) headings = headings || prop.heading != 0;
        place.item = std::move(item);
        if (place.owned && place.item.props.empty())
            VLOG("premises: %s is owned and has no props", place.item.id.c_str());
        g_places.push_back(std::move(place));
    }
    VLOG("premises: %zu propert(ies), %zu with a place in the world", g_places.size(), placed);
    if (headings && !world::bound("SET_ENTITY_HEADING").ok()) {
        VLOG("premises: the props' \"heading\" is not applied: SET_ENTITY_HEADING is not bound in this build");
    }
}

}  // namespace

void stream_by(const stream::Limits& limits) {
    std::lock_guard<std::mutex> lock(g_mutex);
    g_limits = limits.sane();
    if (g_limits.by_distance) {
        VLOG("premises: props are made within %.0f m of the player and taken away beyond %.0f m, at most %zu at once",
             g_limits.make_within, g_limits.remove_beyond, g_limits.max_live);
    } else {
        VLOG("premises: the props of every owned property are made at once and stay");
    }
}

void swing_leaves(bool on) {
    std::lock_guard<std::mutex> lock(g_mutex);
    g_swing = on;
}

void configure(std::vector<shop::Item> properties, const std::set<std::string>& owned) {
    std::lock_guard<std::mutex> lock(g_mutex);
    g_slots.clear();
    set_places(std::move(properties), owned);
    for (const Place& place : g_places) add_slots(place);
    mark_wanted();
}

void update(std::vector<shop::Item> properties, const std::set<std::string>& owned) {
    std::lock_guard<std::mutex> lock(g_mutex);
    const std::vector<Place> before = std::move(g_places);
    set_places(std::move(properties), owned);
    for (Place& place : g_places) {
        for (const Place& old : before) {
            if (old.item.id == place.item.id) place.hidden = old.hidden;
        }
    }
    for (Slot& slot : g_slots) slot.gone = true;
    for (const Place& place : g_places) add_slots(place);
    mark_wanted();
    g_next_plan = 0;
}

void bought(const std::string& id) {
    std::lock_guard<std::mutex> lock(g_mutex);
    for (Place& place : g_places) {
        if (place.item.id == id) place.owned = true;
    }
    mark_wanted();
}

bool go(const std::string& id) {
    std::optional<std::array<float, 3>> target;
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        const Place* place = place_of(id);
        if (place && place->item.has_position()) target = place->item.position;
    }
    if (!target) {
        native::trace_warn("premises: %s has no place in the world yet (\"position\" in catalog.json)", id.c_str());
        return false;
    }
    return go_to(id, *target);
}

namespace {

bool queue_move(const std::string& what, const std::array<float, 3>& position, std::optional<float> heading,
                const std::optional<std::pair<std::array<float, 3>, float>>& from) {
    if (!native::runner_started()) {
        native::trace_warn("premises: the player cannot be moved to %s: the native runner is not up", what.c_str());
        return false;
    }
    const Vec3 to{position[0], position[1], position[2] + kAbove};
    return native::run_in_script([what, to, heading, from] {
        const auto ped = world::player_ped();
        if (ped && from) {
            const auto at = world::entity_position(*ped);
            // A step further than the circle: the look that led here is a moment old.
            if (!at || stream::distance({at->x, at->y, at->z}, from->first) > from->second + 2.5f) {
                native::trace_warn("premises: the player walked away before %s: not moved", what.c_str());
                return;
            }
        }
        if (!ped || !world::set_entity_position(*ped, to)) {
            native::trace_warn("premises: the player could not be moved to %s", what.c_str());
            return;
        }
        if (heading && world::bound("SET_ENTITY_HEADING").ok())
            world::set_entity_heading(*ped, native::radians(*heading));
        native::trace("premises: the player was moved to %s (%.2f %.2f %.2f)", what.c_str(), to.x, to.y, to.z);
    });
}

}  // namespace

bool go_to(const std::string& what, const std::array<float, 3>& position) {
    return queue_move(what, position, std::nullopt, std::nullopt);
}

bool move_player(const std::string& what, const std::array<float, 3>& position, float heading,
                 const std::optional<std::pair<std::array<float, 3>, float>>& from) {
    return queue_move(what, position, heading, from);
}

std::optional<Player> player() {
    std::lock_guard<std::mutex> lock(g_player_mutex);
    if (!g_player || GetTickCount64() - g_player->read_at > kStaleMs) return std::nullopt;
    return g_player;
}

void focus(const std::optional<std::array<float, 3>>& place) {
    std::lock_guard<std::mutex> lock(g_mutex);
    g_focus = place;
}

Ready ready_at(const std::string& id, const std::array<float, 3>& place) {
    std::lock_guard<std::mutex> lock(g_mutex);
    size_t there = 0, coming = 0, never = 0;
    for (const Slot& slot : g_slots) {
        if (slot.gone || slot.id != id || stream::distance(slot.object.at, place) > kAround) continue;
        const Phase phase = slot.object.phase;
        if (!slot.object.wanted || phase == Phase::Failed)
            ++never;
        else if (phase == Phase::Live || phase == Phase::Stuck)
            ++there;
        else
            ++coming;
    }
    if (coming > 0) return Ready::NotYet;
    // One lamp that failed does not close a room; with nothing there, no floor is.
    return never > 0 && there == 0 ? Ready::Never : Ready::Yes;
}

void hide(const std::string& id) {
    std::lock_guard<std::mutex> lock(g_mutex);
    for (Place& place : g_places) {
        if (place.item.id != id || !place.owned || place.hidden) continue;
        place.hidden = true;
        mark_wanted();
        size_t down = 0;
        for (Slot& slot : g_slots) {
            if (slot.id != id || slot.object.phase == Phase::Absent || slot.object.phase == Phase::Failed) continue;
            ++down;
            if (slot.object.phase == Phase::Live) take_down(slot);
        }
        VLOG("premises: %s is previewed by the editor: %zu of its prop(s) taken down until the preview ends",
             id.c_str(), down);
    }
}

void show(const std::string& id) {
    std::lock_guard<std::mutex> lock(g_mutex);
    for (Place& place : g_places) {
        if (place.item.id != id || !place.hidden) continue;
        place.hidden = false;
        VLOG("premises: the editor's preview of %s ended: its props are put up again", id.c_str());
    }
    mark_wanted();
}

void tick() {
    if (!native::runner_started()) return;
    look_for_player();
    std::lock_guard<std::mutex> lock(g_mutex);
    const uint64_t now = GetTickCount64();
    take_answers(now);
    swing_doors();
    if (!g_player_seen.load() || now < g_next_plan) return;
    g_next_plan = now + kPlanEveryMs;
    make_and_take_down(now);
}

void stop(unsigned timeout_ms) {
    std::vector<world::SpawnHandle> coming;
    std::vector<world::RemovalHandle> removals;
    const auto take_away = [&](const world::Spawn& spawn) {
        if (spawn.state.load() == world::State::Done) removals.push_back(world::remove(spawn.entity));
    };
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        for (Slot& slot : g_slots) {
            if (slot.motion) slot.motion->gone = true;
            if (slot.removal)
                removals.push_back(slot.removal);
            else if (slot.spawn && slot.spawn->finished())
                take_away(*slot.spawn);
            else if (slot.spawn)
                coming.push_back(slot.spawn);
        }
        g_slots.clear();
        g_places.clear();
        g_focus.reset();
    }
    if (removals.empty() && coming.empty()) return;
    const ULONGLONG deadline = GetTickCount64() + timeout_ms;
    const auto all_done = [&] {
        // One that was still being made is taken away as soon as it is there.
        std::erase_if(coming, [&](const world::SpawnHandle& spawn) {
            if (!spawn->finished()) return false;
            take_away(*spawn);
            return true;
        });
        return coming.empty() &&
               std::all_of(removals.begin(), removals.end(), [](const auto& r) { return r->finished(); });
    };
    while (!all_done() && GetTickCount64() < deadline) {
        native::flush_trace();
        Sleep(20);
    }
    size_t removed = 0;
    for (const auto& removal : removals) removed += removal->state.load() == world::State::Done ? 1 : 0;
    const size_t all = removals.size() + coming.size();
    if (removed == all)
        VLOG("premises: %zu prop(s) removed", removed);
    else
        VWARN("premises: %zu of %zu prop(s) removed; the rest stay in the world", removed, all);
}

Counts counts() {
    std::lock_guard<std::mutex> lock(g_mutex);
    Counts out;
    for (const Slot& slot : g_slots) {
        out.wanted += slot.object.wanted ? 1 : 0;
        out.live += slot.object.phase == Phase::Live ? 1 : 0;
        out.moving += slot.object.phase == Phase::Making || slot.object.phase == Phase::Removing ? 1 : 0;
        out.failed += slot.object.phase == Phase::Failed ? 1 : 0;
        out.stuck += slot.object.phase == Phase::Stuck ? 1 : 0;
    }
    return out;
}

namespace testing {

void reset() {
    std::lock_guard<std::mutex> lock(g_mutex);
    g_places.clear();
    g_slots.clear();
    g_limits = {};
    g_swing = false;
    g_focus.reset();
    g_player_seen = false;
    g_looking = false;
    g_last_look = g_next_plan = 0;
    g_said_full = false;
    std::lock_guard<std::mutex> player_lock(g_player_mutex);
    g_player.reset();
}

}  // namespace testing

}  // namespace premises
