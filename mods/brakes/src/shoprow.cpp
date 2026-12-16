#include "shoprow.h"

#include <algorithm>
#include <atomic>
#include <cstdio>
#include <cstring>
#include <iterator>
#include <optional>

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
constexpr uint32_t kAllNodes = 0x10119F0B;  // the script's plan of the menu: every node by its name
constexpr uint32_t kRows = 0x937D990F;      // the rows on the screen
constexpr uint32_t kRow = 0xC06E7187;
constexpr uint32_t kDrawn = 0x67499AB9;     // a list of numbers: which places are the rows
constexpr uint32_t kBottom = 0x0D7AE62C;    // the text at the bottom; on a part's page all about that part
constexpr uint32_t kText = 0xA37B6922;      // a text that was looked up; +18 is what was found

constexpr uint32_t kWheels = 0xA8994901;       // joaat("menu_mod_shop_wheels")
constexpr uint32_t kPerformance = 0x784F9A50;  // joaat("menu_mod_shop_performance")
constexpr uint32_t kCalipers = 0x50D7E3FE;     // the last row of Wheels: our row is made from it,
constexpr uint32_t kEngine = 0x4F831ED0;       // or, when its page is not what we can use, from this one
/// Places on the Wheels page that were hidden on every vehicle seen. The first has nothing in it.
constexpr uint32_t kFree[] = {0x39D5E253, 0x08DE36EB};
constexpr uint32_t kMostNodes = 32;

// A part's page shows these for the part the vehicle has.
constexpr uint32_t kApplied = 0x638A4C19;  // the text "Applied"
constexpr uint32_t kTickFile = 0xE0D7040F, kTick = 0x3DBC53CC;  // the picture before it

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
template <class T = uint32_t>
bool put(uint64_t field, T value) {
    if (peek<T>(field) == value) return false;
    poke<T>(field, value);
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
constexpr uint32_t kMostTexts = 256;
Text* g_texts[kMostTexts];
std::atomic<uint32_t> g_text_count{0};
std::atomic<void*> g_text_vtable{nullptr};

using TextLookup = const TextRecord* (*)(void* handle, uint32_t hash, uint8_t flag, void* out);
TextLookup g_lookup = nullptr;

const TextRecord* own_text(uint32_t hash) {
    void* vtable = g_text_vtable.load(std::memory_order_relaxed);
    if (!vtable || hash == 0) return nullptr;
    for (uint32_t k = g_text_count.load(std::memory_order_acquire); k-- > 0;) {
        if (g_texts[k]->hash != hash) continue;
        g_texts[k]->record.vtable = vtable;
        return &g_texts[k]->record;
    }
    return nullptr;
}

// The title of a part's page is looked up once, when the script opens it: by the
// name of the part our row was made from. At that moment, and only for a page
// opened from our row, the answer is our name.
std::atomic<uint32_t> g_rename{0};     // that part's name while our row is chosen, or 0
std::atomic<uint32_t> g_rename_to{0};  // our name
std::atomic<uint32_t> g_asked{0};      // how often it was asked for meanwhile
std::atomic<bool> g_quiet{false};      // nobody asks for it just to draw the list

std::atomic<uint64_t> g_pressed{0};    // when Select was last down, by GetTickCount64

/// The script may act on the key's way up, and takes a moment.
bool select_down() {
    if (((GetAsyncKeyState(VK_SPACE) | GetAsyncKeyState(VK_RETURN)) & 0x8000) != 0) g_pressed = GetTickCount64();
    return GetTickCount64() - g_pressed.load() < 700;
}

/// The game's own (or VodkaShop's, which stands before it) runs first. Any thread.
const TextRecord* lookup(void* handle, uint32_t hash, uint8_t flag, void* out) {
    const TextRecord* found = g_lookup(handle, hash, flag, out);
    if (!found) return own_text(hash);
    if (!g_text_vtable.load(std::memory_order_relaxed)) g_text_vtable = found->vtable;
    if (hash != 0 && hash == g_rename.load(std::memory_order_relaxed)) {
        ++g_asked;
        if (g_quiet.load() || select_down()) {
            if (const TextRecord* ours = own_text(g_rename_to.load())) return ours;
        }
    }
    return found;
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

/// The places of the open tab that are rows on the screen, in their order. The
/// nodes' own marks do not tell: from the second time the menu opens in a run
/// every one of them says it can be seen.
struct Drawn {
    uint32_t count = 0;
    uint32_t places[kMostNodes] = {};
    /// The row of this place, or `count`.
    uint32_t row_of(uint32_t which) const {
        uint32_t k = 0;
        while (k < count && places[k] != which) ++k;
        return k;
    }
};
Drawn read_drawn(uint64_t place) {
    Drawn d;
    const uint64_t numbers = follow(place + 0x38, kDrawn), storage = peek<uint64_t>(numbers + 8);
    const uint32_t count = peek<uint32_t>(numbers + 0x10);
    if (!numbers || count > kMostNodes || peek<uint32_t>(storage + 8) < count) return d;
    d.count = count;
    for (uint32_t k = 0; k < count; ++k) d.places[k] = peek<uint32_t>(storage + 0x28 + 4ull * k);
    return d;
}

/// How the menu is drawn, whenever it is another than before: for finding out
/// why a row is missing.
void note(uint32_t tab, uint32_t slot, const Drawn& d, uint32_t rows) {
    char places[96] = "";
    for (uint32_t k = 0, at = 0; k < d.count && at < 80; ++k) at += std::snprintf(places + at, sizeof places - at, " %u", d.places[k]);
    char text[200];
    std::snprintf(text, sizeof text, "tab %u on the screen with %u rows (places%s), ours is %u", tab, rows, places, slot);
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

/// The children of a node. False when anything about them is odd.
struct Children {
    uint64_t list = 0;
    uint32_t count = 0;
    Node nodes[kMostNodes];
    uint64_t slot_at(uint32_t k) const { return list + 0x28 + 8ull * k; }
    /// The first and the last place with this name, or `count`.
    uint32_t find(uint32_t name) const {
        uint32_t k = 0;
        while (k < count && nodes[k].name != name) ++k;
        return k;
    }
    uint32_t last(uint32_t name) const {
        for (uint32_t k = count; k-- > 0;) {
            if (nodes[k].name == name) return k;
        }
        return count;
    }
};
bool read_children(uint64_t node, Children& c) {
    c.list = peek<uint64_t>(node + 0x18);
    c.count = peek<uint32_t>(c.list + 8);
    if (c.count == 0 || c.count > kMostNodes || peek<uint32_t>(c.list + 0xC) != c.count) return false;
    for (uint32_t k = 0; k < c.count; ++k) {
        if (!read_node(peek<uint64_t>(c.slot_at(k)), c.nodes[k])) return false;
    }
    return true;
}

/// The node of the plan called `name`, or 0. A dictionary: entries of 0x18
/// bytes with the name at +8 and the node at +10.
uint64_t planned(uint64_t place, uint32_t name) {
    const uint64_t all = follow(place + 0x68, kAllNodes), entries = peek<uint64_t>(all + 0x10);
    const uint32_t count = std::min<uint32_t>(peek<uint32_t>(entries + 8), 2048);
    if (!all || count == 0) return 0;
    static uint64_t cells[3 * 2048];
    if (!vmod::safe_read(static_cast<uintptr_t>(entries + 0x28), cells, 24ull * count)) return 0;
    for (uint32_t k = 0; k < count; ++k) {
        if (static_cast<uint32_t>(cells[3 * k + 1]) != name) continue;
        Node node;
        return read_node(cells[3 * k + 2], node) && node.name == name ? node.at : 0;
    }
    return 0;
}

/// Our place on the Wheels page, or `count`. Before it is ours: one of a part
/// that no vehicle was seen to have. Afterwards: the Calipers that are not the
/// last ones, or an engine among the wheels.
uint32_t our_place(const Children& c) {
    const uint32_t home = c.last(kCalipers);
    for (uint32_t k = 0; k < c.count; ++k) {
        if (c.nodes[k].name == kEngine || (c.nodes[k].name == kCalipers && k != home)) return k;
    }
    for (const uint32_t name : kFree) {
        if (const uint32_t k = c.find(name); k != c.count) return k;
    }
    return c.count;
}

/// The same change in the script's plan. False when that is not laid out as the page is.
bool put_in_plan(uint64_t place, uint32_t slot, uint32_t was, uint32_t donor) {
    static Children plan;  // the job's alone
    const uint64_t page = planned(place, kWheels), part = planned(place, donor);
    if (!page || !part || !read_children(page, plan) || slot >= plan.count) return false;
    if (plan.nodes[slot].name == donor) return true;
    if (plan.nodes[slot].name != was) return false;
    store_reference(plan.slot_at(slot), part);
    return true;
}

/// The page's nodes as they are, for finding out why a row is missing.
void list(const char* what, const Children& c) {
    char text[300];
    int at = std::snprintf(text, sizeof text, "auto shop: %s:", what);
    for (uint32_t k = 0; k < c.count && at < 270; ++k) at += std::snprintf(text + at, sizeof text - at, " %08X%s", c.nodes[k].name, c.nodes[k].visible ? "+" : "");
    native::trace("%s", text);
}

// ---- the page of the brakes ------------------------------------------------------------

/// The visit to the page that was opened from our row. The job's alone.
struct Visit {
    uint32_t part = 0;      // the part our row was made from, while our row is or was the chosen one
    bool titled = false;    // the title was looked up
    bool taken = false;     // the page shows ours
    bool given_up = false;  // the shop's own part was turned: the page is the shop's
    uint64_t since = 0;            // when the page was first seen
    uint32_t name = 0, index = 0;  // what the shop showed
    bool wrote = false;            // our price is there
    uint32_t wrote_price = 0;
    int64_t asks = -1;             // the shop's price of the caliper on the wheel
};
Visit g_visit;
bool g_spare = false;  // the page of the calipers was not one we can use
uint64_t g_bare = 0;   // the places of a vehicle that can have no other calipers

/// Our row is chosen in the list, or not.
void choose(bool ours_chosen, uint32_t part) {
    static uint64_t since = 0;
    static uint32_t asked = 0;
    const uint64_t now = GetTickCount64();
    if (g_visit.titled) g_pressed = 0;  // back from the page: the next Select counts
    g_visit = {};
    if (!ours_chosen) {
        g_rename = 0;
        g_quiet = false;
        return;
    }
    g_visit.part = part;
    if (g_rename.load() != part) {
        g_rename_to = text_of("Brakes");
        g_rename = part;
        since = now;
    }
    if (const uint32_t count = g_asked.load(); count != asked) {
        asked = count;
        since = now;
    }
    g_quiet = now - since >= 300;
    select_down();  // notes the key
}

/// The page is open and its title was looked up as the part's own: the letters
/// that were found are swapped for ours, as the lookup would have answered.
void retitle(uint64_t page, uint64_t found) {
    const TextRecord* ours = own_text(text_of("Brakes"));
    if (!ours || peek<uint32_t>(found + 0x08) != 1) return;  // somebody else holds it too
    poke(found + 0x10, reinterpret_cast<uint64_t>(ours->text));
    tell(page + 0x20);
}

/// Shows `text` where the shop has a text's number and, for some, the text as it
/// was looked up: without the latter the number counts.
void put_text(uint64_t number, uint64_t looked_up, const std::string& text) {
    const uint32_t hash = text_of(text);
    if (hash == 0) return;
    if (peek<uint64_t>(looked_up) != 0) {
        poke<uint64_t>(looked_up, 0);
        tell(looked_up);
    }
    put(number, hash);
}

/// The script put another caliper on the wheel and wrote what it is; our text
/// goes over it in a moment.
void note_caliper(uint64_t bottom, uint32_t name, const Seen& seen) {
    Visit& v = g_visit;
    v.asks = peek<uint8_t>(bottom + 0x38) != 0 ? static_cast<int64_t>(peek<uint32_t>(bottom + 0x3C)) : -1;
    v.wrote = false;
    static uint32_t told[64] = {};
    uint32_t& before = told[name % std::size(told)];
    if (before == name) return;
    before = name;
    const uint64_t found = peek<uint64_t>(follow(bottom + 0x10, kText) + 0x18);
    char text[48] = {};
    if (found && peek<uint32_t>(found + 0x28) == name) vmod::safe_read(static_cast<uintptr_t>(peek<uint64_t>(found + 0x10)), text, sizeof text - 1);
    native::trace("auto shop: caliper %u of %u is %08X \"%s\", price %lld, %08X", seen.caliper, seen.calipers, name, text, static_cast<long long>(v.asks),
                  peek<uint32_t>(bottom + 0x70));
}

/// True while the page is ours.
bool show_page(uint64_t page, uint64_t place, const std::optional<garage::Page>& offer, Seen& seen) {
    Visit& v = g_visit;
    if (v.given_up) return false;
    if (!v.titled) {
        const uint64_t found = peek<uint64_t>(follow(page + 0x20, kText) + 0x18);
        if (found && peek<uint32_t>(found + 0x28) == v.part) {
            v.titled = true;
            g_rename = 0;
            g_quiet = false;
            char title[24] = {};
            vmod::safe_read(static_cast<uintptr_t>(peek<uint64_t>(found + 0x10)), title, sizeof title - 1);
            native::trace("auto shop: the page opened from our row is called \"%s\" (asked %u times)", title, g_asked.load());
            if (std::strcmp(title, "Brakes") != 0) retitle(page, found);
        }
    }
    const uint64_t bottom = follow(page + 0xF8, kBottom), now = GetTickCount64();
    if (v.since == 0) v.since = now;
    const uint32_t name = peek<uint32_t>(bottom + 0x08), index = peek<uint32_t>(bottom + 0xF0);
    const bool calipers = v.part == kCalipers;
    if (calipers) {
        // Its places are numbered -1, -2 and so on; the place says which is on the wheel.
        const Drawn drawn = read_drawn(place);
        const uint32_t row = drawn.row_of(peek<uint32_t>(place + 0x24));
        if (row < drawn.count) seen.caliper = row + 1, seen.calipers = drawn.count;
    }
    if (!v.taken) {
        // The shop begins with the part the vehicle has: Select does nothing there.
        // The calipers are a row of colours: that page has no "2 of 3" of its own,
        // what stands there is left from another page, or nothing.
        if (name == 0 || ours(name) || (index == 0 && !calipers) || !offer) {
            v.given_up = now - v.since > 2000;
            if (!v.given_up) return true;
            native::trace("auto shop: the page shows %08X, %u, %08X: it stays the shop's", name, index, peek<uint32_t>(bottom + 0x70));
            if (calipers) {
                g_spare = true;
                native::trace("auto shop: from now on the row opens the engine's page");
            }
            return false;
        }
        v.taken = true;
        v.name = name;
        v.index = index;
        native::trace("auto shop: its page is open (the shop shows %08X, %u of %u, %08X)", name, index, peek<uint32_t>(bottom + 0xF4), peek<uint32_t>(bottom + 0x70));
    } else if (name != v.name && !ours(name) && !calipers) {
        v.given_up = true;
        native::trace("auto shop: the shop's own part was turned (a pad?): the page is the shop's");
        return false;
    }
    if (calipers) {
        if (name != 0 && !ours(name)) note_caliper(bottom, name, seen);
        else if (v.wrote && peek<uint32_t>(bottom + 0x3C) != v.wrote_price) v.asks = peek<uint32_t>(bottom + 0x3C);  // it came later
        seen.caliper_price = v.asks;
    }
    if (!offer) return true;
    put_text(bottom + 0x08, bottom + 0x10, offer->name);
    put_text(bottom + 0x2C, bottom + 0x30, offer->about);
    put<uint8_t>(bottom + 0x29, 1);
    v.wrote = true;
    v.wrote_price = static_cast<uint32_t>(std::max<int64_t>(offer->price, 0));
    put(bottom + 0x3C, v.wrote_price);
    put<uint8_t>(bottom + 0x38, offer->price >= 0);
    put(bottom + 0x60, offer->applied ? kTickFile : 0u);
    put(bottom + 0x64, offer->applied ? kTick : 0u);
    put<uint8_t>(bottom + 0x68, offer->applied);
    if (offer->applied) put(bottom + 0x70, kApplied);
    else put_text(bottom + 0x70, bottom + 0x78, offer->status);
    put(bottom + 0xF0, offer->at);
    put(bottom + 0xF4, offer->of);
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
    VLOG("auto shop: brakes are for sale on the Wheels page%s", first == 0xE9 ? " (our texts stand behind VodkaShop's)" : "");
    return true;
}

void on_changed(uint64_t field) {
    if (g_telling) return;
    g_fields[g_field_count.fetch_add(1, std::memory_order_acq_rel) % kFields].store(field, std::memory_order_relaxed);
}

Seen step(const Offer& offer) {
    Seen seen;
    find_page();
    const uint64_t page = g_page;
    if (!is(page, kPage)) return seen;
    const uint64_t view = follow(page + 0x110, kView);
    const uint64_t menu = follow(peek<uint64_t>(view + 0x38) + 0x28, kMenu);
    const uint64_t place = follow(menu + 0x48, kPlace);
    Node top;
    if (!view || !menu || !place || !read_node(peek<uint64_t>(place + 0x18), top)) {
        if (!view) choose(false, 0);
        return seen;
    }
    seen.open = true;

    // On the page of one part the place is that part.
    if (g_visit.part != 0 && top.name == g_visit.part) {
        seen.page = show_page(page, place, offer.page, seen);
        return seen;
    }
    static Children tabs, here, engines;  // the job's alone
    if (!read_children(top.at, tabs)) return seen;
    const uint32_t tab = tabs.find(kWheels);
    if (tab == tabs.count || !read_children(tabs.nodes[tab].at, here)) return seen;

    // The script finds out which parts the vehicle can have when the tab is
    // opened, from its plan of the menu and from this tree, where until then
    // every place is hidden. Ours has to be in both before.
    const uint32_t count = here.count, slot = our_place(here), home = here.last(kCalipers);
    const auto& nodes = here.nodes;
    const uint32_t on = peek<uint32_t>(place + 0x20);
    const Drawn drawn = read_drawn(place);
    if (slot == count) {
        once(5, "no free place on the Wheels page: no row");
        return seen;
    }
    if (on == tab && drawn.count != 0 && home != count && nodes[slot].name == kCalipers && drawn.row_of(home) == drawn.count && drawn.row_of(slot) == drawn.count) {
        g_bare = here.list;
        once(7, "a vehicle without calipers to choose: the row is there when the page is opened again");
    }
    Node donor;
    if (!g_spare && g_bare != here.list && home != count && home != slot) {
        donor = nodes[home];
    } else if (const uint32_t t = tabs.find(kPerformance); t != tabs.count && read_children(tabs.nodes[t].at, engines)) {
        if (const uint32_t k = engines.find(kEngine); k != engines.count) donor = engines.nodes[k];
    }
    if (!donor.at) {
        once(6, "no part whose page could be used: no row");
        return seen;
    }
    if (nodes[slot].name != donor.name) {
        const bool was_ours = nodes[slot].name == kCalipers || nodes[slot].name == kEngine;
        // A row on the screen is a part after all.
        if (!was_ours && on == tab && drawn.row_of(slot) != drawn.count) return seen;
        list("the page was", here);
        if (put_in_plan(place, slot, nodes[slot].name, donor.name)) native::trace("auto shop: the brakes are in the script's plan");
        else once(4, "the script's plan of the menu is not as expected");
        store_reference(here.slot_at(slot), donor.at);
        here.nodes[slot] = donor;
        native::trace("auto shop: the brakes are on the Wheels page, at place %u of %u, made from %08X", slot, count, donor.name);
    } else if (nodes[slot].at != donor.at && donor.visible && !nodes[slot].visible) {
        store_reference(here.slot_at(slot), donor.at);
        here.nodes[slot] = donor;
    }

    const uint32_t chosen = peek<uint32_t>(place + 0x24);
    // While the script goes over to a part's page no row is chosen: what was holds.
    if (on != tab || chosen < count) choose(on == tab && chosen == slot, donor.name);
    const uint64_t rows = follow(view + 0x10, kRows), shown = peek<uint64_t>(rows + 8);
    note(on, slot, drawn, peek<uint32_t>(rows + 0x10));
    if (on == tab) {
        static uint64_t listed = 0;
        if (listed != here.list) list("the page is", here);
        listed = here.list;
    }
    // Which row of the screen it is, if this is the page on the screen.
    if (peek<uint8_t>(page + 0x38) == 0 || on != tab) return seen;
    const uint32_t mine = drawn.row_of(slot);
    if (mine == drawn.count || !rows || peek<uint32_t>(rows + 0x10) != drawn.count || peek<uint32_t>(shown + 8) < drawn.count) return seen;
    const uint64_t row = follow(shown + 0x28 + 8ull * mine, kRow);
    if (!row) return seen;
    const uint32_t name = text_of("Brakes"), was = peek<uint32_t>(row + 0x0C), label = peek<uint32_t>(row + 0x94);
    if ((was != name && was != donor.name) || (label != name && label != donor.name)) return seen;
    put(row + 0x0C, name);
    put(row + 0x94, name);
    seen.shown = true;
    once(2, "its row is on the screen");

    seen.focused = chosen == slot;
    const uint64_t bottom = follow(page + 0xF8, kBottom);
    if (!bottom) return seen;
    if (seen.focused) {
        once(3, "its row is chosen");
        if (const uint32_t text = text_of(offer.line)) {
            put<uint8_t>(bottom + 0x29, 1);  // the rows of this page have no line of their own
            put(bottom + 0x2C, text);
        }
    } else if (chosen < count && ours(peek<uint32_t>(bottom + 0x2C))) {
        // The script sees no difference between our row and the one it was
        // made from, and may leave our text there.
        put(bottom + 0x2C, nodes[chosen].about);
        put<uint8_t>(bottom + 0x29, nodes[chosen].about != 0);
    }
    return seen;
}

}  // namespace row
