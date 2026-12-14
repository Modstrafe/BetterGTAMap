// What this version of the mod can do in the game, and how sure that is.
//
// One table for the whole project: sdk/data/capabilities.json. It is built
// into the mod (and into the editor), so the two can never disagree about
// what a version supports. Every entry names its evidence: a finding of the
// knowledge base (docs/kb/nalezy.md) or the tests.
//
// A package (package.h) names the capabilities it needs. One it needs that is
// not usable here is the reason the package is refused, in words a person can
// read; nothing is ever quietly replaced by something else.
//
// While the game runs, the mod writes what holds in THIS run (the build of the
// game, the natives that were found) to capabilities.json in its folder, for
// the editor.
#pragma once

#include <string>
#include <string_view>
#include <vector>

namespace shop::caps {

enum class Status {
    Verified,      // seen working in the game twice, once after a restart
    Experimental,  // seen working once, or only through a developer tool
    Unverified,    // implemented and tested without the game
    Unsupported,   // not implemented, or tried and it did not work
    Blocked,       // waits for a named decision or permission
    Unknown,       // nobody has tried
};

const char* name(Status status);
/// False for a word that is not a status.
bool parse_status(std::string_view word, Status* out);

struct Capability {
    std::string id;
    std::string area;
    std::string title;
    Status status = Status::Unknown;
    std::string evidence;
    std::string note;

    /// True when content that needs it may be activated: verified,
    /// experimental or unverified. The other three do nothing in the game.
    bool usable() const {
        return status == Status::Verified || status == Status::Experimental || status == Status::Unverified;
    }
};

struct Table {
    std::string runtime;              // the version of the mod the table describes
    std::vector<std::string> builds;  // the builds of the game it was made for
    std::vector<Capability> list;

    const Capability* find(std::string_view id) const;
    /// False for one that is not in the table at all.
    bool usable(std::string_view id) const;
    /// Why `id` cannot be used, for a person; empty when it can.
    std::string why_not(std::string_view id) const;
    /// Sets the status of one entry for this run; nothing for an unknown id.
    void set(std::string_view id, Status status, std::string note);
    /// Every usable entry whose id starts with `prefix` becomes unsupported.
    void turn_off(std::string_view prefix, const std::string& note);
};

/// Reads a table in the format of sdk/data/capabilities.json. An entry
/// without an id or with an unknown status makes the whole text an error.
bool parse(std::string_view json, Table* out, std::string* error);

/// The table that was built into this binary.
const Table& built_in();

/// What the mod writes for the editor while the game runs.
std::string report_text(const Table& table, const std::string& game_build, const std::string& time);

}  // namespace shop::caps
