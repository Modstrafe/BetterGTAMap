// Which objects of the owned properties are in the game's world right now:
// made when the player comes near, taken away when the player has gone.
//
// Only the decision is here, as a plain function of where the player is and
// what there is, so that it can be tested with no game. premises.cpp carries
// it out through the calls that are proven (docs/kb/nalezy.md, F-0033):
// VI_CREATE_OBJECT_ASYNC, and DELETE_ENTITY from the script that made the
// object. A delete can fail, because that script may have ended (S-016): the
// object then stays in the world, is counted as there, and is never made a
// second time.
//
// The rules:
//   - an object is made when it is nearer than `make_within`, and taken away
//     when it is farther than `remove_beyond`; between the two it stays as it
//     is, so that a player who walks along the border changes nothing;
//   - nearest first, at most `make_per_look` and `remove_per_look` at a time;
//   - never more than `max_live` at once. When they are all used, a nearer
//     object takes the place of the farthest one, but only when it is nearer
//     by the width of the border: otherwise the two would change places with
//     every step;
//   - where the player is not known (a menu, a loading screen), nothing is
//     made and nothing is taken away, except what is no longer wanted at all.
#pragma once

#include <array>
#include <cstddef>
#include <vector>

namespace stream {

using Vec = std::array<float, 3>;

struct Limits {
    /// False: every wanted object is made at once and kept, wherever the
    /// player is. What the mod did before it could do this.
    bool by_distance = false;
    float make_within = 120.0f;    // metres
    float remove_beyond = 160.0f;  // metres
    size_t make_per_look = 4;
    size_t remove_per_look = 8;
    size_t max_making = 8;  // asked for and not answered yet
    size_t max_live = 256;

    /// The same with every number brought into a range that makes sense.
    Limits sane() const;
};

enum class Phase {
    Absent,    // not in the world
    Making,    // asked for
    Live,      // in the world
    Removing,  // its removal was asked for
    Failed,    // the game did not make it: not asked for again in this run
    Stuck,     // in the world, and it cannot be taken away
};

struct Object {
    Vec at{0, 0, 0};
    Phase phase = Phase::Absent;
    /// False: its property is not owned, is previewed by the editor, or is gone.
    bool wanted = true;
};

struct Plan {
    std::vector<size_t> make;    // indexes into the objects, nearest first
    std::vector<size_t> remove;  // the unwanted first, then the farthest first
    size_t live = 0;             // in the world or on the way, before this plan
    size_t held_back = 0;        // near enough, and left out because `max_live` is reached
};

float distance(const Vec& a, const Vec& b);

/// `viewers`: the places objects are needed around, which is where the player
/// is and, before the player is moved somewhere, that place. None: not known.
Plan plan(const std::vector<Vec>& viewers, const std::vector<Object>& objects, const Limits& limits);

}  // namespace stream
