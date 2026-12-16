#include "watch.h"

#include <algorithm>
#include <atomic>
#include <cctype>
#include <cstdio>
#include <mutex>
#include <set>

#include <windows.h>

#include "vmod/hook.h"
#include "vmod/log.h"
#include "vmod/title.h"
#include "vmod/ui.h"

namespace watch {

namespace native = vmod::native;

namespace {

constexpr uint32_t kPhone = 0xC44A10D7;      // the phone's event channel: known already
constexpr uint32_t kHomeScreen = 0x910D6A0F;  // the phone's home screen: the same
constexpr size_t kMostLines = 6000;
constexpr int kMostPictures = 80;

native::Bound g_peek;
std::atomic<size_t> g_lines{0};
std::atomic<uint64_t> g_filled_at{0};
std::mutex g_seen_mutex;
std::set<uint64_t> g_seen;  // what was written down already

template <class T>
T peek(uint64_t address) {
    T value{};
    if (address < 0x10000 || (address >> 47) != 0 || !vmod::safe_read(static_cast<uintptr_t>(address), value)) return T{};
    return value;
}

struct Class {
    uint32_t type = 0;
    uint32_t size = 0;  // of the fields behind the object's first 8 bytes
    bool ok = false;
};
Class class_of(uint64_t object) {
    Class c;
    const uint64_t cls = peek<uint64_t>(object);
    if (cls == 0 || (cls & 7) != 0) return c;
    c.type = peek<uint32_t>(cls + 0x18);
    c.size = peek<uint16_t>(cls + 0x70);
    c.ok = c.type > 0xFFFF && c.size > 0 && c.size <= 0x2000;
    return c;
}

uint64_t mix(uint64_t h, uint64_t v) { return (h ^ v) * 0x100000001B3ull; }

/// False: it was said before, or enough was said.
bool first_time(uint64_t key) {
    std::lock_guard<std::mutex> lock(g_seen_mutex);
    return g_lines.load() < kMostLines && g_seen.insert(key).second;
}

void say(const std::string& text) {
    // A line of the trace is short: longer ones go on in the next.
    constexpr size_t kPart = 400;
    for (size_t at = 0; at < text.size(); at += kPart) {
        if (++g_lines > kMostLines) return;
        native::trace("%s%s", at ? "menu:   .. " : "menu: ", text.substr(at, kPart).c_str());
    }
}

std::string hex(uint64_t v, const char* format = "%llX") {
    char text[32];
    std::snprintf(text, sizeof text, format, static_cast<unsigned long long>(v));
    return text;
}

/// Letters at an address, when there are some.
std::string letters(uint64_t address) {
    char b[49] = {};
    if (address < 0x10000 || (address >> 47) != 0 || !vmod::safe_read(static_cast<uintptr_t>(address), b, 48)) return {};
    size_t n = 0;
    while (n < 48 && b[n] >= 0x20 && b[n] < 0x7F) ++n;
    return n >= 4 && (n == 48 || b[n] == 0) ? std::string(b, n) : std::string();
}

void describe_item(uint64_t element) {
    const Class c = class_of(element);
    if (!c.ok) {
        say("  item " + hex(element) + " is not an object");
        return;
    }
    say("  item: " + describe(element));
    // A cell points to the item, an item to its texts: two steps down.
    for (uint32_t at = 8; at < 8 + c.size && at < 0x100; at += 8) {
        const uint64_t inner = peek<uint64_t>(element + at);
        if (const std::string t = letters(inner); !t.empty()) say("    +" + hex(at, "%02llX") + " says \"" + t + "\"");
        const Class ic = class_of(inner);
        if (!ic.ok) continue;
        say("    +" + hex(at, "%02llX") + " -> " + describe(inner));
        for (uint32_t k = 8; k < 8 + ic.size && k < 0x100; k += 8) {
            const uint64_t deep = peek<uint64_t>(inner + k);
            if (const std::string t = letters(deep); !t.empty()) say("      +" + hex(k, "%02llX") + " says \"" + t + "\"");
            if (class_of(deep).ok) say("      +" + hex(k, "%02llX") + " -> " + describe(deep, 0x40));
        }
    }
}

void on_appended(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) {
    const auto* ctx = reinterpret_cast<const native::Context*>(rcx);
    if (!ctx || ctx->argc < 1 || !ctx->args || g_lines.load() >= kMostLines) return;
    const uint64_t field = ctx->args[0];
    const uint64_t list = peek<uint64_t>(field), storage = peek<uint64_t>(list + 8);
    const uint32_t count = peek<uint32_t>(list + 0x10);
    if (!storage || count == 0 || count > 4096) return;
    const uint64_t element = peek<uint64_t>(storage + 0x28 + 8ull * (count - 1));
    const uint64_t holder = holder_of(field);
    const uint32_t type = class_of(holder).type;
    if (type == kHomeScreen) return;

    const uint64_t place = mix(mix(0xCBF29CE484222325ull, type), holder ? field - holder : 0);
    uint64_t what = mix(place, count);
    const uint64_t item = class_of(peek<uint64_t>(element + 8)).ok ? peek<uint64_t>(element + 8) : element;
    const uint32_t size = std::min<uint32_t>(class_of(item).size, 0x100);
    // Numbers only: addresses are others each time.
    for (uint32_t at = 8; at + 8 <= 8 + size; at += 8) {
        const uint64_t v = peek<uint64_t>(item + at);
        if (!class_of(v).ok) what = mix(what, v);
    }
    if (!first_time(what)) return;
    g_filled_at = GetTickCount64();
    if (count == 1) say("object " + describe(holder));
    say("list +" + hex(holder ? field - holder : 0) + " of " + hex(type, "%08llX") + " got item " + std::to_string(count) + " (room " +
        std::to_string(peek<uint32_t>(storage + 8)) + ")");
    describe_item(element);
}

void on_pop(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) {
    const auto* ctx = reinterpret_cast<const native::Context*>(rcx);
    if (!ctx || ctx->argc < 1 || !ctx->args || g_lines.load() >= kMostLines) return;
    const auto channel = static_cast<uint32_t>(ctx->args[0]);
    if (channel == kPhone) return;  // VodkaShop acts on these: they are not read twice
    // The event is still there: it is taken off after this.
    alignas(16) uint32_t event[64] = {};
    native::ScriptScope scope;
    native::Call read(g_peek);
    if (!read.u64(ctx->args[0]).u64(reinterpret_cast<uint64_t>(event)).quiet().run() || (read.ret() & 0xFF) == 0) return;
    if (++g_lines > kMostLines) return;
    native::trace("menu: event on %08X: type %08X, index %u, widget %08X, then %08X %08X %08X", channel, event[0], event[1], event[2],
                  event[3], event[4], event[5]);
    g_filled_at = GetTickCount64();
}

}  // namespace

uint64_t holder_of(uint64_t field) {
    for (uint64_t start = field & ~uint64_t{7}; field - start <= 0x800 && start > 8;) {
        start -= 8;
        const Class c = class_of(start);
        if (c.ok && field - start < 8ull + c.size) return start;
    }
    return 0;
}

std::string describe(uint64_t object, uint32_t most) {
    const Class c = class_of(object);
    if (!c.ok) return "nothing";
    std::string text = "type " + hex(c.type, "%08llX") + ", 0x" + hex(c.size) + " bytes:";
    for (uint32_t at = 8; at < 8 + c.size && at < most; at += 4) {
        if (const uint32_t v = peek<uint32_t>(object + at)) text += " +" + hex(at, "%02llX") + "=" + hex(v);
    }
    return text;
}

bool start(const native::Bound& appended, const native::Bound& pop, const native::Bound& peek_event) {
    for (const native::Bound* b : {&appended, &pop, &peek_event}) {
        if (!b->ok()) {
            VWARN("menus cannot be watched: %s: %s", b->spec->name, b->error.c_str());
            return false;
        }
    }
    if (appended.steal == 0 || pop.steal == 0) {
        VWARN("menus cannot be watched: another mod watches them");
        return false;
    }
    g_peek = peek_event;
    for (const auto& [bound, handler] : {std::pair{&appended, &on_appended}, {&pop, &on_pop}}) {
        const auto hooked = vmod::hook_entry_args(bound->address, bound->steal, handler);
        if (!hooked.ok) {
            VWARN("menus cannot be watched: %s: %s", bound->spec->name, hooked.error.c_str());
            return false;
        }
    }
    VLOG("menus are watched: go into the auto shop and look through its menus");
    return true;
}

void pictures(const std::filesystem::path& folder) {
    static int taken = 0;
    static uint64_t done = 0;
    const uint64_t filled = g_filled_at.load();
    if (filled == done || taken >= kMostPictures || GetTickCount64() - filled < 700) return;
    done = filled;
    const HWND window = vmod::find_game_window(nullptr);
    if (!window || GetForegroundWindow() != window) return;
    std::error_code ec;
    std::filesystem::create_directories(folder, ec);
    char name[32];
    std::snprintf(name, sizeof name, "menu-%02d.png", ++taken);
    if (vmod::save_window_picture(window, folder / name)) VLOG("menu: picture %s", name);
}

}  // namespace watch
