// Finding the title inside the layer's process, and addresses inside the title.
//
// The layer (larp, VODKA and their forks) writes a prepared copy of the title's
// executable to its cache as `larp-image-<16 hex>.dll` and maps it with the
// Windows loader, so the title is an ordinary loaded module. The 16 hex digits
// are the first half of the BLAKE3 hash of the original executable: they name
// the build. The DLLs the title ships are mapped the same way; the title itself
// is by far the largest.
#pragma once

#include <cstdint>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "vmod/json.h"

namespace vmod {

struct Section {
    std::string name;
    uintptr_t begin = 0;
    size_t size = 0;
    bool executable = false;
};

struct Title {
    uintptr_t base = 0;
    size_t size = 0;
    std::wstring path;
    /// The 16 hex digits from the module's file name.
    std::string build;
    std::vector<Section> sections;

    bool contains(uintptr_t address) const { return address >= base && address - base < size; }
};

struct TitleQuery {
    /// File name prefixes of the title's module, lower case.
    std::vector<std::wstring> prefixes{L"larp-image-"};
    /// Smaller modules with the prefix are the title's own DLLs.
    size_t min_size = size_t{32} << 20;
};

/// The title's module if it is mapped by now. Mods load before the title, so
/// this is asked again until it answers.
std::optional<Title> find_title(const TitleQuery& query);

/// A title described by hand over any memory (tests).
Title make_title(uintptr_t base, size_t size, std::string build, bool executable);

// ---- byte patterns ---------------------------------------------------------

struct Pattern {
    std::vector<uint8_t> bytes;
    /// 0xFF where the byte must match, 0 where anything does.
    std::vector<uint8_t> mask;
};

/// "48 8B 05 ?? ?? ?? ?? 48 85 C0": hex bytes, `?` or `??` for any byte.
std::optional<Pattern> parse_pattern(std::string_view text);

/// Every match in [begin, begin+size), at most `max_hits` of them.
std::vector<uintptr_t> scan(uintptr_t begin, size_t size, const Pattern& pattern, size_t max_hits);

/// Matches in the title's sections (only executable ones unless `any_section`),
/// reading only memory that is committed and readable.
std::vector<uintptr_t> scan_title(const Title& title, const Pattern& pattern, bool any_section, size_t max_hits);

// ---- memory ----------------------------------------------------------------

/// Reads that fail cleanly on an address that is not mapped.
bool safe_read(uintptr_t address, void* out, size_t size);
bool safe_write(uintptr_t address, const void* data, size_t size);

template <class T>
bool safe_read(uintptr_t address, T& out) {
    return safe_read(address, &out, sizeof(T));
}

// ---- address specifications ------------------------------------------------

struct Resolved {
    uintptr_t address = 0;
    /// Empty when resolved.
    std::string error;
    bool ok() const { return error.empty() && address != 0; }
};

/// Resolves an address written in a build file:
///
///   {"rva": "0x4dd7540", "verify": "48 89 5C 24 ??"}      a fixed offset in this build, with
///                                                         the bytes expected there
///   {"pattern": "48 8B 05 ?? ?? ?? ?? 48 85 C0",          a byte pattern that must match once;
///    "offset": 0,                                         bytes from the match to the instruction;
///    "rip": {"at": 3, "len": 7},                          follow its RIP-relative operand: the
///                                                         displacement is `at` bytes in, the
///                                                         instruction `len` bytes long;
///    "add": 0, "section": "any"}                          a final adjustment; search data too
///   {"abs": "0x7ff6..."}                                  an absolute address (tests)
Resolved resolve_address(const Title& title, const json::Value& spec);

}  // namespace vmod
