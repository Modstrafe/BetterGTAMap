// Unit tests of the switches (mods/shop/src/features.h), of packages that
// exclude, need and replace each other (package.h) and of a packages folder
// that changes while the mod runs (reload.h). No game.
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

#include <windows.h>

#include "capabilities.h"
#include "features.h"
#include "package.h"
#include "reload.h"
#include "shop.h"
#include "vmod/json.h"
#include "vmod/util.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "reload_tests.cpp: " #expr, __LINE__)

namespace fs = std::filesystem;
namespace caps = shop::caps;
namespace package = shop::package;
using package::Code;
using package::State;
using Ids = std::vector<std::string>;

bool has(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

void write_file(const fs::path& path, const std::string& bytes) {
    std::error_code ec;
    fs::create_directories(path.parent_path(), ec);
    std::ofstream out(path, std::ios::binary);
    out.write(bytes.data(), static_cast<std::streamsize>(bytes.size()));
}

fs::path fresh_dir(const char* name) {
    const fs::path dir = fs::temp_directory_path() / ("vmod-unit-" + std::to_string(GetCurrentProcessId())) / "reload" / name;
    std::error_code ec;
    fs::remove_all(dir, ec);
    fs::create_directories(dir, ec);
    return dir;
}

/// A package with one property per id, all at `price`.
struct Make {
    std::string id;
    std::string version = "1.0.0";
    Ids properties;
    int price = 1000;
    std::vector<package::Dependency> needs;
    Ids conflicts;
    std::string transitions;  // the entries of interiors/transitions.json
    Ids optional;
    Ids required;

    std::string bytes() const {
        package::Manifest m;
        m.id = id;
        m.name = id;
        m.version = version;
        m.creator = "QA";
        m.game_builds = {"b99f876b74d4a77f"};
        m.dependencies = needs;
        m.conflicts = conflicts;
        m.optional_caps = optional;
        m.requires_caps = required;
        std::string list;
        for (const std::string& p : properties) {
            list += (list.empty() ? "" : ", ") + std::string("{\"format\": 1, \"id\": \"") + p + "\", \"name\": \"" + p +
                    "\", \"price\": " + std::to_string(price) +
                    ", \"position\": [10, 20, 30], \"props\": [{\"model\": \"prop_a\"}]}";
        }
        std::vector<package::Entry> entries{{"commerce/properties.json", "{\"properties\": [" + list + "]}"}};
        if (!transitions.empty()) entries.push_back({"interiors/transitions.json", "{\"transitions\": [" + transitions + "]}"});
        return package::build(m, entries);
    }
};

Make make(const std::string& id, const std::string& version = "1.0.0", Ids properties = {}, int price = 1000,
          std::vector<package::Dependency> needs = {}) {
    Make m;
    m.id = id;
    m.version = version;
    m.properties = std::move(properties);
    m.price = price;
    m.needs = std::move(needs);
    return m;
}

package::Options options(const fs::path& dir, bool newest = true) {
    package::Options o;
    o.runtime_version = VMOD_VERSION;
    o.game_build = "b99f876b74d4a77f";
    o.cache = dir / ".cache";
    o.newest = newest;
    return o;
}

/// The result of a file; an empty one, and a failed check, when there is none.
const package::Result& of(const package::Report& report, const std::string& file) {
    static const package::Result none;
    for (const package::Result& r : report.packages) {
        if (r.file == file) return r;
    }
    CHECK(!"the file is in the report");
    return none;
}

bool is(const package::Report& report, const std::string& file, State state, Code code, const std::string& part = {}) {
    const package::Result& r = of(report, file);
    const bool right = r.state == state && r.code == code && has(r.reason, part);
    if (!right) std::printf("  (%s: %s %s: %s)\n", file.c_str(), package::name(r.state), package::name(r.code), r.reason.c_str());
    return right;
}

int64_t price_of(const shop::Catalog& catalog, const std::string& id) {
    const shop::Item* item = catalog.find(id);
    return item ? item->price : -1;
}

// ---- the switches ------------------------------------------------------------------------

void test_switches() {
    std::printf("switches: shop.json\n");
    const auto read = [](const std::string& text, Ids* warnings = nullptr) {
        return shop::features::read(vmod::json::parse(text).value, warnings);
    };
    // Nothing said: what earlier versions did.
    for (const char* text : {"{}", "null", "[]"}) {
        const shop::features::Features f = read(text);
        CHECK(!f.prop_streaming && !f.streaming.by_distance && !f.transitions && !f.leaves && !f.live_reload && !f.updates);
    }
    shop::features::Features f =
        read(R"({"prop_streaming": {"on": true, "make_within": 50, "remove_beyond": 90, "max_live": 10},
                 "interior_transitions": true, "door_leaves": true, "package_live_reload": {"on": true}, "package_updates": false})");
    CHECK(f.prop_streaming && f.streaming.by_distance && f.streaming.make_within == 50 && f.streaming.remove_beyond == 90 &&
          f.streaming.max_live == 10);
    CHECK(f.transitions && f.leaves && f.live_reload && !f.updates);
    Ids warnings;
    f = read(R"({"prop_streaming": {"on": true, "make_within": "near"}, "interior_transitions": "yes", "package_updates": 1})", &warnings);
    CHECK(f.prop_streaming && f.streaming.make_within == stream::Limits{}.make_within && !f.transitions && !f.updates);
    CHECK(warnings.size() == 3);

    // Each has a capability that says what it is, and that goes with it.
    const char* const kCapabilities[] = {"world.prop_streaming", "interior.transition", "door.leaf", "package.live_reload", "package.update"};
    for (const char* id : kCapabilities) {
        const caps::Capability* c = caps::built_in().find(id);
        CHECK(c && c->status == caps::Status::Unverified && has(c->note, "not verified in game"));
    }
    caps::Table table = caps::built_in();
    shop::features::apply(read("{}"), table);
    for (const char* id : kCapabilities) CHECK(!table.usable(id) && has(table.why_not(id), "switched off in shop.json"));
    table = caps::built_in();
    shop::features::apply(
        read(R"({"prop_streaming": true, "interior_transitions": true, "door_leaves": true, "package_live_reload": true,
                 "package_updates": true})"),
        table);
    for (const char* id : kCapabilities) CHECK(table.usable(id));
}

// ---- packages among each other ------------------------------------------------------------

void test_needs() {
    std::printf("packages: what they need and exclude\n");
    const fs::path dir = fresh_dir("needs");
    const auto add = [&](const char* file, const Make& m) { write_file(dir / file, m.bytes()); };
    add("base.mmgta", make("qa.base", "1.5.0", {"prop.base"}));
    add("ok.mmgta", make("qa.ok", "1.0.0", {"prop.ok"}, 1, {{"qa.base", "1.5"}}));
    add("newer.mmgta", make("qa.newer", "1.0.0", {"prop.newer"}, 1, {{"qa.base", "2.0.0"}}));
    add("missing.mmgta", make("qa.missing", "1.0.0", {}, 1, {{"qa.nowhere", ""}}));
    add("behind.mmgta", make("qa.behind", "1.0.0", {}, 1, {{"qa.missing", ""}}));
    add("disabled/off.mmgta", make("qa.off"));
    add("needs-off.mmgta", make("qa.needs-off", "1.0.0", {}, 1, {{"qa.off", ""}}));
    add("c1.mmgta", make("qa.c1", "1.0.0", {"prop.c1"}, 1, {{"qa.c2", ""}}));
    add("c2.mmgta", make("qa.c2", "1.0.0", {}, 1, {{"qa.base", ""}, {"qa.c3", ""}}));
    add("c3.mmgta", make("qa.c3", "1.0.0", {}, 1, {{"qa.c1", ""}}));
    add("on-circle.mmgta", make("qa.on-circle", "1.0.0", {}, 1, {{"qa.c1", ""}}));
    add("self.mmgta", make("qa.self", "1.0.0", {}, 1, {{"qa.self", ""}}));
    add("taker.mmgta", make("qa.taker", "1.0.0", {"prop.mine", "prop.base"}));
    add("taker2.mmgta", make("qa.taker2", "1.0.0", {"prop.catalog"}));
    Make rival = make("qa.rival");
    rival.conflicts = {"qa.base"};
    add("rival.mmgta", rival);
    add("twice.mmgta", make("qa.twice", "1.0.0", {"prop.t", "prop.t"}));

    shop::Catalog catalog;
    std::string error;
    CHECK(catalog.add_premises_file(R"({"format": 1, "id": "prop.catalog", "name": "C", "price": 1})", "x.json", &error));
    const package::Report report = package::add_folder(catalog, dir, options(dir));
    CHECK(is(report, "base.mmgta", State::Active, Code::None) && is(report, "ok.mmgta", State::Active, Code::None));
    CHECK(is(report, "newer.mmgta", State::Refused, Code::Dependency, "qa.base 2.0.0 or newer (1.5.0 is installed)"));
    CHECK(is(report, "missing.mmgta", State::Refused, Code::Dependency, "qa.nowhere (it is not installed)"));
    CHECK(is(report, "behind.mmgta", State::Refused, Code::Dependency, "qa.missing (it was refused: missing.mmgta)"));
    CHECK(is(report, "needs-off.mmgta", State::Refused, Code::Dependency, "qa.off (it is switched off: disabled/off.mmgta)"));
    CHECK(is(report, "c1.mmgta", State::Refused, Code::Cycle, "qa.c1 -> qa.c2 -> qa.c3 -> qa.c1"));
    CHECK(is(report, "c2.mmgta", State::Refused, Code::Cycle, "qa.c2 -> qa.c3 -> qa.c1 -> qa.c2"));
    CHECK(is(report, "c3.mmgta", State::Refused, Code::Cycle));
    CHECK(is(report, "self.mmgta", State::Refused, Code::Cycle, "qa.self -> qa.self"));
    CHECK(is(report, "on-circle.mmgta", State::Refused, Code::Dependency, "qa.c1 (it was refused: c1.mmgta)"));
    CHECK(is(report, "taker.mmgta", State::Refused, Code::PropertyTaken, "prop.base: this property id is taken by the package qa.base"));
    CHECK(is(report, "taker2.mmgta", State::Refused, Code::PropertyTaken, "taken by the mod's catalog"));
    CHECK(is(report, "rival.mmgta", State::Refused, Code::Conflict, "base.mmgta (qa.base)"));
    CHECK(is(report, "twice.mmgta", State::Refused, Code::Content, "prop.t: this property is there twice"));
    CHECK(of(report, "taker.mmgta").with == Ids{"qa.base"} && of(report, "taker2.mmgta").with.empty());
    CHECK(of(report, "c1.mmgta").with.size() == 3);
    CHECK(catalog.find("prop.base") && catalog.find("prop.ok") && !catalog.find("prop.mine") && !catalog.find("prop.c1"));

    const auto parsed = vmod::json::parse(package::state_text(report, "t"));
    bool told = false;
    for (const auto& p : parsed.value["packages"].a) {
        if (p["file"].as_str() != "taker.mmgta") continue;
        told = p["code"].as_str() == "property_taken" && p["with"].a.size() == 1 && p["previous"].is_bool();
    }
    CHECK(told);
}

void test_transitions_in_packages() {
    std::printf("packages: transitions\n");
    const std::string way =
        R"({"property": "prop.a", "id": "front", "entrance": {"offset": [4, 0, 0]}, "inside": {"offset": [0, 0, 40]}})";
    const fs::path dir = fresh_dir("transitions");
    Make a = make("qa.a", "1.0.0", {"prop.a", "prop.b"});
    a.transitions = way;
    a.optional = {"interior.transition"};
    write_file(dir / "a.mmgta", a.bytes());
    Make wrong = make("qa.wrong", "1.0.0", {"prop.w"});
    wrong.transitions = R"({"property": "prop.w", "id": "front", "entrance": {"offset": [4, 0, 0]}})";
    write_file(dir / "wrong.mmgta", wrong.bytes());
    Make stranger = make("qa.stranger", "1.0.0", {"prop.s"});
    stranger.transitions = way;
    write_file(dir / "stranger.mmgta", stranger.bytes());
    Make needs = make("qa.needs", "1.0.0", {"prop.n"});
    needs.required = {"interior.transition"};
    write_file(dir / "needs.mmgta", needs.bytes());

    shop::Catalog on;
    package::Report report = package::add_folder(on, dir, options(dir));
    CHECK(is(report, "a.mmgta", State::Active, Code::None) && of(report, "a.mmgta").notes.empty());
    CHECK(on.find("prop.a") && on.find("prop.a")->transitions.size() == 1 && on.find("prop.a")->transitions[0].id == "front");
    CHECK(on.find("prop.b") && on.find("prop.b")->transitions.empty());
    CHECK(is(report, "wrong.mmgta", State::Refused, Code::Content, "\"inside\""));
    CHECK(is(report, "stranger.mmgta", State::Refused, Code::Content, "prop.a, which is not a property of this package"));
    CHECK(is(report, "needs.mmgta", State::Active, Code::None));

    // Switched off: the rest of the package is taken, and what is left out is said.
    caps::Table table = caps::built_in();
    shop::features::apply({}, table);
    package::Options o = options(dir);
    o.capabilities = &table;
    shop::Catalog off;
    report = package::add_folder(off, dir, o);
    CHECK(is(report, "a.mmgta", State::Active, Code::None) && off.find("prop.a") && off.find("prop.a")->transitions.empty());
    CHECK(of(report, "a.mmgta").notes.size() == 1 && has(of(report, "a.mmgta").notes.front(), "interior_transitions"));
    CHECK(is(report, "wrong.mmgta", State::Refused, Code::Content));
    CHECK(is(report, "needs.mmgta", State::Refused, Code::Capability, "interior.transition"));
}

void test_versions() {
    std::printf("packages: versions\n");
    const fs::path dir = fresh_dir("versions");
    write_file(dir / "a-1.mmgta", make("qa.a", "1.0.0", {"prop.a"}, 100).bytes());
    write_file(dir / "a-2.mmgta", make("qa.a", "2.0.0", {"prop.a"}, 200).bytes());
    write_file(dir / "a-2b.mmgta", make("qa.a", "2.0", {"prop.a"}, 250).bytes());
    shop::Catalog catalog;
    package::Report report = package::add_folder(catalog, dir, options(dir));
    CHECK(price_of(catalog, "prop.a") == 200 && is(report, "a-2.mmgta", State::Active, Code::None));
    CHECK(is(report, "a-1.mmgta", State::Refused, Code::OlderVersion, "a-2.mmgta"));
    CHECK(is(report, "a-2b.mmgta", State::Refused, Code::SamePackage));
    // Switched off: the first by name, as before.
    shop::Catalog first;
    report = package::add_folder(first, dir, options(dir, false));
    CHECK(price_of(first, "prop.a") == 100);
    CHECK(is(report, "a-2.mmgta", State::Refused, Code::SamePackage, "one file of a package is enough"));

    // The newest cannot be used: the next one is.
    write_file(dir / "a-3.mmgta", make("qa.a", "3.0.0", {"prop.a"}, 300, {{"qa.gone", ""}}).bytes());
    shop::Catalog next;
    report = package::add_folder(next, dir, options(dir));
    CHECK(price_of(next, "prop.a") == 200 && is(report, "a-3.mmgta", State::Refused, Code::Dependency, "qa.gone"));
    CHECK(is(report, "a-2.mmgta", State::Active, Code::None) && is(report, "a-1.mmgta", State::Refused, Code::OlderVersion));
}

void test_previous() {
    std::printf("packages: the last copy that worked\n");
    const fs::path dir = fresh_dir("previous");
    package::Kept kept;
    shop::Catalog catalog;
    const auto load = [&] {
        catalog = {};
        return package::add_folder(catalog, dir, options(dir), &kept);
    };
    const std::string one = make("qa.a", "1.0.0", {"prop.a"}, 100).bytes();
    write_file(dir / "a.mmgta", one);
    write_file(dir / "addon.mmgta", make("qa.addon", "1.0.0", {"prop.addon"}, 1, {{"qa.a", "1.0.0"}}).bytes());
    package::Report report = load();
    CHECK(report.count(State::Active) == 2 && kept.size() == 2 && kept["a.mmgta"] == one);

    // Cut off in the middle: the copy is used, what needs it goes on, and it is said.
    write_file(dir / "a.mmgta", one.substr(0, one.size() / 2));
    report = load();
    const package::Result a = of(report, "a.mmgta");
    CHECK(a.state == State::Active && a.previous && a.code == Code::Damaged && a.version == "1.0.0" && !a.notes.empty());
    CHECK(!a.notes.empty() && has(a.notes.front(), "version 1.0.0, is used instead"));
    CHECK(price_of(catalog, "prop.a") == 100 && catalog.find("prop.addon") && kept["a.mmgta"] == one);

    // A new version that cannot work here, for two kinds of reason.
    Make two = make("qa.a", "2.0.0", {"prop.a"}, 200, {{"qa.gone", ""}});
    write_file(dir / "a.mmgta", two.bytes());
    report = load();
    CHECK(of(report, "a.mmgta").previous && of(report, "a.mmgta").code == Code::Dependency && price_of(catalog, "prop.a") == 100);
    two.needs = {};
    two.required = {"door.access"};
    write_file(dir / "a.mmgta", two.bytes());
    report = load();
    CHECK(of(report, "a.mmgta").previous && of(report, "a.mmgta").code == Code::Capability && price_of(catalog, "prop.a") == 100);

    // One that works takes its place, and is the copy from then on.
    two.required = {};
    write_file(dir / "a.mmgta", two.bytes());
    report = load();
    CHECK(!of(report, "a.mmgta").previous && price_of(catalog, "prop.a") == 200 && kept["a.mmgta"] == two.bytes());
    // Put back by hand to the version before: that is what the player wants.
    write_file(dir / "a.mmgta", one);
    report = load();
    CHECK(!of(report, "a.mmgta").previous && price_of(catalog, "prop.a") == 100 && kept["a.mmgta"] == one);

    // The update has a new name and the old file is gone: the copy is found by its package.
    std::error_code ec;
    fs::remove(dir / "a.mmgta", ec);
    two.needs = {{"qa.gone", ""}};
    write_file(dir / "a-2.mmgta", two.bytes());
    report = load();
    CHECK(of(report, "a-2.mmgta").previous && price_of(catalog, "prop.a") == 100);
    CHECK(kept.size() == 2 && kept["a-2.mmgta"] == one);

    // Another package under the same name: the old one was taken away.
    write_file(dir / "a-2.mmgta", make("qa.else", "1.0.0", {"prop.else"}, 1, {{"qa.gone", ""}}).bytes());
    report = load();
    CHECK(is(report, "a-2.mmgta", State::Refused, Code::Dependency) && !catalog.find("prop.a") && !catalog.find("prop.addon"));

    // Taken away is gone, copy and all.
    fs::remove(dir / "a-2.mmgta", ec);
    report = load();
    CHECK(is(report, "addon.mmgta", State::Refused, Code::Dependency, "qa.a 1.0.0 or newer (it is not installed)"));
    CHECK(!catalog.find("prop.a") && !kept.count("a-2.mmgta") && !kept.count("a.mmgta"));

    // An add-on and its base updated together, the base damaged: both stay as they were.
    write_file(dir / "a.mmgta", one);
    load();
    write_file(dir / "a.mmgta", "nonsense");
    write_file(dir / "addon.mmgta", make("qa.addon", "2.0.0", {"prop.addon"}, 2, {{"qa.a", "2.0.0"}}).bytes());
    report = load();
    CHECK(of(report, "a.mmgta").previous && of(report, "addon.mmgta").previous && price_of(catalog, "prop.addon") == 1);

    // The copies on the disk.
    const fs::path folder = dir / ".previous";
    CHECK(package::write_kept(folder, kept) && package::read_kept(folder) == kept);
    const package::Kept fewer{{"addon.mmgta", kept["addon.mmgta"]}};
    CHECK(package::write_kept(folder, fewer) && package::read_kept(folder) == fewer);
    CHECK(package::read_kept(dir / "nowhere").empty());
}

// ---- a folder that changes ----------------------------------------------------------------

void test_watcher() {
    std::printf("reload: when to read\n");
    using Seen = std::vector<package::Seen>;
    package::Watcher w;
    const Seen one{{"a", 1, 1}}, half{{"a", 1, 1}, {"b", 5, 2}}, full{{"a", 1, 1}, {"b", 9, 3}};
    w.read(one, false);
    CHECK(!w.look(one) && !w.look(one));
    CHECK(!w.look(half) && !w.look(full));  // a copy under way
    CHECK(w.look(full));
    w.read(full, false);
    CHECK(!w.look(full));
    CHECK(!w.look(one) && !w.look(full) && !w.look(full));  // there and back: nothing to read
    // One that could not be read is tried again, but not for ever.
    w.read(full, true);
    int times = 0;
    for (int k = 0; k < 20; ++k) {
        if (!w.look(full)) continue;
        ++times;
        w.read(full, true);
    }
    CHECK(times == 5);
    CHECK(!w.look(one) && w.look(one));
}

struct Folder {
    uint64_t now = 0;
    package::Packages packages;

    static package::Setup setup(const fs::path& dir, bool live, bool updates) {
        package::Setup s;
        std::string error;
        s.base.add_premises_file(R"({"format": 1, "id": "prop.own", "name": "Own", "price": 5})", "x.json", &error);
        s.folder = dir;
        s.options = options(dir);
        s.live = live;
        s.updates = updates;
        return s;
    }
    Folder(const fs::path& dir, bool live, bool updates) : packages(setup(dir, live, updates)) {}
    /// Ten seconds of looks; the last news there was.
    std::optional<package::Packages::News> wait(bool hold = false) {
        std::optional<package::Packages::News> out;
        for (int k = 0; k < 100; ++k) {
            now += 100;
            if (auto news = packages.look(now, hold)) out = std::move(news);
        }
        return out;
    }
};

void test_live() {
    std::printf("reload: packages that come, change and go\n");
    const fs::path dir = fresh_dir("live") / "packages";  // not there at first
    Folder f(dir, true, true);
    const auto first = f.packages.load();
    CHECK(first.catalog.items.size() == 1 && first.report.packages.empty() && !f.wait());

    const std::string one = make("qa.a", "1.0.0", {"prop.a"}, 100).bytes();
    write_file(dir / "a.mmgta", one);
    auto news = f.wait();
    CHECK(news && news->changes.added == Ids{"prop.a"} && news->changes.changed.empty() && news->changes.removed.empty());
    CHECK(news && news->catalog.find("prop.own") && price_of(news->catalog, "prop.a") == 100 && news->problem.empty());
    CHECK(vmod::read_file(dir / ".previous" / "a.mmgta") == std::optional<std::string>(one));
    CHECK(!f.wait());

    // Not while a purchase is under way, and not lost either.
    write_file(dir / "a.mmgta", make("qa.a", "1.1.0", {"prop.a", "prop.a2"}, 110).bytes());
    CHECK(!f.wait(true));
    news = f.wait();
    CHECK(news && news->changes.added == Ids{"prop.a2"} && news->changes.changed == Ids{"prop.a"} &&
          price_of(news->catalog, "prop.a") == 110);

    // Damaged: everything stays, only the report tells.
    write_file(dir / "a.mmgta", "half a package");
    news = f.wait();
    CHECK(news && news->changes.none() && of(news->report, "a.mmgta").previous && price_of(news->catalog, "prop.a") == 110);
    {
        Folder later(dir, true, true);  // the next start of the game knows the copy as well
        const auto again = later.packages.load();
        CHECK(price_of(again.catalog, "prop.a") == 110 && of(again.report, "a.mmgta").previous);
    }
    write_file(dir / "a.mmgta", make("qa.a", "1.2.0", {"prop.a"}, 120).bytes());
    news = f.wait();
    CHECK(news && news->changes.removed == Ids{"prop.a2"} && news->changes.changed == Ids{"prop.a"});

    // Moved to `disabled`, and back.
    std::error_code ec;
    fs::create_directories(dir / "disabled", ec);
    fs::rename(dir / "a.mmgta", dir / "disabled" / "a.mmgta", ec);
    news = f.wait();
    CHECK(news && news->changes.removed == Ids{"prop.a"} && news->report.count(State::Disabled) == 1 &&
          !news->catalog.find("prop.a") && news->catalog.find("prop.own"));
    fs::rename(dir / "disabled" / "a.mmgta", dir / "a.mmgta", ec);
    news = f.wait();
    CHECK(news && news->changes.added == Ids{"prop.a"});

    // Held open by whoever writes it: tried again until it can be read.
    const HANDLE held = CreateFileW((dir / "b.mmgta").wstring().c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, 0, nullptr);
    CHECK(held != INVALID_HANDLE_VALUE);
    const std::string b = make("qa.b", "1.0.0", {"prop.b"}).bytes();
    DWORD written = 0;
    WriteFile(held, b.data(), static_cast<DWORD>(b.size()), &written, nullptr);
    FlushFileBuffers(held);
    int refused = 0;
    for (int k = 0; k < 70; ++k) {  // seven seconds
        f.now += 100;
        const auto n = f.packages.look(f.now, false);
        if (!n) continue;
        ++refused;
        CHECK(is(n->report, "b.mmgta", State::Refused, Code::Unreadable) && n->catalog.find("prop.a"));
    }
    CHECK(refused > 0);
    CloseHandle(held);
    news = f.wait();
    CHECK(news && news->catalog.find("prop.b"));

    // All gone.
    fs::remove(dir / "a.mmgta", ec);
    fs::remove(dir / "b.mmgta", ec);
    news = f.wait();
    CHECK(news && news->catalog.items.size() == 1 && package::read_kept(dir / ".previous").empty());
}

void test_live_switches() {
    std::printf("reload: with parts of it switched off\n");
    const fs::path dir = fresh_dir("live-off");
    const std::string one = make("qa.a", "1.0.0", {"prop.a"}, 100).bytes();
    write_file(dir / "a.mmgta", one);
    {
        Folder f(dir, false, false);  // read once, nothing kept
        CHECK(price_of(f.packages.load().catalog, "prop.a") == 100);
        write_file(dir / "a.mmgta", "nonsense");
        CHECK(!f.wait() && !fs::exists(dir / ".previous"));
        Folder later(dir, false, false);
        CHECK(!later.packages.load().catalog.find("prop.a"));
    }
    write_file(dir / "a.mmgta", one);
    {
        Folder f(dir, true, false);  // kept for as long as the game runs, not on the disk
        f.packages.load();
        write_file(dir / "a.mmgta", "nonsense");
        const auto news = f.wait();
        CHECK(news && news->changes.none() && price_of(news->catalog, "prop.a") == 100 && !fs::exists(dir / ".previous"));
        Folder later(dir, true, false);
        CHECK(!later.packages.load().catalog.find("prop.a"));
    }
}

/// What the player owns is not the packages' business.
void test_ownership() {
    std::printf("reload: the ownership record\n");
    const fs::path dir = fresh_dir("ownership");
    const fs::path file = dir / "packages" / "a.mmgta";
    write_file(file, make("qa.a", "1.0.0", {"prop.a"}, 100).bytes());
    Folder f(dir / "packages", true, true);
    shop::Shop shop;
    shop.set_catalog(f.packages.load().catalog);
    CHECK(shop.open_store(dir / "saves", "default") && shop.record_purchase("prop.a", 100) && shop.owns("prop.a"));
    const shop::Item* held = shop.catalog().find("prop.a");  // as a game thread may hold it
    const auto record = vmod::read_file(dir / "saves" / "default.json");
    CHECK(record && has(*record, "prop.a"));

    std::error_code ec;
    fs::remove(file, ec);
    auto news = f.wait();
    CHECK(news && news->changes.removed == Ids{"prop.a"});
    if (news) shop.set_catalog(std::move(news->catalog));
    CHECK(!shop.catalog().find("prop.a") && shop.owns("prop.a") && held && held->id == "prop.a" && held->price == 100);
    CHECK(vmod::read_file(dir / "saves" / "default.json") == record);

    write_file(file, make("qa.a", "1.5.0", {"prop.a"}, 999).bytes());
    news = f.wait();
    if (news) shop.set_catalog(std::move(news->catalog));
    CHECK(shop.catalog().find("prop.a") && shop.owns("prop.a"));
    CHECK(vmod::read_file(dir / "saves" / "default.json") == record);
}

}  // namespace

void test_reload_all() {
    test_switches();
    test_needs();
    test_transitions_in_packages();
    test_versions();
    test_previous();
    test_watcher();
    test_live();
    test_live_switches();
    test_ownership();
}
