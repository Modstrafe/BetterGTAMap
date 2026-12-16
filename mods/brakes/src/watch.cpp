#include "watch.h"

#include <algorithm>
#include <atomic>
#include <cctype>
#include <cstdio>
#include <cstring>
#include <map>
#include <mutex>
#include <set>

#include <windows.h>

#include "vmod/hook.h"
#include "vmod/log.h"
#include "vmod/title.h"
#include "vmod/ui.h"
#include "vmod/util.h"

namespace watch {

namespace native = vmod::native;

namespace {

constexpr uint32_t kHomeScreen = 0x910D6A0F;  // the phone's home screen: the same
constexpr size_t kMostLines = 6000;
constexpr int kMostPictures = 200;
/// The auto shop's objects: the page with its tabs, the page of one part, and
/// the script's own state (recorded 2026-12-16).
constexpr uint32_t kShop[] = {0x356E8A54, 0x4CA5E11C, 0x4AEB3FE0};
bool of_shop(uint32_t type) { return std::find(std::begin(kShop), std::end(kShop), type) != std::end(kShop); }

std::atomic<size_t> g_lines{0};
std::atomic<uint64_t> g_filled_at{0};
std::atomic<uint64_t> g_roots[std::size(kShop)];  // where each was last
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

void shop_moved(uint32_t type, uint64_t object) {
    for (size_t i = 0; i < std::size(kShop); ++i) {
        if (kShop[i] == type) g_roots[i] = object;
    }
    g_filled_at = GetTickCount64();
}

void on_changed(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) {
    const auto* ctx = reinterpret_cast<const native::Context*>(rcx);
    if (!ctx || ctx->argc < 1 || !ctx->args || g_lines.load() >= kMostLines) return;
    const uint64_t field = ctx->args[0];
    // The screen changes many fields a frame, and looking for the object that
    // holds one takes a while: mostly that is known already.
    uint64_t holder = 0;
    Class c;
    for (const auto& root : g_roots) {
        const uint64_t at = root.load();
        if (at == 0 || field <= at || field - at > 0x1800) continue;
        c = class_of(at);
        if (c.ok && of_shop(c.type) && field - at < 8ull + c.size) holder = at;
        if (holder) break;
    }
    if (!holder) {
        static std::atomic<uint64_t> window{0};
        static std::atomic<int> looked{0};
        const uint64_t now = GetTickCount64() / 16;
        if (window.exchange(now) != now) looked = 0;
        if (++looked > 12) return;
        holder = holder_of(field);
        c = class_of(holder);
        if (!c.ok || !of_shop(c.type)) return;
    }
    const uint64_t value = peek<uint64_t>(field & ~uint64_t{7});
    const uint64_t off = field - holder;
    const bool points = class_of(value).ok;
    if (!points && !first_time(mix(mix(mix(0x9E3779B97F4A7C15ull, c.type), off), value))) return;
    shop_moved(c.type, holder);
    if (!points) say("field +" + hex(off) + " of " + hex(c.type, "%08llX") + " is now " + hex(peek<uint32_t>(field)));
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
    if (of_shop(type)) shop_moved(type, holder);
    if (count == 1) say("object " + describe(holder));
    say("list +" + hex(holder ? field - holder : 0) + " of " + hex(type, "%08llX") + " got item " + std::to_string(count) + " (room " +
        std::to_string(peek<uint32_t>(storage + 8)) + ")");
    describe_item(element);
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

std::string graph(const std::vector<uint64_t>& roots) {
    constexpr size_t kMostObjects = 4000;
    // `strange`: how many in a row had no class of the scripts. A list and its
    // storage are two; further on it is the engine's own memory.
    struct Node { uint64_t at; uint32_t depth, strange; };
    std::vector<Node> nodes;
    std::map<uint64_t, size_t> number;
    const auto add = [&](uint64_t at, uint32_t depth, uint32_t strange) -> size_t {
        const auto known = number.find(at);
        if (known != number.end()) return known->second;
        if (nodes.size() >= kMostObjects || depth > 9) return SIZE_MAX;
        strange = class_of(at).ok ? 0 : strange + 1;
        if (strange > 2) return SIZE_MAX;
        nodes.push_back({at, depth, strange});
        return number[at] = nodes.size() - 1;
    };
    for (const uint64_t r : roots) {
        if (class_of(r).ok) add(r, 0, 0);
    }
    std::string text;
    for (size_t n = 0; n < nodes.size(); ++n) {
        const Node node = nodes[n];
        const Class c = class_of(node.at);
        // Lists and their storage have classes of another shape: a storage says
        // at +8 how long it is (nalezy.md, F-0026).
        uint32_t size = c.size;
        if (!c.ok) {
            const uint32_t length = peek<uint32_t>(node.at + 8), room = peek<uint32_t>(node.at + 0xC);
            size = 0x20 + (length > 0 && length <= 512 && room <= 512 ? 8 * length : 0);
        }
        std::vector<uint8_t> bytes(8 + size);
        if (!vmod::safe_read(static_cast<uintptr_t>(node.at), bytes.data(), bytes.size())) {
            bytes.resize(0x18);
            if (!vmod::safe_read(static_cast<uintptr_t>(node.at), bytes.data(), bytes.size())) continue;
        }
        text += "#" + std::to_string(n) + " " + (c.ok ? hex(c.type, "%08llX") : std::string("?")) + " 0x" + hex(size);
        for (size_t at = 8; at + 4 <= bytes.size(); at += 4) {
            uint32_t v = 0;
            std::memcpy(&v, bytes.data() + at, 4);
            if (at % 8 == 0 && at + 8 <= bytes.size()) {
                uint64_t p = 0;
                std::memcpy(&p, bytes.data() + at, 8);
                uint64_t first = 0;
                if (p > 0xFFFFFFFF && (p >> 47) == 0 && vmod::safe_read(static_cast<uintptr_t>(p), first)) {
                    std::string shown = letters(p);
                    if (shown.empty() && (p & 7) == 0) {
                        if (const size_t k = add(p, node.depth + 1, node.strange); k != SIZE_MAX) shown = "#" + std::to_string(k);
                    } else if (!shown.empty()) {
                        shown = "\"" + shown + "\"";
                    }
                    text += " +" + hex(at, "%02llX") + "=" + (shown.empty() ? "@" + hex(p) : shown);
                    at += 4;
                    continue;
                }
            }
            if (v) text += " +" + hex(at, "%02llX") + "=" + hex(v);
        }
        for (uint64_t in = 8; in <= 0x20; in += 4) {
            if (const std::string inside = letters(node.at + in); !inside.empty()) {
                text += " says \"" + inside + "\"";
                break;
            }
        }
        text += "\n";
    }
    return text;
}

bool start(const native::Bound& appended, const native::Bound& changed) {
    for (const native::Bound* b : {&appended, &changed}) {
        if (!b->ok()) {
            VWARN("menus cannot be watched: %s: %s", b->spec->name, b->error.c_str());
            return false;
        }
    }
    if (appended.steal == 0 || changed.steal == 0) {
        VWARN("menus cannot be watched: another mod watches them");
        return false;
    }
    for (const auto& [bound, handler] : {std::pair{&appended, &on_appended}, {&changed, &on_changed}}) {
        const auto hooked = vmod::hook_entry_args(bound->address, bound->steal, handler);
        if (!hooked.ok) {
            VWARN("menus cannot be watched: %s: %s", bound->spec->name, hooked.error.c_str());
            return false;
        }
    }
    VLOG("menus are watched: go into the auto shop and look through its menus");
    return true;
}

void snapshots(const std::filesystem::path& folder) {
    static int taken = 0;
    static uint64_t done = 0, looked = 0;
    static std::string last;
    const uint64_t filled = g_filled_at.load(), now = GetTickCount64();
    // After each change, and now and then between them: a row that is chosen
    // may change without a word. Three minutes after the last change the
    // player is taken to have left.
    const bool news = filled != done && now - filled >= 500;
    const bool again = filled != 0 && now - looked >= 1200 && now - filled < 180'000;
    if (taken >= kMostPictures || (!news && !again)) return;
    if (news) done = filled;
    looked = now;
    std::vector<uint64_t> roots;
    for (const auto& root : g_roots) {
        const uint64_t at = root.load();
        if (at && of_shop(class_of(at).type)) roots.push_back(at);
    }
    if (roots.empty()) return;
    std::string text = graph(roots);
    if (text == last) return;
    last = std::move(text);
    std::error_code ec;
    std::filesystem::create_directories(folder, ec);
    char name[32];
    std::snprintf(name, sizeof name, "menu-%03d", ++taken);
    vmod::write_file_atomic(folder / (std::string(name) + ".txt"), last);
    VLOG("menu: written down as %s", name);
    const HWND window = vmod::find_game_window(nullptr);
    if (!window || GetForegroundWindow() != window) return;
    vmod::save_window_picture(window, folder / (std::string(name) + ".png"));
}

}  // namespace watch
