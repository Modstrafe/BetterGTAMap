// What the brake kits do, as tables: for setting the numbers in
// sdk/data/brakes.json and for docs/BRAKES.md.
//
//   brakes_table [other-brakes.json]
#include <cstdio>
#include <string>

#include "assist.h"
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
    // As VodkaBrakes works on a vehicle that the game slows down by 1.2 g.
    std::printf("\n180 to 60 km/h every 12 s in VodkaBrakes: g at stop 1, 3, 6, 10 (front disc after the last, degrees)");
    heads("class");
    for (const Class& c : table.classes) {
        std::printf("| %s |", c.name.c_str());
        for (const Kit& k : table.kits) {
            assist::Assist a;
            assist::Settings s;
            s.mass = c.mass;
            a.use(for_class(k, c), s);
            double clock = 1;
            for (int n = 1; n <= 10; ++n) {
                double at = 50;
                const double began = clock;
                const auto look = [&](double speed, double pedal) {
                    assist::Sample sample;
                    sample.seconds = clock += 1 / 60.0;
                    sample.velocity = {speed, 0, 0};
                    sample.pedal = pedal;
                    sample.on_wheels = true;
                    const auto to = a.step(sample);
                    return to ? to->length() : speed;
                };
                while (at > 16.7) at = look(at - 1.2 * 9.81 / 60, 1);
                if (n == 1 || n == 3 || n == 6 || n == 10) std::printf(" %.2f", (50 - 16.7) / (clock - began) / 9.81);
                if (n == 10) break;
                for (const double end = clock + 12; clock < end;) look(33, 0);
            }
            std::printf(" (%.0f) |", a.heat().front);
        }
        std::printf("\n");
    }
    std::printf("\nprices, dollars");
    heads("class");
    for (const Class& c : table.classes) {
        std::printf("| %s |", c.name.c_str());
        for (const Kit& k : table.kits) std::printf(" %lld |", static_cast<long long>(price_for(k, c)));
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
