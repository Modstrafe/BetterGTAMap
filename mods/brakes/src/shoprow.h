// A row "Brakes" on the Wheels page of the game's own auto shop
// (docs/BRAKES.md, "The row in the auto shop").
//
// The shop's script keeps its menu as a tree of nodes in its heap, one tree for
// the vehicle that stands there; a node whose part the vehicle cannot have is in
// the tree too, but hidden. A hidden place of the Wheels page, in the tree and in
// the script's plan of it, is given the node of Calipers a second time: the script
// then shows one row more, all by itself. That row gets a name of ours, and while
// it is chosen the line at the bottom of the screen is ours too. Select opens the
// page of the calipers, which shows those the vehicle has; opened from our row it
// is called Brakes and shows our kits, and the keys that would turn or buy the
// shop's own part are kept from the game meanwhile. When that page turns out to be
// laid out in another way, the engine's page is used from then on. Nothing is
// allocated, no list grows, and the game's own parts are not touched.
//
// Everything is checked again before each write: the class of every object on
// the way from the shop's page down. Anything unexpected, and nothing is done.
#pragma once

#include <cstddef>
#include <cstdint>
#include <string>

#include "garage.h"
#include "vmod/native.h"
#include "vmod/title.h"

namespace row {

/// The title's places the row needs. All 0 but the first: no old objects that
/// would have to be noted (tests).
struct Places {
    uintptr_t text_lookup = 0;
    uintptr_t young_start = 0, heap_start = 0, card_table = 0;
};
/// Those of the build this project knows; `text_lookup` is 0, with the reason,
/// when the code there is not as expected.
Places places(const vmod::Title& title, std::string* why);

/// Puts our texts behind the game's. `changed`: the command "a field changed",
/// for telling the interface. False, with the reason in the log, when it cannot.
bool start(const Places& places, const vmod::native::Bound& changed);

/// For the hook on "a field changed": the shop's page is found through them. Any
/// thread; only notes the field, `step` looks at it.
void on_changed(uint64_t field);

struct Seen {
    bool open = false;     // the shop's menu is up
    bool shown = false;    // our row is on the screen
    bool focused = false;  // and chosen
    bool page = false;     // its page is open: the keys are ours
    /// On our page, when it is the one of the game's calipers: which of them is on
    /// the wheel, counted from 1, of how many, and what the shop asks for it (-1:
    /// nothing is shown). All 0 on the engine's page.
    uint32_t caliper = 0, calipers = 0;
    int64_t caliper_price = -1;
};
struct Offer {
    std::string line;                  // at the bottom while the row is chosen
    std::optional<garage::Page> page;  // once the counter knows that the page is open
};
/// In a script, every frame while `Seen::open`: puts the row in, names it, and
/// shows what is on offer.
Seen step(const Offer& offer);

}  // namespace row
