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
//   interiors/transitions.json    {"transitions": [ ... ]}: entrances that move the
//                                 player to a spot inside and back, each as
//                                 transition.h says and with the "property" it
//                                 belongs to          (needs interior.transition)
//
// It holds the creator's changes and nothing of the game: models are named,
// never carried. Nothing in it is ever run.
//
// A package is taken whole or not at all:
//   - refused, with the reason, when the file is damaged, an entry does not
//     match its hash, the mod is too old for it, it was made for another build
//     of the game, a capability it requires is not usable (capabilities.h), a
//     package it depends on is missing, or an id in it is already taken. The
//     report names what is in the way: the missing or refused package, the
//     circle of packages that wait for each other, the package that has the
//     property already (`Result::code` and `with`);
//   - content that needs a capability the package calls optional is left out,
//     and a note says what was left out and why.
//
// Taking a package away is deleting its file (or moving it into
// `packages\disabled`): at the next start, or at once when the mod looks at
// the folder while the game runs (reload.h), its listings are gone. What the
// player bought stays in the ownership record, so putting the package back
// gives the property back and never charges again.
//
// An update is a file with a higher version, beside the old one or in its
// place. The last copy of every file that worked is kept (`Kept`); when the
// file that is there now cannot be used, that copy is used in its stead, and
// the report says so.
#pragma once

#include <cstdint>
#include <filesystem>
#include <map>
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

/// Why a package was refused, for a program; `Result::reason` is for a person.
enum class Code {
    None,
    Unreadable,     // the file could not be read: a copy under way, perhaps
    Damaged,        // not a package, or not the one that was made
    Runtime,        // made for a newer mod
    GameBuild,      // made for another build of the game
    Capability,     // requires something the mod cannot do (in this run)
    Content,        // an entry of it is wrong
    SamePackage,    // another file holds the same package
    OlderVersion,   // another file holds a newer version of it
    Dependency,     // a package it needs is missing, too old, refused or switched off
    Cycle,          // it and what it needs wait for each other
    Conflict,       // it and an active package exclude each other
    PropertyTaken,  // a property of it is another package's, or the catalog's
};
const char* name(Code code);

struct Result {
    std::string file;  // the file's name
    State state = State::Refused;
    std::string id;
    std::string name;
    std::string version;
    std::string creator;
    Code code = Code::None;
    std::string reason;                   // why it was refused
    std::vector<std::string> with;        // the packages that are the reason, by id
    /// Active with the last copy that worked: the file itself cannot be used,
    /// for what `code` and the first note say.
    bool previous = false;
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
    /// Of two files with the same package the one with the higher version is
    /// taken. False: the first by file name.
    bool newest = false;
};

/// The bytes of the last copy of each package file that worked, by file name.
using Kept = std::map<std::string, std::string>;
/// The copies in `folder`; a missing one holds none.
Kept read_kept(const std::filesystem::path& folder);
/// Makes `folder` hold exactly these. False when something could not be written.
bool write_kept(const std::filesystem::path& folder, const Kept& kept);

/// True for a file name a package may have: *.mmgta or *.vodka, in any case.
bool is_package_name(const std::filesystem::path& path);

/// Every package in `folder`, in name order, added to the catalog or refused;
/// those in `folder\disabled` are named and left alone. A missing folder holds none.
/// With `kept`, a file that cannot be used is replaced by its last copy that
/// could, and `kept` is brought up to date.
Report add_folder(Catalog& catalog, const std::filesystem::path& folder, const Options& options, Kept* kept = nullptr);

/// packages-state.json: what `add_folder` did, for a person and for the editor.
std::string state_text(const Report& report, const std::string& time);

}  // namespace shop::package
