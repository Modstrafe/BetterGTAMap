// Unit tests of what sells the properties in the game's Real Estate app: the
// catalog's property fields, the listings' keys, the event decisions of the
// bridge, the wallet's rule and the recording of a purchase. No game.
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <optional>
#include <set>
#include <string>
#include <utility>

#include <windows.h>

#include "catalog.h"
#include "gamebridge.h"
#include "live.h"
#include "shop.h"
#include "vmod/json.h"
#include "vmod/util.h"
#include "wallet.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "estate_tests.cpp: " #expr, __LINE__)

namespace fs = std::filesystem;
using gamebridge::Action;
using gamebridge::PhoneEvent;
using gamebridge::Shown;

vmod::json::Value json_of(const char* text) {
    auto parsed = vmod::json::parse(text);
    if (!parsed.ok()) std::printf("  (test JSON does not parse: %s)\n", parsed.error.c_str());
    return parsed.value;
}

const char* const kEstate = R"({
  "apps": [
    {"id": "estate", "name": "Real Estate", "items": [
      {"id": "prop.old", "name": "Old", "type": "property", "price": 500, "unlock": "garage_a"},
      {"id": "prop.new", "name": "New", "type": "property", "price": 1200, "image": "images/garage.png",
       "place": "Vice Beach", "position": [10.5, -20, 3.25], "heading": 90,
       "props": [{"model": "prop_a", "offset": [1, 2, 3], "heading": 45}, {"model": "prop_b"}, {"offset": [1, 1, 1]}]},
      {"id": "prop.pic", "name": "Pic", "type": "property", "price": 1, "image": "images/a.png",
       "picture": "images/b.png", "position": [0, 0, 0]},
      {"id": "prop.bad", "name": "Bad", "type": "property", "price": 1, "position": [1, 2],
       "props": [{"model": "prop_c", "offset": "here"}]}
    ]}
  ]
})";

void test_catalog_fields() {
    std::printf("estate: catalog\n");
    const shop::Catalog c = shop::Catalog::parse(json_of(kEstate));
    CHECK(c.items.size() == 4);
    // The prop without a model, the position of two numbers, the offset that is text.
    CHECK(c.warnings.size() == 3);
    const shop::Item* old = c.find("prop.old");
    CHECK(old && old->place.empty() && old->picture.empty() && !old->has_position() && old->props.empty());
    CHECK(old && old->inputs.at("key") == vmod::joaat("garage_a"));
    const shop::Item* item = c.find("prop.new");
    CHECK(item && item->place == "Vice Beach" && item->picture == "images/garage.png" && item->has_position());
    CHECK(item && item->position[0] == 10.5f && item->position[1] == -20.0f && item->position[2] == 3.25f);
    CHECK(item && item->heading == 90.0f && item->props.size() == 2);
    CHECK(item && item->props[0].model == "prop_a" && item->props[0].offset[2] == 3.0f && item->props[0].heading == 45.0f);
    CHECK(item && item->props[1].model == "prop_b" && item->props[1].offset[0] == 0.0f);
    CHECK(item && item->inputs.count("key") == 0);  // no "unlock": still a property
    const shop::Item* pic = c.find("prop.pic");
    CHECK(pic && pic->picture == "images/b.png" && pic->image == "images/a.png" && !pic->has_position());
    const shop::Item* bad = c.find("prop.bad");
    CHECK(bad && !bad->has_position() && bad->props.size() == 1 && bad->props[0].offset[0] == 0.0f);
}

void test_keys() {
    std::printf("estate: keys\n");
    const char* ids[] = {"prop.example_garage", "prop.example_apartment", "a", "b", "prop.a", "prop.b", ""};
    std::set<uint32_t> texts;
    std::set<uint64_t> pictures;
    for (const char* id : ids) {
        const gamebridge::Keys k = gamebridge::keys_of(id);
        CHECK(k.name != 0 && k.place != 0 && k.picture != 0);
        texts.insert(k.name);
        texts.insert(k.place);
        pictures.insert(k.picture);
    }
    CHECK(texts.size() == 2 * std::size(ids) && pictures.size() == std::size(ids));
    CHECK(gamebridge::keys_of("x").name == gamebridge::keys_of("x").name);  // the same every time
    CHECK(gamebridge::empty_text_hash() != 0 && texts.count(gamebridge::empty_text_hash()) == 0);
}

PhoneEvent select_on(uint32_t widget, uint32_t index = 0) {
    PhoneEvent e;
    e.channel = gamebridge::kPhoneChannel;
    e.type = gamebridge::kEventSelect;
    e.widget = widget;
    e.index = index;
    return e;
}

void test_decide() {
    std::printf("estate: events\n");
    using gamebridge::decide;
    Shown shown;
    shown.first = 7;
    shown.count = 2;

    // Not ours: the app's own listings, other widgets, other channels, nothing shown.
    CHECK(decide(select_on(gamebridge::kWidgetListings, 6), shown, 1000).action == Action::Pass);
    CHECK(decide(select_on(gamebridge::kWidgetListings, 9), shown, 1000).action == Action::Pass);
    CHECK(decide(select_on(gamebridge::kWidgetBack), shown, 1000).action == Action::Pass);
    PhoneEvent other = select_on(gamebridge::kWidgetListings, 7);
    other.channel = 1;
    CHECK(decide(other, shown, 1000).action == Action::Pass);
    PhoneEvent move = select_on(gamebridge::kWidgetListings, 7);
    move.type = 0x12345678;
    CHECK(decide(move, shown, 1000).action == Action::Pass);
    Shown none;
    CHECK(decide(select_on(gamebridge::kWidgetListings, 0), none, 1000).action == Action::Pass);

    // Ours: the sheet goes up, for the right one.
    gamebridge::Decision d = decide(select_on(gamebridge::kWidgetListings, 8), shown, 1000);
    CHECK(d.action == Action::OpenSheet && d.listing == 1);
    d = decide(select_on(gamebridge::kWidgetListings, 7), shown, 1000);
    CHECK(d.action == Action::OpenSheet && d.listing == 0);

    // The sheet is up: its options, and nothing reaches the script.
    Shown sheet = shown;
    sheet.sheet = 1;
    d = decide(select_on(gamebridge::kWidgetBuy, 0), sheet, 1000);
    CHECK(d.action == Action::Buy && d.listing == 1);
    d = decide(select_on(gamebridge::kWidgetDestination, 1), sheet, 1000);
    CHECK(d.action == Action::Go && d.listing == 1);
    CHECK(decide(select_on(gamebridge::kWidgetMap, 2), sheet, 1000).action == Action::Go);
    CHECK(decide(select_on(gamebridge::kWidgetBack), sheet, 1000).action == Action::CloseSheet);
    CHECK(decide(select_on(0x11111111), sheet, 1000).action == Action::Swallow);
    CHECK(decide(move, sheet, 1000).action == Action::Swallow);
    CHECK(decide(select_on(gamebridge::kWidgetListings, 2), sheet, 1000).action == Action::Swallow);
    CHECK(decide(other, sheet, 1000).action == Action::Pass);
    sheet.sheet_owned = true;
    CHECK(decide(select_on(gamebridge::kWidgetBuy, 0), sheet, 1000).action == Action::Swallow);
    CHECK(decide(select_on(gamebridge::kWidgetDestination, 1), sheet, 1000).action == Action::Go);

    // The second select of one key press, right after the sheet closed.
    Shown closed = shown;
    closed.sheet_closed_at = 1000;
    CHECK(decide(select_on(gamebridge::kWidgetListings, 7), closed, 1000).action == Action::Swallow);
    CHECK(decide(select_on(gamebridge::kWidgetListings, 7), closed, 1000 + gamebridge::kDebounceMs - 1).action ==
          Action::Swallow);
    CHECK(decide(select_on(gamebridge::kWidgetListings, 7), closed, 1000 + gamebridge::kDebounceMs).action ==
          Action::OpenSheet);
    CHECK(decide(select_on(gamebridge::kWidgetListings, 3), closed, 1000).action == Action::Pass);  // not ours
    CHECK(std::string(gamebridge::name_of(Action::OpenSheet)) == "open sheet");
}

void test_fit() {
    std::printf("estate: room in the list\n");
    gamebridge::Fit f = gamebridge::fit(7, 8, 2);
    CHECK(f.add == 1 && f.left_out == 1);
    f = gamebridge::fit(3, 8, 2);
    CHECK(f.add == 2 && f.left_out == 0);
    f = gamebridge::fit(8, 8, 2);
    CHECK(f.add == 0 && f.left_out == 2);
    f = gamebridge::fit(0, 8, 2);  // nothing to copy from
    CHECK(f.add == 0 && f.left_out == 2);
    f = gamebridge::fit(9, 8, 1);
    CHECK(f.add == 0 && f.left_out == 1);
    // The storage is grown when ours do not fit: twice, or as much as needed.
    CHECK(gamebridge::room_needed(7, 8, 1) == 8);
    CHECK(gamebridge::room_needed(7, 8, 2) == 16);
    CHECK(gamebridge::room_needed(3, 4, 12) == 15);
    CHECK(gamebridge::room_needed(0, 8, 20) == 8);  // nothing to copy from: no growth
    CHECK(gamebridge::fit(7, gamebridge::room_needed(7, 8, 2), 2).add == 2);
}

// A stand-in for the game's money.
std::optional<int64_t> g_money;
bool g_take_works = true;
int64_t g_taken = 0;
int g_takes = 0;

std::optional<int64_t> fake_money() { return g_money; }
bool fake_take(int64_t amount) {
    ++g_takes;
    if (!g_take_works) return false;
    g_taken += amount;
    *g_money -= amount;
    return true;
}

void test_wallet() {
    std::printf("estate: wallet\n");
    // The game's money, with no game: unknown, and nothing is taken.
    CHECK(!wallet::money() && !wallet::take(10));
    wallet::report();
    wallet::Payment p = wallet::pay(100, true);
    CHECK(p.bought && !p.charged && p.reason.find("NOT charged") != std::string::npos);
    p = wallet::pay(100, false);
    CHECK(!p.bought && !p.charged);

    wallet::Source fake;
    fake.money = fake_money;
    fake.take = fake_take;
    wallet::use(fake);
    g_money = 1000;
    p = wallet::pay(400, false);
    CHECK(p.bought && p.charged && g_taken == 400 && *g_money == 600);
    p = wallet::pay(601, true);  // known and not enough: refused even so
    CHECK(!p.bought && g_takes == 1 && p.reason.find("not enough") != std::string::npos);
    p = wallet::pay(600, false);  // the pocket must hold more than the price
    CHECK(!p.bought && g_takes == 1);
    p = wallet::pay(599, false);
    CHECK(p.bought && p.charged && *g_money == 1 && g_takes == 2);
    g_money = 1000;
    g_take_works = false;
    p = wallet::pay(10, true);
    CHECK(!p.bought && !p.charged && p.reason.find("could not be taken") != std::string::npos);
    g_money.reset();
    p = wallet::pay(10, false);
    CHECK(!p.bought);
    p = wallet::pay(0, false);
    CHECK(p.bought && !p.charged);
    wallet::use(wallet::game_source());
    CHECK(!wallet::money());
}

void test_recording() {
    std::printf("estate: recording a purchase\n");
    const fs::path dir = fs::temp_directory_path() / ("vmod-unit-" + std::to_string(GetCurrentProcessId())) / "estate";
    std::error_code ec;
    fs::remove_all(dir, ec);
    fs::create_directories(dir, ec);
    {
        shop::Shop s;
        s.set_catalog(shop::Catalog::parse(json_of(kEstate)));
        CHECK(s.open_store(dir, "slot"));
        CHECK(s.record_purchase("prop.new", 1200, false));
        CHECK(s.owns("prop.new") && !fs::exists(dir / "slot.json"));  // in memory only, so far
        CHECK(s.write_record() && fs::exists(dir / "slot.json"));
        CHECK(!s.record_purchase("prop.new", 1200));  // owned already
        CHECK(!s.record_purchase("prop.none", 1));    // not in the catalog
        CHECK(s.record_purchase("prop.old", 500));
        CHECK(s.status().last_ok && s.status().result_seq == 2);
    }
    shop::Shop again;
    again.set_catalog(shop::Catalog::parse(json_of(kEstate)));
    CHECK(again.open_store(dir, "slot"));
    CHECK(again.owns("prop.new") && again.owns("prop.old") && !again.owns("prop.pic"));
}

// A premises file of the editor, with one key changed (or removed: an empty value).
std::string premises_text(const std::string& key = {}, const std::string& value = {}) {
    const std::pair<std::string, std::string> fields[] = {
        {"format", "1"},
        {"id", "\"prop.bayside_yard\""},
        {"name", "\"Bayside Workshop Yard\""},
        {"kind", "\"workshop\""},
        {"for_sale", "true"},
        {"price", "4500"},
        {"place", "\"Bayside\""},
        {"picture", "\"bayside_yard.png\""},
        {"description", "\"A yard.\""},
        {"position", "[-461.0, 1223.5, 3.1]"},
        {"heading", "0"},
        {"props", "[{\"model\": \"prop_am_workbench_metal_01a\", \"offset\": [0.7, 6.5, -1.1], \"heading\": 0, "
                  "\"label\": \"Workbench\"}]"},
        {"doors", "[{\"label\": \"Front door\", \"offset\": [0, 0, 0], \"locked\": false}]"},
        {"notes", "\"\""},
        {"editor_only", "{\"zoom\": 3}"},
    };
    std::string out = "{\n";
    bool first = true;
    for (const auto& field : fields) {
        std::string v = field.first == key ? value : field.second;
        if (v.empty()) continue;
        out += (first ? "  \"" : ",\n  \"") + field.first + "\": " + v;
        first = false;
    }
    if (!key.empty() && std::none_of(std::begin(fields), std::end(fields), [&](const auto& f) { return f.first == key; })) {
        out += ",\n  \"" + key + "\": " + value;
    }
    return out + "\n}\n";
}

/// The same text with "for_sale": false.
std::string not_for_sale(std::string text) {
    const std::string yes = "\"for_sale\": true";
    const size_t at = text.find(yes);
    if (at != std::string::npos) text.replace(at, yes.size(), "\"for_sale\": false");
    return text;
}

/// True when the text is skipped; the reason goes to `why`.
bool skipped(const std::string& text, std::string* why = nullptr) {
    shop::Catalog c = shop::Catalog::parse(json_of(kEstate));
    std::string error;
    const bool added = c.add_premises_file(text, fs::path(L"C:/mod/premises/x.json"), &error);
    if (why) *why = error;
    return !added && !error.empty() && c.items.size() == 4;
}

void test_premises_file() {
    std::printf("estate: premises file\n");
    const fs::path file = fs::path(L"C:/mod/premises/bayside_yard.json");
    shop::Catalog c = shop::Catalog::parse(json_of(kEstate));
    std::string error;
    CHECK(c.add_premises_file(premises_text(), file, &error) && error.empty());
    const shop::Item* item = c.find("prop.bayside_yard");
    CHECK(item && item->type == "property" && item->name == "Bayside Workshop Yard" && item->price == 4500);
    CHECK(item && item->place == "Bayside" && item->description == "A yard." && item->for_sale);
    CHECK(item && item->position[0] == -461.0f && item->position[1] == 1223.5f && item->position[2] == 3.1f);
    CHECK(item && item->props.size() == 1 && item->props[0].model == "prop_am_workbench_metal_01a");
    CHECK(item && item->props[0].offset[0] == 0.7f && item->props[0].offset[2] == -1.1f);
    CHECK(item && item->proc == "property.unlock" && item->glyph == "estate");
    // The picture is beside the file, not beside the mod.
    CHECK(item && fs::path(vmod::widen(item->picture)) == fs::path(L"C:/mod/premises/bayside_yard.png"));
    // It joins the shop that sells the catalog's properties, in its list.
    CHECK(item && item->app == 0 && c.apps.size() == 1 && c.apps[0].categories[0].items.back() == c.items.size() - 1);
    CHECK(item && shop::listed(*item, false));

    // Each rule.
    std::string why;
    CHECK(skipped("{ not json", &why) && why.find("not JSON") != std::string::npos);
    CHECK(skipped("[1, 2]"));
    CHECK(skipped(premises_text("format", "2"), &why) && why.find("format") != std::string::npos);
    CHECK(skipped(premises_text("format", "\"1\"")));
    CHECK(skipped(premises_text("format", "")));
    CHECK(skipped(premises_text("id", ""), &why) && why.find("id") != std::string::npos);
    CHECK(skipped(premises_text("id", "\"prop bad\"")));
    CHECK(skipped(premises_text("id", "\"prop/yard\"")));
    CHECK(!skipped(premises_text("id", "\"Prop-2.yard_B\"")));
    CHECK(skipped(premises_text("name", ""), &why) && why.find("name") != std::string::npos);
    CHECK(skipped(premises_text("name", "\"\"")));
    CHECK(skipped(premises_text("price", "-5")));
    CHECK(skipped(premises_text("price", "")));  // for sale needs a price
    CHECK(skipped(premises_text("for_sale", "\"no\"")));
    CHECK(skipped(premises_text("position", "[1, 2]")));
    CHECK(skipped(premises_text("props", "[{\"offset\": [0, 0, 0]}]")));
    // Ignored: kind, doors, notes, label and unknown keys; an absent picture is no picture.
    CHECK(!skipped(premises_text("kind", "[1]")));
    CHECK(!skipped(premises_text("doors", "\"anything\"")));
    CHECK(!skipped(premises_text("unknown", "{\"a\": 1}")));
    shop::Catalog plain = shop::Catalog::parse(json_of(kEstate));
    CHECK(plain.add_premises_file(premises_text("picture", ""), file, nullptr) && plain.items.back().picture.empty());

    // Duplicate ids: with the catalog, and with an earlier file.
    CHECK(skipped(premises_text("id", "\"prop.new\""), &why) && why.find("taken") != std::string::npos);
    CHECK(!c.add_premises_file(premises_text(), file, &error) && error.find("taken") != std::string::npos);
    CHECK(c.items.size() == 5);

    // Not for sale: known, not offered, listed once owned.
    CHECK(c.add_premises_file(not_for_sale(premises_text("id", "\"prop.hidden\"")), file, &error));
    const shop::Item* hidden = c.find("prop.hidden");
    CHECK(hidden && !hidden->for_sale && !shop::listed(*hidden, false) && shop::listed(*hidden, true));
    CHECK(c.apps[0].categories[0].items.back() != c.items.size() - 1);  // not in the shop's list
    // Without a price when not for sale.
    CHECK(!skipped(not_for_sale(premises_text("price", ""))));
    // The catalog's own properties are listed as before.
    CHECK(shop::listed(*c.find("prop.old"), false));
    shop::Item car;
    car.type = "vehicle";
    CHECK(!shop::listed(car, true));

    // A catalog with no property: the editor's properties get a shop of their own.
    shop::Catalog empty = shop::Catalog::parse(json_of(R"({"apps": [{"id": "cars", "items": [
        {"id": "car", "model": "x", "price": 1}]}]})"));
    CHECK(empty.add_premises_file(premises_text(), file, nullptr) && empty.apps.size() == 2 &&
          empty.items.back().app == 1 && empty.apps[1].categories[0].items.size() == 1);
}

void write_text(const fs::path& path, const std::string& text) {
    std::ofstream out(path, std::ios::binary | std::ios::trunc);
    out << text;
}

void test_premises_folder() {
    std::printf("estate: premises folder\n");
    const fs::path dir = fs::temp_directory_path() / ("vmod-unit-" + std::to_string(GetCurrentProcessId())) / "premises";
    std::error_code ec;
    fs::remove_all(dir, ec);
    {
        shop::Catalog c = shop::Catalog::parse(json_of(kEstate));
        const shop::PremisesLoad load = c.add_premises_folder(dir);  // missing: none
        CHECK(load.files == 0 && load.loaded == 0 && load.warnings.empty() && c.items.size() == 4);
    }
    fs::create_directories(dir, ec);
    write_text(dir / "b_second.json", premises_text("id", "\"prop.second\""));
    write_text(dir / "a_first.json", premises_text());
    write_text(dir / "c_same.json", premises_text());          // the id of a_first
    write_text(dir / "d_broken.json", "{ \"format\": 1, ");   // does not parse
    write_text(dir / "e_format.JSON", premises_text("format", "7"));
    write_text(dir / "notes.txt", "not a premises file");
    fs::create_directories(dir / "sub.json", ec);               // a folder, not a file
    shop::Catalog c = shop::Catalog::parse(json_of(kEstate));
    const shop::PremisesLoad load = c.add_premises_folder(dir);
    CHECK(load.files == 5 && load.loaded == 2 && load.skipped() == 3 && load.warnings.size() == 3);
    CHECK(c.items.size() == 6 && c.items[4].id == "prop.bayside_yard" && c.items[5].id == "prop.second");
    CHECK(load.warnings.size() == 3 && load.warnings[0].rfind("c_same.json skipped: ", 0) == 0 &&
          load.warnings[1].rfind("d_broken.json skipped: not JSON", 0) == 0 &&
          load.warnings[2].rfind("e_format.JSON skipped: ", 0) == 0);
    CHECK(fs::path(vmod::widen(c.items[4].picture)) == dir / "bayside_yard.png");
    fs::remove_all(dir, ec);
}

void test_not_for_sale_purchase() {
    std::printf("estate: not for sale\n");
    shop::Shop s;
    shop::Catalog c = shop::Catalog::parse(json_of(kEstate));
    CHECK(c.add_premises_file(not_for_sale(premises_text()), fs::path(L"x.json"), nullptr));
    s.set_catalog(std::move(c));
    std::string error;
    // Refused as unknown before anything else is asked (no game here either).
    CHECK(!s.request_buy("prop.bayside_yard", &error) && error.find("prop.bayside_yard") != std::string::npos);
}

void test_live() {
    std::printf("estate: live position\n");
    live::Pose p;
    p.in_world = true;
    p.x = -461.0f;
    p.y = 1223.5f;
    p.z = 3.1f;
    p.heading = 123.4f;
    CHECK(live::text_of("2026-12-13T19:50:01", p) ==
          "{ \"time\": \"2026-12-13T19:50:01\", \"in_world\": true, \"position\": [-461.000, 1223.500, 3.100], "
          "\"heading\": 123.40 }\n");
    const auto parsed = vmod::json::parse(live::text_of("2026-12-13T19:50:01", p));
    CHECK(parsed.ok() && parsed.value["in_world"].as_bool() && parsed.value["position"].a.size() == 3 &&
          parsed.value["heading"].as_num() > 123.3);
    live::Pose out;
    CHECK(live::text_of("t", out) ==
          "{ \"time\": \"t\", \"in_world\": false, \"position\": [0.000, 0.000, 0.000], \"heading\": 0.00 }\n");

    CHECK(std::fabs(live::degrees_of(3.14159265f) - 180.0f) < 0.01f);
    CHECK(std::fabs(live::degrees_of(-1.57079633f) - 270.0f) < 0.01f);
    CHECK(live::degrees_of(0) == 0.0f);

    live::Pose q = p;
    CHECK(!live::changed(p, q));
    q.x += 0.04f;
    CHECK(!live::changed(p, q));
    q.x += 0.02f;
    CHECK(live::changed(p, q));
    q = p;
    q.heading += 0.9f;
    CHECK(!live::changed(p, q));
    q.heading = p.heading + 1.5f;
    CHECK(live::changed(p, q));
    live::Pose a = p, b = p;
    a.heading = 359.6f;
    b.heading = 0.2f;  // across north: 0.6 degrees
    CHECK(!live::changed(a, b));
    CHECK(live::changed(p, out) && live::changed(out, p));
    live::Pose out2;
    out2.x = 5;
    CHECK(!live::changed(out, out2));  // not in the world: nothing to follow

    q = p;
    q.x += 1;
    CHECK(live::due(true, 0, p, p));                     // the first write
    CHECK(!live::due(false, 100, p, q));                 // at most twice a second
    CHECK(live::due(false, live::kMinGapMs, p, q));      // moved
    CHECK(!live::due(false, 1999, p, p));                // nothing new
    CHECK(live::due(false, live::kAliveMs, p, p));       // alive
    CHECK(!live::due(false, 1000, out, out));            // still out: not in a loop
}

}  // namespace

void test_estate_all() {
    test_catalog_fields();
    test_keys();
    test_decide();
    test_fit();
    test_wallet();
    test_recording();
    test_premises_file();
    test_premises_folder();
    test_not_for_sale_purchase();
    test_live();
}
