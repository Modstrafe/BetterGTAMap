// What the player owns: one file per save slot, in the mod's own folder.
//
// The title's save files are never written. The game saves the money it has
// after a purchase by itself; what was bought is ours to remember.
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

class Store {
public:
    /// Opens (or starts) the record of one slot: <folder>/<slot>.json.
    bool open(const std::filesystem::path& folder, const std::string& slot);

    bool owns(const std::string& id) const;
    const std::vector<Owned>& owned() const { return owned_; }
    const std::string& slot() const { return slot_; }
    int64_t spent() const;

    /// Records a purchase and writes the file; false when it cannot be written
    /// (the purchase is still held in memory). `write` false: memory only,
    /// `save` writes it later.
    bool add(const std::string& id, int64_t price, bool write = true);

    bool save() const;

private:

    std::filesystem::path file_;
    std::string slot_ = "default";
    std::vector<Owned> owned_;
};

}  // namespace shop
