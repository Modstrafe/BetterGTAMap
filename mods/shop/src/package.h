// A package (.mmgta, or .vodka as it was called first; the same file inside):
// what a creator shares and a player drops into the mod's `packages` folder. The mod reads it itself at the start of the game; the
// player edits nothing and registers nothing by hand.
//
// The file (schema 2) is a ZIP archive whose entries are stored, not
// compressed, so that any ZIP tool can open it and this reader stays small:
//
//   manifest.json                 who made it, what it needs, and the size and
//                                 SHA-256 of every other entry
//   commerce/properties.json      {"properties": [ <premises, format 1>, ... ]}
//   photography/<name>.png        listing pictures, named by a property's "picture"
//   doors/definitions.json        door plans                (needs door.access)
//   vehicles/presets.json         vehicle presets           (needs vehicle.customize)
//   commerce/tuning.json          tuning packages for sale  (needs tuning.listing)
//
// It holds the creator's changes and nothing of the game: models are named,
// never carried. Nothing in it is ever run.
//
// A package is taken whole or not at all:
//   - refused, with the reason, when the file is damaged, an entry does not
//     match its hash, the mod is too old for it, it was made for another build
//     of the game, a capability it requires is not usable (capabilities.h), a
//     package it depends on is missing, or an id in it is already taken;
//   - content that needs a capability the package calls optional is left out,
//     and a note says what was left out and why.
//
// Taking a package away is deleting its file (or moving it into
// `packages\disabled`): at the next start its listings are gone. What the
// player bought stays in the ownership record, so putting the package back
// gives the property back and never charges again.
#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <string_view>
#include <vector>

#include "capabilities.h"
#include "catalog.h"

namespace shop::package {

inline constexpr int kSchema = 2;
inline constexpr size_t kMaxFile = 32u << 20;   // a whole package
inline constexpr size_t kMaxEntry = 8u << 20;   // one entry
inline constexpr size_t kMaxEntries = 512;
inline constexpr size_t kMaxProperties = 16;    // per package: the app lists at most 16 of the mod's
inline constexpr size_t kMaxProps = 256;        // per property

struct Entry {
    std::string path;  // forward slashes, relative, [A-Za-z0-9._-] in each part
    std::string data;
};

/// True for a path an entry may have: no drive, no "..", no backslash, no
/// empty part, at most 200 bytes.
bool safe_path(std::string_view path);

/// Reads a ZIP archive whose entries are all stored. Compressed or encrypted
/// entries, ZIP64, unsafe or repeated paths, a wrong CRC and anything beyond
/// the limits above are errors.
bool read_zip(std::string_view bytes, std::vector<Entry>* out, std::string* error);
/// Writes one (tests, tools). Entries are stored in the order given.
std::string write_zip(const std::vector<Entry>& entries);

struct FileRef {
    std::string path;
    uint64_t size = 0;
    std::string sha256;
};

struct Dependency {
    std::string id;
    std::string version;  // the least version; empty: any
};

struct Manifest {
    int schema = 0;
    std::string id;
    std::string name;
    std::string version;
    std::string creator;
    std::string description;
    std::string runtime;                    // the least version of the mod
    std::vector<std::string> game_builds;   // the builds it was checked with; none: unchecked
    std::vector<std::string> requires_caps;
    std::vector<std::string> optional_caps;
    std::vector<Dependency> dependencies;
    std::vector<std::string> conflicts;
    std::vector<FileRef> files;
};

bool parse_manifest(std::string_view text, Manifest* out, std::string* error);
std::string manifest_text(const Manifest& manifest);

/// -1, 0 or 1 for "1.2.3"-like versions; parts that are missing count as 0.
int compare_versions(std::string_view a, std::string_view b);

/// An opened package: the manifest and the entries it lists, each checked
/// against its size and hash.
struct Package {
    Manifest manifest;
    std::vector<Entry> entries;  // without manifest.json
    const Entry* find(std::string_view path) const;
};
bool open(std::string_view bytes, Package* out, std::string* error);

/// Builds the bytes of a package from a manifest (its `files` are filled in
/// here) and the entries. For tests and tools; the editor writes the same format.
std::string build(Manifest manifest, const std::vector<Entry>& entries);

enum class State { Active, Refused, Disabled };
const char* name(State state);

struct Result {
    std::string file;  // the file's name
    State state = State::Refused;
    std::string id;
    std::string name;
    std::string version;
    std::string creator;
    std::string reason;                   // why it was refused
    std::vector<std::string> notes;       // what was left out, and other things worth knowing
    std::vector<std::string> properties;  // the ids it added to the catalog
};

struct Report {
    std::vector<Result> packages;
    size_t count(State state) const;
};

struct Options {
    std::string runtime_version;          // this mod's version
    std::string game_build;               // the build of the game this mod works with
    const caps::Table* capabilities = nullptr;
    std::filesystem::path cache;          // where the pictures of packages are unpacked
};

/// True for a file name a package may have: *.mmgta or *.vodka, in any case.
bool is_package_name(const std::filesystem::path& path);

/// Every package in `folder`, in name order, added to the catalog or refused;
/// those in `folder\disabled` are named and left alone. A missing folder holds none.
Report add_folder(Catalog& catalog, const std::filesystem::path& folder, const Options& options);

/// packages-state.json: what `add_folder` did, for a person and for the editor.
std::string state_text(const Report& report, const std::string& time);

}  // namespace shop::package
