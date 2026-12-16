#include "shoprow.h"

#include <atomic>
#include <cstdio>
#include <cstring>
#include <iterator>

#include <windows.h>

#include "vmod/hook.h"
#include "vmod/log.h"
#include "vmod/util.h"

namespace row {

namespace native = vmod::native;

namespace {

// ---- the shop's objects (recorded 2026-12-16, docs/BRAKES.md) ---------------------

constexpr uint32_t kPage = 0x4CA5E11C;      // what the interface shows
constexpr uint32_t kView = 0x4CE6E886;      // page +110; gone when the menu closes
constexpr uint32_t kMenu = 0x099079A7;      // the script's side of it
constexpr uint32_t kPlace = 0x890CF2DF;     // where in the tree the player is
constexpr uint32_t kNode = 0x361EB4EB;      // of the tree
constexpr uint32_t kKey = 0xC0B45AFB;       // a node's names
constexpr uint32_t kRows = 0x937D990F;      // the rows on the screen
constexpr uint32_t kRow = 0xC06E7187;
constexpr uint32_t kBottom = 0x0D7AE62C;    // the text at the bottom

constexpr uint32_t kPerformance = 0x784F9A50;  // joaat("menu_mod_shop_performance")
constexpr uint32_t kMostNodes = 32;

// ---- memory ----------------------------------------------------------------------

Places g_places;
const native::Bound* g_changed = nullptr;
uint64_t g_page = 0;  // the job's alone
thread_local bool g_telling = false;

/// The fields that changed and were not looked at yet. The interface announces
/// hundreds in a burst when the shop opens, and the hook must not take long: the
/// job looks at them. One that is overwritten is lost, others follow.
constexpr uint32_t kFields = 4096;
std::atomic<uint64_t> g_fields[kFields];
std::atomic<uint32_t> g_field_count{0};
uint32_t g_field_seen = 0;

template <class T>
T peek(uint64_t address) {
    T value{};
    if (address < 0x10000 || (address >> 47) != 0 || !vmod::safe_read(static_cast<uintptr_t>(address), value)) return T{};
    return value;
}
template <class T>
void poke(uint64_t address, T value) { *reinterpret_cast<volatile T*>(address) = value; }

bool is(uint64_t object, uint32_t type) { return object && (object & 7) == 0 && peek<uint32_t>(peek<uint64_t>(object) + 0x18) == type; }
/// The object `type` that a field points at, or 0.
uint64_t follow(uint64_t field, uint32_t type) {
    const uint64_t to = peek<uint64_t>(field);
    return is(to, type) ? to : 0;
}

/// As the game's own code stores a reference: an old object that now points at
/// a young one is noted, or the next collection would miss it.
void store_reference(uint64_t slot, uint64_t value) {
    poke(slot, value);
    if (!g_places.card_table) return;
    const uint64_t young = peek<uint64_t>(g_places.young_start), heap = peek<uint64_t>(g_places.heap_start),
                   cards = peek<uint64_t>(g_places.card_table);
    if (young && cards && value >= young && value <= young + 0x1FFFFF && slot >= heap && slot - heap < 0x1000000) {
        poke<uint8_t>(cards + ((slot - heap) >> 9), 1);
    }
}

void tell(uint64_t field) {
    g_telling = true;
    native::Call call(*g_changed);
    call.u64(field).quiet().run();
    g_telling = false;
}
/// Writes a number into a field and tells the interface. True when it was another.
bool put(uint64_t field, uint32_t value) {
    if (peek<uint32_t>(field) == value) return false;
    poke(field, value);
    tell(field);
    return true;
}

// ---- texts of our own ----------------------------------------------------------------

/// What the game's lookup answers with.
struct TextRecord {
    void* vtable;
    const char* text;
};
struct Text {
    uint32_t hash;
    TextRecord record;
};
// Never freed: the game may hold on to one.
constexpr uint32_t kMostTexts = 128;
Text* g_texts[kMostTexts];
std::atomic<uint32_t> g_text_count{0};
std::atomic<void*> g_text_vtable{nullptr};

using TextLookup = const TextRecord* (*)(void* handle, uint32_t hash, uint8_t flag, void* out);
TextLookup g_lookup = nullptr;

/// The game's own (or VodkaShop's, which stands before it) runs first. Any thread.
const TextRecord* lookup(void* handle, uint32_t hash, uint8_t flag, void* out) {
    const TextRecord* found = g_lookup(handle, hash, flag, out);
    if (found) {
        if (!g_text_vtable.load(std::memory_order_relaxed)) g_text_vtable = found->vtable;
        return found;
    }
    void* vtable = g_text_vtable.load(std::memory_order_relaxed);
    if (!vtable || hash == 0) return nullptr;
    for (uint32_t k = g_text_count.load(std::memory_order_acquire); k-- > 0;) {
        if (g_texts[k]->hash != hash) continue;
        g_texts[k]->record.vtable = vtable;
        return &g_texts[k]->record;
    }
    return nullptr;
}

uint32_t hash_of(const std::string& text) { return vmod::joaat("vodkabrakes:" + text); }

/// The number the game may ask for this text by; 0 when there are too many.
/// In the job only: one thread at a time.
uint32_t text_of(const std::string& text) {
    const uint32_t hash = hash_of(text), count = g_text_count.load();
    for (uint32_t k = 0; k < count; ++k) {
        if (g_texts[k]->hash == hash) return hash;
    }
    if (count == kMostTexts) return 0;
    char* copy = new char[text.size() + 1];
    std::memcpy(copy, text.c_str(), text.size() + 1);
    g_texts[count] = new Text{hash, {nullptr, copy}};
    g_text_count.store(count + 1, std::memory_order_release);
    return hash;
}
bool ours(uint32_t hash) {
    for (uint32_t k = g_text_count.load(); k-- > 0;) {
        if (g_texts[k]->hash == hash) return true;
    }
    return false;
}

/// Says each thing once in a run.
void once(int which, const char* text) {
    static std::atomic<uint32_t> said{0};
    if (!(said.fetch_or(1u << which) & (1u << which))) native::trace("auto shop: %s", text);
}

/// The page that holds one of the fields that changed, the latest of them.
void find_page() {
    constexpr uint32_t kBefore = 0x110;  // a field may be so far behind the page's start
    constexpr uint32_t kAtOnce = 200;
    static uint64_t page_class = 0;      // known from the first page on
    static uint64_t others[512] = {};    // until then: what turned out to be something else
    const uint32_t count = g_field_count.load(std::memory_order_acquire);
    if (count - g_field_seen > kFields) g_field_seen = count - kFields;
    uint64_t last = 0;
    for (uint32_t n = 0; g_field_seen != count && n < kAtOnce; ++n) {
        const uint64_t field = g_fields[g_field_seen++ % kFields].load(std::memory_order_relaxed) & ~uint64_t{7};
        if (field == last || field < 0x10000 + kBefore) continue;
        last = field;
        uint64_t cells[kBefore / 8 + 1] = {};
        const uint64_t from = field - kBefore;
        const bool whole = vmod::safe_read(static_cast<uintptr_t>(from), cells, sizeof cells);
        for (uint32_t k = kBefore / 8; k > 0; --k) {  // at 0 the field would be behind the page's end
            const uint64_t cls = whole ? cells[k] : peek<uint64_t>(from + 8 * k);
            if (page_class ? cls != page_class : (cls < 0x10000 || (cls & 7) != 0 || (cls >> 47) != 0)) continue;
            if (!page_class) {
                uint64_t& other = others[(cls >> 3) % std::size(others)];
                if (other == cls) continue;
                if (peek<uint32_t>(cls + 0x18) != kPage) {
                    other = cls;
                    continue;
                }
                page_class = cls;
            }
            const uint64_t page = from + 8 * k;
            if (g_page != page) native::trace("auto shop: the menu's page is at %llX", static_cast<unsigned long long>(page));
            g_page = page;
            break;
        }
    }
}

/// How the menu is drawn, whenever it is another than before: for finding out
/// why a row is missing.
void note(uint32_t tab, uint32_t all, uint32_t slot, uint64_t place, uint32_t rows) {
    const uint64_t list = peek<uint64_t>(place + 0x38), storage = peek<uint64_t>(list + 8);
    const uint32_t count = peek<uint32_t>(list + 0x10);
    char drawn[96] = "";
    for (uint32_t k = 0, at = 0; k < count && k < 16 && at < 80; ++k) {
        at += std::snprintf(drawn + at, sizeof drawn - at, " %u", peek<uint32_t>(storage + 0x28 + 4ull * k));
    }
    char text[200];
    std::snprintf(text, sizeof text, "tab %u on the screen with %u rows (places%s), ours is %u, %u could be seen", tab, rows, drawn, slot, all);
    static std::string before;
    static int said = 0;
    if (before == text || ++said > 200) return;
    before = text;
    native::trace("auto shop: %s", text);
}

struct Node {
    uint64_t at = 0;
    uint32_t name = 0, about = 0;
    bool visible = false;
};
bool read_node(uint64_t at, Node& node) {
    if (!is(at, kNode)) return false;
    const uint64_t key = follow(at + 0x10, kKey);
    if (!key) return false;
    node = {at, peek<uint32_t>(key + 8), peek<uint32_t>(key + 0x14), peek<uint8_t>(at + 0x30) != 0};
    return true;
}

}  // namespace

Places places(const vmod::Title& title, std::string* why) {
    // The lookup's first instructions; VodkaShop's jump may lie over the first six bytes.
    static constexpr uint8_t kStart[] = {0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x78};
    constexpr uintptr_t kLookup = 0x37580D0;
    Places p;
    uint8_t there[sizeof kStart] = {};
    const bool read = title.size > kLookup + sizeof there && vmod::safe_read(title.base + kLookup, there, sizeof there);
    if (!read || std::memcmp(there + 6, kStart + 6, sizeof there - 6) != 0 || (there[0] != 0xE9 && std::memcmp(there, kStart, 6) != 0)) {
        if (why) *why = "the game's text lookup is not where this build has it";
        return p;
    }
    p.text_lookup = title.base + kLookup;
    p.young_start = title.base + 0xABCE178;
    p.heap_start = title.base + 0xABCE1E8;
    p.card_table = title.base + 0xABCE1F8;
    return p;
}

bool start(const Places& places, const native::Bound& changed) {
    g_places = places;
    g_changed = &changed;
    uint8_t first = 0;
    vmod::safe_read(places.text_lookup, first);
    void** original = reinterpret_cast<void**>(&g_lookup);
    void* detour = reinterpret_cast<void*>(&lookup);
    const vmod::HookResult hooked = first == 0xE9 ? vmod::hook_over(places.text_lookup, detour, original)
                                                  : vmod::hook_replace(places.text_lookup, 6, detour, original);
    if (!hooked.ok) {
        VWARN("auto shop: no texts of our own: %s", hooked.error.c_str());
        return false;
    }
    VLOG("auto shop: brakes are for sale on the Performance page%s", first == 0xE9 ? " (our texts stand behind VodkaShop's)" : "");
    return true;
}

void on_changed(uint64_t field) {
    if (g_telling) return;
    g_fields[g_field_count.fetch_add(1, std::memory_order_acq_rel) % kFields].store(field, std::memory_order_relaxed);
}

Seen step(const std::string& line) {
    Seen seen;
    find_page();
    const uint64_t page = g_page;
    if (!is(page, kPage)) return seen;
    const uint64_t view = follow(page + 0x110, kView);
    const uint64_t menu = follow(peek<uint64_t>(view + 0x38) + 0x28, kMenu);
    const uint64_t place = follow(menu + 0x48, kPlace);
    Node top;
    if (!view || !menu || !place || !read_node(peek<uint64_t>(place + 0x18), top)) return seen;
    seen.open = true;

    // On the page of one part the place is that part: nothing of ours is there.
    const uint64_t pages = peek<uint64_t>(top.at + 0x18);
    const uint32_t page_count = peek<uint32_t>(pages + 8);
    if (page_count == 0 || page_count > kMostNodes) return seen;
    Node performance;
    uint32_t tab = 0;
    for (;; ++tab) {
        if (tab == page_count) return seen;
        if (read_node(peek<uint64_t>(pages + 0x28 + 8ull * tab), performance) && performance.name == kPerformance) break;
    }

    const uint64_t places = peek<uint64_t>(performance.at + 0x18);
    const uint32_t count = peek<uint32_t>(places + 8);
    if (count == 0 || count > kMostNodes || peek<uint32_t>(places + 0xC) != count) return seen;
    Node nodes[kMostNodes];
    uint32_t slot = count, donor = count;  // `count`: none
    for (uint32_t k = 0; k < count; ++k) {
        if (!read_node(peek<uint64_t>(places + 0x28 + 8ull * k), nodes[k])) return seen;
        for (uint32_t j = 0; j < k; ++j) {
            // By name: coming back from a part's page the script makes that
            // part's node anew.
            if (nodes[j].name == nodes[k].name) slot = k, donor = j;
        }
    }
    if (slot == count) {
        for (uint32_t k = 0; k < count; ++k) {
            if (nodes[k].visible) donor = k;
        }
        if (donor == count) return seen;
        for (uint32_t k = donor + 1; k < count; ++k) slot = k;
        if (slot == count) {
            once(0, "this vehicle has every upgrade there is: no place for the brakes");
            return seen;
        }
        store_reference(places + 0x28 + 8ull * slot, nodes[donor].at);
        nodes[slot] = nodes[donor];
        native::trace("auto shop: the brakes are on the Performance page, at place %u of %u", slot, count);
    } else if (nodes[slot].at != nodes[donor].at) {
        store_reference(places + 0x28 + 8ull * slot, nodes[donor].at);
        nodes[slot] = nodes[donor];
    }

    if (!nodes[slot].visible) return seen;
    uint32_t mine = 0, all = 0;
    for (uint32_t k = 0; k < count; ++k) {
        if (!nodes[k].visible) continue;
        if (k < slot) ++mine;
        ++all;
    }
    const uint64_t rows = follow(view + 0x10, kRows), shown = peek<uint64_t>(rows + 8);
    const uint32_t on = peek<uint32_t>(place + 0x20);
    note(on, all, slot, place, peek<uint32_t>(rows + 0x10));
    // Which row of the screen it is, if this is the page on the screen.
    if (peek<uint8_t>(page + 0x38) == 0 || on != tab) return seen;
    if (!rows || peek<uint32_t>(rows + 0x10) != all || peek<uint32_t>(shown + 8) < all) return seen;
    const uint64_t row = follow(shown + 0x28 + 8ull * mine, kRow);
    if (!row) return seen;
    const uint32_t name = text_of("Brakes"), was = peek<uint32_t>(row + 0x0C), label = peek<uint32_t>(row + 0x94);
    if ((was != name && was != nodes[donor].name) || (label != name && label != nodes[donor].name)) return seen;
    put(row + 0x0C, name);
    put(row + 0x94, name);
    seen.shown = true;
    once(2, "its row is on the screen");

    const uint32_t chosen = peek<uint32_t>(place + 0x24);
    seen.focused = chosen == slot;
    const uint64_t bottom = follow(page + 0xF8, kBottom);
    if (!bottom) return seen;
    if (seen.focused) {
        once(3, "its row is chosen");
        if (const uint32_t text = text_of(line)) put(bottom + 0x2C, text);
    } else if (chosen < count && ours(peek<uint32_t>(bottom + 0x2C))) {
        // The script sees no difference between our row and the one it was
        // made from, and may leave our text there.
        put(bottom + 0x2C, nodes[chosen].about);
    }
    return seen;
}

}  // namespace row
