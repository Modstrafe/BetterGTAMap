// Which brakes were bought for which vehicle, and the counter of the auto
// shop's row (shoprow.h): what it says and what its keys do. No game in here.
#pragma once

#include <cstdint>
#include <filesystem>
#include <map>
#include <optional>
#include <set>
#include <string>
#include <string_view>

#include "brakes.h"

namespace garage {

struct Vehicle {
    std::set<std::string> owned;  // "stock" comes with every vehicle and is not listed
    std::string fitted;           // empty: never bought anything
};

/// By the vehicle's model: two of a model have the same brakes.
struct Garage {
    std::map<uint64_t, Vehicle> vehicles;

    /// The kit bought and fitted, or an empty text.
    const std::string& fitted(uint64_t model) const;
    bool owns(uint64_t model, const std::string& kit) const;
    /// On any vehicle.
    bool owns_anywhere(const std::string& kit) const;

    std::string text() const;
    /// Nothing when it is not such a file.
    static std::optional<Garage> parse(std::string_view text);
};

/// The row's counter: one kit is on offer, Left and Right change it, Select buys
/// or fits it.
class Counter {
public:
    /// The player came to the row, or changed the vehicle. The kit on offer is
    /// the fitted one's successor, or the fitted one when that is the last.
    void arrive(const Garage& garage, uint64_t model, const std::string& fitted_now);
    void turn(int by);

    struct Press {
        enum class What { Nothing, Fit, Pay } what = What::Nothing;
        const brakes::Kit* kit = nullptr;
    };
    /// `cash`: in the pocket; nothing when it is not known. `free`: no money is taken.
    Press press(const Garage& garage, std::optional<int64_t> cash, bool free);
    /// The payment is over. Without `ok` the line says so until the next key.
    void paid(bool ok);

    /// The line at the bottom of the screen.
    std::string line(const Garage& garage, std::optional<int64_t> cash, bool free) const;

    const brakes::Kit& kit() const;
    uint64_t model() const { return model_; }

private:
    enum class State { Offer, TooPoor, Paying, Failed };
    const brakes::Kit* needed(const Garage& garage) const;
    uint64_t model_ = 0;
    std::string fitted_;
    size_t at_ = 0;
    State state_ = State::Offer;
};

}  // namespace garage
