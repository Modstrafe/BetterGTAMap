#include "memory.h"

#include <algorithm>
#include <cstdio>
#include <new>

#include <windows.h>

#include <psapi.h>

#include "vmod/util.h"

namespace probe {

namespace {

/// The pages page_alloc gave out and has not taken back.
struct OwnPages {
    void* base;
    size_t size;
};
OwnPages g_own[64];

constexpr uintptr_t kLowest = 0x10000;
constexpr uintptr_t kHighest = 0x7FFF'FFFE'FFFFull;

std::string text_of(const char* pattern, unsigned long long a, unsigned long long b) {
    char buffer[160];
    std::snprintf(buffer, sizeof buffer, pattern, a, b);
    return buffer;
}

class LiveMemory final : public Memory {
public:
    size_t read(uintptr_t address, void* out, size_t size) const override {
        SIZE_T got = 0;
        ReadProcessMemory(GetCurrentProcess(), reinterpret_cast<void*>(address), out, size, &got);
        return static_cast<size_t>(got);
    }

    void regions(bool writable_only, PageVector<Region>& out) const override {
        uintptr_t at = kLowest;
        MEMORY_BASIC_INFORMATION mbi{};
        while (at < kHighest && VirtualQuery(reinterpret_cast<void*>(at), &mbi, sizeof mbi) == sizeof mbi) {
            uintptr_t base = reinterpret_cast<uintptr_t>(mbi.BaseAddress);
            if (mbi.RegionSize == 0) break;
            if (mbi.State == MEM_COMMIT && can_read(mbi.Protect) && (!writable_only || can_write(mbi.Protect))) {
                out.push_back(Region{base, mbi.RegionSize, mbi.Protect, mbi.Type,
                                     reinterpret_cast<uintptr_t>(mbi.AllocationBase)});
            }
            at = base + mbi.RegionSize;
        }
    }

    bool region_at(uintptr_t address, Region& out) const override {
        MEMORY_BASIC_INFORMATION mbi{};
        if (VirtualQuery(reinterpret_cast<void*>(address), &mbi, sizeof mbi) != sizeof mbi) return false;
        if (mbi.State != MEM_COMMIT) return false;
        out = Region{reinterpret_cast<uintptr_t>(mbi.BaseAddress), mbi.RegionSize, mbi.Protect, mbi.Type,
                     reinterpret_cast<uintptr_t>(mbi.AllocationBase)};
        return true;
    }

    std::string where(uintptr_t address) const override {
        Region region{};
        if (!region_at(address, region)) return "not mapped";
        if (region.type == MEM_IMAGE) {
            wchar_t name[MAX_PATH];
            HMODULE module = reinterpret_cast<HMODULE>(region.block);
            if (GetModuleFileNameW(module, name, MAX_PATH)) {
                std::wstring file = name;
                size_t slash = file.find_last_of(L"\\/");
                if (slash != std::wstring::npos) file = file.substr(slash + 1);
                return vmod::narrow(file) + text_of("+0x%llx", address - region.block, 0);
            }
            return "image";
        }
        return std::string(region.type == MEM_MAPPED ? "mapped" : "heap") +
               text_of(", block 0x%llX+0x%llx", region.block, address - region.block);
    }

    std::string modules() const override {
        std::string out;
        HMODULE list[1024];
        DWORD bytes = 0;
        if (!EnumProcessModules(GetCurrentProcess(), list, sizeof list, &bytes))
            return "the modules cannot be listed\n";
        size_t count = std::min<size_t>(bytes / sizeof(HMODULE), 1024);
        for (size_t k = 0; k < count; ++k) {
            wchar_t name[MAX_PATH];
            MODULEINFO info{};
            if (!GetModuleFileNameW(list[k], name, MAX_PATH)) continue;
            GetModuleInformation(GetCurrentProcess(), list[k], &info, sizeof info);
            out += text_of("0x%012llX  %9llu  ", reinterpret_cast<uintptr_t>(list[k]), info.SizeOfImage) +
                   vmod::narrow(name) + "\n";
        }
        return out;
    }

    bool live() const override { return true; }
};

}  // namespace

void* page_alloc(size_t bytes) {
    void* pages = VirtualAlloc(nullptr, bytes ? bytes : 1, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    if (!pages) throw std::bad_alloc();
    for (OwnPages& own : g_own) {
        if (!own.base) {
            own = OwnPages{pages, bytes ? bytes : 1};
            return pages;
        }
    }
    VirtualFree(pages, 0, MEM_RELEASE);
    throw std::bad_alloc();
}

void page_free(void* pages) {
    if (!pages) return;
    for (OwnPages& own : g_own) {
        if (own.base == pages) own = OwnPages{nullptr, 0};
    }
    VirtualFree(pages, 0, MEM_RELEASE);
}

bool own_pages(uintptr_t begin, size_t size) {
    for (const OwnPages& own : g_own) {
        uintptr_t a = reinterpret_cast<uintptr_t>(own.base);
        if (own.size != 0 && a < begin + size && begin < a + own.size) return true;
    }
    return false;
}

bool can_read(uint32_t protect) {
    if (protect & (PAGE_GUARD | PAGE_NOACCESS | PAGE_WRITECOMBINE | PAGE_NOCACHE)) return false;
    uint32_t base = protect & 0xFF;
    return base == PAGE_READONLY || base == PAGE_READWRITE || base == PAGE_WRITECOPY || base == PAGE_EXECUTE_READ ||
           base == PAGE_EXECUTE_READWRITE || base == PAGE_EXECUTE_WRITECOPY;
}

bool can_write(uint32_t protect) {
    uint32_t base = protect & 0xFF;
    return base == PAGE_READWRITE || base == PAGE_WRITECOPY || base == PAGE_EXECUTE_READWRITE ||
           base == PAGE_EXECUTE_WRITECOPY;
}

const Memory& live_memory() {
    static const LiveMemory memory;
    return memory;
}

}  // namespace probe
