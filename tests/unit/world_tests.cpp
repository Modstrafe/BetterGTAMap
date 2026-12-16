// Unit tests of vmod/native.h and vmod/world.h. No game: the natives are
// functions of this test, and the one the runner hooks is a few bytes
// assembled here in the shape of the title's handlers.
#include <atomic>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <string>

#include <windows.h>

#include "vmod/hook.h"
#include "vmod/native.h"
#include "vmod/title.h"
#include "vmod/world.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "world_tests.cpp: " #expr, __LINE__)

namespace native = vmod::native;
namespace world = vmod::world;
using native::Context;
using native::Entity;
using native::Vec3;

template <class Predicate>
bool wait_for(Predicate predicate, unsigned ms = 3000) {
    const ULONGLONG deadline = GetTickCount64() + ms;
    while (!predicate()) {
        if (GetTickCount64() > deadline) return false;
        Sleep(1);
    }
    return true;
}

uintptr_t addr_of(void (*f)(Context*)) { return reinterpret_cast<uintptr_t>(f); }

// ---- a handler in the title's shape ---------------------------------------------

constexpr uint64_t kFakeId = 0x0123456789ABCDEFull;
constexpr size_t kHandlerAt = 0x100;

/// push rsi; push rdi; push rbx; sub rsp, 30h; cmp dword [rcx+10h], 0;
/// mov rsi, rcx; js cold; mov rax, [rsi+8]; mov qword [rax], 42;
/// add rsp, 30h; pop rbx; pop rdi; pop rsi; ret
/// cold: mov rax, [rsi]; mov rcx, id; mov [rax], rcx; jmp back
void emit_handler(uint8_t* at, uint64_t id) {
    const uint8_t head[] = {0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48,
                            0x89, 0xCE, 0x78, 0x13, 0x48, 0x8B, 0x46, 0x08, 0x48, 0xC7, 0x00, 0x2A,
                            0x00, 0x00, 0x00, 0x48, 0x83, 0xC4, 0x30, 0x5B, 0x5F, 0x5E, 0xC3};
    std::memcpy(at, head, sizeof head);  // 35 bytes: the cold block starts there
    uint8_t* p = at + sizeof head;
    const uint8_t load[] = {0x48, 0x8B, 0x06, 0x48, 0xB9};
    std::memcpy(p, load, sizeof load);
    p += sizeof load;
    std::memcpy(p, &id, 8);
    p += 8;
    const uint8_t tail[] = {0x48, 0x89, 0x08, 0xEB, 0xDB};
    std::memcpy(p, tail, sizeof tail);
}

using Handler = void (*)(Context*);

uint8_t* g_code = nullptr;  // executable memory with the handler at kHandlerAt

Handler fake_handler() { return reinterpret_cast<Handler>(g_code + kHandlerAt); }

uint64_t call_handler(int argc = 0) {
    uint64_t args[4] = {7, 0, 0, 0};
    uint64_t rets[4] = {};
    Context context{args, rets, argc, 2};
    fake_handler()(&context);
    return argc < 0 ? args[0] : rets[0];
}

// ---- values and marshalling ---------------------------------------------------------

uint64_t g_seen[16];
int g_seen_argc = -1;
int g_seen_retc = -1;

void echo(Context* c) {
    g_seen_argc = c->argc;
    g_seen_retc = c->retc;
    for (int k = 0; k < 16; ++k) g_seen[k] = c->args[k];
    c->ret[0] = c->args[0] + c->args[1];
    c->ret[1] = 0xFFFFFFFF00000000ull | native::cell_of(2.5f);  // rubbish above a float
    c->ret[2] = 0xAB;
}

void test_values() {
    std::printf("natives: values and cells\n");
    CHECK(native::model_key("player_story000_00") == 0x6B13B6B43F959856ull);
    CHECK(native::model_key("prop_am_gurney_01a") == 0x69A90EE1885248A2ull);
    CHECK(native::model_key("PROP_AM_GURNEY_01A") == 0x69A90EE1885248A2ull);
    // A model of which only the number is known.
    CHECK(world::key_of("prop_am_gurney_01a") == 0x69A90EE1885248A2ull);
    CHECK(world::key_of("0x69a90ee1885248a2") == 0x69A90EE1885248A2ull);
    CHECK(world::key_of("0X69A90EE1885248A2") == 0x69A90EE1885248A2ull);
    CHECK(world::key_of("0x69a90ee1885248") == native::model_key("0x69a90ee1885248"));
    CHECK(world::key_of("0x69a90ee1885248ag") == native::model_key("0x69a90ee1885248ag"));
    CHECK(world::key_of("0x+9a90ee1885248a2") == native::model_key("0x+9a90ee1885248a2"));
    CHECK(native::float_of(native::cell_of(-3.25f)) == -3.25f);
    uint64_t cells[2] = {};
    native::pack(Vec3{1.5f, -2.0f, 300.25f}, cells);
    CHECK(native::float_of(cells[0]) == 1.5f && native::float_of(cells[0] >> 32) == -2.0f);
    CHECK(cells[1] == native::cell_of(300.25f));
    const Vec3 back = native::unpack_vec3(cells);
    CHECK(back.x == 1.5f && back.y == -2.0f && back.z == 300.25f);
    CHECK(std::fabs(native::radians(180.0f) - 3.14159265f) < 1e-5f);

    // Outside a script nothing is called.
    uint64_t in[3] = {40, 2, 0};
    uint64_t out[3] = {};
    std::string error;
    CHECK(!native::in_script());
    CHECK(!native::call(addr_of(&echo), in, 2, out, 3, &error) && error.find("script") != std::string::npos);
    CHECK(g_seen_argc == -1);
    {
        native::ScriptScope scope;
        CHECK(native::in_script());
        CHECK(native::call(addr_of(&echo), in, 2, out, 3, &error));
        CHECK(out[0] == 42 && out[2] == 0xAB && g_seen_argc == 2 && g_seen_retc == 3);
        CHECK(g_seen[2] == 0 && g_seen[15] == 0);  // past the count: zeros
        CHECK(!native::call(addr_of(&echo), in, native::kMaxArgs + 1, out, 1, &error));
        CHECK(!native::call(addr_of(&echo), in, 1, out, -1, &error));

        // One call, argument by argument.
        native::Spec spec{"ECHO", 1, 0x10, nullptr, 7, 3};
        native::Bound bound;
        bound.spec = &spec;
        bound.address = addr_of(&echo);
        native::Call call(bound);
        CHECK(call.entity(Entity{0x11, 0x22}).f32(2.0f).vec3(Vec3{1, 2, 3}).flag(true).i32(-1).quiet().run());
        CHECK(g_seen_argc == 7 && g_seen[0] == 0x11 && g_seen[1] == 0x22 && g_seen[2] == native::cell_of(2.0f));
        CHECK(native::float_of(g_seen[3]) == 1.0f && native::float_of(g_seen[3] >> 32) == 2.0f);
        CHECK(native::float_of(g_seen[4]) == 3.0f && g_seen[5] == 1 && g_seen[6] == 0xFFFFFFFFull);
        CHECK(call.ret(0) == 0x33 && call.ret_f32(1) == 2.5f && call.ret(2) == 0xAB);
        CHECK(call.ret_entity(0).a == 0x33);

        // A count other than the table's is refused before the call.
        g_seen_argc = -1;
        native::Call short_call(bound);
        CHECK(!short_call.u64(1).quiet().run() && short_call.error().find("takes 7") != std::string::npos);
        CHECK(g_seen_argc == -1);
        native::Bound unbound;
        unbound.spec = &spec;
        unbound.error = "not here";
        native::Call nowhere(unbound);
        CHECK(!nowhere.pad_to(7).run() && nowhere.error().find("not bound") != std::string::npos);
    }
    CHECK(!native::in_script());
}

// ---- the id check -------------------------------------------------------------------

void test_bind() {
    std::printf("natives: binding by bytes, shape and id\n");
    vmod::Title title = vmod::make_title(reinterpret_cast<uintptr_t>(g_code), 0x1000, "test", true);
    const native::Shape shape = native::read_shape(title.base + kHandlerAt);
    CHECK(shape.ok && shape.id == kFakeId && shape.steal == 7 && shape.cmp_at == 7);
    CHECK(call_handler(-1) == kFakeId);  // what the id block does when it runs

    native::Spec good{"FAKE", kFakeId, kHandlerAt, "56 57 53 48 83 EC 30 83 79 10 00", 0, 2};
    native::Bound bound = native::bind(title, good);
    CHECK(bound.ok() && bound.address == title.base + kHandlerAt && bound.steal == 7);

    native::Spec wrong_id = good;
    wrong_id.id = kFakeId ^ 1;
    bound = native::bind(title, wrong_id);
    CHECK(!bound.ok() && bound.error.find("carries id 0x0123456789ABCDEF") != std::string::npos);

    native::Spec wrong_bytes = good;
    wrong_bytes.first_bytes = "56 57 53 48 83 EC 40";
    bound = native::bind(title, wrong_bytes);
    CHECK(!bound.ok() && bound.error.find("the bytes there are") != std::string::npos);

    native::Spec no_bytes = good;
    no_bytes.first_bytes = nullptr;  // the shape and the id are still checked
    CHECK(native::bind(title, no_bytes).ok());
    no_bytes.rva = 0x800;            // not a handler there
    CHECK(!native::bind(title, no_bytes).ok());
    no_bytes.rva = 0x2000;           // outside the title
    CHECK(!native::bind(title, no_bytes).ok());

    // Something has hooked it.
    uint8_t saved[5];
    std::memcpy(saved, g_code + kHandlerAt, 5);
    g_code[kHandlerAt] = 0xE9;
    CHECK(native::read_shape(title.base + kHandlerAt).error.find("jump") != std::string::npos);
    CHECK(!native::bind(title, no_bytes).ok());
    std::memcpy(g_code + kHandlerAt, saved, 5);

    // The table of this build: every entry the world needs has bytes to check.
    for (const char* name : {"PLAYER_PED_ID", "GET_ENTITY_COORDS", "GET_ENTITY_HEADING", "SET_ENTITY_COORDS",
                             "DELETE_ENTITY", "VI_CREATE_OBJECT_ASYNC"}) {
        const native::Spec* spec = native::spec(name);
        CHECK(spec && spec->first_bytes && spec->argc >= 0 && spec->retc >= 0);
    }
    CHECK(native::spec("NOPE") == nullptr);
}

// ---- the runner ---------------------------------------------------------------------

/// A game script: a thread that calls the hooked native until told to stop.
struct ScriptThread {
    std::atomic<bool> stop{false};
    std::atomic<uint64_t> calls{0};
    std::atomic<uint64_t> bad{0};  // calls after which the native did not answer 42
    DWORD id = 0;
    HANDLE thread = nullptr;

    void start() {
        stop = false;
        thread = CreateThread(
            nullptr, 0,
            [](void* self) -> DWORD {
                auto* me = static_cast<ScriptThread*>(self);
                while (!me->stop.load()) {
                    if (call_handler() != 42) ++me->bad;
                    ++me->calls;
                    Sleep(1);
                }
                return 0;
            },
            this, 0, &id);
    }
    void end() {
        stop = true;
        WaitForSingleObject(thread, 5000);
        CloseHandle(thread);
        thread = nullptr;
    }
};

std::atomic<DWORD> g_job_thread{0};
std::atomic<bool> g_job_in_script{false};
std::atomic<int> g_jobs_run{0};
HANDLE g_job_entered = nullptr;
HANDLE g_job_release = nullptr;

void test_runner() {
    std::printf("natives: the runner\n");
    CHECK(!native::run_in_script([] {}));  // not started: dropped
    const uintptr_t handler = reinterpret_cast<uintptr_t>(fake_handler());
    const vmod::HookResult hooked = native::start_runner(handler, 7);
    CHECK(hooked.ok);
    if (!hooked.ok) {
        std::printf("  (%s)\n", hooked.error.c_str());
        return;
    }
    CHECK(native::runner_started() && !native::start_runner(handler, 7).ok);

    // Nobody calls the native: nothing runs.
    CHECK(native::run_in_script([] {
        g_job_thread = GetCurrentThreadId();
        g_job_in_script = native::in_script();
        uint64_t in[2] = {1, 2};
        uint64_t out[1] = {};
        if (native::call(addr_of(&echo), in, 2, out, 1) && out[0] == 3) ++g_jobs_run;
    }));
    Sleep(60);
    CHECK(g_jobs_run.load() == 0 && native::runner_stats().queued == 1);
    // A call that only asks for the id passes by.
    CHECK(call_handler(-1) == kFakeId && g_jobs_run.load() == 0 && native::runner_stats().id_calls >= 1);

    // The script calls it: the job runs there, inside a script context.
    ScriptThread script;
    script.start();
    CHECK(wait_for([] { return g_jobs_run.load() == 1; }));
    CHECK(g_job_thread.load() == script.id && g_job_in_script.load());
    CHECK(!native::in_script());  // only that thread was

    // Not before it is due.
    const ULONGLONG queued_at = GetTickCount64();
    std::atomic<ULONGLONG> ran_at{0};
    CHECK(native::run_in_script([&ran_at] { ran_at = GetTickCount64(); }, 150));
    CHECK(wait_for([&ran_at] { return ran_at.load() != 0; }));
    CHECK(ran_at.load() - queued_at >= 140);

    // A job that does not end: stop_runner waits for it as long as it is told,
    // drops what is queued, and the job still ends as it should.
    g_job_entered = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    g_job_release = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    std::atomic<int> late{0};
    CHECK(native::run_in_script([] {
        SetEvent(g_job_entered);
        WaitForSingleObject(g_job_release, 10000);
        ++g_jobs_run;
    }));
    CHECK(WaitForSingleObject(g_job_entered, 3000) == WAIT_OBJECT_0);
    CHECK(native::run_in_script([&late] { ++late; }));
    const ULONGLONG stop_at = GetTickCount64();
    CHECK(native::stop_runner(100) == 1);
    CHECK(GetTickCount64() - stop_at >= 90);
    CHECK(!native::run_in_script([] {}));
    SetEvent(g_job_release);
    CHECK(wait_for([] { return g_jobs_run.load() == 2; }));
    Sleep(30);
    CHECK(late.load() == 0);
    CHECK(vmod::unhook_all());
    const uint64_t before = native::runner_stats().calls;
    Sleep(30);
    CHECK(native::runner_stats().calls == before);  // the hook is out
    script.end();
    CHECK(script.bad.load() == 0 && script.calls.load() > 0);  // the native answered every call
    CloseHandle(g_job_entered);
    CloseHandle(g_job_release);
}

// ---- the world against fake natives ---------------------------------------------------------

constexpr Entity kPed{0x1111, 0x2222};
uint64_t g_set_coords[16];
Entity g_deleted;
std::atomic<int> g_deletes{0};
uint64_t g_create[11];
std::atomic<int> g_creates{0};
std::atomic<int> g_pins{0};
std::atomic<int> g_unpins{0};
uint64_t g_unpinned_handle = 0;

void fake_ped(Context* c) {
    if (c->argc != 0) return;
    c->ret[0] = kPed.a;
    c->ret[1] = kPed.b;
}

void fake_coords(Context* c) {
    if (c->argc != 3 || c->args[0] != kPed.a || c->args[1] != kPed.b) return;
    native::pack(Vec3{10.0f, 20.0f, 30.0f}, c->ret);
}

void fake_heading(Context* c) {
    if (c->argc != 2 || c->args[0] != kPed.a) return;
    c->ret[0] = native::cell_of(native::radians(90.0f));
}

void fake_set_coords(Context* c) {
    for (int k = 0; k < 16; ++k) g_set_coords[k] = k < c->argc ? c->args[k] : 0xDEAD;
}

void fake_delete(Context* c) {
    auto* entity = reinterpret_cast<Entity*>(c->args[0]);
    g_deleted = *entity;
    *entity = Entity{};
    ++g_deletes;
}

// The script runtime: two scripts, A and B, each a TLS block with a context;
// A's program has the task type; A's context keeps the pinned task.
alignas(16) uint8_t g_block_a[0x1480];
alignas(16) uint8_t g_block_b[0x1480];
alignas(16) uint8_t g_context_a[0x1620];
alignas(16) uint8_t g_context_b[0x1620];
alignas(16) uint8_t g_program[0x150];
alignas(16) uint8_t g_ranges[48];
alignas(16) uint8_t g_module_a[0x40];
alignas(16) uint8_t g_module_b[0x40];
alignas(16) uint8_t g_records_a[3 * 136];
alignas(16) uint8_t g_records_b[10 * 136];
alignas(16) uint8_t g_task[0x40];
uint64_t g_slots[8];
std::atomic<int> g_which{0};  // 0: script A runs, 1: B, 2: none

uint64_t fake_program(uint64_t context, uint64_t, uint64_t, uint64_t) {
    return (context == reinterpret_cast<uint64_t>(g_context_a) || context == reinterpret_cast<uint64_t>(g_context_b))
               ? reinterpret_cast<uint64_t>(g_program)
               : 0;
}
using ProgramFunction = uint64_t (*)(uint64_t, uint64_t, uint64_t, uint64_t);
const ProgramFunction g_context_table[5] = {nullptr, nullptr, nullptr, nullptr, &fake_program};

uint64_t fake_block() {
    const int which = g_which.load();
    return which == 0 ? reinterpret_cast<uint64_t>(g_block_a) : which == 1 ? reinterpret_cast<uint64_t>(g_block_b) : 0;
}

void fake_create(Context* c) {
    for (int k = 0; k < 11; ++k) g_create[k] = c->args[k];
    ++g_creates;
    c->ret[0] = reinterpret_cast<uint64_t>(g_task);
}

std::atomic<uint64_t> g_pinned_task{0};
void fake_pin(uint64_t* holder, uint64_t task) {
    g_pinned_task = task;
    holder[0] = 0x30;  // slot 3
    ++g_pins;
}

void fake_unpin(uint64_t* holder, uint64_t) {
    g_unpinned_handle = holder[0];
    ++g_unpins;
}

template <class T>
void put(uint8_t* at, T value) {
    std::memcpy(at, &value, sizeof value);
}

void build_runtime() {
    const auto p = [](const void* x) { return reinterpret_cast<uint64_t>(x); };
    put(g_block_a + 0x1478, p(g_context_a));
    put(g_block_b + 0x1478, p(g_context_b));
    put(g_context_a, p(g_context_table));
    put(g_context_b, p(g_context_table));
    put(g_context_a + 0x1610, p(g_slots));
    put<uint32_t>(g_context_a + 0x161C, 8);
    put<uint32_t>(g_program + 0x144, 2);
    put(g_program + 0x148, p(g_ranges));
    put(g_ranges + 0x00, p(g_module_a));
    put<uint32_t>(g_ranges + 0x10, 100);
    put<uint32_t>(g_ranges + 0x14, 103);
    put(g_ranges + 24 + 0x00, p(g_module_b));
    put<uint32_t>(g_ranges + 24 + 0x10, 500);
    put<uint32_t>(g_ranges + 24 + 0x14, 510);
    put(g_module_a + 0x30, p(g_records_a));
    put(g_module_b + 0x30, p(g_records_b));
    for (int k = 0; k < 3; ++k) put<uint64_t>(g_records_a + k * 136 + 0x10, 0x1000 + k);
    for (int k = 0; k < 10; ++k) put<uint64_t>(g_records_b + k * 136 + 0x10, 0x2000 + k);
    put<uint64_t>(g_records_b + 7 * 136 + 0x10, world::kObjectTaskType);
    g_slots[3] = p(g_task) | 0x0100000000000000ull;  // the runtime's bits above the address
}

void set_task(uint8_t status, uint64_t error) {
    g_task[0x12] = status;
    put<uint64_t>(g_task + 0x20, error);
    put<uint64_t>(g_task + 0x28, 0xE1);
    put<uint64_t>(g_task + 0x30, 0xE2);
}

void test_world() {
    std::printf("world: against fake natives\n");
    world::testing::reset();
    HMODULE self = GetModuleHandleW(nullptr);
    const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(self);
    const auto* nt = reinterpret_cast<const IMAGE_NT_HEADERS*>(reinterpret_cast<const uint8_t*>(self) + dos->e_lfanew);
    world::testing::set_title(reinterpret_cast<uintptr_t>(self), nt->OptionalHeader.SizeOfImage);
    world::testing::set_native("PLAYER_PED_ID", addr_of(&fake_ped));
    world::testing::set_native("GET_ENTITY_COORDS", addr_of(&fake_coords));
    world::testing::set_native("GET_ENTITY_HEADING", addr_of(&fake_heading));
    world::testing::set_native("SET_ENTITY_COORDS", addr_of(&fake_set_coords));
    world::testing::set_native("DELETE_ENTITY", addr_of(&fake_delete));
    world::testing::set_native("VI_CREATE_OBJECT_ASYNC", addr_of(&fake_create));
    world::testing::set_functions(reinterpret_cast<uintptr_t>(&fake_pin), reinterpret_cast<uintptr_t>(&fake_unpin));
    world::testing::set_block_source(&fake_block);
    world::Settings settings;
    settings.poll_ms = 10;
    settings.timeout_ms = 1500;
    settings.same_script_ms = 1000;
    settings.teleport_flags[3] = 1;
    world::testing::set_settings(settings);
    build_runtime();

    // Read and move, called straight from a script context.
    {
        native::ScriptScope scope;
        const auto ped = world::player_ped();
        CHECK(ped && *ped == kPed);
        const auto at = world::player_position();
        CHECK(at && at->x == 10.0f && at->y == 20.0f && at->z == 30.0f);
        const auto heading = world::player_heading();
        CHECK(heading && std::fabs(*heading - 1.5707963f) < 1e-5f);
        CHECK(world::set_entity_position(kPed, Vec3{1.0f, 2.0f, 3.0f}));
        CHECK(g_set_coords[0] == kPed.a && g_set_coords[1] == kPed.b);
        CHECK(native::float_of(g_set_coords[2]) == 1.0f && native::float_of(g_set_coords[3]) == 3.0f);
        CHECK(g_set_coords[4] == 0 && g_set_coords[7] == 1 && native::float_of(g_set_coords[8]) == 0.0f);
        CHECK(g_set_coords[9] == 0xDEAD);  // nine cells
        CHECK(world::delete_entity(Entity{5, 6}) && g_deleted == (Entity{5, 6}));

        // The running script and the token of the task type.
        g_which = 0;
        const world::Script script = world::running_script();
        CHECK(script.ok && script.context == reinterpret_cast<uint64_t>(g_context_a));
        CHECK(script.program == reinterpret_cast<uint64_t>(g_program));
        const world::Token token = world::find_token(script.program, world::kObjectTaskType);
        CHECK(token.ok && token.value == 507);
        CHECK(world::find_token(script.program, 0x1002).value == 102);
        CHECK(!world::find_token(script.program, 0x9999).ok);
        g_which = 2;
        CHECK(!world::running_script().ok);
        g_which = 0;
    }
    const world::Settings none = world::settings();
    CHECK(none.poll_ms == 10);
    const Vec3 ahead = world::ahead_of(Vec3{1, 1, 5}, 0.0f, 3.0f);
    CHECK(ahead.x == 1.0f && ahead.y == 4.0f && ahead.z == 5.0f);
    const Vec3 left = world::ahead_of(Vec3{0, 0, 0}, native::radians(90.0f), 3.0f);
    CHECK(std::fabs(left.x + 3.0f) < 1e-4f && std::fabs(left.y) < 1e-4f);
    CHECK(!world::player_ped());  // outside a script nothing is called

    // No runner: a spawn fails at once.
    world::SpawnHandle refused = world::spawn_object("prop_am_gurney_01a", 0, Vec3{}, 9);
    CHECK(refused->finished() && refused->state.load() == world::State::Failed);

    const vmod::HookResult hooked = native::start_runner(reinterpret_cast<uintptr_t>(fake_handler()), 7);
    CHECK(hooked.ok);
    if (!hooked.ok) return;
    ScriptThread script;
    script.start();

    // A prop: requested in script A, polled until done, only while A runs.
    set_task(3, 0);
    world::SpawnHandle spawn = world::spawn_object("prop_am_gurney_01a", 0, Vec3{1.0f, 2.0f, 3.0f}, 1);
    CHECK(wait_for([&] { return spawn->state.load() != world::State::Waiting; }));
    CHECK(spawn->state.load() == world::State::Running && g_creates.load() == 1 && g_pins.load() == 1);
    CHECK(g_create[0] == 0x69A90EE1885248A2ull && g_create[10] == 507 && g_create[4] == 1 && g_create[3] == 0);
    CHECK(native::float_of(g_create[1]) == 1.0f && native::float_of(g_create[2]) == 3.0f && g_create[9] == 0);
    CHECK(g_pinned_task.load() == reinterpret_cast<uint64_t>(g_task));
    CHECK(world::in_flight() == 1);
    g_which = 1;
    Sleep(30);  // a poll under way in A has ended
    set_task(5, 0);
    Sleep(100);
    CHECK(spawn->state.load() == world::State::Running && g_unpins.load() == 0);  // B is not the script
    g_which = 0;
    CHECK(wait_for([&] { return spawn->finished(); }));
    CHECK(spawn->state.load() == world::State::Done && spawn->entity == (Entity{0xE1, 0xE2}));
    CHECK(g_unpins.load() == 1 && g_unpinned_handle == 0x30 && world::in_flight() == 0);
    CHECK(spawn->script_context == reinterpret_cast<uint64_t>(g_context_a));
    auto record = world::spawned();
    CHECK(record.size() == 1 && record[0].entity == spawn->entity && record[0].model == "prop_am_gurney_01a");

    // Deleted from the script that made it, and from no other.
    g_which = 1;
    const int deletes = g_deletes.load();
    world::RemovalHandle removal = world::remove(spawn->entity, 1);
    Sleep(100);
    CHECK(!removal->finished() && g_deletes.load() == deletes);
    g_which = 0;
    CHECK(wait_for([&] { return removal->finished(); }));
    CHECK(removal->state.load() == world::State::Done && g_deleted == (Entity{0xE1, 0xE2}));
    CHECK(world::spawned().empty());
    world::RemovalHandle stranger = world::remove(Entity{1, 2}, 2);
    CHECK(stranger->state.load() == world::State::Failed && stranger->error.find("not made") != std::string::npos);

    // The game refuses: no entity, nothing recorded, the task let go.
    set_task(5, 0x77);
    world::SpawnHandle bad = world::spawn_object("x", 0x1234, Vec3{}, 3);
    CHECK(wait_for([&] { return bad->finished(); }));
    CHECK(bad->state.load() == world::State::Failed && bad->error.find("refused") != std::string::npos);
    CHECK(g_create[0] == 0x1234 && g_unpins.load() == 2 && world::spawned().empty());

    // A task that never ends: given up, and left pinned.
    set_task(3, 0);
    world::SpawnHandle slow = world::spawn_object("y", 0, Vec3{}, 4);
    CHECK(wait_for([&] { return slow->finished(); }, 5000));
    CHECK(slow->state.load() == world::State::Failed && slow->left_pinned);
    CHECK(slow->error.find("not done") != std::string::npos && g_unpins.load() == 2);

    // No script at all: abandoned by the mod that leaves.
    g_which = 2;
    world::SpawnHandle orphan = world::spawn_object("z", 0, Vec3{}, 5);
    Sleep(50);
    CHECK(!orphan->finished() && world::in_flight() == 1);
    world::abandon_all("leaving");
    CHECK(orphan->state.load() == world::State::Failed && orphan->error == "leaving" && world::in_flight() == 0);
    g_which = 0;

    native::stop_runner(2000);
    CHECK(vmod::unhook_all());
    script.end();
    CHECK(script.bad.load() == 0);
    world::testing::reset();
}

// ---- money against fake functions -------------------------------------------------------------

std::atomic<int64_t> g_pocket{500};
std::atomic<int64_t> g_bank{3000};
std::atomic<bool> g_refuse{false};  // the take and the give answer "no transaction"
std::atomic<bool> g_book{true};     // they change the balances
alignas(16) uint8_t g_info[0x100];
uint64_t g_info_global = 0;  // the global that points at g_info
alignas(16) uint8_t g_entity[0x200];
alignas(16) uint8_t g_query[0x40];
uint32_t g_none_id = 0xFFFFFFFFu;
uint64_t g_took[6];
uint64_t g_gave[6];
uint8_t g_gave_flags = 0xEE;
std::atomic<int> g_takes{0};
std::atomic<int> g_gives{0};

uint64_t fake_pocket(uint64_t, uint64_t, uint64_t, uint64_t) { return static_cast<uint64_t>(g_pocket.load()); }
uint64_t fake_bank(uint64_t, uint64_t, uint64_t, uint64_t) { return static_cast<uint64_t>(g_bank.load()); }
uint64_t fake_stash(uint64_t, uint64_t, uint64_t, uint64_t) { return 0; }
uint64_t fake_total(uint64_t, uint64_t, uint64_t, uint64_t) {
    return static_cast<uint64_t>(g_pocket.load() + g_bank.load());
}

uint64_t fake_entity_of(uint64_t handle, uint64_t, uint64_t, uint64_t) {
    return handle == 0x4242 ? reinterpret_cast<uint64_t>(g_entity) : 0;
}

uint64_t fake_count(uint64_t inventory, uint64_t item, uint64_t, uint64_t) {
    if (inventory != reinterpret_cast<uint64_t>(g_entity) + 0x190 || item != world::kCashItem) return 0;
    return static_cast<uint32_t>(g_pocket.load() + g_bank.load());
}

uint64_t fake_take(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e, uint64_t f) {
    const uint64_t seen[6] = {a, b, c, d, e, f};
    std::memcpy(g_took, seen, sizeof seen);
    ++g_takes;
    auto* transaction = reinterpret_cast<uint32_t*>(b);
    if (g_refuse.load()) return 0;  // left as it was: "no transaction"
    *transaction = 0x51;
    if (g_book.load()) g_pocket -= static_cast<int64_t>(d);
    return 0;
}

uint64_t fake_give(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e, uint64_t f) {
    const uint64_t seen[6] = {a, b, c, d, e, f};
    std::memcpy(g_gave, seen, sizeof seen);
    g_gave_flags = *reinterpret_cast<const uint8_t*>(f);
    ++g_gives;
    auto* transaction = reinterpret_cast<uint32_t*>(b);
    if (g_refuse.load()) {
        *transaction = g_none_id;
        return 0;
    }
    *transaction = 0x52;
    if (g_book.load()) g_pocket += static_cast<int64_t>(d);
    return 0;
}

world::testing::MoneyPlaces fake_money() {
    using F4 = uint64_t (*)(uint64_t, uint64_t, uint64_t, uint64_t);
    using F6 = uint64_t (*)(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
    const auto a4 = [](F4 f) { return reinterpret_cast<uintptr_t>(f); };
    const auto a6 = [](F6 f) { return reinterpret_cast<uintptr_t>(f); };
    world::testing::MoneyPlaces m;
    m.pocket = a4(&fake_pocket);
    m.bank = a4(&fake_bank);
    m.stash = a4(&fake_stash);
    m.total = a4(&fake_total);
    m.player_info = reinterpret_cast<uintptr_t>(&g_info_global);
    m.entity_of_handle = a4(&fake_entity_of);
    m.item_count = a4(&fake_count);
    m.take = a6(&fake_take);
    m.give = a6(&fake_give);
    m.no_transaction = reinterpret_cast<uintptr_t>(&g_none_id);
    return m;
}

world::PaymentHandle pay_and_wait(int64_t amount, int tag) {
    world::PaymentHandle payment = world::pay(amount, tag);
    CHECK(wait_for([&] { return payment->finished(); }));
    return payment;
}

void test_money() {
    std::printf("world: money against fake functions\n");
    world::testing::reset();
    g_pocket = 500;
    g_bank = 3000;
    put<uint32_t>(g_info + 0x9C, 0x4242);
    g_info_global = reinterpret_cast<uint64_t>(g_info);
    put<uint64_t>(g_entity + 0x198, reinterpret_cast<uint64_t>(g_query));
    world::Settings settings;
    settings.poll_ms = 10;
    settings.payment_timeout_ms = 200;
    world::testing::set_settings(settings);

    // Not bound: nothing read, nothing paid.
    {
        native::ScriptScope scope;
        CHECK(!world::balances());
        CHECK(!world::player_purse().ok);
    }
    world::PaymentHandle unbound = world::pay(10, 1);
    CHECK(unbound->state.load() == world::State::Failed && unbound->error.find("not all bound") != std::string::npos);

    world::testing::set_money(fake_money());
    CHECK(!world::balances());  // outside a script nothing is called
    {
        native::ScriptScope scope;
        const auto now = world::balances();
        CHECK(now && now->pocket == 500 && now->bank == 3000 && now->stash == 0 && now->total == 3500);
        const world::Purse purse = world::player_purse();
        CHECK(purse.ok && purse.entity == reinterpret_cast<uint64_t>(g_entity));
        CHECK(purse.inventory == purse.entity + 0x190 && purse.query == reinterpret_cast<uint64_t>(g_query));
        CHECK(purse.cash_items == 3500);
        put<uint32_t>(g_info + 0x9C, 0x4243);  // a handle without an entity
        CHECK(!world::player_purse().ok && world::player_purse().error.find("no entity") != std::string::npos);
        put<uint32_t>(g_info + 0x9C, 0x4242);
        g_info_global = 0;
        CHECK(world::player_purse().error.find("no local player") != std::string::npos);
        g_info_global = reinterpret_cast<uint64_t>(g_info);
    }

    // What may be paid.
    const world::Balances b{500, 3000, 0, 3500};
    CHECK(world::payment_refusal(0, b, 3500, 20000).find("0") != std::string::npos);
    CHECK(world::payment_refusal(499, b, 3500, 20000).empty());
    CHECK(world::payment_refusal(500, b, 3500, 20000).find("at least 1") != std::string::npos);
    CHECK(world::payment_refusal(100, b, 100, 20000).find("all of it") != std::string::npos);
    CHECK(world::payment_refusal(-19500, b, 3500, 20000).empty());
    CHECK(world::payment_refusal(-19501, b, 3500, 20000).find("20000") != std::string::npos);
    CHECK(!world::payment_refusal(INT64_MIN, b, 3500, 20000).empty());

    const vmod::HookResult hooked = native::start_runner(reinterpret_cast<uintptr_t>(fake_handler()), 7);
    CHECK(hooked.ok);
    if (!hooked.ok) return;
    ScriptThread script;
    script.start();

    // A take: the player's inventory, the cash item, the amount, "used".
    world::PaymentHandle taken = pay_and_wait(200, 2);
    CHECK(taken->state.load() == world::State::Done && taken->transaction == 0x51);
    CHECK(g_took[0] == reinterpret_cast<uint64_t>(g_entity) + 0x190 && g_took[2] == world::kCashItem);
    CHECK(g_took[3] == 200 && g_took[4] == world::kReasonUsed && g_took[5] == 0);
    CHECK(taken->before.pocket == 500 && taken->after.pocket == 300 && taken->after.total == 3300);
    CHECK(taken->after.bank == 3000 && g_pocket.load() == 300);

    // A give back: the inventory's query, "pickup", a flag byte of 0.
    world::PaymentHandle given = pay_and_wait(-100, 3);
    CHECK(given->state.load() == world::State::Done && given->transaction == 0x52);
    CHECK(g_gave[0] == reinterpret_cast<uint64_t>(g_query) && g_gave[2] == world::kCashItem && g_gave[3] == 100);
    CHECK(g_gave[4] == world::kReasonPickup && g_gave_flags == 0);
    CHECK(given->before.pocket == 300 && given->after.pocket == 400);

    // Refused before any call: the pocket would be emptied, or pass the cap.
    const int takes = g_takes.load();
    const int gives = g_gives.load();
    world::PaymentHandle emptying = pay_and_wait(400, 4);
    CHECK(emptying->state.load() == world::State::Failed && emptying->error.find("at least 1") != std::string::npos);
    world::PaymentHandle too_much = pay_and_wait(-19601, 5);
    CHECK(too_much->state.load() == world::State::Failed && too_much->error.find("limit") != std::string::npos);
    CHECK(g_takes.load() == takes && g_gives.load() == gives && g_pocket.load() == 400);

    // The game says no.
    g_refuse = true;
    world::PaymentHandle refused = pay_and_wait(50, 6);
    CHECK(refused->state.load() == world::State::Failed && refused->error.find("refused") != std::string::npos);
    world::PaymentHandle refused_give = pay_and_wait(-50, 7);
    CHECK(refused_give->state.load() == world::State::Failed && g_gives.load() == gives + 1);
    g_refuse = false;

    // The game takes the request and nothing moves: reported after the wait.
    g_book = false;
    world::PaymentHandle stuck = pay_and_wait(50, 8);
    CHECK(stuck->state.load() == world::State::Failed && stuck->error.find("no balance moved") != std::string::npos);
    CHECK(stuck->transaction == 0x51 && stuck->after.pocket == 400);
    g_book = true;
    // The answer is there a moment before the list forgets the payment.
    CHECK(wait_for([] { return world::in_flight() == 0; }) && g_pocket.load() == 400);

    native::stop_runner(2000);
    CHECK(vmod::unhook_all());
    script.end();
    CHECK(script.bad.load() == 0);

    // The runner has stopped: a payment fails at once.
    world::PaymentHandle late = world::pay(10, 9);
    CHECK(late->state.load() == world::State::Failed && late->error.find("runner") != std::string::npos);
    world::testing::reset();
}

// ---- ground, freeze, health, water (F-0040) ----------------------------------------------------

uint64_t g_ground_args[6];
int g_ground_argc = -1;
uint64_t g_freeze_args[4];

/// Ground under x > 0 at z = x / 2 with an upward normal; none elsewhere,
/// but the z is written anyway (as the game's worker does).
void fake_ground(Context* c) {
    g_ground_argc = c->argc;
    for (int k = 0; k < 6; ++k) g_ground_args[k] = c->args[k];
    const float x = native::float_of(c->args[0]);
    auto* z = reinterpret_cast<float*>(c->args[2]);
    auto* normal = reinterpret_cast<float*>(c->args[3]);
    *z = x > 0 ? x / 2.0f : -9999.0f;
    normal[0] = 0.0f;
    normal[1] = 0.0f;
    normal[2] = 1.0f;
    c->ret[0] = 0xFFFFFF00ull | (x > 0 ? 1u : 0u);  // only the low byte counts
}

void fake_freeze(Context* c) {
    for (int k = 0; k < 4; ++k) g_freeze_args[k] = c->args[k];
}

void fake_health(Context* c) { c->ret[0] = static_cast<uint64_t>(int64_t{-5}); }

void fake_water(Context* c) {
    const float x = native::float_of(c->args[0]);
    *reinterpret_cast<float*>(c->args[2]) = 0.25f;
    c->ret[0] = x < 0 ? 1 : 0;
}

void fake_frames(Context* c) { c->ret[0] = 777; }

void test_ground() {
    std::printf("world: ground, freeze, health, water against fake natives\n");
    world::testing::reset();

    // Pure parts.
    const Vec3 first = world::grid_point(100.0f, 200.0f, 3, 2.0f, 0, 50.0f);
    const Vec3 middle = world::grid_point(100.0f, 200.0f, 3, 2.0f, 4, 50.0f);
    const Vec3 last = world::grid_point(100.0f, 200.0f, 3, 2.0f, 8, 50.0f);
    const Vec3 row2 = world::grid_point(100.0f, 200.0f, 3, 2.0f, 3, 50.0f);
    CHECK(first.x == 98.0f && first.y == 198.0f && first.z == 50.0f);
    CHECK(middle.x == 100.0f && middle.y == 200.0f);
    CHECK(last.x == 102.0f && last.y == 202.0f);
    CHECK(row2.x == 98.0f && row2.y == 200.0f);
    const Vec3 even = world::grid_point(0.0f, 0.0f, 2, 4.0f, 0, 0.0f);
    CHECK(even.x == -2.0f && even.y == -2.0f);
    // Rays: the heading convention of ahead_of, pitch up positive.
    const auto same = [](float a, float b) { return std::fabs(a - b) < 1e-5f; };
    const Vec3 north = world::direction_of(0.0f, 0.0f);
    CHECK(same(north.x, 0.0f) && same(north.y, 1.0f) && same(north.z, 0.0f));
    const Vec3 west = world::direction_of(0.0f, native::radians(90.0f));
    const Vec3 ahead = world::ahead_of(Vec3{}, native::radians(90.0f), 1.0f);
    CHECK(same(west.x, ahead.x) && same(west.y, ahead.y) && same(west.x, -1.0f));
    const Vec3 up45 = world::direction_of(native::radians(45.0f), 0.0f);
    CHECK(same(up45.z, 0.70710678f) && same(up45.y, 0.70710678f));
    const Vec3 down = world::direction_of(native::radians(-90.0f), 1.0f);
    CHECK(same(down.z, -1.0f) && std::fabs(down.x) < 1e-5f);
    const auto fan = world::fan_headings(1.0f, 0.5f, 5);
    CHECK(fan.size() == 5 && same(fan[0], 0.5f) && same(fan[2], 1.0f) && same(fan[4], 1.5f));
    CHECK(world::fan_headings(2.0f, 1.0f, 1) == std::vector<float>{2.0f} && world::fan_headings(0, 1, 0).empty());
    const Vec3 r = world::rotation_radians(Vec3{-10.0f, 0.0f, 180.0f});  // beyond 2π: degrees
    CHECK(same(r.x, native::radians(-10.0f)) && same(r.z, 3.14159265f));
    const Vec3 kept = world::rotation_radians(Vec3{0.1f, 0.0f, 3.0f});
    CHECK(kept.x == 0.1f && kept.z == 3.0f);
    CHECK(same(world::rotation_radians(Vec3{0, 0, 3.0f}, true).z, native::radians(3.0f)));
    CHECK(world::rotation_radians(Vec3{0, 0, 90.0f}, false).z == 90.0f);

    world::HeightStats stats;
    CHECK(stats.answered == 0 && stats.mean() == 0.0f);
    stats.add(std::nullopt);
    stats.add(std::nanf(""));
    stats.add(5.0f);
    stats.add(-3.0f);
    stats.add(1.0f);
    CHECK(stats.asked == 5 && stats.answered == 3 && stats.min == -3.0f && stats.max == 5.0f);
    CHECK(std::fabs(stats.mean() - 1.0f) < 1e-6f);

    // Not bound: nothing called.
    {
        native::ScriptScope scope;
        CHECK(!world::ground_below(Vec3{1, 2, 3}));
        CHECK(!world::ground_height(1, 2, 3));
        CHECK(!world::freeze_entity(kPed, true));
        CHECK(!world::entity_health(kPed));
        CHECK(!world::water_height(Vec3{}));
        CHECK(!world::frame_count());
    }
    CHECK(g_ground_argc == -1);

    world::testing::set_native("GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD", addr_of(&fake_ground));
    world::testing::set_native("FREEZE_ENTITY_POSITION", addr_of(&fake_freeze));
    world::testing::set_native("GET_ENTITY_HEALTH", addr_of(&fake_health));
    world::testing::set_native("GET_WATER_HEIGHT", addr_of(&fake_water));
    world::testing::set_native("GET_FRAME_COUNT", addr_of(&fake_frames));
    CHECK(!world::ground_below(Vec3{1, 2, 3}));  // outside a script nothing is called
    {
        native::ScriptScope scope;
        const auto hit = world::ground_below(Vec3{8.0f, 2.0f, 100.0f});
        CHECK(hit && hit->hit && hit->z == 4.0f && hit->normal.z == 1.0f && hit->normal.x == 0.0f);
        CHECK(g_ground_argc == 4 && native::float_of(g_ground_args[1]) == 100.0f);
        CHECK(native::float_of(g_ground_args[0] >> 32) == 2.0f && g_ground_args[4] == 0);
        CHECK(g_ground_args[2] != 0 && g_ground_args[3] != 0 && g_ground_args[2] != g_ground_args[3]);
        const auto miss = world::ground_below(Vec3{-1.0f, 0.0f, 100.0f});
        CHECK(miss && !miss->hit && miss->z == -9999.0f);
        CHECK(world::ground_height(10.0f, 0.0f, 50.0f) == std::optional<float>(5.0f));
        CHECK(!world::ground_height(-10.0f, 0.0f, 50.0f));

        CHECK(world::freeze_entity(kPed, true));
        CHECK(g_freeze_args[0] == kPed.a && g_freeze_args[1] == kPed.b && g_freeze_args[2] == 1);
        CHECK(world::freeze_entity(kPed, false) && g_freeze_args[2] == 0);
        CHECK(world::entity_health(kPed) == std::optional<int>(-5));
        CHECK(world::water_height(Vec3{-1.0f, 0.0f, 0.0f}) == std::optional<float>(0.25f));
        CHECK(!world::water_height(Vec3{1.0f, 0.0f, 0.0f}));
        CHECK(world::frame_count() == std::optional<uint32_t>(777));
    }
    world::testing::reset();
}

}  // namespace

void test_world_all() {
    g_code = static_cast<uint8_t*>(VirtualAlloc(nullptr, 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE));
    std::memset(g_code, 0xCC, 0x1000);
    emit_handler(g_code + kHandlerAt, kFakeId);
    test_values();
    test_bind();
    test_runner();
    test_world();
    test_money();
    test_ground();
    // The code stays: a stub of the hooks may still point at it.
}
