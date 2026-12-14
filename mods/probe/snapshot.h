// Snapshots: what the process's memory held at one moment, kept in files so
// that it can be studied later, without the game.
//
// A recording is a folder:
//   pages.bin   every different 4 KB page seen so far, once (a page that did not
//               change from one snapshot to the next, or that is found in two
//               places, is not written again)
//   01.snap     which memory there was and, for every page of it, where its
//               content is in pages.bin
//   01.txt      the same in words; 01.png a picture of the game's window
//
// A snapshot holds the writable memory and all of the title's module. These
// files contain the game's own data: they stay on the machine they were made
// on, beside the game, and never go into the repository or to anyone else.
#pragma once

#include <cstdint>
#include <filesystem>
#include <memory>
#include <optional>
#include <string>
#include <vector>

#include "memory.h"
#include "vmod/title.h"

namespace probe {

// ---- the files -----------------------------------------------------------------

struct SnapHeader {
    char magic[8];  // "VMSNAP1"
    uint32_t version;
    uint32_t header_bytes;
    uint64_t time;  // FILETIME, UTC
    uint64_t title_base;
    uint64_t title_size;
    uint32_t section_count;
    uint32_t module_count;
    uint32_t region_count;
    uint32_t reserved;
    uint64_t page_count;
    /// How many pages pages.bin held once this snapshot was complete.
    uint64_t stored_pages;
    char build[32];
    char label[160];
};
struct SnapSection {
    uint64_t begin;
    uint64_t size;
    uint32_t executable;
    char name[20];
};
struct SnapModule {
    uint64_t base;
    uint64_t size;
    char name[112];
};
struct SnapRegion {
    uint64_t base;
    uint64_t size;
    uint64_t block;
    uint32_t protect;
    uint32_t type;
    /// The region's first entry in the page table.
    uint64_t first_page;
};
/// A page table entry: 0 a page of zeros, 1 a page that is not in the store
/// (it could not be read, or the store was full), else its number in
/// pages.bin plus 2.
constexpr uint64_t kPageZero = 0;
constexpr uint64_t kPageMissing = 1;
/// What page_id answers for an address the snapshot does not cover.
constexpr uint64_t kPageNone = ~uint64_t{0};

// ---- taking them (inside the process) ------------------------------------------

class Recorder {
public:
    struct Options {
        /// pages.bin does not grow beyond this.
        uint64_t max_store_bytes = uint64_t{60} << 30;
        /// No snapshot is started with less room than this on the disk.
        uint64_t min_free_bytes = uint64_t{20} << 30;
        /// How many different pages the table that finds a page's content in
        /// the store has room for at first (a power of two); it doubles as it fills.
        size_t first_slots = size_t{1} << 22;
    };
    struct Result {
        std::filesystem::path file;
        size_t regions = 0;
        uint64_t pages = 0;
        uint64_t zero = 0;     // pages of zeros
        uint64_t known = 0;    // content the store already had
        uint64_t fresh = 0;    // pages written now
        uint64_t missing = 0;  // unreadable, or no room left
        uint64_t bytes_written = 0;
        unsigned ms = 0;
    };

    Recorder();
    ~Recorder();
    Recorder(const Recorder&) = delete;
    Recorder& operator=(const Recorder&) = delete;

    /// Starts a recording in `dir` (created; it must not hold one already).
    bool open(const std::filesystem::path& dir, const Options& options, std::string& error);
    bool is_open() const { return store_ != nullptr; }
    const std::filesystem::path& dir() const { return dir_; }
    size_t taken() const { return taken_; }

    /// Writes `<name>.snap`. The game keeps running meanwhile: a snapshot is
    /// not one instant, which is fine for state that holds still for a while.
    bool take(const std::string& name, const std::string& label, const std::optional<vmod::Title>& title, Result& out,
              std::string& error);

private:
    struct Slot {
        uint64_t h1;
        uint32_t h2;
        uint32_t page_plus1;
    };
    uint64_t intern(const uint8_t* page, Result& out);
    bool flush();
    void grow();

    std::filesystem::path dir_;
    Options options_;
    void* store_ = nullptr;  // HANDLE of pages.bin
    uint64_t stored_ = 0;    // pages in the store, buffered ones included
    bool broken_ = false;    // a write failed: nothing more is stored
    size_t taken_ = 0;
    Slot* slots_ = nullptr;
    size_t capacity_ = 0;
    size_t used_ = 0;
    uint8_t* pending_ = nullptr;  // pages not yet written
    size_t pending_pages_ = 0;
    uint8_t* chunk_ = nullptr;  // memory is copied here, a piece at a time
};

// ---- reading them (anywhere) ---------------------------------------------------

class MappedFile {
public:
    MappedFile() = default;
    ~MappedFile();
    MappedFile(const MappedFile&) = delete;
    MappedFile& operator=(const MappedFile&) = delete;
    bool open(const std::filesystem::path& file);
    const uint8_t* data() const { return data_; }
    uint64_t size() const { return size_; }

private:
    void* file_ = nullptr;
    void* mapping_ = nullptr;
    const uint8_t* data_ = nullptr;
    uint64_t size_ = 0;
};

class Snapshot final : public Memory {
public:
    static std::unique_ptr<Snapshot> open(const std::filesystem::path& file, std::shared_ptr<MappedFile> store,
                                          std::string& error);

    size_t read(uintptr_t address, void* out, size_t size) const override;
    void regions(bool writable_only, PageVector<Region>& out) const override;
    bool region_at(uintptr_t address, Region& out) const override;
    std::string where(uintptr_t address) const override;
    std::string modules() const override;
    bool live() const override { return false; }

    const std::string& name() const { return name_; }
    std::string label() const;
    const SnapHeader& header() const { return *header_; }
    std::optional<vmod::Title> title() const;
    /// What the page at the address held, as a name for its content: equal ids
    /// mean equal content. kPageNone outside the snapshot.
    uint64_t page_id(uintptr_t address) const;
    /// The page's content (zeros for kPageZero), or null if there is none.
    const uint8_t* page(uint64_t id) const;

private:
    const SnapRegion* region_of(uintptr_t address) const;

    MappedFile file_;
    std::shared_ptr<MappedFile> store_;
    std::string name_;
    const SnapHeader* header_ = nullptr;
    const SnapSection* sections_ = nullptr;
    const SnapModule* modules_ = nullptr;
    const SnapRegion* regions_ = nullptr;
    const uint64_t* table_ = nullptr;
    mutable const SnapRegion* last_ = nullptr;
};

/// The snapshots of one recording, in the order they were taken.
class Session {
public:
    static std::shared_ptr<Session> open(const std::filesystem::path& dir, std::string& error);
    size_t count() const { return snapshots_.size(); }
    const Snapshot& at(size_t index) const { return *snapshots_[index]; }
    /// By number as listed ("2") or by name ("02").
    std::optional<size_t> find(const std::string& text) const;
    const std::filesystem::path& dir() const { return dir_; }

private:
    std::filesystem::path dir_;
    std::vector<std::unique_ptr<Snapshot>> snapshots_;
};

}  // namespace probe
