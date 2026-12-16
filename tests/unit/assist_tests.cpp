// VodkaBrakes without a game: what is taken off a vehicle's speed, when
// nothing is, the settings, and finding the game's commands.
#include <cmath>
#include <cstdio>
#include <cstring>
#include <string>

#include <windows.h>

#include "assist.h"
#include "handlers.h"
#include "settings.h"
#include "vmod/native.h"
#include "vmod/util.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "assist_tests.cpp: " #expr, __LINE__)

constexpr double kG = 9.81;
const brakes::Kit* kit(const char* id) { return brakes::Table::built_in().find(id); }

struct World {
    double game_g = 0.5;   // the game's own braking
    double climb = 0;      // sine of the slope
    double hz = 60;
    bool listens = true;   // takes the velocity it is given
    bool wheels = true;
};
struct Run {
    double metres = 0, seconds = 0, most_g = 0, after_hit = 0;
    int writes = 0;
};

/// A stop from `from` to `to` m/s in a made-up game.
Run stop(assist::Assist& a, const World& w, double from, double to, double& clock) {
    Run r;
    double v = from, x = 0;
    const double dt = 1 / w.hz;
    while (v > to && r.seconds < 60) {
        const double was = v;
        v -= dt * kG * (w.game_g + w.climb);
        x += (was + v) / 2 * dt;
        clock += dt, r.seconds += dt;
        assist::Sample s;
        s.seconds = clock;
        s.velocity = {v * std::sqrt(1 - w.climb * w.climb), 0, v * w.climb};
        s.pedal = 1;
        s.on_wheels = w.wheels;
        if (const auto to_v = a.step(s)) {
            ++r.writes;
            CHECK(to_v->length() < v && to_v->y == 0);
            if (w.listens) v = to_v->length();
        }
        r.most_g = std::max(r.most_g, (was - v) / dt / kG);
    }
    r.metres = x;
    return r;
}
Run fresh(const char* id, const World& w, double from = 40, double to = 3, const assist::Settings& settings = {}) {
    assist::Assist a;
    a.use(kit(id), settings);
    double clock = 10;
    return stop(a, w, from, to, clock);
}

void test_stops() {
    std::printf("brakes mod: stops\n");
    const World w;
    const double alone = (40 * 40 - 3 * 3) / (2 * 0.5 * kG);
    CHECK(fresh("stock", w).writes == 0 && std::fabs(fresh("stock", w).metres - alone) < 2);
    const double street = fresh("street", w).metres, carbon = fresh("carbon", w).metres;
    CHECK(street < 0.88 * alone && street > 0.7 * alone);
    CHECK(carbon < street && carbon > alone / 1.75);
    // The same at any frame rate.
    for (const double hz : {30.0, 144.0}) {
        World other = w;
        other.hz = hz;
        CHECK(std::fabs(fresh("carbon", other).metres / carbon - 1) < 0.05);
    }
    // As a fast car of the real game brakes by itself: a kit still counts.
    const World real{2.3};
    const double real_alone = fresh("stock", real).metres;
    CHECK(fresh("street", real).metres < 0.88 * real_alone && fresh("carbon", real).metres < 0.80 * real_alone);
    CHECK(fresh("carbon", real).most_g < 3.52);
    // Never more than is allowed, however good the game's brakes are.
    assist::Settings road;
    road.strongest_g = 1.05;
    for (const double g : {0.8, 1.0, 1.3}) {
        World strong = w;
        strong.game_g = g;
        CHECK(fresh("carbon", strong, 40, 3, road).most_g < std::max(g, 1.05) + 0.02);
    }
    CHECK(fresh("carbon", World{1.1}, 40, 3, road).writes == 0);
    // On ice the game brakes little, and so little is added.
    CHECK(fresh("carbon", World{0.1}, 20).most_g < 0.18);
    // Uphill: the slope is not the brakes. Rolling up with none adds nothing.
    World hill = w;
    hill.game_g = 0, hill.climb = 0.2;
    CHECK(fresh("carbon", hill).writes == 0);
    // In the air.
    World air = w;
    air.wheels = false;
    CHECK(fresh("carbon", air).writes == 0);
    // A game that ignores what it is told: what is asked for stays small.
    World deaf = w;
    deaf.listens = false;
    const Run ignored = fresh("carbon", deaf);
    CHECK(std::fabs(ignored.metres - alone) < 2);
}

void test_when_not() {
    std::printf("brakes mod: when nothing is done\n");
    assist::Assist a;
    a.use(kit("carbon"), {});
    double t = 1;
    const auto at = [&](double v, double pedal, double dt = 0.016) {
        t += dt;
        assist::Sample s;
        s.seconds = t;
        s.velocity = {0, v, 0};
        s.pedal = pedal;
        s.on_wheels = true;
        return a.step(s);
    };
    double v = 30;
    for (int k = 0; k < 60; ++k) CHECK(!at(v -= 0.08, 0));          // no pedal
    for (int k = 0; k < 60; ++k) CHECK(!at(v += 0.05, 1));          // the key, and speeding up (reversing)
    for (int k = 0; k < 30; ++k) at(v -= 0.08, 1);
    CHECK(at(v -= 0.08, 1).has_value());
    CHECK(!at(v, 1, 0.001));                                        // the same frame twice
    CHECK(!at(v -= 12, 1));                                         // a wall
    for (int k = 0; k < 20; ++k) CHECK(!at(v -= 0.08, 1));          // and right after it
    for (int k = 0; k < 40; ++k) at(v -= 0.08, 1);
    CHECK(at(v -= 0.08, 1).has_value());                            // then again
    CHECK(!at(v -= 0.08, 1, 1.0));                                  // a pause
    v = 1.2;
    at(v, 1);
    for (int k = 0; k < 10; ++k) CHECK(!at(v -= 0.05, 1));          // nearly at rest
    assist::Assist none;
    none.use(nullptr, {});
    double clock = 5;
    CHECK(stop(none, World{}, 30, 3, clock).writes == 0);           // switched off
}

void test_fade_and_report() {
    std::printf("brakes mod: heat and the report\n");
    const auto tenth = [](const char* id) {
        assist::Assist a;
        a.use(kit(id), {});
        double clock = 1, first = 0, last = 0;
        for (int k = 0; k < 10; ++k) {
            last = stop(a, World{}, 55, 15, clock).metres;
            if (k == 0) first = last;
            clock += 0.2;  // no rest: as if it were at speed again at once
            a.step({});
        }
        return last / first;
    };
    CHECK(tenth("drag") > 1.15);
    CHECK(tenth("carbon") < 1.02);
    CHECK(tenth("race") < 1.0);  // it wants heat

    assist::Assist a;
    a.use(kit("street"), {});
    double clock = 1;
    const Run r = stop(a, World{}, 40, 10, clock);
    CHECK(!a.report());
    assist::Sample off;
    off.seconds = clock + 0.016;
    off.velocity = {10, 0, 0};
    off.on_wheels = true;
    a.step(off);
    const auto report = a.report();
    CHECK(report && std::fabs(report->from_kmh - 144) < 3 && std::fabs(report->to_kmh - 36) < 3);
    CHECK(report && std::fabs(report->metres - r.metres) < 2 && std::fabs(report->game_g - 0.5) < 0.03);
    CHECK(report && report->added_g > 0.08 && report->added_g < 0.2 && report->celsius > 60);
    CHECK(report && report->text("street").find("street: 14") == 0);
    CHECK(!a.report());
    a.reset();
    CHECK(a.heat().front == 20);
}

void test_trust() {
    std::printf("brakes mod: is it the velocity\n");
    const auto ends = [](double factor, double vx, double seconds = 60) {
        assist::Trust t;
        assist::Sample s;
        for (double at = 0; at < seconds; at += 0.016) {
            s.seconds = at;
            s.position.x = vx * at;
            s.velocity = {vx * factor, 0, 0};
            t.add(s);
        }
        return t.state();
    };
    using State = assist::Trust::State;
    CHECK(ends(1, 20) == State::Yes && ends(1.1, 20) == State::Yes);
    CHECK(ends(3.6, 20) == State::No);   // km/h
    CHECK(ends(-1, 20) == State::No);
    CHECK(ends(0, 20) == State::No);     // always zero
    CHECK(ends(1, 0) == State::Learning);  // standing still says nothing
    CHECK(ends(1, 20, 1) == State::Learning);
}

void test_settings() {
    std::printf("brakes mod: settings\n");
    using brakes_mod::Settings;
    auto r = Settings::parse(R"({ // a comment
        "kit": "race", "vehicles": { "dominator": "drag", "0x0000000000000042": "stock", "x": "warp" },
        "brake_keys": ["S", "Mouse2", "what"], "strongest_g": 9, "gamepad": false })");
    CHECK(r.settings && r.problems.size() == 3);
    CHECK(r.settings && r.settings->kit == "race" && !r.settings->gamepad && r.settings->strongest_g == Settings().strongest_g);
    CHECK(r.settings && r.settings->keys == (std::vector<int>{'S', VK_RBUTTON}));
    CHECK(r.settings && r.settings->kit_for(vmod::native::model_key("dominator")) == "drag");
    CHECK(r.settings && r.settings->kit_for(0x42) == "stock" && r.settings->kit_for(1) == "race");
    r = Settings::parse("{ \"kit\": \"warp\" }");
    CHECK(r.settings && r.settings->kit == Settings().kit && r.problems.size() == 1);
    CHECK(!Settings::parse("{ \"kit\": ").settings);
    // What ships says what the mod does without it.
    const auto file = vmod::read_file(std::filesystem::path(__FILE__).parent_path() / "../../mods/brakes/data/settings.json");
    CHECK(file.has_value());
    r = Settings::parse(file.value_or(""));
    const Settings own;
    CHECK(r.settings && r.problems.empty() && r.settings->kit == own.kit && r.settings->enabled && r.settings->keys == own.keys &&
          r.settings->strongest_g == own.strongest_g && r.settings->start_after_s == own.start_after_s);
}

/// push rbx; sub rsp, 20h; cmp dword [rcx+10h], 0; js +2; ret; nop; mov rax, id
void put_handler(uint8_t* at, uint64_t id) {
    const uint8_t code[] = {0x53, 0x48, 0x83, 0xEC, 0x20, 0x83, 0x79, 0x10, 0x00, 0x78, 0x02, 0xC3, 0x90, 0x48, 0xB8};
    std::memcpy(at, code, sizeof code);
    std::memcpy(at + sizeof code, &id, 8);
}

void test_handlers() {
    std::printf("brakes mod: finding commands by their ids\n");
    std::vector<uint8_t> memory(0x2000, 0xCC);
    uint8_t* base = reinterpret_cast<uint8_t*>((reinterpret_cast<uintptr_t>(memory.data()) + 15) & ~uintptr_t{15});
    put_handler(base + 0x100, 11);
    put_handler(base + 0x200, 22);
    put_handler(base + 0x300, 33);
    put_handler(base + 0x400, 33);
    put_handler(base + 0x500, 55);
    const uint8_t jump[] = {0xE9, 1, 2, 3, 4};  // as another mod's hook leaves it
    std::memcpy(base + 0x500, jump, sizeof jump);
    const std::vector<vmod::native::Spec> specs = {{"A", 11, 0, nullptr, 0, 1}, {"B", 22, 0, nullptr, 0, 1}, {"twice", 33, 0, nullptr, 0, 1},
                                                   {"none", 44, 0, nullptr, 0, 1}, {"hooked", 55, 0, nullptr, 0, 1}};
    const auto title = vmod::make_title(reinterpret_cast<uintptr_t>(base), 0x1000, "test", true);
    const auto found = handlers::find(title, specs);
    const auto address = [&](size_t i) { return reinterpret_cast<uint8_t*>(found[i].address) - base; };
    CHECK(found.size() == 5 && found[0].ok() && address(0) == 0x100 && found[0].steal == 5);
    CHECK(found[1].ok() && address(1) == 0x200);
    CHECK(!found[2].ok() && found[2].error == "there twice");
    CHECK(!found[3].ok());
    CHECK(found[4].ok() && address(4) == 0x500 && found[4].steal == 0);
}

}  // namespace

void test_assist_all() {
    test_stops();
    test_when_not();
    test_fade_and_report();
    test_trust();
    test_settings();
    test_handlers();
}
