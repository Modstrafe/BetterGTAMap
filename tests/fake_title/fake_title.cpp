// A stand-in for the title, for testing mods with no game.
//
// It is built as `larp-image-00000000fa4e7173.dll`, the kind of name the layer
// gives the real title's module, and holds what a mod looks for in the real
// one: a player whose cash sits behind a pointer chain, functions that load a
// model and create a vehicle, script-command style handlers, and a function
// that runs once per frame. Hand-assembled code (written into `g_code` when
// the DLL loads) refers to each of them, so a mod finds them the way it would
// in the real title: by byte pattern, then through a RIP-relative operand.
#include <cstdint>
#include <cstring>
#include <initializer_list>
#include <map>

#include <windows.h>

namespace {

// ---- the "game" --------------------------------------------------------------

struct Player {
    uint64_t pad[6];
    int64_t cash;    // +0x30
    float pos[3];    // +0x38
    float heading;
};
struct World {
    uint64_t pad;
    Player* player;  // +0x08
};

Player g_player{};
World g_world_object{};
World* g_world = nullptr;  // the static pointer a mod starts from

std::map<uint32_t, int> g_model_polls;  // requested models and how often they were asked about
int g_spawns = 0;
uint32_t g_last_model = 0;
float g_last_pos[4] = {};
int g_unlocks = 0;
uint32_t g_last_unlock = 0;
uint64_t g_frames = 0;
int g_frame2_ok = 0;
int g_frame2_bad = 0;
DWORD g_game_thread = 0;
int g_wrong_thread_calls = 0;

/// The title's functions expect its own thread, as the real one's do.
void on_game_thread() {
    if (g_game_thread != 0 && GetCurrentThreadId() != g_game_thread) ++g_wrong_thread_calls;
}

uint32_t hash_of(const char* text) {
    uint32_t h = 0;
    for (; *text; ++text) {
        h += static_cast<unsigned char>(*text);
        h += h << 10;
        h ^= h >> 6;
    }
    h += h << 3;
    h ^= h >> 11;
    h += h << 15;
    return h;
}

// Plain functions of the Windows x64 convention.
bool request_model(uint32_t model) {
    on_game_thread();
    g_model_polls.emplace(model, 0);
    return true;
}

bool has_model_loaded(uint32_t model) {
    on_game_thread();
    if (model == hash_of("never_loads")) return false;
    auto it = g_model_polls.find(model);
    if (it == g_model_polls.end()) return false;
    return ++it->second >= 3;  // loading takes a few frames
}

uint32_t create_vehicle(uint32_t model, float x, float y, float z, float heading, int a, int b) {
    on_game_thread();
    auto it = g_model_polls.find(model);
    if (it == g_model_polls.end() || it->second < 3) return 0;
    if (a != 7 || b != 9) return 0;  // the stack arguments arrive too
    g_last_model = model;
    g_last_pos[0] = x;
    g_last_pos[1] = y;
    g_last_pos[2] = z;
    g_last_pos[3] = heading;
    return 1000u + static_cast<uint32_t>(++g_spawns);
}

// Script-command style: one context, 8-byte slots in and out.
struct CommandContext {
    uint64_t* result;
    uint32_t arg_count;
    uint64_t* args;
};

void cmd_player_ped(CommandContext* c) {
    on_game_thread();
    c->result[0] = 0xAAAA'BBBB'0000'0077ull;  // an int in the low half, rubbish above
}

void cmd_entity_coords(CommandContext* c) {
    on_game_thread();
    if (c->arg_count < 1 || static_cast<uint32_t>(c->args[0]) != 0x77) return;
    for (int k = 0; k < 3; ++k) {
        c->result[k] = 0;
        std::memcpy(&c->result[k], &g_player.pos[k], sizeof(float));
    }
}

void cmd_unlock_property(CommandContext* c) {
    on_game_thread();
    ++g_unlocks;
    g_last_unlock = static_cast<uint32_t>(c->args[0]);
    c->result[0] = 1;
}

struct FrameContext {
    uint64_t frames;
};
FrameContext g_frame_context{};

void frame_body(FrameContext* context) {
    ++context->frames;
    ++g_frames;
}

void frame2_body(uint64_t a, float b) {
    if (a == 1234 && b == 5.5f) ++g_frame2_ok;
    else ++g_frame2_bad;
}

// ---- hand-assembled code -------------------------------------------------------

alignas(4096) unsigned char g_code[8192];

constexpr size_t kWorldAccessor = 0x000;
constexpr size_t kThunks = 0x040;
constexpr size_t kFrame = 0x200;
constexpr size_t kFrame2 = 0x300;

void put(size_t& at, std::initializer_list<unsigned char> bytes) {
    for (unsigned char b : bytes) g_code[at++] = b;
}

void put32(size_t& at, int32_t v) {
    std::memcpy(g_code + at, &v, 4);
    at += 4;
}

void put64(size_t& at, uint64_t v) {
    std::memcpy(g_code + at, &v, 8);
    at += 8;
}

/// A rel32 operand that ends at `at + 4` and reaches `target`.
int32_t rel32(size_t at, const void* target) {
    const auto next = reinterpret_cast<intptr_t>(g_code + at + 4);
    return static_cast<int32_t>(reinterpret_cast<intptr_t>(target) - next);
}

void thunk(int id, const void* target) {
    size_t at = kThunks + static_cast<size_t>(id - 1) * 16;
    put(at, {0xE9});                                           // jmp target
    put32(at, rel32(at, target));
    put(at, {0xCC, 0xCC, 0xF0, static_cast<unsigned char>(id)});  // a tag that tells the thunks apart
}

void assemble() {
    std::memset(g_code, 0xCC, sizeof g_code);

    // mov rax, [rip+g_world] ; mov rcx, [rax+8] ; mov rax, [rcx+30h] ; ret
    size_t at = kWorldAccessor;
    put(at, {0x48, 0x8B, 0x05});
    put32(at, rel32(at, &g_world));
    put(at, {0x48, 0x8B, 0x48, 0x08, 0x48, 0x8B, 0x41, 0x30, 0xC3});

    thunk(1, reinterpret_cast<const void*>(&request_model));
    thunk(2, reinterpret_cast<const void*>(&has_model_loaded));
    thunk(3, reinterpret_cast<const void*>(&create_vehicle));
    thunk(4, reinterpret_cast<const void*>(&cmd_player_ped));
    thunk(5, reinterpret_cast<const void*>(&cmd_entity_coords));
    thunk(6, reinterpret_cast<const void*>(&cmd_unlock_property));

    // The per-frame function, with the prologue this compiler gives most functions:
    //   mov [rsp+8], rbx ; push rdi ; sub rsp, 20h ; mov rbx, rcx
    //   mov rax, frame_body ; call rax
    //   mov rbx, [rsp+30h] ; add rsp, 20h ; pop rdi ; ret
    at = kFrame;
    put(at, {0x48, 0x89, 0x5C, 0x24, 0x08, 0x57, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0xD9, 0x48, 0xB8});
    put64(at, reinterpret_cast<uint64_t>(&frame_body));
    put(at, {0xFF, 0xD0, 0x48, 0x8B, 0x5C, 0x24, 0x30, 0x48, 0x83, 0xC4, 0x20, 0x5F, 0xC3});

    // A function whose body is one call: sub rsp, 28h ; call frame2_body ; nop ; add rsp, 28h ; ret
    at = kFrame2;
    put(at, {0x48, 0x83, 0xEC, 0x28, 0xE8});
    put32(at, rel32(at, reinterpret_cast<const void*>(&frame2_body)));
    put(at, {0x0F, 0x1F, 0x40, 0x02, 0x48, 0x83, 0xC4, 0x28, 0xC3});

    DWORD old = 0;
    VirtualProtect(g_code, sizeof g_code, PAGE_EXECUTE_READWRITE, &old);
    FlushInstructionCache(GetCurrentProcess(), g_code, sizeof g_code);
}

}  // namespace

extern "C" {

/// One frame of the "game", on the calling thread (its game thread).
__declspec(dllexport) void title_frame() {
    g_game_thread = GetCurrentThreadId();
    reinterpret_cast<void (*)(FrameContext*)>(g_code + kFrame)(&g_frame_context);
    reinterpret_cast<void (*)(uint64_t, float)>(g_code + kFrame2)(1234, 5.5f);
}

__declspec(dllexport) int64_t fake_money() { return g_player.cash; }
__declspec(dllexport) void fake_set_money(int64_t cash) { g_player.cash = cash; }
__declspec(dllexport) int fake_spawn_count() { return g_spawns; }
__declspec(dllexport) uint32_t fake_last_model() { return g_last_model; }
__declspec(dllexport) void fake_last_pos(float* out4) { std::memcpy(out4, g_last_pos, sizeof g_last_pos); }
__declspec(dllexport) int fake_unlock_count() { return g_unlocks; }
__declspec(dllexport) uint32_t fake_last_unlock() { return g_last_unlock; }
__declspec(dllexport) uint64_t fake_frames() { return g_frame_context.frames; }
__declspec(dllexport) int fake_frame2_ok() { return g_frame2_ok; }
__declspec(dllexport) int fake_frame2_bad() { return g_frame2_bad; }
__declspec(dllexport) int fake_wrong_thread_calls() { return g_wrong_thread_calls; }

}  // extern "C"

BOOL WINAPI DllMain(HINSTANCE, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_player.cash = 0;
        g_player.pos[0] = 100.0f;
        g_player.pos[1] = 200.0f;
        g_player.pos[2] = 30.0f;
        g_world_object.player = &g_player;
        g_world = &g_world_object;
        assemble();
    }
    return TRUE;
}
