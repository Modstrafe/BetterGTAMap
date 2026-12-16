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
#include <algorithm>
#include <filesystem>
#include <iostream>
#include <optional>
#include <string>
#include <vector>

#include "capabilities.h"
#include "catalog.h"
#include "package.h"
#include "vmod/json.h"
#include "vmod/native.h"
#include "vmod/util.h"

namespace {

bool workshop_is_right(const shop::Catalog& catalog) {
    const auto* item = catalog.find("prop.workshop_yard");
    return item && item->price == 4500 && item->props.size() == 11 && item->position[0] == -461 &&
           item->props.front().model == "prop_am_shelf_tyres_01a" && shop::listed(*item, false) &&
           catalog.apps.at(item->app).item_count() == 1;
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
        std::cout << p.file << ": " << shop::package::name(p.state) << ' ' << p.id << ' ' << p.version << " by " << p.creator;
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
    if (picture.wstring().find(options(table, folder).cache.wstring()) != 0) return fail("the picture lies outside the cache");

    // The door plan travelled, and the mod says that it does nothing with it.
    const bool said = std::any_of(p.notes.begin(), p.notes.end(),
                                  [](const std::string& n) { return n.find("door") != std::string::npos; });
    if (!said) return fail("no note about the door plan that is not applied");

    // The same folder read again into the same catalog: the id is taken, nothing doubles.
    const auto again = shop::package::add_folder(catalog, folder, options(table, folder));
    if (again.count(shop::package::State::Active) != 0 || catalog.items.size() != 1) return fail("a second read doubled the listing");

    // A capability the package requires is switched off for this run: refused whole.
    shop::caps::Table without = table;
    without.turn_off("world.props", "switched off for the test");
    shop::Catalog empty;
    const auto refused = shop::package::add_folder(empty, folder, options(without, folder));
    if (refused.count(shop::package::State::Refused) != 1 || !empty.items.empty()) return fail("a missing capability did not refuse the package");

    std::cout << "The editor's package was taken by the mod's loader: listing, price, props, picture, door note,\n"
                 "duplicate rejection and the capability gate passed.\n";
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
    const auto report = shop::package::add_folder(catalog, folder / "packages", options(table, folder / "packages"));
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
    const std::string bytes = shop::package::build(m, {{"commerce/properties.json", property}});
    if (!vmod::write_file_atomic(file, bytes)) return fail("could not write the file");
    std::cout << "Wrote " << file << " (" << bytes.size() << " bytes)\n";
    return 0;
}

}  // namespace

int main(int argc, char** argv) {
    if (argc == 2) return premises(argv[1]);
    if (argc == 3 && std::string(argv[1]) == "--packages") return packages(argv[2]);
    if (argc == 3 && std::string(argv[1]) == "--write") return write(argv[2]);
    if (argc == 3 && std::string(argv[1]) == "--mod-folder") return mod_folder(argv[2]);
    return 2;
}
