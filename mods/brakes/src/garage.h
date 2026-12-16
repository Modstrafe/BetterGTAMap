// Which brakes were bought for which vehicle, and the counter of the auto
// shop's row (shoprow.h): what it says and what its keys do. No game in here.
//
// A kit bought once can be put back for nothing. The factory's brakes cost money
// like any: new discs and new pads.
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
    /// The factory brakes are never in it: new ones are bought each time, as
    /// the old ones went when the first kit came.
    std::set<std::string> owned;
    std::string fitted;  // empty: never bought anything
};

/// By the vehicle's model: two of a model have the same brakes.
struct Garage {
    std::map<uint64_t, Vehicle> vehicles;

    /// The kit bought and fitted, or an empty text.
    const std::string& fitted(uint64_t model) const;
    bool owns(uint64_t model, const std::string& kit) const;

    std::string text() const;
    /// Nothing when it is not such a file.
    static std::optional<Garage> parse(std::string_view text);
};

/// What the page of the brakes shows, laid out as the shop's own parts are.
struct Page {
    std::string name, about, status;
    int64_t price = -1;    // -1: none is shown
    bool applied = false;  // the shop says so itself, in the player's language
    uint32_t at = 0, of = 0;
};

/// The page's counter: one kit is on offer, Left and Right change it, Select buys
/// or fits it.
class Counter {
public:
    /// The player opened the page, or changed the vehicle. The kit on offer is the
    /// fitted one, as with the shop's own parts.
    /// `of`: what kind of vehicle it is; it must outlive the counter.
    void arrive(uint64_t model, const brakes::Class& of, const std::string& fitted_now);
    void turn(int by);

    struct Press {
        enum class What { Nothing, Fit, Pay } what = What::Nothing;
        const brakes::Kit* kit = nullptr;
    };
    /// `cash`: in the pocket; nothing when it is not known. `free`: no money is taken.
    Press press(const Garage& garage, std::optional<int64_t> cash, bool free);
    /// The payment is over. Without `ok` the line says so until the next key.
    void paid(bool ok);

    Page page(const Garage& garage, std::optional<int64_t> cash, bool free) const;

    const brakes::Kit& kit() const;
    int64_t price() const;
    uint64_t model() const { return model_; }

private:
    enum class State { Offer, TooPoor, Paying, Failed };
    uint64_t model_ = 0;
    const brakes::Class* class_ = nullptr;
    std::string fitted_;
    size_t at_ = 0;
    State state_ = State::Offer;
};

}  // namespace garage
