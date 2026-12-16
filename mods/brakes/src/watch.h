// What the game's shop menus are made of, written down while the player walks
// through one. It only reads.
//
// The scripts keep a menu as objects in their heap and tell the interface "this
// list got an item"; when an option is chosen they take an event off a queue
// (docs/kb/nalezy.md, F-0026, F-0027, F-0031: the phone works this way). Both
// moments are watched, and the object, the list and the item go into the log.
// That is what must be known before brakes can be put into the auto shop's
// menu, as our properties were into the Real Estate app.
#pragma once

#include <cstdint>
#include <filesystem>
#include <string>

#include "vmod/native.h"

namespace watch {

/// Hooks "a list got an item" and "take the event" (seconds each, in the real
/// game). False, with the reason in the log, when it cannot.
bool start(const vmod::native::Bound& appended, const vmod::native::Bound& pop, const vmod::native::Bound& peek);

/// On the mod's own thread, often: a picture of the game's window a moment
/// after a menu was filled, into `folder`. Only while the game is in front.
void pictures(const std::filesystem::path& folder);

// ---- tests ---------------------------------------------------------------------

/// The script object that holds the address `field`, or 0: the nearest start
/// below it whose class says that it is long enough.
uint64_t holder_of(uint64_t field);
/// A script object in words, "type 1234ABCD, 0x70 bytes: +08=00000001 ...".
/// Fields that are zero are left out.
std::string describe(uint64_t object, uint32_t most = 0x100);

}  // namespace watch
