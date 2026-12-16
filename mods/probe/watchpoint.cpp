#include "watchpoint.h"

#include <atomic>
#include <cstdarg>
#include <cstdio>
#include <cstring>
#include <map>
#include <mutex>
#include <set>

#include <windows.h>

#include <tlhelp32.h>

#include "probe.h"
#include "vmod/util.h"

namespace probe {

namespace {

#if defined(__GNUC__)
std::string text(const char* format, ...) __attribute__((format(gnu_printf, 1, 2)));
#endif
std::string text(const char* format, ...) {
    char buffer[512];
    va_list args;
    va_start(args, format);
    const int n = std::vsnprintf(buffer, sizeof(buffer), format, args);
    va_end(args);
    if (n <= 0) return {};
    return std::string(buffer, std::min<size_t>(static_cast<size_t>(n), sizeof(buffer) - 1));
}

/// Everything the handler touches. Made once and never destroyed: the
/// handler can run on any thread until the process ends.
struct State {
    std::mutex mutex;  // set / clear / the keeper's rounds; never taken by the handler
    Watchpoints::Slot slots[Watchpoints::kSlots];
    std::atomic<int> active{0};  // how many slots are on
    std::atomic<uint64_t> total{0};
    WatchHit ring[Watchpoints::kRing];
    PVOID handler = nullptr;
    std::set<DWORD> armed;
    HANDLE keeper = nullptr;
    HANDLE keeper_wake = nullptr;
};

State& state() {
    static State* s = new State();
    return *s;
}

bool safe_read(uint64_t address, void* out, size_t size) {
    SIZE_T got = 0;
    return ReadProcessMemory(GetCurrentProcess(), reinterpret_cast<LPCVOID>(static_cast<uintptr_t>(address)), out, size,
                             &got) != 0 &&
           got == size;
}

void record(int slot_index, const CONTEXT* context) {
    State& s = state();
    const uint64_t n = s.total.fetch_add(1, std::memory_order_relaxed);
    WatchHit& hit = s.ring[n % Watchpoints::kRing];
    hit.order = 0;  // being written
    hit.thread = GetCurrentThreadId();
    hit.slot = slot_index;
    hit.rip = context->Rip;
    hit.value = 0;
    const Watchpoints::Slot slot = s.slots[slot_index];
    if (slot.on && slot.length >= 1 && slot.length <= 8)
        safe_read(slot.address, &hit.value, static_cast<size_t>(slot.length));
    const uint64_t regs[16] = {context->Rax, context->Rcx, context->Rdx, context->Rbx, context->Rsp, context->Rbp,
                               context->Rsi, context->Rdi, context->R8,  context->R9,  context->R10, context->R11,
                               context->R12, context->R13, context->R14, context->R15};
    std::memcpy(hit.reg, regs, sizeof(regs));

    hit.stack_count = 0;
    for (int k = 0; k < 16; ++k) {
        uint64_t word = 0;
        if (!safe_read(context->Rsp + 8ull * static_cast<uint64_t>(k), &word, 8)) break;
        hit.stack[hit.stack_count++] = word;
    }

    // The call stack, from the unwind tables. A copy of the context is
    // unwound; the thread's own is left alone.
    CONTEXT walk = *context;
    hit.frame_count = 0;
    while (hit.frame_count < 32) {
        uint64_t probe_word = 0;
        if (!safe_read(walk.Rsp, &probe_word, 8)) break;
        DWORD64 image = 0;
        PRUNTIME_FUNCTION function = RtlLookupFunctionEntry(walk.Rip, &image, nullptr);
        if (function) {
            PVOID handler_data = nullptr;
            DWORD64 establisher = 0;
            RtlVirtualUnwind(UNW_FLAG_NHANDLER, image, walk.Rip, function, &walk, &handler_data, &establisher, nullptr);
        } else {
            // A leaf, or code without tables: the return address is on top.
            walk.Rip = probe_word;
            walk.Rsp += 8;
        }
        if (walk.Rip < 0x10000) break;
        hit.frames[hit.frame_count++] = walk.Rip;
    }
    hit.order = n + 1;
}

LONG CALLBACK on_exception(EXCEPTION_POINTERS* info) {
    if (info->ExceptionRecord->ExceptionCode != EXCEPTION_SINGLE_STEP) return EXCEPTION_CONTINUE_SEARCH;
    CONTEXT* context = info->ContextRecord;
    const DWORD64 which = context->Dr6 & 0xF;
    if (!which) return EXCEPTION_CONTINUE_SEARCH;  // a single step of somebody else's
    State& s = state();
    if (s.active.load(std::memory_order_relaxed) > 0) {
        for (int i = 0; i < Watchpoints::kSlots; ++i) {
            if (which & (1ull << i)) record(i, context);
        }
    }
    context->Dr6 &= ~0xFull;
    context->ContextFlags |= CONTEXT_DEBUG_REGISTERS;
    return EXCEPTION_CONTINUE_EXECUTION;
}

void apply(CONTEXT& context, const Watchpoints::Slot* slots) {
    DWORD64 dr7 = context.Dr7 & ~0xFFFF00FFull;  // all four slots are ours
    DWORD64* address[4] = {&context.Dr0, &context.Dr1, &context.Dr2, &context.Dr3};
    for (int i = 0; i < Watchpoints::kSlots; ++i) {
        if (!slots[i].on) {
            *address[i] = 0;
            continue;
        }
        *address[i] = slots[i].address;
        const DWORD64 rw = slots[i].reads_too ? 3 : 1;
        const DWORD64 len = slots[i].length == 1 ? 0 : slots[i].length == 2 ? 1 : slots[i].length == 8 ? 2 : 3;
        dr7 |= 1ull << (i * 2);
        dr7 |= (rw | (len << 2)) << (16 + i * 4);
    }
    context.Dr7 = dr7;
    context.Dr6 = 0;
}

bool arm_thread(DWORD id, const Watchpoints::Slot* slots) {
    HANDLE thread = OpenThread(THREAD_GET_CONTEXT | THREAD_SET_CONTEXT | THREAD_SUSPEND_RESUME, FALSE, id);
    if (!thread) return false;
    bool ok = false;
    if (SuspendThread(thread) != static_cast<DWORD>(-1)) {
        CONTEXT context{};
        context.ContextFlags = CONTEXT_DEBUG_REGISTERS;
        if (GetThreadContext(thread, &context)) {
            apply(context, slots);
            context.ContextFlags = CONTEXT_DEBUG_REGISTERS;
            ok = SetThreadContext(thread, &context) != 0;
        }
        ResumeThread(thread);
    }
    CloseHandle(thread);
    return ok;
}

std::vector<DWORD> threads_of_process() {
    std::vector<DWORD> out;
    HANDLE snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
    if (snapshot == INVALID_HANDLE_VALUE) return out;
    THREADENTRY32 entry{};
    entry.dwSize = sizeof(entry);
    const DWORD process = GetCurrentProcessId();
    if (Thread32First(snapshot, &entry)) {
        do {
            if (entry.th32OwnerProcessID == process) out.push_back(entry.th32ThreadID);
        } while (Thread32Next(snapshot, &entry));
    }
    CloseHandle(snapshot);
    return out;
}

/// Puts the slots as they are now into every thread but the calling one.
/// `all`: also into threads that already carry them (after a change).
void arm_round(State& s, bool all) {
    const DWORD self = GetCurrentThreadId();
    const std::vector<DWORD> threads = threads_of_process();
    std::set<DWORD> alive(threads.begin(), threads.end());
    for (auto it = s.armed.begin(); it != s.armed.end();) {
        if (alive.count(*it)) {
            ++it;
        } else {
            it = s.armed.erase(it);
        }
    }
    for (DWORD id : threads) {
        if (id == self) continue;
        if (!all && s.armed.count(id)) continue;
        if (arm_thread(id, s.slots)) s.armed.insert(id);
    }
}

/// New threads start without the watchpoints: this gives them theirs.
DWORD WINAPI keeper_main(LPVOID) {
    State& s = state();
    for (;;) {
        WaitForSingleObject(s.keeper_wake, 200);
        std::lock_guard<std::mutex> lock(s.mutex);
        if (s.active.load() > 0) arm_round(s, false);
    }
}

}  // namespace

Watchpoints& Watchpoints::instance() {
    static Watchpoints* w = new Watchpoints();
    return *w;
}

int Watchpoints::set(uintptr_t address, int length, bool reads_too, std::string& error) {
    if (length != 1 && length != 2 && length != 4 && length != 8) {
        error = "the length is 1, 2, 4 or 8";
        return -1;
    }
    if (address % static_cast<uintptr_t>(length) != 0) {
        error = "the address must be a multiple of the length";
        return -1;
    }
    State& s = state();
    std::lock_guard<std::mutex> lock(s.mutex);
    int index = -1;
    for (int i = 0; i < kSlots; ++i) {
        if (!s.slots[i].on) {
            index = i;
            break;
        }
    }
    if (index < 0) {
        error = "all four watchpoints are in use (bp off)";
        return -1;
    }
    if (!s.handler) {
        s.handler = AddVectoredExceptionHandler(1, on_exception);
        if (!s.handler) {
            error = "the exception handler could not be added";
            return -1;
        }
    }
    if (!s.keeper) {
        s.keeper_wake = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        s.keeper = CreateThread(nullptr, 0, keeper_main, nullptr, 0, nullptr);
    }
    s.slots[index].address = address;
    s.slots[index].length = length;
    s.slots[index].reads_too = reads_too;
    s.slots[index].on = true;
    s.active.fetch_add(1);
    arm_round(s, true);
    return index;
}

void Watchpoints::disarm() {
    State& s = state();
    std::lock_guard<std::mutex> lock(s.mutex);
    for (Slot& slot : s.slots) slot = Slot{};
    s.active.store(0);
    arm_round(s, true);
    s.armed.clear();
}

void Watchpoints::clear() {
    disarm();
    State& s = state();
    std::lock_guard<std::mutex> lock(s.mutex);
    s.total.store(0);
    for (WatchHit& hit : s.ring) hit = WatchHit{};
}

Watchpoints::Slot Watchpoints::slot(int index) const {
    State& s = state();
    std::lock_guard<std::mutex> lock(s.mutex);
    if (index < 0 || index >= kSlots) return Slot{};
    return s.slots[index];
}

bool Watchpoints::any() const { return state().active.load() > 0; }

uint64_t Watchpoints::total() const { return state().total.load(); }

size_t Watchpoints::threads_armed() const {
    State& s = state();
    std::lock_guard<std::mutex> lock(s.mutex);
    return s.armed.size();
}

std::vector<WatchHit> Watchpoints::last(size_t count) const {
    State& s = state();
    const uint64_t total = s.total.load();
    const uint64_t kept = std::min<uint64_t>(total, kRing);
    const uint64_t take = std::min<uint64_t>(kept, count);
    std::vector<WatchHit> out;
    for (uint64_t n = total - take; n < total; ++n) {
        const WatchHit hit = s.ring[n % kRing];
        if (hit.order == n + 1) out.push_back(hit);
    }
    return out;
}

std::vector<WatchHit> Watchpoints::first(size_t count) const {
    State& s = state();
    const uint64_t total = s.total.load();
    const uint64_t kept = std::min<uint64_t>(total, kRing);
    const uint64_t begin = total - kept;
    std::vector<WatchHit> out;
    for (uint64_t n = begin; n < total && out.size() < count; ++n) {
        const WatchHit hit = s.ring[n % kRing];
        if (hit.order == n + 1) out.push_back(hit);
    }
    return out;
}

// ---- the probe's command ----------------------------------------------------

std::string Probe::cmd_watchpoint(const std::vector<std::string>& a) {
    static const char* kUsage =
        "bp ADDR [LEN] [rw]   watch writes to LEN bytes (1 2 4 8; 4 if left out) at ADDR; rw: reads too\n"
        "bp                   what is watched and how many hits there are\n"
        "bp sum               the hits counted by the place in the code\n"
        "bp hits [N]          the last N hits in full (8 if left out); bp first [N]: the first N\n"
        "bp off               stop watching, keep the hits;  bp clear: stop and forget them\n";
    if (!memory_->live()) return "bp: only in the running game\n";
    if (!writing_) return "bp: off (tools\\install.ps1 -Probe -Lab turns it on)\n";
    Watchpoints& points = Watchpoints::instance();
    const std::string verb = a.size() > 1 ? a[1] : std::string();

    auto status = [&]() {
        std::string out;
        for (int i = 0; i < Watchpoints::kSlots; ++i) {
            const Watchpoints::Slot slot = points.slot(i);
            if (!slot.on) continue;
            out += text("slot %d: %s of %d byte(s) at 0x%llX (%s)\n", i, slot.reads_too ? "reads and writes" : "writes",
                        slot.length, static_cast<unsigned long long>(slot.address), where(slot.address).c_str());
        }
        if (out.empty()) out = "nothing is watched\n";
        out += text("%llu hit(s) since the last clear; %zu thread(s) carry the watchpoints\n",
                    static_cast<unsigned long long>(points.total()), points.threads_armed());
        return out;
    };
    auto show = [&](const std::vector<WatchHit>& hits) {
        static const char* kNames[16] = {"rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi",
                                         "r8",  "r9",  "r10", "r11", "r12", "r13", "r14", "r15"};
        std::string out;
        for (const WatchHit& hit : hits) {
            out += text("#%llu thread %lu slot %d: now 0x%llX, after %s\n", static_cast<unsigned long long>(hit.order),
                        static_cast<unsigned long>(hit.thread), hit.slot, static_cast<unsigned long long>(hit.value),
                        where(static_cast<uintptr_t>(hit.rip)).c_str());
            for (int k = 0; k < 16; ++k) {
                out += text("%s%s=0x%llX", k % 4 == 0 ? "   " : " ", kNames[k],
                            static_cast<unsigned long long>(hit.reg[k]));
                if (k % 4 == 3) out += "\n";
            }
            out += "   called from:";
            for (int k = 0; k < hit.frame_count; ++k) {
                out += text("%s%s", k == 0 ? " " : " <- ", where(static_cast<uintptr_t>(hit.frames[k])).c_str());
            }
            out += "\n   at rsp:";
            for (int k = 0; k < hit.stack_count; ++k)
                out += text(" %llX", static_cast<unsigned long long>(hit.stack[k]));
            out += "\n";
        }
        if (hits.empty()) out = "no hits\n";
        return out;
    };

    if (verb.empty()) return status();
    if (verb == "help") return kUsage;
    if (verb == "off") {
        points.disarm();
        return status();
    }
    if (verb == "clear") {
        points.clear();
        return status();
    }
    if (verb == "hits" || verb == "first") {
        size_t count = 8;
        if (a.size() > 2) {
            if (auto n = vmod::parse_int(a[2]); n && *n > 0) count = static_cast<size_t>(*n);
        }
        count = std::min<size_t>(count, Watchpoints::kRing);
        return show(verb == "hits" ? points.last(count) : points.first(count));
    }
    if (verb == "sum") {
        // Place in the code and the first two callers: enough to tell paths apart.
        struct Key {
            uint64_t rip, c0, c1;
            bool operator<(const Key& o) const {
                return rip != o.rip ? rip < o.rip : c0 != o.c0 ? c0 < o.c0 : c1 < o.c1;
            }
        };
        std::map<Key, std::pair<size_t, uint64_t>> groups;  // count, first order
        for (const WatchHit& hit : points.last(Watchpoints::kRing)) {
            const Key key{hit.rip, hit.frame_count > 0 ? hit.frames[0] : 0, hit.frame_count > 1 ? hit.frames[1] : 0};
            auto& group = groups[key];
            if (group.first++ == 0) group.second = hit.order;
        }
        std::string out;
        for (const auto& [key, group] : groups) {
            out += text("%zu x after %s <- %s <- %s (first: #%llu)\n", group.first,
                        where(static_cast<uintptr_t>(key.rip)).c_str(), where(static_cast<uintptr_t>(key.c0)).c_str(),
                        where(static_cast<uintptr_t>(key.c1)).c_str(), static_cast<unsigned long long>(group.second));
        }
        if (out.empty()) out = "no hits\n";
        return out + status();
    }

    uint64_t address = 0;
    std::string error;
    if (!address_of(verb, address, error)) return std::string(kUsage) + "bp: " + error + "\n";
    int length = 4;
    bool reads_too = false;
    for (size_t k = 2; k < a.size(); ++k) {
        if (a[k] == "rw") {
            reads_too = true;
        } else if (auto n = vmod::parse_int(a[k]); n) {
            length = static_cast<int>(*n);
        } else {
            return std::string(kUsage);
        }
    }
    const int slot = points.set(static_cast<uintptr_t>(address), length, reads_too, error);
    if (slot < 0) return "bp: " + error + "\n";
    return status();
}

}  // namespace probe
