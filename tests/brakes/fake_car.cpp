// A made-up game for testing VodkaBrakes: one car on a straight road, and
// the script commands the mod asks for, each in the shape of the title's
// handlers (vmod/native.h). Built under the name the layer gives the title's
// module. Nothing here comes from a game.
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>

#include <windows.h>

namespace {

struct Context {
    uint64_t* args;
    uint64_t* ret;
    int32_t argc;
    int32_t retc;
};

// ---- the car -----------------------------------------------------------------

struct Car {
    double x = 0, y = 0, z = 30;
    double vx = 0, vy = 0;
    bool driven = false;
    double brakes_g = 0.5;  // what the game's own brakes do
    double lies = 1;        // the velocity it tells, times the true one
} g_car;
int g_writes = 0, g_wrong = 0;
constexpr uint64_t kPed[2] = {0x77, 0x1}, kCar[2] = {0x99, 0x2};

uint64_t cell(double v) {
    const float f = static_cast<float>(v);
    uint32_t bits;
    std::memcpy(&bits, &f, 4);
    return bits;
}
float number(uint64_t cell) {
    const auto bits = static_cast<uint32_t>(cell);
    float f;
    std::memcpy(&f, &bits, 4);
    return f;
}
/// Counts calls the real game could take badly.
bool is(const Context* c, const uint64_t (&entity)[2], int argc) {
    const bool ok = c->argc == argc && c->args[0] == entity[0] && c->args[1] == entity[1];
    if (!ok) ++g_wrong;
    return ok;
}
void give(Context* c, double x, double y, double z) {
    c->ret[0] = cell(x) | cell(y) << 32;
    c->ret[1] = cell(z);
}

void ped(Context* c) { c->ret[0] = kPed[0], c->ret[1] = kPed[1]; }
void sitting(Context* c) { if (is(c, kPed, 2)) c->ret[0] = 0xAB00 | (g_car.driven ? 1 : 0); }  // rubbish above a bool
void vehicle(Context* c) { if (is(c, kPed, 3)) c->ret[0] = kCar[0], c->ret[1] = kCar[1]; }
void model(Context* c) { if (is(c, kCar, 2)) c->ret[0] = 0x01A1AE9AB2380F78ull; }
void position(Context* c) { if (is(c, kCar, 3)) give(c, g_car.x, g_car.y, g_car.z); }
void velocity(Context* c) { if (is(c, kCar, 3)) give(c, g_car.vx * g_car.lies, g_car.vy * g_car.lies, 0); }
void wheels(Context* c) { if (is(c, kCar, 2)) c->ret[0] = 1; }
void set_velocity(Context* c) {
    if (!is(c, kCar, 4)) return;
    ++g_writes;
    g_car.vx = number(c->args[2]);
    g_car.vy = number(c->args[2] >> 32);
}
void timer(Context* c) { c->ret[0] = GetTickCount(); }

// ---- a shop's menu ------------------------------------------------------------------
//
// Objects as the scripts keep them (docs/kb/nalezy.md, F-0026): a class, then
// the fields. One list with two items, each in a cell, each with a text.

struct Class {
    uint8_t before[0x18];
    uint32_t type;
    uint8_t between[0x54];
    uint16_t size;
};
static_assert(offsetof(Class, size) == 0x70);
struct Cell { const Class* cls; void* item; };
struct Item { const Class* cls; uint32_t name; uint32_t price; const char* text; };
struct Storage { const Class* cls; uint32_t length, room, element, one; const Class* of; uint64_t pad; Cell* cells[4]; };
static_assert(offsetof(Storage, cells) == 0x28);
struct List { const Class* cls; Storage* storage; uint32_t count, version; };
struct Root { const Class* cls; uint32_t pad, tag; List* list; };

Class g_root_class{{}, 0x356E8A54, {}, 0x18}, g_cell_class{{}, 0x3300F2B0, {}, 0x08}, g_item_class{{}, 0x17E3D002, {}, 0x10};
Item g_items[2] = {{&g_item_class, 0xE1, 4000, "Engine"}, {&g_item_class, 0xB2, 2500, "Exhaust"}};
Cell g_cells[2] = {{&g_cell_class, &g_items[0]}, {&g_cell_class, &g_items[1]}};
Storage g_storage{nullptr, 4, 4, 8, 1, nullptr, 0, {&g_cells[0], &g_cells[1]}};
List g_list{nullptr, &g_storage, 0, 0};
Root g_menu{&g_root_class, 0, 0x7A6, &g_list};

void top_speed(Context* c) { if (is(c, kCar, 2)) c->ret[0] = cell(50); }
void bone_index(Context* c) {
    if (!is(c, kCar, 3)) return;
    c->ret[0] = 0xFFFFFFFF;
    const uint32_t wheels[] = {0xC5632281, 0x07F7A965, 0x6512E1D6, 0x638BE088};
    for (uint64_t k = 0; k < 4; ++k) {
        if (c->args[2] == wheels[k]) c->ret[0] = 10 + k;
    }
}
void bone_position(Context* c) {
    if (!is(c, kCar, 3)) return;
    if (c->args[2] < 10 || c->args[2] > 13) ++g_wrong;
    give(c, g_car.x + (c->args[2] < 12 ? 1.4 : -1.4), g_car.y + (c->args[2] % 2 ? 0.8 : -0.8), g_car.z - 0.3);
}
int g_lights = 0;
void light(Context* c) {
    const float x = number(c->args[0]), strength = number(c->args[6]);
    if (c->argc != 7 || std::fabs(x - g_car.x) > 3 || c->args[2] > 255 || c->args[3] > 255 || c->args[4] > 255 || strength <= 0) ++g_wrong;
    ++g_lights;
}

int g_told = 0;  // how often the interface heard of a changed field
void changed(Context*) { ++g_told; }
void nothing(Context*) {}

// ---- the auto shop's menu -------------------------------------------------------------
//
// The tree its script keeps, the rows it shows of it, and the text at the
// bottom, laid out as recorded (docs/BRAKES.md, "The row in the auto shop").
// Each object is a class and then cells of 8 bytes.

struct Object {
    uint64_t cell[48] = {};
    template <class T> T& at(size_t offset) { return *reinterpret_cast<T*>(reinterpret_cast<char*>(cell) + offset); }
    uint64_t address() { return reinterpret_cast<uint64_t>(this); }
};
template <uint32_t Type, uint16_t Size>
void make(Object& o) {
    static Class cls{{}, Type, {}, Size};
    o = Object();
    o.cell[0] = reinterpret_cast<uint64_t>(&cls);
}
/// A list's storage: how long, then the references from +28 on.
void make_list(Object& o, uint32_t length) {
    static const uint64_t table[4] = {};
    o = Object();
    o.cell[0] = reinterpret_cast<uint64_t>(table);
    o.at<uint32_t>(8) = o.at<uint32_t>(0xC) = length;
}

constexpr uint32_t kPerformance = 0x784F9A50, kWheels = 0xA8994901;
constexpr uint32_t kFullEngine = 0x4F831ED0, kTires = 0xA9FA15DA, kRims = 0x8B728E2F, kRimColors = 0x1F70789A, kCalipers = 0x50D7E3FE;
struct Part { uint32_t name, about; bool visible; };
const Part kParts[] = {{kTires, 0, true},     {0x90FA1F1D, 0, false}, {kRims, 0, true},       {0x39D5E253, 0, false},
                       {kRimColors, 0, true}, {0xC7367DFF, 0, false}, {0x08DE36EB, 0, false}, {kCalipers, 0, true}};
bool g_odd = false;  // the calipers' page is laid out in another way
constexpr size_t kPartCount = sizeof kParts / sizeof *kParts;
Object g_page, g_view, g_views, g_holder, g_shown, g_row[8], g_script, g_place, g_bottom, g_root, g_tabs, g_tab[2], g_tab_key[2],
    g_parts, g_part[kPartCount], g_part_key[kPartCount];
// The plan: the same page with every part there is, found by name.
Object g_title, g_title_found, g_name_found, g_name_text;  // texts that were looked up
Object g_drawn, g_drawn_places;  // which places are the rows
Object g_names, g_plan, g_plan_key, g_planned, g_plan_part[kPartCount], g_plan_part_key[kPartCount];
// The Performance page, with one part.
Object g_engines, g_engine, g_engine_key, g_plan_engine, g_plan_engine_key;
uint64_t g_entries[5 + 3 * 8];

void node(Object& n, Object& key, uint32_t name, uint32_t about, bool visible) {
    make<0x361EB4EB, 0x30>(n);
    make<0xC0B45AFB, 0x14>(key);
    key.at<uint32_t>(0x08) = name;
    key.at<uint32_t>(0x14) = about;
    n.at<uint64_t>(0x10) = key.address();
    n.at<uint32_t>(0x30) = visible;
}
uint64_t child(uint32_t index) { return g_parts.at<uint64_t>(0x28 + 8 * index); }
uint32_t key_cell(uint64_t of, size_t offset) {
    return reinterpret_cast<Object*>(reinterpret_cast<Object*>(of)->at<uint64_t>(0x10))->at<uint32_t>(offset);
}

// The game's texts: one function, which a mod may replace.
struct TextRecord { const void* table; const char* text; };
const int g_text_table = 0;
struct { uint32_t hash; TextRecord record; } g_texts[] = {
    {kFullEngine, {&g_text_table, "Full Engine"}}, {kTires, {&g_text_table, "Tire Style"}},
    {kRims, {&g_text_table, "Rim Style"}},         {kRimColors, {&g_text_table, "Rim Colors"}},
    {kCalipers, {&g_text_table, "Calipers"}},
    {0x82D3DE5E, {&g_text_table, "Engine Upgrade Stage 4"}}, {0x43F97EB7, {&g_text_table, "Engine Upgrade Stage 3"}},
    {0x638A4C19, {&g_text_table, "Applied"}}};
using Lookup = const TextRecord* (*)(void*, uint32_t, uint8_t, void*);
const TextRecord* game_text(void*, uint32_t hash, uint8_t, void*) {
    for (const auto& t : g_texts) {
        if (t.hash == hash) return &t.record;
    }
    return nullptr;
}
/// What another mod put before it.
const TextRecord* other_mod_text(void* a, uint32_t hash, uint8_t b, void* c) {
    static const TextRecord theirs{&g_text_table, "Lighthouse"};
    return hash == 0x1234 ? &theirs : game_text(a, hash, b, c);
}

// ---- the handlers ----------------------------------------------------------------

struct Entry {
    uint64_t id;
    void (*body)(Context*);
};
const Entry kEntries[] = {
    {0x6471F11FF69D8A77ull, ped},      {0x124601077D955A79ull, sitting},  {0xE5D157829F6B52FEull, vehicle},
    {0x6DEF2C9A2589560Cull, model},    {0x6C660BB25792A0F9ull, position}, {0x95BE623A0D24F67Eull, velocity},
    {0xD69AB11FF2A2EE6Aull, wheels},   {0x91692E90E3664484ull, set_velocity}, {0x582C0998B0981713ull, timer},
    {0xEB31C3C7A18DFDD6ull, timer},    {0xBDA2D65CB47B15BEull, nothing},  {0xA6F162820AC173A1ull, nothing},
    {0x635B9DBEC306DF1Dull, changed},  {0x6EAD60F401AD0CBBull, top_speed}, {0x3893EDB145357016ull, bone_index},
    {0xCB97E35A7D305AF1ull, bone_position}, {0xF206D80B2D261FB3ull, light},
};
constexpr size_t kStride = 0x80;
constexpr size_t kLookupAt = 0xF00, kOtherModAt = 0xF40;
constexpr size_t kTimerAt = 8, kAppendedAt = 10, kRegisterAt = 11, kChangedAt = 12;
// Among the code, where a mod looks for it.
#pragma section(".hand", read, execute)
__declspec(allocate(".hand")) alignas(4096) unsigned char g_code[4096] = {0xCC};

/// push rsi; push rdi; push rbx; sub rsp, 30h; cmp dword [rcx+10h], 0; js cold;
/// mov rax, body; call rax; back: add rsp, 30h; pop rbx; pop rdi; pop rsi; ret
/// cold: mov rax, [rcx]; mov rdx, id; mov [rax], rdx; jmp back
void emit(unsigned char* at, const Entry& e) {
    const unsigned char head[] = {0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x78, 20, 0x48, 0xB8};
    std::memcpy(at, head, sizeof head);
    const auto body = reinterpret_cast<uint64_t>(e.body);
    std::memcpy(at + 15, &body, 8);
    const unsigned char tail[] = {0xFF, 0xD0, 0x48, 0x83, 0xC4, 0x30, 0x5B, 0x5F, 0x5E, 0xC3};
    std::memcpy(at + 23, tail, sizeof tail);  // "back" is at 25, "cold" at 33
    const unsigned char cold[] = {0x48, 0x8B, 0x01, 0x48, 0xBA};
    std::memcpy(at + 33, cold, sizeof cold);
    std::memcpy(at + 38, &e.id, 8);
    const unsigned char end[] = {0x48, 0x89, 0x10, 0xEB, static_cast<unsigned char>(25 - 51)};
    std::memcpy(at + 46, end, sizeof end);
}

void call(size_t which, uint64_t argument) {
    uint64_t args[16] = {argument}, rets[16] = {};
    Context c{args, rets, 1, 0};
    reinterpret_cast<void (*)(Context*)>(g_code + which * kStride)(&c);
}

}  // namespace

extern "C" {

__declspec(dllexport) const char* shop_text(uint32_t hash);

/// A shop's menu opens, and a field of it changes.
__declspec(dllexport) void car_menu() {
    for (g_list.count = 1; g_list.count <= 2; ++g_list.count) call(kAppendedAt, reinterpret_cast<uint64_t>(&g_menu.list));
    g_menu.tag = 0x7A7;
    call(kChangedAt, reinterpret_cast<uint64_t>(&g_menu.tag));
    g_list.count = 2;
}
/// The auto shop opens, on another tab. `again`: not for the first time in this
/// run. The script keeps its plan then, with what a mod did to it, and every
/// place of the tree is marked as one that can be seen.
__declspec(dllexport) void shop_open(int again) {
    make<0x4CA5E11C, 0x110>(g_page);
    make<0x4CE6E886, 0x38>(g_view);
    make<0x937D990F, 0x18>(g_holder);
    make<0x099079A7, 0x178>(g_script);
    make<0x890CF2DF, 0x68>(g_place);
    make<0x0D7AE62C, 0xF8>(g_bottom);
    make_list(g_views, 1);
    make_list(g_shown, 8);
    make_list(g_tabs, 2);
    make_list(g_parts, kPartCount);
    if (!again) make_list(g_planned, kPartCount);
    make<0x67499AB9, 0x18>(g_drawn);
    make_list(g_drawn_places, 16);
    g_drawn.at<uint64_t>(0x08) = g_drawn_places.address();
    g_place.at<uint64_t>(0x38) = g_drawn.address();
    node(g_plan, g_plan_key, kWheels, 0, true);
    g_plan.at<uint64_t>(0x18) = g_planned.address();
    make<0x10119F0B, 0x28>(g_names);
    std::memset(g_entries, 0, sizeof g_entries);
    g_entries[1] = 8 | 8ull << 32;
    const auto entry = [](int at, uint32_t name, uint64_t to) {
        g_entries[5 + 3 * at] = g_entries[5 + 3 * at + 1] = name;
        g_entries[5 + 3 * at + 2] = to;
    };
    if (!again) node(g_plan_engine, g_plan_engine_key, kFullEngine, 0xD0A49FC8, true);
    entry(3, kWheels, g_plan.address());
    entry(4, kFullEngine, g_plan_engine.address());
    entry(6, kCalipers, g_plan_part[kPartCount - 1].address());
    g_names.at<uint64_t>(0x10) = reinterpret_cast<uint64_t>(g_entries);
    static Object root_key;
    node(g_root, root_key, 0x3CCEB8F5, 0, true);
    node(g_tab[0], g_tab_key[0], kPerformance, 0, true);
    node(g_tab[1], g_tab_key[1], kWheels, 0, true);
    make_list(g_engines, 1);
    node(g_engine, g_engine_key, kFullEngine, 0xD0A49FC8, true);
    g_engines.at<uint64_t>(0x28) = g_engine.address();
    g_tab[0].at<uint64_t>(0x18) = g_engines.address();
    for (size_t k = 0; k < kPartCount; ++k) {
        // Until the tab is opened every place is hidden.
        if (!again) {
            node(g_plan_part[k], g_plan_part_key[k], kParts[k].name, kParts[k].about, true);
            g_planned.at<uint64_t>(0x28 + 8 * k) = g_plan_part[k].address();
        }
        const uint64_t from = g_planned.at<uint64_t>(0x28 + 8 * k);
        node(g_part[k], g_part_key[k], key_cell(from, 0x08), key_cell(from, 0x14), again != 0);
        g_parts.at<uint64_t>(0x28 + 8 * k) = g_part[k].address();
    }
    g_root.at<uint64_t>(0x18) = g_tabs.address();
    g_tabs.at<uint64_t>(0x28) = g_tab[0].address();
    g_tabs.at<uint64_t>(0x30) = g_tab[1].address();
    g_tab[1].at<uint64_t>(0x18) = g_parts.address();
    g_page.at<uint8_t>(0x38) = 1;
    g_page.at<uint64_t>(0xF8) = g_bottom.address();
    g_page.at<uint64_t>(0x110) = g_view.address();
    g_view.at<uint64_t>(0x10) = g_holder.address();
    g_view.at<uint64_t>(0x38) = g_views.address();
    g_views.at<uint64_t>(0x28) = g_script.address();
    g_script.at<uint64_t>(0x48) = g_place.address();
    g_holder.at<uint64_t>(0x08) = g_shown.address();
    g_place.at<uint64_t>(0x18) = g_root.address();
    g_place.at<uint64_t>(0x68) = g_names.address();
    // The real one announces hundreds of fields at once.
    static Object junk;
    make<0x12345678, 0x100>(junk);
    for (int k = 0; k < 600; ++k) call(kChangedAt, junk.address() + 8 + 4 * (k % 60));
    g_page.at<uint32_t>(0x6C) = 0xAAA5B898;
    call(kChangedAt, g_page.address() + 0x6C);
    for (int k = 0; k < 600; ++k) call(kChangedAt, junk.address() + 8 + 4 * (k % 60));
}
/// The script opens the Wheels page: each place is made anew from the plan,
/// visible when the car can have that part. Returns the rows.
__declspec(dllexport) int shop_wheels(int again) {
    static Object made[2][kPartCount], made_key[2][kPartCount];
    static int turn = 0;
    turn ^= 1;
    int n = 0;
    for (uint32_t k = 0; k < kPartCount; ++k) {
        const uint64_t from = g_planned.at<uint64_t>(0x28 + 8 * k);
        const uint32_t name = key_cell(from, 0x08);
        bool visible = name == kFullEngine;
        for (const Part& p : kParts) visible = visible || (p.name == name && p.visible);
        node(made[turn][k], made_key[turn][k], name, key_cell(from, 0x14), visible || again);
        g_parts.at<uint64_t>(0x28 + 8 * k) = made[turn][k].address();
        if (!visible) continue;
        g_drawn_places.at<uint32_t>(0x28 + 4 * n) = k;
        make<0xC06E7187, 0x118>(g_row[n]);
        g_row[n].at<uint32_t>(0x0C) = g_row[n].at<uint32_t>(0x94) = key_cell(child(k), 0x08);
        g_shown.at<uint64_t>(0x28 + 8 * n) = g_row[n].address();
        ++n;
    }
    g_holder.at<uint32_t>(0x10) = g_drawn.at<uint32_t>(0x10) = n;
    g_place.at<uint32_t>(0x20) = 1;
    return n;
}
/// The player goes to the place `index` of the page's tree.
__declspec(dllexport) void shop_choose(uint32_t index) {
    g_place.at<uint32_t>(0x24) = index;
    g_bottom.at<uint32_t>(0x2C) = key_cell(child(index), 0x14);
    g_bottom.at<uint8_t>(0x29) = 0;
}
__declspec(dllexport) void shop_odd(bool odd) { g_odd = odd; }
/// A text as the script keeps it once it was looked up.
void looked_up(Object& text, Object& found, uint32_t hash) {
    make<0xA37B6922, 0x18>(text);
    found = Object();
    found.at<uint32_t>(0x08) = 1;  // held once
    found.at<const char*>(0x10) = shop_text(hash);
    found.at<uint32_t>(0x28) = hash;
    text.at<uint64_t>(0x18) = found.address();
}
/// The engine part the page shows.
__declspec(dllexport) void shop_part(uint32_t name, uint32_t index, bool applied) {
    looked_up(g_name_text, g_name_found, name);
    g_bottom.at<uint32_t>(0x08) = name;
    g_bottom.at<uint64_t>(0x10) = g_name_text.address();
    g_bottom.at<uint32_t>(0x3C) = 7200;
    g_bottom.at<uint32_t>(0x38) = !applied;
    g_bottom.at<uint32_t>(0x60) = applied ? 0xE0D7040F : 0;
    g_bottom.at<uint32_t>(0x64) = applied ? 0x3DBC53CC : 0;
    g_bottom.at<uint32_t>(0x68) = applied;
    g_bottom.at<uint32_t>(0x70) = applied ? 0x638A4C19 : 0x274E2B04;
    g_bottom.at<uint32_t>(0xF0) = index;
    g_bottom.at<uint32_t>(0xF4) = 5;
}
/// The calipers are a row of 14 colours; keys turn it, as a press comes in.
int g_on_wheel = 6, g_fitted = 6, g_last_caliper = 14;
Object g_colours, g_colour_places;
volatile LONG g_keys[64];
volatile LONG g_keys_in = 0;
int g_keys_out = 0, g_still_down = 0;
bool g_keys_dead = false;
void show_caliper() {
    static char names[15][16];
    std::snprintf(names[g_on_wheel], sizeof names[0], "Caliper %d", g_on_wheel);
    g_place.at<uint32_t>(0x24) = static_cast<uint32_t>(-g_on_wheel);
    const uint32_t name = 0x71000000u + static_cast<uint32_t>(g_on_wheel);
    // That page has no "2 of 3" of its own: what stands there is left alone.
    const uint32_t index = g_bottom.at<uint32_t>(0xF0), of = g_bottom.at<uint32_t>(0xF4);
    looked_up(g_name_text, g_name_found, name);
    g_name_found.at<const char*>(0x10) = names[g_on_wheel];
    const bool applied = g_on_wheel == g_fitted;
    g_bottom.at<uint32_t>(0x08) = name;
    g_bottom.at<uint64_t>(0x10) = g_name_text.address();
    g_bottom.at<uint32_t>(0x3C) = 250;
    g_bottom.at<uint32_t>(0x38) = !applied;
    g_bottom.at<uint32_t>(0x60) = applied ? 0xE0D7040F : 0;
    g_bottom.at<uint32_t>(0x64) = applied ? 0x3DBC53CC : 0;
    g_bottom.at<uint32_t>(0x68) = applied;
    g_bottom.at<uint32_t>(0x70) = applied ? 0x638A4C19 : 0x274E2B04;
    g_bottom.at<uint32_t>(0xF0) = index;
    g_bottom.at<uint32_t>(0xF4) = of;
}
/// A key as the game gets it. Any thread; the next frame acts on it.
__declspec(dllexport) void shop_key(int vk, bool up) {
    if (up) --g_still_down;
    else ++g_still_down, g_keys[(InterlockedIncrement(&g_keys_in) - 1) % 64] = vk;
}
__declspec(dllexport) void shop_keys_dead(bool dead) { g_keys_dead = dead; }
void act_on_keys() {
    for (; g_keys_out != g_keys_in; ++g_keys_out) {
        const int vk = g_keys[g_keys_out % 64];
        const uint64_t at = g_place.at<uint64_t>(0x18);
        if (g_keys_dead || at == g_root.address() || at == 0 || key_cell(at, 0x08) != kCalipers) continue;
        if (vk == VK_LEFT && g_on_wheel > 1) --g_on_wheel;
        if (vk == VK_RIGHT && g_on_wheel < g_last_caliper) ++g_on_wheel;
        if (vk == VK_SPACE) g_fitted = g_on_wheel;
        show_caliper();
    }
}
/// On the wheel now, what the car has, keys still down: 10000 * 1st + 100 * 2nd + 3rd.
__declspec(dllexport) int shop_calipers() { return 10000 * g_on_wheel + 100 * g_fitted + g_still_down; }

/// Select on the row that is chosen: its page opens.
__declspec(dllexport) void shop_select() {
    const uint64_t part = child(g_place.at<uint32_t>(0x24));
    g_place.at<uint64_t>(0x18) = part;
    g_place.at<uint32_t>(0x24) = 0xFFFFFFFC;
    g_page.at<uint32_t>(0x38) = 0;
    make<0x0D7AE62C, 0xF8>(g_bottom);
    looked_up(g_title, g_title_found, key_cell(part, 0x08));
    g_page.at<uint64_t>(0x20) = g_title.address();
    if (key_cell(part, 0x08) == kFullEngine) shop_part(0x82D3DE5E, 5, true);
    else if (!g_odd) {
        make<0x67499AB9, 0x18>(g_colours);
        make_list(g_colour_places, 16);
        for (int k = 0; k < 14; ++k) g_colour_places.at<int32_t>(0x28 + 4 * k) = -1 - k;
        g_colours.at<uint64_t>(0x08) = g_colour_places.address();
        g_colours.at<uint32_t>(0x10) = 14;
        g_place.at<uint64_t>(0x38) = g_colours.address();
        g_on_wheel = g_fitted;
        show_caliper();
    }
}
/// The title is looked up with nothing to tell that the page is being opened.
__declspec(dllexport) void shop_title_again(const char* title) { g_title_found.at<const char*>(0x10) = title; }
__declspec(dllexport) const char* shop_title() { return g_title_found.at<const char*>(0x10); }
/// All of the part's page in one line, as the interface would show it.
__declspec(dllexport) const char* shop_page() {
    static char text[600];
    const auto shown = [](size_t number, size_t found) {
        const uint64_t t = g_bottom.at<uint64_t>(found);
        return t ? reinterpret_cast<Object*>(reinterpret_cast<Object*>(t)->at<uint64_t>(0x18))->at<const char*>(0x10) : shop_text(g_bottom.at<uint32_t>(number));
    };
    char price[24] = "-";
    if (g_bottom.at<uint8_t>(0x38)) std::snprintf(price, sizeof price, "$%u", g_bottom.at<uint32_t>(0x3C));
    std::snprintf(text, sizeof text, "%s | %s | %u / %u | %s%s | %s", shown(0x08, 0x10), price, g_bottom.at<uint32_t>(0xF0), g_bottom.at<uint32_t>(0xF4),
                  g_bottom.at<uint8_t>(0x68) ? "v " : "", shown(0x70, 0x78), g_bottom.at<uint8_t>(0x29) ? shown(0x2C, 0x30) : "");
    return text;
}
/// Back to the list, from the page of the part at `index`: the script made its node anew.
__declspec(dllexport) void shop_back(uint32_t index) {
    g_place.at<uint64_t>(0x38) = g_drawn.address();
    g_place.at<uint64_t>(0x18) = g_root.address();
    g_place.at<uint32_t>(0x24) = index;
    g_page.at<uint32_t>(0x38) = 1;
    make<0x0D7AE62C, 0xF8>(g_bottom);
    g_bottom.at<uint32_t>(0x2C) = key_cell(child(index), 0x14);
    static Object all[kPartCount], keys[kPartCount];
    Object &fresh = all[index], &fresh_key = keys[index];
    node(fresh, fresh_key, key_cell(child(index), 0x08), key_cell(child(index), 0x14), true);
    g_parts.at<uint64_t>(0x28 + 8 * index) = fresh.address();
}
__declspec(dllexport) void shop_close() { g_page.at<uint64_t>(0x110) = 0; }
/// The text with this number, as the interface asks for it: through the code.
__declspec(dllexport) const char* shop_text(uint32_t hash) {
    const TextRecord* t = reinterpret_cast<Lookup>(g_code + kLookupAt)(nullptr, hash, 0, nullptr);
    return t ? t->text : "";
}
__declspec(dllexport) const char* shop_row(int n) { return shop_text(g_row[n].at<uint32_t>(0x94)); }
__declspec(dllexport) const char* shop_bottom() { return g_bottom.at<uint8_t>(0x29) ? shop_text(g_bottom.at<uint32_t>(0x2C)) : ""; }
__declspec(dllexport) int shop_told() { return g_told; }
__declspec(dllexport) unsigned char* shop_lookup() { return g_code + kLookupAt; }

/// Looks from outside as if VodkaShop had put its last hook in. Volatile: the
/// compiler takes the section for constant and leaves a plain write out.
__declspec(dllexport) void car_shop_ready() { *const_cast<volatile unsigned char*>(g_code + kRegisterAt * kStride) = 0xE9; }

/// One frame: the car moves, the game brakes it, a script asks for the time.
__declspec(dllexport) void car_frame(double dt, double pedal) {
    act_on_keys();
    const double v = std::hypot(g_car.vx, g_car.vy);
    const double after = v - dt * (pedal * g_car.brakes_g * 9.81 + 0.15);
    const double keep = v > 0 && after > 0 ? after / v : 0;
    g_car.x += g_car.vx * dt * (1 + keep) / 2;
    g_car.y += g_car.vy * dt * (1 + keep) / 2;
    g_car.vx *= keep;
    g_car.vy *= keep;
    uint64_t args[16] = {}, rets[16] = {};
    Context c{args, rets, 0, 1};
    reinterpret_cast<void (*)(Context*)>(g_code + kTimerAt * kStride)(&c);
}
__declspec(dllexport) void car_set(double vx, double vy, bool driven, double lies) {
    g_car.vx = vx, g_car.vy = vy, g_car.driven = driven, g_car.lies = lies;
}
__declspec(dllexport) void car_get(double* out4) {
    out4[0] = g_car.x, out4[1] = g_car.y, out4[2] = g_car.vx, out4[3] = g_car.vy;
}
__declspec(dllexport) int car_writes() { return g_writes; }
__declspec(dllexport) int car_lights() { return g_lights; }
__declspec(dllexport) int car_wrong_calls() { return g_wrong; }
/// The first bytes of the command the mod hooks: what it must put back.
__declspec(dllexport) void car_timer_bytes(unsigned char* out8) { std::memcpy(out8, g_code + kTimerAt * kStride, 8); }

}  // extern "C"

BOOL WINAPI DllMain(HINSTANCE, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        DWORD old = 0;
        VirtualProtect(g_code, sizeof g_code, PAGE_EXECUTE_READWRITE, &old);
        std::memset(g_code, 0xCC, sizeof g_code);
        for (size_t i = 0; i < sizeof kEntries / sizeof *kEntries; ++i) emit(g_code + i * kStride, kEntries[i]);
        // The text function, already replaced: a jump, and near by the way to
        // the other mod's.
        const int32_t to = static_cast<int32_t>(kOtherModAt - (kLookupAt + 5));
        g_code[kLookupAt] = 0xE9;
        std::memcpy(g_code + kLookupAt + 1, &to, 4);
        g_code[kLookupAt + 5] = 0x90;
        const unsigned char far_jump[] = {0xFF, 0x25, 0, 0, 0, 0};
        const auto other = reinterpret_cast<uint64_t>(&other_mod_text);
        std::memcpy(g_code + kOtherModAt, far_jump, sizeof far_jump);
        std::memcpy(g_code + kOtherModAt + sizeof far_jump, &other, 8);
        FlushInstructionCache(GetCurrentProcess(), g_code, sizeof g_code);
    }
    return TRUE;
}
