// The game's script commands ("natives"): finding them, calling them, and
// running a mod's code where they may be called.
//
// In this title a native is a function `void handler(Context*)`. The script
// passes its arguments as 8-byte cells and gets its results back the same way.
// Nothing in the title maps names to handlers; what identifies a handler is a
// 64-bit id that its own code carries as an immediate: the handler starts with
// pushes and `sub rsp, N`, then `cmp dword ptr [rcx+10h], 0` and a `js` into a
// block that loads the id (a negative argument count asks a handler for its
// id). The addresses below are those of one build; each is checked against
// the id found there before it is used (docs/research/natives-and-spawning.md).
//
// Natives may only be called while a game script is running on the calling
// thread. The game runs its scripts on several worker threads, so there is no
// "script thread" to borrow: a mod's code has to run inside a native handler's
// call, on whatever thread that call arrives. The runner below does that. It
// hooks the first instruction of one native that scripts call all the time
// and runs queued jobs there, one at a time.
//
//   vmod::native::start_runner(bound.address, bound.steal);
//   vmod::native::run_in_script([] { /* call natives here */ });
//   ...
//   vmod::native::stop_runner(2000);   // then vmod::unhook_all()
//
// Not to be confused with `vmod::NativeContext` in call.h, which has the
// layout of earlier titles and is wrong for this one.
#pragma once

#include <cstddef>
#include <cstdint>
#include <functional>
#include <string>
#include <string_view>

#include "vmod/hook.h"
#include "vmod/title.h"

namespace vmod::native {

/// The build the table below belongs to (the 16 hex digits in the name of the
/// title's module).
inline constexpr const char* kBuild = "b99f876b74d4a77f";

// ---- values ----------------------------------------------------------------

/// What a handler is called with: the script's cells in, the cells out.
struct Context {
    uint64_t* args;  // +0x00
    uint64_t* ret;   // +0x08
    int32_t argc;    // +0x10  negative: "write your id into args[0]", not a call
    int32_t retc;    // +0x14
};
static_assert(sizeof(Context) == 24, "the title's handlers expect 24 bytes");

using Handler = void (*)(Context*);

/// Cells a call may pass and receive. The buffers handed to a handler always
/// have this much room, whatever the counts say.
inline constexpr int kMaxArgs = 16;
inline constexpr int kMaxRets = 16;

struct Vec3 {
    float x = 0.0f;
    float y = 0.0f;
    float z = 0.0f;
};

/// A reference to something in the world (a ped, a vehicle, a prop). Scripts
/// pass it as two cells; what the 16 bytes mean is the game's business.
struct Entity {
    uint64_t a = 0;
    uint64_t b = 0;
    bool valid() const { return a != 0 || b != 0; }
    bool operator==(const Entity& other) const { return a == other.a && b == other.b; }
};

/// A model's key: the first half of MurmurHash3 x64_128 (seed 0) of the
/// name in lower case.
uint64_t model_key(std::string_view name);

/// Both halves of MurmurHash3 x64_128 of the bytes as they are.
void murmur3_x64_128(const void* data, size_t size, uint32_t seed, uint64_t out[2]);

/// The game's angles are radians.
float radians(float degrees);
float degrees(float radians);

/// A 32-bit float as a cell (its bits in the low half), and back.
uint64_t cell_of(float value);
float float_of(uint64_t cell);

/// A vector is two cells: x in the low half of the first and y in its high
/// half, z in the low half of the second.
void pack(const Vec3& v, uint64_t cells[2]);
Vec3 unpack_vec3(const uint64_t cells[2]);

// ---- the table -------------------------------------------------------------

struct Spec {
    const char* name;
    uint64_t id;
    uintptr_t rva;
    /// The bytes the handler starts with in this build, where they are known
    /// (pattern syntax); nullptr where only the shape can be checked.
    const char* first_bytes;
    /// Cells in and out as far as they are known; -1 where they are not.
    int8_t argc;
    int8_t retc;
};

/// The natives of build `kBuild` that a mod needs. Ends with a nullptr name.
const Spec* specs();
/// One of them by name, or nullptr.
const Spec* spec(std::string_view name);

/// What the first bytes of a handler say about it.
struct Shape {
    bool ok = false;
    /// Offset of `cmp dword ptr [rcx+10h], 0`: pushes and `sub rsp` before it.
    size_t cmp_at = 0;
    /// Whole instructions at the start, at least 5 bytes, none of them
    /// relative: what an entry hook may take.
    size_t steal = 0;
    /// The id the handler loads in its "tell me your id" block.
    uint64_t id = 0;
    std::string error;
};

/// Reads the shape of the function at `address`. Fails, with the reason, on
/// anything that is not a native handler (or that something has hooked).
Shape read_shape(uintptr_t address);

struct Bound {
    const Spec* spec = nullptr;
    uintptr_t address = 0;
    size_t steal = 0;
    std::string error;
    bool ok() const { return address != 0 && error.empty(); }
};

/// The handler of `spec` in the mapped title: its address when the bytes
/// there are the expected ones, have the shape of a handler and carry that
/// id. Anything else is refused, with the reason.
Bound bind(const Title& title, const Spec& spec);

/// A function of the title that is not a native: known by its bytes alone.
struct FunctionSpec {
    const char* name;
    uintptr_t rva;
    const char* first_bytes;
};
Resolved bind_function(const Title& title, const FunctionSpec& spec);

// ---- calling ---------------------------------------------------------------

/// True on a thread that is inside a job of the runner (or inside a
/// `ScriptScope`): the only place natives may be called from.
bool in_script();

/// For code that knows a game script is running on this thread by other
/// means (it is inside a hook on a native handler, or it is a test).
class ScriptScope {
public:
    ScriptScope();
    ~ScriptScope();
    ScriptScope(const ScriptScope&) = delete;
    ScriptScope& operator=(const ScriptScope&) = delete;

private:
    int slot_ = -1;
};

/// Whether a fault inside a native is caught (MSVC builds) or ends the game.
bool can_catch_faults();
/// How many calls faulted. After the first, every later call is refused:
/// what state the game is in after a fault is not known.
unsigned faults();

/// Calls a handler with `argc` cells and copies `retc` result cells out.
/// False, with the reason in `error`, when this thread is not in a script
/// context, a count is out of range, or the call faulted. The handler gets
/// zeroed buffers of kMaxArgs and kMaxRets cells whatever the counts are.
bool call(uintptr_t handler, const uint64_t* args, int argc, uint64_t* ret, int retc, std::string* error = nullptr);

/// The same for a plain function of the title with up to four integer
/// arguments (the Windows x64 convention): its RAX in `result`.
bool call_function(uintptr_t function, uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t* result,
                   std::string* error = nullptr);

/// The same with six integer arguments: the fifth and sixth go on the stack,
/// as the convention wants.
bool call_function6(uintptr_t function, const uint64_t (&args)[6], uint64_t* result, std::string* error = nullptr);

/// One call of a native, argument by argument:
///
///   Call coords(bound_get_entity_coords);
///   if (coords.entity(ped).run()) Vec3 at = coords.ret_vec3();
///
/// `run` writes what it passes and what comes back into the trace (below),
/// and waits for the trace to be written before the call: when the game
/// dies in a native, the log says which one and with what.
class Call {
public:
    explicit Call(const Bound& native);

    Call& u64(uint64_t value);
    Call& i32(int32_t value);
    Call& f32(float value);
    Call& flag(bool value);
    Call& vec3(const Vec3& value);
    Call& entity(const Entity& value);
    /// Cells of zero up to `count` arguments in all.
    Call& pad_to(int count);
    /// Result cells to ask for, instead of the table's.
    Call& rets(int count);
    /// No trace unless the call fails: for calls made many times a second.
    Call& quiet();

    bool run();

    int argc() const { return argc_; }
    const uint64_t* args() const { return args_; }
    uint64_t ret(int index = 0) const;
    float ret_f32(int index = 0) const;
    Vec3 ret_vec3(int index = 0) const;
    Entity ret_entity(int index = 0) const;
    const std::string& error() const { return error_; }

private:
    const Bound& native_;
    uint64_t args_[kMaxArgs] = {};
    uint64_t rets_[kMaxRets] = {};
    int argc_ = 0;
    int retc_ = 0;
    bool quiet_ = false;
    bool overflow_ = false;
    std::string error_;
};

// ---- the trace -------------------------------------------------------------
//
// Code that runs inside a hook must not write files. It writes lines into a
// ring here instead, and a thread of the mod's own puts them in the log.

/// Makes the trace ready (events for `sync_trace` and `wait_trace`). Without
/// it lines are still kept and `flush_trace` still writes them.
void open_trace();
void close_trace();

#if defined(__clang__)
#define VMOD_NATIVE_PRINTF __attribute__((format(printf, 1, 2)))
#elif defined(__GNUC__)
#define VMOD_NATIVE_PRINTF __attribute__((format(gnu_printf, 1, 2)))
#else
#define VMOD_NATIVE_PRINTF
#endif

/// A line for the log, from any thread, without blocking.
void trace(const char* format, ...) VMOD_NATIVE_PRINTF;
/// The same as a warning.
void trace_warn(const char* format, ...) VMOD_NATIVE_PRINTF;

/// Writes the pending lines to the mod's log (`vmod::log`). For the mod's
/// own thread; returns how many lines it wrote.
size_t flush_trace();

/// Waits, for at most `timeout_ms`, until the lines traced so far have been
/// written by the mod's thread. Called inside a hook before a step that may
/// not come back. False when the time ran out.
bool sync_trace(unsigned timeout_ms = 250);

/// For the mod's thread: sleeps until a line wants writing, `stop_event` (a
/// Windows event handle) is set, or the time is up. False once `stop_event`
/// is set.
bool wait_trace(void* stop_event, unsigned timeout_ms);

// ---- the runner ------------------------------------------------------------

using Job = std::function<void()>;

/// Hooks the native at `handler` (`steal` as `hook_entry` wants it; `Bound`
/// has both) so that queued jobs run inside its calls. Calls with a negative
/// argument count are passed by.
HookResult start_runner(uintptr_t handler, size_t steal);
bool runner_started();

/// Queues a job. It runs once, inside a later call of the hooked native, on
/// that call's thread, not earlier than `after_ms` from now. Jobs run one at
/// a time and never inside one another: a job that calls the hooked native
/// itself just calls it. Keep a job short; work that takes several frames
/// queues its next step. False when the runner is not running (the job is
/// dropped).
bool run_in_script(Job job, unsigned after_ms = 0);

/// No job starts after this. Waits up to `timeout_ms` for one that is
/// running, then drops those still queued and returns how many that were.
/// The hook itself comes out with `vmod::unhook_all`, afterwards.
size_t stop_runner(unsigned timeout_ms = 2000);

struct RunnerStats {
    uint64_t calls = 0;      // calls of the hooked native that came through
    uint64_t id_calls = 0;   // of them, with a negative argument count
    uint64_t jobs = 0;       // jobs run
    uint64_t busy = 0;       // calls that found a job running and went on
    uint32_t threads = 0;    // different threads the calls came on (at most 32 are told apart)
    size_t queued = 0;
};
RunnerStats runner_stats();

}  // namespace vmod::native
