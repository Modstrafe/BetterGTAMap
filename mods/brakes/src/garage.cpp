#include "garage.h"

#include <cstdio>

#include "vmod/json.h"
#include "vmod/world.h"

namespace garage {

namespace {

const std::string kNone;

const std::vector<brakes::Kit>& kits() { return brakes::Table::built_in().kits; }

/// "Best at 200 to 590 C."
std::string best_text(const brakes::Kit& kit) {
    const auto [from, to] = brakes::best_at(kit);
    const auto tens = [](double v) { return std::to_string(static_cast<int>(v / 10 + 0.5) * 10); };
    return from < 45 ? "Holds up to " + tens(to) + " C." : "Best at " + tens(from) + " to " + tens(to) + " C.";
}

}  // namespace

const std::string& Garage::fitted(uint64_t model) const {
    const auto it = vehicles.find(model);
    return it == vehicles.end() ? kNone : it->second.fitted;
}

bool Garage::owns(uint64_t model, const std::string& kit) const {
    const auto it = vehicles.find(model);
    return it != vehicles.end() && it->second.owned.count(kit) != 0;
}

std::string Garage::text() const {
    // Only ids of the built-in table and numbers: nothing needs escaping.
    std::string out = "{\n  \"format\": 1,\n  \"vehicles\": {";
    bool first = true;
    for (const auto& [model, vehicle] : vehicles) {
        char key[24];
        std::snprintf(key, sizeof key, "0x%016llX", static_cast<unsigned long long>(model));
        out += std::string(first ? "\n" : ",\n") + "    \"" + key + "\": { \"fitted\": \"" + vehicle.fitted + "\", \"owned\": [";
        first = false;
        bool comma = false;
        for (const std::string& kit : vehicle.owned) {
            out += std::string(comma ? ", " : "") + "\"" + kit + "\"";
            comma = true;
        }
        out += "] }";
    }
    return out + "\n  }\n}\n";
}

std::optional<Garage> Garage::parse(std::string_view text) {
    const auto doc = vmod::json::parse(text);
    if (!doc.ok() || !doc.value["vehicles"].is_object()) return std::nullopt;
    Garage garage;
    for (const auto& [name, v] : doc.value["vehicles"].o) {
        Vehicle vehicle;
        // A kit this version does not know is left out: it could not be fitted.
        if (v["owned"].is_array()) {
            for (const auto& kit : v["owned"].a) {
                if (kit.as_str() != kits().front().id && brakes::Table::built_in().find(kit.as_str())) vehicle.owned.insert(kit.as_str());
            }
        }
        vehicle.fitted = v["fitted"].as_str();
        if (vehicle.fitted != kits().front().id && !vehicle.owned.count(vehicle.fitted)) vehicle.fitted = kits().front().id;
        garage.vehicles[vmod::world::key_of(name)] = std::move(vehicle);
    }
    return garage;
}

void Counter::arrive(uint64_t model, const brakes::Class& of, const std::string& fitted_now) {
    model_ = model;
    class_ = &of;
    fitted_ = fitted_now;
    state_ = State::Offer;
    at_ = 0;
    for (size_t k = 0; k < kits().size(); ++k) {
        if (kits()[k].id == fitted_now) at_ = k;
    }
}

void Counter::turn(int by) {
    if (state_ == State::Paying) return;
    const int n = static_cast<int>(kits().size());
    at_ = static_cast<size_t>(((static_cast<int>(at_) + by) % n + n) % n);
    state_ = State::Offer;
}

const brakes::Kit& Counter::kit() const { return kits()[at_]; }

int64_t Counter::price() const { return class_ ? brakes::price_for(kit(), *class_) : kit().price_top; }

Counter::Press Counter::press(const Garage& garage, std::optional<int64_t> cash, bool free) {
    using What = Press::What;
    if (state_ == State::Paying) return {};
    state_ = State::Offer;
    if (kit().id == fitted_) return {};
    if (garage.owns(model_, kit().id)) {
        fitted_ = kit().id;
        return {What::Fit, &kit()};
    }
    if (free) {
        fitted_ = kit().id;
        return {What::Fit, &kit()};
    }
    // The game drops an empty wallet: a dollar has to stay in it.
    if (!cash || *cash <= price()) {
        state_ = State::TooPoor;
        return {};
    }
    state_ = State::Paying;
    return {What::Pay, &kit()};
}

void Counter::paid(bool ok) {
    state_ = ok ? State::Offer : State::Failed;
    if (ok) fitted_ = kit().id;
}

Page Counter::page(const Garage& garage, std::optional<int64_t> cash, bool free) const {
    Page p;
    p.name = kit().name;
    p.about = kit().description + "  " + best_text(class_ ? brakes::for_class(kit(), *class_) : kit());
    p.at = static_cast<uint32_t>(at_ + 1);
    p.of = static_cast<uint32_t>(kits().size());
    if (kit().id == fitted_) {
        p.applied = true;
        p.status = "Applied";
        return p;
    }
    if (garage.owns(model_, kit().id)) {
        p.status = "Owned.  Space: install";
        return p;
    }
    p.price = price();
    if (state_ == State::Paying) p.status = "Paying...";
    else if (state_ == State::Failed) p.status = "The payment did not go through";
    else if (free) p.status = "Not charged.  Space: install";
    else if (state_ == State::TooPoor || !cash || *cash <= price()) p.status = "Not enough cash in your wallet";
    else p.status = "Not owned.  Space: buy with cash";
    return p;
}

}  // namespace garage
