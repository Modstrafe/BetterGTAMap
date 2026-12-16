#include "gamebridge.h"

#include <algorithm>
#include <cstdio>
#include <cstring>
#include <iterator>
#include <mutex>
#include <new>
#include <optional>

#include <windows.h>

#include "vmod/hook.h"
#include "vmod/log.h"
#include "vmod/native.h"
#include "vmod/picture.h"
#include "vmod/util.h"

namespace gamebridge {

// ---- pure logic ----------------------------------------------------------------

Keys keys_of(const std::string& id) {
    Keys keys;
    keys.name = vmod::joaat("vodka:name:" + id);
    keys.place = vmod::joaat("vodka:place:" + id);
    const std::string picture = "vodka:picture:" + id;
    uint64_t halves[2] = {};
    vmod::native::murmur3_x64_128(picture.data(), picture.size(), 0, halves);
    keys.picture = halves[0] ^ (halves[1] << 1);
    // Zero means "none" everywhere.
    if (!keys.name) keys.name = 1;
    if (!keys.place) keys.place = 2;
    if (!keys.picture) keys.picture = 1;
    return keys;
}

uint32_t empty_text_hash() { return vmod::joaat("vodka:empty"); }

Decision decide(const PhoneEvent& event, const Shown& shown, uint64_t now_ms) {
    Decision d;
    if (event.channel != kPhoneChannel) return d;
    if (shown.sheet >= 0) {
        // While our sheet is up nothing reaches the script: it knows of no sheet.
        d.listing = shown.sheet;
        d.action = Action::Swallow;
        if (event.type != kEventSelect) {
            d.why = "the sheet is up";
        } else if (event.widget == kWidgetBack) {
            d.action = Action::CloseSheet;
        } else if (event.widget == kWidgetBuy) {
            if (shown.sheet_owned)
                d.why = "Buy on a listing that is owned already";
            else
                d.action = Action::Buy;
        } else if (event.widget == kWidgetDestination || event.widget == kWidgetMap) {
            d.action = Action::Go;
        } else {
            d.why = "an option that is not known";
        }
        return d;
    }
    if (event.type != kEventSelect || event.widget != kWidgetListings || shown.first < 0 || shown.count <= 0) return d;
    const int64_t index = event.index;
    if (index < shown.first || index >= int64_t{shown.first} + shown.count) return d;
    d.listing = static_cast<int>(index - shown.first);
    if (shown.sheet_closed_at && now_ms >= shown.sheet_closed_at && now_ms - shown.sheet_closed_at < kDebounceMs) {
        d.action = Action::Swallow;
        d.why = "the key press that closed the sheet";
        return d;
    }
    d.action = Action::OpenSheet;
    return d;
}

uint32_t room_needed(uint32_t count, uint32_t room, uint32_t wanted) {
    const uint64_t needed = uint64_t{count} + wanted;
    if (count == 0 || needed <= room) return room;
    return static_cast<uint32_t>((std::max)(needed, uint64_t{room} * 2));
}

Fit fit(uint32_t count, uint32_t room, uint32_t wanted) {
    Fit f;
    // Our listings are copies of the first one: an empty list gets none.
    if (count > 0 && count < room) f.add = (std::min)(wanted, room - count);
    f.left_out = wanted - f.add;
    return f;
}

const char* name_of(Action action) {
    switch (action) {
        case Action::Pass: return "pass";
        case Action::Swallow: return "swallow";
        case Action::OpenSheet: return "open sheet";
        case Action::CloseSheet: return "close sheet";
        case Action::Buy: return "buy";
        case Action::Go: return "go";
    }
    return "?";
}

// ---- the game ------------------------------------------------------------------

namespace {

namespace native = vmod::native;

constexpr const char* kBuild = "b99f876b74d4a77f";

unsigned long long ull(uint64_t value) { return static_cast<unsigned long long>(value); }

/// What a native is called with: the script's cells in, the cells out.
struct NativeContext {
    uint64_t* args;
    uint64_t* ret;
    int32_t argc;
    int32_t retc;
};
using Native = void (*)(NativeContext*);

/// A read that cannot fault: the game frees and moves its objects.
template <class T>
T peek(uint64_t address, T fallback = T{}) {
    T value{};
    if (address < 0x10000 || !vmod::safe_read(static_cast<uintptr_t>(address), value)) return fallback;
    return value;
}

template <class T>
T& at(uint64_t address) {
    return *reinterpret_cast<T*>(static_cast<uintptr_t>(address));
}

bool bytes_match(uintptr_t address, const char* expected) {
    auto pattern = vmod::parse_pattern(expected);
    if (!pattern) return false;
    std::vector<uint8_t> there(pattern->bytes.size());
    if (!vmod::safe_read(address, there.data(), there.size())) return false;
    return std::memcmp(there.data(), pattern->bytes.data(), there.size()) == 0;
}

// The title's functions and objects (build 1.0.2.1).
constexpr uintptr_t kRegisterNative = 0x44CCEE0;    // "this object is a binding root" (name, object)
constexpr uintptr_t kUnregisterNative = 0x44CE460;  // (object)
constexpr uintptr_t kAppendedNative = 0x44CC7C0;    // "this list got an item" (field)
constexpr uintptr_t kChangedNative = 0x44CC9A0;     // "this field changed" (field)
constexpr uintptr_t kTextNative = 0x37589B0;        // text* text(table, hash, parameters)
constexpr uintptr_t kTextLookup = 0x37580D0;        // TextRecord* lookup(handle*, hash, flag, out*)
constexpr uintptr_t kEventPeek = 0x44CCBA0;         // bool peek(channel, out*)
constexpr uintptr_t kNewObject = 0x7CD470;          // void new(object** out, class*)
constexpr uintptr_t kNewArray = 0xAEB590;          // array* new_array(u32 length, u32 room (0: length), class* element)
constexpr uintptr_t kResolver = 0x4037A10;         // image* resolve(this, how, u64 key, const float size[4])
constexpr uintptr_t kWrap = 0x4036F20;             // image* wrap(context, texture, 0, flags, 0x3FFFFF, key, size)
constexpr uintptr_t kPictureRecord = 0x4F66960;    // record* find(u64 key)
constexpr uintptr_t kTextureDescribe = 0x501F4A0;  // fills in a texture's description
constexpr uintptr_t kTextureFromPixels =
    0x34BEB0;  // texture* make(0, description, 0, 2, source, 8, 0, zeros, 0, existing)
// Globals of the script heap.
constexpr uintptr_t kYoungStart = 0xABCE178;
constexpr uintptr_t kHeapStart = 0xABCE1E8;
constexpr uintptr_t kCardTable = 0xABCE1F8;

constexpr uint32_t kEstateName = 0xE06EF16F;      // the app's binding root
constexpr uint32_t kEstateType = 0xAD42875B;      // its class
constexpr uint32_t kEstateItemType = 0xDCCDEE30;  // a listing's class
constexpr uint32_t kCellType = 0x3300F2B0;        // the cell a list element points to; the cell points to the item
constexpr uint32_t kRootTag = 0x67158214;         // at +0x0C of the app's root
constexpr uint64_t kEstateList = 0x38;            // the listings, in the root

constexpr uint32_t kTextPrice = 0xB3B8E6FD;      // "$N": a listing's price
constexpr uint32_t kTextCounter = 0xFAFEC59B;    // "IMAGE 1/N"
constexpr uint32_t kTextBuy = 0x4DC9F8C8;        // "Buy ($N)"
constexpr uint32_t kTextAvailable = 0x616AD1FF;  // "N Properties Available": asked for right after the fill

uintptr_t g_base = 0;
Callbacks g_callbacks;                 // set before the first hook, never again
std::atomic<bool> g_armed{false};      // every hook is in: the hooks act
thread_local bool g_own_call = false;  // this thread is inside a native we called ourselves

// ---- our listings, as the hooks read them ----------------------------------------

/// What the game's text lookup answers with: one of its text records, a
/// virtual-function table and the text (UTF-8, zero-ended).
struct TextRecord {
    void* vtable;
    const char* text;
};

constexpr uint32_t kMaxListings = 16;

struct Entry {
    char id[64];
    char name[96];
    char place[96];
    int64_t price;
    Keys keys;
    uint64_t picture;  // our picture's key; 0: the app's first listing's picture
    std::atomic<bool> owned;
};

/// One set of listings. Made by the mod's thread and never changed after
/// (except `owned`), never freed: the game may hold on to a text of ours.
struct Table {
    uint32_t count;
    Entry entries[kMaxListings];
    TextRecord records[2 * kMaxListings];  // name and place of each entry
};

std::atomic<Table*> g_table{nullptr};

std::mutex g_pending_mutex;
std::vector<Listing> g_pending;
bool g_pending_set = false;

// ---- a text of our own: the game's text lookup, replaced -----------------------

using TextLookup = const TextRecord* (*)(void* handle, uint32_t hash, uint8_t flag, void* out);
TextLookup g_text_original = nullptr;
std::atomic<void*> g_text_vtable{nullptr};  // taken from the first real answer

const TextRecord* answer_from(Table* table, uint32_t hash, void* vtable) {
    if (!table) return nullptr;
    for (uint32_t k = 0; k < table->count; ++k) {
        const Entry& entry = table->entries[k];
        if (entry.keys.name != hash && entry.keys.place != hash) continue;
        const bool name = entry.keys.name == hash;
        TextRecord& record = table->records[2 * k + (name ? 0 : 1)];
        record.vtable = vtable;
        record.text = name ? entry.name : entry.place;
        return &record;
    }
    return nullptr;
}

std::atomic<Table*> g_session{nullptr};  // the table the app was opened with

/// It runs first, as it was; only when it knows no text is ours given. Any thread.
const TextRecord* text_lookup(void* handle, uint32_t hash, uint8_t flag, void* out) {
    const TextRecord* found = g_text_original(handle, hash, flag, out);
    if (found) {
        if (!g_text_vtable.load(std::memory_order_relaxed)) g_text_vtable = found->vtable;
        return found;
    }
    void* vtable = g_text_vtable.load(std::memory_order_relaxed);
    if (!vtable || hash == 0) return nullptr;
    if (const TextRecord* ours = answer_from(g_table.load(std::memory_order_acquire), hash, vtable)) return ours;
    return answer_from(g_session.load(std::memory_order_acquire), hash, vtable);
}

// ---- a picture of our own -------------------------------------------------------

// The UI asks one function for the picture of a 64-bit key. It is replaced:
// for our own key the same wrapping is done with a texture the game makes
// for us from our own pixels. Before that the game looks the key's record up;
// for ours it is given the record of the app's first listing's picture,
// which is loaded whenever the app is up.
using Resolver = void* (*)(void* self, void* how, uint64_t key, const float* size);
using Wrap = void* (*)(void* context, void* texture, uint32_t zero, uint32_t flags, uint32_t mask, uint64_t key,
                       const float* size);
using PictureRecord = void* (*)(uint64_t key);
using TextureDescribe = void (*)(void* description, uint8_t format, uint32_t width, uint32_t height, uint8_t a5,
                                 uint8_t a6, uint8_t a7, uint16_t mips, uint8_t type);
using TextureFromPixels = void* (*)(uint64_t name, const void* description, uint32_t a3, uint32_t a4,
                                    const void* source, uint32_t flags, uint8_t a7, const void* zeros,
                                    const uint32_t* a9, void* existing);
Resolver g_resolver_original = nullptr;
PictureRecord g_find_original = nullptr;

constexpr uint8_t kPictureFormat = 0x1C;  // DXGI's number: 8 bits each of red, green, blue, alpha

/// Read once by the mod's thread; the pixels are never freed (the game may
/// still read them after this DLL is gone). The texture is made on first use,
/// on the game's thread that asks for it.
struct OwnPicture {
    uint64_t key = 0;
    uint32_t width = 0;
    uint32_t height = 0;
    uint8_t* rgba = nullptr;
    std::atomic<void*> texture{nullptr};
    std::atomic<int> state{0};  // 0 not made, 1 being made, 2 made, 3 could not be made
    std::atomic<uint32_t> asked{0};
    std::atomic<uint64_t> alias{0};  // the game's picture whose record ours is given
};
constexpr uint32_t kMaxPictures = 32;
OwnPicture g_pictures[kMaxPictures];
std::atomic<uint32_t> g_picture_count{0};

OwnPicture* picture_of(uint64_t key) {
    const uint32_t count = g_picture_count.load(std::memory_order_acquire);
    for (uint32_t k = 0; k < count; ++k) {
        if (g_pictures[k].key == key) return &g_pictures[k];
    }
    return nullptr;
}

/// The image for one of our keys, or null when it cannot be given.
void* our_picture(OwnPicture& picture, void* self, void* how, uint64_t key, const float* size) {
    if (picture.state.load() == 0) {
        int expected = 0;
        if (!picture.state.compare_exchange_strong(expected, 1)) return nullptr;
        alignas(16) uint8_t description[16] = {};
        reinterpret_cast<TextureDescribe>(g_base + kTextureDescribe)(description, kPictureFormat, picture.width,
                                                                     picture.height, 1, 0, 0, 1, 1);
        struct Source {
            const void* pixels;
            uint64_t bytes;
            uint8_t rest[0x18];
        } source{};
        source.pixels = picture.rgba;
        source.bytes = uint64_t{picture.width} * picture.height * 4;
        alignas(16) uint8_t zeros[0x30] = {};
        void* texture = reinterpret_cast<TextureFromPixels>(g_base + kTextureFromPixels)(0, description, 0, 2, &source,
                                                                                         8, 0, zeros, nullptr, nullptr);
        const uint64_t t = reinterpret_cast<uint64_t>(texture);
        const uint16_t w = peek<uint16_t>(t + 0x38), h = peek<uint16_t>(t + 0x3A);
        if (!texture || w != picture.width || h != picture.height) {
            native::trace_warn("estate: no texture could be made for picture %016llX (%p, %ux%u)", ull(key), texture, w,
                               h);
            picture.state = 3;
            return nullptr;
        }
        native::trace("estate: texture %p made for picture %016llX (%ux%u)", texture, ull(key), w, h);
        picture.texture = texture;
        picture.state = 2;
    }
    if (picture.state.load() != 2) return nullptr;
    alignas(16) float copy[4];
    std::memcpy(copy, size, sizeof copy);
    void* context = peek<void*>(reinterpret_cast<uint64_t>(self) + 0x18);
    const uint32_t flags = peek<uint32_t>(reinterpret_cast<uint64_t>(how) + 0x10);
    if (!context) return nullptr;
    void* image =
        reinterpret_cast<Wrap>(g_base + kWrap)(context, picture.texture.load(), 0, flags, 0x3FFFFF, key, copy);
    if (picture.asked.fetch_add(1) == 0) native::trace("estate: picture %016llX shown (image %p)", ull(key), image);
    return image;
}

/// The game's "record of this key", replaced. Any thread, very often.
void* find_record(uint64_t key) {
    if (const OwnPicture* ours = picture_of(key)) {
        if (const uint64_t alias = ours->alias.load(std::memory_order_relaxed)) return g_find_original(alias);
    }
    return g_find_original(key);
}

/// The game's "picture for this key", replaced. Any thread.
void* resolve(void* self, void* how, uint64_t key, const float* size) {
    if (OwnPicture* ours = picture_of(key)) {
        if (void* image = our_picture(*ours, self, how, key, size)) return image;
    }
    return g_resolver_original(self, how, key, size);
}

// ---- the app's objects ----------------------------------------------------------

// The app's session: touched by one script thread at a time, read by others.
std::atomic<uint64_t> g_root{0};   // where the root was when it was registered
std::atomic<uint64_t> g_class{0};  // the root's class
std::atomic<uint32_t> g_fill_thread{0};
std::atomic<bool> g_filling{false};
std::atomic<int> g_first{-1};  // the list index of our first listing
std::atomic<int> g_count{0};
std::atomic<int> g_sheet{-1};
std::atomic<uint64_t> g_sheet_closed_at{0};

// The classes of a text's parameters, learned from a call of the script's own.
std::atomic<uint64_t> g_array_class{0};
std::atomic<uint64_t> g_element_class{0};
std::atomic<uint64_t> g_number_class{0};

/// A text of the game with numbers put in ("Buy ($12,000)"): the native the
/// scripts use, called with parameters laid out like theirs. The parameters
/// live on our stack; the native only reads them. Allocates in the script's
/// heap: every script object's address read before this call is stale after.
uint64_t make_text(uint32_t hash, const uint64_t* values, uint32_t count) {
    const uint64_t array_class = g_array_class.load(), element_class = g_element_class.load(),
                   number_class = g_number_class.load();
    if (!array_class || !element_class || !number_class || count > 4) return 0;
    struct Box {
        uint64_t cls;
        uint64_t value;
    };
    struct Parameters {
        uint64_t cls;
        uint32_t length;
        uint32_t room;
        uint32_t element_size;
        uint32_t one;
        uint32_t ten;
        uint32_t pad;
        uint64_t element_class;
        uint64_t elements[4];
    };
    Box boxes[4] = {};
    Parameters parameters{array_class, count, count, 8, 1, 0x0A, 0, element_class, {}};
    for (uint32_t k = 0; k < count; ++k) {
        boxes[k] = Box{number_class, values[k]};
        parameters.elements[k] = reinterpret_cast<uint64_t>(&boxes[k]);
    }
    uint64_t in[3] = {0, hash, reinterpret_cast<uint64_t>(&parameters)};
    uint64_t out[2] = {0, 0};
    NativeContext call{in, out, 3, 1};
    g_own_call = true;
    reinterpret_cast<Native>(g_base + kTextNative)(&call);
    g_own_call = false;
    return out[0];
}

/// Tells the UI through one of the script's natives that take a field.
void tell(uintptr_t native_rva, uint64_t field) {
    uint64_t in[1] = {field};
    uint64_t out[1] = {0};
    NativeContext call{in, out, 1, 0};
    g_own_call = true;
    reinterpret_cast<Native>(g_base + native_rva)(&call);
    g_own_call = false;
}

/// Stores a reference into a field of a script object, the way the game's
/// own code does: an old object that now points at a young one is noted in
/// the card table, or the next collection would not see the reference.
void store_reference(uint64_t slot, uint64_t value) {
    at<uint64_t>(slot) = value;
    const uint64_t young = peek<uint64_t>(g_base + kYoungStart);
    const uint64_t heap = peek<uint64_t>(g_base + kHeapStart);
    const uint64_t cards = peek<uint64_t>(g_base + kCardTable);
    if (young && cards && value >= young && value <= young + 0x1FFFFF && slot >= heap && slot - heap < 0x1000000) {
        at<uint8_t>(cards + ((slot - heap) >> 9)) = 1;
    }
}

/// The listings list as it is now, read through its field.
struct ListView {
    uint64_t list = 0;
    uint64_t storage = 0;
    uint32_t count = 0;
    uint32_t room = 0;
    bool ok = false;
};

ListView read_list(uint64_t field) {
    ListView v;
    v.list = peek<uint64_t>(field);
    v.storage = peek<uint64_t>(v.list + 8);
    v.count = peek<uint32_t>(v.list + 0x10);
    v.room = peek<uint32_t>(v.storage + 8);
    v.ok = v.list && v.storage;
    return v;
}

uint64_t item_at(const ListView& v, uint32_t index) {
    return peek<uint64_t>(peek<uint64_t>(v.storage + 0x28 + 8ull * index) + 8);
}

/// Our listing `k`'s item, read through the root as it is now. 0: not found.
uint64_t our_item(uint64_t root, int k) {
    const int first = g_first.load();
    const Table* table = g_session.load();
    if (!root || first < 0 || !table || k < 0 || static_cast<uint32_t>(k) >= table->count) return 0;
    const ListView v = read_list(root + kEstateList);
    const uint32_t index = static_cast<uint32_t>(first + k);
    if (!v.ok || index >= v.count) return 0;
    const uint64_t item = item_at(v, index);
    return peek<uint32_t>(item + 0x18) == table->entries[k].keys.name ? item : 0;
}

/// Where the app's root object is now. It is made in the young part of the
/// heap and moves out of it once; nothing of ours is told when. So: look for
/// an object of its class that holds the app's tag and our first listing, in
/// the old part first.
uint64_t find_estate_root() {
    const uint64_t cls = g_class.load();
    const uint64_t heap = peek<uint64_t>(g_base + kHeapStart);
    const uint64_t young = peek<uint64_t>(g_base + kYoungStart);
    const uint64_t registered = g_root.load();
    if (!cls || !heap) return 0;
    auto good = [&](uint64_t address) {
        return peek<uint64_t>(address) == cls && peek<uint32_t>(address + 0x0C) == kRootTag &&
               our_item(address, 0) != 0;
    };
    static uint64_t chunk[0x2000];  // 64 KB at a time
    static std::atomic_flag busy = ATOMIC_FLAG_INIT;
    if (busy.test_and_set(std::memory_order_acquire)) return good(registered) ? registered : 0;
    uint64_t found = 0;
    for (uint64_t address = heap; address < heap + 0x1000000 && !found; address += sizeof chunk) {
        if (young && address >= young && address < young + 0x200000) continue;
        if (!vmod::safe_read(static_cast<uintptr_t>(address), chunk, sizeof chunk)) continue;
        for (size_t k = 0; k < std::size(chunk); ++k) {
            if (chunk[k] == cls && good(address + 8 * k)) {
                found = address + 8 * k;
                break;
            }
        }
    }
    busy.clear(std::memory_order_release);
    if (found) return found;
    return good(registered) ? registered : 0;
}

/// Adds one of our listings as item `index` of the list in `field`. Runs on
/// the script's thread between two of its native calls, so nothing else
/// touches the script's objects. Objects may move at every allocation (and
/// every text made is one), so everything is read again after each.
bool add_listing(uint64_t field, const Entry& entry, uint32_t index) {
    ListView v = read_list(field);
    if (!v.ok || v.count != index || v.count == 0 || v.count >= v.room) {
        native::trace_warn("estate: %s: no room or nothing to copy from (list %llX, count %u, room %u)", entry.id,
                           ull(v.list), v.count, v.room);
        return false;
    }
    const uint64_t first_cell = peek<uint64_t>(v.storage + 0x28);
    const uint64_t first_item = peek<uint64_t>(first_cell + 8);
    const uint64_t cell_class = peek<uint64_t>(first_cell);
    const uint64_t item_class = peek<uint64_t>(first_item);
    const uint32_t kind = peek<uint32_t>(first_item + 0x60);
    if (peek<uint32_t>(cell_class + 0x18) != kCellType || peek<uint32_t>(item_class + 0x18) != kEstateItemType) {
        native::trace_warn("estate: the first listing is not what was expected (classes %llX %llX)", ull(cell_class),
                           ull(item_class));
        return false;
    }
    auto slot = [&](const ListView& now) { return now.storage + 0x28 + 8ull * index; };
    using NewObject = void (*)(uint64_t* out, uint64_t cls);
    const auto new_object = reinterpret_cast<NewObject>(g_base + kNewObject);

    // The cell goes straight into the list's storage, past its count: the
    // game's allocator writes it there itself, so it is never unowned.
    new_object(&at<uint64_t>(slot(v)), cell_class);
    v = read_list(field);
    if (!v.ok || v.count != index) {
        native::trace_warn("estate: %s: the list changed under the first allocation", entry.id);
        return false;
    }
    uint64_t cell = peek<uint64_t>(slot(v));
    if (!cell || peek<uint64_t>(cell) != cell_class) {
        native::trace_warn("estate: %s: no cell came back", entry.id);
        return false;
    }
    new_object(&at<uint64_t>(cell + 8), item_class);
    v = read_list(field);
    if (!v.ok || v.count != index) {
        native::trace_warn("estate: %s: the list changed under the second allocation", entry.id);
        return false;
    }
    cell = peek<uint64_t>(slot(v));
    const uint64_t item = peek<uint64_t>(cell + 8);
    const uint64_t model = item_at(v, 0);  // the first listing, where it is now
    if (!cell || !item || peek<uint64_t>(item) != item_class || peek<uint64_t>(model) != item_class) {
        at<uint64_t>(slot(v)) = 0;
        native::trace_warn("estate: %s: the listing did not arrive in its cell; nothing was added", entry.id);
        return false;
    }
    const uint64_t model_picture = peek<uint64_t>(model + 0x48);
    at<uint32_t>(item + 0x08) = index;
    at<uint32_t>(item + 0x18) = entry.keys.name;
    at<uint32_t>(item + 0x40) = entry.keys.place;
    at<uint64_t>(item + 0x48) = entry.picture ? entry.picture : model_picture;
    at<uint32_t>(item + 0x60) = kind;
    at<uint32_t>(item + 0x64) = 1;  // pictures of the listing
    // The three made-up texts (price, a second line, "IMAGE 1/N"): first those
    // of the first listing. No allocation happens between the reads and the
    // writes, so the references are good.
    store_reference(item + 0x20, peek<uint64_t>(model + 0x20));
    store_reference(item + 0x28, peek<uint64_t>(model + 0x28));
    store_reference(item + 0x70, peek<uint64_t>(model + 0x70));
    if (entry.picture) {
        if (OwnPicture* ours = picture_of(entry.picture); ours && !ours->alias.load()) ours->alias = model_picture;
    }
    // Then texts of our own. Each call may move every object: the item is
    // found again through the list after each.
    auto item_now = [&]() -> uint64_t {
        const ListView now = read_list(field);
        if (!now.ok) return 0;
        const uint64_t found = item_at(now, index);
        return peek<uint64_t>(found) == item_class ? found : 0;
    };
    const uint64_t price[1] = {static_cast<uint64_t>(entry.price)};
    const uint64_t text =
        entry.owned.load() ? make_text(empty_text_hash(), nullptr, 0) : make_text(kTextPrice, price, 1);
    if (const uint64_t there = item_now(); text && there) store_reference(there + 0x20, text);
    const uint64_t images[2] = {1, 1};
    const uint64_t counter = make_text(kTextCounter, images, 2);
    if (const uint64_t there = item_now(); counter && there) store_reference(there + 0x70, counter);

    v = read_list(field);
    if (!v.ok || v.count != index || !item_now()) {
        native::trace_warn("estate: %s: the list changed while the texts were made; nothing was added", entry.id);
        return false;
    }
    at<uint32_t>(v.list + 0x10) = index + 1;
    at<uint32_t>(v.list + 0x14) += 1;
    tell(kAppendedNative, field);
    native::trace("estate: %s added as listing %u (texts %s)", entry.id, index, text && counter ? "made" : "copied");
    return true;
}

/// Gives the list in `field` storage for `room` items: a new array from the
/// game's allocator (the script heap of this thread), the references copied
/// over, and the new array put in the list. The allocation may move objects:
/// the list is read again after it.
bool grow_list(uint64_t field, uint32_t room) {
    ListView v = read_list(field);
    const uint64_t element_class = peek<uint64_t>(v.storage + 0x20);
    if (!v.ok || !element_class) return false;
    using NewArray = uint64_t (*)(uint32_t length, uint32_t room, uint64_t element_class);
    const uint64_t fresh = reinterpret_cast<NewArray>(g_base + kNewArray)(room, 0, element_class);
    if (!fresh || peek<uint32_t>(fresh + 8) < room) {
        native::trace_warn("estate: no new storage for %u listings (array %llX)", room, ull(fresh));
        return false;
    }
    v = read_list(field);
    if (!v.ok || v.count > room) {
        native::trace_warn("estate: the list changed under the new storage's allocation");
        return false;
    }
    for (uint32_t k = 0; k < v.count; ++k) {
        store_reference(fresh + 0x28 + 8ull * k, peek<uint64_t>(v.storage + 0x28 + 8ull * k));
    }
    store_reference(v.list + 0x08, fresh);
    at<uint32_t>(v.list + 0x14) += 1;
    native::trace("estate: the list's storage grown from %u to %u places (%u used)", v.room, room, v.count);
    return true;
}

/// The app has filled its list: ours go after its own.
void add_ours() {
    Table* table = g_session.load();
    const uint64_t root = g_root.load();
    if (!table || table->count == 0 || !root) return;
    const uint64_t field = root + kEstateList;
    ListView v = read_list(field);
    if (!v.ok) {
        native::trace_warn("estate: the list of listings cannot be read (list %llX)", ull(v.list));
        return;
    }
    for (uint32_t k = 0; k < v.count; ++k) {
        const uint32_t name = peek<uint32_t>(item_at(v, k) + 0x18);
        for (uint32_t e = 0; e < table->count; ++e) {
            if (table->entries[e].keys.name == name) return;  // already there
        }
    }
    if (const uint32_t room = room_needed(v.count, v.room, table->count); room != v.room && grow_list(field, room)) {
        v = read_list(field);
    }
    const Fit f = fit(v.count, v.room, table->count);
    if (f.left_out) {
        native::trace_warn("estate: the list has %u of %u places used: %u of our %u listing(s) left out", v.count,
                           v.room, f.left_out, table->count);
    }
    const uint32_t first = v.count;
    uint32_t added = 0;
    while (added < f.add && add_listing(field, table->entries[added], first + added)) ++added;
    g_count = 0;
    g_first = static_cast<int>(first);
    g_count = static_cast<int>(added);
    native::trace("estate: %u listing(s) of ours after the app's %u", added, first);
}

// ---- the sheet with "Buy" ------------------------------------------------------

/// Puts the game's own sheet up for our listing, the way its script does for
/// its own: the fields of the root, then "changed" for each.
void open_sheet(int listing) {
    Entry& entry = g_session.load()->entries[listing];
    const uint64_t price[1] = {static_cast<uint64_t>(entry.price)};
    const uint64_t buy = make_text(kTextBuy, price, 1);
    const uint64_t root = find_estate_root();  // after the allocation
    if (!root || !buy) {
        native::trace_warn("estate: the sheet cannot be put up for %s (root %llX, text %llX)", entry.id, ull(root),
                           ull(buy));
        return;
    }
    const bool can_buy = !entry.owned.load();
    store_reference(root + 0x68, buy);
    at<uint8_t>(root + 0x60) = 1;
    at<uint32_t>(root + 0x84) = 0;
    at<uint8_t>(root + 0x71) = 1;
    at<uint8_t>(root + 0x70) = 1;
    at<uint8_t>(root + 0x61) = can_buy ? 1 : 0;
    at<uint32_t>(root + 0x88) = can_buy ? 0 : 1;
    for (uint64_t field : {0x60, 0x84, 0x71, 0x70, 0x61, 0x88, 0x68}) tell(kChangedNative, root + field);
    g_sheet = listing;
    native::trace("estate: the sheet is up for %s (%s)", entry.id, can_buy ? "Buy offered" : "owned: no Buy");
}

void close_sheet() {
    g_sheet = -1;
    g_sheet_closed_at = GetTickCount64();
    const uint64_t root = find_estate_root();
    if (!root) return;
    at<uint8_t>(root + 0x60) = 0;
    at<uint32_t>(root + 0x84) = 1;
    at<uint32_t>(root + 0x88) = 0xFFFFFFFFu;
    at<uint8_t>(root + 0x71) = 0;
    at<uint8_t>(root + 0x70) = 0;
    at<uint8_t>(root + 0x61) = 0;
    at<uint64_t>(root + 0x68) = 0;
    for (uint64_t field : {0x60, 0x84, 0x88, 0x71, 0x70, 0x61, 0x68}) tell(kChangedNative, root + field);
}

void buy(int listing) {
    Entry& entry = g_session.load()->entries[listing];
    BuyAnswer answer;
    if (g_callbacks.on_buy) {
        try {
            native::ScriptScope scope;
            answer = g_callbacks.on_buy(entry.id);
        } catch (...) {
            answer = BuyAnswer{};
            answer.reason = "the purchase failed (an exception)";
        }
    } else {
        answer.reason = "nobody takes purchases";
    }
    close_sheet();
    if (!answer.bought) {
        native::trace_warn("estate: %s was not bought: %s", entry.id, answer.reason.c_str());
        return;
    }
    entry.owned = true;
    native::trace("estate: %s bought: %s", entry.id, answer.reason.c_str());
    // Where the price was, the listing now says nothing.
    const uint64_t text = make_text(empty_text_hash(), nullptr, 0);
    const uint64_t item = our_item(find_estate_root(), listing);
    if (text && item) {
        store_reference(item + 0x20, text);
        tell(kChangedNative, item + 0x20);
    }
}

void go(int listing) {
    const Entry& entry = g_session.load()->entries[listing];
    native::trace("estate: Set Destination / View on Map for %s", entry.id);
    close_sheet();
    if (!g_callbacks.on_go) return;
    try {
        native::ScriptScope scope;
        g_callbacks.on_go(entry.id);
    } catch (...) { native::trace_warn("estate: going to %s failed (an exception)", entry.id); }
}

// ---- what the phone's scripts are told: the UI's events --------------------------

Native g_event_peek_original = nullptr;

Shown shown_now() {
    Shown s;
    s.first = g_first.load();
    s.count = g_count.load();
    s.sheet = g_sheet.load();
    const Table* table = g_session.load();
    if (!table) s.first = -1;
    if (table && s.sheet >= 0 && static_cast<uint32_t>(s.sheet) < table->count) {
        s.sheet_owned = table->entries[s.sheet].owned.load();
    }
    s.sheet_closed_at = g_sheet_closed_at.load();
    return s;
}

/// The script's "read the next event", replaced: the events that belong to
/// our listings are acted on here and reach the script as events of no kind.
void event_filter(NativeContext* ctx) {
    g_event_peek_original(ctx);
    if (!g_armed.load(std::memory_order_relaxed) || g_own_call) return;
    if (!ctx || ctx->argc < 2 || !ctx->args || !ctx->ret || !(ctx->ret[0] & 1)) return;
    PhoneEvent e;
    e.channel = static_cast<uint32_t>(ctx->args[0]);
    if (e.channel != kPhoneChannel) return;
    const uint64_t event = ctx->args[1];
    e.type = peek<uint32_t>(event);
    e.index = peek<uint32_t>(event + 4);
    e.widget = peek<uint32_t>(event + 8);
    const Decision d = decide(e, shown_now(), GetTickCount64());
    if (d.action == Action::Pass) return;
    const Table* table = g_session.load();
    if (d.listing >= 0 && (!table || static_cast<uint32_t>(d.listing) >= table->count)) return;
    try {
        switch (d.action) {
            case Action::OpenSheet: open_sheet(d.listing); break;
            case Action::CloseSheet: close_sheet(); break;
            case Action::Buy: buy(d.listing); break;
            case Action::Go: go(d.listing); break;
            case Action::Swallow:
                if (e.type == kEventSelect) native::trace("estate: a select kept from the script: %s", d.why);
                break;
            case Action::Pass: break;
        }
    } catch (...) {
        // Nothing of ours may unwind into the title.
    }
    at<uint32_t>(event) = 0;
}

// ---- the script's natives, watched ------------------------------------------------

void on_register(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) {
    const auto* ctx = reinterpret_cast<const NativeContext*>(rcx);
    if (g_own_call || !g_armed.load(std::memory_order_relaxed)) return;
    if (!ctx || ctx->argc < 2 || !ctx->args) return;  // a negative count asks the native for its id
    const uint64_t object = ctx->args[1];
    const uint64_t cls = peek<uint64_t>(object);
    if (static_cast<uint32_t>(ctx->args[0]) != kEstateName || peek<uint32_t>(cls + 0x18) != kEstateType) return;
    Table* table = g_table.load(std::memory_order_acquire);
    g_count = 0;
    g_first = -1;
    g_sheet = -1;
    g_session = table;
    g_root = object;
    g_class = cls;
    g_fill_thread = GetCurrentThreadId();
    g_filling = true;
    native::trace("estate: the app opened (root %llX); %u listing(s) of ours to add", ull(object),
                  table ? table->count : 0);
}

void on_unregister(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) {
    const auto* ctx = reinterpret_cast<const NativeContext*>(rcx);
    if (g_own_call || !g_root.load() || !ctx || ctx->argc < 1 || !ctx->args) return;
    // The root may have moved since: it is known by its class.
    if (peek<uint64_t>(ctx->args[0]) != g_class.load()) return;
    g_root = 0;
    g_filling = false;
    g_count = 0;
    g_first = -1;
    g_sheet = -1;
    native::trace("estate: the app closed");
}

void on_text(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) {
    const auto* ctx = reinterpret_cast<const NativeContext*>(rcx);
    if (g_own_call || !ctx || ctx->argc < 3 || !ctx->args) return;
    const uint32_t hash = static_cast<uint32_t>(ctx->args[1]);
    const uint64_t parameters = ctx->args[2];
    if (hash == kTextPrice && !g_number_class.load() && peek<uint32_t>(parameters + 8) == 1) {
        g_array_class = peek<uint64_t>(parameters);
        g_element_class = peek<uint64_t>(parameters + 0x20);
        g_number_class = peek<uint64_t>(peek<uint64_t>(parameters + 0x28));
    }
    if (hash != kTextAvailable || !g_armed.load(std::memory_order_relaxed) || !g_filling.load() ||
        GetCurrentThreadId() != g_fill_thread.load()) {
        return;
    }
    g_filling = false;
    try {
        add_ours();
    } catch (...) {}
}

// ---- hooking -------------------------------------------------------------------

struct Check {
    const char* name;
    uintptr_t rva;
    const char* expected;  // the bytes there in this build
};

const Check kChecks[] = {
    {"register binding root", kRegisterNative, "56 48 83 EC 30 83 79 10 00"},
    {"unregister object", kUnregisterNative, "56 48 83 EC 30 83 79 10 00"},
    {"array appended", kAppendedNative, "56 57 48 83 EC 28 83 79 10 00"},
    {"field changed", kChangedNative, "56 57 48 83 EC 28 83 79 10 00"},
    {"new array", kNewArray, "56 48 83 EC 20 85 D2 89 CE 0F 44 D1 4C 89 C1 E8"},
    {"localized text", kTextNative, "56 57 53 48 83 EC 30 83 79 10 00"},
    {"text lookup", kTextLookup, "41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 78"},
    {"event peek", kEventPeek, "56 57 48 83 EC 28 83 79 10 00"},
    {"picture resolver", kResolver, "41 56 56 57 53 48 83 EC 58 48 89 CF 4C 89 C1"},
    {"picture wrap", kWrap, "41 57 41 56 41 54 56 57 55 53 48 83 EC 60"},
    {"texture from pixels", kTextureFromPixels, "41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 68"},
    {"texture description", kTextureDescribe, "56 53 44 0F B7 5C 24 50"},
    // (what follows these five bytes reads the thread's storage, and the layer rewrites that in memory)
    {"picture record", kPictureRecord, "56 48 83 EC 20"},
};

struct HookStep {
    const char* name;
    uintptr_t rva;
    vmod::HookResult (*put)(uintptr_t address);
};

// Each takes whole instructions with nothing relative in them: pushes and `sub rsp, N`.
const HookStep kHooks[] = {
    {"text lookup", kTextLookup,
     [](uintptr_t a) {
         return vmod::hook_replace(a, 6, reinterpret_cast<void*>(&text_lookup),
                                   reinterpret_cast<void**>(&g_text_original), 0);
     }},
    {"picture record", kPictureRecord,
     [](uintptr_t a) {
         return vmod::hook_replace(a, 5, reinterpret_cast<void*>(&find_record),
                                   reinterpret_cast<void**>(&g_find_original), 0);
     }},
    {"picture resolver", kResolver,
     [](uintptr_t a) {
         return vmod::hook_replace(a, 5, reinterpret_cast<void*>(&resolve),
                                   reinterpret_cast<void**>(&g_resolver_original), 0);
     }},
    {"event peek", kEventPeek,
     [](uintptr_t a) {
         return vmod::hook_replace(a, 6, reinterpret_cast<void*>(&event_filter),
                                   reinterpret_cast<void**>(&g_event_peek_original), 0);
     }},
    {"localized text", kTextNative, [](uintptr_t a) { return vmod::hook_entry_args(a, 7, on_text); }},
    {"unregister object", kUnregisterNative, [](uintptr_t a) { return vmod::hook_entry_args(a, 5, on_unregister); }},
    // Last: it starts a session, and everything else must be in by then.
    {"register binding root", kRegisterNative, [](uintptr_t a) { return vmod::hook_entry_args(a, 5, on_register); }},
};

/// Our picture of `key` from `file`, read now unless it was read before.
/// 0 when there is none.
uint64_t load_picture_once(uint64_t key, const std::filesystem::path& file) {
    if (picture_of(key)) return key;
    if (file.empty()) return 0;
    const uint32_t have = g_picture_count.load();
    if (have >= kMaxPictures) {
        VWARN("estate: no room for more pictures: %s is not shown", vmod::narrow(file.wstring()).c_str());
        return 0;
    }
    const auto picture = vmod::load_picture(file, 512, 512);
    if (!picture || !picture->ok()) {
        VWARN("estate: the picture %s cannot be read", vmod::narrow(file.wstring()).c_str());
        return 0;
    }
    auto* rgba =
        static_cast<uint8_t*>(VirtualAlloc(nullptr, picture->rgba.size(), MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE));
    if (!rgba) return 0;
    std::memcpy(rgba, picture->rgba.data(), picture->rgba.size());
    OwnPicture& mine = g_pictures[have];
    mine.key = key;
    mine.width = picture->width;
    mine.height = picture->height;
    mine.rgba = rgba;
    g_picture_count.store(have + 1, std::memory_order_release);
    return key;
}

void publish(const std::vector<Listing>& listings) {
    void* memory = VirtualAlloc(nullptr, sizeof(Table), MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    if (!memory) {
        VWARN("estate: no memory for the listings");
        return;
    }
    Table* table = new (memory) Table();
    std::string ids;
    for (const Listing& listing : listings) {
        if (listing.id.empty()) continue;
        const Keys keys = keys_of(listing.id);
        bool twice = false;
        for (uint32_t k = 0; k < table->count; ++k) twice = twice || table->entries[k].keys.name == keys.name;
        if (twice) continue;
        if (table->count >= kMaxListings) {
            VWARN("estate: more than %u listings: %s is left out", kMaxListings, listing.id.c_str());
            continue;
        }
        Entry& entry = table->entries[table->count++];
        std::snprintf(entry.id, sizeof entry.id, "%s", listing.id.c_str());
        std::snprintf(entry.name, sizeof entry.name, "%s", listing.name.c_str());
        std::snprintf(entry.place, sizeof entry.place, "%s", listing.place.c_str());
        entry.price = listing.price;
        entry.keys = keys;
        entry.picture = load_picture_once(keys.picture, listing.picture);
        entry.owned = listing.owned;
        ids += (ids.empty() ? "" : ", ") + listing.id + (listing.owned ? " (owned)" : "");
    }
    g_table.store(table, std::memory_order_release);
    VLOG("estate: %u listing(s) for the app's next opening: %s", table->count, ids.empty() ? "none" : ids.c_str());
}

}  // namespace

bool start(const vmod::Title& title, Callbacks callbacks, const std::atomic<bool>* cancel) {
    if (title.build != kBuild) {
        VLOG("estate: build %s is not %s: the Real Estate app is left alone", title.build.c_str(), kBuild);
        return false;
    }
    for (const Check& check : kChecks) {
        if (!bytes_match(title.base + check.rva, check.expected)) {
            VWARN("estate: %s: the bytes at t+0x%llX are not the expected ones: nothing is hooked", check.name,
                  ull(check.rva));
            return false;
        }
    }
    g_base = title.base;
    g_callbacks = std::move(callbacks);
    poll();  // the pictures are read before the first hook
    for (const HookStep& step : kHooks) {
        if (cancel && cancel->load()) {
            VLOG("estate: asked to stop while hooking");
            return false;
        }
        const ULONGLONG began = GetTickCount64();
        const vmod::HookResult hooked = step.put(title.base + step.rva);
        if (!hooked.ok) {
            VWARN("estate: %s: %s; the app is left alone", step.name, hooked.error.c_str());
            return false;
        }
        VLOG("estate: hooked %s at t+0x%llX in %llu ms", step.name, ull(step.rva), ull(GetTickCount64() - began));
    }
    g_armed = true;
    VLOG("estate: ready: our listings are in the Real Estate app from its next opening");
    return true;
}

void set_listings(std::vector<Listing> listings) {
    std::lock_guard<std::mutex> lock(g_pending_mutex);
    g_pending = std::move(listings);
    g_pending_set = true;
}

void poll() {
    std::vector<Listing> listings;
    {
        std::lock_guard<std::mutex> lock(g_pending_mutex);
        if (!g_pending_set) return;
        listings.swap(g_pending);
        g_pending_set = false;
    }
    publish(listings);
}

bool stop(unsigned timeout_ms) {
    g_armed = false;
    return vmod::unhook_all(timeout_ms);
}

}  // namespace gamebridge
