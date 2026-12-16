// Unit tests of the brake kits: the table, how vehicles stop with them, the
// meter for the game's own braking, and buying and fitting a kit. The vehicles
// are made up (synthetic): no number here was read from the game.
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <memory>
#include <optional>
#include <set>
#include <string>

#include <windows.h>

#include "brakes.h"
#include "brakes_vehicles.h"
#include "store.h"
#include "vmod/json.h"
#include "vmod/util.h"
#include "wallet.h"
#include "workshop.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "brakes_tests.cpp: " #expr, __LINE__)

namespace fs = std::filesystem;
using namespace brakes;
using vmod::json::Value;

const Table& table() { return Table::built_in(); }
const Kit& kit(const char* id) {
    static const Kit none;
    const Kit* k = table().find(id);
    return k ? *k : none;
}

Stop once(const char* id, const Vehicle& v, double kmh, double road = 1.0) {
    Heat cold;
    return stop(table(), kit(id), v, kmh / 3.6, 0, road, cold);
}

/// The last of `n` stops from `from` to `to` km/h, `pause` seconds apart.
Stop last_of(int n, const char* id, const Vehicle& v, double from, double to, double pause, Stop* first = nullptr) {
    Heat heat;
    Stop s;
    const double scale = fit(table(), kit(id), v.rim_radius).value_or(1);
    for (int i = 0; i < n; ++i) {
        if (i) cool(kit(id), scale, (from + to) / 7.2, pause, heat);
        s = stop(table(), kit(id), v, from / 3.6, to / 3.6, 1.0, heat);
        if (!i && first) *first = s;
    }
    return s;
}

// ---- the table ----------------------------------------------------------------------

std::string with(const std::string& from, const std::string& to) {
    std::string text = R"({"format": 1, "materials": {"iron": {"density": 7200, "specific_heat": 490}},
      "fit": {"clearance_mm": 4, "smallest_scale": 0.8}, "kits": [KIT1, KIT2]})";
    const std::string one = R"({"id": "ID", "name": "N", "price": 0, "needs": [], "torque": 1, "response_s": 0.2, "bias_margin": 0.05,
      "cooling": 1, "friction": [[0, 1], [500, 0.5]],
      "front": {"rotor": {"material": "iron", "diameter_mm": 300, "thickness_mm": 20, "face_mm": 50, "fill": 1, "hat_kg": 1}, "caliper": {"kg": 4, "over_mm": 25}},
      "rear": {"rotor": {"material": "iron", "diameter_mm": 300, "thickness_mm": 20, "face_mm": 50, "fill": 1, "hat_kg": 1}, "caliper": {"kg": 4, "over_mm": 25}}})";
    const auto put = [](std::string in, const std::string& what, const std::string& by) {
        const size_t at = in.find(what);
        return at == std::string::npos ? in : in.replace(at, what.size(), by);
    };
    text = put(text, "KIT1", put(one, "ID", "stock"));
    return put(text, "KIT2", put(put(one, "ID", "more"), from, to));
}

std::string refused(const std::string& from, const std::string& to) {
    const auto parsed = vmod::json::parse(with(from, to));
    if (!parsed.ok()) return "";
    std::string error;
    return Table::parse(parsed.value, &error) ? "" : error;
}

void test_table() {
    CHECK(table().kits.size() == 14);  // as many as the game has calipers to tell them apart
    for (const char* id : {"stock", "comfort", "street", "heavy", "rally", "drag", "tow", "touring", "wave", "track", "race", "carbon", "carbon_race", "ceramic_ten"}) CHECK(table().find(id));
    for (const Kit& k : table().kits) {
        // The pocket holds 20,000 at most and must hold more than the price.
        CHECK(k.price >= 600 && k.price < k.price_top && k.price_top <= 5500 && k.factory == (k.id == "stock"));
        CHECK(!k.description.empty());
    }
    CHECK(kit("carbon").price > kit("race").price && kit("race").price > kit("street").price);
    // From $600 for the factory's on a small car to $5,500 for the best on a supercar.
    const Class &small = *table().find_class("economy"), &super = *table().find_class("super"), &car = *table().find_class("standard");
    CHECK(price_for(kit("stock"), small) == 600 && price_for(kit("ceramic_ten"), super) == 5500);
    CHECK(price_for(kit("stock"), car) == 850 && price_for(kit("stock"), super) == 1500);
    std::set<std::string> names;
    for (const Class& c : table().classes) {
        CHECK(!c.vehicles.empty() && !c.name.empty());
        for (const std::string& n : c.vehicles) CHECK(names.insert(n).second);  // in one class only
        int64_t before = 0;
        for (const Kit& k : table().kits) {
            CHECK(price_for(k, c) % 50 == 0 && price_for(k, c) > before);  // the table is in the order of prices
            before = price_for(k, c);
        }
    }
    CHECK(super.vehicles.count("emerus") && table().find_class("sport")->vehicles.count("dominator"));
    CHECK(table().class_of_speed(0).id == "standard" && table().class_of_speed(120).id == "economy" && table().class_of_speed(170).id == "sport" &&
          table().class_of_speed(300).id == "super");
    // Factory brakes do what the game's do at best, never more; kits do.
    const Kit own = for_class(kit("stock"), super), race_on = for_class(kit("race"), super);
    CHECK(own.share(1) == 1 && own.share(0.8) == 1 && own.share(0.5) < 0.75 && race_on.share(1) == race_on.torque);
    CHECK(for_class(kit("stock"), small).share(0.8) < own.share(0.8));
    CHECK(feel(race_on, 20) == Feel::Cold && feel(race_on, 400) == Feel::Right && feel(race_on, 800) == Feel::Glowing && feel(for_class(kit("stock"), small), 350) == Feel::Hot);
    const auto [from, to] = best_at(kit("race"));
    CHECK(from > 220 && from < 250 && to > 650 && to < 690);
    CHECK(best_at(kit("drag")).first == 0);

    CHECK(refused("", "").empty());
    CHECK(!refused("\"more\"", "\"stock\"").empty());
    // Not simply "more".
    CHECK(refused("\"torque\": 1", "\"torque\": 9").find("torque") != std::string::npos);
    CHECK(refused("\"bias_margin\": 0.05", "\"bias_margin\": -0.1").find("bias_margin") != std::string::npos);
    CHECK(!refused("[[0, 1], [500, 0.5]]", "[[0, 1]]").empty());
    CHECK(!refused("[[0, 1], [500, 0.5]]", "[[500, 1], [100, 0.5]]").empty());
    CHECK(!refused("\"material\": \"iron\"", "\"material\": \"cheese\"").empty());
    CHECK(!refused("\"diameter_mm\": 300", "\"diameter_mm\": \"big\"").empty());
    CHECK(!refused("\"needs\": []", "\"needs\": [\"nobody\"]").empty());
    CHECK(!refused("\"needs\": []", "\"needs\": [\"more\"]").empty());
    CHECK(!refused("\"price\": 0", "\"price\": -5").empty());
    std::string error;
    CHECK(!Table::parse(Value::object(), &error) && !error.empty());

    const Kit& race = kit("race");
    CHECK(race.friction_at(-40) == race.friction_at(0));
    CHECK(std::abs(race.friction_at(200) - 0.94) < 1e-9);
    CHECK(race.friction_at(5000) == race.friction.back().second);
}

// ---- fitting ------------------------------------------------------------------------

void test_fit() {
    const Vehicle small = made_up::compact();
    CHECK(fit(table(), kit("stock"), small.rim_radius));
    CHECK(fit(table(), kit("street"), small.rim_radius));
    CHECK(!fit(table(), kit("race"), small.rim_radius));
    CHECK(!fit(table(), kit("carbon"), small.rim_radius));
    CHECK(!effect(table(), kit("carbon"), small));
    CHECK(fit(table(), kit("carbon"), 0.26) == 1.0);
    // The same as in editor/src/brakes.rs.
    CHECK(std::abs(fit(table(), kit("carbon"), 0.206).value_or(0) - 0.85) < 1e-9);
    for (const Kit& k : table().kits) {
        for (double rim = 0.12; rim < 0.3; rim += 0.005) {
            const auto s = fit(table(), k, rim);
            if (!s) continue;
            CHECK(*s <= 1.0);
            if (k.id == "stock") continue;
            for (const Corner* c : {&k.front, &k.rear}) CHECK(c->rotor.radius * *s + c->caliper_over + table().clearance <= rim + 1e-9);
        }
    }
    // A smaller disc brakes less.
    Vehicle v = made_up::sports();
    const double big = effect(table(), kit("race"), v)->front_torque;
    v.rim_radius -= 0.02;
    CHECK(effect(table(), kit("race"), v)->front_torque < big);

    // The stock kit changes nothing but how the vehicle's own torque is shared.
    const Effect e = *effect(table(), kit("stock"), v);
    CHECK(std::abs(e.front_torque + e.rear_torque - v.stock_torque) < 1e-6);
    CHECK(std::abs(e.wheel_kg) < 1e-9 && std::abs(e.wheel_inertia) < 1e-9);

    // The weights are what each is bought for.
    const auto of = [&](const char* id) { return *effect(table(), kit(id), made_up::supercar()); };
    CHECK(of("drag").wheel_kg < -15 && of("drag").wheel_inertia < 0);
    for (const char* id : {"street", "race", "carbon"}) CHECK(of("drag").wheel_kg < of(id).wheel_kg && of("drag").wheel_inertia < of(id).wheel_inertia);
    CHECK(of("carbon").wheel_kg < of("race").wheel_kg && of("carbon").wheel_inertia < of("race").wheel_inertia);

    Vehicle broken = made_up::sedan();
    broken.mass = NAN;
    CHECK(!effect(table(), kit("race"), broken));
    Heat cold;
    CHECK(stop(table(), kit("race"), broken, 30, 0, 1, cold).metres == 0);
}

// ---- stopping -----------------------------------------------------------------------

void test_stops() {
    for (const auto& [name, v] : made_up::all()) {
        const Stop stock = once("stock", v, 100);
        for (const Kit& k : table().kits) {
            if (!fit(table(), k, v.rim_radius)) continue;
            for (const double road : {1.0, 0.6, 0.25}) {
                const Stop s = once(k.id.c_str(), v, 100, road);
                // No kit gets more out of the tyres than they have (the air helps a little).
                CHECK(s.metres > 0 && s.g < v.grip * road + 0.06);
                // Never the rear wheels first, on any road.
                CHECK(!s.rear_first);
                if (v.abs) CHECK(!s.front_locked && !s.rear_locked);
                if (!v.abs && road == 1.0) CHECK(!s.front_locked);
            }
            const Stop dry = once(k.id.c_str(), v, 100);
            if (k.id == "carbon_race") {
                CHECK(dry.metres > stock.metres);  // carbon on carbon hardly brakes cold
            } else if (k.id != "stock") {
                CHECK(dry.metres < stock.metres);
                CHECK(dry.metres > 0.74 * stock.metres);  // better, and no miracle
            }
        }
    }
    // From 250 km/h the difference is a matter of heat, and large.
    const Vehicle fast = made_up::supercar();
    const double stock = once("stock", fast, 250).metres;
    CHECK(once("street", fast, 250).metres < 0.95 * stock);
    CHECK(once("race", fast, 250).metres < 0.9 * stock);
    CHECK(once("carbon", fast, 250).metres < 0.9 * stock);

    // Race brakes want heat: at first the street ones are as good or better.
    CHECK(once("street", fast, 60).metres < once("race", fast, 60).metres);

    // Where the braking is shared, the rear wheels keep something in hand.
    for (const auto& [name, v] : made_up::all()) {
        for (const Kit& k : table().kits) {
            const auto e = effect(table(), k, v);
            if (e) CHECK(e->front_share >= front_share(v, v.grip));
        }
    }
}

void test_heat() {
    const Vehicle v = made_up::sports();
    const auto worse = [&](const char* id) {
        Stop first;
        const Stop last = last_of(10, id, v, 200, 60, 12, &first);
        return last.metres / first.metres;
    };
    const double stock = worse("stock"), street = worse("street"), race = worse("race"), drag = worse("drag"), carbon = worse("carbon");
    CHECK(race < 1.03 && carbon < 1.03 && worse("ceramic_ten") < 1.03 && worse("track") < 1.03 && worse("tow") < 1.03);
    // Carbon on carbon: the tenth stop is far shorter than the first, and the shortest of all.
    CHECK(worse("carbon_race") < 0.85);
    for (const Kit& k : table().kits) CHECK(last_of(10, "carbon_race", v, 200, 60, 12).metres <= last_of(10, k.id.c_str(), v, 200, 60, 12).metres);
    CHECK(street > 1.03 && street < stock);
    CHECK(drag > street);  // not for a circuit
    CHECK(stock > 1.2);

    // What drag brakes are for: one stop at the end of the strip.
    Stop first;
    const Stop second = last_of(2, "drag", made_up::muscle(), 230, 0, 20, &first);
    const Stop plain = last_of(1, "stock", made_up::muscle(), 230, 0, 0);
    CHECK(first.metres < 0.95 * plain.metres);
    CHECK(second.metres > 1.05 * first.metres);

    // Cooling ends at the air's temperature and never below.
    Heat heat{600, 300};
    cool(kit("race"), 1, 30, 3600, heat);
    CHECK(heat.front > 19.9 && heat.front < 30 && heat.rear > 19.9);
    Heat carbon_heat;
    for (int i = 0; i < 30; ++i) stop(table(), kit("carbon"), made_up::supercar(), 80, 5, 1, carbon_heat);
    CHECK(std::isfinite(carbon_heat.front) && carbon_heat.front < 2500);
}

// ---- the meter ----------------------------------------------------------------------

/// A drive at `kmh`, then slowing at `g` to `to`, seen every `every` seconds or so.
std::optional<Meter::Result> drive(double kmh, double to, double g, double every) {
    Meter meter;
    std::optional<Meter::Result> found;
    double x = 100, v = kmh / 3.6, next = 0;
    int n = 0;
    for (double t = 0; t < 30; t += 0.001) {
        if (t > 3 && v > to / 3.6) v = std::max(to / 3.6, v - g * 9.81 * 0.001);
        x += v * 0.001;
        if (t >= next) {
            next = t + every * (1 + 0.15 * ((++n % 3) - 1));  // a game's timer is not a clock
            if (auto r = meter.add(t, x * 0.8, x * 0.6, 5)) found = r;
        }
    }
    return found;
}

void test_meter() {
    for (const double every : {0.05, 0.25}) {
        for (const double g : {0.45, 0.9}) {
            const auto r = drive(130, 0, g, every);
            CHECK(r && std::abs(r->g - g) < 0.05 && std::abs(r->early - g) < 0.08 && std::abs(r->late - g) < 0.08);
            CHECK(r && r->from_kmh > 120 && r->from_kmh < 131);
        }
    }
    const auto r = drive(150, 60, 0.7, 0.25);
    CHECK(r && std::abs(r->to_kmh - 60) < 15);
    CHECK(!drive(130, 0, 0.1, 0.25));  // rolling out
    CHECK(!drive(50, 20, 0.8, 0.25));  // hardly a stop

    // Moved by the mod or loaded elsewhere: that was no braking.
    Meter meter;
    bool any = false;
    for (int i = 0; i < 40; ++i) any |= meter.add(i * 0.25, i < 20 ? i * 8.0 : 5000.0, 0, 0).has_value();
    CHECK(!any);
    const std::string text = Meter::text_of({100, 0, 50, 3.7, 0.77, 0.8, 0.7, 15});
    CHECK(text.find("0.77 g") != std::string::npos && text.find("50.0 m") != std::string::npos);
}

// ---- the workshop -------------------------------------------------------------------

class FakePort final : public Port {
public:
    bool open = true, takes = true;
    Vehicle vehicle = made_up::sports();
    std::string last;
    double torque = 0;
    bool stock = false;
    std::string closed() const override { return open ? "" : "closed"; }
    std::optional<Vehicle> read(const std::string& id) override { return id == "gone" ? std::nullopt : std::optional(vehicle); }
    bool apply(const std::string& id, const Effect& e, bool is_stock) override {
        if (!takes) return false;
        last = id, torque = e.front_torque, stock = is_stock;
        return true;
    }
};

class FakeCharge final : public wallet::Charge {
public:
    wallet::ChargeState now = wallet::ChargeState::Waiting;
    wallet::ChargeState state() override { return now; }
    std::string note() override { return "fake"; }
};

std::optional<int64_t> g_money;
int g_asks = 0;
std::shared_ptr<FakeCharge> g_charge;
std::string g_record_at_ask;
fs::path g_file;

void fake_wallet() {
    wallet::Source s;
    s.money = [] { return g_money; };
    s.take = [](int64_t) { return false; };
    s.ask = [](int64_t) -> wallet::ChargeHandle {
        ++g_asks;
        g_record_at_ask = vmod::read_file(g_file).value_or("");
        g_charge = std::make_shared<FakeCharge>();
        return g_charge;
    };
    wallet::use(s);
}

void test_workshop() {
    using wallet::ChargeState;
    using Kind = Workshop::Event::Kind;
    const fs::path dir = fs::temp_directory_path() / ("vmod-unit-" + std::to_string(GetCurrentProcessId())) / "brakes";
    fs::remove_all(dir);
    g_file = dir / "saves" / "brakes-default.json";
    g_money = 19000;
    g_asks = 0;
    fake_wallet();

    {   // The door that ships is closed: nothing is sold and nothing is written.
        Workshop w(table(), no_port(), g_file);
        const auto a = w.buy("car", "street");
        CHECK(!a.ok && !a.reason.empty() && g_asks == 0 && !fs::exists(g_file));
        CHECK(!w.fit("car", "stock").ok);
    }
    FakePort port;
    {
        Workshop w(table(), port, g_file);
        CHECK(w.fitted("car") == "stock" && w.owns("car", "stock"));
        CHECK(!w.buy("car", "warp").ok && !w.buy("", "street").ok && !w.buy("gone", "street").ok && !w.buy("car", "stock").ok);
        CHECK(!w.fit("car", "race").ok);                                           // not bought
        g_money = 2800;
        CHECK(!w.buy("car", "race").ok);  // the pocket keeps at least 1
        g_money = std::nullopt;
        CHECK(!w.buy("car", "race").ok && g_asks == 0);
        g_money = 19000;

        // Written down before it is paid for.
        CHECK(w.buy("car", "race").ok && g_asks == 1);
        CHECK(g_record_at_ask.find("\"pending\": \"race\"") != std::string::npos);
        CHECK(!w.buy("car", "race").ok && g_asks == 1);  // a second press
        CHECK(w.step().empty() && !w.owns("car", "race"));
        g_charge->now = ChargeState::Taken;
        const auto e = w.step();
        CHECK(e.size() == 1 && e[0].kind == Kind::Bought);
        CHECK(w.fitted("car") == "race" && port.last == "car" && port.torque > 0 && !port.stock);

        // Refused: nothing is owned and nothing is left pending.
        CHECK(w.buy("car", "carbon").ok);
        g_charge->now = ChargeState::NotTaken;
        CHECK(w.step().at(0).kind == Kind::Refused && !w.owns("car", "carbon") && w.fitted("car") == "race");

        // Back to stock and on again, free.
        const int asks = g_asks;
        CHECK(w.fit("car", "stock").ok && port.stock && w.fitted("car") == "stock");
        CHECK(w.fit("car", "race").ok && !port.stock && g_asks == asks);
        CHECK(!w.owns("other", "race"));

        // Small wheels.
        port.vehicle = made_up::compact();
        CHECK(w.offer("small", "race").reason.find("wheels") != std::string::npos);
        port.vehicle = made_up::sports();
    }
    {   // Restarted: remembered, and put on when the vehicle is there again.
        Workshop w(table(), port, g_file);
        CHECK(w.readable() && w.recover().empty());
        CHECK(w.fitted("car") == "race" && w.owns("car", "race"));
        port.last.clear();
        CHECK(w.arrived("car").ok && port.last == "car");
        port.last.clear();
        CHECK(w.arrived("never seen").ok && port.last.empty());

        // Bought, and the game is gone before the money is settled.
        CHECK(w.buy("second", "street").ok);
    }
    {
        Workshop w(table(), port, g_file);
        const auto e = w.recover();
        CHECK(e.size() == 1 && e[0].kind == Kind::Recovered && w.owns("second", "street") && w.fitted("second") == "street");
        CHECK(Workshop(table(), port, g_file).recover().empty());

        // Paid, and the game does not take it: owned all the same.
        CHECK(w.buy("third", "drag").ok);
        g_charge->now = ChargeState::Unknown;
        port.takes = false;
        const auto f = w.step();
        CHECK(f.size() == 2 && f[0].kind == Kind::Bought && f[1].kind == Kind::NotApplied);
        CHECK(w.owns("third", "drag") && w.fitted("third") == "stock");
        port.takes = true;
        CHECK(w.fit("third", "drag").ok);
    }
    {   // The record cannot be written: no money is asked for.
        const fs::path blocked = dir / "a-file";
        std::ofstream(blocked) << "x";
        const int asks = g_asks;
        Workshop w(table(), port, blocked / "brakes.json");
        CHECK(!w.buy("car", "street").ok && g_asks == asks && !w.owns("car", "street"));
    }
    {   // A record that cannot be read sells nothing and is left alone.
        std::ofstream(g_file, std::ios::trunc) << "{ broken";
        const int asks = g_asks;
        Workshop w(table(), port, g_file);
        CHECK(!w.readable() && !w.buy("car", "street").ok && g_asks == asks && w.recover().empty());
        CHECK(vmod::read_file(g_file) == "{ broken");
    }
    {   // A kit of a later version stays the player's.
        std::ofstream(g_file, std::ios::trunc) << R"({"format": 1, "vehicles": {"car": {"fitted": "plasma", "owned": ["plasma"]}}})";
        Workshop w(table(), port, g_file);
        CHECK(!w.arrived("car").ok && w.owns("car", "plasma"));
        CHECK(w.fit("car", "stock").ok);
        CHECK(vmod::read_file(g_file)->find("plasma") != std::string::npos);
    }
    wallet::use(wallet::game_source());
}

}  // namespace

void test_brakes_all() {
    test_table();
    test_fit();
    test_stops();
    test_heat();
    test_meter();
    test_workshop();
}
