// An interior by transition: the player stands in an entrance of a property
// and is moved to a spot elsewhere, and from there back again. It is a move
// and is always called one; nobody walks through a door here.
//
// What an entrance is, is written in a package (interiors/transitions.json,
// package.h) or in a premises file ("transitions"). All places are metres from
// the property's position, as its objects' are, at the height of a standing
// player's middle, as the position is:
//
//   { "id": "front", "label": "Front door", "access": "owner",
//     "entrance": { "offset": [4, 0, 0], "heading": 90, "radius": 1.2 },
//     "inside":   { "offset": [0, 0, 40], "heading": 0 },
//     "exit":     { "offset": [0, -3, 40], "radius": 1.2 } }
//
// "heading" is where the player looks after the move: out of the entrance when
// they come back, into the room when they go in. Without "exit" the way back
// is where the player arrived. "access" is "owner" or "everyone"; the way out
// is open to everyone, always.
//
// The decisions are `Walker`, which knows no game and is tested without one:
//   - the player has to STAND in the circle for a moment. Somebody who runs
//     or drives through it is left alone. Whether the player sits in a vehicle
//     cannot be asked in this build: no native for it has a proven address, so
//     `Sample::in_vehicle` is empty there, and a vehicle that is parked in the
//     circle is not told from a person;
//   - after every move nothing happens until the player has stepped out of all
//     circles and the cool-down is over, so nobody is thrown to and fro. The
//     same holds after the start and after any other jump of the player;
//   - before a move, the objects around the other end are asked for, and the
//     player is moved only once they are there; not in time: not moved;
//   - a player who falls right after arriving is put back at the entrance, and
//     that entrance is not used again in this run;
//   - a player who is inside when the entrance is taken away (its package was
//     removed) or when the mod leaves is put back outside;
//   - the same for one who is found inside at the first look: the game was
//     saved there, and at its start the room is not up yet.
//
// Moving the player is proven (docs/kb/nalezy.md, F-0033, F-0038). That the
// floor of a room made of objects carries the player is not.
#pragma once

#include <array>
#include <cstdint>
#include <functional>
#include <optional>
#include <set>
#include <string>
#include <vector>

#include "vmod/json.h"

namespace transition {

using Vec = std::array<float, 3>;

inline constexpr size_t kMaxPerProperty = 8;
inline constexpr float kMinRadius = 0.5f;
inline constexpr float kMaxRadius = 5.0f;
inline constexpr float kNormalRadius = 1.2f;
inline constexpr float kMaxEntranceOffset = 10000.0f;
inline constexpr float kMaxInsideOffset = 20000.0f;
inline constexpr float kMaxExitFromInside = 200.0f;

enum class Access { Owner, Everyone };
const char* name(Access access);

/// One entrance as it is written: places from the property's position, degrees.
struct Spec {
    std::string id;
    std::string label;
    Access access = Access::Owner;
    Vec entrance{0, 0, 0};
    float entrance_heading = 0;
    float entrance_radius = kNormalRadius;
    Vec inside{0, 0, 0};
    float inside_heading = 0;
    Vec exit{0, 0, 0};
    float exit_radius = kNormalRadius;
};

/// Reads the "transitions" of one property. Everything is checked, and one
/// that is wrong makes the whole list an error: a wrong place would drop the
/// player somewhere. editor/src/transitions.rs has the same rules.
bool parse(const vmod::json::Value& list, std::vector<Spec>* out, std::string* error);

/// An entrance in the world.
struct Gate {
    std::string property;
    bool owned = false;
    Spec spec;
    Vec entrance{0, 0, 0};
    Vec inside{0, 0, 0};
    Vec exit{0, 0, 0};

    std::string key() const { return property + "/" + spec.id; }
    /// For the log: the label, or the key when it has none.
    std::string what() const { return spec.label.empty() ? key() : "\"" + spec.label + "\" (" + key() + ")"; }
    bool may_enter() const { return owned || spec.access == Access::Everyone; }
};

Gate gate_of(const std::string& property, const Vec& position, bool owned, const Spec& spec);

/// True when `at` is in the circle: `radius` metres on the ground, and not
/// another floor.
bool in_circle(const Vec& at, const Vec& centre, float radius);

struct Settings {
    uint64_t stand_ms = 700;      // in the circle, without walking on
    float stand_metres = 0.8f;    // a move that is still standing
    uint64_t cool_down_ms = 3000;
    uint64_t wait_ms = 15000;     // for the objects at the other end
    uint64_t arrive_ms = 3000;    // from the move until the player is seen there
    uint64_t watch_ms = 3000;     // after that, for a fall
    float fall_metres = 3.0f;
    float jump_metres = 20.0f;    // between two looks: the player was moved by something else
};

struct Sample {
    uint64_t now = 0;  // milliseconds
    bool known = false;  // false: in a menu, loading, or not read
    Vec at{0, 0, 0};
    std::optional<bool> in_vehicle;  // empty: cannot be told
};

/// Whether the objects the player will stand on are there.
enum class Ready { Yes, NotYet, Never };

struct Move {
    Vec to{0, 0, 0};
    float heading = 0;  // degrees
    /// The circle the player must still be in when the move is made; none for
    /// one that is put back.
    std::optional<std::pair<Vec, float>> from;
    std::string what;  // for the log
};

struct Step {
    std::optional<Move> move;     // to be made now
    std::optional<Vec> needed;    // objects around this place are needed
    std::string note;             // for the log; empty: nothing new
    bool warning = false;         // the note is about something that went wrong
};

class Walker {
public:
    explicit Walker(Settings settings = {}) : settings_(settings) {}

    void configure(std::vector<Gate> gates);
    const std::vector<Gate>& gates() const { return gates_; }

    /// One look. `ready` is asked only while the player waits in a circle.
    Step step(const Sample& sample, const std::function<Ready(const Gate&, const Vec& to)>& ready);

    /// The move that puts the player back outside, when they are inside: the
    /// room is about to go. Nothing is remembered afterwards.
    std::optional<Move> leave();

    /// The entrance the player went in through, while they are inside.
    const std::optional<Gate>& inside() const { return inside_; }
    bool broken(const std::string& key) const { return broken_.count(key) != 0; }

private:
    struct Trigger {
        Gate gate;
        bool entering = true;
        const Vec& centre() const { return entering ? gate.entrance : gate.exit; }
        float radius() const { return entering ? gate.spec.entrance_radius : gate.spec.exit_radius; }
        const Vec& target() const { return entering ? gate.inside : gate.entrance; }
        bool same(const Trigger& other) const { return entering == other.entering && gate.key() == other.gate.key(); }
    };
    enum class State { Idle, Waiting, Moving, Watching };

    std::optional<Trigger> trigger_at(const Vec& at) const;
    Move move_for(const Trigger& trigger) const;
    Move back_outside(const Gate& gate) const;
    void disarm(uint64_t now);

    Settings settings_;
    std::vector<Gate> gates_;
    std::set<std::string> broken_;
    State state_ = State::Idle;
    bool seen_ = false;   // the player was seen at all
    bool armed_ = false;  // the player was seen outside every circle since the last move
    uint64_t quiet_until_ = 0;
    std::optional<Trigger> current_;
    Vec stood_at_{0, 0, 0};
    uint64_t since_ = 0;  // of the state, or of standing still
    std::optional<Vec> last_;
    std::optional<Gate> inside_;
};

// ---- in the game (the estate thread; premises.h reads and moves the player) ------

void start(const Settings& settings = {});
/// The entrances there are now. Before the objects of a property that is gone
/// are taken away: whoever stands on them is moved out by the same call.
void configure(std::vector<Gate> gates);
/// The property was bought.
void bought(const std::string& property);
void tick();
void stop();

}  // namespace transition
