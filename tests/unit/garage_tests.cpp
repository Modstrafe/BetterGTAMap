// The counter of the auto shop's row and what is kept of a purchase
// (mods/brakes/src/garage.h).
#include <optional>
#include <string>

#include "caliper.h"
#include "garage.h"
#include "settings.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "garage_tests.cpp: " #expr, __LINE__)

using garage::Counter;
using garage::Garage;
using What = Counter::Press::What;
const brakes::Class& kind(const char* id) { return *brakes::Table::built_in().find_class(id); }
constexpr uint64_t kCar = 0x9132B1FA6B156C7Cull, kOther = 0x01A1AE9AB2380F78ull;

bool has(const std::string& text, const char* part) { return text.find(part) != std::string::npos; }

void sells() {
    Garage g;
    Counter c;
    c.arrive(kCar, kind("super"), "stock");
    CHECK(c.kit().id == "stock" && c.model() == kCar && c.page(g, 5000, false).applied && c.press(g, 5000, false).what == What::Nothing);
    c.turn(2);
    const garage::Page p = c.page(g, 5000, false);
    CHECK(p.name == "Street Sport Brakes" && p.at == 3 && p.of == 14 && p.price == 1900 && !p.applied && has(p.status, "Space: buy") && has(p.about, "Holds up to 470 C"));
    // A dollar has to stay in the wallet, and an unknown wallet is an empty one.
    for (const std::optional<int64_t> cash : {std::optional<int64_t>(1900), std::optional<int64_t>(0), std::optional<int64_t>()}) {
        CHECK(has(c.page(g, cash, false).status, "Not enough cash"));
        CHECK(c.press(g, cash, false).what == What::Nothing);
    }
    const auto press = c.press(g, 1901, false);
    CHECK(press.what == What::Pay && press.kit && press.kit->id == "street");
    CHECK(has(c.page(g, 2501, false).status, "Paying"));
    // Nothing moves while the game books it.
    c.turn(1);
    CHECK(c.kit().id == "street" && c.press(g, 9999, false).what == What::Nothing);
    c.paid(false);
    CHECK(has(c.page(g, 2501, false).status, "did not go through"));
    CHECK(c.press(g, 2501, false).what == What::Pay);
    g.vehicles[kCar] = {{"street"}, "street"};
    c.paid(true);
    CHECK(has(c.page(g, 1, false).status, "Applied"));
    CHECK(c.page(g, 1, false).price == -1);
    CHECK(c.press(g, 99999, false).what == What::Nothing);
}

void fits_and_prices() {
    Garage g;
    g.vehicles[kCar] = {{"street"}, "street"};
    Counter c;
    c.arrive(kCar, kind("economy"), "street");
    CHECK(c.kit().id == "street");
    c.turn(-2);
    // The factory's are new discs and new pads: they cost money.
    CHECK(c.kit().id == "stock" && c.page(g, 601, false).price == 600 && has(c.page(g, 600, false).status, "Not enough cash"));
    CHECK(c.press(g, 601, false).what == What::Pay);
    c.paid(true);
    CHECK(c.page(g, 0, false).applied);
    c.turn(2);
    CHECK(has(c.page(g, 0, false).status, "Owned.  Space: install"));
    CHECK(c.press(g, 0, false).what == What::Fit);  // bought once, free to put back
    c.turn(-3);  // round the end
    CHECK(c.kit().id == "ceramic_ten" && c.price() == 3900);
    CHECK(c.press(g, 20000, false).what == What::Pay);
    Counter d;
    d.arrive(kCar, kind("super"), "ceramic_ten");
    CHECK(d.kit().id == "ceramic_ten" && d.price() == 5500);
    d.arrive(kCar, kind("super"), "stock");
    d.turn(1);
    CHECK(has(d.page({}, std::nullopt, true).status, "Not charged") && d.page({}, std::nullopt, true).price == 1700 && d.press({}, std::nullopt, true).what == What::Fit);
}

void file() {
    Garage g;
    CHECK(g.fitted(kCar).empty() && !g.owns(kCar, "stock") && !g.owns(kCar, "race"));
    g.vehicles[kCar] = {{"race", "carbon"}, "carbon"};
    g.vehicles[kOther] = {{}, "stock"};
    const auto back = Garage::parse(g.text());
    CHECK(back && back->vehicles.size() == 2 && back->fitted(kCar) == "carbon" && back->owns(kCar, "race") && back->fitted(kOther) == "stock");
    CHECK(back && back->text() == g.text());
    CHECK(Garage::parse(Garage().text()) && !Garage::parse("{}") && !Garage::parse("{ \"vehicles\": ") && !Garage::parse(""));
    // Fitted but not owned, and a kit nobody knows: the game's own brakes.
    const auto odd = Garage::parse("{ \"vehicles\": { \"0x9132B1FA6B156C7C\": { \"fitted\": \"race\", \"owned\": [\"street\", \"magic\"] } } }");
    CHECK(odd && odd->fitted(kCar) == "stock" && odd->owns(kCar, "street") && !odd->owns(kCar, "magic"));
}

/// A shop with a row of calipers that takes a moment for each press.
void calipers() {
    caliper::Follower f;
    uint64_t now = 1000;
    CHECK(!f.works() && f.press(now) == 0 && f.see(0, 0, now) == 0);
    CHECK(f.see(6, 14, now) == 0 && f.works() && f.there() && f.own() && f.press(now) == 0);
    f.want(4);
    CHECK(!f.there() && !f.own());
    uint32_t at = 6;
    int presses = 0;
    for (int k = 0; k < 200 && !f.there(); ++k, now += 8) {
        if (const int way = f.press(now)) ++presses, at += way;
        CHECK(f.see(at, 14, now + 4) == 0);  // our own press is nobody else's
    }
    CHECK(at == 4 && presses == 2);
    // Back to the car's own without buying; then bought.
    f.want(0);
    CHECK(f.press(now) == 1);
    f.want(4);
    f.keep();
    CHECK(f.own());
    f.want(15);  // the shop has no such one
    CHECK(f.own());
    // A pad, also round the end.
    now += 5000;
    CHECK(f.see(5, 14, now) == 1 && f.see(4, 14, now + 100) == -1);
    caliper::Follower g;
    g.see(14, 14, now);
    CHECK(g.see(1, 14, now) == 1 && g.see(14, 14, now) == -1);
    // Nothing moves: a few presses, then it is left alone, until somebody turns it.
    g.want(10);
    presses = 0;
    for (int k = 0; k < 1000; ++k, now += 8) presses += g.press(now) != 0;
    CHECK(presses == 4 && g.stuck() && !g.works());
    now += 2000;
    CHECK(g.see(13, 14, now) == -1 && g.works());
    g.leave();
    CHECK(!g.works() && !g.stuck());

    const auto read = brakes_mod::Settings::parse("{ \"calipers\": { \"race\": 9, \"magic\": 1, \"drag\": -1, \"stock\": 0 }, \"change_calipers\": false }");
    CHECK(read.settings && read.problems.size() == 2 && !read.settings->change_calipers && read.settings->calipers.at("race") == 9 &&
          read.settings->calipers.at("stock") == 0 && read.settings->calipers.at("drag") == 3);
    // Every kit has one, and no two the same.
    std::set<int> all;
    for (const auto& kit : brakes::Table::built_in().kits) all.insert(brakes_mod::Settings().calipers.at(kit.id));
    CHECK(all.size() == brakes::Table::built_in().kits.size());
}

}  // namespace

void test_garage_all() {
    calipers();
    sells();
    fits_and_prices();
    file();
}
