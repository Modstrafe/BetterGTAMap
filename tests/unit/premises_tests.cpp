// Unit tests of the properties in the world (mods/shop/src/premises.h) and of
// the moves in and out (transition.h), from the decision to the native, with
// stand-ins for the natives: functions of this test that keep a small world.
#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <functional>
#include <map>
#include <mutex>
#include <set>
#include <string>

#include <windows.h>

#include "premises.h"
#include "transition.h"
#include "vmod/hook.h"
#include "vmod/native.h"
#include "vmod/world.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "premises_tests.cpp: " #expr, __LINE__)

namespace native = vmod::native;
namespace world = vmod::world;
using native::Context;
using native::Entity;
using native::Vec3;

// ---- the stand-ins -----------------------------------------------------------------------

constexpr Entity kPed{0x1111, 0x2222};

std::mutex g_world_mutex;  // guards the eight below
Vec3 g_player{0, 0, 0};
std::map<uint64_t, Vec3> g_objects;  // by entity
std::map<uint64_t, float> g_headings;
std::set<uint64_t> g_bad_models;
size_t g_most = 0;
size_t g_moves = 0;
size_t g_made = 0;
size_t g_bad_deletes = 0;
std::atomic<bool> g_other_script{false};  // the script that made the objects has ended

// The script runtime as tests/unit/world_tests.cpp builds it, with one type.
alignas(16) uint8_t g_block_a[0x1480];
alignas(16) uint8_t g_block_b[0x1480];
alignas(16) uint8_t g_context_a[0x1620];
alignas(16) uint8_t g_context_b[0x1620];
alignas(16) uint8_t g_program[0x150];
alignas(16) uint8_t g_ranges[24];
alignas(16) uint8_t g_module[0x40];
alignas(16) uint8_t g_record[136];
alignas(16) uint8_t g_tasks[4096][0x40];

template <class T>
void put(uint8_t* at, T value) {
    std::memcpy(at, &value, sizeof value);
}

void fake_ped(Context* c) {
    c->ret[0] = kPed.a;
    c->ret[1] = kPed.b;
}

void fake_coords(Context* c) {
    std::lock_guard<std::mutex> lock(g_world_mutex);
    native::pack(g_player, c->ret);
}

void fake_heading(Context* c) { c->ret[0] = native::cell_of(0.0f); }

void fake_set_coords(Context* c) {
    std::lock_guard<std::mutex> lock(g_world_mutex);
    if (const auto object = g_objects.find(c->args[0]); object != g_objects.end())
        object->second = native::unpack_vec3(c->args + 2);
    if (c->args[0] != kPed.a) return;
    g_player = native::unpack_vec3(c->args + 2);
    ++g_moves;
}

void fake_set_heading(Context* c) {
    std::lock_guard<std::mutex> lock(g_world_mutex);
    if (g_objects.count(c->args[0])) std::memcpy(&g_headings[c->args[0]], c->args + 2, sizeof(float));
}

void fake_delete(Context* c) {
    auto* entity = reinterpret_cast<Entity*>(c->args[0]);
    std::lock_guard<std::mutex> lock(g_world_mutex);
    if (g_objects.erase(entity->a) != 1) ++g_bad_deletes;
    *entity = Entity{};
}

void fake_create(Context* c) {
    std::lock_guard<std::mutex> lock(g_world_mutex);
    uint8_t* task = g_tasks[g_made % 4096];
    const uint64_t entity = 0xE000 + ++g_made;
    const bool bad = g_bad_models.count(c->args[0]) != 0;
    put<uint8_t>(task + 0x12, 5);
    put<uint64_t>(task + 0x20, bad ? 0x77 : 0);
    put<uint64_t>(task + 0x28, bad ? 0 : entity);
    put<uint64_t>(task + 0x30, 0xE2);
    if (!bad) g_objects[entity] = native::unpack_vec3(c->args + 1);
    g_most = std::max(g_most, g_objects.size());
    c->ret[0] = reinterpret_cast<uint64_t>(task);
}

void fake_pin(uint64_t* holder, uint64_t) { holder[0] = 0x30; }
void fake_unpin(uint64_t*, uint64_t) {}

uint64_t fake_program(uint64_t, uint64_t, uint64_t, uint64_t) { return reinterpret_cast<uint64_t>(g_program); }
using ProgramFunction = uint64_t (*)(uint64_t, uint64_t, uint64_t, uint64_t);
const ProgramFunction g_context_table[5] = {nullptr, nullptr, nullptr, nullptr, &fake_program};

uint64_t fake_block() { return reinterpret_cast<uint64_t>(g_other_script.load() ? g_block_b : g_block_a); }

void build_runtime() {
    const auto p = [](const void* x) { return reinterpret_cast<uint64_t>(x); };
    put(g_block_a + 0x1478, p(g_context_a));
    put(g_block_b + 0x1478, p(g_context_b));
    put(g_context_a, p(g_context_table));
    put(g_context_b, p(g_context_table));
    put<uint32_t>(g_program + 0x144, 1);
    put(g_program + 0x148, p(g_ranges));
    put(g_ranges, p(g_module));
    put<uint32_t>(g_ranges + 0x10, 100);
    put<uint32_t>(g_ranges + 0x14, 101);
    put(g_module + 0x30, p(g_record));
    put<uint64_t>(g_record + 0x10, world::kObjectTaskType);
}

/// A function in the shape the runner can hook (`emit_handler` in
/// world_tests.cpp explains the bytes), and a thread that calls it as a script
/// of the game would.
struct Script {
    uint8_t* code = nullptr;
    std::atomic<bool> stop{false};
    HANDLE thread = nullptr;

    Script() {
        code = static_cast<uint8_t*>(VirtualAlloc(nullptr, 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE));
        std::memset(code, 0xCC, 0x1000);
        const uint8_t handler[] = {0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE,
                                   0x78, 0x13, 0x48, 0x8B, 0x46, 0x08, 0x48, 0xC7, 0x00, 0x2A, 0x00, 0x00, 0x00, 0x48,
                                   0x83, 0xC4, 0x30, 0x5B, 0x5F, 0x5E, 0xC3, 0x48, 0x8B, 0x06, 0x48, 0xB9, 0x01, 0x00,
                                   0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x48, 0x89, 0x08, 0xEB, 0xDB};
        std::memcpy(code + 0x100, handler, sizeof handler);
    }
    uintptr_t handler() const { return reinterpret_cast<uintptr_t>(code + 0x100); }
    void start() {
        thread = CreateThread(
            nullptr, 0,
            [](void* self) -> DWORD {
                auto* me = static_cast<Script*>(self);
                while (!me->stop.load()) {
                    uint64_t args[4] = {};
                    uint64_t rets[4] = {};
                    Context context{args, rets, 0, 2};
                    reinterpret_cast<void (*)(Context*)>(me->handler())(&context);
                    Sleep(1);
                }
                return 0;
            },
            this, 0, nullptr);
    }
    void end() {
        stop = true;
        WaitForSingleObject(thread, 5000);
        CloseHandle(thread);
    }
};

void stand_at(float x, float y, float z) {
    std::lock_guard<std::mutex> lock(g_world_mutex);
    g_player = Vec3{x, y, z};
}
Vec3 player_now() {
    std::lock_guard<std::mutex> lock(g_world_mutex);
    return g_player;
}
size_t value_of(const size_t& counter) {
    std::lock_guard<std::mutex> lock(g_world_mutex);
    return counter;
}
size_t objects() {
    std::lock_guard<std::mutex> lock(g_world_mutex);
    return g_objects.size();
}
size_t objects_at(float x) {
    std::lock_guard<std::mutex> lock(g_world_mutex);
    size_t n = 0;
    for (const auto& [entity, at] : g_objects) n += std::fabs(at.x - x) < 0.01f ? 1 : 0;
    return n;
}

/// The mod's loop until `done`, or for `ms` at most.
bool run_until(const std::function<bool()>& done, unsigned ms = 8000) {
    const ULONGLONG deadline = GetTickCount64() + ms;
    while (!done()) {
        if (GetTickCount64() > deadline) return false;
        premises::tick();
        transition::tick();
        Sleep(5);
    }
    return true;
}
void run_for(unsigned ms) {
    run_until([] { return false; }, ms);
}
bool all_answered() { return premises::counts().moving == 0; }

shop::Item property(const std::string& id, float x, int props, const char* model = "prop_a") {
    shop::Item item;
    item.id = item.name = id;
    item.type = "property";
    item.position = {x, 0, 10};
    for (int k = 0; k < props; ++k) item.props.push_back({model, {0, static_cast<float>(k), 0}, 0});
    return item;
}

void fresh(const stream::Limits& limits) {
    premises::testing::reset();
    {
        std::lock_guard<std::mutex> lock(g_world_mutex);
        g_objects.clear();
        g_headings.clear();
        g_bad_models.clear();
        g_most = 0;
    }
    g_other_script = false;
    premises::stream_by(limits);
}

stream::Limits by_distance(size_t max_live = 256) {
    stream::Limits limits;
    limits.by_distance = true;
    limits.max_live = max_live;
    return limits;
}

// ---- the tests -----------------------------------------------------------------------------

void test_streaming() {
    std::printf("premises: objects near the player\n");
    fresh(by_distance(12));
    stand_at(5000, 0, 10);
    premises::configure({property("near", 100, 10), property("far", 1000, 10), property("foreign", 100, 5)},
                        {"near", "far"});
    run_for(700);
    CHECK(objects() == 0 && premises::counts().wanted == 20);  // the player is elsewhere
    stand_at(100, 0, 10);
    CHECK(run_until([] { return premises::counts().live == 10; }));
    CHECK(objects() == 10 && objects_at(100) == 10);  // and none of the one that is not owned
    stand_at(1000, 0, 10);
    CHECK(run_until([] { return objects_at(1000) == 10 && objects_at(100) == 0 && all_answered(); }));
    CHECK(value_of(g_most) <= 12);
    const size_t before = value_of(g_made);
    run_for(600);
    CHECK(value_of(g_made) == before && objects() == 10);  // at rest
    // Bought while standing beside it: as many as the limit allows.
    stand_at(100, 0, 10);
    CHECK(run_until([] { return objects_at(100) == 10 && objects_at(1000) == 0; }));
    premises::bought("foreign");
    CHECK(run_until([] { return objects_at(100) == 12; }));
    run_for(600);
    CHECK(objects() == 12 && value_of(g_most) == 12);
    premises::stop(3000);
    CHECK(objects() == 0);
}

void test_changes() {
    std::printf("premises: a package that changes in the world\n");
    fresh({});  // without distance: as earlier versions did
    stand_at(5000, 0, 10);
    premises::configure({property("a", 100, 3), property("b", 200, 2)}, {"a", "b"});
    CHECK(run_until([] { return premises::counts().live == 5; }));
    const size_t before = value_of(g_made);
    // One more in a, b as it was: only the new one is made.
    premises::update({property("a", 100, 4), property("b", 200, 2)}, {"a", "b"});
    CHECK(run_until([] { return premises::counts().live == 6; }) && value_of(g_made) == before + 1);
    // b moved, a gone.
    premises::update({property("b", 300, 2)}, {"a", "b"});
    CHECK(run_until([] { return objects() == 2 && objects_at(300) == 2 && all_answered(); }));
    // a is back.
    premises::update({property("a", 100, 3), property("b", 300, 2)}, {"a", "b"});
    CHECK(run_until([] { return objects_at(100) == 3 && objects_at(300) == 2 && all_answered(); }));
    // Gone again before its objects are there: they are taken away once they are.
    premises::update({property("b", 300, 2), property("c", 400, 4)}, {"b", "c"});
    run_for(260);
    premises::update({property("b", 300, 2)}, {"b", "c"});
    run_for(900);
    CHECK(objects() == 2 && objects_at(300) == 2 && all_answered());
    // The editor previews b: its objects make room, and come back.
    premises::hide("b");
    CHECK(run_until([] { return objects() == 0; }));
    run_for(400);
    CHECK(objects() == 0);
    premises::show("b");
    CHECK(run_until([] { return objects() == 2; }));
    premises::stop(3000);
    CHECK(objects() == 0);
}

void test_failures() {
    std::printf("premises: what the game does not do\n");
    fresh(by_distance());
    {
        std::lock_guard<std::mutex> lock(g_world_mutex);
        g_bad_models.insert(world::key_of("prop_missing"));
    }
    stand_at(100, 0, 10);
    premises::configure({property("a", 100, 2), property("bad", 100, 3, "prop_missing")}, {"a", "bad"});
    CHECK(run_until([] { return premises::counts().live == 2 && premises::counts().failed == 3; }));
    const size_t before = value_of(g_made);
    run_for(800);
    CHECK(value_of(g_made) == before);  // not asked for again and again
    // Everything around the spot failed: nobody is moved there.
    CHECK(premises::ready_at("bad", {100, 0, 10}) == premises::Ready::Never);
    CHECK(premises::ready_at("a", {100, 0, 10}) == premises::Ready::Yes);
    CHECK(premises::ready_at("a", {900, 0, 10}) == premises::Ready::Yes);  // the property has nothing there

    // The script that made them does not come by any more: they cannot be taken
    // away, count as there, and are not made again when the player comes back.
    g_other_script = true;
    stand_at(5000, 0, 10);
    CHECK(run_until([] { return premises::counts().moving == 2; }));
    CHECK(run_until([] { return premises::counts().moving == 0; }));
    CHECK(objects() == 2 && premises::counts().live == 2);
    stand_at(100, 0, 10);
    run_for(800);
    CHECK(objects() == 2 && value_of(g_made) == before);
    g_other_script = false;
    premises::stop(3000);
    CHECK(objects() == 0);
}

/// The one object there is: where it stands and how it is turned (degrees).
std::pair<Vec3, float> the_door() {
    std::lock_guard<std::mutex> lock(g_world_mutex);
    if (g_objects.size() != 1) return {{0, 0, 0}, -1000.0f};
    const auto& [entity, at] = *g_objects.begin();
    const auto heading = g_headings.find(entity);
    return {at, heading == g_headings.end() ? 0.0f : heading->second * 57.2957795f};
}
bool door_at(float x, float y, float degrees) {
    const auto [at, heading] = the_door();
    return std::fabs(at.x - x) < 0.01f && std::fabs(at.y - y) < 0.01f && std::fabs(heading - degrees) < 0.1f;
}

void test_doors() {
    std::printf("premises: a door of one's own\n");
    // The middle of the leaf is the origin, the hinge half a metre to the west.
    shop::Item item = property("a", 100, 1);
    leaf::Spec swing;
    swing.hinge = {-0.5f, 0};
    swing.edge = {0.5f, 0};
    item.props[0].swing = swing;

    fresh(by_distance());
    premises::swing_leaves(true);
    stand_at(100, 20, 10);
    premises::configure({item}, {"a"});
    CHECK(run_until([] { return door_at(100, 0, 0); }));
    run_for(300);
    CHECK(door_at(100, 0, 0));  // closed while nobody is near
    stand_at(100, 1, 10);
    CHECK(run_until([] { return the_door().second > 5 && the_door().second < 85; }));  // on its way, not in one jump
    CHECK(run_until([] { return door_at(99.5f, 0.5f, 90); }));
    run_for(300);
    CHECK(door_at(99.5f, 0.5f, 90));
    stand_at(100, 20, 10);
    CHECK(run_until([] { return door_at(100, 0, 0); }));
    // Turned back half way.
    stand_at(100, 1, 10);
    CHECK(run_until([] { return the_door().second > 20; }));
    stand_at(100, 20, 10);
    CHECK(run_until([] { return door_at(100, 0, 0); }));
    // Taken away while it moves: nothing moves an object that is not there.
    stand_at(100, 1, 10);
    CHECK(run_until([] { return the_door().second > 20; }));
    premises::update({}, {"a"});
    CHECK(run_until([] { return objects() == 0 && all_answered(); }));
    run_for(200);
    // Another hinge is another door.
    premises::update({item}, {"a"});
    CHECK(run_until([] { return door_at(99.5f, 0.5f, 90); }));
    item.props[0].swing->hinge = {0.5f, 0};
    item.props[0].swing->edge = {-0.5f, 0};
    premises::update({item}, {"a"});
    CHECK(run_until([] { return door_at(100.5f, -0.5f, 90); }));
    premises::stop(3000);
    CHECK(objects() == 0);

    // Switched off: it stands open and stays so.
    fresh(by_distance());
    stand_at(100, 20, 10);
    item.props[0].swing = swing;
    premises::configure({item}, {"a"});
    CHECK(run_until([] { return door_at(99.5f, 0.5f, 90); }));
    stand_at(100, 1, 10);
    run_for(300);
    CHECK(door_at(99.5f, 0.5f, 90));
    premises::stop(3000);
    CHECK(objects() == 0);
}

void test_moves() {
    std::printf("premises: in and out through an entrance\n");
    fresh(by_distance());
    stand_at(100, 0, 10);
    // The room is 500 metres above: its floor is far from the entrance.
    shop::Item item = property("a", 100, 1);
    item.props[0].offset = {0, 0, 499};
    transition::Spec spec;
    spec.id = "front";
    spec.entrance = {4, 0, 0};
    spec.entrance_heading = 90;
    spec.inside = {0, 0, 500};
    spec.exit = {0, -3, 500};
    const transition::Gate gate = transition::gate_of("a", item.position, true, spec);
    premises::configure({item}, {"a"});
    transition::Settings settings;
    settings.stand_ms = 300;
    settings.cool_down_ms = 300;
    settings.watch_ms = 1000;
    transition::start(settings);
    transition::configure({gate});
    run_for(600);
    CHECK(objects() == 0 && player_now().z == 10);
    const size_t moves = value_of(g_moves);
    stand_at(104, 0, 10);
    CHECK(run_until([] { return player_now().z > 400; }));
    CHECK(objects() == 1 && value_of(g_moves) == moves + 1);  // the floor was made first
    run_for(1800);
    CHECK(player_now().z > 400 && value_of(g_moves) == moves + 1 && objects() == 1);
    stand_at(100, -3, 510);  // to the way out
    CHECK(run_until([] { return player_now().z < 20; }));
    CHECK(std::fabs(player_now().x - 104) < 0.01f && value_of(g_moves) == moves + 2);
    CHECK(run_until([] { return objects() == 0; }));  // the room is far away again

    // Inside when the package goes: the player is out first, then the room goes.
    run_for(1500);
    stand_at(100, 0, 10);
    run_for(600);
    stand_at(104, 0, 10);
    CHECK(run_until([] { return player_now().z > 400; }));
    run_for(700);
    transition::configure({});
    premises::update({}, {"a"});
    CHECK(run_until([] { return objects() == 0; }));
    CHECK(player_now().z < 20);
    transition::stop();
    premises::stop(3000);
}

}  // namespace

void test_premises_all() {
    world::testing::reset();
    HMODULE self = GetModuleHandleW(nullptr);
    const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(self);
    const auto* nt = reinterpret_cast<const IMAGE_NT_HEADERS*>(reinterpret_cast<const uint8_t*>(self) + dos->e_lfanew);
    world::testing::set_title(reinterpret_cast<uintptr_t>(self), nt->OptionalHeader.SizeOfImage);
    const auto address = [](void (*f)(Context*)) { return reinterpret_cast<uintptr_t>(f); };
    world::testing::set_native("PLAYER_PED_ID", address(&fake_ped));
    world::testing::set_native("GET_ENTITY_COORDS", address(&fake_coords));
    world::testing::set_native("GET_ENTITY_HEADING", address(&fake_heading));
    world::testing::set_native("SET_ENTITY_COORDS", address(&fake_set_coords));
    world::testing::set_native("SET_ENTITY_HEADING", address(&fake_set_heading));
    world::testing::set_native("DELETE_ENTITY", address(&fake_delete));
    world::testing::set_native("VI_CREATE_OBJECT_ASYNC", address(&fake_create));
    world::testing::set_functions(reinterpret_cast<uintptr_t>(&fake_pin), reinterpret_cast<uintptr_t>(&fake_unpin));
    world::testing::set_block_source(&fake_block);
    world::Settings settings;
    settings.poll_ms = 5;
    settings.same_script_ms = 300;
    world::testing::set_settings(settings);
    build_runtime();
    static Script script;  // a stub of the hooks may still point at its code
    const vmod::HookResult hooked = native::start_runner(script.handler(), 7);
    CHECK(hooked.ok);
    if (!hooked.ok) return;
    script.start();
    test_streaming();
    test_changes();
    test_failures();
    test_doors();
    test_moves();
    CHECK(value_of(g_bad_deletes) == 0);  // never one that was not there
    native::stop_runner(2000);
    CHECK(vmod::unhook_all());
    script.end();
    premises::testing::reset();
    world::testing::reset();
}
