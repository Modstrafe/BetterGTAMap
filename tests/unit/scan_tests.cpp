// Unit tests of the map scan (docs/MAP-SCAN.md): tiles and their files,
// reading scan.json, the empty index, the order of the work (the flood),
// the heights the player is held at, and the text of scan-state.json. No game.
#include <cmath>
#include <cstdio>
#include <cstring>
#include <set>
#include <string>
#include <vector>

#include "scan.h"
#include "vmod/json.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "scan_tests.cpp: " #expr, __LINE__)

using scan::Key;
using scan::Known;
using scan::Plan;

void test_tiles() {
    std::printf("scan: tiles\n");
    CHECK(scan::tile_of(0, 0) == (Key{0, 0}));
    CHECK(scan::tile_of(127.99, 255.9) == (Key{0, 1}));
    CHECK(scan::tile_of(128, 256) == (Key{1, 2}));
    CHECK(scan::tile_of(-0.01, -0.5) == (Key{-1, -1}));
    CHECK(scan::tile_of(-128.0, -128.01) == (Key{-1, -2}));
    CHECK(scan::tile_of(-461.0, 1223.5) == (Key{-4, 9}));
    CHECK(scan::origin(Key{-4, 9})[0] == -512.0 && scan::origin(Key{-4, 9})[1] == 1152.0);
    CHECK(scan::file_name(Key{-4, 9}) == "t_-4_9.vmt");
    CHECK(scan::file_name(Key{12, -30}) == "t_12_-30.vmt");
    CHECK(scan::parse_file_name("t_-4_9.vmt") == (Key{-4, 9}));
    CHECK(scan::parse_file_name("t_12_-30.vmt") == (Key{12, -30}));
    CHECK(scan::parse_file_name("t_-1_-1.vmt") == (Key{-1, -1}));
    CHECK(!scan::parse_file_name("t_1.vmt"));
    CHECK(!scan::parse_file_name("t_1_2.vmt.tmp"));
    CHECK(!scan::parse_file_name("x_1_2.vmt"));
    CHECK(!scan::parse_file_name("t_a_2.vmt"));
    CHECK(!scan::parse_file_name("scan-empty.txt"));
    // Distance to the nearest point of the square.
    CHECK(scan::tile_distance(Key{0, 0}, 64, 64) == 0.0);
    CHECK(scan::tile_distance(Key{1, 0}, 64, 64) == 64.0);
    CHECK(std::fabs(scan::tile_distance(Key{1, 1}, 0, 0) - std::sqrt(2.0) * 128.0) < 1e-9);
    // The map's box.
    const scan::Box box;
    CHECK(scan::in_box(scan::tile_of(-461, 1223), box));
    CHECK(scan::in_box(scan::tile_of(-10499, -7799), box));
    CHECK(scan::in_box(scan::tile_of(2599, 10299), box));
    CHECK(!scan::in_box(scan::tile_of(2700, 0), box));
    CHECK(!scan::in_box(scan::tile_of(0, 10500), box));
    CHECK(!scan::in_box(scan::tile_of(-10700, 0), box));
    CHECK(scan::samples_for(2) == 65 && scan::samples_for(1) == 129 && scan::samples_for(4) == 33);
}

void test_tile_file() {
    std::printf("scan: tile file\n");
    std::vector<float> h(65 * 65);
    for (int j = 0; j < 65; ++j) {
        for (int i = 0; i < 65; ++i) h[static_cast<size_t>(j * 65 + i)] = static_cast<float>(i) + 1000.0f * j;
    }
    h[5] = std::nanf("");
    const std::string b = scan::tile_bytes(Key{-4, 9}, 2.0f, h);
    CHECK(b.size() == 32 + 65 * 65 * 4);
    CHECK(b.substr(0, 4) == "VMT1");
    uint32_t n = 0;
    float step = 0, reserved = 1;
    double x0 = 0, y0 = 0;
    std::memcpy(&n, b.data() + 4, 4);
    std::memcpy(&step, b.data() + 8, 4);
    std::memcpy(&reserved, b.data() + 12, 4);
    std::memcpy(&x0, b.data() + 16, 8);
    std::memcpy(&y0, b.data() + 24, 8);
    CHECK(n == 65 && step == 2.0f && reserved == 0.0f && x0 == -512.0 && y0 == 1152.0);
    // Row by row: index j * n + i is at x0 + i * step, y0 + j * step.
    float v = 0;
    std::memcpy(&v, b.data() + 32 + (3 * 65 + 7) * 4, 4);
    CHECK(v == 7.0f + 3000.0f);
    std::memcpy(&v, b.data() + 32 + 5 * 4, 4);
    CHECK(std::isnan(v));
    // Little-endian: the count's first byte is 65.
    CHECK(static_cast<unsigned char>(b[4]) == 65 && b[5] == 0);
    const auto info = scan::read_tile(b);
    CHECK(info && info->key == (Key{-4, 9}) && info->n == 65 && info->step == 2.0f && info->answered == 65 * 65 - 1);
    // A short heights list is padded with "no ground".
    const auto padded = scan::read_tile(scan::tile_bytes(Key{1, 1}, 4.0f, {5.0f}));
    CHECK(padded && padded->n == 33 && padded->answered == 1 && padded->level == 5.0f && padded->key == (Key{1, 1}));
    // A negative tile reads back as itself.
    const auto neg = scan::read_tile(scan::tile_bytes(Key{-1, -1}, 1.0f, std::vector<float>(129 * 129, -3.0f)));
    CHECK(neg && neg->key == (Key{-1, -1}) && neg->n == 129 && neg->level == -3.0f);
    // Broken files.
    // The step from the size alone, as the folder listing gives it.
    CHECK(scan::step_for_size(scan::tile_bytes(Key{0, 0}, 2.0f, {}).size()).value_or(0) == 2.0f);
    CHECK(scan::step_for_size(32 + 129 * 129 * 4).value_or(0) == 1.0f);
    CHECK(scan::step_for_size(32 + 33 * 33 * 4).value_or(0) == 4.0f);
    CHECK(!scan::step_for_size(0) && !scan::step_for_size(32) && !scan::step_for_size(32 + 65 * 65 * 4 + 4));
    CHECK(!scan::step_for_size(32 + 65 * 65 * 4 - 1));
    CHECK(!scan::read_tile(""));
    CHECK(!scan::read_tile("VMT1 broken"));
    CHECK(!scan::read_tile(b.substr(0, b.size() - 4)));
    std::string bad = b;
    bad[0] = 'X';
    CHECK(!scan::read_tile(bad));
    bad = b;
    const float wrong = 3.0f;
    std::memcpy(&bad[8], &wrong, 4);
    CHECK(!scan::read_tile(bad));
    // Median.
    CHECK(scan::median({3, 1, 2}) == 2.0f);
    CHECK(scan::median({std::nanf(""), 7.0f}) == 7.0f);
    CHECK(!scan::median({std::nanf("")}));
    CHECK(!scan::median({}));
}

const char* const kArea = R"({ "format": 1, "seq": 3, "active": true,
  "cache": "C:\\Users\\me\\AppData\\Local\\VodkaEdit\\map",
  "center": [-461.0, 1223.5], "radius": 192, "step": 2.0 })";

void test_request() {
    std::printf("scan: scan.json\n");
    const scan::Request r = scan::parse(kArea);
    CHECK(r.ok && r.error.empty());
    CHECK(r.seq == 3 && r.active && !r.all && r.cache == "C:\\Users\\me\\AppData\\Local\\VodkaEdit\\map");
    CHECK(r.cx == -461.0 && r.cy == 1223.5 && r.radius == 192 && r.step == 2.0f && r.seeds.empty());
    CHECK(r.per_frame == scan::kDefaultPerFrame);

    const scan::Request all = scan::parse(R"({ "format": 1, "seq": 9, "active": true, "cache": "D:/map",
      "center": [1, 2], "radius": 99999, "step": 4, "all": true, "per_frame": 10,
      "seeds": [[-7464.18, -6766.12], [1, 2, 3], "x", [5, 6]] })");
    CHECK(all.ok && all.all && all.step == 4.0f && all.seeds.size() == 2 && all.seeds_left_out == 2);
    CHECK(all.seeds[0][0] == -7464.18 && all.seeds[1][1] == 6.0 && all.per_frame == 64);

    const scan::Request off = scan::parse(R"({ "format": 1, "seq": 4, "active": false })");
    CHECK(off.ok && !off.active && off.seq == 4);

    auto error_of = [](const char* text) { return scan::parse(text).error; };
    CHECK(error_of("{").find("not JSON") == 0);
    CHECK(error_of("[1]") == "not a JSON object");
    CHECK(error_of(R"({"format": 2, "seq": 1, "active": true})") == "\"format\" is not 1");
    CHECK(error_of(R"({"format": 1, "active": true})") == "\"seq\" is not a number");
    CHECK(error_of(R"({"format": 1, "seq": 1})") == "\"active\" is not true or false");
    CHECK(error_of(R"({"format": 1, "seq": 1, "active": true, "center": [0, 0], "radius": 10, "step": 2})") ==
          "no \"cache\" (the tile folder)");
    CHECK(
        error_of(
            R"({"format": 1, "seq": 1, "active": true, "cache": "map", "center": [0, 0], "radius": 10, "step": 2})") ==
        "\"cache\" is not a full path");
    CHECK(error_of(
              R"({"format": 1, "seq": 1, "active": true, "cache": "C:\\m", "center": [0], "radius": 10, "step": 2})") ==
          "\"center\" is not two numbers");
    CHECK(
        error_of(
            R"({"format": 1, "seq": 1, "active": true, "cache": "C:\\m", "center": [0, 0], "radius": 10, "step": 3})") ==
        "\"step\" is not 1, 2 or 4");
    CHECK(
        error_of(
            R"({"format": 1, "seq": 1, "active": true, "cache": "C:\\m", "center": [0, 0], "radius": 1025, "step": 2})") ==
        "\"radius\" is not above 0 and at most 1024");
    CHECK(
        error_of(
            R"({"format": 1, "seq": 1, "active": true, "cache": "C:\\m", "center": [0, 0], "radius": 0, "step": 2})") ==
        "\"radius\" is not above 0 and at most 1024");
    CHECK(
        error_of(
            R"({"format": 1, "seq": 1, "active": true, "cache": "C:\\m", "center": [0, 0], "step": 2, "all": true, "seeds": 3})") ==
        "\"seeds\" is not a list");
    CHECK(
        scan::parse(
            R"({"format": 1, "seq": 1, "active": true, "cache": "\\\\pc\\share\\m", "center": [0, 0], "step": 1, "all": true})")
            .ok);
}

void test_empty_index() {
    std::printf("scan: empty index\n");
    const std::set<Key> empty{{-4, 9}, {12, -30}, {0, 0}};
    const std::string text = scan::text_of_empty(empty);
    CHECK(text.find("# ") == 0 && text.find("\n-4 9\n") != std::string::npos);
    CHECK(scan::parse_empty(text) == empty);
    CHECK(scan::parse_empty("1 2\r\n\n# x\nbad\n3 x\n-5 -6") == (std::set<Key>{{1, 2}, {-5, -6}}));
    CHECK(scan::parse_empty("").empty());
}

/// Runs a plan to the end against a made-up world; returns the visited tiles.
std::vector<Key> run(Plan& plan, const std::set<Key>& land, Key start) {
    std::vector<Key> visited;
    Key at = start;
    while (auto k = plan.next(at)) {
        visited.push_back(*k);
        plan.report(*k, land.count(*k) > 0);
        at = *k;
        if (visited.size() > 100000) break;
    }
    return visited;
}

int chebyshev(Key a, Key b) { return std::max(std::abs(a.ix - b.ix), std::abs(a.iy - b.iy)); }

void test_plan_flood() {
    std::printf("scan: plan (flood)\n");
    // Land: a 5 x 4 block at the start, and an island 4 tiles east of it.
    std::set<Key> land;
    for (int y = 0; y < 4; ++y) {
        for (int x = 0; x < 5; ++x) land.insert(Key{x, y});
    }
    const Key island{8, 1};
    land.insert(island);

    Plan::Options all;
    all.all = true;
    Plan plan(all, {}, {Key{0, 0}});
    CHECK(plan.queued() == 1 && plan.allowed_total() > 10000 && plan.decided() == 0);
    const std::vector<Key> v = run(plan, land, Key{0, 0});
    const std::set<Key> seen(v.begin(), v.end());
    CHECK(seen.size() == v.size());  // none twice
    // Every land tile of the block, and its ring of 8-neighbours: 7 x 6.
    CHECK(v.size() == 7 * 6);
    for (const Key& k : v) {
        int nearest = 99;
        for (const Key& l : land) nearest = std::min(nearest, chebyshev(k, l));
        CHECK(nearest <= 1);  // never more than one tile past the last ground
    }
    CHECK(seen.count(island) == 0);  // the island is not reached from here
    CHECK(plan.visited_ground == 20 && plan.visited_empty == 22 && plan.finished());
    CHECK(plan.decided() == 42 && plan.untouched() == plan.allowed_total() - 42);
    // Short moves: on the whole map the next tile is next to the last one
    // whenever one next to it is queued.
    int long_moves = 0;
    for (size_t k = 1; k < v.size(); ++k) long_moves += chebyshev(v[k - 1], v[k]) > 1 ? 1 : 0;
    CHECK(long_moves <= 6);

    // With a seed on the island, it and its ring are visited too.
    Plan seeded(all, {}, {Key{0, 0}, scan::tile_of(8 * 128 + 10, 1 * 128 + 10)});
    const std::vector<Key> v2 = run(seeded, land, Key{0, 0});
    CHECK(v2.size() == 7 * 6 + 9);
    CHECK(std::set<Key>(v2.begin(), v2.end()).count(island) == 1);

    // A seed in empty sea is visited once and goes no further.
    Plan sea(all, {}, {Key{0, 0}, Key{20, 20}});
    CHECK(run(sea, land, Key{0, 0}).size() == 7 * 6 + 1);

    // Nothing outside the box: a start outside it gives nothing to do.
    Plan outside(all, {}, {scan::tile_of(5000, 0)});
    CHECK(outside.finished() && !outside.next(Key{0, 0}));
}

void test_plan_known_and_area() {
    std::printf("scan: plan (known tiles, area)\n");
    std::set<Key> land;
    for (int y = -3; y <= 3; ++y) {
        for (int x = -3; x <= 3; ++x) land.insert(Key{x, y});
    }
    // Known before: the start tile and its east neighbour have files, one
    // tile is in the empty index.
    std::map<Key, Known> known{{Key{0, 0}, Known::Ground}, {Key{1, 0}, Known::Ground}, {Key{0, 2}, Known::Empty}};
    Plan::Options all;
    all.all = true;
    Plan plan(all, known, {Key{0, 0}});
    CHECK(plan.skipped_ground == 2 && plan.skipped_empty == 0);
    CHECK(plan.queued() == 10);  // the neighbours of both, but not the two themselves
    const std::vector<Key> v = run(plan, land, Key{0, 0});
    const std::set<Key> seen(v.begin(), v.end());
    CHECK(seen.count(Key{0, 0}) == 0 && seen.count(Key{1, 0}) == 0 && seen.count(Key{0, 2}) == 0);
    CHECK(plan.skipped_empty == 1);
    // 9 x 9 (land plus ring) minus the three known.
    CHECK(v.size() == 81 - 3);

    // Area: only tiles touching the circle, nearest the centre first.
    Plan::Options area;
    area.cx = 64;
    area.cy = 64;
    area.radius = 200;
    Plan a(area, {}, {scan::tile_of(64, 64)});
    // The 3 x 3 block (at most 91 m away) and the four tiles 192 m away straight out;
    // the others of the 5 x 5 block are 202 m or more away.
    const size_t inside = 13;
    for (int y = -3; y <= 3; ++y) {
        for (int x = -3; x <= 3; ++x) {
            const bool near_enough =
                (std::abs(x) <= 1 && std::abs(y) <= 1) || (std::abs(x) + std::abs(y) == 2 && (x == 0 || y == 0));
            CHECK(a.allowed(Key{x, y}) == near_enough);
        }
    }
    CHECK(a.allowed_total() == inside);
    std::set<Key> everywhere;
    for (int y = -10; y <= 10; ++y) {
        for (int x = -10; x <= 10; ++x) everywhere.insert(Key{x, y});
    }
    const std::vector<Key> av = run(a, everywhere, Key{0, 0});
    CHECK(av.size() == inside && a.decided() == inside);
    CHECK(av.front() == (Key{0, 0}));
    bool ordered = true;
    for (size_t k = 1; k < av.size(); ++k) {
        ordered &= scan::tile_distance(av[k - 1], 64, 64) <= scan::tile_distance(av[k], 64, 64) + 1e-9;
    }
    CHECK(ordered);
    for (const Key& k : av) CHECK(scan::tile_distance(k, 64, 64) <= 200);

    // A tile given back is visited again later.
    Plan b(area, {}, {Key{0, 0}});
    const auto first = b.next(Key{0, 0});
    CHECK(first && b.queued() == 0);
    b.put_back(*first);
    CHECK(b.queued() == 1 && b.next(Key{0, 0}) == first);
}

void test_heights() {
    std::printf("scan: heights the player is held at\n");
    CHECK(scan::base_for({}, 2.4f) == 2.4f);
    CHECK(scan::base_for({10.0f, 20.0f}, 99.0f) == 15.0f);
    CHECK(scan::base_for({std::nanf(""), 30.0f}, 0.0f) == 30.0f);
    CHECK(scan::base_for({-40.0f}, 0.0f) == 0.0f);  // seabed: held above the sea
    CHECK(scan::base_for({}, std::nanf("")) == 0.0f);
    const std::vector<float> flat = scan::ladder(2.0f);
    // 150 m lower would be below 40, and 40 is within 30 m of 62: left out.
    CHECK(flat.size() == 2 && flat[0] == 62.0f && flat[1] == 212.0f);
    const std::vector<float> hill = scan::ladder(300.0f);
    CHECK(hill.size() == 3 && hill[0] == 360.0f && hill[1] == 510.0f && hill[2] == 210.0f);
    const std::vector<float> low = scan::ladder(0.0f);
    CHECK(low[0] == 60.0f);
    for (float z : low) CHECK(z >= scan::kLowest);
}

void test_state_text() {
    std::printf("scan: scan-state.json\n");
    scan::Report r;
    r.seq = 3;
    r.active = true;
    r.in_world = true;
    r.step = 2;
    r.tiles_total = 16;
    r.tiles_done = 5;
    r.last_tile = Key{-4, 9};
    r.player_moved = true;
    r.tiles_written = 4;
    r.tiles_empty = 1;
    r.queued = 11;
    r.events = 1;
    r.seconds_per_stop = 0.8349;
    r.eta_s = 9;
    r.note = "a \"quoted\" note";
    const std::string text = scan::text_of("2026-12-14T02:05:11Z", r);
    const auto parsed = vmod::json::parse(text);
    CHECK(parsed.ok());
    const vmod::json::Value& v = parsed.value;
    CHECK(v["format"].as_int() == 1 && v["time"].as_str() == "2026-12-14T02:05:11Z" && v["seq"].as_int() == 3);
    CHECK(v["active"].as_bool() && v["in_world"].as_bool() && !v["all"].as_bool() && v["step"].as_num() == 2.0);
    CHECK(v["tiles_total"].as_int() == 16 && v["tiles_done"].as_int() == 5);
    CHECK(v["last_tile"].a.size() == 2 && v["last_tile"].a[0].as_int() == -4 && v["last_tile"].a[1].as_int() == 9);
    CHECK(v.find("stops_total") == nullptr && v.find("stops_done") == nullptr);  // an area scan has no stops
    CHECK(v["player_moved"].as_bool() && v["tiles_written"].as_int() == 4 && v["tiles_empty"].as_int() == 1);
    CHECK(v["queued"].as_int() == 11 && v["events"].as_int() == 1 && v["seconds_per_stop"].as_num() == 0.83);
    CHECK(v["eta_s"].as_int() == 9 && v["note"].as_str() == "a \"quoted\" note");
    CHECK(text.find("\"format\"") < text.find("\"seq\"") && text.find("\"seq\"") < text.find("\"tiles_done\""));
    r.all = true;
    r.stops_total = 120;
    r.stops_done = 3;
    const auto w = vmod::json::parse(scan::text_of("t", r));
    CHECK(w.ok() && w.value["all"].as_bool() && w.value["stops_total"].as_int() == 120 &&
          w.value["stops_done"].as_int() == 3);
    scan::Report none;
    const auto n = vmod::json::parse(scan::text_of("t", none));
    CHECK(n.ok() && n.value["last_tile"].is_null() && !n.value["active"].as_bool() && n.value["eta_s"].as_int() == -1);
    CHECK(scan::text_of("", r) == scan::text_of("", r) && scan::text_of("a", r) != scan::text_of("b", r));
    // Rough time left.
    CHECK(scan::eta_seconds(0, 10, 10, true) == -1);
    CHECK(scan::eta_seconds(2.0, 10, 0, false) == 20);
    CHECK(scan::eta_seconds(2.0, 10, 100, false) == 20);
    CHECK(scan::eta_seconds(2.0, 10, 100, true) == 170);
}

}  // namespace

void test_scan_all() {
    test_tiles();
    test_tile_file();
    test_request();
    test_empty_index();
    test_plan_flood();
    test_plan_known_and_area();
    test_heights();
    test_state_text();
}
