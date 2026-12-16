// Brake kits bought for a vehicle and fitted to it: what may be bought, the
// order in which it is paid for, and what is remembered.
//
// The order is that of a property (purchases.h), for the same reason: the
// purchase is on the disk before the game is asked for the money, and one the
// last run did not finish is owned at the next start.
//
// `Port` is the door to the game. Nobody knows yet where the game keeps a
// vehicle's brakes, so the only one there is, `no_port`, is closed, and
// nothing is sold through a closed door: no money is taken for a kit that
// would change nothing.
//
// One thread: the mod's own. The game's thread is only reached through a Port
// and through wallet.h.
#pragma once

#include <filesystem>
#include <map>
#include <optional>
#include <set>
#include <string>
#include <vector>

#include "brakes.h"
#include "wallet.h"

namespace brakes {

class Port {
public:
    virtual ~Port() = default;
    /// Why kits cannot reach the game now; empty when they can.
    virtual std::string closed() const = 0;
    /// The vehicle as the game has it, with its own brakes.
    virtual std::optional<Vehicle> read(const std::string& vehicle) = 0;
    /// Gives the vehicle these brakes. `stock`: puts back exactly what was there.
    virtual bool apply(const std::string& vehicle, const Effect& effect, bool stock) = 0;
};

Port& no_port();

class Workshop {
public:
    /// `file`: where it is remembered, one for each save slot.
    Workshop(const Table& table, Port& port, std::filesystem::path file);

    struct Answer {
        bool ok = false;
        std::string reason;  // what is said to the player
    };

    /// Whether `kit` could be bought for `vehicle` now, and if not, why.
    Answer offer(const std::string& vehicle, const std::string& kit);
    /// Buys it and fits it; `step` carries it through.
    Answer buy(const std::string& vehicle, const std::string& kit);
    /// Fits a kit the vehicle has already, or the stock brakes. Free.
    Answer fit(const std::string& vehicle, const std::string& kit);

    struct Event {
        enum class Kind { Bought, Refused, Recovered, NotApplied } kind;
        std::string vehicle, kit, note;
    };
    /// Once at the start.
    std::vector<Event> recover();
    /// Often: the purchase under way.
    std::vector<Event> step();
    /// The vehicle is in the world (again): its brakes are put on.
    Answer arrived(const std::string& vehicle);

    std::string fitted(const std::string& vehicle) const;
    bool owns(const std::string& vehicle, const std::string& kit) const;
    /// False: the file is there and cannot be read. Nothing is sold then, and
    /// the file is left as it is.
    bool readable() const { return readable_; }

private:
    struct Entry {
        std::string fitted = "stock";
        std::set<std::string> owned;
        std::string pending;  // a kit that is being paid for
    };
    struct Buying {
        std::string vehicle, kit;
        wallet::ChargeHandle handle;
    };

    void load();
    bool save() const;
    Answer put_on(const std::string& vehicle, const std::string& kit);
    bool owned_anywhere(const std::string& kit) const;

    const Table& table_;
    Port& port_;
    std::filesystem::path file_;
    bool readable_ = true;
    std::map<std::string, Entry> entries_;
    std::optional<Buying> buying_;
};

}  // namespace brakes
