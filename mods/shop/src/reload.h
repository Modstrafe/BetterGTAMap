// The packages folder while the game runs: a package that is put in, changed,
// taken away or moved to `disabled` is noticed, and the catalog that follows
// from it takes the place of the one before in one step.
//
//   - The folder is only looked at (names, sizes, times) every two seconds.
//     Files are read once two looks in a row show the same, so a copy that is
//     under way is waited for.
//   - The whole folder is then settled anew from the catalog without packages
//     (package.h `add_folder`): every file is checked as a whole before
//     anything of it counts. What comes out is a new catalog beside the old
//     one; nothing of the old one is changed in place.
//   - A file that cannot be used leaves things as they were: the last copy of
//     it that worked goes on being used. With "updates" those copies are kept
//     in `packages\.previous`, and so serve at the next start as well; without
//     it they last as long as the game runs.
//   - The ownership record and the player's money are no part of this and are
//     not touched: a property whose package is gone stays owned in the record,
//     and is there again when the package is.
//
// What a change means for the world and for the app is the caller's to carry
// out (dllmain.cpp). Nothing here knows a game.
#pragma once

#include <cstdint>
#include <filesystem>
#include <optional>
#include <string>
#include <vector>

#include "package.h"

namespace shop::package {

struct Seen {
    std::string file;
    uintmax_t size = 0;
    int64_t time = 0;
    bool operator==(const Seen&) const = default;
};
/// The package files of a folder and of its `disabled`, in order. A missing
/// folder holds none; nothing when it could not be listed.
std::optional<std::vector<Seen>> look_at(const std::filesystem::path& folder);

/// Decides when the folder is to be read again.
class Watcher {
public:
    /// The folder was read as it was in `state`. `unreadable`: a file of it
    /// could not be read, so it is read again a few times though nothing changes.
    void read(std::vector<Seen> state, bool unreadable);
    /// One look; true when the folder is to be read now.
    bool look(const std::vector<Seen>& now);

private:
    static constexpr int kRetries = 5;
    std::vector<Seen> read_;
    std::vector<Seen> last_;
    bool unreadable_ = false;
    int retries_ = 0;
};

/// The properties that are in one catalog and not, or not the same, in the other.
struct Changes {
    std::vector<std::string> added;
    std::vector<std::string> changed;
    std::vector<std::string> removed;
    bool none() const { return added.empty() && changed.empty() && removed.empty(); }
};
Changes changes_of(const Catalog& before, const Catalog& after);

struct Setup {
    Catalog base;  // the catalog without packages
    std::filesystem::path folder;
    Options options;
    /// Which capability the options' table gives: package.live_reload and
    /// package.update.
    bool live = false;
    bool updates = false;
    uint64_t look_every_ms = 2000;
};

class Packages {
public:
    struct News {
        Catalog catalog;
        Report report;
        Changes changes;      // against the catalog of the time before
        std::string problem;  // the copies could not be written; empty: all well
    };

    explicit Packages(Setup setup);
    /// The first time, at the start.
    News load();
    /// Often, with the time in milliseconds. Something when the folder changed
    /// and was settled again. `hold`: a purchase is under way, so not now.
    std::optional<News> look(uint64_t now, bool hold);

private:
    News settle();

    Setup setup_;
    Kept kept_;
    Catalog current_;
    Watcher watcher_;
    uint64_t next_ = 0;
};

}  // namespace shop::package
