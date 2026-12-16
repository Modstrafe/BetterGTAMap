// Running our code on one of the title's own threads.
//
// A mod's own thread may read the title's memory, but calling the title's
// functions from it is not safe: engine code expects its thread's state
// (allocators, per-thread storage). So game calls are made from a "tick": a
// place in the title's code that runs every frame, where a small stub calls us
// first and then goes on exactly as before. Both kinds keep every argument
// register, so the hooked function never notices.
#pragma once

#include <cstddef>
#include <cstdint>
#include <string>

namespace vmod {

using TickHandler = void (*)();

struct HookResult {
    bool ok = false;
    std::string error;
    /// What took the time: finding memory near the function, and writing the
    /// jump while the other threads are paused, in so many attempts.
    unsigned near_ms = 0, write_ms = 0, attempts = 0;
};

/// Redirects one `call rel32` instruction (`E8 xx xx xx xx` at `site`) through
/// a stub that calls `handler` and then the original target. Four bytes change,
/// in one locked write: safe while the title runs.
HookResult hook_callsite(uintptr_t site, TickHandler handler);

/// Hooks a function at its first instruction. `steal` is the length of the
/// whole instructions at its start that the 5-byte jump overwrites (at least 5,
/// at most 32); they are run from a copy, so they must not be RIP-relative or
/// a jump. Other threads are paused for the write.
HookResult hook_entry(uintptr_t function, size_t steal, TickHandler handler);

/// A handler that looks at what the hooked function was called with: it gets
/// that call's first four integer arguments (RCX, RDX, R8, R9), and the
/// function then runs with them as they were. What they point to may be read
/// and changed; the handler runs on the caller's thread, before the function.
using EntryHandler = void (*)(uintptr_t a, uintptr_t b, uintptr_t c, uintptr_t d);

/// `hook_entry` for such a handler; everything said there holds.
HookResult hook_entry_args(uintptr_t function, size_t steal, EntryHandler handler);

/// Puts a function of ours in place of one of the title's: every call to
/// `function` arrives at `detour`, which must have the function's own
/// signature (Microsoft x64). `*original` receives a pointer of that same
/// signature through which the function can still be called as it was; it is
/// set before the first call can arrive.
///
/// `steal` is as for `hook_entry`. The four register arguments (integer and
/// floating point) arrive untouched; of the arguments on the stack the first
/// `stack_args` (0 to 8) are handed on, so give the number the function has
/// beyond its fourth. The way through has no unwind data: an exception must
/// not travel from the detour, or from the original called by it, to the
/// function's caller.
///
/// `unhook_all` takes it out like any other hook, and waits for the calls
/// that are inside the detour.
HookResult hook_replace(uintptr_t function, size_t steal, void* detour, void** original, unsigned stack_args = 0);

/// The same for a function another mod has replaced already: it must start with
/// that hook's `jmp rel32`. `*original` then leads to the other mod's function,
/// so both work, ours first. `unhook_all` gives the other mod its jump back.
/// Until then the other mod cannot take its own hook out (its `unhook_all` says
/// false, and its DLL stays loaded).
HookResult hook_over(uintptr_t function, void* detour, void** original, unsigned stack_args = 0);

/// Puts back every byte the hooks above changed, and waits until no thread is
/// left that is inside a handler or still on its way into one: what a mod
/// does before its DLL is unloaded (and what tests do).
///
/// The bytes go back while the other threads are paused, as they went in.
/// False when that could not be finished within `timeout_ms`: a thread stayed
/// inside a handler, or the bytes there are no longer the ones the hook wrote
/// (another hook was put on top). Then some handler may still be called, the
/// DLL that holds it must stay loaded, and a later call goes on from there.
/// Not from a handler: it would wait for itself. The stubs' own memory (two
/// pages per hook) is never given back.
bool unhook_all(unsigned timeout_ms = 2000);

}  // namespace vmod
