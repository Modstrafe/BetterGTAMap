// Unit tests of the entrances that move the player (mods/shop/src/transition.h):
// how they are written, and when a move is made. No game.
#include <cstdio>
#include <functional>
#include <string>
#include <vector>

#include "transition.h"
#include "vmod/json.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "transition_tests.cpp: " #expr, __LINE__)

using transition::Access;
using transition::Gate;
using transition::Ready;
using transition::Sample;
using transition::Spec;
using transition::Step;
using transition::Vec;
using transition::Walker;

bool has(const std::string& text, const char* part) { return text.find(part) != std::string::npos; }

constexpr const char* kGood =
    R"({"id": "front", "label": "Front door", "access": "owner",
        "entrance": {"offset": [4, 0, 0], "heading": 90, "radius": 1.5},
        "inside": {"offset": [0, 0, 40], "heading": 180}, "exit": {"offset": [0, -3, 40], "radius": 1}})";

bool reads(const std::string& list, std::vector<Spec>* out, std::string* error) {
    const auto parsed = vmod::json::parse(list);
    CHECK(parsed.ok());
    return transition::parse(parsed.value, out, error);
}

void test_parse() {
    std::printf("transition: how it is written\n");
    std::vector<Spec> specs;
    std::string error;
    CHECK(reads(std::string("[") + kGood + "]", &specs, &error) && specs.size() == 1);
    if (specs.size() == 1) {
        const Spec& s = specs[0];
        CHECK(s.id == "front" && s.label == "Front door" && s.access == Access::Owner);
        CHECK(s.entrance == (Vec{4, 0, 0}) && s.entrance_heading == 90 && s.entrance_radius == 1.5f);
        CHECK(s.inside == (Vec{0, 0, 40}) && s.inside_heading == 180);
        CHECK(s.exit == (Vec{0, -3, 40}) && s.exit_radius == 1);
    }
    // The least that says something: the way back is where the player arrives.
    CHECK(reads(
        R"([{"id": "a", "access": "everyone", "entrance": {"offset": [0, 0, 0]}, "inside": {"offset": [0, 0, 50]}}])",
        &specs, &error));
    CHECK(specs.size() == 1 && specs[0].access == Access::Everyone && specs[0].exit == specs[0].inside &&
          specs[0].entrance_radius == transition::kNormalRadius && specs[0].exit_radius == transition::kNormalRadius);
    CHECK(transition::parse(vmod::json::Value::null(), &specs, &error) && specs.empty());
    CHECK(reads("[]", &specs, &error) && specs.empty());

    const auto wrong = [&](const std::string& list, const char* part) {
        std::vector<Spec> none;
        std::string why;
        const bool refused = !reads(list, &none, &why) && none.empty() && has(why, part);
        if (!refused) std::printf("  (%s -> %s)\n", list.c_str(), why.c_str());
        return refused;
    };
    const std::string in = R"("inside": {"offset": [0, 0, 50]})";
    CHECK(wrong("{}", "not a list"));
    CHECK(wrong("[5]", "not a JSON object"));
    CHECK(wrong(R"([{"entrance": {"offset": [0, 0, 0]}, )" + in + "}]", "\"id\""));
    CHECK(wrong(R"([{"id": "a b", "entrance": {"offset": [0, 0, 0]}, )" + in + "}]", "\"id\""));
    CHECK(wrong(std::string("[") + kGood + ", " + kGood + "]", "twice"));
    CHECK(wrong(R"([{"id": "a", )" + in + "}]", "\"entrance\""));
    CHECK(wrong(R"([{"id": "a", "entrance": {"offset": [0, 0, 0]}}])", "\"inside\""));
    CHECK(wrong(R"([{"id": "a", "entrance": {"offset": [0, 0]}, )" + in + "}]", "\"entrance\""));
    CHECK(wrong(R"([{"id": "a", "entrance": {"offset": [20001, 0, 0]}, )" + in + "}]", "\"entrance\""));
    CHECK(wrong(R"([{"id": "a", "access": "friends", "entrance": {"offset": [0, 0, 0]}, )" + in + "}]", "\"access\""));
    CHECK(wrong(R"([{"id": "a", "entrance": {"offset": [0, 0, 0], "radius": 0.1}, )" + in + "}]", "\"radius\""));
    CHECK(wrong(R"([{"id": "a", "entrance": {"offset": [0, 0, 0], "radius": 50}, )" + in + "}]", "\"radius\""));
    CHECK(wrong(R"([{"id": "a", "entrance": {"offset": [0, 0, 0], "heading": "north"}, )" + in + "}]", "\"heading\""));
    CHECK(
        wrong(R"([{"id": "a", "entrance": {"offset": [0, 0, 0]}, "inside": {"offset": [0.5, 0, 0]}}])", "same place"));
    CHECK(wrong(
        R"([{"id": "a", "entrance": {"offset": [0, 0, 0]}, "inside": {"offset": [0, 0, 50]}, "exit": {"offset": [0, 0, 900]}}])",
        "200 metres"));
    std::string many = "[";
    for (int k = 0; k < 9; ++k)
        many += (k ? "," : "") + std::string(R"({"id": "e)") + std::to_string(k) +
                R"(", "entrance": {"offset": [0, 0, 0]}, )" + in + "}";
    CHECK(wrong(many + "]", "more than 8"));
}

// ---- a player who walks --------------------------------------------------------------------

struct Play {
    Walker walker;
    uint64_t now = 1000;
    Vec at{100, 0, 10};
    bool known = true;
    std::optional<bool> vehicle;
    Ready ready = Ready::Yes;
    bool floor = true;  // the room carries the player
    int moves = 0;
    int waits = 0;
    std::string notes;
    std::optional<transition::Move> last;

    explicit Play(std::vector<Gate> gates) { walker.configure(std::move(gates)); }

    Step look() {
        now += 250;
        Step step = walker.step(Sample{now, known, at, vehicle}, [this](const Gate&, const Vec&) {
            ++waits;
            return ready;
        });
        if (!step.note.empty()) notes += step.note + "\n";
        if (step.move) {
            ++moves;
            last = step.move;
            at = step.move->to;
        }
        return step;
    }
    void stand(const Vec& place, int looks = 8) {
        at = place;
        for (int k = 0; k < looks && at == place; ++k) look();
    }
    void pass(int looks) {
        for (int k = 0; k < looks; ++k) look();
    }
};

Gate gate(bool owned = true, Access access = Access::Owner) {
    Spec s;
    s.id = "front";
    s.label = "Front door";
    s.access = access;
    s.entrance = {4, 0, 0};
    s.entrance_heading = 90;
    s.inside = {0, 0, 40};
    s.inside_heading = 180;
    s.exit = {0, -3, 40};
    return transition::gate_of("prop.yard", {100, 0, 10}, owned, s);
}

const Vec kYard{100, 0, 10};
const Vec kDoor{104, 0, 10};
const Vec kRoom{100, 0, 50};
const Vec kWayOut{100, -3, 50};

void test_in_and_out() {
    std::printf("transition: in and out\n");
    Play p({gate()});
    p.stand(kYard);
    CHECK(p.moves == 0);
    p.stand(kDoor, 3);
    CHECK(p.moves == 0);  // not at once
    p.stand(kDoor);
    CHECK(p.moves == 1 && p.at == kRoom && p.last && p.last->heading == 180 && has(p.last->what, "transition in"));
    CHECK(p.last && p.last->from && p.last->from->first == kDoor);
    p.pass(40);  // stands where they arrived: that is not the way out
    CHECK(p.moves == 1 && p.walker.inside() && has(p.notes, "arrived"));
    p.stand(kWayOut);
    CHECK(p.moves == 2 && p.at == kDoor && p.last && p.last->heading == 90 && has(p.last->what, "transition out"));
    // Back in the entrance: not thrown in again, however long they stand.
    p.pass(60);
    CHECK(p.moves == 2 && !p.walker.inside());
    p.stand(kYard, 4);
    p.stand(kDoor);
    CHECK(p.moves == 3 && p.at == kRoom);
}

void test_left_alone() {
    std::printf("transition: who is left alone\n");
    {
        Play p({gate()});  // runs through the circle: never two looks within a step's length
        p.stand(kYard, 2);
        for (int lap = 0; lap < 10; ++lap) {
            for (float x = 100; x < 110; x += 1.1f) {
                p.at = {x, 0, 10};
                p.look();
            }
            p.at = kYard;
            p.look();
        }
        CHECK(p.moves == 0);
    }
    {
        Play p({gate(false)});  // not the owner
        p.stand(kYard, 2);
        p.stand(kDoor, 40);
        CHECK(p.moves == 0);
        Gate bought = gate(true);
        p.walker.configure({bought});
        p.pass(8);
        CHECK(p.moves == 1);
    }
    {
        Play p({gate(false, Access::Everyone)});
        p.stand(kYard, 2);
        p.stand(kDoor);
        CHECK(p.moves == 1);
    }
    {
        Play p({gate()});  // in a vehicle, where that is known
        p.vehicle = true;
        p.stand(kYard, 2);
        p.stand(kDoor, 40);
        CHECK(p.moves == 0);
        p.vehicle = false;
        p.stand(kDoor);
        CHECK(p.moves == 1);
    }
    {
        Play p({gate()});  // the game starts with the player in the entrance
        p.stand(kDoor, 40);
        CHECK(p.moves == 0);
    }
    {
        Play p({gate()});  // loaded, or moved there by something else
        p.stand({3000, 0, 10}, 4);
        p.stand(kDoor, 40);
        CHECK(p.moves == 0);
        p.stand(kYard, 20);
        p.known = false;  // a menu; after it the player stands in the circle
        p.look();
        p.known = true;
        p.stand(kDoor, 40);
        CHECK(p.moves == 0);
    }
    {
        Play p({gate()});  // another floor
        p.stand({104, 0, 14}, 3);
        p.stand({104, 0, 13}, 40);
        CHECK(p.moves == 0);
    }
}

void test_waiting() {
    std::printf("transition: the other side has to be there\n");
    {
        Play p({gate()});
        p.ready = Ready::NotYet;
        p.stand(kYard, 2);
        p.at = kDoor;
        for (int k = 0; k < 10; ++k) p.look();
        CHECK(p.moves == 0 && p.waits > 0);
        const Step step = p.look();
        CHECK(step.needed && *step.needed == kRoom);  // its objects are asked for
        p.ready = Ready::Yes;
        p.look();
        CHECK(p.moves == 1);
    }
    {
        Play p({gate()});
        p.ready = Ready::NotYet;
        p.stand(kYard, 2);
        p.stand(kDoor, 80);  // 20 seconds
        CHECK(p.moves == 0 && has(p.notes, "not there in time"));
        p.ready = Ready::Yes;
        p.stand(kDoor, 40);
        CHECK(p.moves == 0);  // not behind the player's back
    }
    {
        Play p({gate()});
        p.ready = Ready::Never;
        p.stand(kYard, 2);
        p.stand(kDoor);
        CHECK(p.moves == 0 && has(p.notes, "cannot be there"));
    }
    {
        Play p({gate()});
        p.ready = Ready::NotYet;
        p.stand(kYard, 2);
        p.stand(kDoor, 6);
        p.stand(kYard, 2);
        CHECK(p.moves == 0 && has(p.notes, "walked away"));
        CHECK(!p.look().needed);
    }
}

void test_put_back() {
    std::printf("transition: put back outside\n");
    {
        Play p({gate()});  // nothing carries the player
        p.stand(kYard, 2);
        p.stand(kDoor);
        CHECK(p.moves == 1);
        p.look();
        p.at[2] -= 6;
        p.look();
        CHECK(p.moves == 2 && p.at == kDoor && p.last && !p.last->from && p.walker.broken("prop.yard/front"));
        p.stand(kYard, 20);
        p.stand(kDoor, 40);
        CHECK(p.moves == 2);  // not again in this run
    }
    {
        Play p({gate()});  // the package is taken away while the player is inside
        p.stand(kYard, 2);
        p.stand(kDoor);
        p.pass(20);
        p.walker.configure({});
        p.known = false;  // even if nobody can tell where they are
        p.look();
        CHECK(p.moves == 2 && p.at == kDoor && has(p.notes, "is gone"));
        p.known = true;
        p.pass(20);
        CHECK(p.moves == 2);
    }
    {
        Play p({gate()});  // the mod leaves
        p.stand(kYard, 2);
        p.stand(kDoor);
        CHECK(p.moves == 1);
        const auto out = p.walker.leave();
        CHECK(out && out->to == kDoor && !out->from && !p.walker.leave());
        CHECK(!Play({gate()}).walker.leave());
    }
    {
        Play p({gate()});  // the game was saved inside; the player falls while it starts
        p.at = {100, 0, 38};
        p.look();
        CHECK(p.moves == 1 && p.at == kDoor && has(p.notes, "began with the player inside"));
        p.pass(40);
        CHECK(p.moves == 1);
    }
    {
        Play p({gate()});  // moved, and never seen to arrive
        p.stand(kYard, 2);
        p.stand(kDoor);
        CHECK(p.moves == 1);
        p.at = kDoor;
        p.pass(20);
        CHECK(p.moves == 1 && has(p.notes, "did not arrive") && !p.walker.inside());
    }
    {
        Play p({gate()});  // went elsewhere by other means: not inside any more
        p.stand(kYard, 2);
        p.stand(kDoor);
        p.pass(20);
        CHECK(p.walker.inside());
        p.at = {3000, 0, 10};
        p.pass(3);
        CHECK(!p.walker.inside());
        p.walker.configure({});
        p.pass(3);
        CHECK(p.moves == 1);
    }
}

}  // namespace

void test_transition_all() {
    test_parse();
    test_in_and_out();
    test_left_alone();
    test_waiting();
    test_put_back();
}
