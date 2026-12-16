// The properties in the game's world: the props of an owned property are put
// at its position, and "go" takes the player there. Everything goes through
// the game's script commands (vmod/world.h), so the native runner must be up
// (`vmod::native::start_runner` on PLAYER_PED_ID).
//
// Which of the props are in the world at a moment is decided in stream.h:
// all of them from the start, or those near the player.
//
// Threads: `stream_by`, `swing_leaves`, `configure`, `update`, `tick`, `hide`, `show`,
// `focus`, `ready_at` and `stop` on the mod's own thread; `bought`, `go`,
// `go_to`, `move_player` and `player` from any thread (a game thread too: they
// only queue work).
#pragma once

#include <array>
#include <cstdint>
#include <optional>
#include <set>
#include <string>
#include <utility>
#include <vector>

#include "catalog.h"
#include "stream.h"

namespace premises {

/// How the props are kept (stream.h). Before `configure`; without it all of
/// them are made at once and stay.
void stream_by(const stream::Limits& limits);

/// Whether doors of one's own (leaf.h) open and close. Before `configure`;
/// without it they stand open, so that nobody is shut in or out.
void swing_leaves(bool on);

/// The properties (catalog items of type "property") and which are owned.
void configure(std::vector<shop::Item> properties, const std::set<std::string>& owned);

/// The same while the game runs (a package came, changed or went): a prop that
/// is as it was stays where it is, one that is gone is taken away, and a new
/// one is put up.
void update(std::vector<shop::Item> properties, const std::set<std::string>& owned);

/// A property was bought: its props are put up at the next `tick`.
void bought(const std::string& id);

/// Queues a teleport of the player to the property (slightly above it: the
/// ped settles). False when it has no position or the runner is not up.
bool go(const std::string& id);

/// The same move to any position (the editor's preview); `what` names it in
/// the log. False when the runner is not up.
bool go_to(const std::string& what, const std::array<float, 3>& position);

/// The same with a heading (degrees). `from`: a circle (centre, metres) the
/// player must still be near when the move is made, or it is not made.
bool move_player(const std::string& what, const std::array<float, 3>& position, float heading,
                 const std::optional<std::pair<std::array<float, 3>, float>>& from);

struct Player {
    std::array<float, 3> at{0, 0, 0};
    uint64_t read_at = 0;  // GetTickCount64
};
/// Where the player was at the last look; nothing when that is too long ago
/// (a menu, a loading screen) or the player is not in the world.
std::optional<Player> player();

/// Props around this place are needed too, besides those around the player:
/// the player is about to be moved there. Nothing: no such place.
void focus(const std::optional<std::array<float, 3>>& place);

enum class Ready { Yes, NotYet, Never };
/// Whether the props of `id` around `place` are in the world. `Yes` when it
/// has none there.
Ready ready_at(const std::string& id, const std::array<float, 3>& place);

/// While the editor previews the property `id` (preview.h): if it is owned,
/// the props that were put up for it are taken down, and none are put up
/// until `show`. Nothing for a property that is not owned or not known.
void hide(const std::string& id);
/// The preview of `id` ended: its props are put up again at a later `tick`.
void show(const std::string& id);

/// Often, on the mod's thread: once the player exists, puts up and takes away
/// the props of the owned properties and logs what finished.
void tick();

/// Removes every prop that was put up, waiting at most `timeout_ms`; before
/// the runner is stopped.
void stop(unsigned timeout_ms);

struct Counts {
    size_t wanted = 0;  // props of owned properties
    size_t live = 0;    // in the world
    size_t moving = 0;  // asked for, or being taken away
    size_t failed = 0;  // the game did not make them
    size_t stuck = 0;   // in the world, and they cannot be taken away
};
Counts counts();

namespace testing {
void reset();
}

}  // namespace premises
