// Unit tests of doors of one's own (mods/shop/src/leaf.h): what is read, where
// the leaf is when it is open, and when it opens.
#include <cmath>
#include <cstdio>

#include "leaf.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "leaf_tests.cpp: " #expr, __LINE__)

using leaf::Pose;
using leaf::Spec;
using leaf::Vec;

bool near(float a, float b) { return std::fabs(a - b) < 1e-3f; }

std::optional<Spec> read(const char* text, bool* ok = nullptr, std::string* why = nullptr) {
    std::optional<Spec> out;
    const bool fine = leaf::parse(vmod::json::parse(text).value, &out, why);
    if (ok) *ok = fine;
    return out;
}

void test_reading() {
    std::printf("leaf: what is written of it\n");
    bool ok = false;
    CHECK(!read("null", &ok) && ok);
    auto s = read(R"({"hinge": [-0.5, 0], "edge": [0.5, 0]})", &ok);
    CHECK(ok && s && s->angle == 90 && s->radius == 2 && !s->both && near(s->width(), 1));
    s = read(R"({"hinge": [0, 0], "edge": [0, 1.2], "angle": -75, "radius": 3.5, "both": true})", &ok);
    CHECK(ok && s && s->angle == -75 && s->radius == 3.5f && s->both);
    for (const char* bad : {"7", "{}", R"({"hinge": [0, 0]})", R"({"hinge": [0, 0], "edge": [0.1, 0]})",
                            R"({"hinge": [0, 0, 0], "edge": [1, 0]})", R"({"hinge": [0, "x"], "edge": [1, 0]})",
                            R"({"hinge": [0, 0], "edge": [1, 0], "angle": 5})", R"({"hinge": [0, 0], "edge": [1, 0], "angle": 200})",
                            R"({"hinge": [0, 0], "edge": [1, 0], "radius": 0})", R"({"hinge": [0, 0], "edge": [1, 0], "both": 1})"}) {
        std::string why;
        CHECK(!read(bad, &ok, &why) && !ok && why.find("swing") != std::string::npos);
    }
}

/// A point of the model, along its own axes, in the world.
std::array<float, 2> world_of(const Pose& p, const std::array<float, 2>& v) {
    const float a = p.heading * 3.14159265f / 180, s = std::sin(a), c = std::cos(a);
    return {p.at[0] + v[0] * c - v[1] * s, p.at[1] + v[0] * s + v[1] * c};
}

void test_pose() {
    std::printf("leaf: the hinge stays where it is\n");
    Spec s;
    s.hinge = {-0.4f, 0.1f};
    s.edge = {0.6f, 0.1f};
    for (const float heading : {0.0f, 90.0f, 217.0f}) {
        const Pose closed{{10, 20, 3}, heading};
        const auto hinge = world_of(closed, s.hinge);
        for (const float open : {0.0f, 30.0f, 90.0f, -90.0f}) {
            const Pose p = leaf::pose(closed, s, open);
            const auto h = world_of(p, s.hinge), e = world_of(p, s.edge);
            CHECK(near(h[0], hinge[0]) && near(h[1], hinge[1]) && p.at[2] == 3);
            CHECK(near(std::hypot(e[0] - h[0], e[1] - h[1]), s.width()) && near(p.heading, heading + open));
        }
    }
    // From the hinge to the east, opened 90 degrees against the clock: to the north.
    const auto e = world_of(leaf::pose({{0, 0, 0}, 0}, s, 90), s.edge);
    CHECK(near(e[0], -0.4f) && near(e[1], 1.1f));
}

void test_when() {
    std::printf("leaf: when it opens\n");
    Spec s;
    s.hinge = {-0.5f, 0};
    s.edge = {0.5f, 0};
    const Pose closed{{100, 50, 10}, 90};
    const auto at = [&](float x, float y, float z, float before) { return leaf::wanted(closed, s, Vec{x, y, z}, before); };
    CHECK(at(105, 50, 10, 0) == 0 && at(101.9f, 50, 11, 0) == 90);
    CHECK(at(102.4f, 50, 10, 0) == 0 && at(102.4f, 50, 10, 90) == 90 && at(102.7f, 50, 10, 90) == 0);
    CHECK(at(101, 50, 13.5f, 0) == 0);  // the floor above
    CHECK(leaf::wanted(closed, s, {}, 90) == 90 && leaf::wanted(closed, s, {}, 0) == 0);
    // Away from whoever comes, and the same way until it is closed again.
    s.both = true;
    for (const float x : {101.0f, 99.0f}) {
        const float open = at(x, 50, 10, 0);
        const auto edge = world_of(leaf::pose(closed, s, open), s.edge);
        CHECK(std::fabs(open) == 90 && (edge[0] - 100) * (x - 100) < 0);
        CHECK(at(200 - x, 50, 10, open) == open);
    }
    CHECK(leaf::step(0, 90, 0.1f) == 13 && leaf::step(85, 90, 0.1f) == 90 && leaf::step(90, -90, 5) == 64 && leaf::step(3, 0, 0.1f) == 0);
}

}  // namespace

void test_leaf_all() {
    test_reading();
    test_pose();
    test_when();
}
