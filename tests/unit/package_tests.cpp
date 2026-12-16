// Unit tests of the capability table (mods/shop/src/capabilities.h) and of the
// .vodka package the mod reads itself (mods/shop/src/package.h): the ZIP
// reader against damaged and hostile files, the manifest, and what a folder of
// packages does to the catalog. No game.
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

#include <windows.h>

#include "capabilities.h"
#include "catalog.h"
#include "package.h"
#include "vmod/json.h"
#include "vmod/util.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "package_tests.cpp: " #expr, __LINE__)

namespace fs = std::filesystem;
namespace caps = shop::caps;
namespace package = shop::package;
using package::Entry;
using package::State;

bool has(const std::string& text, const char* part) { return text.find(part) != std::string::npos; }

void test_hashes() {
    std::printf("package: hashes\n");
    CHECK(vmod::crc32("123456789") == 0xCBF43926u && vmod::crc32("") == 0);
    CHECK(vmod::sha256_hex("abc") == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    CHECK(vmod::sha256_hex("") == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    CHECK(vmod::sha256_hex(std::string(1000000, 'a')) ==
          "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
}

void test_capabilities() {
    std::printf("package: capability table\n");
    const caps::Table& table = caps::built_in();
    CHECK(table.list.size() > 20 && !table.runtime.empty() && table.builds.size() == 1);
    CHECK(table.runtime == VMOD_VERSION);  // the table describes this version
    CHECK(table.usable("estate.listing") && table.usable("world.props") && table.usable("estate.purchase"));
    CHECK(!table.usable("door.access") && !table.usable("world.custom_models") && !table.usable("vehicle.customize"));
    CHECK(!table.usable("no.such.thing") && has(table.why_not("no.such.thing"), "not known to this version"));
    CHECK(table.why_not("estate.listing").empty());
    const std::string why = table.why_not("world.custom_models");
    CHECK(has(why, "blocked") && has(why, "world.custom_models"));
    for (const caps::Capability& c : table.list) {
        // Every entry says what it is and where it stands; one that is called
        // verified or experimental names its evidence.
        CHECK(!c.id.empty() && !c.title.empty() && !c.area.empty());
        if (c.status == caps::Status::Verified || c.status == caps::Status::Experimental) CHECK(!c.evidence.empty());
        if (c.status == caps::Status::Blocked || c.status == caps::Status::Unsupported) CHECK(!c.note.empty());
    }

    caps::Table copy = table;
    copy.turn_off("estate.", "not in this run");
    CHECK(!copy.usable("estate.listing") && !copy.usable("estate.purchase") && copy.usable("world.props"));
    CHECK(has(copy.why_not("estate.listing"), "not in this run"));
    copy.set("door.access", caps::Status::Experimental, "tried");
    CHECK(copy.usable("door.access"));
    copy.turn_off("", "another build");
    for (const caps::Capability& c : copy.list) CHECK(!c.usable());

    // The report the editor reads.
    const auto parsed = vmod::json::parse(caps::report_text(table, "b99f876b74d4a77f", "2026-12-14T10:00:00"));
    CHECK(parsed.ok() && parsed.value["game_build"].as_str() == "b99f876b74d4a77f");
    CHECK(parsed.value["capabilities"].a.size() == table.list.size());
    CHECK(parsed.value["capabilities"].a[0]["status"].as_str() == caps::name(table.list[0].status));

    caps::Table t;
    std::string error;
    CHECK(!caps::parse("{", &t, &error) && !error.empty());
    CHECK(!caps::parse(R"({"format": 2, "capabilities": []})", &t, &error));
    CHECK(!caps::parse(R"({"format": 1, "capabilities": []})", &t, &error));
    CHECK(!caps::parse(R"({"format": 1, "capabilities": [{"id": "a", "status": "perfect"}]})", &t, &error) &&
          has(error, "perfect"));
    CHECK(!caps::parse(
        R"({"format": 1, "capabilities": [{"id": "a", "status": "unknown"}, {"id": "a", "status": "unknown"}]})", &t,
        &error));
    CHECK(caps::parse(R"({"format": 1, "runtime": "9.9.9", "capabilities": [{"id": "a", "status": "verified"}]})", &t,
                      &error));
    CHECK(t.usable("a") && t.runtime == "9.9.9" && t.list[0].title == "a");
    caps::Status s;
    CHECK(caps::parse_status("blocked", &s) && s == caps::Status::Blocked && !caps::parse_status("Blocked", &s));
}

void test_paths_and_versions() {
    std::printf("package: paths and versions\n");
    for (const char* good :
         {"manifest.json", "commerce/properties.json", "photography/prop.yard-1_a.png", "a/b/c/d.e"}) {
        CHECK(package::safe_path(good));
    }
    for (const char* bad : {"", "/a", "a/", "a//b", "..", "../a", "a/../b", "a/./b", "a\\b", "C:/a", "c:a", "a b",
                            "a/b.", "a/...", "a?b", "a*b", "\xC3\xA1.json", "a\n"}) {
        CHECK(!package::safe_path(bad));
    }
    CHECK(!package::safe_path(std::string(201, 'a')));
    CHECK(package::compare_versions("0.2.0", "0.2.0") == 0 && package::compare_versions("0.2", "0.2.0") == 0);
    CHECK(package::compare_versions("0.2.0", "0.10.0") < 0 && package::compare_versions("1.0.0", "0.99.99") > 0);
    CHECK(package::compare_versions("0.2.1", "0.2.0") > 0 && package::compare_versions("", "0.0.1") < 0);
}

void test_zip() {
    std::printf("package: the ZIP reader\n");
    const std::vector<Entry> in = {{"manifest.json", "{}"},
                                   {"a/b.txt", "hello"},
                                   {"empty.bin", ""},
                                   {"photography/x.png", std::string("\x89PNG\r\n\x1a\n\0\1\2", 11)}};
    const std::string zip = package::write_zip(in);
    std::vector<Entry> out;
    std::string error;
    CHECK(package::read_zip(zip, &out, &error) && out.size() == in.size());
    for (size_t k = 0; k < out.size() && k < in.size(); ++k)
        CHECK(out[k].path == in[k].path && out[k].data == in[k].data);
    CHECK(package::read_zip(package::write_zip({}), &out, &error) && out.empty());

    CHECK(!package::read_zip("", &out, &error) && !package::read_zip("this is not a zip archive at all", &out, &error));
    // Every way of cutting the file short is an error, never a crash.
    for (size_t cut = 0; cut < zip.size(); cut += 7)
        CHECK(!package::read_zip(std::string_view(zip).substr(0, cut), &out, &error));
    // One changed byte of the content is seen.
    std::string damaged = zip;
    damaged[zip.find("hello")] = 'j';
    CHECK(!package::read_zip(damaged, &out, &error) && has(error, "damaged"));
    // Every single changed byte anywhere either fails or leaves the content as it was packed.
    for (size_t at = 0; at < zip.size(); ++at) {
        std::string flipped = zip;
        flipped[at] = static_cast<char>(flipped[at] ^ 0x41);
        std::vector<Entry> got;
        if (package::read_zip(flipped, &got, &error)) {
            for (const Entry& e : got) CHECK(package::safe_path(e.path) && e.data.size() <= 11);
        }
    }
    CHECK(!package::read_zip(package::write_zip({{"../evil.txt", "x"}}), &out, &error) && has(error, "unsafe"));
    CHECK(!package::read_zip(package::write_zip({{"C:/evil.txt", "x"}}), &out, &error));
    CHECK(!package::read_zip(package::write_zip({{"a.txt", "x"}, {"A.TXT", "y"}}), &out, &error) &&
          has(error, "twice"));
    // A compressed entry (method 8) is refused: the method is at +8 of the local
    // header and +10 of the directory entry.
    std::string deflated = package::write_zip({{"a.txt", "x"}});
    deflated[deflated.find("PK\x01\x02") + 10] = 8;
    CHECK(!package::read_zip(deflated, &out, &error) && has(error, "compressed"));
    std::string encrypted = package::write_zip({{"a.txt", "x"}});
    encrypted[encrypted.find("PK\x01\x02") + 8] = 1;
    CHECK(!package::read_zip(encrypted, &out, &error) && has(error, "encrypted"));
    std::vector<Entry> many;
    for (size_t n = 0; n <= package::kMaxEntries; ++n) many.push_back({"f" + std::to_string(n), ""});
    CHECK(!package::read_zip(package::write_zip(many), &out, &error) && has(error, "more than"));
}

// ---- whole packages -------------------------------------------------------------

std::string property(const std::string& id, const std::string& more = {}) {
    return "{\"format\": 1, \"id\": \"" + id + "\", \"name\": \"Name of " + id +
           "\", \"kind\": \"workshop\", \"for_sale\": true, \"price\": 4500, \"place\": \"Bayside\", "
           "\"position\": [-461.0, 1223.5, 3.1], \"heading\": 0, "
           "\"props\": [{\"model\": \"prop_am_workbench_metal_01a\", \"offset\": [0.7, 6.5, -1.1], \"heading\": 90}]" +
           more + "}";
}

std::string properties(const std::vector<std::string>& list) {
    std::string out = "{\"properties\": [";
    for (size_t k = 0; k < list.size(); ++k) out += (k ? ", " : "") + list[k];
    return out + "]}";
}

package::Manifest manifest(const std::string& id, const std::string& version = "1.0.0") {
    package::Manifest m;
    m.id = id;
    m.name = "Package " + id;
    m.version = version;
    m.creator = "QA";
    m.runtime = "0.2.0";
    m.game_builds = {"b99f876b74d4a77f"};
    m.requires_caps = {"estate.listing"};
    m.optional_caps = {"world.props"};
    return m;
}

const std::string kPng = std::string("\x89PNG\r\n\x1a\n", 8) + "not really a picture";

void write_file(const fs::path& path, const std::string& bytes) {
    std::error_code ec;
    fs::create_directories(path.parent_path(), ec);
    std::ofstream out(path, std::ios::binary);
    out.write(bytes.data(), static_cast<std::streamsize>(bytes.size()));
}

fs::path fresh_dir(const char* name) {
    const fs::path dir =
        fs::temp_directory_path() / ("vmod-unit-" + std::to_string(GetCurrentProcessId())) / "packages" / name;
    std::error_code ec;
    fs::remove_all(dir, ec);
    fs::create_directories(dir, ec);
    return dir;
}

package::Options options(const fs::path& dir) {
    package::Options o;
    o.runtime_version = "0.2.0";
    o.game_build = "b99f876b74d4a77f";
    o.cache = dir / ".cache";
    return o;
}

const package::Result* result_of(const package::Report& report, const char* file) {
    for (const package::Result& r : report.packages) {
        if (r.file == file) return &r;
    }
    return nullptr;
}

void test_open() {
    std::printf("package: opening one\n");
    const std::vector<Entry> content = {{"commerce/properties.json", properties({property("prop.a")})}};
    const std::string bytes = package::build(manifest("qa.one"), content);
    package::Package pkg;
    std::string error;
    CHECK(package::open(bytes, &pkg, &error));
    CHECK(pkg.manifest.id == "qa.one" && pkg.manifest.schema == 2 && pkg.manifest.creator == "QA" &&
          pkg.entries.size() == 1);
    CHECK(pkg.manifest.files.size() == 1 && pkg.manifest.files[0].sha256 == vmod::sha256_hex(content[0].data));
    CHECK(pkg.find("commerce/properties.json") && !pkg.find("manifest.json") && !pkg.find("nothing"));
    // The same content gives the same bytes: a package can be compared by its file.
    CHECK(bytes == package::build(manifest("qa.one"), content));

    // No manifest; the manifest of another schema.
    CHECK(!package::open(package::write_zip(content), &pkg, &error) && has(error, "no manifest.json"));
    package::Manifest old = manifest("qa.one");
    old.schema = 1;
    CHECK(!package::open(package::write_zip({{"manifest.json", package::manifest_text(old)}}), &pkg, &error) &&
          has(error, "schema"));

    // Content swapped after the package was made: the ZIP is consistent, the hash is not.
    package::Manifest m = manifest("qa.one");
    m.schema = 2;
    m.files = {{"commerce/properties.json", content[0].data.size(), vmod::sha256_hex(content[0].data)}};
    std::string other = content[0].data;
    other[other.find("4500")] = '1';
    CHECK(!package::open(
              package::write_zip({{"manifest.json", package::manifest_text(m)}, {"commerce/properties.json", other}}),
              &pkg, &error) &&
          has(error, "changed after"));
    // An entry the manifest does not list, and one it lists that is not there.
    CHECK(!package::open(
        package::write_zip({{"manifest.json", package::manifest_text(m)}, content[0], {"extra.txt", "x"}}), &pkg,
        &error));
    CHECK(!package::open(package::write_zip({{"manifest.json", package::manifest_text(m)}}), &pkg, &error));

    package::Manifest bad;
    CHECK(!package::parse_manifest("[]", &bad, &error));
    CHECK(!package::parse_manifest(R"({"schema": 2, "id": "..", "version": "1", "creator": "x", "files": []})", &bad,
                                   &error));
    CHECK(!package::parse_manifest(R"({"schema": 2, "id": "a", "version": "1", "creator": "", "files": []})", &bad,
                                   &error));
    CHECK(!package::parse_manifest(R"({"schema": 2, "id": "a", "version": "1", "creator": "x"})", &bad, &error));
    CHECK(!package::parse_manifest(
        R"({"schema": 2, "id": "a", "version": "1", "creator": "x", "files": [{"path": "../x", "size": 1, "sha256": ""}]})",
        &bad, &error));
    CHECK(package::parse_manifest(R"({"schema": 2, "id": "a", "version": "1", "creator": "x", "files": []})", &bad,
                                  &error) &&
          bad.name == "a");

    // What MapMaster Studio adds to a whole package does not get in the way.
    CHECK(package::parse_manifest(
        R"({"schema": 2, "format": "mmgta", "id": "a", "version": "1", "creator": "x", "files": []})", &bad, &error));
    // A change to another package is not one of its own.
    CHECK(
        !package::parse_manifest(
            R"({"schema": 2, "format": "mmgta", "id": "a", "version": "2", "creator": "x", "base": {"id": "a", "version": "1"}, "files": []})",
            &bad, &error) &&
        has(error, "only a change to a 1") && has(error, "MapMaster Studio"));
    CHECK(!package::parse_manifest(
              R"({"schema": 2, "id": "a", "version": "2", "creator": "x", "base": "a", "files": []})", &bad, &error) &&
          has(error, "another package"));
}

/// A package may be called .mmgta or .vodka; inside they are the same.
void test_names() {
    std::printf("package: both file names\n");
    CHECK(package::is_package_name("a.mmgta") && package::is_package_name("A.MMGTA") &&
          package::is_package_name("a.b.vodka"));
    CHECK(!package::is_package_name("a.zip") && !package::is_package_name("mmgta") &&
          !package::is_package_name("a.mmgta.bak"));
    const fs::path dir = fresh_dir("names");
    const auto one = [](const char* id, const char* property_id) {
        return package::build(manifest(id), {{"commerce/properties.json", properties({property(property_id)})}});
    };
    write_file(dir / "new.mmgta", one("qa.new", "prop.new"));
    write_file(dir / "old.vodka", one("qa.old", "prop.old"));
    // The same package under both names, as after an update from an older editor: one is enough.
    write_file(dir / "old.mmgta", one("qa.old", "prop.old"));
    write_file(dir / "disabled" / "off.mmgta", one("qa.off", "prop.off"));
    shop::Catalog catalog;
    const package::Report report = package::add_folder(catalog, dir, options(dir));
    CHECK(report.packages.size() == 4);
    CHECK(report.count(State::Active) == 2 && report.count(State::Refused) == 1 && report.count(State::Disabled) == 1);
    CHECK(catalog.find("prop.new") && catalog.find("prop.old") && !catalog.find("prop.off") &&
          catalog.items.size() == 2);
    const package::Result* twice = result_of(report, "old.vodka");
    CHECK(twice && twice->state == State::Refused && has(twice->reason, "same package as old.mmgta"));
}

void test_folder() {
    std::printf("package: a folder of packages\n");
    const fs::path dir = fresh_dir("folder");

    // One with two properties, a picture and door plans.
    {
        package::Manifest m = manifest("qa.yards");
        m.optional_caps.push_back("door.access");
        write_file(dir / "b-yards.vodka",
                   package::build(m, {{"commerce/properties.json",
                                       properties({property("prop.yard", ", \"picture\": \"photography/yard.png\""),
                                                   property("prop.loft")})},
                                      {"photography/yard.png", kPng},
                                      {"doors/definitions.json", "{\"doors\": [{\"id\": \"d1\"}]}"},
                                      {"notes/readme.txt", "hello"}}));
    }
    // The same package under another name.
    fs::copy_file(dir / "b-yards.vodka", dir / "c-yards-copy.vodka");
    // One that takes an id of the first, after a property of its own that is fine.
    write_file(dir / "d-clash.vodka",
               package::build(manifest("qa.clash"), {{"commerce/properties.json",
                                                      properties({property("prop.fresh"), property("prop.loft")})}}));
    // One that cannot work without unlocking doors.
    {
        package::Manifest m = manifest("qa.doors");
        m.requires_caps.push_back("door.access");
        write_file(dir / "e-doors.vodka",
                   package::build(m, {{"commerce/properties.json", properties({property("prop.door")})}}));
    }
    // One for a newer mod, one for another game.
    {
        package::Manifest m = manifest("qa.future");
        m.runtime = "9.0.0";
        write_file(dir / "f-future.vodka", package::build(m, {}));
        m = manifest("qa.other-game");
        m.game_builds = {"0000000000000000"};
        write_file(dir / "g-other.vodka", package::build(m, {}));
    }
    // One that needs another, which comes later by name; and one whose need is not there.
    {
        package::Manifest m = manifest("qa.addon");
        m.dependencies = {{"qa.yards", "1.0.0"}};
        write_file(dir / "a-addon.vodka",
                   package::build(m, {{"commerce/properties.json", properties({property("prop.addon")})}}));
        m = manifest("qa.orphan");
        m.dependencies = {{"qa.missing", ""}, {"qa.yards", "2.0.0"}};
        write_file(dir / "h-orphan.vodka", package::build(m, {}));
    }
    // Two that say they do not go together.
    {
        package::Manifest m = manifest("qa.rival");
        m.conflicts = {"qa.yards"};
        write_file(dir / "i-rival.vodka",
                   package::build(m, {{"commerce/properties.json", properties({property("prop.rival")})}}));
    }
    // Not a package at all, a picture that is not one, a property from far away.
    write_file(dir / "j-garbage.vodka", "PK this is not a package");
    write_file(dir / "k-picture.vodka",
               package::build(manifest("qa.picture"),
                              {{"commerce/properties.json",
                                properties({property("prop.pic", ", \"picture\": \"photography/p.png\"")})},
                               {"photography/p.png", "GIF89a"}}));
    write_file(
        dir / "l-far.vodka",
        package::build(manifest("qa.far"),
                       {{"commerce/properties.json",
                         "{\"properties\": [{\"format\": 1, \"id\": \"prop.far\", \"name\": \"Far\", \"price\": 1, "
                         "\"position\": [1e300, 0, 0]}]}"}}));
    write_file(dir / "m-path.vodka",
               package::build(manifest("qa.path"),
                              {{"commerce/properties.json",
                                properties({property("prop.path", ", \"picture\": \"commerce/properties.json\"")})}}));
    // Switched off, and something that is no package.
    write_file(dir / "disabled" / "z-off.vodka", package::build(manifest("qa.off", "3.1.0"), {}));
    write_file(dir / "readme.txt", "not looked at");

    shop::Catalog catalog;
    const package::Report report = package::add_folder(catalog, dir, options(dir));
    CHECK(report.packages.size() == 14);
    CHECK(report.count(State::Active) == 2 && report.count(State::Disabled) == 1 && report.count(State::Refused) == 11);

    const package::Result* yards = result_of(report, "b-yards.vodka");
    CHECK(yards && yards->state == State::Active && yards->id == "qa.yards" && yards->creator == "QA");
    CHECK(yards && yards->properties.size() == 2 && yards->properties[0] == "prop.yard");
    bool doors_said = false, unknown_said = false;
    if (yards) {
        for (const std::string& note : yards->notes) {
            doors_said = doors_said ||
                         (has(note, "doors/definitions.json") && has(note, "not applied") && has(note, "door.access"));
            unknown_said = unknown_said || has(note, "notes/readme.txt");
        }
    }
    CHECK(doors_said && unknown_said);
    const shop::Item* yard = catalog.find("prop.yard");
    CHECK(yard && yard->price == 4500 && yard->for_sale && yard->props.size() == 1 && yard->props[0].heading == 90.0f);
    CHECK(yard && fs::path(vmod::widen(yard->picture)) == dir / ".cache" / "qa.yards" / "yard.png");
    CHECK(vmod::read_file(dir / ".cache" / "qa.yards" / "yard.png") == std::optional<std::string>(kPng));
    CHECK(catalog.find("prop.loft") && catalog.find("prop.loft")->picture.empty());

    const package::Result* copy = result_of(report, "c-yards-copy.vodka");
    CHECK(copy && copy->state == State::Refused && has(copy->reason, "same package as b-yards.vodka"));
    const package::Result* clash = result_of(report, "d-clash.vodka");
    CHECK(clash && clash->state == State::Refused && has(clash->reason, "prop.loft") && clash->properties.empty());
    CHECK(!catalog.find("prop.fresh"));  // taken whole or not at all
    const package::Result* doors = result_of(report, "e-doors.vodka");
    CHECK(doors && doors->state == State::Refused && has(doors->reason, "door.access") && !catalog.find("prop.door"));
    const package::Result* future = result_of(report, "f-future.vodka");
    CHECK(future && future->state == State::Refused && has(future->reason, "9.0.0"));
    const package::Result* other = result_of(report, "g-other.vodka");
    CHECK(other && other->state == State::Refused && has(other->reason, "0000000000000000"));
    const package::Result* addon = result_of(report, "a-addon.vodka");
    CHECK(addon && addon->state == State::Active && catalog.find("prop.addon"));
    const package::Result* orphan = result_of(report, "h-orphan.vodka");
    CHECK(orphan && orphan->state == State::Refused && has(orphan->reason, "qa.missing") &&
          has(orphan->reason, "qa.yards 2.0.0"));
    const package::Result* rival = result_of(report, "i-rival.vodka");
    CHECK(rival && rival->state == State::Refused && has(rival->reason, "cannot be used together") &&
          !catalog.find("prop.rival"));
    const package::Result* garbage = result_of(report, "j-garbage.vodka");
    CHECK(garbage && garbage->state == State::Refused && garbage->id.empty() && !garbage->reason.empty());
    const package::Result* picture = result_of(report, "k-picture.vodka");
    CHECK(picture && picture->state == State::Refused && has(picture->reason, "not a PNG"));
    const package::Result* distant = result_of(report, "l-far.vodka");
    CHECK(distant && distant->state == State::Refused && has(distant->reason, "position"));
    const package::Result* path = result_of(report, "m-path.vodka");
    CHECK(path && path->state == State::Refused && has(path->reason, "photography/"));
    const package::Result* off = result_of(report, "disabled/z-off.vodka");
    CHECK(off && off->state == State::Disabled && off->id == "qa.off" && off->version == "3.1.0");
    CHECK(catalog.items.size() == 3);

    // The same folder read a second time into the same catalog adds nothing:
    // no listing is ever there twice.
    const package::Report again = package::add_folder(catalog, dir, options(dir));
    const package::Result* twice = result_of(again, "b-yards.vodka");
    CHECK(twice && twice->state == State::Refused && has(twice->reason, "taken"));
    size_t yards_listed = 0;
    for (const shop::Item& item : catalog.items) yards_listed += item.id == "prop.yard" ? 1 : 0;
    CHECK(yards_listed == 1);

    // What the editor and a person read afterwards.
    const auto parsed = vmod::json::parse(package::state_text(report, "2026-12-14T10:00:00"));
    CHECK(parsed.ok() && parsed.value["packages"].a.size() == 14);
    bool found = false;
    for (const vmod::json::Value& p : parsed.value["packages"].a) {
        if (p["file"].as_str() != "b-yards.vodka") continue;
        found = p["state"].as_str() == "active" && p["properties"].a.size() == 2 && !p["notes"].a.empty();
    }
    CHECK(found);

    // Taking a package away is deleting its file: at the next start its
    // listings are gone, and what stood behind it gets its turn.
    std::error_code ec;
    fs::remove(dir / "b-yards.vodka", ec);
    fs::remove(dir / "c-yards-copy.vodka", ec);
    shop::Catalog next;
    const package::Report after = package::add_folder(next, dir, options(dir));
    CHECK(!next.find("prop.yard") && next.find("prop.fresh") && next.find("prop.loft") && next.find("prop.rival"));
    const package::Result* addon_after = result_of(after, "a-addon.vodka");
    CHECK(addon_after && addon_after->state == State::Refused && has(addon_after->reason, "qa.yards") &&
          !next.find("prop.addon"));
    const package::Result* clash_after = result_of(after, "d-clash.vodka");
    CHECK(clash_after && clash_after->state == State::Active && clash_after->properties.size() == 2);

    // A missing folder holds none.
    shop::Catalog empty;
    CHECK(package::add_folder(empty, dir / "nowhere", options(dir)).packages.empty() && empty.items.empty());
    fs::remove_all(dir, ec);
}

void test_capability_gate() {
    std::printf("package: what the mod cannot do in this run\n");
    const fs::path dir = fresh_dir("gate");
    write_file(dir / "yard.vodka", package::build(manifest("qa.yard"),
                                                  {{"commerce/properties.json", properties({property("prop.yard")})}}));
    // The objects cannot be placed: the listing is taken, its objects are left out and that is said.
    caps::Table table = caps::built_in();
    table.turn_off("world.props", "not in this run");
    package::Options o = options(dir);
    o.capabilities = &table;
    shop::Catalog catalog;
    package::Report report = package::add_folder(catalog, dir, o);
    CHECK(report.count(State::Active) == 1 && catalog.find("prop.yard") && catalog.find("prop.yard")->props.empty());
    CHECK(report.packages[0].notes.size() == 1 && has(report.packages[0].notes[0], "not placed") &&
          has(report.packages[0].notes[0], "not in this run"));
    // The listing cannot be shown: the package is refused and says which capability is the reason.
    table.turn_off("estate.", "no Real Estate app");
    shop::Catalog none;
    report = package::add_folder(none, dir, o);
    CHECK(report.count(State::Refused) == 1 && none.items.empty() && has(report.packages[0].reason, "estate.listing") &&
          has(report.packages[0].reason, "no Real Estate app"));
    std::error_code ec;
    fs::remove_all(dir, ec);
}

}  // namespace

void test_package_all() {
    test_hashes();
    test_capabilities();
    test_paths_and_versions();
    test_zip();
    test_open();
    test_names();
    test_folder();
    test_capability_gate();
}
