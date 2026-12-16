// Offline contracts between the editor and the mod, run by tools/test-property.ps1.
//
//   property_contract <premises folder>
//       the editor's Workshop yard template, as the mod reads a premises file
//   property_contract --packages <packages folder>
//       a package the editor exported and installed, as the mod's own loader
//       takes it at the start of the game
//   property_contract --mod-folder <folder of the mod>
//       what the mod does with everything in that folder's packages, as it
//       writes it into packages-state.json: the editor's package manager has to
//       say the same (editor/src/installed_tests.rs)
//   property_contract --write <file.vodka>
//       a package written by the mod's code, for the editor to read back
//   property_contract --session <new folder>
//       the packages of docs/IN_GAME_TEST_PLAN.md, each read back first and
//       checked for what the plan expects of it
#include <algorithm>
#include <filesystem>
#include <iostream>
#include <optional>
#include <string>
#include <vector>

#include "capabilities.h"
#include "catalog.h"
#include "features.h"
#include "package.h"
#include "vmod/json.h"
#include "vmod/native.h"
#include "vmod/util.h"

namespace {

/// The entrance tools/test-property.ps1 writes into the creator's file: the
/// editor and the mod must read the same out of it.
bool way_in_is_right(const shop::Item& item) {
    if (item.transitions.size() != 1) return false;
    const transition::Spec& t = item.transitions.front();
    return t.id == "front" && t.label == "Front door" && t.access == transition::Access::Everyone &&
           t.entrance == transition::Vec{4, 0, 0.5f} && t.entrance_heading == 90 && t.entrance_radius == 1.5f &&
           t.inside == transition::Vec{0, 0, 20} && t.inside_heading == 180 && t.exit == transition::Vec{0, -3, 20} &&
           t.exit_radius == 1;
}

/// The door tools/test-property.ps1 makes of the tyre shelf.
bool door_is_right(const shop::PropSpec& prop) {
    leaf::Spec s;
    s.hinge = {-0.5f, 0.1f};
    s.edge = {0.5f, 0.1f};
    s.angle = -80;
    s.radius = 2.5f;
    s.both = true;
    return prop.swing == s;
}

bool workshop_is_right(const shop::Catalog& catalog) {
    const auto* item = catalog.find("prop.workshop_yard");
    return item && item->price == 4500 && item->props.size() == 11 && item->position[0] == -461 &&
           item->props.front().model == "prop_am_shelf_tyres_01a" && door_is_right(item->props.front()) &&
           shop::listed(*item, false) && way_in_is_right(*item) && catalog.apps.at(item->app).item_count() == 1;
}

int premises(const char* folder) {
    shop::Catalog catalog;
    const auto report = catalog.add_premises_folder(folder);
    for (const auto& w : report.warnings) std::cerr << w << '\n';
    if (report.loaded != 1 || report.skipped() || !workshop_is_right(catalog)) return 1;
    const auto again = catalog.add_premises_folder(folder);
    if (again.skipped() != 1 || catalog.items.size() != 1) return 1;
    std::cout << "Workshop listing, price, position, props and duplicate rejection passed.\n";
    return 0;
}

shop::package::Options options(const shop::caps::Table& table, const std::filesystem::path& folder) {
    shop::package::Options o;
    o.runtime_version = VMOD_VERSION;
    o.game_build = vmod::native::kBuild;
    o.capabilities = &table;
    o.cache = folder / ".cache";
    return o;
}

int fail(const char* what) {
    std::cerr << "FAILED: " << what << '\n';
    return 1;
}

int packages(const char* folder_text) {
    const std::filesystem::path folder = folder_text;
    const shop::caps::Table table = shop::caps::built_in();
    shop::Catalog catalog;
    const auto report = shop::package::add_folder(catalog, folder, options(table, folder));
    for (const auto& p : report.packages) {
        std::cout << p.file << ": " << shop::package::name(p.state) << ' ' << p.id << ' ' << p.version << " by "
                  << p.creator;
        if (!p.reason.empty()) std::cout << " - " << p.reason;
        std::cout << '\n';
        for (const auto& n : p.notes) std::cout << "  note: " << n << '\n';
    }
    if (report.packages.size() != 1) return fail("exactly one package file was expected");
    const auto& p = report.packages.front();
    if (p.state != shop::package::State::Active) return fail("the editor's package was not taken");
    if (p.id != "qa.workshop_yard" || p.creator != "QA" || p.version != "1.0.0") return fail("manifest fields");
    if (p.properties != std::vector<std::string>{"prop.workshop_yard"}) return fail("the property list");
    if (!workshop_is_right(catalog)) return fail("the property as the mod sees it");

    // The picture was unpacked where the listing can load it from, as a 512 x 512 PNG.
    const auto* item = catalog.find("prop.workshop_yard");
    const std::filesystem::path picture = vmod::widen(item->picture);
    const auto read = item->picture.empty() ? std::nullopt : vmod::read_file(picture);
    if (!read) return fail("the picture was not unpacked");
    const std::string& png = *read;
    const auto be32 = [&](size_t at) {
        return (uint32_t(uint8_t(png[at])) << 24) | (uint32_t(uint8_t(png[at + 1])) << 16) |
               (uint32_t(uint8_t(png[at + 2])) << 8) | uint32_t(uint8_t(png[at + 3]));
    };
    if (png.size() < 24 || png.compare(0, 8, "\x89PNG\r\n\x1a\n") != 0 || be32(16) != 512 || be32(20) != 512)
        return fail("the picture is not a 512 x 512 PNG");
    if (picture.wstring().find(options(table, folder).cache.wstring()) != 0)
        return fail("the picture lies outside the cache");

    // The door plan travelled, and the mod says that it does nothing with it.
    const bool said = std::any_of(p.notes.begin(), p.notes.end(),
                                  [](const std::string& n) { return n.find("door") != std::string::npos; });
    if (!said) return fail("no note about the door plan that is not applied");

    // Transitions switched off: the rest is taken, and it is said what is left out.
    shop::caps::Table standing = table;
    standing.turn_off("interior.transition", "switched off for the test");
    shop::Catalog still;
    const auto rest = shop::package::add_folder(still, folder, options(standing, folder));
    const auto* plain = still.find("prop.workshop_yard");
    if (rest.count(shop::package::State::Active) != 1 || !plain || !plain->transitions.empty())
        return fail("the transition switch");
    if (std::none_of(rest.packages.front().notes.begin(), rest.packages.front().notes.end(),
                     [](const std::string& n) { return n.find("interiors/transitions.json") != std::string::npos; }))
        return fail("no note about the transition that is not applied");

    // The same folder read again into the same catalog: the id is taken, nothing doubles.
    const auto again = shop::package::add_folder(catalog, folder, options(table, folder));
    if (again.count(shop::package::State::Active) != 0 || catalog.items.size() != 1)
        return fail("a second read doubled the listing");

    // A capability the package requires is switched off for this run: refused whole.
    shop::caps::Table without = table;
    without.turn_off("world.props", "switched off for the test");
    shop::Catalog empty;
    const auto refused = shop::package::add_folder(empty, folder, options(without, folder));
    if (refused.count(shop::package::State::Refused) != 1 || !empty.items.empty())
        return fail("a missing capability did not refuse the package");

    std::cout
        << "The editor's package was taken by the mod's loader: listing, price, props, picture, transition, door\n"
           "note, duplicate rejection and the capability gates passed.\n";
    return 0;
}

int mod_folder(const char* folder_text) {
    const std::filesystem::path folder = folder_text;
    // As the mod starts: the catalog, the premises, then the packages.
    vmod::json::Value doc;
    if (const auto text = vmod::read_file(folder / "catalog.json")) {
        const auto parsed = vmod::json::parse(*text);
        if (!parsed.ok()) return fail(("catalog.json: " + parsed.error).c_str());
        doc = parsed.value;
    }
    shop::Catalog catalog = shop::Catalog::parse(doc);
    catalog.add_premises_folder(folder / "premises");
    const shop::caps::Table table = shop::caps::built_in();
    vmod::json::Value settings;
    if (const auto text = vmod::read_file(folder / "shop.json")) settings = vmod::json::parse(*text).value;
    auto how = options(table, folder / "packages");
    how.newest = shop::features::read(settings).updates;
    auto kept = shop::package::read_kept(folder / "packages" / ".previous");
    const auto report = shop::package::add_folder(catalog, folder / "packages", how, how.newest ? &kept : nullptr);
    std::cout << shop::package::state_text(report, "in a test");
    return 0;
}

int write(const char* file) {
    shop::package::Manifest m;
    m.schema = shop::package::kSchema;
    m.id = "mod.written";
    m.name = "Written by the mod's code";
    m.version = "3.1.0";
    m.creator = "Contract";
    m.runtime = VMOD_VERSION;
    m.game_builds = {vmod::native::kBuild};
    m.requires_caps = {"estate.listing"};
    const std::string property =
        R"({"properties":[{"format":1,"id":"prop.from_mod","name":"From the mod","kind":"garage","for_sale":true,)"
        R"("price":1200,"place":"Test","picture":"","description":"","position":[10,20,3],"heading":90,"props":[]}]})";
    m.optional_caps = {"interior.transition"};
    const std::string way =
        R"({"transitions":[{"property":"prop.from_mod","id":"side","entrance":{"offset":[2,0,0]},"inside":{"offset":[0,0,30]}}]})";
    const std::string bytes =
        shop::package::build(m, {{"commerce/properties.json", property}, {"interiors/transitions.json", way}});
    if (!vmod::write_file_atomic(file, bytes)) return fail("could not write the file");
    std::cout << "Wrote " << file << " (" << bytes.size() << " bytes)\n";
    return 0;
}

/// One package of the session in the game. Its places are two the player and
/// objects were seen to stand at (catalog.json, the yard and the pool), and its
/// models are ones that were seen too: what the session looks at is the mod.
std::string session_package(const char* id, const char* version, int props,
                            std::vector<shop::package::Dependency> needs = {},
                            std::vector<std::string> conflicts = {}) {
    shop::package::Manifest m;
    m.schema = shop::package::kSchema;
    m.id = id;
    m.name = std::string("Session test ") + id;
    m.version = version;
    m.creator = "Session test";
    m.runtime = VMOD_VERSION;
    m.game_builds = {vmod::native::kBuild};
    m.requires_caps = {"estate.listing"};
    m.optional_caps = {"world.props", "world.prop_streaming", "interior.transition"};
    m.dependencies = std::move(needs);
    m.conflicts = std::move(conflicts);
    static const char* const kProps[] = {
        R"({"model":"prop_am_shelf_tyres_01a","offset":[-1.5,6.5,-1.0],"heading":0})",
        R"({"model":"prop_am_barrel_metal_01a","offset":[2.7,3.1,-1.2],"heading":0})",
        R"({"model":"prop_am_roadcone_01a","offset":[-1.8,1.1,-1.0],"heading":0})",
        R"({"model":"prop_am_worklight_01a","offset":[0.6,4.8,-1.1],"heading":0})",
    };
    std::string list;
    for (int i = 0; i < props; ++i) list += (i ? "," : "") + std::string(kProps[i]);
    const std::string property = "prop." + std::string(id);
    const std::string text =
        R"({"properties":[{"format":1,"id":")" + property + R"(","name":"Session )" + version +
        R"(","kind":"garage","for_sale":true,"price":100,"place":"Bayside","picture":"","description":"",)"
        R"("position":[-461,1223.5,3.1],"heading":0,"props":[)" +
        list + "]}]}";
    const std::string way =
        R"({"transitions":[{"property":")" + property +
        R"(","id":"terrace","label":"To the terrace","access":"owner","entrance":{"offset":[-0.5,2,0],"heading":180},)"
        R"("inside":{"offset":[0.8,15.5,0.6],"heading":0}}]})";
    return shop::package::build(m, {{"commerce/properties.json", text}, {"interiors/transitions.json", way}});
}

int session(const char* folder_text) {
    namespace package = shop::package;
    const std::filesystem::path folder = folder_text;
    std::error_code ec;
    if (std::filesystem::exists(folder, ec)) return fail("the folder is there already");
    const std::string first = session_package("session.yard", "1.0.0", 3);
    const std::string second = session_package("session.yard", "1.1.0", 4);
    std::string damaged = second;
    const size_t at = damaged.find("prop_am_barrel");
    if (at == std::string::npos) return fail("nothing to damage");
    damaged[at] = 'q';
    struct File {
        const char* name;
        std::string bytes;
        package::State state;  // with all of them in the folder
        package::Code code;
        std::vector<std::string> with;
    };
    const std::vector<File> files = {
        {"yard-1.0.0.mmgta", first, package::State::Refused, package::Code::OlderVersion, {"session.yard"}},
        {"yard-1.1.0.mmgta", second, package::State::Active, package::Code::None, {}},
        {"yard-clash.mmgta",
         session_package("session.clash", "1.0.0", 1, {}, {"session.yard"}),
         package::State::Refused,
         package::Code::Conflict,
         {"session.yard"}},
        {"yard-damaged.mmgta", damaged, package::State::Refused, package::Code::Damaged, {}},
        {"yard-needs.mmgta",
         session_package("session.needs", "1.0.0", 1, {{"session.missing", "2.0.0"}}),
         package::State::Refused,
         package::Code::Dependency,
         {"session.missing"}},
    };
    for (const File& f : files) {
        if (!vmod::write_file_atomic(folder / f.name, f.bytes)) return fail("could not write a package");
    }
    const shop::caps::Table table = shop::caps::built_in();
    shop::Catalog catalog;
    package::Options o = options(table, folder);
    o.newest = true;
    const auto report = package::add_folder(catalog, folder, o);
    std::filesystem::remove_all(o.cache, ec);
    if (report.packages.size() != files.size()) return fail("not every package was read");
    for (const auto& r : report.packages) {
        std::cout << r.file << ": " << package::name(r.state) << ' ' << package::name(r.code)
                  << (r.reason.empty() ? "" : " - ") << r.reason << '\n';
        const auto f = std::find_if(files.begin(), files.end(), [&](const File& one) { return r.file == one.name; });
        if (f == files.end() || r.state != f->state || r.code != f->code || r.with != f->with)
            return fail("it is not what the plan expects");
    }
    const auto* item = catalog.find("prop.session.yard");
    if (!item || item->props.size() != 4 || item->price != 100 || item->transitions.size() != 1)
        return fail("the property of the session");
    std::cout << "The session's packages are in " << folder << '\n';
    return 0;
}

}  // namespace

int main(int argc, char** argv) {
    if (argc == 2) return premises(argv[1]);
    if (argc == 3 && std::string(argv[1]) == "--packages") return packages(argv[2]);
    if (argc == 3 && std::string(argv[1]) == "--write") return write(argv[2]);
    if (argc == 3 && std::string(argv[1]) == "--mod-folder") return mod_folder(argv[2]);
    if (argc == 3 && std::string(argv[1]) == "--session") return session(argv[2]);
    return 2;
}
