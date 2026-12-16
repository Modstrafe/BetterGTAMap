// Hardware watchpoints for the probe: "who writes this address?"
//
// A watchpoint puts an address into the processor's debug registers of every
// thread of the process. When a thread writes there (or reads, if asked), the
// processor raises a single-step exception right after the instruction; our
// handler notes where the thread was (instruction, registers, call stack, a
// few words of its stack) and lets it go on. Nothing of the title's code is
// changed.
//
// Lab only: it changes the context of the title's threads, so it hangs on the
// same switch as the write commands (lab.on, tools\install.ps1 -Lab).
#pragma once

#include <cstddef>
#include <cstdint>
#include <string>
#include <vector>

namespace probe {

struct WatchHit {
    uint32_t thread = 0;
    int slot = 0;
    uint64_t order = 0;        // 1 for the first hit since the last clear
    uint64_t rip = 0;          // the instruction AFTER the one that touched the address
    uint64_t value = 0;        // what the address held right after
    uint64_t reg[16] = {};     // rax rcx rdx rbx rsp rbp rsi rdi r8..r15
    uint64_t frames[32] = {};  // return addresses, innermost first
    int frame_count = 0;
    uint64_t stack[16] = {};  // the words at rsp
    int stack_count = 0;
};

class Watchpoints {
public:
    static constexpr int kSlots = 4;
    static constexpr size_t kRing = 256;

    static Watchpoints& instance();

    /// Watches `length` bytes (1, 2, 4 or 8) at `address`; the address must
    /// be a multiple of the length. Returns the slot, or -1 with `error`.
    int set(uintptr_t address, int length, bool reads_too, std::string& error);
    /// Stops watching (all slots) and forgets the hits.
    void clear();
    /// Stops watching but keeps the hits.
    void disarm();

    struct Slot {
        bool on = false;
        uintptr_t address = 0;
        int length = 0;
        bool reads_too = false;
    };
    Slot slot(int index) const;
    bool any() const;

    /// How many hits there were since the last clear (the ring keeps the last kRing).
    uint64_t total() const;
    /// The newest `count` hits, oldest of them first.
    std::vector<WatchHit> last(size_t count) const;
    /// The first `count` hits since the last clear that are still in the ring.
    std::vector<WatchHit> first(size_t count) const;
    /// Threads that carry the watchpoints now.
    size_t threads_armed() const;

private:
    Watchpoints() = default;
};

}  // namespace probe
