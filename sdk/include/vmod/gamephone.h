// The game's own phone: whether it is up, and what its home screen has chosen.
//
// The phone's home screen keeps what is chosen in one object on the game's
// heap (docs/kb/nalezy.md, F-0019). No pointer in the title's own data leads
// to it the same way in two runs, and the game has two dozen objects of its
// class, all alike; where it lies in memory tells nothing either. But the
// home screen itself is an object too: the only one of its class, with a
// name. It is looked for on the heap (an object's first eight bytes point at
// its class's table inside the title, and the 16 bytes in front of it carry
// its allocation's size). From there the game's own pointers lead on: the
// screen points at a record, the record at a slot, the slot at the state's
// object. While the phone is up the record points back at the screen and the
// state's object at the record; while it is away both are empty, and that is
// how "up" is told. Where all that is, is written per build, in the build
// file's "game_phone". Everything here only reads.
#pragma once

#include <cstdint>
#include <string>

#include "vmod/json.h"
#include "vmod/title.h"

namespace vmod {

struct GamePhoneState {
    bool found = false;   // the home screen's object is known
    bool open = false;    // the phone is up
    bool home = false;    // and its home screen has the keys (no app is open)
    int index = -1;       // the chosen app, counted along the rows from 0
    uint32_t app = 0;     // that app's id (a hash); 0 until the choice first moves
    int count = 0;        // apps on the home screen
    bool operator==(const GamePhoneState&) const = default;
};

struct GamePhoneSpec {
    /// The home screen's object: the class table it starts with, as an
    /// address in this process, the size its allocation records, the name it
    /// carries (a hash; `screen_name_at` 0: not looked at), and where it
    /// keeps the pointer to the record.
    uintptr_t screen_table = 0;
    uint32_t screen_alloc_size = 0;
    uint32_t screen_name_at = 0;
    uint32_t screen_name = 0;
    uint32_t screen_link_at = 0;
    /// The record: where it keeps the pointer to the slot that holds the
    /// state's object, and where the pointer back to the screen while the
    /// phone is up (0: not looked at).
    uint32_t link_slot_at = 0;
    uint32_t link_screen_at = 0;
    /// The state's object, checked like the screen's, and where it keeps the
    /// pointer back to the record while the phone is up (0: not looked at).
    uintptr_t table = 0;
    uint32_t alloc_size = 0;
    uint32_t object_link_at = 0;

    uint32_t state_at = 0;
    uint32_t state_open = 0;  // the state's value while the phone is up
    uint32_t index_at = 0;
    uint32_t app_at = 0;
    uint32_t count_at = 0;
    uint32_t home_at = 0;     // a byte, non-zero while the home screen has the keys

    /// Where the game's heap is.
    uintptr_t search_begin = 0x1'0000'0000ull;
    uintptr_t search_end = 0x2'0000'0000ull;

    bool usable() const {
        return screen_table != 0 && screen_link_at != 0 && table != 0 && state_at != 0 && index_at != 0;
    }

    /// Reads a build file's "game_phone":
    ///
    ///   { "screen": {"table": {"rva": "0x631b7f0"}, "alloc_size": "0x1d0",
    ///                "name": {"at": "0x134", "value": "0x7D42FA3B"}, "link": "0x78"},
    ///     "link": {"slot": "0x0", "screen": "0x10"},
    ///     "object": {"table": {"rva": "0x61b9f10"}, "alloc_size": "0x1c0", "link": "0x30"},
    ///     "state": {"at": "0x148", "open": 10}, "index": "0x150", "app": "0x168",
    ///     "count": "0x1a8", "home": "0x1b1",
    ///     "search": ["0x100000000", "0x200000000"] }
    ///
    /// Without the member the answer is not usable and `problem` stays empty.
    static GamePhoneSpec read(const Title& title, const json::Value& build_file, std::string* problem);
};

class GamePhone {
public:
    void configure(const GamePhoneSpec& spec) {
        spec_ = spec;
        screen_ = 0;
        object_ = 0;
    }
    bool configured() const { return spec_.usable(); }

    /// Looks through the game's heap for the home screen's object. In the
    /// game this reads a gigabyte or two and takes a few tenths of a second:
    /// not on a thread that draws. When more than one place fits, the one
    /// whose phone is up is taken, else none: it is asked again later.
    bool locate();
    /// What the phone shows now. A dozen small reads; `found` is false until
    /// `locate` succeeded and again once the screen's object is gone.
    GamePhoneState read();
    /// The home screen's object, once found.
    uintptr_t screen() const { return screen_; }
    /// The state's object as `read` last saw it: 0 while the phone is away.
    uintptr_t object() const { return object_; }

private:
    bool is_screen(uintptr_t address) const;
    /// The state's object of the home screen at `screen`, if the phone is up; else 0.
    uintptr_t object_of(uintptr_t screen) const;

    GamePhoneSpec spec_;
    uintptr_t screen_ = 0;
    uintptr_t object_ = 0;
};

}  // namespace vmod
