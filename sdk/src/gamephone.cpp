#include "vmod/gamephone.h"

#include <algorithm>
#include <cstring>
#include <vector>

#include <windows.h>

#include "vmod/util.h"

namespace vmod {

namespace {

bool number(const json::Value& v, uint64_t& out) {
    if (v.is_int() && v.i >= 0) {
        out = static_cast<uint64_t>(v.i);
        return true;
    }
    if (v.is_string()) {
        if (auto parsed = parse_int(v.s); parsed && *parsed >= 0) {
            out = static_cast<uint64_t>(*parsed);
            return true;
        }
    }
    return false;
}

bool offset(const json::Value& v, uint32_t& out) {
    uint64_t value = 0;
    if (!number(v, value) || value == 0 || value > 0xFFFF) return false;
    out = static_cast<uint32_t>(value);
    return true;
}

/// An offset that may be 0, and is 0 when it is not written.
bool offset_or_zero(const json::Value& v, uint32_t& out) {
    uint64_t value = 0;
    if (v.is_null()) return true;
    if (!number(v, value) || value > 0xFFFF) return false;
    out = static_cast<uint32_t>(value);
    return true;
}

}  // namespace

GamePhoneSpec GamePhoneSpec::read(const Title& title, const json::Value& build_file, std::string* problem) {
    GamePhoneSpec spec;
    auto fail = [&](const std::string& why) {
        if (problem) *problem = "game_phone: " + why;
        return GamePhoneSpec{};
    };
    const json::Value* doc = build_file.find("game_phone");
    if (!doc || !doc->is_object()) return spec;

    uint64_t value = 0;
    const json::Value& screen = (*doc)["screen"];
    Resolved screen_table = resolve_address(title, screen["table"]);
    if (!screen_table.ok()) {
        return fail("\"screen\": " + (screen_table.error.empty() ? std::string("no address") : screen_table.error));
    }
    spec.screen_table = screen_table.address;
    if (number(screen["alloc_size"], value)) spec.screen_alloc_size = static_cast<uint32_t>(value);
    const json::Value& name = screen["name"];
    if (name.is_object()) {
        if (!offset(name["at"], spec.screen_name_at) || !number(name["value"], value))
            return fail("bad \"screen\".\"name\"");
        spec.screen_name = static_cast<uint32_t>(value);
    }
    if (!offset(screen["link"], spec.screen_link_at)) return fail("bad \"screen\".\"link\"");

    const json::Value& link = (*doc)["link"];
    if (!offset_or_zero(link["slot"], spec.link_slot_at) || !offset_or_zero(link["screen"], spec.link_screen_at)) {
        return fail("bad \"link\"");
    }

    const json::Value& object = (*doc)["object"];
    Resolved table = resolve_address(title, object["table"]);
    if (!table.ok()) return fail("\"object\": " + (table.error.empty() ? std::string("no address") : table.error));
    spec.table = table.address;
    if (number(object["alloc_size"], value)) spec.alloc_size = static_cast<uint32_t>(value);
    if (!offset_or_zero(object["link"], spec.object_link_at)) return fail("bad \"object\".\"link\"");
    const json::Value& state = (*doc)["state"];
    if (!offset(state["at"], spec.state_at) || !number(state["open"], value)) return fail("bad \"state\"");
    spec.state_open = static_cast<uint32_t>(value);
    if (!offset((*doc)["index"], spec.index_at)) return fail("bad \"index\"");
    // The rest only adds detail.
    offset((*doc)["app"], spec.app_at);
    offset((*doc)["count"], spec.count_at);
    offset((*doc)["home"], spec.home_at);

    const json::Value& search = (*doc)["search"];
    if (search.is_array() && search.a.size() == 2) {
        uint64_t begin = 0;
        uint64_t end = 0;
        if (!number(search.a[0], begin) || !number(search.a[1], end) || end <= begin) return fail("bad \"search\"");
        spec.search_begin = static_cast<uintptr_t>(begin);
        spec.search_end = static_cast<uintptr_t>(end);
    }
    return spec;
}

namespace {

/// An object of the class with `table`, in an allocation of `alloc_size`.
bool object_at(uintptr_t address, uint64_t table, uint32_t alloc_size) {
    uint64_t first = 0;
    if (!safe_read(address, first) || first != table) return false;
    if (alloc_size != 0) {
        // The allocation's header: its own address's low half, then its size.
        uint32_t header[2] = {};
        if (address < 16 || !safe_read(address - 16, header, sizeof header)) return false;
        if (header[0] != static_cast<uint32_t>(address - 16) || header[1] != alloc_size) return false;
    }
    return true;
}

}  // namespace

bool GamePhone::is_screen(uintptr_t address) const {
    if (!object_at(address, spec_.screen_table, spec_.screen_alloc_size)) return false;
    if (spec_.screen_name_at != 0) {
        uint32_t name = 0;
        if (!safe_read(address + spec_.screen_name_at, name) || name != spec_.screen_name) return false;
    }
    return true;
}

uintptr_t GamePhone::object_of(uintptr_t screen) const {
    // The game's own pointers: screen -> record -> slot -> the state's object.
    uint64_t record = 0;
    uint64_t slot = 0;
    uint64_t object = 0;
    if (!safe_read(screen + spec_.screen_link_at, record) || record == 0) return 0;
    if (!safe_read(static_cast<uintptr_t>(record) + spec_.link_slot_at, slot) || slot == 0) return 0;
    if (!safe_read(static_cast<uintptr_t>(slot), object) || object == 0) return 0;
    if (!object_at(static_cast<uintptr_t>(object), spec_.table, spec_.alloc_size)) return 0;
    // They stay when the phone is put away. The two that lead back are only
    // there while it is up; without them the object may be anyone's by now.
    if (spec_.link_screen_at != 0) {
        uint64_t back = 0;
        if (!safe_read(static_cast<uintptr_t>(record) + spec_.link_screen_at, back) || back != screen) return 0;
    }
    if (spec_.object_link_at != 0) {
        uint64_t back = 0;
        if (!safe_read(static_cast<uintptr_t>(object) + spec_.object_link_at, back) || back != record) return 0;
    }
    return static_cast<uintptr_t>(object);
}

bool GamePhone::locate() {
    if (!spec_.usable()) return false;
    if (screen_ != 0 && is_screen(screen_)) return true;
    screen_ = 0;
    object_ = 0;
    uintptr_t found[8] = {};
    size_t count = 0;

    // Memory is copied out in pieces: a region may be given back by the game
    // while it is read, and a copy fails cleanly where a direct read would not.
    constexpr size_t kPiece = size_t{1} << 20;
    std::vector<uint8_t> piece(kPiece);
    const uint64_t want = spec_.screen_table;
    uintptr_t at = spec_.search_begin;
    while (at < spec_.search_end) {
        MEMORY_BASIC_INFORMATION mbi{};
        if (!VirtualQuery(reinterpret_cast<void*>(at), &mbi, sizeof mbi)) break;
        const uintptr_t region = reinterpret_cast<uintptr_t>(mbi.BaseAddress);
        const uintptr_t region_end = region + mbi.RegionSize;
        if (region_end <= at) break;
        const bool readable = mbi.State == MEM_COMMIT && mbi.Protect == PAGE_READWRITE;
        const uintptr_t end = std::min(region_end, spec_.search_end);
        // Objects start on 16-byte steps.
        for (uintptr_t from = (at + 15) & ~uintptr_t{15}; readable && from < end; from += kPiece) {
            const size_t size = std::min<size_t>(kPiece, end - from);
            SIZE_T done = 0;
            if (!ReadProcessMemory(GetCurrentProcess(), reinterpret_cast<void*>(from), piece.data(), size, &done)) {
                if (done < 8) continue;
            }
            for (size_t k = 0; k + 8 <= done; k += 16) {
                uint64_t value;
                std::memcpy(&value, piece.data() + k, 8);
                if (value != want) continue;
                if (is_screen(from + k) && count < 8) found[count++] = from + k;
            }
        }
        at = region_end;
    }
    if (count == 1) {
        screen_ = found[0];
        return true;
    }
    // Several: the one whose phone is up, if one is.
    for (size_t k = 0; k < count; ++k) {
        if (object_of(found[k]) != 0) {
            screen_ = found[k];
            return true;
        }
    }
    return false;
}

GamePhoneState GamePhone::read() {
    GamePhoneState state;
    object_ = 0;
    if (screen_ == 0) return state;
    if (!is_screen(screen_)) {
        screen_ = 0;  // gone: `locate` looks again
        return state;
    }
    state.found = true;
    object_ = object_of(screen_);
    if (object_ == 0) return state;  // away
    uint32_t value = 0;
    int32_t index = -1;
    if (!safe_read(object_ + spec_.state_at, value) || !safe_read(object_ + spec_.index_at, index)) {
        object_ = 0;
        return state;
    }
    state.open = value == spec_.state_open;
    if (!state.open) return state;
    state.index = index;
    if (spec_.app_at) safe_read(object_ + spec_.app_at, state.app);
    if (spec_.count_at) {
        uint32_t count = 0;
        if (safe_read(object_ + spec_.count_at, count) && count < 1000) state.count = static_cast<int>(count);
    }
    uint8_t home = 1;
    if (spec_.home_at) safe_read(object_ + spec_.home_at, home);
    state.home = home != 0;
    return state;
}

}  // namespace vmod
