#include "workshop.h"

#include <utility>

#include "catalog.h"
#include "vmod/json.h"
#include "vmod/util.h"

namespace brakes {

using shop::format_money;
using vmod::json::Value;

namespace {

class NoPort final : public Port {
public:
    std::string closed() const override { return "brakes cannot be changed in this version of the game yet"; }
    std::optional<Vehicle> read(const std::string&) override { return std::nullopt; }
    bool apply(const std::string&, const Effect&, bool) override { return false; }
};

}  // namespace

Port& no_port() {
    static NoPort port;
    return port;
}

Workshop::Workshop(const Table& table, Port& port, std::filesystem::path file)
    : table_(table), port_(port), file_(std::move(file)) {
    load();
}

void Workshop::load() {
    std::error_code ec;
    if (!std::filesystem::exists(file_, ec) && !ec) return;
    readable_ = false;
    const auto text = vmod::read_file(file_);
    if (!text) return;
    const auto parsed = vmod::json::parse(*text);
    if (!parsed.ok() || parsed.value["format"].as_int() != 1 || !parsed.value["vehicles"].is_object()) return;
    for (const auto& [vehicle, v] : parsed.value["vehicles"].o) {
        Entry e;
        e.fitted = v["fitted"].as_str("stock");
        e.pending = v["pending"].as_str();
        // A kit this version does not know stays in the file: it was paid for.
        for (const Value& k : v["owned"].a) e.owned.insert(k.as_str());
        entries_[vehicle] = std::move(e);
    }
    readable_ = true;
}

bool Workshop::save() const {
    Value vehicles = Value::object();
    for (const auto& [vehicle, e] : entries_) {
        Value v = Value::object();
        v.set("fitted", Value::string(e.fitted));
        Value owned = Value::array();
        for (const std::string& k : e.owned) owned.push(Value::string(k));
        v.set("owned", std::move(owned));
        if (!e.pending.empty()) v.set("pending", Value::string(e.pending));
        vehicles.set(vehicle, std::move(v));
    }
    Value doc = Value::object();
    doc.set("format", Value::integer(1));
    doc.set("vehicles", std::move(vehicles));
    std::error_code ec;
    std::filesystem::create_directories(file_.parent_path(), ec);
    return vmod::write_file_durable(file_, vmod::json::dump(doc));
}

std::string Workshop::fitted(const std::string& vehicle) const {
    const auto it = entries_.find(vehicle);
    return it == entries_.end() ? "stock" : it->second.fitted;
}

bool Workshop::owns(const std::string& vehicle, const std::string& kit) const {
    if (kit == "stock") return true;
    const auto it = entries_.find(vehicle);
    return it != entries_.end() && it->second.owned.count(kit) > 0;
}

bool Workshop::owned_anywhere(const std::string& kit) const {
    for (const auto& [vehicle, e] : entries_) {
        if (e.owned.count(kit)) return true;
    }
    return false;
}

Workshop::Answer Workshop::offer(const std::string& vehicle, const std::string& id) {
    if (vehicle.empty()) return {false, "no vehicle"};
    const Kit* kit = table_.find(id);
    if (!kit) return {false, "there is no such kit"};
    if (!readable_) return {false, "the record of brakes cannot be read: nothing is sold until it is repaired"};
    if (const std::string why = port_.closed(); !why.empty()) return {false, why};
    if (owns(vehicle, id)) return {false, "this vehicle has it already"};
    if (buying_) return {false, "another purchase is under way"};
    for (const std::string& n : kit->needs) {
        if (!owned_anywhere(n)) return {false, "sold to owners of " + table_.find(n)->name};
    }
    const auto spec = port_.read(vehicle);
    if (!spec || !spec->sane()) return {false, "the vehicle cannot be read"};
    if (!brakes::fit(table_, *kit, spec->rim_radius)) return {false, "the wheels are too small for it"};
    const auto money = wallet::money();
    if (!money) return {false, "the money is not known"};
    // The game's take leaves at least 1 in the pocket.
    if (*money <= kit->price) return {false, "not enough money: " + format_money(*money, "$") + " for " + format_money(kit->price, "$")};
    return {true, format_money(kit->price, "$")};
}

Workshop::Answer Workshop::buy(const std::string& vehicle, const std::string& id) {
    Answer answer = offer(vehicle, id);
    if (!answer.ok) return answer;
    entries_[vehicle].pending = id;
    if (!save()) {
        entries_[vehicle].pending.clear();
        return {false, "the purchase could not be written down: nothing was charged"};
    }
    buying_ = Buying{vehicle, id, wallet::ask(table_.find(id)->price)};
    return answer;
}

std::vector<Workshop::Event> Workshop::step() {
    std::vector<Event> out;
    if (!buying_) return out;
    const auto state = buying_->handle ? buying_->handle->state() : wallet::ChargeState::NotTaken;
    if (state == wallet::ChargeState::Waiting) return out;
    const Buying b = std::move(*buying_);
    buying_.reset();
    const std::string note = b.handle ? b.handle->note() : "there was nothing to ask";
    Entry& e = entries_[b.vehicle];
    e.pending.clear();
    if (state == wallet::ChargeState::NotTaken) {
        // Should this not reach the disk, the kit is the player's at the next
        // start: the side on which no money is kept for nothing.
        save();
        out.push_back({Event::Kind::Refused, b.vehicle, b.kit, "the money was not taken (" + note + ")"});
        return out;
    }
    // Taken, or accepted and not seen to arrive: theirs (purchases.h).
    e.owned.insert(b.kit);
    const bool saved = save();
    out.push_back({Event::Kind::Bought, b.vehicle, b.kit, saved ? note : note + "; the record still says \"pending\""});
    if (const Answer on = put_on(b.vehicle, b.kit); !on.ok) {
        out.push_back({Event::Kind::NotApplied, b.vehicle, b.kit, on.reason});
    }
    return out;
}

std::vector<Workshop::Event> Workshop::recover() {
    std::vector<Event> out;
    if (!readable_) return out;
    for (auto& [vehicle, e] : entries_) {
        if (e.pending.empty()) continue;
        e.owned.insert(e.pending);
        e.fitted = e.pending;
        out.push_back({Event::Kind::Recovered, vehicle, e.pending, "the last run did not finish this purchase: owned now"});
        e.pending.clear();
    }
    if (!out.empty()) save();
    return out;
}

Workshop::Answer Workshop::put_on(const std::string& vehicle, const std::string& id) {
    if (const std::string why = port_.closed(); !why.empty()) return {false, why};
    const Kit* kit = table_.find(id);
    if (!kit) return {false, "this version does not know the kit \"" + id + "\""};
    const auto spec = port_.read(vehicle);
    const auto change = spec ? effect(table_, *kit, *spec) : std::nullopt;
    if (!change) return {false, "it does not fit this vehicle now"};
    if (!port_.apply(vehicle, *change, id == "stock")) return {false, "the game did not take it"};
    Entry& e = entries_[vehicle];
    if (e.fitted != id) {
        e.fitted = id;
        if (!save()) return {true, "fitted; it could not be written down and may be gone after a restart"};
    }
    return {true, "fitted"};
}

Workshop::Answer Workshop::fit(const std::string& vehicle, const std::string& id) {
    if (!readable_) return {false, "the record of brakes cannot be read"};
    if (!owns(vehicle, id)) return {false, "this vehicle does not have it"};
    return put_on(vehicle, id);
}

Workshop::Answer Workshop::arrived(const std::string& vehicle) {
    const std::string id = fitted(vehicle);
    if (id == "stock") return {true, "stock"};
    return put_on(vehicle, id);
}

}  // namespace brakes
