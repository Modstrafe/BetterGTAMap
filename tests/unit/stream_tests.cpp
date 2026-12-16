// Unit tests of which objects are made and taken away (mods/shop/src/stream.h).
// No game: a world of plain numbers that answers at once, late or never.
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include "stream.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "stream_tests.cpp: " #expr, __LINE__)

using stream::Limits;
using stream::Object;
using stream::Phase;
using stream::Plan;
using stream::Vec;

Object at(float x, Phase phase = Phase::Absent, bool wanted = true) { return Object{{x, 0, 0}, phase, wanted}; }

Limits near_player() {
    Limits l;
    l.by_distance = true;
    return l;
}

const std::vector<Vec> kHere{{0, 0, 0}};

void test_all_at_once() {
    std::printf("stream: without distance\n");
    std::vector<Object> objects(300, at(5000));
    objects[0].phase = Phase::Live;
    objects[1].phase = Phase::Failed;
    objects[2].wanted = false;
    objects[3] = at(0, Phase::Live, false);
    // No player needed, no budget and no limit, as the mod did before.
    const Plan p = stream::plan({}, objects, Limits{});
    CHECK(p.make.size() == 296 && p.remove == std::vector<size_t>{3} && p.held_back == 0);
}

void test_distance() {
    std::printf("stream: near and far\n");
    const Limits l = near_player();
    // Nearest first, and only those within reach.
    Plan p = stream::plan(kHere, {at(100), at(10), at(50), at(119), at(121)}, l);
    CHECK((p.make == std::vector<size_t>{1, 2, 0, 3}) && p.remove.empty());
    // Between the two distances everything stays as it is.
    p = stream::plan(kHere, {at(140), at(140, Phase::Live)}, l);
    CHECK(p.make.empty() && p.remove.empty());
    // Beyond the second one it goes, the farthest first.
    p = stream::plan(kHere, {at(170, Phase::Live), at(400, Phase::Live), at(159, Phase::Live)}, l);
    CHECK((p.remove == std::vector<size_t>{1, 0}));
    // Height counts as well.
    p = stream::plan({{0, 0, 500}}, {at(0), at(0, Phase::Live)}, l);
    CHECK(p.make.empty() && p.remove == std::vector<size_t>{1});
    // Nobody knows where the player is: nothing but what is not wanted any more.
    p = stream::plan({}, {at(0), at(900, Phase::Live), at(0, Phase::Live, false)}, l);
    CHECK(p.make.empty() && p.remove == std::vector<size_t>{2});
    // A second place objects are needed around.
    p = stream::plan({{0, 0, 0}, {1000, 0, 0}}, {at(1010), at(1020, Phase::Live), at(500)}, l);
    CHECK(p.make == std::vector<size_t>{0} && p.remove.empty());
    // What failed or cannot be taken away is left alone, wanted or not.
    p = stream::plan(kHere,
                     {at(1, Phase::Failed), at(900, Phase::Stuck), at(900, Phase::Stuck, false), at(900, Phase::Making),
                      at(900, Phase::Removing)},
                     l);
    CHECK(p.make.empty() && p.remove.empty() && p.live == 4);
}

void test_budget() {
    std::printf("stream: a few at a time\n");
    Limits l = near_player();
    l.make_per_look = 4;
    l.max_making = 6;
    l.remove_per_look = 3;
    std::vector<Object> objects;
    for (int k = 0; k < 20; ++k) objects.push_back(at(static_cast<float>(k)));
    Plan p = stream::plan(kHere, objects, l);
    CHECK((p.make == std::vector<size_t>{0, 1, 2, 3}) && p.held_back == 0);
    for (const size_t k : p.make) objects[k].phase = Phase::Making;
    p = stream::plan(kHere, objects, l);  // two more may be on the way
    CHECK((p.make == std::vector<size_t>{4, 5}));
    for (const size_t k : p.make) objects[k].phase = Phase::Making;
    CHECK(stream::plan(kHere, objects, l).make.empty());
    for (Object& o : objects) o.phase = Phase::Live;
    objects[7].wanted = false;
    p = stream::plan({{5000, 0, 0}}, objects, l);
    CHECK((p.remove == std::vector<size_t>{7, 0, 1}));  // the unwanted one, then the farthest
}

void test_limit() {
    std::printf("stream: the limit\n");
    Limits l = near_player();
    l.max_live = 3;
    std::vector<Object> objects{at(60, Phase::Live), at(70, Phase::Live), at(80, Phase::Live), at(50), at(5)};
    // Nearer, but the farthest one is worth its place only if it is much farther.
    Plan p = stream::plan(kHere, objects, l);
    CHECK(p.make.empty() && p.remove == std::vector<size_t>{2} && p.held_back == 2);
    objects[2].phase = Phase::Removing;
    p = stream::plan(kHere, objects, l);
    CHECK(p.make.empty());  // not before it is gone
    objects[2].phase = Phase::Absent;
    p = stream::plan(kHere, objects, l);
    CHECK(p.make == std::vector<size_t>{4} && p.remove.empty());
    // One that cannot be taken away uses a place for good.
    p = stream::plan(kHere, {at(900, Phase::Stuck), at(900, Phase::Stuck), at(900, Phase::Stuck), at(1)}, l);
    CHECK(p.make.empty() && p.held_back == 1);
}

void test_sane() {
    std::printf("stream: limits that make sense\n");
    Limits l;
    l.make_within = -5;
    l.remove_beyond = 1;
    l.make_per_look = 0;
    l.max_live = 0;
    const Limits s = l.sane();
    CHECK(s.make_within == 10 && s.remove_beyond == 20 && s.make_per_look == 1 && s.max_live == 1);
    l.make_within = std::nanf("");
    l.remove_beyond = INFINITY;
    CHECK(l.sane().make_within == Limits{}.make_within && l.sane().remove_beyond == Limits{}.remove_beyond);
}

/// The player walks past a row of objects and back; the world takes a while to
/// answer. At every step: never more than the limit, none made twice, all that
/// are near there once the player stands still, none that are far.
void test_walk() {
    std::printf("stream: a walk along 1,000 objects\n");
    Limits l = near_player();
    l.max_live = 120;
    struct Thing {
        Object object;
        int ready_in = 0;
    };
    std::vector<Thing> things;
    for (int k = 0; k < 1000; ++k) things.push_back({at(static_cast<float>(k) * 4), 0});
    size_t most = 0, made = 0, removed = 0;
    const auto look = [&](float x) {
        std::vector<Object> objects;
        for (Thing& t : things) {
            if (t.ready_in > 0 && --t.ready_in == 0) {
                t.object.phase = t.object.phase == Phase::Making ? Phase::Live : Phase::Absent;
            }
            objects.push_back(t.object);
        }
        const Plan p = stream::plan({{x, 0, 0}}, objects, l);
        for (const size_t k : p.make) {
            CHECK(things[k].object.phase == Phase::Absent);
            things[k].object.phase = Phase::Making;
            things[k].ready_in = 3;
            ++made;
        }
        for (const size_t k : p.remove) {
            CHECK(things[k].object.phase == Phase::Live);
            things[k].object.phase = Phase::Removing;
            things[k].ready_in = 2;
            ++removed;
        }
        size_t there = 0;
        for (const Thing& t : things) there += t.object.phase != Phase::Absent ? 1 : 0;
        most = std::max(most, there);
    };
    for (float x = 0; x < 4000; x += 3) look(x);
    for (float x = 4000; x > 2000; x -= 3) look(x);
    for (int k = 0; k < 60; ++k) look(2000);
    bool right = true;
    for (const Thing& t : things) {
        const float away = std::fabs(t.object.at[0] - 2000);
        if (away < l.make_within && t.object.phase != Phase::Live) right = false;
        if (away > l.remove_beyond && t.object.phase != Phase::Absent) right = false;
    }
    CHECK(right && most <= l.max_live);
    CHECK(made > 1000 && removed > 1000 && made >= removed);
    const size_t before = made + removed;
    for (int k = 0; k < 20; ++k) look(2000 + (k % 2 ? 15.0f : -15.0f));  // to and fro within the border
    CHECK(made + removed - before < 12);
}

}  // namespace

void test_stream_all() {
    test_all_at_once();
    test_distance();
    test_budget();
    test_limit();
    test_sane();
    test_walk();
}
