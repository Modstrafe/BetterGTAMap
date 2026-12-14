// What the player owns: one file per save slot, in the mod's own folder.
//
// The title's save files are never written. The game saves the money it has
// after a purchase by itself; what was bought is ours to remember.
//
// The file also holds the purchases that are under way ("pending"): written
// down BEFORE the player's money is asked for, and taken out when the
// purchase is owned or was refused (purchases.h). A pending entry found at the
// next start is a purchase the last run did not finish.
#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <vector>

namespace shop {

struct Owned {
    std::string id;
    int64_t price = 0;
    std::string bought_at;
};

/// A purchase that was begun and has not ended.
struct Pending {
    std::string id;
    int64_t price = 0;
    std::string asked_at;
    bool charge = true;  // false: recorded without taking money (free, or the money is not known)
};

class Store {
public:
    /// Opens (or starts) the record of one slot: <folder>/<slot>.json. False
    /// when a record is there and cannot be read: nothing is sold or written
    /// then (`readable`), so that a damaged record is never overwritten and
    /// what it held is never sold a second time.
    bool open(const std::filesystem::path& folder, const std::string& slot);
    bool readable() const { return readable_; }

    bool owns(const std::string& id) const;
    const std::vector<Owned>& owned() const { return owned_; }
    const std::string& slot() const { return slot_; }
    int64_t spent() const;

    /// Records a purchase and writes the file; false when it cannot be written
    /// (the purchase is still held in memory). `write` false: memory only,
    /// `save` writes it later. A pending entry of the same id ends with it.
    bool add(const std::string& id, int64_t price, bool write = true);

    const std::vector<Pending>& pending() const { return pending_; }
    bool is_pending(const std::string& id) const;
    /// In memory; `save` puts it on the disk. Nothing for one that is owned.
    void set_pending(Pending entry);
    void drop_pending(const std::string& id);

    /// Writes the record so that it survives a power cut (util.h,
    /// `write_file_durable`). False when it cannot be written, or when the
    /// record on the disk was unreadable at `open`.
    bool save() const;

private:
    std::filesystem::path file_;
    std::string slot_ = "default";
    std::vector<Owned> owned_;
    std::vector<Pending> pending_;
    bool readable_ = true;
};

namespace testing {
/// The next `count` writes of any ownership record fail (a full disk, a
/// folder that cannot be written). Below 0: all of them, until set again.
void fail_record_writes(int count);
}  // namespace testing

}  // namespace shop
