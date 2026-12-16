// Where the probe reads from: the process it is in, or a snapshot of one
// (snapshot.h). Every command works on either.
#pragma once

#include <cstddef>
#include <cstdint>
#include <string>
#include <vector>

namespace probe {

constexpr size_t kPage = 4096;

// The probe's lists hold addresses and values of the title, so a scan would
// find them again. They live in pages of their own, which scans and snapshots
// leave out.
void* page_alloc(size_t bytes);
void page_free(void* pages);
/// Whether [begin, begin+size) touches pages that page_alloc gave out.
bool own_pages(uintptr_t begin, size_t size);

template <class T>
struct PageAllocator {
    using value_type = T;
    PageAllocator() = default;
    template <class U>
    PageAllocator(const PageAllocator<U>&) {}
    T* allocate(size_t count) { return static_cast<T*>(page_alloc(count * sizeof(T))); }
    void deallocate(T* pages, size_t) { page_free(pages); }
    template <class U>
    bool operator==(const PageAllocator<U>&) const {
        return true;
    }
    template <class U>
    bool operator!=(const PageAllocator<U>&) const {
        return false;
    }
};
template <class T>
using PageVector = std::vector<T, PageAllocator<T>>;

struct Region {
    uintptr_t base;
    size_t size;
    uint32_t protect;
    uint32_t type;
    /// Where the allocation the region is part of starts.
    uintptr_t block;
};

bool can_read(uint32_t protect);
bool can_write(uint32_t protect);

class Memory {
public:
    virtual ~Memory() = default;
    /// Copies up to `size` bytes; the answer is how many, counted from the
    /// start, could be read.
    virtual size_t read(uintptr_t address, void* out, size_t size) const = 0;
    /// The committed, readable regions in rising order.
    virtual void regions(bool writable_only, PageVector<Region>& out) const = 0;
    /// The region the address is in, if it is committed.
    virtual bool region_at(uintptr_t address, Region& out) const = 0;
    /// A place outside the title in words: "heap, block 0x..+0x..", "x.dll+0x..".
    virtual std::string where(uintptr_t address) const = 0;
    /// The loaded modules, a line each.
    virtual std::string modules() const = 0;
    /// The running process (true) or a snapshot of one.
    virtual bool live() const = 0;

    bool read_exact(uintptr_t address, void* out, size_t size) const { return read(address, out, size) == size; }
};

/// The process the probe is in.
const Memory& live_memory();

}  // namespace probe
