// The player's money, as far as the mod can know it, and the rule for paying
// for a purchase made in the game's own Real Estate app.
//
// The game's money is read and changed through a "source": two functions.
// The game's own (`game_source`, the default) reads the pocket with
// `vmod::world::balances` and takes with `vmod::world::pay`, which the game
// books a moment later: `take` only asks, and `report` logs how it ended.
#pragma once

#include <cstdint>
#include <memory>
#include <optional>
#include <string>

namespace wallet {

/// How a charge that was asked for stands.
enum class ChargeState {
    Waiting,   // asked, the game has not booked it yet
    Taken,     // the player's money went down
    NotTaken,  // refused before the game was asked to take anything: the money is untouched
    Unknown,   // the game accepted the take, but the balances were not seen to move in time
};

/// One charge, asked for with `ask`. Any thread.
class Charge {
public:
    virtual ~Charge() = default;
    virtual ChargeState state() = 0;
    /// For the log: what happened, in words.
    virtual std::string note() = 0;
};
using ChargeHandle = std::shared_ptr<Charge>;

struct Source {
    /// The money the player has; nothing when it cannot be told.
    std::optional<int64_t> (*money)() = nullptr;
    /// Takes `amount` from the player; false when it was not taken.
    bool (*take)(int64_t amount) = nullptr;
    /// Asks for `amount` and gives a handle on how it ends. Without one,
    /// `ask` uses `take` and the charge has ended when it returns.
    ChargeHandle (*ask)(int64_t amount) = nullptr;
};

/// The game's own money (wallet.cpp): the source in use until `use` is called.
Source game_source();

/// Puts another source in place (tests). Any thread, before purchases begin.
void use(const Source& source);

std::optional<int64_t> money();
bool take(int64_t amount);

/// Asks the source in use for `amount` (above 0) and returns at once; the
/// handle tells how it ended. Any thread; does no file I/O and does not wait.
/// The purchases (purchases.h) call it only after the purchase is written down.
ChargeHandle ask(int64_t amount);

struct Payment {
    bool bought = false;   // the purchase may be recorded
    bool charged = false;  // the price was taken from the player
    std::string reason;    // for the log
};

/// Pays `price` through the source in use:
///   - money known and more than the price (the game's take leaves at least 1
///     in the pocket): it is taken, then the purchase may be recorded;
///   - money known and not more than the price, or the take fails: refused;
///   - money unknown: refused, unless `buy_without_money` (then bought, not charged).
/// May be called on a game thread: it does no file I/O and does not wait.
Payment pay(int64_t price, bool buy_without_money);

/// On the mod's own thread, often: logs the game's payments that ended.
void report();

}  // namespace wallet
