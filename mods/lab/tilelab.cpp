// TileLab: a developer's experiment. Never part of a package.
//
// The game's phone is drawn by the game's UI from data its scripts keep
// (docs/research/phone-ui.md). The scripts tell the UI about that data through
// a handful of natives: "this object is a binding root", "this list was
// emptied", "this list got an item", "this field changed". TileLab listens at
// those natives and writes down every call, so that we can see what the
// home-screen script does, and in what order, when the phone comes up.
//
// Its second half tries what it learned: when the script has filled the home
// screen's grid, it adds one more app to it, the way the script does (an item
// object made by the game's own allocator, put in the list, and the "this
// list got an item" native called). What the item says is in tilelab.json
// beside the log, read again whenever the file changes:
//
//   {"inject": true, "app": "0x5653484F", "label": "0x56534C42", "text": "Marketplace",
//    "icon": "0x45A89A7F0A26424B"}
//
// "label" is the hash the UI asks the game's text tables for. With "text" the
// lab answers that question itself (a function of the game is replaced for
// it), so a label of our own can say anything.
//
// It is loaded into the running game by the probe (docs/kb/hot-reload.md):
//
//   tools\probe.ps1 "load <build>\TileLab.dll <folder for its log>"
//   tools\probe.ps1 "unload TileLab.dll"
//
// The addresses are those of build 1.0.2.1 (image b99f876b74d4a77f); every
// one is checked against the bytes expected there before anything is hooked.
#include <algorithm>
#include <array>
#include <atomic>
#include <cstdarg>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <optional>
#include <string>

#include <windows.h>

#include "vmod/hook.h"
#include "vmod/json.h"
#include "vmod/log.h"
#include "vmod/picture.h"
#include "vmod/title.h"
#include "vmod/util.h"

namespace {

constexpr const char* kBuild = "b99f876b74d4a77f";

/// What a native is called with: the script's cells in, the cells out.
struct NativeContext {
    uint64_t* args;
    uint64_t* ret;
    int32_t argc;
    int32_t retc;
};

enum Kind : uint8_t { kRegister, kUnregister, kCleared, kAppended, kChanged, kText, kKinds };

const char* const kKindName[kKinds] = {"register", "unregister", "cleared", "appended", "changed", "text"};

struct Event {
    uint32_t ms;
    uint32_t thread;
    uint8_t kind;
    int32_t argc;
    uint64_t a[3];
    uint64_t x[3];  // what the arguments pointed to at that moment
};

// Written by the game's threads inside the hooks, read by our own thread.
constexpr uint32_t kRing = 16384;
std::array<Event, kRing> g_ring;
std::atomic<uint32_t> g_written{0};

/// A read that cannot fault: the game frees and moves its objects.
template <class T>
T peek(uint64_t address, T fallback = T{}) {
    T value{};
    if (address < 0x10000 || !vmod::safe_read(static_cast<uintptr_t>(address), value)) return fallback;
    return value;
}

// ---- the experiment: one more app in the home screen's grid -----------------

constexpr uint32_t kHomeName = 0x5AF9E133;  // "UiHomeScreenApp"
constexpr uint32_t kHomeType = 0x910D6A0F;  // its class
constexpr uint32_t kItemType = 0x5E564F80;  // a grid item's class
constexpr uint32_t kCellType = 0x3300F2B0;  // the cell a list element points to; the cell points to the item
constexpr uint64_t kGridField = 0x30;       // the grid's list, in the home object

constexpr uintptr_t kNewObject = 0x7CD470;        // void new(object** out, class*)
constexpr uintptr_t kAppendedNative = 0x44CC7C0;  // the native "this list got an item"

// What the worker thread read from tilelab.json.
std::atomic<bool> g_inject{false};
std::atomic<uint32_t> g_app{0};
std::atomic<uint32_t> g_label{0};
std::atomic<uint64_t> g_icon{0};

// Only the script's thread touches these (inside the hooks).
uintptr_t g_title_base = 0;
uint64_t g_home_object = 0;
uint32_t g_fill_thread = 0;
uint32_t g_fill_appends = 0;
bool g_filling = false;
thread_local bool g_own_call = false;  // this thread is inside a native we called ourselves

// The experiment's own notes: written inside the hook, logged by the worker.
std::array<char[400], 64> g_notes;
std::atomic<uint32_t> g_notes_written{0};

// From any thread: each call takes a line of its own. The worker may print a
// line a moment before it is complete; the next print has it whole.
std::atomic<uint32_t> g_notes_taken{0};
void note(const char* format, ...) {
    const uint32_t mine = g_notes_taken.fetch_add(1, std::memory_order_relaxed);
    char* line = g_notes[mine % g_notes.size()];
    va_list args;
    va_start(args, format);
    vsnprintf(line, sizeof g_notes[0], format, args);
    va_end(args);
    uint32_t seen = g_notes_written.load(std::memory_order_relaxed);
    while (seen < mine + 1 && !g_notes_written.compare_exchange_weak(seen, mine + 1, std::memory_order_release)) {}
}

// ---- a label of our own --------------------------------------------------------

// What the game's lookup answers with: one of its text records. The records
// of a text table lie in a row, each a virtual-function table and the text
// (UTF-8, zero-ended).
struct TextRecord {
    void* vtable;
    const char* text;
};

constexpr uintptr_t kTextLookup = 0x37580D0;  // TextRecord* lookup(handle*, hash, flag, out*)
using TextLookup = const TextRecord* (*)(void* handle, uint32_t hash, uint8_t flag, void* out);
TextLookup g_text_original = nullptr;

// Our one record. Its function table is taken from the first real answer.
std::atomic<void*> g_text_vtable{nullptr};
TextRecord g_our_record{};

// Two buffers and a pointer to the one in use: the worker writes the other
// one and then swaps, so a reader never sees half a text.
char g_text_buffers[2][96] = {};
std::atomic<const char*> g_text{nullptr};
std::atomic<uint32_t> g_text_asked{0};
std::atomic<uint32_t> g_text_known_logged{0};

// More texts of our own, by hash: two tables and a pointer to the one in use.
struct OwnText {
    uint32_t hash;
    char text[96];
};
struct OwnTexts {
    uint32_t count;
    OwnText items[24];
};
OwnTexts g_text_tables[2];
std::atomic<const OwnTexts*> g_texts{nullptr};
TextRecord g_our_records[24];

/// The game's text lookup, replaced: it runs first, as it was, and only when
/// it knows no text for our label's hash is ours given. Any thread.
const TextRecord* text_lookup(void* handle, uint32_t hash, uint8_t flag, void* out) {
    const TextRecord* found = g_text_original(handle, hash, flag, out);
    if (found) {
        if (!g_text_vtable.load(std::memory_order_relaxed)) g_text_vtable = found->vtable;
        // Once, for a label that is known to exist: what a real answer looks like.
        if (hash == 0x5F4B6E6F && g_text_known_logged.exchange(1) == 0) {
            note("text: the game's answer for 5F4B6E6F (flag %u, out %p) is at %p: table %p, text \"%.40s\"", flag, out,
                 static_cast<const void*>(found), found->vtable, found->text ? found->text : "(none)");
        }
        return found;
    }
    void* vtable = g_text_vtable.load(std::memory_order_relaxed);
    if (const OwnTexts* table = g_texts.load(std::memory_order_acquire); table && vtable && hash != 0) {
        for (uint32_t k = 0; k < table->count; ++k) {
            if (table->items[k].hash != hash) continue;
            g_our_records[k].vtable = vtable;
            g_our_records[k].text = table->items[k].text;
            return &g_our_records[k];
        }
    }
    const char* ours = g_text.load(std::memory_order_acquire);
    if (ours && vtable && hash != 0 && hash == g_label.load(std::memory_order_relaxed)) {
        if (g_text_asked.fetch_add(1) == 0)
            note("text: asked for our label %08X (flag %u, out %p): answered", hash, flag, out);
        g_our_record.vtable = vtable;
        g_our_record.text = ours;
        return &g_our_record;
    }
    return nullptr;
}

// ---- a picture of our own ------------------------------------------------------

// The UI asks one function for the picture that belongs to a 64-bit key (an
// icon's key, the wallpaper's key). The function finds the key's record, takes
// the record's texture from a table and wraps it in an object the UI can draw.
// It is replaced here: for our own key the same wrapping is done with a
// texture the game makes for us from our own pixels.
constexpr uintptr_t kResolver = 0x4037A10;         // image* resolve(this, how, u64 key, const float size[4])
constexpr uintptr_t kWrap = 0x4036F20;             // image* wrap(context, texture, 0, flags, 0x3FFFFF, key, size)
constexpr uintptr_t kPictureRecord = 0x4F66960;    // record* find(u64 key); its u16 at +6 is its place in the table
constexpr uintptr_t kPictureTable = 0x9C3E108;     // global: 16-byte entries, the texture first
constexpr uintptr_t kTextureDescribe = 0x501F4A0;  // fills in a texture's description
constexpr uintptr_t kTextureFromPixels =
    0x34BEB0;  // texture* make(0, description, 0, 2, source, 8, 0, zeros, 0, existing)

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

// Our pictures: read once by the worker and never freed (the game may still
// read the pixels after this DLL is gone). The texture is made on first use,
// on the game's thread that asks for it.
struct OwnPicture {
    uint64_t key = 0;
    uint32_t width = 0;
    uint32_t height = 0;
    uint8_t* rgba = nullptr;
    std::atomic<void*> texture{nullptr};
    std::atomic<int> state{0};  // 0 not made, 1 being made, 2 made, 3 could not be made
    std::atomic<uint32_t> asked{0};
    // The key of a picture of the game's own that is loaded whenever ours is
    // shown: the game looks a key up before it asks for the picture, and for
    // ours it is given that picture's record.
    std::atomic<uint64_t> alias{0};
};
OwnPicture g_pictures[12];
std::atomic<uint32_t> g_picture_count{0};
std::atomic<uint32_t> g_picture_format{0x1C};  // DXGI's number: 0x1C is 8 bits each of red, green, blue, alpha
std::atomic<uint32_t> g_picture_a7{0};
std::atomic<bool> g_watch_pictures{false};

std::atomic<uint64_t> g_seen_keys[96];
std::atomic<uint32_t> g_seen_count{0};

bool first_time(uint64_t key) {
    const uint32_t seen = (std::min)(g_seen_count.load(std::memory_order_relaxed), 96u);
    for (uint32_t k = 0; k < seen; ++k) {
        if (g_seen_keys[k].load(std::memory_order_relaxed) == key) return false;
    }
    const uint32_t slot = g_seen_count.fetch_add(1, std::memory_order_relaxed);
    if (slot >= 96) return false;
    g_seen_keys[slot] = key;
    return true;
}

/// Bytes as text, for the notes.
void hex(char* out, size_t room, uint64_t address, size_t count) {
    size_t used = 0;
    for (size_t k = 0; k < count && used + 3 < room; ++k) {
        used += std::snprintf(out + used, room - used, "%02X%s", peek<uint8_t>(address + k), (k % 8 == 7) ? " " : "");
    }
    if (room) out[(std::min)(used, room - 1)] = 0;
}

void note_texture(const char* what, uint64_t texture) {
    char bytes[2][200];
    hex(bytes[0], sizeof bytes[0], texture, 0x50);
    hex(bytes[1], sizeof bytes[1], texture + 0x50, 0x50);
    note("picture: %s %llX +00: %s", what, static_cast<unsigned long long>(texture), bytes[0]);
    note("picture: %s %llX +50: %s", what, static_cast<unsigned long long>(texture), bytes[1]);
}

/// The image for one of our own keys, or null when it cannot be given.
void* our_picture(OwnPicture& picture, void* self, void* how, uint64_t key, const float* size) {
    if (picture.state.load() == 0) {
        int expected = 0;
        if (!picture.state.compare_exchange_strong(expected, 1)) return nullptr;
        alignas(16) uint8_t description[16] = {};
        reinterpret_cast<TextureDescribe>(g_title_base + kTextureDescribe)(
            description, static_cast<uint8_t>(g_picture_format.load()), picture.width, picture.height, 1, 0,
            static_cast<uint8_t>(g_picture_a7.load()), 1, 1);
        struct Source {
            const void* pixels;
            uint64_t bytes;
            uint8_t rest[0x18];
        } source{};
        source.pixels = picture.rgba;
        source.bytes = uint64_t{picture.width} * picture.height * 4;
        alignas(16) uint8_t zeros[0x30] = {};
        void* texture = reinterpret_cast<TextureFromPixels>(g_title_base + kTextureFromPixels)(
            0, description, 0, 2, &source, 8, 0, zeros, nullptr, nullptr);
        const uint64_t t = reinterpret_cast<uint64_t>(texture);
        const uint16_t w = peek<uint16_t>(t + 0x38), h = peek<uint16_t>(t + 0x3A);
        note("picture: texture %p made for key %016llX from %ux%u pixels on thread %lu; it says %ux%u", texture,
             static_cast<unsigned long long>(key), picture.width, picture.height, GetCurrentThreadId(), w, h);
        if (!texture || w != picture.width || h != picture.height) {
            picture.state = 3;
            return nullptr;
        }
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
        reinterpret_cast<Wrap>(g_title_base + kWrap)(context, picture.texture.load(), 0, flags, 0x3FFFFF, key, copy);
    if (picture.asked.fetch_add(1) < 2) {
        note("picture: our key %016llX was asked for on thread %lu (flags %X): image %p",
             static_cast<unsigned long long>(key), GetCurrentThreadId(), flags, image);
    }
    return image;
}

/// The game's "record of this key", replaced: our keys answer with the record
/// of the picture they stand in for. Any thread, very often.
PictureRecord g_find_original = nullptr;
void* find_record(uint64_t key) {
    const uint32_t pictures = g_picture_count.load(std::memory_order_acquire);
    for (uint32_t k = 0; k < pictures; ++k) {
        if (g_pictures[k].key != key) continue;
        if (const uint64_t alias = g_pictures[k].alias.load(std::memory_order_relaxed)) return g_find_original(alias);
        break;
    }
    return g_find_original(key);
}

/// The game's "picture for this key", replaced. Any thread.
void* resolve(void* self, void* how, uint64_t key, const float* size) {
    const uint32_t pictures = g_picture_count.load(std::memory_order_acquire);
    for (uint32_t k = 0; k < pictures; ++k) {
        if (g_pictures[k].key != key) continue;
        if (void* image = our_picture(g_pictures[k], self, how, key, size)) return image;
        break;
    }
    void* image = g_resolver_original(self, how, key, size);
    if (g_watch_pictures.load(std::memory_order_relaxed) && first_time(key)) {
        const uint64_t record =
            reinterpret_cast<uint64_t>(reinterpret_cast<PictureRecord>(g_title_base + kPictureRecord)(key));
        const uint32_t index = peek<uint16_t>(record + 6);
        const uint64_t entry = record ? peek<uint64_t>(g_title_base + kPictureTable) + 16ull * index : 0;
        const uint64_t texture = peek<uint64_t>(entry);
        note(
            "picture: key %016llX on thread %lu, self %p, how %p (+10: %X), size %.1f %.1f %.1f %.1f: image %p; "
            "record %llX, place %u, state %u/%u, texture %llX, %ux%u",
            static_cast<unsigned long long>(key), GetCurrentThreadId(), self, how,
            peek<uint32_t>(reinterpret_cast<uint64_t>(how) + 0x10), size[0], size[1], size[2], size[3], image,
            static_cast<unsigned long long>(record), index, peek<uint8_t>(entry + 0xC), peek<uint8_t>(entry + 0xE),
            static_cast<unsigned long long>(texture), peek<uint16_t>(texture + 0x38), peek<uint16_t>(texture + 0x3A));
        if (texture) note_texture("texture", texture);
    }
    return image;
}

template <class T>
T& at(uint64_t address) {
    return *reinterpret_cast<T*>(static_cast<uintptr_t>(address));
}

/// Adds our app as the grid's last item. Runs on the script's thread, between
/// two of its native calls, so nothing else touches the script's objects. The
/// only moments at which the game may move objects are the two allocations,
/// so everything is read again from the home object after each.
void inject() {
    const uint64_t field = g_home_object + kGridField;
    auto grid = [&](uint64_t& list, uint64_t& storage, uint32_t& count, uint32_t& room) {
        list = peek<uint64_t>(field);
        storage = peek<uint64_t>(list + 8);
        count = peek<uint32_t>(list + 0x10);
        room = peek<uint32_t>(storage + 8);
        return list && storage;
    };
    uint64_t list = 0, storage = 0;
    uint32_t count = 0, room = 0;
    if (!grid(list, storage, count, room) || count == 0 || count > room) {
        note("inject: the grid cannot be read (list %llX storage %llX count %u room %u)",
             static_cast<unsigned long long>(list), static_cast<unsigned long long>(storage), count, room);
        return;
    }
    if (count == room) {
        note("inject: the grid's storage is full (%u of %u): growing it is not written yet", count, room);
        return;
    }
    const uint64_t first_cell = peek<uint64_t>(storage + 0x28);
    const uint64_t cell_class = peek<uint64_t>(first_cell);
    const uint64_t item_class = peek<uint64_t>(peek<uint64_t>(first_cell + 8));
    if (peek<uint32_t>(cell_class + 0x18) != kCellType || peek<uint32_t>(item_class + 0x18) != kItemType) {
        note("inject: the grid's first item is not what was expected (classes %llX %llX)",
             static_cast<unsigned long long>(cell_class), static_cast<unsigned long long>(item_class));
        return;
    }
    for (uint32_t k = 0; k < count; ++k) {
        const uint64_t item = peek<uint64_t>(peek<uint64_t>(storage + 0x28 + 8ull * k) + 8);
        if (peek<uint32_t>(item + 8) == g_app.load()) return;  // already there
    }

    using NewObject = void (*)(uint64_t* out, uint64_t cls);
    const auto new_object = reinterpret_cast<NewObject>(g_title_base + kNewObject);

    // The cell goes straight into the list's storage, past its count: the
    // game's allocator writes it there itself, and so it is never unowned.
    new_object(&at<uint64_t>(storage + 0x28 + 8ull * count), cell_class);
    uint32_t count_now = 0;
    if (!grid(list, storage, count_now, room) || count_now != count) {
        note("inject: the grid changed under the first allocation");
        return;
    }
    uint64_t cell = peek<uint64_t>(storage + 0x28 + 8ull * count);
    if (!cell || peek<uint64_t>(cell) != cell_class) {
        note("inject: no cell came back");
        return;
    }
    new_object(&at<uint64_t>(cell + 8), item_class);
    if (!grid(list, storage, count_now, room) || count_now != count) {
        note("inject: the grid changed under the second allocation");
        return;
    }
    cell = peek<uint64_t>(storage + 0x28 + 8ull * count);
    const uint64_t item = peek<uint64_t>(cell + 8);
    if (!cell || !item || peek<uint64_t>(item) != item_class) {
        // The cell moved while its item was made: leave the count as it is.
        at<uint64_t>(storage + 0x28 + 8ull * count) = 0;
        note("inject: the item did not arrive in its cell; nothing was added");
        return;
    }
    at<uint32_t>(item + 0x08) = g_app.load();
    at<uint32_t>(item + 0x0C) = g_label.load();
    at<uint64_t>(item + 0x10) = g_icon.load();
    at<uint8_t>(item + 0x18) = 0;  // no dot
    at<uint8_t>(item + 0x19) = 1;  // enabled
    at<uint32_t>(list + 0x10) = count + 1;
    at<uint32_t>(list + 0x14) += 1;

    // Tell the UI, through the native the script itself uses.
    uint64_t cells_in[1] = {field};
    uint64_t cells_out[1] = {0};
    NativeContext call{cells_in, cells_out, 1, 0};
    using Native = void (*)(NativeContext*);
    g_own_call = true;
    reinterpret_cast<Native>(g_title_base + kAppendedNative)(&call);
    g_own_call = false;
    note("inject: added app %08X as item %u (item %llX, cell %llX, list %llX)", g_app.load(), count,
         static_cast<unsigned long long>(item), static_cast<unsigned long long>(cell),
         static_cast<unsigned long long>(list));
}

// ---- one more property in the game's Real Estate app ---------------------------

// The native call a hook is in right now, on this thread.
thread_local NativeContext* g_current_call = nullptr;

constexpr uint32_t kEstateName = 0xE06EF16F;      // the app's binding root
constexpr uint32_t kEstateType = 0xAD42875B;      // its class
constexpr uint32_t kEstateItemType = 0xDCCDEE30;  // a listing's class
constexpr uint64_t kEstateList = 0x38;            // the listings, in the root
constexpr uint32_t kTextAvailable = 0x616AD1FF;   // "N Properties Available": asked for right after the fill

std::atomic<bool> g_estate_inject{false};
std::atomic<uint32_t> g_estate_name{0};
std::atomic<uint32_t> g_estate_place{0};
std::atomic<uint64_t> g_estate_picture{0};
std::atomic<uint32_t> g_estate_images{1};
std::atomic<uint32_t> g_estate_price{0};

std::atomic<uint32_t> g_estate_owned_text{0};  // the hash of our "Owned" text
std::atomic<bool> g_estate_owned{false};
std::atomic<int> g_estate_index{-1};      // where our listing is in the list; -1: not there
std::atomic<bool> g_sheet_open{false};    // the sheet with "Buy" is up for our listing
std::atomic<uint64_t> g_estate_class{0};  // the root's class

// Touched by one script thread at a time.
uint64_t g_estate_root = 0;  // where the root was when it was registered (it moves once, out of the young part)
uint32_t g_estate_thread = 0;
uint32_t g_estate_appends = 0;
bool g_estate_filling = false;

// The classes of a text's parameters, learned from a call of the script's own.
std::atomic<uint64_t> g_array_class{0};
std::atomic<uint64_t> g_element_class{0};
std::atomic<uint64_t> g_number_class{0};

constexpr uintptr_t kTextNative = 0x37589B0;     // text* text(table, hash, parameters)
constexpr uintptr_t kChangedNative = 0x44CC9A0;  // "this field changed"
using Native = void (*)(NativeContext*);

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
    reinterpret_cast<Native>(g_title_base + kTextNative)(&call);
    g_own_call = false;
    return out[0];
}

void tell_changed(uint64_t field) {
    uint64_t in[1] = {field};
    uint64_t out[1] = {0};
    NativeContext call{in, out, 1, 0};
    g_own_call = true;
    reinterpret_cast<Native>(g_title_base + kChangedNative)(&call);
    g_own_call = false;
}

/// Stores a reference into a field of a script object, the way the game's
/// own code does: an old object that now points at a young one is noted in
/// the card table, or the next collection would not see the reference.
void store_reference(uint64_t slot, uint64_t value) {
    at<uint64_t>(slot) = value;
    const uint64_t young = peek<uint64_t>(g_title_base + 0xABCE178);
    const uint64_t heap = peek<uint64_t>(g_title_base + 0xABCE1E8);
    const uint64_t cards = peek<uint64_t>(g_title_base + 0xABCE1F8);
    if (young && cards && value >= young && value <= young + 0x1FFFFF && slot >= heap && slot - heap < 0x1000000) {
        at<uint8_t>(cards + ((slot - heap) >> 9)) = 1;
    }
}

/// Our listing's item, read through the root as it is now. 0: not found.
uint64_t estate_item(uint64_t root) {
    const int index = g_estate_index.load();
    if (!root || index < 0) return 0;
    const uint64_t list = peek<uint64_t>(root + kEstateList);
    const uint64_t storage = peek<uint64_t>(list + 8);
    if (static_cast<uint32_t>(index) >= peek<uint32_t>(list + 0x10)) return 0;
    const uint64_t item = peek<uint64_t>(peek<uint64_t>(storage + 0x28 + 8ull * static_cast<uint32_t>(index)) + 8);
    return peek<uint32_t>(item + 0x18) == g_estate_name.load() ? item : 0;
}

/// Where the app's root object is now. It is made in the young part of the
/// heap and moves out of it once; nothing of ours is told when. So: look for
/// an object of its class that holds the app's name and our listing, in the
/// old part first.
uint64_t find_estate_root() {
    const uint64_t cls = g_estate_class.load();
    const uint64_t heap = peek<uint64_t>(g_title_base + 0xABCE1E8);
    const uint64_t young = peek<uint64_t>(g_title_base + 0xABCE178);
    if (!cls || !heap) return 0;
    auto good = [&](uint64_t at_address) {
        return peek<uint64_t>(at_address) == cls && peek<uint32_t>(at_address + 0x0C) == 0x67158214 &&
               estate_item(at_address) != 0;
    };
    static uint64_t chunk[0x2000];  // 64 KB at a time; one script thread at a time comes here
    for (uint64_t at_address = heap; at_address < heap + 0x1000000; at_address += sizeof chunk) {
        if (young && at_address >= young && at_address < young + 0x200000) continue;
        if (!vmod::safe_read(static_cast<uintptr_t>(at_address), chunk, sizeof chunk)) continue;
        for (size_t k = 0; k < std::size(chunk); ++k) {
            if (chunk[k] == cls && good(at_address + 8 * k)) return at_address + 8 * k;
        }
    }
    return good(g_estate_root) ? g_estate_root : 0;
}

bool inject_estate() {
    const uint64_t field = g_estate_root + kEstateList;
    auto listings = [&](uint64_t& list, uint64_t& storage, uint32_t& count, uint32_t& room) {
        list = peek<uint64_t>(field);
        storage = peek<uint64_t>(list + 8);
        count = peek<uint32_t>(list + 0x10);
        room = peek<uint32_t>(storage + 8);
        return list && storage;
    };
    uint64_t list = 0, storage = 0;
    uint32_t count = 0, room = 0;
    if (!listings(list, storage, count, room) || count == 0 || count >= room) {
        note("estate: no room or nothing to copy from (list %llX storage %llX count %u room %u)",
             static_cast<unsigned long long>(list), static_cast<unsigned long long>(storage), count, room);
        return false;
    }
    const uint64_t first_cell = peek<uint64_t>(storage + 0x28);
    const uint64_t first_item = peek<uint64_t>(first_cell + 8);
    const uint64_t cell_class = peek<uint64_t>(first_cell);
    const uint64_t item_class = peek<uint64_t>(first_item);
    const uint32_t kind = peek<uint32_t>(first_item + 0x60);
    if (peek<uint32_t>(cell_class + 0x18) != kCellType || peek<uint32_t>(item_class + 0x18) != kEstateItemType) {
        note("estate: the first listing is not what was expected (classes %llX %llX)",
             static_cast<unsigned long long>(cell_class), static_cast<unsigned long long>(item_class));
        return false;
    }
    for (uint32_t k = 0; k < count; ++k) {
        const uint64_t item = peek<uint64_t>(peek<uint64_t>(storage + 0x28 + 8ull * k) + 8);
        if (peek<uint32_t>(item + 0x18) == g_estate_name.load()) return false;  // already there
    }
    using NewObject = void (*)(uint64_t* out, uint64_t cls);
    const auto new_object = reinterpret_cast<NewObject>(g_title_base + kNewObject);
    new_object(&at<uint64_t>(storage + 0x28 + 8ull * count), cell_class);
    uint32_t count_now = 0;
    if (!listings(list, storage, count_now, room) || count_now != count) {
        note("estate: the list changed under the first allocation");
        return false;
    }
    uint64_t cell = peek<uint64_t>(storage + 0x28 + 8ull * count);
    if (!cell || peek<uint64_t>(cell) != cell_class) {
        note("estate: no cell came back");
        return false;
    }
    new_object(&at<uint64_t>(cell + 8), item_class);
    if (!listings(list, storage, count_now, room) || count_now != count) {
        note("estate: the list changed under the second allocation");
        return false;
    }
    cell = peek<uint64_t>(storage + 0x28 + 8ull * count);
    const uint64_t item = peek<uint64_t>(cell + 8);
    const uint64_t model = peek<uint64_t>(peek<uint64_t>(storage + 0x28) + 8);  // the first listing, where it is now
    if (!cell || !item || peek<uint64_t>(item) != item_class || peek<uint64_t>(model) != item_class) {
        at<uint64_t>(storage + 0x28 + 8ull * count) = 0;
        note("estate: the listing did not arrive in its cell; nothing was added");
        return false;
    }
    at<uint32_t>(item + 0x08) = count;
    at<uint32_t>(item + 0x18) = g_estate_name.load();
    at<uint32_t>(item + 0x40) = g_estate_place.load();
    at<uint64_t>(item + 0x48) = g_estate_picture.load();
    at<uint32_t>(item + 0x60) = kind;
    at<uint32_t>(item + 0x64) = g_estate_images.load();
    // The three made-up texts (price, a second line, "IMAGE 1/N"): first those
    // of the first listing. No allocation happens between the reads and the
    // writes, so the references are good.
    store_reference(item + 0x20, peek<uint64_t>(model + 0x20));
    store_reference(item + 0x28, peek<uint64_t>(model + 0x28));
    store_reference(item + 0x70, peek<uint64_t>(model + 0x70));
    // Our picture stands in for the first listing's, which is loaded whenever the app is up.
    const uint64_t model_picture = peek<uint64_t>(model + 0x48);
    for (uint32_t k = 0; k < g_picture_count.load(); ++k) {
        if (g_pictures[k].key == g_estate_picture.load() && !g_pictures[k].alias.load())
            g_pictures[k].alias = model_picture;
    }
    // Then texts of our own. Each call may move every object: the item is
    // found again through the list after each.
    auto item_now = [&]() -> uint64_t {
        uint64_t l = 0, st = 0;
        uint32_t c = 0, r = 0;
        if (!listings(l, st, c, r)) return 0;
        const uint64_t found = peek<uint64_t>(peek<uint64_t>(st + 0x28 + 8ull * count) + 8);
        return peek<uint64_t>(found) == item_class ? found : 0;
    };
    {
        const bool owned = g_estate_owned.load() && g_estate_owned_text.load();
        const uint64_t price[1] = {g_estate_price.load()};
        const uint64_t text =
            owned ? make_text(g_estate_owned_text.load(), nullptr, 0) : make_text(0xB3B8E6FD, price, 1);
        const uint64_t there = item_now();
        if (text && there) store_reference(there + 0x20, text);
        const uint64_t images[2] = {1, g_estate_images.load()};
        const uint64_t counter = make_text(0xFAFEC59B, images, 2);
        const uint64_t there2 = item_now();
        if (counter && there2) store_reference(there2 + 0x70, counter);
        note("estate: texts made: price %llX, counter %llX", static_cast<unsigned long long>(text),
             static_cast<unsigned long long>(counter));
    }
    if (!listings(list, storage, count_now, room) || count_now != count || !item_now()) {
        note("estate: the list changed while the texts were made; nothing was added");
        return false;
    }
    at<uint32_t>(list + 0x10) = count + 1;
    at<uint32_t>(list + 0x14) += 1;
    g_estate_index = static_cast<int>(count);

    uint64_t cells_in[1] = {field};
    uint64_t cells_out[1] = {0};
    NativeContext call{cells_in, cells_out, 1, 0};
    using Native = void (*)(NativeContext*);
    g_own_call = true;
    reinterpret_cast<Native>(g_title_base + kAppendedNative)(&call);
    g_own_call = false;
    note("estate: added listing %u (item %llX, cell %llX, list %llX)", count, static_cast<unsigned long long>(item),
         static_cast<unsigned long long>(cell), static_cast<unsigned long long>(list));
    return true;
}

// ---- the sheet with "Buy", for our listing --------------------------------------

constexpr uint32_t kEventSelect = 0xB841988C;
constexpr uint32_t kWidgetListings = 0x45021B6F;     // the list of listings
constexpr uint32_t kWidgetBack = 0x728E4B44;         // the "BACK" prompt
constexpr uint32_t kWidgetDestination = 0xFE04ADFB;  // "Set Destination"
constexpr uint32_t kWidgetMap = 0x2CF2E143;          // "View on Map"
constexpr uint32_t kTextBuy = 0x4DC9F8C8;            // "Buy ($N)"

/// Puts the game's own sheet up for our listing, the way its script does for
/// its own: the fields of the root, then "changed" for each.
bool open_sheet() {
    const uint64_t price[1] = {g_estate_price.load()};
    const uint64_t buy = make_text(kTextBuy, price, 1);
    const uint64_t root = find_estate_root();  // after the allocation
    if (!root || !buy) {
        note("estate: the sheet cannot be put up (root %llX, text %llX)", static_cast<unsigned long long>(root),
             static_cast<unsigned long long>(buy));
        return false;
    }
    const bool can_buy = !g_estate_owned.load();
    store_reference(root + 0x68, buy);
    at<uint8_t>(root + 0x60) = 1;
    at<uint32_t>(root + 0x84) = 0;
    at<uint8_t>(root + 0x71) = 1;
    at<uint8_t>(root + 0x70) = 1;
    at<uint8_t>(root + 0x61) = can_buy ? 1 : 0;
    at<uint32_t>(root + 0x88) = can_buy ? 0 : 1;
    for (uint64_t field : {0x60, 0x84, 0x71, 0x70, 0x61, 0x88, 0x68}) tell_changed(root + field);
    g_sheet_open = true;
    note("estate: the sheet is up (root %llX)", static_cast<unsigned long long>(root));
    return true;
}

void close_sheet() {
    g_sheet_open = false;
    const uint64_t root = find_estate_root();
    if (!root) return;
    at<uint8_t>(root + 0x60) = 0;
    at<uint32_t>(root + 0x84) = 1;
    at<uint32_t>(root + 0x88) = 0xFFFFFFFFu;
    at<uint8_t>(root + 0x71) = 0;
    at<uint8_t>(root + 0x70) = 0;
    at<uint8_t>(root + 0x61) = 0;
    at<uint64_t>(root + 0x68) = 0;
    for (uint64_t field : {0x60, 0x84, 0x88, 0x71, 0x70, 0x61, 0x68}) tell_changed(root + field);
}

/// What the player chose on our sheet; the worker thread logs it.
std::atomic<uint32_t> g_estate_bought{0};

void buy_estate() {
    close_sheet();
    g_estate_owned = true;
    g_estate_bought.fetch_add(1);
    // The listing now says "Owned" where the price was.
    if (const uint32_t owned = g_estate_owned_text.load()) {
        const uint64_t text = make_text(owned, nullptr, 0);
        const uint64_t item = estate_item(find_estate_root());
        if (text && item) {
            store_reference(item + 0x20, text);
            tell_changed(item + 0x20);
        }
    }
    note("estate: bought");
}

void follow_estate(Kind kind, const Event& e) {
    if (kind == kRegister) {
        if (static_cast<uint32_t>(e.a[0]) == kEstateName && e.x[1] == kEstateType) {
            g_estate_root = e.a[1];
            g_estate_class = e.x[0];
            g_estate_thread = e.thread;
            g_estate_appends = 0;
            g_estate_filling = true;
            g_estate_index = -1;
            g_sheet_open = false;
        }
        return;
    }
    if (!g_estate_root) return;
    if (kind == kUnregister) {
        // The root may have moved since: it is known by its class.
        if (peek<uint64_t>(e.a[0]) == g_estate_class.load()) {
            g_estate_root = 0;
            g_estate_filling = false;
            g_estate_index = -1;
            g_sheet_open = false;
        }
        return;
    }
    if (!g_estate_filling || e.thread != g_estate_thread) return;
    if (kind == kAppended && e.a[0] == g_estate_root + kEstateList) {
        ++g_estate_appends;
        return;
    }
    if (kind == kText && static_cast<uint32_t>(e.a[1]) == kTextAvailable) {
        g_estate_filling = false;
        if (g_estate_inject.load() && inject_estate() && g_current_call) {
            // "N Properties Available": one more. The script's parameters may
            // have moved under our allocations, so they are read from the call.
            const uint64_t parameters = g_current_call->args[2];
            const uint64_t box = peek<uint64_t>(parameters + 0x28);
            if (peek<uint32_t>(parameters + 8) == 1 && peek<uint64_t>(box) == g_number_class.load() && box) {
                at<uint64_t>(box + 8) += 1;
            }
        }
    }
}

/// Follows the home screen's script through one fill of its grid.
void follow(Kind kind, const Event& e) {
    if (g_own_call) return;
    follow_estate(kind, e);
    if (kind == kRegister) {
        if (static_cast<uint32_t>(e.a[0]) == kHomeName && e.x[1] == kHomeType) {
            g_home_object = e.a[1];
            g_filling = false;
        }
        return;
    }
    if (!g_home_object) return;
    if (kind == kUnregister) {
        if (e.a[0] == g_home_object) g_home_object = 0, g_filling = false;
        return;
    }
    const uint64_t field = g_home_object + kGridField;
    if (kind == kCleared && e.a[0] == field) {
        g_filling = true;
        g_fill_thread = e.thread;
        g_fill_appends = 0;
        return;
    }
    if (!g_filling || e.thread != g_fill_thread) return;
    if (kind == kAppended && e.a[0] == field) {
        ++g_fill_appends;
        return;
    }
    // The grid's items come one after the other with nothing but "changed"
    // between them; the first text the script asks for afterwards ends the fill.
    if (kind == kText && g_fill_appends > 0) {
        g_filling = false;
        if (g_inject.load()) inject();
    }
}

std::atomic<uint32_t> g_text_dumps{0};

// ---- what the phone's scripts are told: the UI's events -------------------------

// A script asks "is there an event on this channel", reads it and takes it
// off with three natives. The one that reads is replaced here, to see what an
// event looks like.
constexpr uintptr_t kEventPeek = 0x44CCBA0;  // bool peek(channel, out*)
using NativeHandler = void (*)(NativeContext*);
NativeHandler g_event_peek_original = nullptr;
std::atomic<uint32_t> g_estate_view{0};
std::atomic<uint32_t> g_events_noted{0};

void event_peek(NativeContext* ctx) {
    g_event_peek_original(ctx);
    if (!ctx || ctx->argc < 2 || !ctx->args || !ctx->ret || !(ctx->ret[0] & 1)) return;
    if (g_events_noted.fetch_add(1) >= 400) return;
    char bytes[200];
    hex(bytes, sizeof bytes, ctx->args[1], 0x40);
    note("event: channel %08X on thread %lu, at %llX: %s", static_cast<uint32_t>(ctx->args[0]), GetCurrentThreadId(),
         static_cast<unsigned long long>(ctx->args[1]), bytes);
}

/// The script's "read the next event", replaced: the events that belong to
/// our listing are acted on here and reach the script as events of no kind.
void event_filter(NativeContext* ctx) {
    event_peek(ctx);
    if (!ctx || ctx->argc < 2 || !ctx->args || !ctx->ret || !(ctx->ret[0] & 1)) return;
    if (static_cast<uint32_t>(ctx->args[0]) != 0xC44A10D7) return;  // the phone's channel
    const uint64_t event = ctx->args[1];
    const uint32_t type = peek<uint32_t>(event), index = peek<uint32_t>(event + 4), widget = peek<uint32_t>(event + 8);
    if (g_sheet_open.load()) {
        if (type == kEventSelect) {
            if (widget == kWidgetBack) {
                close_sheet();
            } else if (widget == kWidgetDestination || widget == kWidgetMap) {
                note("estate: %s chosen", widget == kWidgetMap ? "View on Map" : "Set Destination");
                g_estate_view.fetch_add(1);
                close_sheet();
            } else {
                note("estate: the option with widget %08X (place %u) chosen: taken as Buy", widget, index);
                buy_estate();
            }
        }
        at<uint32_t>(event) = 0;
        return;
    }
    const int ours = g_estate_index.load();
    if (ours >= 0 && type == kEventSelect && widget == kWidgetListings && index == static_cast<uint32_t>(ours)) {
        open_sheet();
        at<uint32_t>(event) = 0;
    }
}

HINSTANCE g_instance = nullptr;
vmod::ModHome g_home;
HANDLE g_stop_event = nullptr;
HANDLE g_thread = nullptr;
std::atomic<bool> g_stopped{false};
std::atomic<bool> g_hooked{false};

void record(Kind kind, uintptr_t rcx) {
    const auto* ctx = reinterpret_cast<const NativeContext*>(rcx);
    if (!ctx || ctx->argc < 0 || !ctx->args) return;  // a negative count asks the native for its id
    Event e{};
    e.ms = GetTickCount();
    e.thread = GetCurrentThreadId();
    e.kind = kind;
    e.argc = ctx->argc;
    for (int k = 0; k < 3 && k < ctx->argc; ++k) e.a[k] = ctx->args[k];

    if (kind == kRegister) {
        // (name, object): the object's class, and the class's type name.
        const uint64_t cls = peek<uint64_t>(e.a[1]);
        e.x[0] = cls;
        e.x[1] = peek<uint32_t>(cls + 0x18);
    } else if (kind == kCleared || kind == kAppended || kind == kChanged) {
        // (address of a field): what the field holds; for a list its count.
        const uint64_t held = peek<uint64_t>(e.a[0]);
        e.x[0] = held;
        e.x[1] = peek<uint32_t>(held + 0x10, 0xFFFFFFFFu);
        e.x[2] = peek<uint64_t>(held);
    } else if (kind == kText) {
        // (table, hash, parameters): the first bytes of the parameters.
        e.x[0] = peek<uint64_t>(e.a[2]);
        e.x[1] = peek<uint64_t>(e.a[2] + 8);
        e.x[2] = peek<uint64_t>(e.a[2] + 16);
        const uint32_t hash = static_cast<uint32_t>(e.a[1]);
        if (hash == 0xB3B8E6FD && !g_number_class.load() && peek<uint32_t>(e.a[2] + 8) == 1) {
            g_array_class = peek<uint64_t>(e.a[2]);
            g_element_class = peek<uint64_t>(e.a[2] + 0x20);
            g_number_class = peek<uint64_t>(peek<uint64_t>(e.a[2] + 0x28));
        }
        if ((hash == 0xB3B8E6FD || hash == 0x95D0F118 || hash == 0xFAFEC59B || hash == 0x616AD1FF ||
             hash == 0x4DC9F8C8) &&
            g_text_dumps.fetch_add(1) < 12) {
            char bytes[200];
            hex(bytes, sizeof bytes, e.a[2], 0x50);
            note("text: %08X is asked for with (%llX, parameters at %llX): %s", hash,
                 static_cast<unsigned long long>(e.a[0]), static_cast<unsigned long long>(e.a[2]), bytes);
        }
    }
    const uint32_t slot = g_written.fetch_add(1, std::memory_order_relaxed);
    g_ring[slot % kRing] = e;
    g_current_call = const_cast<NativeContext*>(ctx);
    follow(kind, e);
    g_current_call = nullptr;
}

void on_register(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) { record(kRegister, rcx); }
void on_unregister(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) { record(kUnregister, rcx); }
void on_cleared(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) { record(kCleared, rcx); }
void on_appended(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) { record(kAppended, rcx); }
void on_changed(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) { record(kChanged, rcx); }
void on_text(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) { record(kText, rcx); }

struct Site {
    const char* name;
    uintptr_t rva;
    size_t steal;          // whole instructions at the start, none of them relative
    const char* expected;  // the bytes there in this build
    vmod::EntryHandler handler;
};

// Every handler begins with pushes and `sub rsp, N`: nothing relative.
const Site kSites[] = {
    {"register binding root", 0x44CCEE0, 5, "56 48 83 EC 30 83 79 10 00", on_register},
    {"unregister object", 0x44CE460, 5, "56 48 83 EC 30 83 79 10 00", on_unregister},
    {"array cleared", 0x44CC860, 6, "56 57 48 83 EC 28 83 79 10 00", on_cleared},
    {"array appended", 0x44CC7C0, 6, "56 57 48 83 EC 28 83 79 10 00", on_appended},
    {"field changed", 0x44CC9A0, 6, "56 57 48 83 EC 28 83 79 10 00", on_changed},
    {"localized text", 0x37589B0, 7, "56 57 53 48 83 EC 30 83 79 10 00", on_text},
};

bool bytes_match(uintptr_t address, const char* expected) {
    auto pattern = vmod::parse_pattern(expected);
    if (!pattern) return false;
    std::vector<uint8_t> there(pattern->bytes.size());
    if (!vmod::safe_read(address, there.data(), there.size())) return false;
    return std::memcmp(there.data(), pattern->bytes.data(), there.size()) == 0;
}

void flush(uint32_t& done) {
    const uint32_t written = g_written.load(std::memory_order_relaxed);
    if (written - done > kRing) {
        VWARN("%u event(s) were overwritten before they could be written down", written - done - kRing);
        done = written - kRing;
    }
    for (; done != written; ++done) {
        const Event& e = g_ring[done % kRing];
        VLOG("#%u t=%u thr=%u %-10s argc=%d a=[%llX %llX %llX] x=[%llX %llX %llX]", done, e.ms, e.thread,
             kKindName[e.kind], e.argc, static_cast<unsigned long long>(e.a[0]),
             static_cast<unsigned long long>(e.a[1]), static_cast<unsigned long long>(e.a[2]),
             static_cast<unsigned long long>(e.x[0]), static_cast<unsigned long long>(e.x[1]),
             static_cast<unsigned long long>(e.x[2]));
    }
}

/// tilelab.json, when it is there and has changed since it was last read.
void read_settings(std::filesystem::file_time_type& seen) {
    const std::filesystem::path file = g_home.data / "tilelab.json";
    std::error_code ec;
    const auto changed = std::filesystem::last_write_time(file, ec);
    if (ec || changed == seen) return;
    seen = changed;
    const auto text = vmod::read_file(file);
    if (!text) return;
    const auto settings = vmod::json::parse(*text);
    if (!settings.ok()) {
        VWARN("tilelab.json: %s", settings.error.c_str());
        return;
    }
    auto number = [&](const char* key) -> uint64_t {
        return std::strtoull(settings.value[key].as_str("0").c_str(), nullptr, 0);
    };
    g_app = static_cast<uint32_t>(number("app"));
    g_label = static_cast<uint32_t>(number("label"));
    g_icon = number("icon");
    const std::string label_text = settings.value["text"].as_str("");
    if (label_text.empty()) {
        g_text = nullptr;
    } else {
        char* spare = g_text.load() == g_text_buffers[0] ? g_text_buffers[1] : g_text_buffers[0];
        std::snprintf(spare, sizeof g_text_buffers[0], "%s", label_text.c_str());
        g_text = spare;
    }
    g_watch_pictures = settings.value["watch_pictures"].as_bool(false);
    g_picture_format = static_cast<uint32_t>(number("picture_format") ? number("picture_format") : 0x1C);
    g_picture_a7 = static_cast<uint32_t>(number("picture_a7"));
    // "pictures": [["0xKEY", "file", width, height], ...]: each is read once in this DLL's life.
    for (const auto& entry : settings.value["pictures"].a) {
        if (entry.a.size() < 4) continue;
        const uint64_t key = std::strtoull(entry.a[0].as_str("0").c_str(), nullptr, 0);
        const uint32_t have = g_picture_count.load();
        bool known = key == 0 || have >= std::size(g_pictures);
        for (uint32_t k = 0; k < have && !known; ++k) known = g_pictures[k].key == key;
        if (known) continue;
        const std::string picture_file = entry.a[1].as_str("");
        const auto picture = vmod::load_picture(vmod::widen(picture_file), static_cast<uint32_t>(entry.a[2].as_int(0)),
                                                static_cast<uint32_t>(entry.a[3].as_int(0)));
        if (!picture || !picture->ok() || picture->width > 512 || picture->height > 512) {
            VWARN("picture: %s could not be read (or is larger than 512)", picture_file.c_str());
            continue;
        }
        auto* rgba = static_cast<uint8_t*>(
            VirtualAlloc(nullptr, picture->rgba.size(), MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE));
        if (!rgba) continue;
        std::memcpy(rgba, picture->rgba.data(), picture->rgba.size());
        OwnPicture& mine = g_pictures[have];
        mine.key = key;
        mine.width = picture->width;
        mine.height = picture->height;
        mine.rgba = rgba;
        if (entry.a.size() >= 5) mine.alias = std::strtoull(entry.a[4].as_str("0").c_str(), nullptr, 0);
        g_picture_count = have + 1;
        VLOG("picture: %016llX is %s, %ux%u", static_cast<unsigned long long>(key), picture_file.c_str(),
             picture->width, picture->height);
    }
    // "texts": [["0xHASH", "text"], ...]
    {
        OwnTexts& spare = g_texts.load() == &g_text_tables[0] ? g_text_tables[1] : g_text_tables[0];
        spare.count = 0;
        for (const auto& entry : settings.value["texts"].a) {
            if (entry.a.size() < 2 || spare.count >= std::size(spare.items)) continue;
            OwnText& item = spare.items[spare.count];
            item.hash = static_cast<uint32_t>(std::strtoull(entry.a[0].as_str("0").c_str(), nullptr, 0));
            std::snprintf(item.text, sizeof item.text, "%s", entry.a[1].as_str("").c_str());
            if (item.hash) ++spare.count;
        }
        g_texts = &spare;
    }
    // "estate": {"inject": true, "name": "0x..", "place": "0x..", "picture": "0x..", "images": 1, "price": 12000}
    {
        const auto& estate = settings.value["estate"];
        auto hex_of = [&](const char* key) { return std::strtoull(estate[key].as_str("0").c_str(), nullptr, 0); };
        g_estate_name = static_cast<uint32_t>(hex_of("name"));
        g_estate_place = static_cast<uint32_t>(hex_of("place"));
        g_estate_picture = hex_of("picture");
        g_estate_images = static_cast<uint32_t>(estate["images"].as_int(1));
        g_estate_price = static_cast<uint32_t>(estate["price"].as_int(0));
        g_estate_owned_text = static_cast<uint32_t>(hex_of("owned_text"));
        if (estate["owned"].as_bool(false)) g_estate_owned = true;
        g_estate_inject = estate["inject"].as_bool(false) && g_estate_name.load() != 0;
    }
    const bool inject_now = settings.value["inject"].as_bool(false) && g_app.load() != 0;
    g_inject = inject_now;
    VLOG("settings: inject=%d app=%08X label=%08X icon=%016llX text=\"%s\"", inject_now ? 1 : 0, g_app.load(),
         g_label.load(), static_cast<unsigned long long>(g_icon.load()), label_text.c_str());
}

void flush_notes(uint32_t& done) {
    const uint32_t written = g_notes_written.load(std::memory_order_acquire);
    for (; done != written; ++done) VLOG("%s", g_notes[done % g_notes.size()]);
}

DWORD WINAPI main_thread(void*) {
    vmod::log::open(g_home.data / (g_home.name + L".log"));
    VLOG("TileLab %s: a developer's experiment", VMOD_VERSION);

    std::optional<vmod::Title> title;
    for (int waited = 0; !(title = vmod::find_title({})); waited += 250) {
        if (waited >= 10 * 60 * 1000) {
            VWARN("no title module after ten minutes: giving up");
            return 0;
        }
        if (WaitForSingleObject(g_stop_event, 250) != WAIT_TIMEOUT) return 0;
    }
    VLOG("title: build %s, base 0x%llX", title->build.c_str(), static_cast<unsigned long long>(title->base));
    if (title->build != kBuild) {
        VWARN("this is not build %s: nothing is hooked", kBuild);
        return 0;
    }
    for (const Site& site : kSites) {
        if (!bytes_match(title->base + site.rva, site.expected)) {
            VWARN("%s: the bytes at t+0x%llX are not the expected ones: nothing is hooked", site.name,
                  static_cast<unsigned long long>(site.rva));
            return 0;
        }
    }
    g_title_base = title->base;
    std::filesystem::file_time_type settings_seen{};
    read_settings(settings_seen);
    g_hooked = true;
    for (const Site& site : kSites) {
        const ULONGLONG started = GetTickCount64();
        const vmod::HookResult hooked = vmod::hook_entry_args(title->base + site.rva, site.steal, site.handler);
        if (hooked.ok) {
            VLOG("hooked %s at t+0x%llX in %llu ms", site.name, static_cast<unsigned long long>(site.rva),
                 static_cast<unsigned long long>(GetTickCount64() - started));
        } else
            VWARN("%s: %s", site.name, hooked.error.c_str());
    }

    // The text lookup is replaced, not only watched.
    if (!bytes_match(title->base + kTextLookup, "41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 78")) {
        VWARN("text lookup: the bytes at t+0x%llX are not the expected ones: left alone",
              static_cast<unsigned long long>(kTextLookup));
    } else {
        const ULONGLONG started = GetTickCount64();
        // Three two-byte pushes are taken; the function has four arguments.
        // The original goes straight into the pointer the detour calls through.
        const vmod::HookResult replaced =
            vmod::hook_replace(title->base + kTextLookup, 6, reinterpret_cast<void*>(&text_lookup),
                               reinterpret_cast<void**>(&g_text_original), 0);
        if (replaced.ok) {
            VLOG("replaced text lookup at t+0x%llX in %llu ms", static_cast<unsigned long long>(kTextLookup),
                 static_cast<unsigned long long>(GetTickCount64() - started));
        } else {
            VWARN("text lookup: %s", replaced.error.c_str());
        }
    }

    // So is the function the UI asks for a key's picture.
    if (!bytes_match(title->base + kResolver, "41 56 56 57 53 48 83 EC 58 48 89 CF 4C 89 C1") ||
        !bytes_match(title->base + kWrap, "41 57 41 56 41 54 56 57 55 53 48 83 EC 60") ||
        !bytes_match(title->base + kTextureFromPixels, "41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 68") ||
        !bytes_match(title->base + kTextureDescribe, "56 53 44 0F B7 5C 24 50") ||
        // (what follows these five bytes reads the thread's storage, and the layer rewrites that in memory)
        !bytes_match(title->base + kPictureRecord, "56 48 83 EC 20")) {
        VWARN("pictures: the bytes of one of the five functions are not the expected ones: left alone");
    } else {
        const ULONGLONG started = GetTickCount64();
        // push r14, push rsi, push rdi, push rbx are taken; four arguments.
        const vmod::HookResult replaced =
            vmod::hook_replace(title->base + kResolver, 5, reinterpret_cast<void*>(&resolve),
                               reinterpret_cast<void**>(&g_resolver_original), 0);
        if (replaced.ok) {
            VLOG("replaced the picture resolver at t+0x%llX in %llu ms", static_cast<unsigned long long>(kResolver),
                 static_cast<unsigned long long>(GetTickCount64() - started));
        } else {
            VWARN("picture resolver: %s", replaced.error.c_str());
        }
        // push rsi and sub rsp, 20h are taken; what follows is the layer's own call.
        const vmod::HookResult found =
            vmod::hook_replace(title->base + kPictureRecord, 5, reinterpret_cast<void*>(&find_record),
                               reinterpret_cast<void**>(&g_find_original), 0);
        if (found.ok)
            VLOG("replaced the picture record lookup at t+0x%llX", static_cast<unsigned long long>(kPictureRecord));
        else
            VWARN("picture record lookup: %s", found.error.c_str());
    }

    if (!bytes_match(title->base + kEventPeek, "56 57 48 83 EC 28 83 79 10 00")) {
        VWARN("event peek: the bytes are not the expected ones: left alone");
    } else {
        const vmod::HookResult replaced =
            vmod::hook_replace(title->base + kEventPeek, 6, reinterpret_cast<void*>(&event_filter),
                               reinterpret_cast<void**>(&g_event_peek_original), 0);
        if (replaced.ok)
            VLOG("replaced the event peek at t+0x%llX", static_cast<unsigned long long>(kEventPeek));
        else
            VWARN("event peek: %s", replaced.error.c_str());
    }

    uint32_t done = 0;
    uint32_t notes_done = 0;
    while (WaitForSingleObject(g_stop_event, 100) == WAIT_TIMEOUT) {
        flush(done);
        flush_notes(notes_done);
        read_settings(settings_seen);
    }
    flush(done);
    flush_notes(notes_done);
    return 0;
}

}  // namespace

/// 1 when the DLL can be unloaded: the hooks are out and the thread has ended.
extern "C" __declspec(dllexport) int vmod_shutdown() {
    if (g_stopped.load()) return 1;
    if (g_hooked.load() && !vmod::unhook_all(3000)) {
        VWARN("shutdown: a hook could not be taken out; the DLL must stay loaded");
        return 0;
    }
    g_hooked = false;
    if (g_stop_event) SetEvent(g_stop_event);
    if (g_thread && WaitForSingleObject(g_thread, 5000) != WAIT_OBJECT_0) {
        VWARN("shutdown: the thread did not end in time; the DLL must stay loaded");
        return 0;
    }
    VLOG("shutdown: done; the DLL can be unloaded");
    vmod::log::close();
    g_stopped = true;
    return 1;
}

BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID reserved) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_instance = instance;
        DisableThreadLibraryCalls(instance);
        g_home = vmod::mod_home(instance);
        g_stop_event = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        g_thread = CreateThread(nullptr, 0, main_thread, nullptr, 0, nullptr);
    } else if (reason == DLL_PROCESS_DETACH && reserved == nullptr && g_stopped.load()) {
        if (g_thread) CloseHandle(g_thread);
        if (g_stop_event) CloseHandle(g_stop_event);
    }
    return TRUE;
}
