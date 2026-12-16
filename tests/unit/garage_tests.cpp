// The counter of the auto shop's row and what is kept of a purchase
// (mods/brakes/src/garage.h).
#include <optional>
#include <string>

#include "garage.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "garage_tests.cpp: " #expr, __LINE__)

using garage::Counter;
using garage::Garage;
using What = Counter::Press::What;
constexpr uint64_t kCar = 0x9132B1FA6B156C7Cull, kOther = 0x01A1AE9AB2380F78ull;

bool has(const std::string& text, const char* part) { return text.find(part) != std::string::npos; }

void sells() {
    Garage g;
    Counter c;
    c.arrive(g, kCar, "stock");
    CHECK(c.kit().id == "street" && c.model() == kCar);
    CHECK(has(c.line(g, 5000, false), "Street Sport Brakes  2 / 5  $2,500.  Select to buy"));
    // A dollar has to stay in the wallet, and an unknown wallet is an empty one.
    for (const std::optional<int64_t> cash : {std::optional<int64_t>(2500), std::optional<int64_t>(0), std::optional<int64_t>()}) {
        CHECK(has(c.line(g, cash, false), "Not enough cash"));
        CHECK(c.press(g, cash, false).what == What::Nothing);
    }
    const auto press = c.press(g, 2501, false);
    CHECK(press.what == What::Pay && press.kit && press.kit->id == "street");
    CHECK(has(c.line(g, 2501, false), "Paying"));
    // Nothing moves while the game books it.
    c.turn(1);
    CHECK(c.kit().id == "street" && c.press(g, 9999, false).what == What::Nothing);
    c.paid(false);
    CHECK(has(c.line(g, 2501, false), "did not go through"));
    CHECK(c.press(g, 2501, false).what == What::Pay);
    g.vehicles[kCar] = {{"street"}, "street"};
    c.paid(true);
    CHECK(has(c.line(g, 1, false), "Installed"));
    CHECK(c.press(g, 99999, false).what == What::Nothing);
}

void fits_and_needs() {
    Garage g;
    g.vehicles[kCar] = {{"street"}, "street"};
    Counter c;
    c.arrive(g, kCar, "street");
    CHECK(c.kit().id == "race");
    c.turn(-2);
    CHECK(c.kit().id == "stock" && has(c.line(g, 0, false), "Owned.  Select to install"));
    CHECK(c.press(g, 0, false).what == What::Fit);
    c.turn(1);
    CHECK(c.press(g, 0, false).what == What::Fit);  // bought once, free to put back
    c.turn(-2);
    CHECK(c.kit().id == "carbon" && has(c.line(g, 20000, false), "Sold to owners of Race Brakes"));
    CHECK(c.press(g, 20000, false).what == What::Nothing && c.press(g, 20000, true).what == What::Nothing);
    g.vehicles[kOther] = {{"race"}, "race"};  // on another vehicle counts
    CHECK(c.press(g, 20000, false).what == What::Pay);
    Counter d;
    d.arrive(g, kCar, "carbon");
    CHECK(d.kit().id == "carbon");
    d.arrive(g, kCar, "stock");
    CHECK(has(d.line({}, std::nullopt, true), "Free") && d.press({}, std::nullopt, true).what == What::Fit);
}

void file() {
    Garage g;
    CHECK(g.fitted(kCar).empty() && g.owns(kCar, "stock") && !g.owns(kCar, "race"));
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

}  // namespace

void test_garage_all() {
    sells();
    fits_and_needs();
    file();
}
