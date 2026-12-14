#include "wallet.h"

#include <atomic>
#include <cstdio>
#include <mutex>
#include <vector>

#include "catalog.h"
#include "vmod/log.h"
#include "vmod/world.h"

namespace wallet {

namespace {

// ---- the game's money (vmod/world.h) ---------------------------------------------
//
// Both are called on a game script thread, from inside the Real Estate app's
// event filter (a `vmod::native::ScriptScope` is open there, so the title's
// functions may be called). They must not wait and must not write files.

/// The pocket: what the game's take function pays from.
std::optional<int64_t> game_money() {
    const auto balances = vmod::world::balances();
    if (!balances) return std::nullopt;
    return balances->pocket;
}

std::mutex g_payments_mutex;
std::vector<vmod::world::PaymentHandle> g_payments;  // asked for, their end not yet logged
std::atomic<int> g_tag{0};

/// The game books a take on its own time: the payment is asked for here, and
/// its end is logged by `report`. True when it was not refused at once.
bool game_take(int64_t amount) {
    vmod::world::PaymentHandle payment = vmod::world::pay(amount, ++g_tag);
    if (payment->state.load() == vmod::world::State::Failed) return false;
    std::lock_guard<std::mutex> lock(g_payments_mutex);
    g_payments.push_back(std::move(payment));
    return true;
}

/// A charge the game books on its own time.
class GameCharge final : public Charge {
public:
    explicit GameCharge(vmod::world::PaymentHandle payment) : payment_(std::move(payment)) {}

    ChargeState state() override {
        if (!payment_->finished()) return ChargeState::Waiting;
        if (payment_->state.load() == vmod::world::State::Done) return ChargeState::Taken;
        // `accepted` is set only once the game's take function was called and
        // gave a transaction: a failure before that left the money alone.
        return payment_->accepted ? ChargeState::Unknown : ChargeState::NotTaken;
    }

    std::string note() override {
        if (!payment_->finished()) return "the game has not booked it yet";
        char text[200];
        if (payment_->state.load() == vmod::world::State::Done) {
            std::snprintf(text, sizeof text, "%lld taken from the pocket (%lld before, %lld after, %u ms)",
                          static_cast<long long>(payment_->amount), static_cast<long long>(payment_->before.pocket),
                          static_cast<long long>(payment_->after.pocket), payment_->waited_ms);
            return text;
        }
        return payment_->error;
    }

private:
    vmod::world::PaymentHandle payment_;
};

ChargeHandle game_ask(int64_t amount) {
    return std::make_shared<GameCharge>(vmod::world::pay(amount, ++g_tag));
}

/// A charge that had ended when it was made (a source with only `take`).
class EndedCharge final : public Charge {
public:
    EndedCharge(ChargeState state, std::string note) : state_(state), note_(std::move(note)) {}
    ChargeState state() override { return state_; }
    std::string note() override { return note_; }

private:
    ChargeState state_;
    std::string note_;
};

// ---- end of the game's money ------------------------------------------------------

std::atomic<std::optional<int64_t> (*)()> g_money{game_money};
std::atomic<bool (*)(int64_t)> g_take{game_take};
std::atomic<ChargeHandle (*)(int64_t)> g_ask{game_ask};

}  // namespace

Source game_source() {
    Source source;
    source.money = game_money;
    source.take = game_take;
    source.ask = game_ask;
    return source;
}

void use(const Source& source) {
    g_money = source.money ? source.money : game_money;
    g_take = source.take ? source.take : game_take;
    // A source that only takes is asked through its take; the game's own
    // source is the one in use when nothing was given at all.
    g_ask = source.ask ? source.ask : (source.take ? nullptr : game_ask);
}

ChargeHandle ask(int64_t amount) {
    if (amount <= 0) return std::make_shared<EndedCharge>(ChargeState::NotTaken, "nothing to take");
    if (auto fn = g_ask.load()) return fn(amount);
    const bool taken = take(amount);
    return std::make_shared<EndedCharge>(taken ? ChargeState::Taken : ChargeState::NotTaken,
                                         taken ? "taken" : "the source refused to take it");
}

std::optional<int64_t> money() { return g_money.load()(); }

bool take(int64_t amount) { return g_take.load()(amount); }

Payment pay(int64_t price, bool buy_without_money) {
    Payment out;
    if (price <= 0) {
        out.bought = true;
        out.reason = "free";
        return out;
    }
    const std::string asked = shop::format_money(price, "$");
    const std::optional<int64_t> have = money();
    if (!have) {
        if (buy_without_money) {
            out.bought = true;
            out.reason = "the money is not known: recorded, the price " + asked + " was NOT charged";
        } else {
            out.reason = "the money is not known (shop.json \"buy_without_money\" is false)";
        }
        return out;
    }
    // The game's take leaves at least 1 in the pocket.
    if (*have <= price) {
        out.reason = "not enough money: " + shop::format_money(*have, "$") + " for " + asked;
        return out;
    }
    if (!take(price)) {
        out.reason = "the money (" + asked + ") could not be taken";
        return out;
    }
    out.bought = true;
    out.charged = true;
    out.reason = asked + " asked of the pocket (" + shop::format_money(*have, "$") + " before)";
    return out;
}

void report() {
    std::vector<vmod::world::PaymentHandle> done;
    {
        std::lock_guard<std::mutex> lock(g_payments_mutex);
        for (auto it = g_payments.begin(); it != g_payments.end();) {
            if ((*it)->finished()) {
                done.push_back(std::move(*it));
                it = g_payments.erase(it);
            } else {
                ++it;
            }
        }
    }
    for (const auto& payment : done) {
        if (payment->state.load() == vmod::world::State::Done) {
            VLOG("wallet: %lld taken from the pocket (%lld before, %lld after, %u ms)",
                 static_cast<long long>(payment->amount), static_cast<long long>(payment->before.pocket),
                 static_cast<long long>(payment->after.pocket), payment->waited_ms);
        } else {
            VWARN("wallet: %lld could NOT be taken: %s (the purchase stays recorded)",
                  static_cast<long long>(payment->amount), payment->error.c_str());
        }
    }
}

}  // namespace wallet
