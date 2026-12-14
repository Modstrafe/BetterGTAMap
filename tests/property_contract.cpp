// Offline contract for the editor's Workshop yard template.
#include "catalog.h"
#include <iostream>

int main(int argc, char** argv) {
    if (argc != 2) return 2;
    shop::Catalog catalog;
    const auto report = catalog.add_premises_folder(argv[1]);
    for (const auto& w : report.warnings) std::cerr << w << '\n';
    const auto* item = catalog.find("prop.workshop_yard");
    if (report.loaded != 1 || report.skipped() || !item || item->price != 4500 ||
        item->props.size() != 11 || item->position[0] != -461 ||
        item->props.front().model != "prop_am_shelf_tyres_01a" ||
        !shop::listed(*item, false) || catalog.apps.at(item->app).item_count() != 1)
        return 1;
    const auto again = catalog.add_premises_folder(argv[1]);
    if (again.skipped() != 1 || catalog.items.size() != 1) return 1;
    std::cout << "Workshop listing, price, position, props and duplicate rejection passed.\n";
}
