// What the game's shop menus are made of, written down while the player walks
// through one. It only reads.
//
// The scripts keep a menu as objects in their heap and tell the interface "this
// list got an item" and "this field changed" (docs/kb/nalezy.md, F-0026,
// F-0027: the phone works this way). Both moments are watched, and the object, the list and the item go into the log.
// The rows of a page are in the menu before it is shown, and nobody announces
// them. So when the auto shop's menu changes, all that hangs from its objects is
// written into a file of its own, menus\menu-NN.txt, beside the picture.
// That is what must be known before brakes can be put into the auto shop's
// menu, as our properties were into the Real Estate app.
#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <vector>

#include "vmod/native.h"

namespace watch {

/// Hooks "a list got an item" (a minute, in the real game). False, with the reason in the log, when it cannot.
bool start(const vmod::native::Bound& appended);
/// For the hook on "a field changed", once `start` said yes. Any thread.
void on_changed(uint64_t field);

/// On the mod's own thread, often: a moment after the auto shop's menu changed,
/// all its objects and a picture of the game's window, into `folder`. The
/// picture only while the game is in front.
void snapshots(const std::filesystem::path& folder);

// ---- tests ---------------------------------------------------------------------

/// The script object that holds the address `field`, or 0: the nearest start
/// below it whose class says that it is long enough.
uint64_t holder_of(uint64_t field);
/// A script object in words, "type 1234ABCD, 0x70 bytes: +08=00000001 ...".
/// Fields that are zero are left out.
std::string describe(uint64_t object, uint32_t most = 0x100);
/// Everything that can be reached from `roots`, an object a line, numbered.
std::string graph(const std::vector<uint64_t>& roots);

}  // namespace watch
