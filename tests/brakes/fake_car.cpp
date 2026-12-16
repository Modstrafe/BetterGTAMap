// A made-up game for testing VodkaBrakes: one car on a straight road, and
// the script commands the mod asks for, each in the shape of the title's
// handlers (vmod/native.h). Built under the name the layer gives the title's
// module. Nothing here comes from a game.
#include <cmath>
#include <cstddef>
#include <cstdint>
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

Class g_root_class{{}, 0x51407001, {}, 0x18}, g_cell_class{{}, 0x3300F2B0, {}, 0x08}, g_item_class{{}, 0x17E3D002, {}, 0x10};
Item g_items[2] = {{&g_item_class, 0xE1, 4000, "Engine"}, {&g_item_class, 0xB2, 2500, "Exhaust"}};
Cell g_cells[2] = {{&g_cell_class, &g_items[0]}, {&g_cell_class, &g_items[1]}};
Storage g_storage{nullptr, 4, 4, 8, 1, nullptr, 0, {&g_cells[0], &g_cells[1]}};
List g_list{nullptr, &g_storage, 0, 0};
Root g_menu{&g_root_class, 0, 0x7A6, &g_list};
bool g_event = false;

void nothing(Context*) {}
void peek_event(Context* c) {
    c->ret[0] = g_event && c->args[0] == 0x5409;
    if (c->ret[0]) {
        const uint32_t event[3] = {0xB841988C, 1, 0x3E17};
        std::memcpy(reinterpret_cast<void*>(c->args[1]), event, sizeof event);
    }
}
void pop_event(Context*) { g_event = false; }

// ---- the handlers ----------------------------------------------------------------

struct Entry {
    uint64_t id;
    void (*body)(Context*);
};
const Entry kEntries[] = {
    {0x6471F11FF69D8A77ull, ped},      {0x124601077D955A79ull, sitting},  {0xE5D157829F6B52FEull, vehicle},
    {0x6DEF2C9A2589560Cull, model},    {0x6C660BB25792A0F9ull, position}, {0x95BE623A0D24F67Eull, velocity},
    {0xD69AB11FF2A2EE6Aull, wheels},   {0x91692E90E3664484ull, set_velocity}, {0x582C0998B0981713ull, timer},
    {0xEB31C3C7A18DFDD6ull, timer},    {0xBDA2D65CB47B15BEull, nothing},  {0x0B7137C67175DC96ull, pop_event},
    {0x0D8086C86FDC8EFCull, peek_event}, {0xA6F162820AC173A1ull, nothing},
};
constexpr size_t kStride = 0x80;
constexpr size_t kTimerAt = 8, kAppendedAt = 10, kPopAt = 11, kRegisterAt = 13;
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

/// A shop's menu opens, and its second item is chosen.
__declspec(dllexport) void car_menu() {
    for (g_list.count = 1; g_list.count <= 2; ++g_list.count) call(kAppendedAt, reinterpret_cast<uint64_t>(&g_menu.list));
    g_list.count = 0;
    g_event = true;
    call(kPopAt, 0x5409);
}
/// Looks from outside as if VodkaShop had put its last hook in. Volatile: the
/// compiler takes the section for constant and leaves a plain write out.
__declspec(dllexport) void car_shop_ready() { *const_cast<volatile unsigned char*>(g_code + kRegisterAt * kStride) = 0xE9; }

/// One frame: the car moves, the game brakes it, a script asks for the time.
__declspec(dllexport) void car_frame(double dt, double pedal) {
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
        FlushInstructionCache(GetCurrentProcess(), g_code, sizeof g_code);
    }
    return TRUE;
}
