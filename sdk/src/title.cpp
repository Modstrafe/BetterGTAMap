#include "vmod/title.h"

#include <algorithm>
#include <cstring>

#include <windows.h>

#include <psapi.h>

#include "vmod/util.h"

namespace vmod {

namespace {

std::wstring lower_w(std::wstring_view text) {
    std::wstring out(text);
    for (wchar_t& c : out) {
        if (c >= L'A' && c <= L'Z') c = static_cast<wchar_t>(c + 32);
    }
    return out;
}

/// Section headers of a mapped PE image.
std::vector<Section> sections_of(uintptr_t base, size_t image_size) {
    std::vector<Section> out;
    IMAGE_DOS_HEADER dos{};
    if (!safe_read(base, dos) || dos.e_magic != IMAGE_DOS_SIGNATURE) return out;
    IMAGE_NT_HEADERS64 nt{};
    uintptr_t nt_at = base + static_cast<uintptr_t>(dos.e_lfanew);
    if (!safe_read(nt_at, nt) || nt.Signature != IMAGE_NT_SIGNATURE) return out;
    uintptr_t first = nt_at + offsetof(IMAGE_NT_HEADERS64, OptionalHeader) + nt.FileHeader.SizeOfOptionalHeader;
    for (unsigned k = 0; k < nt.FileHeader.NumberOfSections; ++k) {
        IMAGE_SECTION_HEADER sh{};
        if (!safe_read(first + k * sizeof(IMAGE_SECTION_HEADER), sh)) break;
        Section s;
        s.name.assign(reinterpret_cast<const char*>(sh.Name), strnlen(reinterpret_cast<const char*>(sh.Name), 8));
        s.begin = base + sh.VirtualAddress;
        s.size = std::max<size_t>(sh.Misc.VirtualSize, sh.SizeOfRawData);
        if (sh.VirtualAddress >= image_size) continue;
        s.size = std::min(s.size, image_size - sh.VirtualAddress);
        s.executable = (sh.Characteristics & IMAGE_SCN_MEM_EXECUTE) != 0;
        out.push_back(std::move(s));
    }
    return out;
}

bool page_readable(DWORD protect) {
    if (protect & (PAGE_GUARD | PAGE_NOACCESS)) return false;
    const DWORD readable = PAGE_READONLY | PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READ |
                           PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
    return (protect & readable) != 0;
}

}  // namespace

std::optional<Title> find_title(const TitleQuery& query) {
    HANDLE process = GetCurrentProcess();
    std::vector<HMODULE> modules(1024);
    DWORD needed = 0;
    if (!EnumProcessModules(process, modules.data(), static_cast<DWORD>(modules.size() * sizeof(HMODULE)), &needed)) {
        return std::nullopt;
    }
    if (needed > modules.size() * sizeof(HMODULE)) {
        modules.resize(needed / sizeof(HMODULE));
        if (!EnumProcessModules(process, modules.data(), static_cast<DWORD>(modules.size() * sizeof(HMODULE)),
                                &needed)) {
            return std::nullopt;
        }
    }
    modules.resize(std::min<size_t>(modules.size(), needed / sizeof(HMODULE)));

    std::optional<Title> best;
    for (HMODULE module : modules) {
        std::filesystem::path path = module_path(module);
        std::wstring name = lower_w(path.filename().wstring());
        if (name.size() < 5 || name.substr(name.size() - 4) != L".dll") continue;
        std::wstring stem = name.substr(0, name.size() - 4);
        std::wstring build;
        for (const std::wstring& prefix : query.prefixes) {
            if (!prefix.empty() && stem.size() > prefix.size() && stem.compare(0, prefix.size(), prefix) == 0) {
                build = stem.substr(prefix.size());
                break;
            }
        }
        if (build.empty()) continue;
        MODULEINFO info{};
        if (!GetModuleInformation(process, module, &info, sizeof info)) continue;
        if (info.SizeOfImage < query.min_size) continue;
        if (best && best->size >= info.SizeOfImage) continue;
        Title t;
        t.base = reinterpret_cast<uintptr_t>(info.lpBaseOfDll);
        t.size = info.SizeOfImage;
        t.path = path.wstring();
        t.build = narrow(build);
        best = std::move(t);
    }
    if (best) best->sections = sections_of(best->base, best->size);
    return best;
}

Title make_title(uintptr_t base, size_t size, std::string build, bool executable) {
    Title t;
    t.base = base;
    t.size = size;
    t.build = std::move(build);
    Section s;
    s.name = ".test";
    s.begin = base;
    s.size = size;
    s.executable = executable;
    t.sections.push_back(std::move(s));
    return t;
}

std::optional<Pattern> parse_pattern(std::string_view text) {
    Pattern p;
    size_t k = 0;
    auto hex = [](char c) -> int {
        if (c >= '0' && c <= '9') return c - '0';
        if (c >= 'a' && c <= 'f') return c - 'a' + 10;
        if (c >= 'A' && c <= 'F') return c - 'A' + 10;
        return -1;
    };
    while (k < text.size()) {
        char c = text[k];
        if (c == ' ' || c == '\t' || c == ',') {
            ++k;
            continue;
        }
        if (c == '?') {
            ++k;
            if (k < text.size() && text[k] == '?') ++k;
            p.bytes.push_back(0);
            p.mask.push_back(0);
            continue;
        }
        if (k + 1 >= text.size()) return std::nullopt;
        int hi = hex(text[k]);
        int lo = hex(text[k + 1]);
        if (hi < 0 || lo < 0) return std::nullopt;
        p.bytes.push_back(static_cast<uint8_t>((hi << 4) | lo));
        p.mask.push_back(0xFF);
        k += 2;
    }
    if (p.bytes.empty()) return std::nullopt;
    // A pattern of wildcards alone matches everywhere: refuse it.
    if (std::none_of(p.mask.begin(), p.mask.end(), [](uint8_t m) { return m != 0; })) return std::nullopt;
    return p;
}

std::vector<uintptr_t> scan(uintptr_t begin, size_t size, const Pattern& pattern, size_t max_hits) {
    std::vector<uintptr_t> hits;
    const size_t n = pattern.bytes.size();
    if (n == 0 || size < n || max_hits == 0) return hits;
    // The first byte that must match: memchr jumps between its occurrences.
    size_t anchor = 0;
    while (anchor < n && pattern.mask[anchor] == 0) ++anchor;
    if (anchor == n) return hits;
    const uint8_t* data = reinterpret_cast<const uint8_t*>(begin);
    const uint8_t want = pattern.bytes[anchor];
    const size_t last = size - n;  // last valid start
    size_t at = 0;
    while (at <= last) {
        const void* found = std::memchr(data + at + anchor, want, last - at + 1);
        if (!found) break;
        at = static_cast<size_t>(static_cast<const uint8_t*>(found) - data) - anchor;
        bool match = true;
        for (size_t k = anchor + 1; k < n; ++k) {
            if (pattern.mask[k] && data[at + k] != pattern.bytes[k]) {
                match = false;
                break;
            }
        }
        if (match) {
            hits.push_back(begin + at);
            if (hits.size() >= max_hits) break;
        }
        ++at;
    }
    return hits;
}

std::vector<uintptr_t> scan_title(const Title& title, const Pattern& pattern, bool any_section, size_t max_hits) {
    std::vector<uintptr_t> hits;
    for (const Section& section : title.sections) {
        if (!any_section && !section.executable) continue;
        uintptr_t at = section.begin;
        const uintptr_t end = section.begin + section.size;
        // Readable neighbours are joined, so a match may span their border.
        uintptr_t run_begin = 0;
        uintptr_t run_end = 0;
        auto flush = [&]() {
            if (run_end > run_begin && hits.size() < max_hits) {
                auto found = scan(run_begin, run_end - run_begin, pattern, max_hits - hits.size());
                hits.insert(hits.end(), found.begin(), found.end());
            }
            run_begin = run_end = 0;
        };
        while (at < end && hits.size() < max_hits) {
            MEMORY_BASIC_INFORMATION mbi{};
            if (!VirtualQuery(reinterpret_cast<void*>(at), &mbi, sizeof mbi)) break;
            uintptr_t region_end = reinterpret_cast<uintptr_t>(mbi.BaseAddress) + mbi.RegionSize;
            uintptr_t piece_end = std::min(region_end, end);
            if (mbi.State == MEM_COMMIT && page_readable(mbi.Protect)) {
                if (run_end != at) {
                    flush();
                    run_begin = at;
                }
                run_end = piece_end;
            } else {
                flush();
            }
            if (region_end <= at) break;
            at = region_end;
        }
        flush();
        if (hits.size() >= max_hits) break;
    }
    return hits;
}

bool safe_read(uintptr_t address, void* out, size_t size) {
    if (address == 0 || size == 0) return false;
    SIZE_T done = 0;
    return ReadProcessMemory(GetCurrentProcess(), reinterpret_cast<void*>(address), out, size, &done) && done == size;
}

bool safe_write(uintptr_t address, const void* data, size_t size) {
    if (address == 0 || size == 0) return false;
    SIZE_T done = 0;
    return WriteProcessMemory(GetCurrentProcess(), reinterpret_cast<void*>(address), data, size, &done) && done == size;
}

namespace {

std::optional<int64_t> int_of(const json::Value& v) {
    if (v.is_int()) return v.i;
    if (v.is_string()) return parse_int(v.s);
    return std::nullopt;
}

bool matches_at(uintptr_t address, const Pattern& pattern) {
    std::vector<uint8_t> have(pattern.bytes.size());
    if (!safe_read(address, have.data(), have.size())) return false;
    for (size_t k = 0; k < have.size(); ++k) {
        if (pattern.mask[k] && have[k] != pattern.bytes[k]) return false;
    }
    return true;
}

}  // namespace

Resolved resolve_address(const Title& title, const json::Value& spec) {
    Resolved out;
    if (!spec.is_object()) {
        out.error = "the address is not an object";
        return out;
    }
    if (const json::Value* abs = spec.find("abs")) {
        auto v = int_of(*abs);
        if (!v || *v == 0) {
            out.error = "bad \"abs\"";
            return out;
        }
        out.address = static_cast<uintptr_t>(*v);
        return out;
    }
    if (const json::Value* rva = spec.find("rva")) {
        auto v = int_of(*rva);
        if (!v || *v <= 0 || static_cast<uint64_t>(*v) >= title.size) {
            out.error = "\"rva\" is outside the title";
            return out;
        }
        uintptr_t address = title.base + static_cast<uintptr_t>(*v);
        if (const json::Value* verify = spec.find("verify")) {
            auto pattern = parse_pattern(verify->as_str());
            if (!pattern) {
                out.error = "bad \"verify\" pattern";
                return out;
            }
            if (!matches_at(address, *pattern)) {
                out.error = "the bytes at the rva are not the ones in \"verify\" (another build?)";
                return out;
            }
        }
        out.address = address;
        return out;
    }
    if (const json::Value* text = spec.find("pattern")) {
        auto pattern = parse_pattern(text->as_str());
        if (!pattern) {
            out.error = "bad \"pattern\"";
            return out;
        }
        bool any_section = spec["section"].as_str() == "any";
        auto hits = scan_title(title, *pattern, any_section, 2);
        if (hits.empty()) {
            out.error = "the pattern was not found";
            return out;
        }
        if (hits.size() > 1) {
            out.error = "the pattern matches more than once: make it longer";
            return out;
        }
        uintptr_t address = hits[0] + static_cast<uintptr_t>(spec["offset"].as_int(0));
        const json::Value& rip = spec["rip"];
        if (rip.is_object()) {
            int64_t at = rip["at"].as_int(-1);
            int64_t len = rip["len"].as_int(-1);
            if (at < 0 || len < at + 4) {
                out.error = "bad \"rip\": needs \"at\" and \"len\"";
                return out;
            }
            int32_t displacement = 0;
            if (!safe_read(address + static_cast<uintptr_t>(at), displacement)) {
                out.error = "the RIP-relative operand cannot be read";
                return out;
            }
            address = address + static_cast<uintptr_t>(len) + static_cast<intptr_t>(displacement);
        }
        address += static_cast<uintptr_t>(spec["add"].as_int(0));
        uint8_t probe = 0;
        if (!safe_read(address, probe)) {
            out.error = "the resolved address is not readable";
            return out;
        }
        out.address = address;
        return out;
    }
    if (const json::Value* todo = spec.find("todo")) {
        out.error = "not found yet (" + todo->as_str() + ")";
        return out;
    }
    out.error = "the address needs \"rva\" or \"pattern\"";
    return out;
}

}  // namespace vmod
