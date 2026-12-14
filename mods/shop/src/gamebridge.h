// Our properties inside the game's own phone app "Real Estate".
//
// When the app fills its list of listings, ours are added at its end, made
// the way the app's script makes its own (the game's allocator, the "this
// list got an item" native), with a name, a place and a picture of our own:
// the game's text lookup and picture lookup are replaced so that they answer
// for our hashes and keys. Select on one of ours puts up the game's own sheet
// "Buy ($N) / Set Destination / View on Map"; what is chosen there is acted on
// in the script's "read the next event" native, which is replaced too, and
// the script itself is told nothing (the event reaches it as an event of no
// kind).
//
// The addresses are those of build 1.0.2.1 (image b99f876b74d4a77f); every
// function is checked against the bytes expected there before anything is
// hooked, and nothing is hooked when one of them differs.
//
// Threads: `start`, `poll` and `stop` on a thread of the mod's own (installing
// a hook takes seconds in the real game); `set_listings` from any thread. The
// callbacks run on a game script thread, inside the event filter.
#pragma once

#include <atomic>
#include <cstdint>
#include <filesystem>
#include <functional>
#include <string>
#include <vector>

#include "vmod/title.h"

namespace gamebridge {

struct Listing {
    std::string id;
    std::string name;
    std::string place;
    int64_t price = 0;
    std::filesystem::path picture;  // empty, or a file that cannot be read: the app's first listing's picture
    bool owned = false;
};

struct BuyAnswer {
    bool bought = false;
    std::string reason;  // for the log
};

/// Called on a game script thread, inside a `vmod::native::ScriptScope`: they
/// may call natives, and must neither wait nor write files.
struct Callbacks {
    std::function<BuyAnswer(const std::string& id)> on_buy;
    /// "Set Destination" and "View on Map".
    std::function<void(const std::string& id)> on_go;
};

/// Checks the build and the bytes, then hooks (slow: seconds a hook). True
/// when every hook is in and the app gets our listings from its next opening.
/// `cancel`, when set meanwhile, ends it between two hooks (false). Log lines
/// of the game threads go through `vmod::native::trace`: the caller flushes it.
bool start(const vmod::Title& title, Callbacks callbacks, const std::atomic<bool>* cancel = nullptr);

/// What the app shows from its next opening. Any thread, any time.
void set_listings(std::vector<Listing> listings);

/// On the mod's own thread, often: reads the pictures of new listings and
/// makes the listings ready for the app.
void poll();

/// Takes every hook of the mod out (`vmod::unhook_all`, so the native runner
/// must be stopped first). False when that could not be done: the DLL must
/// stay loaded.
bool stop(unsigned timeout_ms = 3000);

// ---- pure logic (tests) ----------------------------------------------------------

/// The hashes and the key a listing is known by in the game.
struct Keys {
    uint32_t name = 0;     // joaat("vodka:name:<id>")
    uint32_t place = 0;    // joaat("vodka:place:<id>")
    uint64_t picture = 0;  // from "vodka:picture:<id>"
};
Keys keys_of(const std::string& id);

/// A text hash of ours the game knows no text for: an empty line.
uint32_t empty_text_hash();

inline constexpr uint32_t kPhoneChannel = 0xC44A10D7;
inline constexpr uint32_t kEventSelect = 0xB841988C;
inline constexpr uint32_t kWidgetListings = 0x45021B6F;     // index: the listing's place in the list
inline constexpr uint32_t kWidgetBack = 0x728E4B44;         // the "BACK" prompt
inline constexpr uint32_t kWidgetBuy = 0x7AD19407;          // sheet option 0
inline constexpr uint32_t kWidgetDestination = 0xFE04ADFB;  // sheet option 1
inline constexpr uint32_t kWidgetMap = 0x2CF2E143;          // sheet option 2
/// A select on our listing this soon after our sheet closed is the same key press.
inline constexpr uint64_t kDebounceMs = 500;

/// An event as the phone's script reads it: {u32 type, u32 index, u32 widget, ...}.
struct PhoneEvent {
    uint32_t channel = 0;
    uint32_t type = 0;
    uint32_t index = 0;
    uint32_t widget = 0;
};

/// Where our listings are while the app is up.
struct Shown {
    int first = -1;              // the list index of our first listing; -1: none shown
    int count = 0;               // how many of ours follow it
    int sheet = -1;              // which of ours has the sheet up; -1: none
    bool sheet_owned = false;    // and whether it is owned already
    uint64_t sheet_closed_at = 0;  // ms (GetTickCount64) when our sheet last closed; 0: never
};

enum class Action {
    Pass,        // not ours: the script gets the event
    Swallow,     // ours, nothing to do
    OpenSheet,   // put the sheet up for `listing`
    CloseSheet,
    Buy,         // `listing`
    Go,          // `listing`: Set Destination or View on Map
};

struct Decision {
    Action action = Action::Pass;
    int listing = -1;  // 0 for our first listing
    const char* why = "";
};

/// What to do with one event. Everything but Pass is kept from the script.
Decision decide(const PhoneEvent& event, const Shown& shown, uint64_t now_ms);

/// The room the list's storage needs for `wanted` more listings: `room` when
/// they fit (or when the list is empty: nothing to copy from), else twice
/// `room`, or more when that is not enough.
uint32_t room_needed(uint32_t count, uint32_t room, uint32_t wanted);

/// How many of `wanted` listings fit in a list of `count` items with storage
/// for `room`, and how many are left out.
struct Fit {
    uint32_t add = 0;
    uint32_t left_out = 0;
};
Fit fit(uint32_t count, uint32_t room, uint32_t wanted);

const char* name_of(Action action);

}  // namespace gamebridge
