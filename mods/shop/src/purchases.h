// A purchase made in the game's own app, from the press of "Buy" to a record
// on the disk: the order of the steps is what keeps the player's money safe.
//
//   1. `request`, on the game's thread: looks only (catalog, record, money).
//      Nothing is taken and nothing is written there.
//   2. `step`, on the mod's own thread: the purchase is written into the
//      ownership record as "pending" and flushed to the disk.
//      Could not be written -> refused; nothing was charged.
//   3. Only then is the game asked for the money (wallet.h, `ask`).
//   4. Taken -> owned: the record is written again without the pending entry.
//      Not taken -> the pending entry is taken out; nothing is owned.
//
// So at no moment has the player paid for something the disk knows nothing
// about. What a crash or a power cut can leave behind is a pending entry:
//
//   - `recover`, at the next start, makes every pending entry owned. The money
//     may or may not have been taken (the game writes its own save on its own
//     time), and the rule is: never keep the money without giving the
//     property. The price of that rule is a property that, rarely, was not
//     paid for.
//   - The same rule decides a charge the game accepted but whose balances
//     were not seen to move in time (`ChargeState::Unknown`): owned.
//
// A second "Buy" on the same property while the first is under way is
// refused, so one property is never charged twice. A record that could not be
// read at the start sells nothing: what it holds might be sold again.
//
// No game is needed to test this: the wallet's source and the record's writes
// can both be replaced (wallet.h `use`, store.h `testing::fail_record_writes`).
#pragma once

#include <cstdint>
#include <mutex>
#include <string>
#include <vector>

#include "shop.h"
#include "wallet.h"

namespace shop {

class Purchases {
public:
    explicit Purchases(Shop& shop) : shop_(shop) {}

    /// What `shop.json` "buy_without_money" says: with the money unknown, a
    /// purchase is recorded without a charge (true) or refused (false).
    void set_buy_without_money(bool allowed) { buy_without_money_ = allowed; }

    struct Answer {
        bool accepted = false;  // the purchase is under way; the app may show it as bought
        std::string reason;     // for the log
    };

    /// "Buy" was pressed. On a game thread, in a script: reads the money,
    /// writes no file, does not wait. The rest happens in `step`.
    Answer request(const std::string& id);

    enum class Kind {
        Bought,     // owned now: put its props up, show it as owned
        Refused,    // not owned, nothing charged: show it for sale again
        Recovered,  // a purchase the last run did not finish: owned now
        NotSaved,   // owned in memory; the record could not be written (tried again at every step)
        Saved,      // a record that could not be written before is written now
    };
    struct Event {
        Kind kind = Kind::Bought;
        std::string id;
        int64_t price = 0;
        bool charged = false;  // the money was seen to go down
        std::string note;      // for the log
    };

    /// Once, at the start, on the mod's thread, before any `step`.
    std::vector<Event> recover();

    /// Often, on the mod's thread: takes every purchase as far as it can go
    /// now and tells what happened.
    std::vector<Event> step();

    /// True while a purchase of `id` is under way.
    bool busy(const std::string& id) const;
    /// Purchases that have not ended, the ones whose record is not written included.
    size_t in_flight() const;

private:
    enum class Stage { Requested, Charging, Owning, Saving };
    struct Entry {
        std::string id;
        int64_t price = 0;
        bool charge = true;
        bool charged = false;
        Stage stage = Stage::Requested;
        wallet::ChargeHandle handle;
        std::string note;
        bool told_not_saved = false;
        bool dropped = false;  // refused; only its "not pending" still has to reach the disk
    };

    /// True when the entry has ended and can be forgotten.
    bool advance(Entry& entry, std::vector<Event>& out);
    bool busy_locked(const std::string& id) const;

    Shop& shop_;
    bool buy_without_money_ = true;
    mutable std::mutex mutex_;  // guards entries_ and working_
    std::vector<Entry> entries_;
    std::vector<std::string> working_;  // the ids `step` is busy with right now
};

}  // namespace shop
