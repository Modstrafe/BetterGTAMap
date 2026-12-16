#include "vmod/hook.h"

#include <algorithm>
#include <cstring>
#include <mutex>
#include <vector>

#include <windows.h>

#include <tlhelp32.h>

#include "vmod/title.h"

namespace vmod {

namespace {

struct Patch {
    uintptr_t address;
    std::vector<uint8_t> original;
    /// What the hook put there. Anything else there now is somebody else's.
    std::vector<uint8_t> written;
    /// The stub's block.
    uint8_t* block;
    bool restored = false;
};

std::mutex g_mutex;
std::vector<Patch> g_patches;

/// A block is a page of code (the stub, and for an entry hook the copied
/// instructions) and a page of data: how many threads are inside the handler
/// right now. The stub keeps that count itself, so it is right even for a
/// thread that is between the stub and the handler's first instruction.
constexpr size_t kCode = 0x1000;
constexpr size_t kBlock = 0x2000;

volatile LONG& inside_count(uint8_t* block) { return *reinterpret_cast<volatile LONG*>(block + kCode); }

/// A page of our own within reach of a rel32 operand at `target`.
uint8_t* alloc_near(uintptr_t target) {
    SYSTEM_INFO si{};
    GetSystemInfo(&si);
    const uintptr_t gran = si.dwAllocationGranularity;
    const uintptr_t reach = 0x7000'0000;
    const uintptr_t lowest = std::max<uintptr_t>(reinterpret_cast<uintptr_t>(si.lpMinimumApplicationAddress),
                                                 target > reach ? target - reach : 0);
    const uintptr_t highest = std::min<uintptr_t>(reinterpret_cast<uintptr_t>(si.lpMaximumApplicationAddress),
                                                  target + reach);

    auto try_region = [&](const MEMORY_BASIC_INFORMATION& mbi) -> uint8_t* {
        if (mbi.State != MEM_FREE) return nullptr;
        uintptr_t begin = reinterpret_cast<uintptr_t>(mbi.BaseAddress);
        uintptr_t end = begin + mbi.RegionSize;
        uintptr_t at = (begin + gran - 1) & ~(gran - 1);
        if (at < lowest) at = (lowest + gran - 1) & ~(gran - 1);
        if (at + kBlock > end || at + kBlock > highest) return nullptr;
        return static_cast<uint8_t*>(
            VirtualAlloc(reinterpret_cast<void*>(at), kBlock, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE));
    };

    // Below the target first (images are followed by their own data), then above.
    uintptr_t at = target;
    while (at > lowest) {
        MEMORY_BASIC_INFORMATION mbi{};
        if (!VirtualQuery(reinterpret_cast<void*>(at), &mbi, sizeof mbi)) break;
        if (uint8_t* p = try_region(mbi)) return p;
        uintptr_t begin = reinterpret_cast<uintptr_t>(mbi.BaseAddress);
        if (begin == 0 || begin <= lowest) break;
        at = begin - 1;
    }
    at = target;
    while (at < highest) {
        MEMORY_BASIC_INFORMATION mbi{};
        if (!VirtualQuery(reinterpret_cast<void*>(at), &mbi, sizeof mbi)) break;
        if (uint8_t* p = try_region(mbi)) return p;
        uintptr_t end = reinterpret_cast<uintptr_t>(mbi.BaseAddress) + mbi.RegionSize;
        if (end <= at) break;
        at = end;
    }
    return nullptr;
}

void put(std::vector<uint8_t>& code, std::initializer_list<uint8_t> bytes) {
    code.insert(code.end(), bytes.begin(), bytes.end());
}

void put64(std::vector<uint8_t>& code, uint64_t value) {
    for (int k = 0; k < 8; ++k) code.push_back(static_cast<uint8_t>(value >> (8 * k)));
}

void put32(std::vector<uint8_t>& code, uint32_t value) {
    for (int k = 0; k < 4; ++k) code.push_back(static_cast<uint8_t>(value >> (8 * k)));
}

/// `lock inc` (op 0x05) or `lock dec` (op 0x0D) of the block's count of
/// threads inside, for a stub that starts its block: the count is `kCode`
/// bytes from the stub's start.
void put_count(std::vector<uint8_t>& c, uint8_t op) {
    put(c, {0xF0, 0xFF, op});  // lock inc/dec dword ptr [rip+disp32]
    put32(c, static_cast<uint32_t>(static_cast<int32_t>(kCode) - static_cast<int32_t>(c.size() + 4)));
}

/// The stub: keeps every register an argument can travel in (and the flags),
/// calls `handler`, puts them back and jumps on to `next`.
///
/// It is entered where a `call` was (or at a function's first instruction), so
/// RSP is 8 past a multiple of 16; eight pushes and 0x88 bytes make it a
/// multiple of 16 again for our call, with shadow space at [rsp, rsp+0x20) and
/// XMM0-5 saved above it. Nothing before the call writes RCX, RDX, R8 or R9:
/// `hook_entry_args` relies on that, so keep it so.
///
/// Around the call it counts itself in and out in the block's data page (the
/// stub starts the block, so the count is `kCode` bytes from the stub's start):
/// `unhook_all` can tell when no thread is left that will still call, or is
/// still inside, a handler whose DLL is about to be unloaded.
std::vector<uint8_t> make_stub(TickHandler handler, uintptr_t next) {
    auto count = [](std::vector<uint8_t>& c, uint8_t op) { put_count(c, op); };
    std::vector<uint8_t> c;
    put(c, {0x50});                                      // push rax
    put(c, {0x51});                                      // push rcx
    put(c, {0x52});                                      // push rdx
    put(c, {0x41, 0x50});                                // push r8
    put(c, {0x41, 0x51});                                // push r9
    put(c, {0x41, 0x52});                                // push r10
    put(c, {0x41, 0x53});                                // push r11
    put(c, {0x9C});                                      // pushfq
    put(c, {0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00});  // sub rsp, 88h
    put(c, {0xF3, 0x0F, 0x7F, 0x44, 0x24, 0x20});        // movdqu [rsp+20h], xmm0
    put(c, {0xF3, 0x0F, 0x7F, 0x4C, 0x24, 0x30});        // movdqu [rsp+30h], xmm1
    put(c, {0xF3, 0x0F, 0x7F, 0x54, 0x24, 0x40});        // movdqu [rsp+40h], xmm2
    put(c, {0xF3, 0x0F, 0x7F, 0x5C, 0x24, 0x50});        // movdqu [rsp+50h], xmm3
    put(c, {0xF3, 0x0F, 0x7F, 0x64, 0x24, 0x60});        // movdqu [rsp+60h], xmm4
    put(c, {0xF3, 0x0F, 0x7F, 0x6C, 0x24, 0x70});        // movdqu [rsp+70h], xmm5
    count(c, 0x05);                                      // lock inc [inside] (the flags are saved)
    put(c, {0x48, 0xB8});                                // mov rax, handler
    put64(c, reinterpret_cast<uint64_t>(handler));
    put(c, {0xFF, 0xD0});                                // call rax
    count(c, 0x0D);                                      // lock dec [inside]
    put(c, {0xF3, 0x0F, 0x6F, 0x44, 0x24, 0x20});        // movdqu xmm0, [rsp+20h]
    put(c, {0xF3, 0x0F, 0x6F, 0x4C, 0x24, 0x30});        // movdqu xmm1, [rsp+30h]
    put(c, {0xF3, 0x0F, 0x6F, 0x54, 0x24, 0x40});        // movdqu xmm2, [rsp+40h]
    put(c, {0xF3, 0x0F, 0x6F, 0x5C, 0x24, 0x50});        // movdqu xmm3, [rsp+50h]
    put(c, {0xF3, 0x0F, 0x6F, 0x64, 0x24, 0x60});        // movdqu xmm4, [rsp+60h]
    put(c, {0xF3, 0x0F, 0x6F, 0x6C, 0x24, 0x70});        // movdqu xmm5, [rsp+70h]
    put(c, {0x48, 0x81, 0xC4, 0x88, 0x00, 0x00, 0x00});  // add rsp, 88h
    put(c, {0x9D});                                      // popfq
    put(c, {0x41, 0x5B});                                // pop r11
    put(c, {0x41, 0x5A});                                // pop r10
    put(c, {0x41, 0x59});                                // pop r9
    put(c, {0x41, 0x58});                                // pop r8
    put(c, {0x5A});                                      // pop rdx
    put(c, {0x59});                                      // pop rcx
    put(c, {0x58});                                      // pop rax
    put(c, {0xFF, 0x25, 0x00, 0x00, 0x00, 0x00});        // jmp [rip+0]
    put64(c, next);
    return c;
}

/// The stub of `hook_replace`: the hooked function's first instruction jumps
/// here, so this is entered as the function was (the caller's return address
/// at [rsp], RSP 8 past a multiple of 16). It makes a frame of its own, with
/// room for the detour's shadow space and the stack arguments that are handed
/// on, calls the detour and returns to the function's caller with whatever
/// the detour returned in RAX and XMM0. It counts itself in and out like the
/// other stub; neither count touches a register.
std::vector<uint8_t> make_replace_stub(void* detour, unsigned stack_args) {
    // 0x28 is 8 past a multiple of 16; an even number of 8-byte slots keeps it so.
    const uint32_t frame = 0x28 + 16 * ((stack_args + 1) / 2);
    std::vector<uint8_t> c;
    put_count(c, 0x05);                    // lock inc [inside]
    put(c, {0x48, 0x81, 0xEC});            // sub rsp, frame
    put32(c, frame);
    for (unsigned k = 0; k < stack_args; ++k) {
        // The caller's fifth argument is 0x28 above its return address.
        put(c, {0x48, 0x8B, 0x84, 0x24});  // mov rax, [rsp + frame + 28h + 8k]
        put32(c, frame + 0x28 + 8 * k);
        put(c, {0x48, 0x89, 0x84, 0x24});  // mov [rsp + 20h + 8k], rax
        put32(c, 0x20 + 8 * k);
    }
    put(c, {0xFF, 0x15});                  // call [rip+disp32]
    const size_t operand = c.size();
    put32(c, 0);
    put(c, {0x48, 0x81, 0xC4});            // add rsp, frame
    put32(c, frame);
    put_count(c, 0x0D);                    // lock dec [inside]
    put(c, {0xC3});                        // ret
    const uint32_t disp = static_cast<uint32_t>(c.size() - (operand + 4));
    for (int k = 0; k < 4; ++k) c[operand + k] = static_cast<uint8_t>(disp >> (8 * k));
    put64(c, reinterpret_cast<uint64_t>(detour));
    return c;
}

bool reaches(uintptr_t from_next, uintptr_t to) {
    int64_t delta = static_cast<int64_t>(to) - static_cast<int64_t>(from_next);
    return delta >= INT32_MIN && delta <= INT32_MAX;
}

/// Makes a block's code executable once it is written; its data page stays
/// writable.
bool seal(uint8_t* block) {
    DWORD old = 0;
    if (!VirtualProtect(block, kCode, PAGE_EXECUTE_READ, &old)) return false;
    FlushInstructionCache(GetCurrentProcess(), block, kCode);
    return true;
}

/// Every other thread of the process, opened before any of them is paused:
/// nothing may be allocated while one is paused holding the heap's lock.
std::vector<HANDLE> open_other_threads() {
    std::vector<HANDLE> threads;
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
    if (snap == INVALID_HANDLE_VALUE) return threads;
    THREADENTRY32 te{};
    te.dwSize = sizeof te;
    const DWORD pid = GetCurrentProcessId();
    const DWORD self = GetCurrentThreadId();
    if (Thread32First(snap, &te)) {
        do {
            if (te.th32OwnerProcessID != pid || te.th32ThreadID == self) continue;
            HANDLE h = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, FALSE,
                                  te.th32ThreadID);
            if (h) threads.push_back(h);
        } while (Thread32Next(snap, &te));
    }
    CloseHandle(snap);
    return threads;
}

/// While the game is played its threads leave this one hardly any time: a hook
/// that took 5 seconds in the menu took 30 to 70 then, with threads paused in
/// between. So the thread goes first until the hook is in.
class Hurry {
public:
    Hurry() : before_(GetThreadPriority(GetCurrentThread())) { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL); }
    ~Hurry() { SetThreadPriority(GetCurrentThread(), before_ == THREAD_PRIORITY_ERROR_RETURN ? THREAD_PRIORITY_NORMAL : before_); }
    Hurry(const Hurry&) = delete;
    Hurry& operator=(const Hurry&) = delete;

private:
    int before_;
};

/// Writes `size` bytes over a function's first instructions: with every other
/// thread paused, and only when none of them is inside the bytes that are
/// replaced. No allocation and no logging while they are paused.
bool write_entry(uintptr_t function, const uint8_t* patch, size_t size, HookResult& out) {
    const ULONGLONG began = GetTickCount64();
    bool written = false;
    for (int attempt = 0; attempt < 50 && !written; ++attempt) {
        ++out.attempts;
        std::vector<HANDLE> threads = open_other_threads();
        size_t paused = 0;
        for (; paused < threads.size(); ++paused) {
            if (SuspendThread(threads[paused]) == static_cast<DWORD>(-1)) break;
        }
        bool inside = false;
        for (size_t k = 0; k < paused; ++k) {
            CONTEXT ctx;
            ctx.ContextFlags = CONTEXT_CONTROL;
            if (GetThreadContext(threads[k], &ctx) && ctx.Rip >= function && ctx.Rip < function + size) {
                inside = true;
                break;
            }
        }
        if (!inside) {
            std::memcpy(reinterpret_cast<void*>(function), patch, size);
            written = true;
        }
        for (size_t k = 0; k < paused; ++k) ResumeThread(threads[k]);
        for (HANDLE h : threads) CloseHandle(h);
        if (!written) Sleep(1);
    }
    out.write_ms = static_cast<unsigned>(GetTickCount64() - began);
    return written;
}

}  // namespace

HookResult hook_callsite(uintptr_t site, TickHandler handler) {
    HookResult out;
    uint8_t insn[5] = {};
    if (!safe_read(site, insn, sizeof insn)) {
        out.error = "the call site cannot be read";
        return out;
    }
    if (insn[0] != 0xE8) {
        out.error = "the call site is not a `call rel32` (E8) instruction";
        return out;
    }
    int32_t rel = 0;
    std::memcpy(&rel, insn + 1, 4);
    const uintptr_t original = site + 5 + static_cast<intptr_t>(rel);

    uint8_t* block = alloc_near(site);
    if (!block) {
        out.error = "no free memory within reach of the call site";
        return out;
    }
    std::vector<uint8_t> stub = make_stub(handler, original);
    std::memcpy(block, stub.data(), stub.size());
    if (!reaches(site + 5, reinterpret_cast<uintptr_t>(block)) || !seal(block)) {
        VirtualFree(block, 0, MEM_RELEASE);
        out.error = "the stub cannot be made ready";
        return out;
    }

    const int32_t new_rel =
        static_cast<int32_t>(static_cast<int64_t>(reinterpret_cast<uintptr_t>(block)) - static_cast<int64_t>(site + 5));
    DWORD old = 0;
    if (!VirtualProtect(reinterpret_cast<void*>(site + 1), 4, PAGE_EXECUTE_READWRITE, &old)) {
        VirtualFree(block, 0, MEM_RELEASE);
        out.error = "the code at the call site cannot be made writable";
        return out;
    }
    {
        uint8_t operand[4];
        std::memcpy(operand, &new_rel, 4);
        std::lock_guard<std::mutex> lock(g_mutex);
        g_patches.push_back({site + 1, std::vector<uint8_t>(insn + 1, insn + 5),
                             std::vector<uint8_t>(operand, operand + 4), block});
    }
    // One locked exchange: a thread at this instruction sees the old operand
    // or the new one, never a mix.
    InterlockedExchange(reinterpret_cast<volatile LONG*>(site + 1), new_rel);
    DWORD ignored = 0;
    VirtualProtect(reinterpret_cast<void*>(site + 1), 4, old, &ignored);
    FlushInstructionCache(GetCurrentProcess(), reinterpret_cast<void*>(site), 5);
    out.ok = true;
    return out;
}

HookResult hook_entry(uintptr_t function, size_t steal, TickHandler handler) {
    HookResult out;
    if (steal < 5 || steal > 32) {
        out.error = "\"steal\" must be 5 to 32 bytes";
        return out;
    }
    uint8_t original[32] = {};
    if (!safe_read(function, original, steal)) {
        out.error = "the function cannot be read";
        return out;
    }
    if (original[0] == 0xE9 || original[0] == 0xEB || original[0] == 0xE8) {
        out.error = "the function starts with a jump or call (already hooked?)";
        return out;
    }

    const Hurry hurry;
    const ULONGLONG began = GetTickCount64();
    uint8_t* block = alloc_near(function);
    out.near_ms = static_cast<unsigned>(GetTickCount64() - began);
    if (!block) {
        out.error = "no free memory within reach of the function";
        return out;
    }
    // Block layout: the stub, then the stolen instructions and the way back.
    uint8_t* trampoline = block + 0x100;
    std::memcpy(trampoline, original, steal);
    const uint8_t jump_back[6] = {0xFF, 0x25, 0x00, 0x00, 0x00, 0x00};  // jmp [rip+0]
    std::memcpy(trampoline + steal, jump_back, sizeof jump_back);
    const uint64_t resume = function + steal;
    std::memcpy(trampoline + steal + sizeof jump_back, &resume, sizeof resume);

    std::vector<uint8_t> stub = make_stub(handler, reinterpret_cast<uintptr_t>(trampoline));
    std::memcpy(block, stub.data(), stub.size());
    if (stub.size() > 0x100 || !reaches(function + 5, reinterpret_cast<uintptr_t>(block)) || !seal(block)) {
        VirtualFree(block, 0, MEM_RELEASE);
        out.error = "the stub cannot be made ready";
        return out;
    }

    uint8_t patch[32];
    std::memset(patch, 0x90, sizeof patch);  // nop
    patch[0] = 0xE9;                         // jmp rel32
    const int32_t rel = static_cast<int32_t>(static_cast<int64_t>(reinterpret_cast<uintptr_t>(block)) -
                                             static_cast<int64_t>(function + 5));
    std::memcpy(patch + 1, &rel, 4);

    DWORD old = 0;
    if (!VirtualProtect(reinterpret_cast<void*>(function), steal, PAGE_EXECUTE_READWRITE, &old)) {
        VirtualFree(block, 0, MEM_RELEASE);
        out.error = "the function's code cannot be made writable";
        return out;
    }
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        g_patches.push_back({function, std::vector<uint8_t>(original, original + steal),
                             std::vector<uint8_t>(patch, patch + steal), block});
    }

    const bool written = write_entry(function, patch, steal, out);
    DWORD ignored = 0;
    VirtualProtect(reinterpret_cast<void*>(function), steal, old, &ignored);
    FlushInstructionCache(GetCurrentProcess(), reinterpret_cast<void*>(function), steal);
    if (!written) {
        std::lock_guard<std::mutex> lock(g_mutex);
        g_patches.pop_back();
        out.error = "a thread stayed inside the function's first bytes";
        return out;
    }
    out.ok = true;
    return out;
}

namespace {

/// `over`: the function already starts with a hook's jump, and what it leads to
/// is the function "as it was".
HookResult replace(uintptr_t function, size_t steal, void* detour, void** original_out, unsigned stack_args, bool over) {
    HookResult out;
    if (steal < 5 || steal > 32) {
        out.error = "\"steal\" must be 5 to 32 bytes";
        return out;
    }
    if (!detour || !original_out || stack_args > 8) {
        out.error = "a detour, a place for the original and at most 8 stack arguments are needed";
        return out;
    }
    uint8_t original[32] = {};
    if (!safe_read(function, original, steal)) {
        out.error = "the function cannot be read";
        return out;
    }
    if (over && original[0] != 0xE9) {
        out.error = "nobody has replaced the function";
        return out;
    }
    if (!over && (original[0] == 0xE9 || original[0] == 0xEB || original[0] == 0xE8)) {
        out.error = "the function starts with a jump or call (already hooked?)";
        return out;
    }

    const Hurry hurry;
    const ULONGLONG began = GetTickCount64();
    uint8_t* block = alloc_near(function);
    out.near_ms = static_cast<unsigned>(GetTickCount64() - began);
    if (!block) {
        out.error = "no free memory within reach of the function";
        return out;
    }
    // Block layout: the stub, then the stolen instructions and the way on:
    // that second part is the function "as it was".
    uint8_t* trampoline = block + 0x100;
    const uint8_t jump_on[6] = {0xFF, 0x25, 0x00, 0x00, 0x00, 0x00};  // jmp [rip+0]
    uint64_t resume = function + steal;
    size_t taken = steal;
    if (over) {
        // Not the jump itself, which is relative: only where it goes.
        int32_t there = 0;
        std::memcpy(&there, original + 1, 4);
        resume = function + 5 + static_cast<intptr_t>(there);
        taken = 0;
    }
    std::memcpy(trampoline, original, taken);
    std::memcpy(trampoline + taken, jump_on, sizeof jump_on);
    std::memcpy(trampoline + taken + sizeof jump_on, &resume, sizeof resume);

    std::vector<uint8_t> stub = make_replace_stub(detour, stack_args);
    std::memcpy(block, stub.data(), std::min<size_t>(stub.size(), 0x100));
    if (stub.size() > 0x100 || !reaches(function + 5, reinterpret_cast<uintptr_t>(block)) || !seal(block)) {
        VirtualFree(block, 0, MEM_RELEASE);
        out.error = "the stub cannot be made ready";
        return out;
    }

    uint8_t patch[32];
    std::memset(patch, 0x90, sizeof patch);  // nop
    patch[0] = 0xE9;                         // jmp rel32
    const int32_t rel = static_cast<int32_t>(static_cast<int64_t>(reinterpret_cast<uintptr_t>(block)) -
                                             static_cast<int64_t>(function + 5));
    std::memcpy(patch + 1, &rel, 4);

    DWORD old = 0;
    if (!VirtualProtect(reinterpret_cast<void*>(function), steal, PAGE_EXECUTE_READWRITE, &old)) {
        VirtualFree(block, 0, MEM_RELEASE);
        out.error = "the function's code cannot be made writable";
        return out;
    }
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        g_patches.push_back({function, std::vector<uint8_t>(original, original + steal),
                             std::vector<uint8_t>(patch, patch + steal), block});
    }
    // The detour can be called the moment the jump is in.
    *original_out = trampoline;
    const bool written = write_entry(function, patch, steal, out);
    DWORD ignored = 0;
    VirtualProtect(reinterpret_cast<void*>(function), steal, old, &ignored);
    FlushInstructionCache(GetCurrentProcess(), reinterpret_cast<void*>(function), steal);
    if (!written) {
        std::lock_guard<std::mutex> lock(g_mutex);
        g_patches.pop_back();
        *original_out = nullptr;
        out.error = "a thread stayed inside the function's first bytes";
        return out;
    }
    out.ok = true;
    return out;
}

}  // namespace

HookResult hook_replace(uintptr_t function, size_t steal, void* detour, void** original, unsigned stack_args) {
    return replace(function, steal, detour, original, stack_args, false);
}

HookResult hook_over(uintptr_t function, void* detour, void** original, unsigned stack_args) {
    return replace(function, 5, detour, original, stack_args, true);
}

HookResult hook_entry_args(uintptr_t function, size_t steal, EntryHandler handler) {
    // The stub pushes and saves, counts itself in and loads RAX before its
    // call: RCX, RDX, R8 and R9 still hold what the hooked function was
    // called with, so the handler receives them as its own arguments.
    return hook_entry(function, steal, reinterpret_cast<TickHandler>(handler));
}

bool unhook_all(unsigned timeout_ms) {
    std::lock_guard<std::mutex> lock(g_mutex);
    if (g_patches.empty()) return true;

    // Writable from before anyone is paused until after they run again.
    std::vector<DWORD> protection(g_patches.size(), 0);
    std::vector<char> writable(g_patches.size(), 0);
    for (size_t k = 0; k < g_patches.size(); ++k) {
        const Patch& p = g_patches[k];
        if (p.restored) continue;
        writable[k] = VirtualProtect(reinterpret_cast<void*>(p.address), p.original.size(), PAGE_EXECUTE_READWRITE,
                                     &protection[k]) != 0;
    }

    const ULONGLONG deadline = GetTickCount64() + timeout_ms;
    bool quiet = false;
    bool foreign = false;
    while (!quiet && !foreign) {
        std::vector<HANDLE> threads = open_other_threads();
        std::vector<uintptr_t> rip(threads.size(), 0);
        std::vector<char> paused(threads.size(), 0);

        // Everyone else is paused. From here to the last ResumeThread nothing
        // allocates, logs or waits: a paused thread may hold any lock.
        bool unknown = false;
        for (size_t k = 0; k < threads.size(); ++k) {
            // One that cannot be paused has ended or is ending.
            if (SuspendThread(threads[k]) == static_cast<DWORD>(-1)) continue;
            paused[k] = 1;
            CONTEXT ctx;
            ctx.ContextFlags = CONTEXT_CONTROL;
            if (GetThreadContext(threads[k], &ctx)) rip[k] = static_cast<uintptr_t>(ctx.Rip);
            else unknown = true;
        }
        auto anyone_in = [&](uintptr_t begin, size_t size) {
            for (uintptr_t at : rip) {
                if (at >= begin && at - begin < size) return true;
            }
            return false;
        };
        quiet = !unknown;
        for (size_t k = 0; k < g_patches.size() && !unknown; ++k) {
            Patch& p = g_patches[k];
            void* at = reinterpret_cast<void*>(p.address);
            if (!p.restored && writable[k]) {
                if (std::memcmp(at, p.written.data(), p.written.size()) != 0) {
                    foreign = true;  // a hook of somebody else's sits on ours: taking ours out would cut theirs
                } else if (!anyone_in(p.address, p.original.size())) {
                    std::memcpy(at, p.original.data(), p.original.size());
                    p.restored = true;
                }
            }
            // The way in is closed; now nobody may be left on the way through.
            if (!p.restored || inside_count(p.block) != 0 || anyone_in(reinterpret_cast<uintptr_t>(p.block), kCode)) {
                quiet = false;
            }
        }
        for (size_t k = 0; k < threads.size(); ++k) {
            if (paused[k]) ResumeThread(threads[k]);
        }
        for (HANDLE h : threads) CloseHandle(h);

        for (const Patch& p : g_patches) {
            if (p.restored) FlushInstructionCache(GetCurrentProcess(), reinterpret_cast<void*>(p.address), p.original.size());
        }
        if (quiet) {
            // A thread that started after the others were listed was not
            // looked at. If it was on its way in, it has counted itself in by
            // now: the stub does that within a dozen instructions.
            Sleep(20);
            for (const Patch& p : g_patches) {
                if (inside_count(p.block) != 0) quiet = false;
            }
        }
        if (!quiet && !foreign) {
            if (GetTickCount64() >= deadline) break;
            Sleep(1);
        }
    }

    for (size_t k = 0; k < g_patches.size(); ++k) {
        DWORD ignored = 0;
        if (writable[k]) {
            VirtualProtect(reinterpret_cast<void*>(g_patches[k].address), g_patches[k].original.size(), protection[k],
                           &ignored);
        }
    }
    // What could not be finished stays listed: a later call goes on with it.
    if (!quiet) return false;
    // The blocks are not given back. A thread that was not looked at may
    // still be in the last instructions of a stub, on its way back into the
    // title; eight kilobytes per hook are cheaper than being wrong about that.
    g_patches.clear();
    return true;
}

}  // namespace vmod
