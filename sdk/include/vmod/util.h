// Small helpers shared by every mod.
#pragma once

#include <cstdint>
#include <filesystem>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include <windows.h>

namespace vmod {

std::wstring widen(std::string_view utf8);
std::string narrow(std::wstring_view wide);

/// Full path of a loaded module (the mod's own DLL, when given its handle).
std::filesystem::path module_path(HMODULE module);

/// Where a mod keeps its files, and the name it goes by.
struct ModHome {
    std::filesystem::path data;  // mods\VodkaShop for mods\VodkaShop.dll
    std::wstring name;           // "VodkaShop": the log is <name>.log in `data`
    bool told = false;           // the folder came from the environment
};

/// A mod's folder is the one named like its DLL, beside the DLL. A DLL that
/// is loaded as a copy under another name (hot reload: docs/kb/hot-reload.md)
/// has to be told its folder instead: whoever loads it sets the environment
/// variable `data_dir_variable(copy)` to the folder before LoadLibrary, and
/// the mod's name is then that folder's.
///
/// Reads the module's path and the environment, nothing else: safe under
/// the loader's lock. DllMain is where to ask, since the variable is taken
/// away again once LoadLibrary has returned.
ModHome mod_home(HMODULE module);

/// The variable `mod_home` looks for: VMOD_DATA_DIR_<the DLL's file name>,
/// e.g. VMOD_DATA_DIR_VodkaShop.dll. One per file name, so that telling one
/// mod its folder tells no other.
std::wstring data_dir_variable(const std::filesystem::path& dll);

std::optional<std::string> read_file(const std::filesystem::path& path);

/// Writes beside the target and renames over it, so a crash mid-write never
/// leaves half a file (ownership records must survive anything).
bool write_file_atomic(const std::filesystem::path& path, std::string_view data);

/// The same, and the bytes are on the disk before the old file is replaced:
/// what was written survives the PC losing power right after the call. Costs
/// a disk flush, so it is for the few files that hold what the player paid
/// for, not for files written by the thousand.
bool write_file_durable(const std::filesystem::path& path, std::string_view data);

/// SHA-256 of the bytes as 64 lower-case hex digits; empty when the system's
/// hash provider cannot be opened.
std::string sha256_hex(std::string_view data);

/// CRC-32 as ZIP files use it (polynomial 0xEDB88320).
uint32_t crc32(std::string_view data);

/// Jenkins one-at-a-time over the lower-cased text: how RAGE titles name
/// models and other assets.
uint32_t joaat(std::string_view text);

/// Decimal or 0x-prefixed hex, with an optional leading minus.
std::optional<int64_t> parse_int(std::string_view text);

/// Expands %NAME% parts from the environment.
std::wstring expand_env(std::wstring_view text);

/// Local time as 2026-12-12T18:05:33.
std::string timestamp_iso();
/// Local time as 20261212-180533, for folder names.
std::string timestamp_compact();

std::string lower(std::string_view text);

}  // namespace vmod
