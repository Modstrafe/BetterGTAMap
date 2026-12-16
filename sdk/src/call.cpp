#include "vmod/call.h"

#include <bit>
#include <cstring>
#include <type_traits>

#include <windows.h>

namespace vmod {

namespace {

using U = uint64_t;
using D = double;

template <class T>
T as(uint64_t bits) {
    if constexpr (std::is_same_v<T, double>) {
        // The raw bits, so a float's 32 bits land in the low half of the register.
        return std::bit_cast<double>(bits);
    } else {
        return bits;
    }
}

// The first four arguments travel in RCX/RDX/R8/R9 or XMM0-3 by class; the
// rest are 8-byte stack slots whatever they are. Twelve are always passed:
// the caller owns the stack on x64, so a callee that takes fewer is unharmed.
template <class R, class A0, class A1, class A2, class A3>
uint64_t invoke(uintptr_t function, const uint64_t* a) {
    using F = R (*)(A0, A1, A2, A3, U, U, U, U, U, U, U, U);
    R result = reinterpret_cast<F>(function)(as<A0>(a[0]), as<A1>(a[1]), as<A2>(a[2]), as<A3>(a[3]), a[4], a[5], a[6],
                                             a[7], a[8], a[9], a[10], a[11]);
    return std::bit_cast<uint64_t>(result);
}

template <class R>
uint64_t dispatch(uintptr_t fn, const uint64_t* a, unsigned mask) {
    switch (mask & 15u) {
        case 0: return invoke<R, U, U, U, U>(fn, a);
        case 1: return invoke<R, D, U, U, U>(fn, a);
        case 2: return invoke<R, U, D, U, U>(fn, a);
        case 3: return invoke<R, D, D, U, U>(fn, a);
        case 4: return invoke<R, U, U, D, U>(fn, a);
        case 5: return invoke<R, D, U, D, U>(fn, a);
        case 6: return invoke<R, U, D, D, U>(fn, a);
        case 7: return invoke<R, D, D, D, U>(fn, a);
        case 8: return invoke<R, U, U, U, D>(fn, a);
        case 9: return invoke<R, D, U, U, D>(fn, a);
        case 10: return invoke<R, U, D, U, D>(fn, a);
        case 11: return invoke<R, D, D, U, D>(fn, a);
        case 12: return invoke<R, U, U, D, D>(fn, a);
        case 13: return invoke<R, D, U, D, D>(fn, a);
        case 14: return invoke<R, U, D, D, D>(fn, a);
        default: return invoke<R, D, D, D, D>(fn, a);
    }
}

void native_plain(uintptr_t handler, NativeContext* context) {
    using F = void (*)(NativeContext*);
    reinterpret_cast<F>(handler)(context);
}

}  // namespace

uint64_t call_win64(uintptr_t function, const uint64_t* args, size_t count, unsigned float_mask, bool float_return) {
    uint64_t a[kMaxCallArgs] = {};
    if (count > kMaxCallArgs) count = kMaxCallArgs;
    if (count) std::memcpy(a, args, count * sizeof(uint64_t));
    return float_return ? dispatch<double>(function, a, float_mask) : dispatch<uint64_t>(function, a, float_mask);
}

bool call_win64_guarded(uintptr_t function, const uint64_t* args, size_t count, unsigned float_mask, bool float_return,
                        uint64_t* result, uint32_t* fault) {
#if defined(_MSC_VER)
    __try {
        *result = call_win64(function, args, count, float_mask, float_return);
        return true;
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        if (fault) *fault = GetExceptionCode();
        return false;
    }
#else
    (void)fault;
    *result = call_win64(function, args, count, float_mask, float_return);
    return true;
#endif
}

bool call_native_guarded(uintptr_t handler, const uint64_t* args, size_t count, uint64_t* results, size_t result_count,
                         uint32_t* fault) {
    uint64_t arg_slots[32] = {};
    uint64_t result_slots[8] = {};
    if (count > 32) count = 32;
    if (count) std::memcpy(arg_slots, args, count * sizeof(uint64_t));
    NativeContext context{};
    context.result = result_slots;
    context.arg_count = static_cast<uint32_t>(count);
    context.args = arg_slots;
#if defined(_MSC_VER)
    __try {
        native_plain(handler, &context);
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        if (fault) *fault = GetExceptionCode();
        return false;
    }
#else
    (void)fault;
    native_plain(handler, &context);
#endif
    if (result_count > 8) result_count = 8;
    if (results && result_count) std::memcpy(results, result_slots, result_count * sizeof(uint64_t));
    return true;
}

}  // namespace vmod
