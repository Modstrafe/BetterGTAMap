// Unit tests of the editor's live preview (docs/LIVE-PREVIEW.md): reading
// preview.json, what a new version of it asks of the world, and the text of
// preview-state.json. No game.
#include <cstdio>
#include <string>
#include <vector>

#include "preview.h"
#include "vmod/json.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "preview_tests.cpp: " #expr, __LINE__)

using preview::Current;
using preview::File;
using preview::Kind;
using preview::Op;
using preview::State;

const char* const kGood = R"({
  "format": 1,
  "seq": 17,
  "active": true,
  "id": "workshop-yard",
  "position": [1234.5, -678.9, 21.3],
  "go": 3,
  "props": [
    { "key": "7", "model": "prop_am_table_dining_01a", "offset": [1.5, 0.0, -1.0], "heading": 90.0 },
    { "key": "8", "model": "prop_chair_01" }
  ]
})";

/// A file of the given props (each a JSON object's text).
std::string file_of(const std::vector<std::string>& props, const char* head = nullptr) {
    std::string text = head ? head : R"({"format": 1, "seq": 1, "active": true, "id": "p", "position": [0, 0, 0], "props": [)";
    for (size_t k = 0; k < props.size(); ++k) text += (k ? ", " : "") + props[k];
    return text + "]}";
}

std::string only_error(const std::string& prop) {
    const File f = preview::parse(file_of({prop}));
    return f.ok && f.props.size() == 1 ? f.props[0].error : "(the file failed)";
}

void test_parse() {
    std::printf("preview: parse\n");
    const File f = preview::parse(kGood);
    CHECK(f.ok && f.error.empty());
    CHECK(f.seq == 17 && f.active && f.id == "workshop-yard" && f.go == 3);
    CHECK(f.position[0] == 1234.5f && f.position[1] == -678.9f && f.position[2] == 21.3f);
    CHECK(f.props.size() == 2 && f.left_out == 0);
    CHECK(f.props[0].key == "7" && f.props[0].model == "prop_am_table_dining_01a" && f.props[0].error.empty());
    CHECK(f.props[0].offset[0] == 1.5f && f.props[0].offset[2] == -1.0f && f.props[0].heading == 90.0f);
    const preview::Vec at = f.at(f.props[0]);
    CHECK(at[0] == 1234.5f + 1.5f && at[1] == -678.9f && at[2] == 21.3f - 1.0f);
    CHECK(f.props[1].offset[0] == 0 && f.props[1].offset[1] == 0 && f.props[1].offset[2] == 0 &&
          f.props[1].heading == 0 && f.props[1].error.empty());

    // Not active: the rest may be missing.
    const File off = preview::parse(R"({"format": 1, "seq": 4, "active": false})");
    CHECK(off.ok && !off.active && off.seq == 4 && off.props.empty() && off.go == 0);
    // A lower seq is a new editor session: taken as it is.
    CHECK(preview::parse(R"({"format": 1, "seq": 0, "active": false})").ok);

    // The file is ignored.
    CHECK(!preview::parse("{ not json").ok && preview::parse("{ not json").error.find("not JSON") == 0);
    CHECK(!preview::parse("[1, 2]").ok);
    CHECK(!preview::parse(R"({"format": 2, "seq": 1, "active": false})").ok);
    CHECK(!preview::parse(R"({"seq": 1, "active": false})").ok);
    CHECK(!preview::parse(R"({"format": "1", "seq": 1, "active": false})").ok);
    CHECK(!preview::parse(R"({"format": 1, "active": false})").ok);
    CHECK(!preview::parse(R"({"format": 1, "seq": 1})").ok);
    CHECK(!preview::parse(R"({"format": 1, "seq": 1, "active": true, "position": [0, 0, 0]})").ok);  // no id
    CHECK(!preview::parse(R"({"format": 1, "seq": 1, "active": true, "id": "p"})").ok);  // no position
    CHECK(!preview::parse(R"({"format": 1, "seq": 1, "active": true, "id": "p", "position": [0, 0]})").ok);
    CHECK(!preview::parse(R"({"format": 1, "seq": 1, "active": true, "id": "p", "position": [0, 0, 0], "props": {}})").ok);
    CHECK(preview::parse(R"({"format": 1, "seq": 1, "active": true, "id": "p", "position": [0, 0, 0]})").ok);

    // A bad prop fails alone, with a reason; the others stay.
    const File mixed = preview::parse(file_of({R"({"key": "a", "model": "Prop_A"})", R"({"key": "b", "model": "prop_b"})"}));
    CHECK(mixed.ok && mixed.props.size() == 2 && !mixed.props[0].error.empty() && mixed.props[1].error.empty());
    CHECK(only_error(R"({"key": "a", "model": "prop_a"})").empty());
    CHECK(only_error(R"({"key": "a", "model": "prop a"})").find("a-z 0-9 _") != std::string::npos);
    CHECK(only_error(R"({"key": "a", "model": "prop-a"})").find("a-z 0-9 _") != std::string::npos);
    CHECK(only_error(R"({"key": "a"})") == "no model");
    CHECK(only_error(R"({"model": "prop_a"})") == "no key");
    CHECK(only_error(R"({"key": 7, "model": "prop_a"})").find("key") != std::string::npos);
    CHECK(only_error("12").find("object") != std::string::npos);
    const std::string m64(64, 'm');
    CHECK(only_error(R"({"key": "a", "model": ")" + m64 + "\"}").empty());
    CHECK(only_error(R"({"key": "a", "model": ")" + m64 + "m\"}").find("64") != std::string::npos);
    CHECK(only_error(R"({"key": "a", "model": "p", "offset": [500, 0, 0]})").empty());
    CHECK(only_error(R"({"key": "a", "model": "p", "offset": [300, 300, 300]})").find("500") != std::string::npos);
    CHECK(only_error(R"({"key": "a", "model": "p", "offset": [0, 0, -500.5]})").find("500") != std::string::npos);
    CHECK(only_error(R"({"key": "a", "model": "p", "offset": [0, 0]})").find("offset") != std::string::npos);
    CHECK(only_error(R"({"key": "a", "model": "p", "offset": [0, "x", 0]})").find("offset") != std::string::npos);
    const File twice = preview::parse(file_of({R"({"key": "a", "model": "p"})", R"({"key": "a", "model": "q"})"}));
    CHECK(twice.ok && twice.props.size() == 2 && twice.props[0].error.empty() &&
          twice.props[1].error.find("twice") != std::string::npos);

    // At most 200 props; the rest is counted.
    std::vector<std::string> many;
    for (int k = 0; k < 205; ++k) many.push_back(R"({"key": "k)" + std::to_string(k) + R"(", "model": "p"})");
    const File big = preview::parse(file_of(many));
    CHECK(big.ok && big.props.size() == preview::kMaxProps && big.left_out == 5);
    CHECK(big.props.back().key == "k199");
}

Current up(const char* key, const char* model, preview::Vec at, State state = State::Shown) {
    Current c;
    c.key = key;
    c.model = model;
    c.at = at;
    c.state = state;
    return c;
}

int count(const std::vector<Op>& ops, Kind kind) {
    int n = 0;
    for (const Op& op : ops) n += op.kind == kind ? 1 : 0;
    return n;
}

const Op* op_of(const std::vector<Op>& ops, Kind kind, const char* key) {
    for (const Op& op : ops) {
        if (op.kind == kind && op.key == key) return &op;
    }
    return nullptr;
}

void test_diff() {
    std::printf("preview: diff\n");
    const char* head = R"({"format": 1, "seq": 2, "active": true, "id": "p", "position": [10, 20, 30], "props": [)";
    const File f = preview::parse(file_of({R"({"key": "a", "model": "prop_a", "offset": [1, 0, 0]})",
                                           R"({"key": "b", "model": "prop_b", "offset": [0, 2, 0]})",
                                           R"({"key": "c", "model": "Bad"})"},
                                          head));
    CHECK(f.ok && f.props.size() == 3);

    // Nothing up yet: the two good props are asked for, the bad one is not.
    std::vector<Op> ops = preview::diff("", {}, f);
    CHECK(ops.size() == 2 && count(ops, Kind::Spawn) == 2);
    const Op* a = op_of(ops, Kind::Spawn, "a");
    CHECK(a && a->model == "prop_a" && a->at[0] == 11 && a->at[1] == 20 && a->at[2] == 30);

    // Everything where it is: nothing to do.
    std::vector<Current> now{up("a", "prop_a", {11, 20, 30}), up("b", "prop_b", {10, 22, 30}, State::Loading)};
    CHECK(preview::diff("p", now, f).empty());

    // Moved less than 1 mm: nothing; more: a move, not a rebuild.
    now[0].at = {11.0005f, 20, 30};
    CHECK(preview::diff("p", now, f).empty());
    now[0].at = {11.01f, 20, 30};
    ops = preview::diff("p", now, f);
    CHECK(ops.size() == 1 && ops[0].kind == Kind::Move && ops[0].key == "a" && ops[0].at[0] == 11);
    now[0].at = {11, 20, 30};

    // A new model: removed and asked for again.
    now[1].model = "prop_old";
    ops = preview::diff("p", now, f);
    CHECK(ops.size() == 2 && ops[0].kind == Kind::Remove && ops[0].key == "b" && ops[1].kind == Kind::Spawn &&
          ops[1].key == "b" && ops[1].model == "prop_b");
    now[1].model = "prop_b";

    // A key no longer in the file, and one whose prop is now in error: removed.
    now.push_back(up("gone", "prop_x", {0, 0, 0}));
    now.push_back(up("c", "prop_c", {10, 20, 30}));
    ops = preview::diff("p", now, f);
    CHECK(ops.size() == 2 && op_of(ops, Kind::Remove, "gone") && op_of(ops, Kind::Remove, "c"));
    now.resize(2);

    // A failed prop is not asked for again as long as nothing changed; when moved it is.
    now[0].state = State::Failed;
    CHECK(preview::diff("p", now, f).empty());
    now[0].at = {50, 50, 50};
    ops = preview::diff("p", now, f);
    CHECK(ops.size() == 2 && ops[0].kind == Kind::Remove && ops[1].kind == Kind::Spawn && ops[1].key == "a");
    now[0].at = {11, 20, 30};
    now[0].state = State::Shown;

    // Another place: everything goes, and the new place comes.
    ops = preview::diff("other", now, f);
    CHECK(ops.size() == 4 && count(ops, Kind::Remove) == 2 && count(ops, Kind::Spawn) == 2);
    CHECK(ops[0].kind == Kind::Remove && ops[1].kind == Kind::Remove);

    // Not active, or no file: everything goes.
    const File off = preview::parse(R"({"format": 1, "seq": 3, "active": false, "id": "p"})");
    ops = preview::diff("p", now, off);
    CHECK(ops.size() == 2 && count(ops, Kind::Remove) == 2);
    CHECK(preview::diff("p", now, File{}).size() == 2);
    CHECK(preview::diff("", {}, File{}).empty());

    // An empty place: what was up goes.
    const File empty = preview::parse(file_of({}, head));
    CHECK(empty.ok && empty.props.empty());
    ops = preview::diff("p", now, empty);
    CHECK(ops.size() == 2 && count(ops, Kind::Remove) == 2);

    CHECK(!preview::moved({0, 0, 0}, {0.0009f, 0, 0}) && preview::moved({0, 0, 0}, {0, 0, 0.0011f}));
}

void test_state_text() {
    std::printf("preview: state text\n");
    preview::Report r;
    r.seq = 17;
    r.active = true;
    r.id = "workshop-yard";
    r.in_world = true;
    r.props.push_back({"7", State::Shown, ""});
    r.props.push_back({"8", State::Loading, ""});
    r.props.push_back({"9", State::Failed, "no model"});
    r.note = "a \"quoted\" note";
    const std::string text = preview::text_of("2026-12-13T21:05:11Z", r);
    const auto parsed = vmod::json::parse(text);
    CHECK(parsed.ok());
    const vmod::json::Value& v = parsed.value;
    CHECK(v["format"].as_int() == 1 && v["time"].as_str() == "2026-12-13T21:05:11Z" && v["seq"].as_int() == 17);
    CHECK(v["active"].as_bool() && v["id"].as_str() == "workshop-yard" && v["in_world"].as_bool());
    CHECK(v["shown"].as_int() == 1 && v["loading"].as_int() == 1 && v["failed"].as_int() == 1);
    CHECK(v["props"].a.size() == 3 && v["props"].a[0]["key"].as_str() == "7" &&
          v["props"].a[0]["state"].as_str() == "shown" && v["props"].a[0].find("error") == nullptr);
    CHECK(v["props"].a[1]["state"].as_str() == "loading");
    CHECK(v["props"].a[2]["state"].as_str() == "failed" && v["props"].a[2]["error"].as_str() == "no model");
    CHECK(v["note"].as_str() == "a \"quoted\" note");
    CHECK(text.find("\"format\"") < text.find("\"time\"") && text.find("\"time\"") < text.find("\"seq\""));

    preview::Report none;
    none.seq = 4;
    const auto out = vmod::json::parse(preview::text_of("t", none));
    CHECK(out.ok() && !out.value["active"].as_bool() && !out.value["in_world"].as_bool() &&
          out.value["props"].is_array() && out.value["props"].a.empty() && out.value["seq"].as_int() == 4 &&
          out.value["note"].as_str().empty());
    // The time alone makes no difference to what is compared before a write.
    CHECK(preview::text_of("", r) == preview::text_of("", r) && preview::text_of("a", r) != preview::text_of("b", r));
}

}  // namespace

void test_preview_all() {
    test_parse();
    test_diff();
    test_state_text();
}
