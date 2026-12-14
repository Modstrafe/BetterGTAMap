// Calling the title's functions when all we have is an address.
#pragma once

#include <cstddef>
#include <cstdint>

namespace vmod {

constexpr size_t kMaxCallArgs = 12;

/// Calls a function of the Windows x64 convention with up to 12 arguments,
/// each given as its raw 64 bits (a float as its 32 bits, zero-extended).
/// Bit i of `float_mask` (i < 4) says argument i is a float or double and so
/// travels in XMMi; later arguments go on the stack, where the class does not
/// matter. With `float_return` the result is the raw low 64 bits of XMM0.
uint64_t call_win64(uintptr_t function, const uint64_t* args, size_t count, unsigned float_mask, bool float_return);

/// The same, but a fault inside the call is caught: false, and its code in
/// `fault` (MSVC builds; other compilers do not catch it).
bool call_win64_guarded(uintptr_t function, const uint64_t* args, size_t count, unsigned float_mask,
                        bool float_return, uint64_t* result, uint32_t* fault);

/// The call context RAGE script commands ("natives") take, as GTA V and
/// Red Dead Redemption 2 lay it out. Every command has the one signature
/// `void handler(NativeContext*)`: arguments and results are 8-byte slots.
/// ASSUMPTION for this title until checked against its code.
struct NativeContext {
    uint64_t* result;      // +0x00
    uint32_t arg_count;    // +0x08
    uint32_t pad0;
    uint64_t* args;        // +0x10
    uint32_t data_count;   // +0x18
    uint32_t pad1;
    uint64_t reserved[28]; // vector write-back buffers in the titles above
};

/// Calls a script command handler; up to 32 argument slots, `result_count`
/// result slots copied to `results`.
bool call_native_guarded(uintptr_t handler, const uint64_t* args, size_t count, uint64_t* results,
                         size_t result_count, uint32_t* fault);

}  // namespace vmod
