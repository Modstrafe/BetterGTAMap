// What the brake kits do, as tables: for setting the numbers in
// sdk/data/brakes.json and for docs/BRAKES.md.
//
//   brakes_table [other-brakes.json]
#include <cstdio>
#include <string>

#include "brakes.h"
#include "brakes_vehicles.h"
#include "vmod/json.h"
#include "vmod/util.h"

using namespace brakes;

int main(int argc, char** argv) {
    Table table = Table::built_in();
    if (argc > 1) {
        const auto text = vmod::read_file(argv[1]);
        const auto parsed = vmod::json::parse(text.value_or(""));
        std::string error = parsed.error;
        auto other = parsed.ok() ? Table::parse(parsed.value, &error) : std::nullopt;
        if (!other) {
            std::printf("%s: %s\n", argv[1], error.c_str());
            return 1;
        }
        table = std::move(*other);
    }
    const auto heads = [&](const char* first) {
        std::printf("\n| %s |", first);
        for (const Kit& k : table.kits) std::printf(" %s |", k.id.c_str());
        std::printf("\n|---|");
        for (size_t i = 0; i < table.kits.size(); ++i) std::printf("---|");
        std::printf("\n");
    };
    for (const double kmh : {100.0, 200.0}) {
        std::printf("\n%.0f to 0 km/h, dry, cold discs, metres", kmh);
        heads("made-up vehicle");
        for (const auto& [name, v] : made_up::all()) {
            std::printf("| %s |", name.c_str());
            for (const Kit& k : table.kits) {
                Heat heat;
                if (fit(table, k, v.rim_radius)) std::printf(" %.1f |", stop(table, k, v, kmh / 3.6, 0, 1, heat).metres);
                else std::printf(" does not fit |");
            }
            std::printf("\n");
        }
    }
    std::printf("\nsports car, 200 to 60 km/h every 12 s, metres (front disc, degrees)");
    heads("stop");
    std::vector<Heat> heats(table.kits.size());
    const Vehicle v = made_up::sports();
    for (int n = 1; n <= 10; ++n) {
        std::printf("| %d |", n);
        for (size_t i = 0; i < table.kits.size(); ++i) {
            const Kit& k = table.kits[i];
            if (n > 1) cool(k, fit(table, k, v.rim_radius).value_or(1), 130 / 3.6, 12, heats[i]);
            const Stop s = stop(table, k, v, 200 / 3.6, 60 / 3.6, 1, heats[i]);
            std::printf(" %.1f (%.0f) |", s.metres, s.after.front);
        }
        std::printf("\n");
    }
    std::printf("\nsupercar");
    heads("against stock");
    std::printf("| weight at the wheels, kg |");
    for (const Kit& k : table.kits) std::printf(" %+.1f |", effect(table, k, made_up::supercar()).value_or(Effect{}).wheel_kg);
    std::printf("\n| inertia of the wheels, kg m2 |");
    for (const Kit& k : table.kits) std::printf(" %+.2f |", effect(table, k, made_up::supercar()).value_or(Effect{}).wheel_inertia);
    std::printf("\n");
    return 0;
}
