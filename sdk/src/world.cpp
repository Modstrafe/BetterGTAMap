#include "vmod/world.h"

#include <charconv>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <vector>

#include <intrin.h>
#include <windows.h>

namespace vmod::world {

namespace {

enum Native {
    kPlayerPed,
    kCoords,
    kHeading,
    kSetCoords,
    kDelete,
    kCreateObject,
    kSetHeading,
    kGround,
    kFreeze,
    kHealth,
    kWater,
    kCollisionLoaded,
    kRequestCollision,
    kFrameCount,
    kNativeCount
};
const char* const kNames[kNativeCount] = {"PLAYER_PED_ID",
                                          "GET_ENTITY_COORDS",
                                          "GET_ENTITY_HEADING",
                                          "SET_ENTITY_COORDS",
                                          "DELETE_ENTITY",
                                          "VI_CREATE_OBJECT_ASYNC",
                                          "SET_ENTITY_HEADING",
                                          "GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD",
                                          "FREEZE_ENTITY_POSITION",
                                          "GET_ENTITY_HEALTH",
                                          "GET_WATER_HEIGHT",
                                          "HAS_COLLISION_LOADED_AROUND_ENTITY",
                                          "REQUEST_COLLISION_AT_COORD",
                                          "GET_FRAME_COUNT"};

std::mutex g_mutex;  // the settings, the record and the lists of work in flight
Settings g_settings;
native::Bound g_bound[kNativeCount];
uintptr_t g_pin = 0;
uintptr_t g_unpin = 0;
uintptr_t g_title_base = 0;
size_t g_title_size = 0;
std::atomic<int> g_tls_index{-1};
std::atomic<uint64_t (*)()> g_block_source{nullptr};

std::vector<Spawned> g_record;
testing::MoneyPlaces g_money;  // set by init (or a test) before the runner starts

Settings current() {
    std::lock_guard<std::mutex> lock(g_mutex);
    return g_settings;
}

int index_of(std::string_view name) {
    for (int k = 0; k < kNativeCount; ++k) {
        if (name == kNames[k]) return k;
    }
    return -1;
}

bool in_title(uint64_t address) { return address >= g_title_base && address - g_title_base < g_title_size; }

template <class T>
T read(uint64_t address, T fallback = T{}) {
    T value{};
    if (address < 0x10000 || !safe_read(static_cast<uintptr_t>(address), value)) return fallback;
    return value;
}

unsigned long long ull(uint64_t value) { return static_cast<unsigned long long>(value); }

/// The layer rewrites the title's `mov rcx, gs:[58h]` into a call of a
/// helper that adds the title's TLS slot (`lea rcx, [rcx + slot*8]`): the
/// slot is in the helper. Where the load was left alone, the slot is 0.
int read_tls_index(uintptr_t base, std::string& note) {
    const uint8_t plain[9] = {0x65, 0x48, 0x8B, 0x0C, 0x25, 0x58, 0x00, 0x00, 0x00};
    uint8_t site[9] = {};
    if (!safe_read(base + kTlsLoadSite, site, sizeof site)) {
        note = "tls: the load site cannot be read";
        return -1;
    }
    if (std::memcmp(site, plain, sizeof plain) == 0) {
        note = "tls: the load site is as in the file: slot 0";
        return 0;
    }
    const uint8_t pad[4] = {0x0F, 0x1F, 0x40, 0x00};
    if (site[0] != 0xE8 || std::memcmp(site + 5, pad, sizeof pad) != 0) {
        note = "tls: the load site is neither the title's load nor the layer's call";
        return -1;
    }
    int32_t rel = 0;
    std::memcpy(&rel, site + 1, 4);
    const uintptr_t helper = base + kTlsLoadSite + 5 + static_cast<intptr_t>(rel);
    uint8_t code[17] = {};
    const uint8_t lea[3] = {0x48, 0x8D, 0x89};
    if (!safe_read(helper, code, sizeof code) || std::memcmp(code, plain, sizeof plain) != 0 ||
        std::memcmp(code + 9, lea, sizeof lea) != 0 || code[16] != 0xC3) {
        note = "tls: the layer's helper does not look as expected";
        return -1;
    }
    int32_t offset = 0;
    std::memcpy(&offset, code + 12, 4);
    if (offset % 8 != 0 || offset / 8 < 1 || offset / 8 > 127) {
        note = "tls: the helper's offset is not a slot";
        return -1;
    }
    note = "tls: slot " + std::to_string(offset / 8) + " (from the layer's helper)";
    return offset / 8;
}

uint64_t tls_array() { return __readgsqword(0x58); }

/// The script whose context is in `block`, when its code pointers lie in the
/// title. Calls the context's "program" function.
Script script_in(uint64_t block, const Settings& s) {
    Script script;
    script.block = block;
    if (!block) {
        script.error = "no TLS block for the title on this thread";
        return script;
    }
    script.context = read<uint64_t>(block + s.tls_context);
    if (!script.context) {
        script.error = "no script context in the TLS block";
        return script;
    }
    const uint64_t table = read<uint64_t>(script.context);
    const uint64_t function = read<uint64_t>(table + s.context_program);
    if (!in_title(table) || !in_title(function)) {
        script.error = "the script context's function table is not the title's";
        return script;
    }
    std::string error;
    if (!native::call_function(static_cast<uintptr_t>(function), script.context, 0, 0, 0, &script.program, &error)) {
        script.error = "the context's program: " + error;
        return script;
    }
    if (!script.program || read<uint32_t>(script.program + s.program_range_count) == 0 ||
        read<uint64_t>(script.program + s.program_ranges) == 0) {
        script.error = "the context gave no program with types";
        return script;
    }
    script.ok = true;
    return script;
}

}  // namespace

// ---- binding -------------------------------------------------------------------

Init init(const Title& title, const Settings& settings) {
    Init out;
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        g_settings = settings;
        g_title_base = title.base;
        g_title_size = title.size;
    }
    char line[400];
    for (int k = 0; k < kNativeCount; ++k) {
        const native::Spec* spec = native::spec(kNames[k]);
        if (!spec) {
            g_bound[k] = native::Bound{};
            g_bound[k].error = "not in the table";
        } else {
            g_bound[k] = native::bind(title, *spec);
        }
        if (g_bound[k].ok()) {
            std::snprintf(line, sizeof line, "%s: t+0x%llX, id %016llX, %d cell(s) in, %d out", kNames[k],
                          ull(spec->rva), ull(spec->id), spec->argc, spec->retc);
        } else {
            std::snprintf(line, sizeof line, "%s: NOT bound: %s", kNames[k], g_bound[k].error.c_str());
        }
        out.notes.push_back(line);
    }
    for (const native::FunctionSpec* spec : {&kPin, &kUnpin}) {
        const Resolved found = native::bind_function(title, *spec);
        (spec == &kPin ? g_pin : g_unpin) = found.ok() ? found.address : 0;
        if (found.ok()) std::snprintf(line, sizeof line, "%s: t+0x%llX", spec->name, ull(spec->rva));
        else std::snprintf(line, sizeof line, "%s: NOT bound: %s", spec->name, found.error.c_str());
        out.notes.push_back(line);
    }
    if (settings.tls_index >= 0) {
        g_tls_index = settings.tls_index;
        out.notes.push_back("tls: slot " + std::to_string(settings.tls_index) + " (from the settings)");
    } else {
        std::string note;
        g_tls_index = read_tls_index(title.base, note);
        if (g_tls_index.load() < 0) note += "; the slots will be tried one by one";
        out.notes.push_back(note);
    }
    out.can_read = g_bound[kPlayerPed].ok() && g_bound[kCoords].ok() && g_bound[kHeading].ok();
    out.can_teleport = out.can_read && g_bound[kSetCoords].ok();
    out.can_delete = g_bound[kDelete].ok();
    out.can_turn = g_bound[kSetHeading].ok();
    out.can_ground = g_bound[kGround].ok();
    out.can_freeze = g_bound[kFreeze].ok();
    out.can_spawn = g_bound[kCreateObject].ok() && g_pin && g_unpin;

    // Money: each function by its bytes; the two globals from those bytes.
    testing::MoneyPlaces money;
    const native::FunctionSpec* const money_specs[] = {&kPocketBalance, &kBankBalance,     &kStashBalance,
                                                       &kTotalBalance,  &kEntityOfHandle,  &kItemCount,
                                                       &kTakeItem,      &kGiveItem};
    uintptr_t* const money_slots[] = {&money.pocket,           &money.bank,       &money.stash, &money.total,
                                      &money.entity_of_handle, &money.item_count, &money.take,  &money.give};
    for (size_t k = 0; k < sizeof money_specs / sizeof money_specs[0]; ++k) {
        const Resolved found = native::bind_function(title, *money_specs[k]);
        *money_slots[k] = found.ok() ? found.address : 0;
        if (found.ok()) std::snprintf(line, sizeof line, "%s: t+0x%llX", money_specs[k]->name, ull(money_specs[k]->rva));
        else std::snprintf(line, sizeof line, "%s: NOT bound: %s", money_specs[k]->name, found.error.c_str());
        out.notes.push_back(line);
    }
    if (money.pocket) {
        // mov rax, [rip+disp] at +4 (ends at +11); call rel at +22 (ends at +27).
        int32_t disp = 0;
        int32_t rel = 0;
        if (safe_read(money.pocket + 7, disp) && safe_read(money.pocket + 23, rel)) {
            money.player_info = money.pocket + 11 + static_cast<intptr_t>(disp);
            const uintptr_t entity_function = money.pocket + 27 + static_cast<intptr_t>(rel);
            if (entity_function != money.entity_of_handle) {
                out.notes.push_back("money: the getters call another function than the entity of a handle");
                money.entity_of_handle = 0;
            }
            std::snprintf(line, sizeof line, "money: the local player's info is at t+0x%llX",
                          ull(money.player_info - title.base));
            out.notes.push_back(line);
        }
    }
    if (money.give) {
        // mov eax, [rip+disp] at +9 (ends at +15).
        int32_t disp = 0;
        if (safe_read(money.give + 11, disp)) {
            money.no_transaction = money.give + 15 + static_cast<intptr_t>(disp);
            std::snprintf(line, sizeof line, "money: the \"no transaction\" id is at t+0x%llX",
                          ull(money.no_transaction - title.base));
            out.notes.push_back(line);
        }
    }
    g_money = money;
    out.can_read_money = money.pocket && money.bank && money.stash && money.total;
    out.can_pay = out.can_read_money && money.player_info && money.entity_of_handle && money.item_count &&
                  money.take && money.give && money.no_transaction;
    return out;
}

Settings settings() { return current(); }

const native::Bound& bound(std::string_view name) {
    static const native::Bound unknown = [] {
        native::Bound b;
        b.error = "not a native of vmod::world";
        return b;
    }();
    const int k = index_of(name);
    return k >= 0 ? g_bound[k] : unknown;
}

// ---- the running script ----------------------------------------------------------

Script running_script() {
    const Settings s = current();
    if (auto source = g_block_source.load()) return script_in(source(), s);
    const int slot = g_tls_index.load();
    const uint64_t array = tls_array();
    if (slot >= 0) return script_in(read<uint64_t>(array + 8ull * static_cast<unsigned>(slot)), s);
    // No slot known: the first one that holds a script whose code is the title's.
    for (int k = 0; k < 128; ++k) {
        const uint64_t block = read<uint64_t>(array + 8ull * static_cast<unsigned>(k));
        const uint64_t context = read<uint64_t>(block + s.tls_context);
        const uint64_t table = read<uint64_t>(context);
        if (!block || !context || !in_title(table) || !in_title(read<uint64_t>(table + s.context_program))) continue;
        Script script = script_in(block, s);
        if (script.ok) {
            g_tls_index = k;
            native::trace("tls: slot %d holds a script (found by trying)", k);
            return script;
        }
    }
    Script none;
    none.error = "no TLS slot of this thread holds a script";
    return none;
}

Token find_token(uint64_t program, uint64_t type_hash) {
    const Settings s = current();
    Token token;
    uint32_t count = read<uint32_t>(program + s.program_range_count);
    const uint64_t ranges = read<uint64_t>(program + s.program_ranges);
    if (count == 0 || !ranges) {
        token.detail = "the program has no ranges of types";
        return token;
    }
    if (count > 64) count = 64;
    constexpr uint32_t kRecord = 136;
    constexpr uint32_t kChunk = 256;
    std::vector<uint8_t> buffer(size_t{kChunk} * kRecord);
    for (uint32_t i = 0; i < count; ++i) {
        uint8_t range[24] = {};
        if (!safe_read(static_cast<uintptr_t>(ranges + 24ull * i), range, sizeof range)) break;
        uint64_t module = 0;
        uint32_t first = 0;
        uint32_t end = 0;
        std::memcpy(&module, range, 8);
        std::memcpy(&first, range + 0x10, 4);
        std::memcpy(&end, range + 0x14, 4);
        if (!module || end <= first || end - first > (1u << 20)) continue;
        const uint64_t records = read<uint64_t>(module + s.module_types);
        if (!records) continue;
        for (uint32_t at = first; at < end; at += kChunk) {
            const uint32_t n = (end - at < kChunk) ? end - at : kChunk;
            if (!safe_read(static_cast<uintptr_t>(records + uint64_t{at - first} * kRecord), buffer.data(),
                           size_t{n} * kRecord)) {
                break;
            }
            for (uint32_t k = 0; k < n; ++k) {
                uint64_t hash = 0;
                std::memcpy(&hash, buffer.data() + size_t{k} * kRecord + 0x10, 8);
                if (hash != type_hash) continue;
                token.ok = true;
                token.value = at + k;
                token.detail = "range " + std::to_string(i) + " of " + std::to_string(count) + ", place " +
                               std::to_string(at - first + k);
                return token;
            }
        }
    }
    token.detail = "no type with that hash in the program's " + std::to_string(count) + " range(s)";
    return token;
}

// ---- in a script -------------------------------------------------------------------

std::optional<Entity> player_ped() {
    native::Call call(g_bound[kPlayerPed]);
    if (!call.quiet().run()) return std::nullopt;
    const Entity ped = call.ret_entity();
    if (!ped.valid()) return std::nullopt;
    return ped;
}

std::optional<Vec3> entity_position(const Entity& entity) {
    native::Call call(g_bound[kCoords]);
    if (!call.entity(entity).flag(false).quiet().run()) return std::nullopt;
    return call.ret_vec3();
}

std::optional<float> entity_heading(const Entity& entity) {
    native::Call call(g_bound[kHeading]);
    if (!call.entity(entity).quiet().run()) return std::nullopt;
    return call.ret_f32();
}

std::optional<Vec3> player_position() {
    const auto ped = player_ped();
    return ped ? entity_position(*ped) : std::nullopt;
}

std::optional<float> player_heading() {
    const auto ped = player_ped();
    return ped ? entity_heading(*ped) : std::nullopt;
}

bool set_entity_position(const Entity& entity, const Vec3& position) {
    const Settings s = current();
    native::Call call(g_bound[kSetCoords]);
    call.entity(entity).vec3(position);
    for (uint64_t flag : s.teleport_flags) call.u64(flag);
    return call.f32(s.teleport_float).run();
}

bool set_entity_heading(const Entity& entity, float radians) {
    if (!g_bound[kSetHeading].ok()) return false;
    native::Call call(g_bound[kSetHeading]);
    return call.entity(entity).f32(radians).run();
}

bool delete_entity(const Entity& entity) {
    // The handler takes the address of the reference (and may clear it).
    Entity copy = entity;
    native::Call call(g_bound[kDelete]);
    if (!call.u64(reinterpret_cast<uintptr_t>(&copy)).run()) return false;
    native::trace("  the reference reads %016llX %016llX after the delete", ull(copy.a), ull(copy.b));
    return true;
}

std::optional<GroundHit> ground_below(const Vec3& from) {
    if (!g_bound[kGround].ok()) return std::nullopt;
    // Room past what the handler writes: a float, and a vector of two cells.
    alignas(16) float z[4] = {};
    alignas(16) float normal[8] = {};
    native::Call call(g_bound[kGround]);
    call.vec3(from).u64(reinterpret_cast<uintptr_t>(z)).u64(reinterpret_cast<uintptr_t>(normal));
    if (!call.quiet().run()) return std::nullopt;
    GroundHit hit;
    hit.hit = (call.ret() & 0xFF) != 0;
    hit.z = z[0];
    hit.normal = Vec3{normal[0], normal[1], normal[2]};
    return hit;
}

std::optional<float> ground_height(float x, float y, float from_z) {
    const auto hit = ground_below(Vec3{x, y, from_z});
    if (!hit || !hit->hit) return std::nullopt;
    return hit->z;
}

bool freeze_entity(const Entity& entity, bool frozen) {
    if (!g_bound[kFreeze].ok()) return false;
    native::Call call(g_bound[kFreeze]);
    return call.entity(entity).flag(frozen).run();
}

std::optional<int> entity_health(const Entity& entity) {
    if (!g_bound[kHealth].ok()) return std::nullopt;
    native::Call call(g_bound[kHealth]);
    if (!call.entity(entity).quiet().run()) return std::nullopt;
    return static_cast<int>(static_cast<int64_t>(call.ret()));
}

std::optional<float> water_height(const Vec3& at) {
    if (!g_bound[kWater].ok()) return std::nullopt;
    alignas(16) float height[8] = {};
    native::Call call(g_bound[kWater]);
    if (!call.vec3(at).u64(reinterpret_cast<uintptr_t>(height)).quiet().run()) return std::nullopt;
    if ((call.ret() & 0xFF) == 0) return std::nullopt;
    return height[0];
}

std::optional<bool> collision_loaded_around(const Entity& entity) {
    if (!g_bound[kCollisionLoaded].ok()) return std::nullopt;
    native::Call call(g_bound[kCollisionLoaded]);
    if (!call.entity(entity).quiet().run()) return std::nullopt;
    return (call.ret() & 0xFF) != 0;
}

bool request_collision_at(const Vec3& at) {
    if (!g_bound[kRequestCollision].ok()) return false;
    native::Call call(g_bound[kRequestCollision]);
    return call.vec3(at).quiet().run();
}

std::optional<uint32_t> frame_count() {
    if (!g_bound[kFrameCount].ok()) return std::nullopt;
    native::Call call(g_bound[kFrameCount]);
    if (!call.quiet().run()) return std::nullopt;
    return static_cast<uint32_t>(call.ret());
}

Vec3 grid_point(float centre_x, float centre_y, int n, float step, int index, float z) {
    const int i = n > 0 ? index % n : 0;
    const int j = n > 0 ? index / n : 0;
    const float half = static_cast<float>(n - 1) * 0.5f;
    return Vec3{centre_x + (static_cast<float>(i) - half) * step, centre_y + (static_cast<float>(j) - half) * step, z};
}

void HeightStats::add(std::optional<float> height) {
    ++asked;
    if (!height || std::isnan(*height)) return;
    if (answered == 0 || *height < min) min = *height;
    if (answered == 0 || *height > max) max = *height;
    sum += *height;
    ++answered;
}

Vec3 direction_of(float pitch, float yaw) {
    const float flat = std::cos(pitch);
    return Vec3{-std::sin(yaw) * flat, std::cos(yaw) * flat, std::sin(pitch)};
}

std::vector<float> fan_headings(float heading, float half, int n) {
    std::vector<float> out;
    if (n < 1) return out;
    if (n == 1) {
        out.push_back(heading);
        return out;
    }
    out.reserve(static_cast<size_t>(n));
    for (int k = 0; k < n; ++k) out.push_back(heading - half + 2.0f * half * static_cast<float>(k) / (n - 1));
    return out;
}

Vec3 rotation_radians(const Vec3& raw, std::optional<bool> degrees) {
    constexpr float kTwoPi = 6.2831853f;
    const bool in_degrees = degrees ? *degrees
                                    : (std::fabs(raw.x) > kTwoPi + 0.01f || std::fabs(raw.y) > kTwoPi + 0.01f ||
                                       std::fabs(raw.z) > kTwoPi + 0.01f);
    if (!in_degrees) return raw;
    return Vec3{native::radians(raw.x), native::radians(raw.y), native::radians(raw.z)};
}

Vec3 ahead_of(const Vec3& position, float heading, float distance) {
    Vec3 out = position;
    out.x = position.x - std::sin(heading) * distance;
    out.y = position.y + std::cos(heading) * distance;
    return out;
}

void object_request(uint64_t cells[11], uint64_t key, const Vec3& position, uint32_t token) {
    for (int k = 0; k < 11; ++k) cells[k] = 0;
    cells[0] = key;
    native::pack(position, cells + 1);
    cells[4] = 1;
    cells[10] = token;
}

// ---- making and removing -------------------------------------------------------------

const char* name_of(State state) {
    switch (state) {
        case State::Waiting: return "waiting";
        case State::Running: return "running";
        case State::Done: return "done";
        case State::Failed: return "failed";
    }
    return "?";
}

namespace {

std::vector<SpawnHandle> g_spawns;      // in flight
std::vector<RemovalHandle> g_removals;  // in flight

struct SpawnWork {
    SpawnHandle spawn;
    ULONGLONG started = 0;
    uint64_t* holder = nullptr;  // the pin's handle is kept here; freed only after the unpin
    uint32_t handle = 0;
    uint64_t task = 0;        // where the task is: a pinned object stays where it is
    uint64_t task_class = 0;  // its first 8 bytes when it was pinned
    int last_status = -1;
};
using Work = std::shared_ptr<SpawnWork>;

template <class T>
void forget(std::vector<std::shared_ptr<T>>& list, const std::shared_ptr<T>& item) {
    std::lock_guard<std::mutex> lock(g_mutex);
    for (auto it = list.begin(); it != list.end(); ++it) {
        if (*it == item) {
            list.erase(it);
            return;
        }
    }
}

void fail(const Work& work, const std::string& why) {
    work->spawn->error = why;
    work->spawn->state.store(State::Failed, std::memory_order_release);
    native::trace_warn("spawn %d: %s", work->spawn->tag, why.c_str());
    forget(g_spawns, work->spawn);
}

void poll_step(const Work& work);

void again(const Work& work, void (*step)(const Work&), unsigned after_ms) {
    if (!native::run_in_script([work, step] { step(work); }, after_ms)) fail(work, "the runner has stopped");
}

void request_step(const Work& work) {
    if (work->spawn->finished()) return;
    const Settings s = current();
    Spawn& spawn = *work->spawn;
    const Script script = running_script();
    if (!script.ok) {
        if (GetTickCount64() - work->started > s.same_script_ms) fail(work, "no usable script: " + script.error);
        else again(work, request_step, s.poll_ms);
        return;
    }
    const Token token = find_token(script.program, kObjectTaskType);
    if (!token.ok) {
        fail(work, "no type token for the prop's task: " + token.detail);
        return;
    }
    native::trace("spawn %d: script context %llX, program %llX, task type token %u (%s)", spawn.tag,
                  ull(script.context), ull(script.program), token.value, token.detail.c_str());
    uint64_t cells[11];
    object_request(cells, spawn.key, spawn.position, token.value);
    native::Call call(g_bound[kCreateObject]);
    for (uint64_t cell : cells) call.u64(cell);
    if (!call.run()) {
        fail(work, call.error());
        return;
    }
    const uint64_t task = call.ret(0);
    uint8_t probe[0x40];
    if (task < 0x10000 || !safe_read(static_cast<uintptr_t>(task), probe, sizeof probe)) {
        fail(work, "the create native gave no task (" + std::to_string(task) + ")");
        return;
    }
    // Never freed while the handle may be in use: a holder the game still
    // knows about must not become somebody else's memory.
    auto* holder = new uint64_t[4]{};
    std::string error;
    native::trace("spawn %d: pinning task %llX", spawn.tag, ull(task));
    native::sync_trace();
    if (!native::call_function(g_pin, reinterpret_cast<uintptr_t>(holder), task, 0, 0, nullptr, &error)) {
        fail(work, "pin: " + error);
        return;
    }
    work->handle = static_cast<uint32_t>(holder[0]);
    if (!work->handle) {
        delete[] holder;
        fail(work, "the pin gave no handle");
        return;
    }
    work->holder = holder;
    work->task = task;
    std::memcpy(&work->task_class, probe, 8);
    spawn.script_context = script.context;
    spawn.state.store(State::Running, std::memory_order_release);
    native::trace("spawn %d: task %llX pinned, handle %08X", spawn.tag, ull(task), work->handle);
    again(work, poll_step, s.poll_ms);
}

void poll_step(const Work& work) {
    if (work->spawn->finished()) return;
    const Settings s = current();
    Spawn& spawn = *work->spawn;
    if (GetTickCount64() - work->started > s.timeout_ms) {
        spawn.left_pinned = true;
        fail(work, "the task was not done after " + std::to_string(s.timeout_ms) + " ms; it stays pinned");
        return;
    }
    const Script script = running_script();
    if (!script.ok || script.context != spawn.script_context) {
        again(work, poll_step, 5);  // another script: wait for the one that pinned the task
        return;
    }
    // A pinned task stays where it is (seen in the game, run 11: the same
    // address from the request to "done"); that it is still the task is
    // checked by its first 8 bytes, its class.
    const uint64_t task = work->task;
    uint8_t fields[0x40] = {};
    const size_t wanted = s.task_entity + 16;
    uint64_t first = 0;
    if (!task || wanted > sizeof fields || s.task_status >= wanted || s.task_error + 8 > wanted ||
        !safe_read(static_cast<uintptr_t>(task), fields, wanted) ||
        (std::memcpy(&first, fields, 8), first != work->task_class)) {
        spawn.left_pinned = true;
        fail(work, "the pinned task is no longer where it was; it stays pinned");
        return;
    }
    const int status = fields[s.task_status];
    if (status != work->last_status) {
        native::trace("spawn %d: task %llX status %d", spawn.tag, ull(task), status);
        work->last_status = status;
    }
    if (status != s.status_done) {
        again(work, poll_step, s.poll_ms);
        return;
    }
    std::string error;
    if (!native::call_function(g_unpin, reinterpret_cast<uintptr_t>(work->holder), 0, 0, 0, nullptr, &error)) {
        spawn.left_pinned = true;
        fail(work, "unpin: " + error);
        return;
    }
    delete[] work->holder;
    work->holder = nullptr;
    uint64_t refused = 0;
    std::memcpy(&refused, fields + s.task_error, 8);
    if (refused) {
        fail(work, "the game refused the request (error " + std::to_string(refused) + ")");
        return;
    }
    std::memcpy(&spawn.entity.a, fields + s.task_entity, 8);
    std::memcpy(&spawn.entity.b, fields + s.task_entity + 8, 8);
    if (!spawn.entity.valid()) {
        fail(work, "the task is done but holds no entity");
        return;
    }
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        g_record.push_back(Spawned{spawn.entity, spawn.model, spawn.position, spawn.script_context});
    }
    spawn.state.store(State::Done, std::memory_order_release);
    native::trace("spawn %d: %s is entity %016llX %016llX", spawn.tag, spawn.model.c_str(), ull(spawn.entity.a),
                  ull(spawn.entity.b));
    forget(g_spawns, work->spawn);
}

struct RemovalWork {
    RemovalHandle removal;
    uint64_t script_context = 0;
    int tag = 0;
    ULONGLONG started = 0;
};

void finish_removal(const std::shared_ptr<RemovalWork>& work, State state, const std::string& why) {
    work->removal->error = why;
    work->removal->state.store(state, std::memory_order_release);
    if (state == State::Failed) native::trace_warn("delete %d: %s", work->tag, why.c_str());
    forget(g_removals, work->removal);
}

void removal_step(const std::shared_ptr<RemovalWork>& work) {
    if (work->removal->finished()) return;
    const Settings s = current();
    const Script script = running_script();
    if (!script.ok || script.context != work->script_context) {
        if (GetTickCount64() - work->started > s.same_script_ms) {
            finish_removal(work, State::Failed, "the script that made it did not come by");
        } else if (!native::run_in_script([work] { removal_step(work); }, 5)) {
            finish_removal(work, State::Failed, "the runner has stopped");
        }
        return;
    }
    const Entity entity = work->removal->entity;
    native::trace("delete %d: entity %016llX %016llX", work->tag, ull(entity.a), ull(entity.b));
    if (!delete_entity(entity)) {
        finish_removal(work, State::Failed, "DELETE_ENTITY could not be called");
        return;
    }
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        for (auto it = g_record.begin(); it != g_record.end(); ++it) {
            if (it->entity == entity) {
                g_record.erase(it);
                break;
            }
        }
    }
    finish_removal(work, State::Done, {});
}

std::vector<PaymentHandle> g_payments;  // in flight

struct PaymentWork {
    PaymentHandle payment;
    ULONGLONG called = 0;
};
using PayWork = std::shared_ptr<PaymentWork>;

void payment_fail(const PayWork& work, const std::string& why) {
    work->payment->error = why;
    work->payment->state.store(State::Failed, std::memory_order_release);
    native::trace_warn("pay %d: %s", work->payment->tag, why.c_str());
    forget(g_payments, work->payment);
}

void payment_again(const PayWork& work, void (*step)(const PayWork&), unsigned after_ms) {
    if (!native::run_in_script([work, step] { step(work); }, after_ms)) payment_fail(work, "the runner has stopped");
}

std::string balances_text(const Balances& b) {
    char text[160];
    std::snprintf(text, sizeof text, "pocket %lld, bank %lld, stash %lld, total %lld", static_cast<long long>(b.pocket),
                  static_cast<long long>(b.bank), static_cast<long long>(b.stash), static_cast<long long>(b.total));
    return text;
}

bool same(const Balances& x, const Balances& y) {
    return x.pocket == y.pocket && x.bank == y.bank && x.stash == y.stash && x.total == y.total;
}

void payment_poll_step(const PayWork& work);

void payment_call_step(const PayWork& work) {
    Payment& payment = *work->payment;
    if (payment.finished()) return;
    const Settings s = current();
    const testing::MoneyPlaces m = g_money;
    const auto before = balances();
    if (!before) {
        payment_fail(work, "the balances could not be read");
        return;
    }
    const Purse purse = player_purse();
    if (!purse.ok) {
        payment_fail(work, purse.error);
        return;
    }
    payment.before = *before;
    native::trace("pay %d: before: %s; the inventory at %llX counts %lld cash", payment.tag,
                  balances_text(*before).c_str(), ull(purse.inventory), static_cast<long long>(purse.cash_items));
    const std::string refusal = payment_refusal(payment.amount, *before, purse.cash_items, s.pocket_cap);
    if (!refusal.empty()) {
        payment_fail(work, refusal);
        return;
    }
    uint32_t none = 0;
    if (!safe_read(m.no_transaction, none)) {
        payment_fail(work, "the \"no transaction\" id cannot be read");
        return;
    }
    uint32_t transaction = none;
    const uint8_t flags = 0;
    const bool take = payment.amount > 0;
    const uint64_t amount = static_cast<uint64_t>(take ? payment.amount : -payment.amount);
    const uint64_t args[6] = {take ? purse.inventory : purse.query,
                              reinterpret_cast<uintptr_t>(&transaction),
                              kCashItem,
                              amount,
                              take ? kReasonUsed : kReasonPickup,
                              take ? 0 : reinterpret_cast<uintptr_t>(&flags)};
    native::trace("pay %d: %s %llu (reason %08X)", payment.tag, take ? "take" : "give", ull(amount),
                  static_cast<unsigned>(args[4]));
    native::sync_trace();
    std::string error;
    if (!native::call_function6(take ? m.take : m.give, args, nullptr, &error)) {
        payment_fail(work, std::string(take ? "take" : "give") + ": " + error);
        return;
    }
    if (transaction == none) {
        payment_fail(work, "the game refused it: no transaction");
        return;
    }
    payment.transaction = transaction;
    payment.accepted = true;
    work->called = GetTickCount64();
    payment.state.store(State::Running, std::memory_order_release);
    native::trace("pay %d: transaction %08X; waiting for the balances to move", payment.tag, transaction);
    payment_again(work, payment_poll_step, s.poll_ms);
}

void payment_poll_step(const PayWork& work) {
    Payment& payment = *work->payment;
    if (payment.finished()) return;
    const Settings s = current();
    const auto now = balances();
    const ULONGLONG waited = GetTickCount64() - work->called;
    if (now) payment.after = *now;
    if (now && !same(*now, payment.before)) {
        payment.waited_ms = static_cast<unsigned>(waited);
        payment.state.store(State::Done, std::memory_order_release);
        native::trace("pay %d: after %u ms: %s", payment.tag, payment.waited_ms, balances_text(*now).c_str());
        forget(g_payments, work->payment);
        return;
    }
    if (waited > s.payment_timeout_ms) {
        payment_fail(work, "transaction " + std::to_string(payment.transaction) + " was made, but no balance moved in " +
                               std::to_string(s.payment_timeout_ms) + " ms");
        return;
    }
    payment_again(work, payment_poll_step, s.poll_ms);
}

}  // namespace

// ---- money -------------------------------------------------------------------------

std::optional<Balances> balances() {
    const testing::MoneyPlaces m = g_money;
    if (!m.pocket || !m.bank || !m.stash || !m.total) return std::nullopt;
    Balances b;
    const uintptr_t getters[4] = {m.pocket, m.bank, m.stash, m.total};
    int64_t* const values[4] = {&b.pocket, &b.bank, &b.stash, &b.total};
    for (int k = 0; k < 4; ++k) {
        uint64_t value = 0;
        std::string error;
        if (!native::call_function(getters[k], 0, 0, 0, 0, &value, &error)) {
            native::trace_warn("money: a balance getter: %s", error.c_str());
            return std::nullopt;
        }
        *values[k] = static_cast<int64_t>(value);
    }
    return b;
}

Purse player_purse() {
    const Settings s = current();
    const testing::MoneyPlaces m = g_money;
    Purse purse;
    if (!m.player_info || !m.entity_of_handle || !m.item_count) {
        purse.error = "the money functions are not bound";
        return purse;
    }
    const uint64_t info = read<uint64_t>(m.player_info);
    if (!info) {
        purse.error = "there is no local player";
        return purse;
    }
    const uint32_t handle = read<uint32_t>(info + s.player_handle);
    if (!handle) {
        purse.error = "the local player has no handle";
        return purse;
    }
    std::string error;
    if (!native::call_function(m.entity_of_handle, handle, 0, 0, 0, &purse.entity, &error)) {
        purse.error = "entity of handle: " + error;
        return purse;
    }
    if (purse.entity < 0x10000) {
        purse.error = "no entity for the player's handle " + std::to_string(handle);
        return purse;
    }
    purse.inventory = purse.entity + s.inventory_part;
    purse.query = read<uint64_t>(purse.inventory + s.inventory_query);
    uint64_t probe = 0;
    if (purse.query < 0x10000 || !safe_read(static_cast<uintptr_t>(purse.query), probe)) {
        purse.error = "the player's inventory has no query";
        return purse;
    }
    uint64_t count = 0;
    if (!native::call_function(m.item_count, purse.inventory, kCashItem, 0, 0, &count, &error)) {
        purse.error = "item count: " + error;
        return purse;
    }
    purse.cash_items = static_cast<int32_t>(count);  // an int32, which the game widens with its sign
    purse.ok = true;
    return purse;
}

std::string payment_refusal(int64_t amount, const Balances& now, int64_t cash_items, int64_t pocket_cap) {
    if (amount == 0) return "an amount of 0 pays nothing";
    if (amount > 0) {
        if (amount >= now.pocket) {
            return "the pocket holds " + std::to_string(now.pocket) +
                   ": a take must leave at least 1 there (the game removes an empty cash item)";
        }
        if (amount >= cash_items) {
            return "the inventory counts " + std::to_string(cash_items) +
                   " cash: the game would take all of it, not the amount";
        }
        return {};
    }
    if (amount < -pocket_cap || now.pocket - amount > pocket_cap) {
        return "the pocket would hold more than " + std::to_string(pocket_cap) + ", the game's own limit";
    }
    return {};
}

PaymentHandle pay(int64_t amount, int tag) {
    auto work = std::make_shared<PaymentWork>();
    work->payment = std::make_shared<Payment>();
    work->payment->tag = tag;
    work->payment->amount = amount;
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        g_payments.push_back(work->payment);
    }
    const testing::MoneyPlaces m = g_money;
    if (!m.pocket || !m.bank || !m.stash || !m.total || !m.player_info || !m.entity_of_handle || !m.item_count ||
        !m.take || !m.give || !m.no_transaction) {
        payment_fail(work, "the money functions are not all bound");
    } else if (amount == 0) {
        payment_fail(work, "an amount of 0 pays nothing");
    } else {
        payment_again(work, payment_call_step, 0);
    }
    return work->payment;
}

uint64_t key_of(std::string_view model) {
    if (model.size() == 18 && model[0] == '0' && (model[1] == 'x' || model[1] == 'X')) {
        uint64_t key = 0;
        const auto [end, error] = std::from_chars(model.data() + 2, model.data() + model.size(), key, 16);
        if (error == std::errc() && end == model.data() + model.size()) return key;
    }
    return native::model_key(model);
}

SpawnHandle spawn_object(std::string_view model, uint64_t key, const Vec3& position, int tag) {
    auto work = std::make_shared<SpawnWork>();
    work->spawn = std::make_shared<Spawn>();
    work->started = GetTickCount64();
    Spawn& spawn = *work->spawn;
    spawn.tag = tag;
    spawn.model = std::string(model);
    spawn.key = key ? key : key_of(model);
    spawn.position = position;
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        g_spawns.push_back(work->spawn);
    }
    if (!g_bound[kCreateObject].ok() || !g_pin || !g_unpin) fail(work, "the prop native or pin/unpin is not bound");
    else again(work, request_step, 0);
    return work->spawn;
}

std::vector<Spawned> spawned() {
    std::lock_guard<std::mutex> lock(g_mutex);
    return g_record;
}

RemovalHandle remove(const Entity& entity, int tag) {
    auto work = std::make_shared<RemovalWork>();
    work->removal = std::make_shared<Removal>();
    work->removal->entity = entity;
    work->tag = tag;
    work->started = GetTickCount64();
    bool known = false;
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        for (const Spawned& entry : g_record) {
            if (entry.entity == entity) {
                work->script_context = entry.script_context;
                known = true;
            }
        }
        g_removals.push_back(work->removal);
    }
    if (!known) finish_removal(work, State::Failed, "not made by this mod");
    else if (!g_bound[kDelete].ok()) finish_removal(work, State::Failed, "DELETE_ENTITY is not bound");
    else if (!native::run_in_script([work] { removal_step(work); })) {
        finish_removal(work, State::Failed, "the runner is not running");
    }
    return work->removal;
}

size_t in_flight() {
    std::lock_guard<std::mutex> lock(g_mutex);
    return g_spawns.size() + g_removals.size() + g_payments.size();
}

void abandon_all(const char* reason) {
    std::vector<SpawnHandle> spawns;
    std::vector<RemovalHandle> removals;
    std::vector<PaymentHandle> payments;
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        spawns.swap(g_spawns);
        removals.swap(g_removals);
        payments.swap(g_payments);
    }
    for (const PaymentHandle& payment : payments) {
        payment->error = reason;
        payment->state.store(State::Failed, std::memory_order_release);
    }
    for (const SpawnHandle& spawn : spawns) {
        spawn->error = reason;
        if (spawn->state.load() == State::Running) spawn->left_pinned = true;
        spawn->state.store(State::Failed, std::memory_order_release);
    }
    for (const RemovalHandle& removal : removals) {
        removal->error = reason;
        removal->state.store(State::Failed, std::memory_order_release);
    }
}

namespace testing {

void set_native(std::string_view name, uintptr_t address) {
    const int k = index_of(name);
    if (k < 0) return;
    g_bound[k] = native::Bound{};
    g_bound[k].spec = native::spec(name);
    g_bound[k].address = address;
}

void set_functions(uintptr_t pin, uintptr_t unpin) {
    g_pin = pin;
    g_unpin = unpin;
}

void set_title(uintptr_t base, size_t size) {
    std::lock_guard<std::mutex> lock(g_mutex);
    g_title_base = base;
    g_title_size = size;
}

void set_block_source(uint64_t (*source)()) { g_block_source = source; }

void set_settings(const Settings& settings) {
    std::lock_guard<std::mutex> lock(g_mutex);
    g_settings = settings;
}

void set_money(const MoneyPlaces& places) { g_money = places; }

void reset() {
    for (auto& b : g_bound) b = native::Bound{};
    g_pin = g_unpin = 0;
    g_money = MoneyPlaces{};
    g_block_source = nullptr;
    g_tls_index = -1;
    std::lock_guard<std::mutex> lock(g_mutex);
    g_settings = Settings{};
    g_title_base = 0;
    g_title_size = 0;
    g_record.clear();
    g_spawns.clear();
    g_removals.clear();
    g_payments.clear();
}

}  // namespace testing

}  // namespace vmod::world
