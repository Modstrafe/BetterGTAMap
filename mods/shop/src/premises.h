// The properties in the game's world: the props of an owned property are put
// at its position, and "go" takes the player there. Everything goes through
// the game's script commands (vmod/world.h), so the native runner must be up
// (`vmod::native::start_runner` on PLAYER_PED_ID).
//
// Threads: `configure`, `tick`, `hide`, `show` and `stop` on the mod's own
// thread; `bought`, `go` and `go_to` from any thread (a game thread too: they
// only queue work).
#pragma once

#include <array>
#include <set>
#include <string>
#include <vector>

#include "catalog.h"

namespace premises {

/// The properties (catalog items of type "property") and which are owned.
void configure(std::vector<shop::Item> properties, const std::set<std::string>& owned);

/// A property was bought: its props are put up at the next `tick`.
void bought(const std::string& id);

/// Queues a teleport of the player to the property (slightly above it: the
/// ped settles). False when it has no position or the runner is not up.
bool go(const std::string& id);

/// The same move to any position (the editor's preview); `what` names it in
/// the log. False when the runner is not up.
bool go_to(const std::string& what, const std::array<float, 3>& position);

/// While the editor previews the property `id` (preview.h): if it is owned,
/// the props that were put up for it are taken down, and none are put up
/// until `show`. Nothing for a property that is not owned or not known.
void hide(const std::string& id);
/// The preview of `id` ended: its props are put up again at a later `tick`.
void show(const std::string& id);

/// Often, on the mod's thread: once the player exists, puts up the props of
/// every owned property with a position (once each) and logs what finished.
void tick();

/// Removes every prop that was put up, waiting at most `timeout_ms`; before
/// the runner is stopped.
void stop(unsigned timeout_ms);

}  // namespace premises
