#include "vmod/native.h"

#include <atomic>
#include <bit>
#include <cstdarg>
#include <cstdio>
#include <cstring>
#include <deque>
#include <mutex>
#include <vector>

#include <windows.h>

#include "vmod/log.h"

namespace vmod::native {

// ---- values ----------------------------------------------------------------

namespace {

uint64_t rotl64(uint64_t x, int r) { return (x << r) | (x >> (64 - r)); }

uint64_t fmix64(uint64_t k) {
    k ^= k >> 33;
    k *= 0xff51afd7ed558ccdull;
    k ^= k >> 33;
    k *= 0xc4ceb9fe1a85ec53ull;
    k ^= k >> 33;
    return k;
}

}  // namespace

void murmur3_x64_128(const void* data, size_t size, uint32_t seed, uint64_t out[2]) {
    const auto* bytes = static_cast<const uint8_t*>(data);
    const size_t blocks = size / 16;
    uint64_t h1 = seed;
    uint64_t h2 = seed;
    const uint64_t c1 = 0x87c37b91114253d5ull;
    const uint64_t c2 = 0x4cf5ad432745937full;

    for (size_t k = 0; k < blocks; ++k) {
        uint64_t k1 = 0;
        uint64_t k2 = 0;
        std::memcpy(&k1, bytes + k * 16, 8);
        std::memcpy(&k2, bytes + k * 16 + 8, 8);
        k1 *= c1;
        k1 = rotl64(k1, 31);
        k1 *= c2;
        h1 ^= k1;
        h1 = rotl64(h1, 27);
        h1 += h2;
        h1 = h1 * 5 + 0x52dce729;
        k2 *= c2;
        k2 = rotl64(k2, 33);
        k2 *= c1;
        h2 ^= k2;
        h2 = rotl64(h2, 31);
        h2 += h1;
        h2 = h2 * 5 + 0x38495ab5;
    }

    const uint8_t* tail = bytes + blocks * 16;
    uint64_t k1 = 0;
    uint64_t k2 = 0;
    const size_t rest = size & 15;
    for (size_t k = rest; k > 8; --k) k2 ^= static_cast<uint64_t>(tail[k - 1]) << (8 * (k - 9));
    if (rest > 8) {
        k2 *= c2;
        k2 = rotl64(k2, 33);
        k2 *= c1;
        h2 ^= k2;
    }
    for (size_t k = rest < 8 ? rest : 8; k > 0; --k) k1 ^= static_cast<uint64_t>(tail[k - 1]) << (8 * (k - 1));
    if (rest > 0) {
        k1 *= c1;
        k1 = rotl64(k1, 31);
        k1 *= c2;
        h1 ^= k1;
    }

    h1 ^= size;
    h2 ^= size;
    h1 += h2;
    h2 += h1;
    h1 = fmix64(h1);
    h2 = fmix64(h2);
    h1 += h2;
    h2 += h1;
    out[0] = h1;
    out[1] = h2;
}

uint64_t model_key(std::string_view name) {
    std::string lowered(name);
    for (char& c : lowered) {
        if (c >= 'A' && c <= 'Z') c = static_cast<char>(c + 32);
    }
    uint64_t halves[2] = {};
    murmur3_x64_128(lowered.data(), lowered.size(), 0, halves);
    return halves[0];
}

namespace {
constexpr float kPi = 3.14159265358979323846f;
}

float radians(float degrees) { return degrees * (kPi / 180.0f); }
float degrees(float radians) { return radians * (180.0f / kPi); }

uint64_t cell_of(float value) { return std::bit_cast<uint32_t>(value); }
float float_of(uint64_t cell) { return std::bit_cast<float>(static_cast<uint32_t>(cell)); }

void pack(const Vec3& v, uint64_t cells[2]) {
    cells[0] = cell_of(v.x) | (cell_of(v.y) << 32);
    cells[1] = cell_of(v.z);
}

Vec3 unpack_vec3(const uint64_t cells[2]) {
    Vec3 v;
    v.x = float_of(cells[0]);
    v.y = float_of(cells[0] >> 32);
    v.z = float_of(cells[1]);
    return v;
}

// ---- the table -------------------------------------------------------------
//
// Ids and addresses are those of docs/research/natives-and-spawning.md
// (section 3.3) for build b99f876b74d4a77f, and so are the first bytes where
// its section 8 gives them. The other first bytes, and the cell counts of the
// entity natives, were read from the handlers' code in the title's image on
// disk (which cells each handler reads, and what it writes back); -1 where
// they were not looked at. A call with another count than the table's is
// refused.

namespace {

const Spec kSpecs[] = {
    {"PLAYER_PED_ID", 0x6471F11FF69D8A77ull, 0x4504480, "56 57 53 48 83 EC 30 83 79 10 00 48 89 CE 78 37", 0, 2},
    {"GET_FRAME_COUNT", 0x030EFF3E882056A7ull, 0x3E85700, "56 48 83 EC 20 83 79 10 00 48 89 CE 78 14 E8 DD", 0, 1},
    {"GET_ID_OF_THIS_THREAD", 0x9410969FAAADA3CBull, 0x4468FF0, "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 2B 48", 0,
     1},
    // model, position (2), flag, flag, unread, flag, flag, u32, cancel token, type token -> task
    {"VI_CREATE_OBJECT_ASYNC", 0xB5D931480F975EE7ull, 0x4C129C0, "41 56 56 57 55 53 48 83 EC 60 83 79 10 00 48 89", 11,
     1},
    {"VI_CREATE_VEHICLE_ASYNC", 0xE964952958DEF7B3ull, 0x4A80260, "56 57 48 81 EC 88 00 00 00 83 79 10 00 48 89 CE",
     14, 1},
    // entity (2), flag -> vector (2)
    {"GET_ENTITY_COORDS", 0x6C660BB25792A0F9ull, 0x3C09D00, "56 57 53 48 83 EC 40 83 79 10 00 48 89 CE 78 4F", 3, 2},
    // entity (2) -> float
    {"GET_ENTITY_HEADING", 0x91D0AAF83DCF226Aull, 0x3C09ED0, "56 48 83 EC 30 83 79 10 00 48 89 CE 78 5F", 2, 1},
    // entity (2), position (2), four flags, a float -> nothing
    {"SET_ENTITY_COORDS", 0xF9F5FD94F97BC258ull, 0x3C13760, "56 57 48 83 EC 68 83 79 10 00 48 89 CF 78 73", 9, 0},
    // the address of an entity's two cells -> nothing
    {"DELETE_ENTITY", 0x42E65B68B32C7387ull, 0x3C06FF0, "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 28", 1, 0},
    // entity (2), heading in radians -> nothing (read from the handler: the float is taken at cell 2)
    {"SET_ENTITY_HEADING", 0xBA3B9AE430D463F9ull, 0x3C13B80, "56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 37", 3, 0},
    // Run 17 (F-0040), each read from the handler's bytes with the probe:
    // position (2), float* ground z, vector* normal -> bool. The worker
    // refuses only NaN or infinity and writes the z even when nothing is hit.
    {"GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD", 0x9CE61954D5D63565ull, 0x3E85910,
     "56 48 83 EC 30 83 79 10 00 48 89 CE 78 2D", 4, 1},
    // entity (2), flag (cell 2 != 0) -> nothing
    {"FREEZE_ENTITY_POSITION", 0x294E68AB82610485ull, 0x3C08A00, "56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 39", 3,
     0},
    // entity (2) -> int (sign-extended)
    {"GET_ENTITY_HEALTH", 0x158C3F087DC97878ull, 0x3C09F50, "56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 3B", 2, 1},
    // position (2), float* height -> bool
    {"GET_WATER_HEIGHT", 0xD77EC09603574DC0ull, 0x4A879A0, "56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 40", 3, 1},
    // entity (2) -> bool
    {"HAS_COLLISION_LOADED_AROUND_ENTITY", 0xAD4630A3414E9FF6ull, 0x3C0CE60,
     "56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 3C", 2, 1},
    // position (2) -> nothing
    {"REQUEST_COLLISION_AT_COORD", 0x9D5FCC36F5C8DF0Eull, 0x4469E80, "56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 32", 2,
     0},
    // ---- for the door lab (WorldLab: look, fan, ent, hide). Ids, addresses and
    // cell counts are the public database's (ScriptHook VI, CC BY 4.0; ViceHook,
    // MIT) and UNVERIFIED: nobody has read these handlers' bytes yet, so there
    // are no first bytes. `bind` still checks the prologue and the id in the
    // handler, and a call with another count than these is refused.
    // entity (2) -> model key (the full 8-byte cell)
    {"GET_ENTITY_MODEL", 0x6DEF2C9A2589560Cull, 0x3C0A460, nullptr, 2, 1},
    // entity (2) -> bool
    {"DOES_ENTITY_EXIST", 0xD1F0E9882BD42914ull, 0x3C07510, nullptr, 2, 1},
    // entity (2) -> type (listed as a hash)
    {"GET_ENTITY_TYPE", 0x5B994B1F68096953ull, 0x3C0A9E0, nullptr, 2, 1},
    {"IS_ENTITY_AN_OBJECT", 0x5C8A0210F5D85AB9ull, 0x3C0D940, nullptr, 2, 1},
    {"IS_ENTITY_STATIC", 0x5F09479E79B97520ull, 0x3C0E4C0, nullptr, 2, 1},
    {"IS_ENTITY_VISIBLE", 0x805BFB3500369134ull, 0x3C0E7D0, nullptr, 2, 1},
    {"GET_ENTITY_COLLISION_DISABLED", 0xF0BA562555D0522Cull, 0x3C09CA0, nullptr, 2, 1},
    // entity (2), rotation order -> vector (2)
    {"GET_ENTITY_ROTATION", 0x3CD34B701F635079ull, 0x3C0A7B0, nullptr, 3, 2},
    // model key, vector* min, vector* max -> nothing
    {"GET_MODEL_DIMENSIONS", 0x2FAB58182347222Aull, 0x3E867B0, nullptr, 3, 0},
    // entity (2), toggle, two more flags -> nothing
    {"SET_ENTITY_COLLISION", 0xF6BAC47309907DF6ull, 0x3C134D0, nullptr, 5, 0},
    // entity (2), toggle -> nothing
    {"SET_ENTITY_VISIBLE", 0x37B27ED0E86B4B03ull, 0x3C14F80, nullptr, 3, 0},
    // entity (2), alpha, flag -> nothing
    {"SET_ENTITY_ALPHA", 0xE2618458F20896D4ull, 0x3C12E30, nullptr, 4, 0},
    // entity (2), toggle -> nothing
    {"SET_ENTITY_DYNAMIC", 0x09931CBB0403BB8Cull, 0x3C138E0, nullptr, 3, 0},
    // position (2), radius, model key, flag, flag -> nothing
    {"CREATE_MODEL_HIDE", 0x04C3BBD9F967B74Cull, 0x3C06BC0, nullptr, 6, 0},
    // position (2), radius, model key, flag -> nothing
    {"CREATE_MODEL_HIDE_EXCLUDING_SCRIPT_OBJECTS", 0x65554E822EC9F6F5ull, 0x3C06B50, nullptr, 5, 0},
    {"REMOVE_MODEL_HIDE", 0x8909DEC5C0C7567Aull, 0x3C11140, nullptr, 5, 0},
    // position (2), radius, model key, model key, flag -> nothing
    {"CREATE_MODEL_SWAP", 0xDF490A53EF4DDE7Cull, 0x3C06C30, nullptr, 6, 0},
    // nothing -> vector (2)
    {"GET_GAMEPLAY_CAM_COORD", 0xF467A691A6ACDFDFull, 0x3CD1E40, nullptr, 0, 2},
    // rotation order -> vector (2)
    {"GET_GAMEPLAY_CAM_ROT", 0xA7D6A859FDAD2D4Aull, 0x3CD1FC0, nullptr, 1, 2},
    // from (2), to (2), flags, entity to ignore (2), options -> handle
    {"START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE", 0x5CE1AA79C886F927ull, 0x4462E00, nullptr, 8, 1},
    {"START_SHAPE_TEST_LOS_PROBE", 0xC22B06F181160A27ull, 0x44631E0, nullptr, 8, 1},
    // handle, int* hit, vector* end, vector* normal, entity* hit, flag -> status
    {"GET_SHAPE_TEST_RESULT", 0xAEF704E212175383ull, 0x445F390, nullptr, 6, 1},
    // door hash -> bool (no door setter is known)
    {"IS_DOOR_CLOSED", 0xEEBA5EB63ACE1175ull, 0x3CD3FE0, nullptr, 1, 1},
    {"DOOR_SYSTEM_GET_IS_PHYSICS_LOADED", 0x03F702CB2068322Bull, 0x3CD02B0, nullptr, 1, 1},
    {"SET_ENTITY_AS_MISSION_ENTITY", 0xF7D1A79123E63D77ull, 0x3C12F00, nullptr, -1, -1},
    {nullptr, 0, 0, nullptr, 0, 0},
};

std::string hex_bytes(const uint8_t* bytes, size_t count) {
    std::string out;
    char part[4];
    for (size_t k = 0; k < count; ++k) {
        std::snprintf(part, sizeof part, k ? " %02X" : "%02X", bytes[k]);
        out += part;
    }
    return out;
}

std::string format(const char* text, ...) {
    char buffer[512];
    va_list args;
    va_start(args, text);
    std::vsnprintf(buffer, sizeof buffer, text, args);
    va_end(args);
    return buffer;
}

bool pattern_at(uintptr_t address, const char* expected, std::string& error) {
    const auto pattern = parse_pattern(expected);
    if (!pattern) {
        error = "the expected bytes cannot be read as a pattern";
        return false;
    }
    std::vector<uint8_t> there(pattern->bytes.size());
    if (!safe_read(address, there.data(), there.size())) {
        error = "the memory there cannot be read";
        return false;
    }
    for (size_t k = 0; k < there.size(); ++k) {
        if (pattern->mask[k] && there[k] != pattern->bytes[k]) {
            error = "the bytes there are " + hex_bytes(there.data(), there.size()) + ", expected " + expected;
            return false;
        }
    }
    return true;
}

/// `mov r64, imm64` (REX.W, B8+r) within `window` bytes of `at`: its immediate.
bool id_near(uintptr_t at, size_t window, uint64_t& id) {
    uint8_t bytes[32] = {};
    if (window + 10 > sizeof bytes) window = sizeof bytes - 10;
    if (!safe_read(at, bytes, window + 10)) return false;
    for (size_t k = 0; k < window; ++k) {
        if ((bytes[k] == 0x48 || bytes[k] == 0x49) && bytes[k + 1] >= 0xB8 && bytes[k + 1] <= 0xBF) {
            std::memcpy(&id, bytes + k + 2, 8);
            return true;
        }
    }
    return false;
}

}  // namespace

const Spec* specs() { return kSpecs; }

const Spec* spec(std::string_view name) {
    for (const Spec* s = kSpecs; s->name; ++s) {
        if (name == s->name) return s;
    }
    return nullptr;
}

Shape read_shape(uintptr_t address) {
    Shape shape;
    uint8_t b[0x70] = {};
    if (!safe_read(address, b, sizeof b)) {
        shape.error = "the function cannot be read";
        return shape;
    }
    if (b[0] == 0xE9 || b[0] == 0xEB || b[0] == 0xE8 || (b[0] == 0xFF && b[1] == 0x25)) {
        shape.error = "the function starts with a jump: something has hooked it";
        return shape;
    }

    // Pushes and one `sub rsp, N`: whole instructions, none of them relative.
    size_t at = 0;
    size_t steal = 0;
    while (at < 0x30) {
        size_t length = 0;
        if (b[at] >= 0x50 && b[at] <= 0x57) length = 1;                                        // push r64
        else if (b[at] == 0x41 && b[at + 1] >= 0x50 && b[at + 1] <= 0x57) length = 2;          // push r8..r15
        else if (b[at] == 0x48 && b[at + 1] == 0x83 && b[at + 2] == 0xEC) length = 4;          // sub rsp, imm8
        else if (b[at] == 0x48 && b[at + 1] == 0x81 && b[at + 2] == 0xEC) length = 7;          // sub rsp, imm32
        if (length == 0) break;
        at += length;
        if (steal == 0 && at >= 5) steal = at;
    }
    const uint8_t cmp[4] = {0x83, 0x79, 0x10, 0x00};  // cmp dword ptr [rcx+10h], 0
    if (at == 0 || std::memcmp(b + at, cmp, sizeof cmp) != 0) {
        shape.error = "the function does not begin like a native handler (" + hex_bytes(b, 16) + ")";
        return shape;
    }
    shape.cmp_at = at;
    at += sizeof cmp;
    if (steal == 0) steal = at;  // a short prologue: the compare goes along, the jump after it never

    // A `js` soon after, into the block that loads the handler's id. A byte
    // that only looks like one leads nowhere an id is, and is passed over.
    bool found = false;
    for (size_t k = at; k < at + 16 && !found; ++k) {
        uintptr_t target = 0;
        if (b[k] == 0x78) {
            target = address + k + 2 + static_cast<intptr_t>(static_cast<int8_t>(b[k + 1]));
        } else if (b[k] == 0x0F && b[k + 1] == 0x88) {
            int32_t rel = 0;
            std::memcpy(&rel, b + k + 2, 4);
            target = address + k + 6 + static_cast<intptr_t>(rel);
        } else {
            continue;
        }
        found = id_near(target, 14, shape.id);
    }
    if (!found) {
        shape.error = "no block that loads an id follows the handler's first compare";
        return shape;
    }
    shape.steal = steal;
    shape.ok = true;
    return shape;
}

Bound bind(const Title& title, const Spec& spec) {
    Bound bound;
    bound.spec = &spec;
    if (spec.rva == 0 || spec.rva >= title.size) {
        bound.error = "its rva is outside the title";
        return bound;
    }
    const uintptr_t address = title.base + spec.rva;
    if (spec.first_bytes && !pattern_at(address, spec.first_bytes, bound.error)) return bound;
    const Shape shape = read_shape(address);
    if (!shape.ok) {
        bound.error = shape.error;
        return bound;
    }
    if (shape.id != spec.id) {
        bound.error = format("the handler there carries id 0x%016llX, not 0x%016llX",
                             static_cast<unsigned long long>(shape.id), static_cast<unsigned long long>(spec.id));
        return bound;
    }
    bound.address = address;
    bound.steal = shape.steal;
    return bound;
}

Resolved bind_function(const Title& title, const FunctionSpec& spec) {
    Resolved out;
    if (spec.rva == 0 || spec.rva >= title.size) {
        out.error = "its rva is outside the title";
        return out;
    }
    const uintptr_t address = title.base + spec.rva;
    if (!spec.first_bytes) {
        out.error = "no bytes to know it by";
        return out;
    }
    if (!pattern_at(address, spec.first_bytes, out.error)) return out;
    out.address = address;
    return out;
}

// ---- calling ---------------------------------------------------------------

namespace {

// The threads that are in a script context right now. No thread-local
// storage: this code lives in DLLs that are loaded and unloaded while the
// game runs.
constexpr int kScriptSlots = 16;
std::atomic<uint32_t> g_script_threads[kScriptSlots];

std::atomic<unsigned> g_faults{0};

struct Invocation {
    uintptr_t target = 0;
    Context* context = nullptr;
    uint64_t a = 0, b = 0, c = 0, d = 0, e = 0, f = 0;
    uint64_t result = 0;
    uint32_t fault = 0;
    uintptr_t fault_at = 0;
};

void invoke_native(Invocation* call) { reinterpret_cast<Handler>(call->target)(call->context); }

void invoke_function(Invocation* call) {
    using Function = uint64_t (*)(uint64_t, uint64_t, uint64_t, uint64_t);
    call->result = reinterpret_cast<Function>(call->target)(call->a, call->b, call->c, call->d);
}

void invoke_function6(Invocation* call) {
    using Function = uint64_t (*)(uint64_t, uint64_t, uint64_t, uint64_t, uint64_t, uint64_t);
    call->result = reinterpret_cast<Function>(call->target)(call->a, call->b, call->c, call->d, call->e, call->f);
}

#if defined(_MSC_VER)
/// Only what a wrong address or a wrong argument causes is caught; anything
/// else (a C++ exception of the game's, a breakpoint) is somebody else's.
int fault_filter(EXCEPTION_POINTERS* info, Invocation* call) {
    switch (info->ExceptionRecord->ExceptionCode) {
        case EXCEPTION_ACCESS_VIOLATION:
        case EXCEPTION_IN_PAGE_ERROR:
        case EXCEPTION_ILLEGAL_INSTRUCTION:
        case EXCEPTION_PRIV_INSTRUCTION:
        case EXCEPTION_INT_DIVIDE_BY_ZERO:
        case EXCEPTION_DATATYPE_MISALIGNMENT:
        case EXCEPTION_ARRAY_BOUNDS_EXCEEDED:
            call->fault = info->ExceptionRecord->ExceptionCode;
            call->fault_at = reinterpret_cast<uintptr_t>(info->ExceptionRecord->ExceptionAddress);
            return EXCEPTION_EXECUTE_HANDLER;
        default:
            return EXCEPTION_CONTINUE_SEARCH;
    }
}

bool guarded(void (*invoke)(Invocation*), Invocation* call) {
    __try {
        invoke(call);
        return true;
    } __except (fault_filter(GetExceptionInformation(), call)) {
        return false;
    }
}
#else
bool guarded(void (*invoke)(Invocation*), Invocation* call) {
    invoke(call);
    return true;
}
#endif

bool may_call(std::string* error) {
    if (!in_script()) {
        if (error) *error = "not in a script context: natives are called from a job of the runner";
        return false;
    }
    if (g_faults.load(std::memory_order_relaxed) != 0) {
        if (error) *error = "a call faulted earlier: nothing more is called until the mod is loaded again";
        return false;
    }
    return true;
}

void fault_text(const Invocation& call, std::string* error) {
    g_faults.fetch_add(1, std::memory_order_relaxed);
    if (error) {
        *error = format("the call faulted: exception 0x%08X at 0x%llX", call.fault,
                        static_cast<unsigned long long>(call.fault_at));
    }
}

}  // namespace

bool in_script() {
    const uint32_t self = GetCurrentThreadId();
    for (const auto& slot : g_script_threads) {
        if (slot.load(std::memory_order_relaxed) == self) return true;
    }
    return false;
}

ScriptScope::ScriptScope() {
    if (in_script()) return;  // already inside one: the outer scope ends it
    const uint32_t self = GetCurrentThreadId();
    for (int k = 0; k < kScriptSlots; ++k) {
        uint32_t expected = 0;
        if (g_script_threads[k].compare_exchange_strong(expected, self)) {
            slot_ = k;
            return;
        }
    }
}

ScriptScope::~ScriptScope() {
    if (slot_ >= 0) g_script_threads[slot_].store(0, std::memory_order_release);
}

bool can_catch_faults() {
#if defined(_MSC_VER)
    return true;
#else
    return false;
#endif
}

unsigned faults() { return g_faults.load(std::memory_order_relaxed); }

bool call(uintptr_t handler, const uint64_t* args, int argc, uint64_t* ret, int retc, std::string* error) {
    if (!may_call(error)) return false;
    if (handler == 0 || argc < 0 || argc > kMaxArgs || retc < 0 || retc > kMaxRets) {
        if (error) *error = "bad address or cell count";
        return false;
    }
    // Room past what was asked for: a handler that reads or writes a cell
    // more than expected finds zeros, not the stack.
    uint64_t cells_in[kMaxArgs + 4] = {};
    uint64_t cells_out[kMaxRets + 4] = {};
    if (argc) std::memcpy(cells_in, args, static_cast<size_t>(argc) * sizeof(uint64_t));
    Context context{cells_in, cells_out, argc, retc};
    Invocation invocation;
    invocation.target = handler;
    invocation.context = &context;
    if (!guarded(invoke_native, &invocation)) {
        fault_text(invocation, error);
        return false;
    }
    if (ret && retc) std::memcpy(ret, cells_out, static_cast<size_t>(retc) * sizeof(uint64_t));
    return true;
}

bool call_function(uintptr_t function, uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t* result,
                   std::string* error) {
    if (!may_call(error)) return false;
    if (function == 0) {
        if (error) *error = "bad address";
        return false;
    }
    Invocation invocation;
    invocation.target = function;
    invocation.a = a;
    invocation.b = b;
    invocation.c = c;
    invocation.d = d;
    if (!guarded(invoke_function, &invocation)) {
        fault_text(invocation, error);
        return false;
    }
    if (result) *result = invocation.result;
    return true;
}

bool call_function6(uintptr_t function, const uint64_t (&args)[6], uint64_t* result, std::string* error) {
    if (!may_call(error)) return false;
    if (function == 0) {
        if (error) *error = "bad address";
        return false;
    }
    Invocation invocation;
    invocation.target = function;
    invocation.a = args[0];
    invocation.b = args[1];
    invocation.c = args[2];
    invocation.d = args[3];
    invocation.e = args[4];
    invocation.f = args[5];
    if (!guarded(invoke_function6, &invocation)) {
        fault_text(invocation, error);
        return false;
    }
    if (result) *result = invocation.result;
    return true;
}

namespace {

std::string cells_text(const uint64_t* cells, int count) {
    std::string out = "[";
    char part[24];
    for (int k = 0; k < count; ++k) {
        std::snprintf(part, sizeof part, k ? " %llX" : "%llX", static_cast<unsigned long long>(cells[k]));
        out += part;
    }
    out += "]";
    return out;
}

}  // namespace

Call::Call(const Bound& native) : native_(native) {
    if (native.spec && native.spec->retc > 0) retc_ = native.spec->retc;
}

Call& Call::u64(uint64_t value) {
    if (argc_ < kMaxArgs) args_[argc_++] = value;
    else overflow_ = true;
    return *this;
}

Call& Call::i32(int32_t value) { return u64(static_cast<uint32_t>(value)); }
Call& Call::f32(float value) { return u64(cell_of(value)); }
Call& Call::flag(bool value) { return u64(value ? 1 : 0); }

Call& Call::vec3(const Vec3& value) {
    uint64_t cells[2] = {};
    pack(value, cells);
    return u64(cells[0]).u64(cells[1]);
}

Call& Call::entity(const Entity& value) { return u64(value.a).u64(value.b); }

Call& Call::pad_to(int count) {
    while (argc_ < count && !overflow_) u64(0);
    return *this;
}

Call& Call::rets(int count) {
    retc_ = count;
    return *this;
}

Call& Call::quiet() {
    quiet_ = true;
    return *this;
}

bool Call::run() {
    const char* name = native_.spec ? native_.spec->name : "?";
    if (!native_.ok()) {
        error_ = std::string(name) + " is not bound: " + native_.error;
    } else if (overflow_ || retc_ < 0 || retc_ > kMaxRets) {
        error_ = std::string(name) + ": too many cells";
    } else if (native_.spec && native_.spec->argc >= 0 && argc_ != native_.spec->argc) {
        error_ = format("%s takes %d cells, not %d", name, native_.spec->argc, argc_);
    }
    if (!error_.empty()) {
        trace_warn("%s", error_.c_str());
        return false;
    }
    if (!quiet_) {
        trace("call %s argc=%d retc=%d args=%s", name, argc_, retc_, cells_text(args_, argc_).c_str());
        sync_trace();
    }
    std::string why;
    if (!call(native_.address, args_, argc_, rets_, retc_, &why)) {
        error_ = std::string(name) + ": " + why;
        trace_warn("%s", error_.c_str());
        sync_trace();
        return false;
    }
    if (!quiet_) trace("  %s -> %s", name, cells_text(rets_, retc_).c_str());
    return true;
}

uint64_t Call::ret(int index) const { return index >= 0 && index < kMaxRets ? rets_[index] : 0; }
float Call::ret_f32(int index) const { return float_of(ret(index)); }

Vec3 Call::ret_vec3(int index) const {
    const uint64_t cells[2] = {ret(index), ret(index + 1)};
    return unpack_vec3(cells);
}

Entity Call::ret_entity(int index) const { return Entity{ret(index), ret(index + 1)}; }

// ---- the trace -------------------------------------------------------------

namespace {

constexpr uint32_t kLines = 2048;
constexpr size_t kLineSize = 480;

struct Line {
    std::atomic<uint32_t> ready{0};  // the line's number + 1 once its text is whole
    bool warning = false;
    char text[kLineSize];
};

Line g_lines[kLines];
std::atomic<uint32_t> g_traced{0};   // lines begun
std::atomic<uint32_t> g_flushed{0};  // lines written to the log
std::mutex g_flush_mutex;
std::atomic<HANDLE> g_wake_event{nullptr};     // "a line wants writing now"
std::atomic<HANDLE> g_flushed_event{nullptr};  // "lines were written"

void trace_line(bool warning, const char* format_text, va_list args) {
    const uint32_t number = g_traced.fetch_add(1, std::memory_order_relaxed);
    Line& line = g_lines[number % kLines];
    line.ready.store(0, std::memory_order_relaxed);
    line.warning = warning;
    std::vsnprintf(line.text, sizeof line.text, format_text, args);
    line.ready.store(number + 1, std::memory_order_release);
}

}  // namespace

void open_trace() {
    if (!g_wake_event.load()) g_wake_event = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    if (!g_flushed_event.load()) g_flushed_event = CreateEventW(nullptr, TRUE, FALSE, nullptr);
}

void close_trace() {
    if (HANDLE wake = g_wake_event.exchange(nullptr)) CloseHandle(wake);
    if (HANDLE flushed = g_flushed_event.exchange(nullptr)) CloseHandle(flushed);
}

void trace(const char* format_text, ...) {
    va_list args;
    va_start(args, format_text);
    trace_line(false, format_text, args);
    va_end(args);
}

void trace_warn(const char* format_text, ...) {
    va_list args;
    va_start(args, format_text);
    trace_line(true, format_text, args);
    va_end(args);
}

size_t flush_trace() {
    std::lock_guard<std::mutex> lock(g_flush_mutex);
    const uint32_t traced = g_traced.load(std::memory_order_relaxed);
    uint32_t done = g_flushed.load(std::memory_order_relaxed);
    size_t written = 0;
    if (traced - done > kLines) {
        VWARN("trace: %u line(s) were overwritten before they could be written down", traced - done - kLines);
        done = traced - kLines;
    }
    for (; done != traced; ++done) {
        const Line& line = g_lines[done % kLines];
        // A line that is still being written is written on the next turn.
        if (line.ready.load(std::memory_order_acquire) != done + 1) break;
        vmod::log::write(line.warning ? "warn" : "info", "%s", line.text);
        ++written;
    }
    g_flushed.store(done, std::memory_order_release);
    if (HANDLE flushed = g_flushed_event.load()) SetEvent(flushed);
    return written;
}

bool sync_trace(unsigned timeout_ms) {
    const uint32_t target = g_traced.load(std::memory_order_relaxed);
    const HANDLE wake = g_wake_event.load();
    const HANDLE flushed = g_flushed_event.load();
    auto reached = [&] { return static_cast<int32_t>(g_flushed.load(std::memory_order_acquire) - target) >= 0; };
    if (reached()) return true;
    if (!wake || !flushed) return false;
    const ULONGLONG deadline = GetTickCount64() + timeout_ms;
    for (;;) {
        ResetEvent(flushed);
        if (reached()) return true;
        SetEvent(wake);
        const ULONGLONG now = GetTickCount64();
        if (now >= deadline) return false;
        WaitForSingleObject(flushed, static_cast<DWORD>(deadline - now));
    }
}

bool wait_trace(void* stop_event, unsigned timeout_ms) {
    const HANDLE wake = g_wake_event.load();
    if (!wake) return WaitForSingleObject(stop_event, timeout_ms) == WAIT_TIMEOUT;
    const HANDLE handles[2] = {stop_event, wake};
    return WaitForMultipleObjects(2, handles, FALSE, timeout_ms) != WAIT_OBJECT_0;
}

// ---- the runner ------------------------------------------------------------

namespace {

struct Queued {
    ULONGLONG due = 0;
    Job job;
};

constexpr ULONGLONG kNever = ~0ull;
constexpr int kThreadSlots = 32;

std::mutex g_queue_mutex;
std::deque<Queued> g_queue;
std::atomic<size_t> g_queued{0};
std::atomic<ULONGLONG> g_next_due{kNever};
std::atomic<uint32_t> g_owner{0};  // the thread that runs a job right now
std::atomic<bool> g_accepting{false};
std::atomic<bool> g_started{false};

std::atomic<uint64_t> g_calls{0};
std::atomic<uint64_t> g_id_calls{0};
std::atomic<uint64_t> g_jobs{0};
std::atomic<uint64_t> g_busy{0};
std::atomic<uint32_t> g_seen_threads[kThreadSlots];

void note_thread(uint32_t self) {
    for (auto& slot : g_seen_threads) {
        uint32_t seen = slot.load(std::memory_order_relaxed);
        if (seen == self) return;
        if (seen == 0 && slot.compare_exchange_strong(seen, self)) return;
        if (seen == self) return;
    }
}

/// The earliest moment any queued job is due. Under the queue's lock.
void set_next_due() {
    ULONGLONG next = kNever;
    for (const Queued& entry : g_queue) next = entry.due < next ? entry.due : next;
    g_next_due.store(next, std::memory_order_release);
}

/// Runs at the first instruction of the hooked native, on the script's
/// thread, with that call's context in RCX. Most calls leave after three
/// loads; nothing here blocks on anything but the queue's short lock.
void on_runner_call(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) {
    g_calls.fetch_add(1, std::memory_order_relaxed);
    const auto* context = reinterpret_cast<const Context*>(rcx);
    if (!context || context->argc < 0) {
        g_id_calls.fetch_add(1, std::memory_order_relaxed);
        return;
    }
    const uint32_t self = GetCurrentThreadId();
    note_thread(self);
    if (g_queued.load(std::memory_order_acquire) == 0 || !g_accepting.load(std::memory_order_relaxed)) return;
    const ULONGLONG now = GetTickCount64();
    if (now < g_next_due.load(std::memory_order_acquire)) return;

    // One job at a time, on one thread. A job that calls the hooked native
    // comes through here again and finds itself the owner.
    uint32_t nobody = 0;
    if (!g_owner.compare_exchange_strong(nobody, self)) {
        g_busy.fetch_add(1, std::memory_order_relaxed);
        return;
    }
    Job job;
    {
        std::lock_guard<std::mutex> lock(g_queue_mutex);
        if (g_accepting.load(std::memory_order_relaxed)) {
            for (auto it = g_queue.begin(); it != g_queue.end(); ++it) {
                if (it->due > now) continue;
                job = std::move(it->job);
                g_queue.erase(it);
                g_queued.store(g_queue.size(), std::memory_order_release);
                break;
            }
            set_next_due();
        }
    }
    if (job) {
        ScriptScope scope;
        try {
            job();
        } catch (...) {
            trace_warn("runner: a job threw an exception; it was dropped");
        }
        g_jobs.fetch_add(1, std::memory_order_relaxed);
    }
    g_owner.store(0, std::memory_order_release);
}

}  // namespace

HookResult start_runner(uintptr_t handler, size_t steal) {
    HookResult result;
    if (g_started.load()) {
        result.error = "the runner is started already";
        return result;
    }
    for (auto& slot : g_seen_threads) slot.store(0);
    g_accepting = true;
    result = hook_entry_args(handler, steal, on_runner_call);
    if (!result.ok) {
        g_accepting = false;
        return result;
    }
    g_started = true;
    return result;
}

bool runner_started() { return g_started.load(); }

bool run_in_script(Job job, unsigned after_ms) {
    if (!job || !g_accepting.load()) return false;
    std::lock_guard<std::mutex> lock(g_queue_mutex);
    if (!g_accepting.load()) return false;
    g_queue.push_back(Queued{GetTickCount64() + after_ms, std::move(job)});
    set_next_due();
    g_queued.store(g_queue.size(), std::memory_order_release);
    return true;
}

size_t stop_runner(unsigned timeout_ms) {
    g_accepting = false;
    const ULONGLONG deadline = GetTickCount64() + timeout_ms;
    while (g_owner.load() != 0 && g_owner.load() != GetCurrentThreadId() && GetTickCount64() < deadline) Sleep(1);
    std::deque<Queued> dropped;
    {
        std::lock_guard<std::mutex> lock(g_queue_mutex);
        dropped.swap(g_queue);
        g_queued.store(0, std::memory_order_release);
        g_next_due.store(kNever, std::memory_order_release);
    }
    g_started = false;
    return dropped.size();  // the jobs themselves end here, on the caller's thread
}

RunnerStats runner_stats() {
    RunnerStats stats;
    stats.calls = g_calls.load(std::memory_order_relaxed);
    stats.id_calls = g_id_calls.load(std::memory_order_relaxed);
    stats.jobs = g_jobs.load(std::memory_order_relaxed);
    stats.busy = g_busy.load(std::memory_order_relaxed);
    for (const auto& slot : g_seen_threads) {
        if (slot.load(std::memory_order_relaxed) != 0) ++stats.threads;
    }
    stats.queued = g_queued.load(std::memory_order_relaxed);
    return stats;
}

}  // namespace vmod::native
