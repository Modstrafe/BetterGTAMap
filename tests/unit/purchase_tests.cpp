// Unit tests of a purchase from "Buy" to the disk (mods/shop/src/purchases.h):
// the order of the steps, and what is left when a step fails: a record that
// cannot be written, a charge that is refused or never confirmed, a run that
// ends in the middle. No game: the money and the disk's failures are faked.
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <memory>
#include <optional>
#include <string>
#include <vector>

#include <windows.h>

#include "catalog.h"
#include "purchases.h"
#include "shop.h"
#include "store.h"
#include "vmod/json.h"
#include "vmod/util.h"
#include "wallet.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "purchase_tests.cpp: " #expr, __LINE__)

namespace fs = std::filesystem;
using shop::Purchases;
using wallet::ChargeState;
using Kind = shop::Purchases::Kind;

const char* const kCatalog = R"({
  "apps": [
    {"id": "estate", "name": "Real Estate", "items": [
      {"id": "prop.yard", "name": "Yard", "type": "property", "price": 1200, "position": [1, 2, 3]},
      {"id": "prop.loft", "name": "Loft", "type": "property", "price": 500, "position": [4, 5, 6]},
      {"id": "prop.gift", "name": "Gift", "type": "property", "price": 0, "position": [7, 8, 9]}
    ]}
  ]
})";

shop::Catalog catalog() {
    auto parsed = vmod::json::parse(kCatalog);
    if (!parsed.ok()) std::printf("  (test JSON does not parse: %s)\n", parsed.error.c_str());
    shop::Catalog c = shop::Catalog::parse(parsed.value);
    // One that is shown and not sold: only a premises file can say so.
    std::string error;
    if (!c.add_premises_file(R"({"format": 1, "id": "prop.kept", "name": "Kept", "kind": "garage", "for_sale": false,
        "position": [0, 0, 0], "heading": 0, "props": []})",
                             fs::path(L"C:/mod/premises/kept.json"), &error)) {
        std::printf("  (the test's premises file was not taken: %s)\n", error.c_str());
    }
    return c;
}

// ---- a stand-in for the game's money ----------------------------------------------

class FakeCharge final : public wallet::Charge {
public:
    ChargeState now = ChargeState::Waiting;
    int64_t amount = 0;
    ChargeState state() override { return now; }
    std::string note() override { return "fake"; }
};

std::optional<int64_t> g_money;
int g_asks = 0;
/// How a charge stands when it is asked for; Waiting: the test ends it by hand.
ChargeState g_answer = ChargeState::Taken;
std::shared_ptr<FakeCharge> g_last;
/// The record's file, and whether the purchase was on the disk as pending
/// at the moment the money was asked for.
fs::path g_record;
bool g_written_before_asked = false;

std::string record_text() {
    const auto text = vmod::read_file(g_record);
    return text ? *text : std::string();
}

bool on_disk(const char* list, const std::string& id) {
    auto parsed = vmod::json::parse(record_text());
    if (!parsed.ok()) return false;
    for (const vmod::json::Value& entry : parsed.value[list].a) {
        if (entry["id"].as_str() == id) return true;
    }
    return false;
}

std::optional<int64_t> fake_money() { return g_money; }
bool fake_take(int64_t) { return false; }  // never used: `ask` is given

void settle(FakeCharge& charge, ChargeState state) {
    if (state == ChargeState::Taken && g_money) *g_money -= charge.amount;
    charge.now = state;
}

wallet::ChargeHandle fake_ask(int64_t amount) {
    ++g_asks;
    g_last = std::make_shared<FakeCharge>();
    g_last->amount = amount;
    g_written_before_asked = false;
    auto parsed = vmod::json::parse(record_text());
    if (parsed.ok()) {
        for (const vmod::json::Value& entry : parsed.value["pending"].a) {
            if (entry["price"].as_int(-1) == amount) g_written_before_asked = true;
        }
    }
    if (g_answer != ChargeState::Waiting) settle(*g_last, g_answer);
    return g_last;
}

/// A shop over a folder of its own, with the fake money in place.
struct Bench {
    fs::path dir;
    shop::Shop shop;
    Purchases purchases{shop};
    bool opened = false;

    explicit Bench(const char* name, bool fresh = true) {
        dir = fs::temp_directory_path() / ("vmod-unit-" + std::to_string(GetCurrentProcessId())) / "purchases" / name;
        std::error_code ec;
        if (fresh) fs::remove_all(dir, ec);
        fs::create_directories(dir, ec);
        g_record = dir / "slot.json";
        shop.set_catalog(catalog());
        opened = shop.open_store(dir, "slot");
        wallet::Source source;
        source.money = fake_money;
        source.take = fake_take;
        source.ask = fake_ask;
        wallet::use(source);
        g_money = 5000;
        g_asks = 0;
        g_answer = ChargeState::Taken;
        g_last.reset();
        shop::testing::fail_record_writes(0);
    }
    ~Bench() {
        shop::testing::fail_record_writes(0);
        wallet::use(wallet::game_source());
    }
};

size_t count(const std::vector<Purchases::Event>& events, Kind kind) {
    size_t n = 0;
    for (const auto& e : events) n += e.kind == kind ? 1 : 0;
    return n;
}

// ---- the tests --------------------------------------------------------------------

void test_order() {
    std::printf("purchases: written down before the money is asked for\n");
    Bench b("order");
    g_answer = ChargeState::Waiting;

    const Purchases::Answer asked = b.purchases.request("prop.yard");
    CHECK(asked.accepted);
    // On the game's thread nothing was taken and nothing was written.
    CHECK(g_asks == 0 && *g_money == 5000 && !fs::exists(g_record) && !b.shop.owns("prop.yard"));
    CHECK(b.purchases.busy("prop.yard") && b.purchases.in_flight() == 1);

    std::vector<Purchases::Event> events = b.purchases.step();
    CHECK(events.empty());
    CHECK(g_asks == 1 && g_written_before_asked);
    // The charge is under way: pending on the disk, not owned, the money untouched.
    CHECK(on_disk("pending", "prop.yard") && !on_disk("owned", "prop.yard"));
    CHECK(!b.shop.owns("prop.yard") && b.shop.pending_now("prop.yard") && *g_money == 5000);
    CHECK(b.purchases.step().empty() && g_asks == 1);  // waiting asks for nothing more

    settle(*g_last, ChargeState::Taken);
    events = b.purchases.step();
    CHECK(events.size() == 1 && events[0].kind == Kind::Bought && events[0].charged && events[0].price == 1200);
    CHECK(b.shop.owns("prop.yard") && *g_money == 3800);
    CHECK(on_disk("owned", "prop.yard") && !on_disk("pending", "prop.yard"));
    CHECK(record_text().find("\"pending\"") == std::string::npos);
    CHECK(!b.purchases.busy("prop.yard") && b.purchases.in_flight() == 0);
    CHECK(b.purchases.step().empty() && g_asks == 1);
}

void test_refusals() {
    std::printf("purchases: what is refused at once\n");
    Bench b("refusals");
    CHECK(!b.purchases.request("prop.none").accepted);
    CHECK(!b.purchases.request("prop.kept").accepted);  // not for sale
    g_money = 1200;                                     // the pocket must hold more than the price
    Purchases::Answer a = b.purchases.request("prop.yard");
    CHECK(!a.accepted && a.reason.find("not enough money") != std::string::npos);
    g_money.reset();
    b.purchases.set_buy_without_money(false);
    a = b.purchases.request("prop.yard");
    CHECK(!a.accepted && a.reason.find("not known") != std::string::npos);
    CHECK(b.purchases.in_flight() == 0 && b.purchases.step().empty() && g_asks == 0 && !fs::exists(g_record));

    // The money unknown and the mod told to sell anyway: recorded, not charged.
    b.purchases.set_buy_without_money(true);
    a = b.purchases.request("prop.yard");
    CHECK(a.accepted && a.reason.find("NOT be charged") != std::string::npos);
    std::vector<Purchases::Event> events = b.purchases.step();
    CHECK(events.size() == 1 && events[0].kind == Kind::Bought && !events[0].charged && g_asks == 0);
    CHECK(b.shop.owns("prop.yard") && on_disk("owned", "prop.yard"));

    // Free: owned without the money being asked.
    g_money = 1;
    CHECK(b.purchases.request("prop.gift").accepted);
    events = b.purchases.step();
    CHECK(events.size() == 1 && events[0].kind == Kind::Bought && !events[0].charged && g_asks == 0 && *g_money == 1);

    // Owned: refused.
    a = b.purchases.request("prop.yard");
    CHECK(!a.accepted && a.reason == "owned already");
}

void test_one_charge() {
    std::printf("purchases: one property is charged once\n");
    Bench b("once");
    g_answer = ChargeState::Waiting;
    CHECK(b.purchases.request("prop.yard").accepted);
    Purchases::Answer again = b.purchases.request("prop.yard");
    CHECK(!again.accepted && again.reason == "being bought already");
    b.purchases.step();
    again = b.purchases.request("prop.yard");
    CHECK(!again.accepted && b.purchases.in_flight() == 1);
    // Another property goes its own way meanwhile.
    CHECK(b.purchases.request("prop.loft").accepted);
    b.purchases.step();
    CHECK(g_asks == 2 && on_disk("pending", "prop.yard") && on_disk("pending", "prop.loft"));
    std::shared_ptr<FakeCharge> loft = g_last;
    settle(*loft, ChargeState::Taken);
    std::vector<Purchases::Event> events = b.purchases.step();
    CHECK(events.size() == 1 && events[0].id == "prop.loft" && b.shop.owns("prop.loft") && !b.shop.owns("prop.yard"));
    CHECK(on_disk("pending", "prop.yard") && !on_disk("pending", "prop.loft") && *g_money == 4500);
}

void test_intent_not_written() {
    std::printf("purchases: a record that cannot be written charges nothing\n");
    Bench b("no-intent");
    CHECK(b.purchases.request("prop.yard").accepted);
    shop::testing::fail_record_writes(1);
    std::vector<Purchases::Event> events = b.purchases.step();
    CHECK(events.size() == 1 && events[0].kind == Kind::Refused &&
          events[0].note.find("nothing was charged") != std::string::npos);
    CHECK(g_asks == 0 && *g_money == 5000 && !b.shop.owns("prop.yard") && !b.shop.pending_now("prop.yard"));
    CHECK(!fs::exists(g_record) && b.purchases.in_flight() == 0);
    // The disk is back: the same property can be bought.
    CHECK(b.purchases.request("prop.yard").accepted);
    events = b.purchases.step();
    CHECK(count(events, Kind::Bought) == 1 && b.shop.owns("prop.yard") && g_asks == 1 && *g_money == 3800);
}

void test_charge_refused() {
    std::printf("purchases: a charge that is refused owns nothing\n");
    Bench b("refused");
    g_answer = ChargeState::NotTaken;
    CHECK(b.purchases.request("prop.yard").accepted);
    std::vector<Purchases::Event> events = b.purchases.step();
    CHECK(events.size() == 1 && events[0].kind == Kind::Refused && !events[0].charged);
    CHECK(!b.shop.owns("prop.yard") && *g_money == 5000 && !on_disk("pending", "prop.yard") &&
          !on_disk("owned", "prop.yard"));
    CHECK(b.purchases.in_flight() == 0);

    // The "not pending" cannot be written: it is tried again, and buying the
    // property again meanwhile is not undone by the late write.
    CHECK(b.purchases.request("prop.yard").accepted);
    shop::testing::fail_record_writes(-1);
    // (the intent itself must get through first)
    shop::testing::fail_record_writes(0);
    g_answer = ChargeState::Waiting;
    b.purchases.step();
    CHECK(on_disk("pending", "prop.yard"));
    shop::testing::fail_record_writes(-1);
    settle(*g_last, ChargeState::NotTaken);
    events = b.purchases.step();
    CHECK(count(events, Kind::Refused) == 1 && !b.shop.owns("prop.yard"));
    CHECK(on_disk("pending", "prop.yard") && b.purchases.in_flight() == 1);  // the disk still says pending
    CHECK(!b.purchases.busy("prop.yard"));
    CHECK(b.purchases.step().empty() && b.purchases.in_flight() == 1);
    shop::testing::fail_record_writes(0);
    g_answer = ChargeState::Taken;
    CHECK(b.purchases.request("prop.yard").accepted);  // bought again while the old one waits for the disk
    events = b.purchases.step();
    CHECK(count(events, Kind::Bought) == 1 && b.shop.owns("prop.yard") && *g_money == 3800);
    CHECK(on_disk("owned", "prop.yard") && !on_disk("pending", "prop.yard") && b.purchases.in_flight() == 0);
}

void test_charge_unknown() {
    std::printf("purchases: a charge that was accepted and not confirmed is owned\n");
    Bench b("unknown");
    g_answer = ChargeState::Unknown;
    CHECK(b.purchases.request("prop.yard").accepted);
    const std::vector<Purchases::Event> events = b.purchases.step();
    CHECK(events.size() == 1 && events[0].kind == Kind::Bought && !events[0].charged);
    CHECK(events[0].note.find("not seen to arrive") != std::string::npos);
    CHECK(b.shop.owns("prop.yard") && on_disk("owned", "prop.yard") && !on_disk("pending", "prop.yard"));
}

void test_owned_not_written() {
    std::printf("purchases: paid, and the record cannot be written\n");
    Bench b("not-saved");
    g_answer = ChargeState::Waiting;
    CHECK(b.purchases.request("prop.yard").accepted);
    b.purchases.step();
    shop::testing::fail_record_writes(-1);
    settle(*g_last, ChargeState::Taken);
    std::vector<Purchases::Event> events = b.purchases.step();
    CHECK(count(events, Kind::Bought) == 1 && count(events, Kind::NotSaved) == 1 && events.size() == 2);
    // Owned in memory; the disk still holds the pending entry, which the next
    // start would turn into ownership.
    CHECK(b.shop.owns("prop.yard") && on_disk("pending", "prop.yard") && !on_disk("owned", "prop.yard"));
    CHECK(b.purchases.in_flight() == 1 && b.purchases.step().empty());  // said once
    Purchases::Answer again = b.purchases.request("prop.yard");
    CHECK(!again.accepted && again.reason == "owned already");
    shop::testing::fail_record_writes(0);
    events = b.purchases.step();
    CHECK(events.size() == 1 && events[0].kind == Kind::Saved);
    CHECK(on_disk("owned", "prop.yard") && !on_disk("pending", "prop.yard") && b.purchases.in_flight() == 0);
    CHECK(g_asks == 1 && *g_money == 3800);
}

void test_recovery() {
    std::printf("purchases: a run that ended in the middle\n");
    {
        Bench b("recovery");
        g_answer = ChargeState::Waiting;
        CHECK(b.purchases.request("prop.yard").accepted);
        b.purchases.step();
        CHECK(on_disk("pending", "prop.yard") && g_asks == 1);
        // The process ends here: the charge may or may not have been booked.
    }
    {
        Bench b("recovery", false);
        CHECK(b.opened && !b.shop.owns("prop.yard") && b.shop.pending_now("prop.yard"));
        // Until `recover` has run, the property cannot be bought a second time.
        CHECK(b.purchases.request("prop.yard").accepted);  // looked at only...
        CHECK(b.purchases.step().empty() && g_asks == 0);  // ...and dropped: it is written down already
        const std::vector<Purchases::Event> events = b.purchases.recover();
        CHECK(events.size() == 1 && events[0].kind == Kind::Recovered && events[0].id == "prop.yard" &&
              events[0].price == 1200);
        CHECK(b.shop.owns("prop.yard") && on_disk("owned", "prop.yard") && !on_disk("pending", "prop.yard"));
        CHECK(g_asks == 0 && *g_money == 5000);  // never charged a second time
        CHECK(b.purchases.recover().empty());
        Purchases::Answer again = b.purchases.request("prop.yard");
        CHECK(!again.accepted && again.reason == "owned already");
    }
    {
        // A third start: nothing left to recover, the ownership is there.
        Bench b("recovery", false);
        CHECK(b.shop.owns("prop.yard") && b.purchases.recover().empty());
    }
}

void test_unreadable_record() {
    std::printf("purchases: an unreadable record sells nothing and is not overwritten\n");
    const fs::path dir =
        fs::temp_directory_path() / ("vmod-unit-" + std::to_string(GetCurrentProcessId())) / "purchases" / "unreadable";
    std::error_code ec;
    fs::remove_all(dir, ec);
    fs::create_directories(dir, ec);
    const std::string damaged = "{ \"version\": 1, \"owned\": [ {\"id\": \"prop.yard\"";
    {
        std::ofstream out(dir / "slot.json", std::ios::binary);
        out << damaged;
    }
    Bench b("unreadable", false);
    CHECK(!b.opened && !b.shop.record_readable());
    const Purchases::Answer a = b.purchases.request("prop.yard");
    CHECK(!a.accepted && a.reason.find("unreadable") != std::string::npos);
    CHECK(b.purchases.step().empty() && g_asks == 0);
    CHECK(!b.shop.write_record() && record_text() == damaged);
    bool kept = false;
    for (const auto& entry : fs::directory_iterator(dir, ec)) {
        if (entry.path().filename().wstring().rfind(L"slot.json.unreadable-", 0) == 0) kept = true;
    }
    CHECK(kept);
}

void test_record_format() {
    std::printf("purchases: the record's file\n");
    const fs::path dir =
        fs::temp_directory_path() / ("vmod-unit-" + std::to_string(GetCurrentProcessId())) / "purchases" / "format";
    std::error_code ec;
    fs::remove_all(dir, ec);
    fs::create_directories(dir, ec);
    {
        // A record written before pending purchases existed.
        std::ofstream out(dir / "slot.json", std::ios::binary);
        out << R"({"version": 1, "slot": "slot", "owned": [{"id": "prop.loft", "price": 500, "time": "2026-12-13T10:00:00"}]})";
    }
    shop::Store store;
    CHECK(store.open(dir, "slot") && store.readable() && store.owns("prop.loft") && store.pending().empty());
    shop::Pending p;
    p.id = "prop.yard";
    p.price = 1200;
    p.charge = false;
    store.set_pending(p);
    p.id = "prop.loft";  // owned: never pending
    store.set_pending(p);
    CHECK(store.pending().size() == 1 && store.is_pending("prop.yard") && !store.is_pending("prop.loft"));
    CHECK(store.save());
    shop::Store again;
    CHECK(again.open(dir, "slot") && again.owns("prop.loft") && again.pending().size() == 1);
    CHECK(again.pending()[0].id == "prop.yard" && again.pending()[0].price == 1200 && !again.pending()[0].charge &&
          !again.pending()[0].asked_at.empty());
    CHECK(again.add("prop.yard", 1200) && again.pending().empty() && again.owns("prop.yard"));
    // The file that is written is whole or not there at all: no ".tmp" stays.
    CHECK(!fs::exists(dir / "slot.json.tmp"));
    // The durable write itself.
    const fs::path file = dir / "deep" / "x.json";
    CHECK(vmod::write_file_durable(file, "one") && vmod::read_file(file) == std::optional<std::string>("one"));
    CHECK(vmod::write_file_durable(file, "two") && vmod::read_file(file) == std::optional<std::string>("two"));
    CHECK(vmod::write_file_durable(file, "") && vmod::read_file(file) == std::optional<std::string>(""));
    fs::remove_all(dir, ec);
}

void test_wallet_ask() {
    std::printf("purchases: asking a source that only takes\n");
    // The game's own money, with no game: asked, and it ends as not taken.
    wallet::use(wallet::game_source());
    wallet::ChargeHandle none = wallet::ask(10);
    CHECK(none && none->state() != ChargeState::Taken);
    CHECK(wallet::ask(0)->state() == ChargeState::NotTaken);
    static int64_t taken = 0;
    static bool works = true;
    wallet::Source only_take;
    only_take.money = [] { return std::optional<int64_t>(100); };
    only_take.take = [](int64_t amount) {
        if (works) taken += amount;
        return works;
    };
    wallet::use(only_take);
    CHECK(wallet::ask(30)->state() == ChargeState::Taken && taken == 30);
    works = false;
    CHECK(wallet::ask(30)->state() == ChargeState::NotTaken && taken == 30);
    wallet::use(wallet::game_source());
}

}  // namespace

void test_purchase_all() {
    test_order();
    test_refusals();
    test_one_charge();
    test_intent_not_written();
    test_charge_refused();
    test_charge_unknown();
    test_owned_not_written();
    test_recovery();
    test_unreadable_record();
    test_record_format();
    test_wallet_ask();
}
