#include "preview.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdio>
#include <memory>
#include <optional>
#include <set>

#include <windows.h>

#include "premises.h"
#include "vmod/json.h"
#include "vmod/log.h"
#include "vmod/native.h"
#include "vmod/util.h"
#include "vmod/world.h"

namespace preview {

namespace {

namespace native = vmod::native;
namespace world = vmod::world;
using vmod::json::Value;

// ---- reading the file -----------------------------------------------------------

/// Three numbers a float can hold.
bool read_vec(const Value& value, Vec& out) {
    if (!value.is_array() || value.a.size() != 3) return false;
    Vec v{0, 0, 0};
    for (size_t k = 0; k < 3; ++k) {
        if (!value.a[k].is_number()) return false;
        const double d = value.a[k].as_num();
        if (!std::isfinite(d) || std::fabs(d) > 1e30) return false;
        v[k] = static_cast<float>(d);
    }
    out = v;
    return true;
}

float length(const Vec& v) { return std::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]); }

/// Why a model name is refused, or an empty text.
std::string model_error(const std::string& model) {
    if (model.empty()) return "no model";
    if (model.size() > kMaxModel) return "the model name is longer than 64 characters";
    for (char c : model) {
        const bool fits = (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '_';
        if (!fits) return "the model name has characters other than a-z 0-9 _";
    }
    return {};
}

Prop read_prop(const Value& value, std::set<std::string>& keys) {
    Prop prop;
    if (!value.is_object()) {
        prop.error = "not an object";
        return prop;
    }
    const Value& key = value["key"];
    if (key.is_string()) prop.key = key.s;
    prop.model = value["model"].as_str();
    const Value& heading = value["heading"];
    if (heading.is_number() && std::isfinite(heading.as_num()) && std::fabs(heading.as_num()) < 1e6) {
        prop.heading = static_cast<float>(heading.as_num());
    }
    if (!key.is_null() && !key.is_string()) prop.error = "\"key\" is not a text";
    else if (prop.key.empty()) prop.error = "no key";
    else if (!keys.insert(prop.key).second) prop.error = "the key is used twice";
    if (prop.error.empty()) prop.error = model_error(prop.model);
    const Value& offset = value["offset"];
    if (prop.error.empty() && !offset.is_null() && !read_vec(offset, prop.offset)) {
        prop.error = "\"offset\" is not three numbers";
    }
    if (prop.error.empty() && length(prop.offset) > kMaxOffset) prop.error = "the offset is more than 500 m away";
    return prop;
}

const Current* find(const std::vector<Current>& list, const std::string& key) {
    for (const Current& c : list) {
        if (c.key == key) return &c;
    }
    return nullptr;
}

}  // namespace

Vec File::at(const Prop& prop) const {
    return {position[0] + prop.offset[0], position[1] + prop.offset[1], position[2] + prop.offset[2]};
}

File parse(std::string_view text) {
    File file;
    const vmod::json::Parsed parsed = vmod::json::parse(text);
    if (!parsed.ok()) {
        file.error = "not JSON: " + parsed.error;
        return file;
    }
    const Value& doc = parsed.value;
    if (!doc.is_object()) {
        file.error = "not a JSON object";
        return file;
    }
    const Value& format = doc["format"];
    if (!format.is_number() || format.as_num() != 1.0) {
        file.error = "\"format\" is not 1";
        return file;
    }
    if (!doc["seq"].is_number()) {
        file.error = "\"seq\" is not a number";
        return file;
    }
    if (!doc["active"].is_bool()) {
        file.error = "\"active\" is not true or false";
        return file;
    }
    file.seq = doc["seq"].as_int();
    file.active = doc["active"].as_bool();
    file.go = doc["go"].as_int(0);
    file.id = doc["id"].as_str();
    const Value& position = doc["position"];
    if (!position.is_null() && !read_vec(position, file.position)) {
        file.error = "\"position\" is not three numbers";
        return file;
    }
    const Value& props = doc["props"];
    if (!props.is_null() && !props.is_array()) {
        file.error = "\"props\" is not a list";
        return file;
    }
    if (file.active && file.id.empty()) {
        file.error = "no \"id\"";
        return file;
    }
    if (file.active && position.is_null()) {
        file.error = "no \"position\"";
        return file;
    }
    std::set<std::string> keys;
    for (size_t k = 0; k < props.a.size(); ++k) {
        if (k == kMaxProps) {
            file.left_out = props.a.size() - kMaxProps;
            break;
        }
        file.props.push_back(read_prop(props.a[k], keys));
    }
    file.ok = true;
    return file;
}

const char* name_of(State state) {
    switch (state) {
        case State::Loading: return "loading";
        case State::Shown: return "shown";
        case State::Failed: return "failed";
    }
    return "loading";
}

bool moved(const Vec& a, const Vec& b) {
    const Vec d{a[0] - b[0], a[1] - b[1], a[2] - b[2]};
    return length(d) > kMoveMetres;
}

std::vector<Op> diff(const std::string& id, const std::vector<Current>& current, const File& wanted) {
    std::vector<Op> removes, spawns, moves;
    auto remove = [&](const Current& c) { removes.push_back({Kind::Remove, c.key, c.model, c.at}); };
    auto spawn = [&](const Prop& p) { spawns.push_back({Kind::Spawn, p.key, p.model, wanted.at(p)}); };
    if (!wanted.active || wanted.id != id) {
        // Not active, or another place: everything goes, and that place comes.
        for (const Current& c : current) remove(c);
        if (wanted.active) {
            for (const Prop& p : wanted.props) {
                if (p.error.empty()) spawn(p);
            }
        }
    } else {
        std::set<std::string> kept;
        for (const Prop& p : wanted.props) {
            if (p.error.empty()) kept.insert(p.key);
        }
        for (const Current& c : current) {
            if (kept.count(c.key) == 0) remove(c);
        }
        for (const Prop& p : wanted.props) {
            if (!p.error.empty()) continue;
            const Current* c = find(current, p.key);
            const Vec at = wanted.at(p);
            if (!c) {
                spawn(p);
            } else if (c->model != p.model || (c->state == State::Failed && moved(c->at, at))) {
                remove(*c);
                spawn(p);
            } else if (c->state != State::Failed && moved(c->at, at)) {
                moves.push_back({Kind::Move, p.key, p.model, at});
            }
        }
    }
    std::vector<Op> ops = std::move(removes);
    ops.insert(ops.end(), spawns.begin(), spawns.end());
    ops.insert(ops.end(), moves.begin(), moves.end());
    return ops;
}

std::string text_of(const std::string& time, const Report& report) {
    int counts[3] = {0, 0, 0};
    Value props = Value::array();
    for (const PropReport& p : report.props) {
        ++counts[static_cast<int>(p.state)];
        Value entry = Value::object();
        entry.set("key", Value::string(p.key));
        entry.set("state", Value::string(name_of(p.state)));
        if (p.state == State::Failed) entry.set("error", Value::string(p.error));
        props.push(std::move(entry));
    }
    Value doc = Value::object();
    doc.set("format", Value::integer(1));
    doc.set("time", Value::string(time));
    doc.set("seq", Value::integer(report.seq));
    doc.set("active", Value::boolean(report.active));
    doc.set("id", Value::string(report.id));
    doc.set("in_world", Value::boolean(report.in_world));
    doc.set("shown", Value::integer(counts[static_cast<int>(State::Shown)]));
    doc.set("loading", Value::integer(counts[static_cast<int>(State::Loading)]));
    doc.set("failed", Value::integer(counts[static_cast<int>(State::Failed)]));
    doc.set("props", std::move(props));
    doc.set("note", Value::string(report.note));
    return vmod::json::dump(doc, 2);
}

// ---- in the game ------------------------------------------------------------------

namespace {

constexpr uint64_t kLookEveryMs = 500;  // a script job asks whether the player is in the world
constexpr uint64_t kNoAnswerMs = 2000;  // a job not run by then: no script runs (menu, loading)
constexpr size_t kMaxAsking = 16;       // props being made at one time

/// A move of a prop (SET_ENTITY_COORDS in a script job).
constexpr int kMoving = 0;
constexpr int kMoved = 1;
constexpr int kNotMoved = 2;
using MoveHandle = std::shared_ptr<std::atomic<int>>;

/// A preview prop the mod has.
struct Tracked {
    std::string key;
    std::string model;
    Vec at{0, 0, 0};            // where it is to stand
    world::SpawnHandle spawn;   // null: not asked for yet
    Vec placed{0, 0, 0};        // where the entity stands, once made
    MoveHandle move;            // a move under way
    Vec moving_to{0, 0, 0};
    bool logged = false;        // its failure is in the log
    float heading = 0;          // degrees wanted
    float turned = 0;           // degrees the entity was last turned to (a new prop stands at 0)
};

/// A prop that is no longer wanted: removed once it is made and still.
struct Leftover {
    world::SpawnHandle spawn;
    MoveHandle move;
};

// All on the estate thread, but for the atomics.
std::filesystem::path g_source;  // preview.json
std::filesystem::path g_state;   // preview-state.json
wchar_t g_exit_file[1024] = {};  // the state file, for DllMain
std::atomic<bool> g_written_once{false};

std::atomic<bool> g_reading{false};
std::atomic<bool> g_in_world{false};
ULONGLONG g_next_look = 0;
ULONGLONG g_asked_at = 0;

ULONGLONG g_next_check = 0;
bool g_present = false;       // preview.json was there at the last look
bool g_stamp_known = false;
uint64_t g_stamp_time = 0;    // its write time and size when it was read
uint64_t g_stamp_size = 0;
bool g_seen = false;          // a preview.json was there since `start`: the state is written
bool g_first_read = true;     // the first good file's "go" never moves the player
int64_t g_last_go = 0;
std::string g_file_error;     // why the file on disk is not used (the last good one is)
std::string g_go_note;
File g_wanted;                // the last good version; not active when none
bool g_dirty = false;         // g_wanted changed since it was applied
std::string g_hidden;         // the owned place whose own props premises took down
bool g_heading_told = false;

std::string g_id;             // the place g_props belong to
std::vector<Tracked> g_props;
std::vector<Leftover> g_leftovers;
std::vector<world::RemovalHandle> g_removals;

ULONGLONG g_written_at = 0;
bool g_any_written = false;
std::string g_written_body;   // the state as last written, without its time
bool g_write_failed = false;

native::Vec3 vec3(const Vec& v) { return native::Vec3{v[0], v[1], v[2]}; }

std::string utc_now() {
    SYSTEMTIME st;
    GetSystemTime(&st);
    char text[32];
    std::snprintf(text, sizeof text, "%04u-%02u-%02uT%02u:%02u:%02uZ", st.wYear, st.wMonth, st.wDay, st.wHour,
                  st.wMinute, st.wSecond);
    return text;
}

/// In a script job, on a game thread: no files, no log.
void read_player() {
    const auto ped = world::player_ped();
    const auto at = ped ? world::entity_position(*ped) : std::nullopt;
    g_in_world = at && (at->x != 0 || at->y != 0 || at->z != 0);
    g_reading = false;
}

/// Whether the player is in the world, asked now and then (as live.cpp does).
void look() {
    const ULONGLONG now = GetTickCount64();
    if (!native::runner_started()) {
        g_in_world = false;
        return;
    }
    if (g_reading.load()) {
        if (now - g_asked_at >= kNoAnswerMs) g_in_world = false;
        return;
    }
    if (now < g_next_look) return;
    g_next_look = now + kLookEveryMs;
    g_reading = true;
    g_asked_at = now;
    if (!native::run_in_script(read_player)) {
        g_reading = false;
        g_in_world = false;
    }
}

State state_of(const Tracked& t) {
    if (!t.spawn) return State::Loading;
    switch (t.spawn->state.load()) {
        case world::State::Done: return State::Shown;
        case world::State::Failed: return State::Failed;
        default: return State::Loading;
    }
}

/// The prop is no longer wanted: what the game made of it goes.
void let_go(const Tracked& t) {
    if (t.spawn && t.spawn->state.load() != world::State::Failed) g_leftovers.push_back({t.spawn, t.move});
}

void go_to_place(const File& file) {
    if (!g_in_world.load()) {
        g_go_note = "the player was not moved: not in the world";
        VLOG("preview: \"go\" %lld: the player is not in the world and is not moved", static_cast<long long>(file.go));
        return;
    }
    g_go_note.clear();
    VLOG("preview: \"go\" %lld: the player is moved to %s", static_cast<long long>(file.go), file.id.c_str());
    if (!premises::go_to("the preview of " + file.id, file.position)) g_go_note = "the player could not be moved";
}

/// A new version of what is wanted (`from_file`: read; else the file is gone).
void take(File file, bool from_file) {
    if (from_file) {
        if (g_first_read) {
            g_first_read = false;
            g_last_go = file.go;
        } else if (file.go != g_last_go) {
            g_last_go = file.go;
            if (file.go != 0 && file.active) go_to_place(file);
        }
    }
    if (file.active != g_wanted.active || file.id != g_wanted.id) {
        if (file.active) VLOG("preview: the editor previews %s (%zu prop(s))", file.id.c_str(), file.props.size());
        else VLOG("preview: no preview (%s)", from_file ? "\"active\": false" : "preview.json is gone");
    }
    if (file.active && !g_heading_told) {
        for (const Prop& p : file.props) {
            if (p.heading == 0) continue;
            if (!world::bound("SET_ENTITY_HEADING").ok()) {
                VLOG("preview: the props' \"heading\" is not applied: SET_ENTITY_HEADING is not bound in this build");
            }
            g_heading_told = true;
            break;
        }
    }
    // The saved props of an owned place must not stand twice.
    const std::string hide = file.active ? file.id : std::string();
    if (!g_hidden.empty() && g_hidden != hide) premises::show(g_hidden);
    if (!hide.empty()) premises::hide(hide);  // again each time: the place may have been bought meanwhile
    g_hidden = hide;
    g_wanted = std::move(file);
    g_dirty = true;
}

void check_file() {
    WIN32_FILE_ATTRIBUTE_DATA data;
    if (!GetFileAttributesExW(g_source.c_str(), GetFileExInfoStandard, &data)) {
        if (g_present) {
            g_present = false;
            g_stamp_known = false;
            g_file_error.clear();
            File none;
            none.ok = true;
            none.seq = g_wanted.seq;
            take(std::move(none), false);
        }
        return;
    }
    const uint64_t time = (static_cast<uint64_t>(data.ftLastWriteTime.dwHighDateTime) << 32) |
                          data.ftLastWriteTime.dwLowDateTime;
    const uint64_t size = (static_cast<uint64_t>(data.nFileSizeHigh) << 32) | data.nFileSizeLow;
    g_present = true;
    g_seen = true;
    if (g_stamp_known && time == g_stamp_time && size == g_stamp_size) return;
    const auto text = vmod::read_file(g_source);
    if (!text) return;  // being replaced: the next look reads it
    g_stamp_known = true;
    g_stamp_time = time;
    g_stamp_size = size;
    File file = parse(*text);
    if (!file.ok) {
        if (file.error != g_file_error) VWARN("preview: preview.json is not used: %s", file.error.c_str());
        g_file_error = file.error;
        return;
    }
    g_file_error.clear();
    take(std::move(file), true);
}

/// What changed in the file becomes changes of the tracked props; the world
/// itself is asked by `work`.
void apply() {
    if (!g_dirty) return;
    g_dirty = false;
    std::vector<Current> current;
    current.reserve(g_props.size());
    for (const Tracked& t : g_props) current.push_back({t.key, t.model, t.at, state_of(t)});
    for (const Op& op : diff(g_id, current, g_wanted)) {
        auto it = std::find_if(g_props.begin(), g_props.end(), [&](const Tracked& t) { return t.key == op.key; });
        switch (op.kind) {
            case Kind::Remove:
                if (it != g_props.end()) {
                    let_go(*it);
                    g_props.erase(it);
                }
                break;
            case Kind::Spawn: {
                Tracked t;
                t.key = op.key;
                t.model = op.model;
                t.at = op.at;
                g_props.push_back(std::move(t));
                break;
            }
            case Kind::Move:
                if (it != g_props.end()) it->at = op.at;
                break;
        }
    }
    // The turn is not part of the diff: it is carried over by key.
    if (g_wanted.active) {
        for (const Prop& p : g_wanted.props) {
            for (Tracked& t : g_props) {
                if (t.key == p.key) t.heading = p.heading;
            }
        }
    }
    g_id = g_wanted.active ? g_wanted.id : std::string();
}

/// In the world: props asked for, moved, and removed.
void work() {
    size_t asking = 0;
    for (const Tracked& t : g_props) asking += t.spawn && !t.spawn->finished() ? 1 : 0;
    for (Tracked& t : g_props) {
        if (!t.spawn) {
            if (asking >= kMaxAsking) continue;
            t.spawn = world::spawn_object(t.model, 0, vec3(t.at));
            t.placed = t.at;
            t.turned = 0;
            ++asking;
            continue;
        }
        const world::State state = t.spawn->state.load();
        if (state == world::State::Failed) {
            if (!t.logged) {
                t.logged = true;
                VWARN("preview: %s (%s) could not be put up: %s", t.key.c_str(), t.model.c_str(),
                      t.spawn->error.c_str());
            }
            continue;
        }
        if (state != world::State::Done) continue;
        if (t.move) {
            const int result = t.move->load();
            if (result == kMoving) continue;
            t.move.reset();
            if (result == kMoved) {
                t.placed = t.moving_to;
                t.turned = 0;  // turned again below, in case the move reset it
            } else {
                // SET_ENTITY_COORDS could not be called: made again where it is wanted.
                VWARN("preview: %s (%s) could not be moved: it is made again", t.key.c_str(), t.model.c_str());
                g_leftovers.push_back({t.spawn, nullptr});
                t.spawn.reset();
                continue;
            }
        }
        if (t.heading != t.turned && world::bound("SET_ENTITY_HEADING").ok()) {
            const native::Entity turning = t.spawn->entity;
            const float radians = t.heading * 3.14159265358979f / 180.0f;
            if (native::run_in_script([turning, radians] { world::set_entity_heading(turning, radians); })) {
                t.turned = t.heading;
            }
        }
        if (!moved(t.at, t.placed)) continue;
        auto result = std::make_shared<std::atomic<int>>(kMoving);
        const native::Entity entity = t.spawn->entity;
        const native::Vec3 to = vec3(t.at);
        const bool queued = native::run_in_script(
            [entity, to, result] { result->store(world::set_entity_position(entity, to) ? kMoved : kNotMoved); });
        if (queued) {
            t.move = result;
            t.moving_to = t.at;
        }
    }
    for (auto it = g_leftovers.begin(); it != g_leftovers.end();) {
        // Not while a move of it may still run, nor before the game made it.
        if ((it->move && it->move->load() == kMoving) || !it->spawn->finished()) {
            ++it;
            continue;
        }
        if (it->spawn->state.load() == world::State::Done) g_removals.push_back(world::remove(it->spawn->entity));
        it = g_leftovers.erase(it);
    }
    for (auto it = g_removals.begin(); it != g_removals.end();) {
        if (!(*it)->finished()) {
            ++it;
            continue;
        }
        if ((*it)->state.load() != world::State::Done) {
            VWARN("preview: a prop could not be removed: %s", (*it)->error.c_str());
        }
        it = g_removals.erase(it);
    }
}

Report make_report() {
    Report r;
    r.seq = g_wanted.seq;
    r.active = g_wanted.active;
    r.id = g_wanted.id;
    r.in_world = g_in_world.load();
    if (g_wanted.active) {
        for (const Prop& p : g_wanted.props) {
            PropReport pr;
            pr.key = p.key;
            if (!p.error.empty()) {
                pr.state = State::Failed;
                pr.error = p.error;
            } else {
                auto it = std::find_if(g_props.begin(), g_props.end(), [&](const Tracked& t) { return t.key == p.key; });
                if (it != g_props.end()) {
                    pr.state = state_of(*it);
                    if (pr.state == State::Failed) pr.error = it->spawn->error.empty() ? "not made" : it->spawn->error;
                }
            }
            r.props.push_back(std::move(pr));
        }
    }
    std::vector<std::string> notes;
    if (!g_file_error.empty()) notes.push_back("preview.json is not used: " + g_file_error);
    if (!r.in_world) {
        notes.push_back(native::runner_started() ? "the player is not in the world: the props are asked for once they are"
                                                 : "the mod's world side is not up: no props can be shown");
    }
    if (g_wanted.active && g_wanted.left_out) {
        notes.push_back(std::to_string(g_wanted.left_out) + " prop(s) past the first " + std::to_string(kMaxProps) +
                        " left out");
    }
    if (!g_go_note.empty()) notes.push_back(g_go_note);
    for (const std::string& n : notes) r.note += (r.note.empty() ? "" : "; ") + n;
    return r;
}

void write_state() {
    if (!g_seen) return;
    const Report report = make_report();
    const std::string body = text_of("", report);
    const ULONGLONG now = GetTickCount64();
    if (g_any_written && (body == g_written_body || now - g_written_at < kMinGapMs)) return;
    g_any_written = true;
    g_written_at = now;
    if (vmod::write_file_atomic(g_state, text_of(utc_now(), report))) {
        g_written_body = body;
        g_written_once = true;
        g_write_failed = false;
    } else if (!g_write_failed) {
        VWARN("preview: %s could not be written", vmod::narrow(g_state.wstring()).c_str());
        g_write_failed = true;
    }
}

}  // namespace

void start(const std::filesystem::path& folder) {
    g_source = folder / L"preview.json";
    g_state = folder / L"preview-state.json";
    const std::wstring wide = g_state.wstring();
    if (wide.size() < std::size(g_exit_file)) std::copy(wide.c_str(), wide.c_str() + wide.size() + 1, g_exit_file);
    g_next_look = g_next_check = 0;
    g_present = g_stamp_known = g_seen = false;
    g_first_read = true;
    g_last_go = 0;
    g_file_error.clear();
    g_go_note.clear();
    g_wanted = File{};
    g_dirty = false;
    g_hidden.clear();
    g_id.clear();
    g_props.clear();
    g_leftovers.clear();
    g_removals.clear();
    g_any_written = false;
    g_written_body.clear();
    // A state file a run before this one left behind says nothing of this one.
    std::error_code ec;
    std::filesystem::remove(g_state, ec);
    VLOG("preview: the editor's preview is read from %s", vmod::narrow(g_source.wstring()).c_str());
}

void tick() {
    if (g_source.empty()) return;
    look();
    const ULONGLONG now = GetTickCount64();
    if (now >= g_next_check) {
        g_next_check = now + kCheckEveryMs;
        check_file();
    }
    apply();
    if (g_in_world.load() && native::runner_started()) work();
    write_state();
}

void stop(unsigned timeout_ms) {
    if (g_source.empty()) return;
    if (!g_hidden.empty()) premises::show(g_hidden);
    g_hidden.clear();
    for (const Tracked& t : g_props) let_go(t);
    g_props.clear();
    if (native::runner_started() && (!g_leftovers.empty() || !g_removals.empty())) {
        std::vector<world::RemovalHandle> removals = std::move(g_removals);
        g_removals.clear();
        const ULONGLONG deadline = GetTickCount64() + timeout_ms;
        // Each goes once it is made and no move of it runs; then they are waited for.
        while (GetTickCount64() < deadline) {
            for (auto it = g_leftovers.begin(); it != g_leftovers.end();) {
                if ((it->move && it->move->load() == kMoving) || !it->spawn->finished()) {
                    ++it;
                    continue;
                }
                if (it->spawn->state.load() == world::State::Done) removals.push_back(world::remove(it->spawn->entity));
                it = g_leftovers.erase(it);
            }
            const bool all_done = std::all_of(removals.begin(), removals.end(),
                                              [](const world::RemovalHandle& r) { return r->finished(); });
            if (g_leftovers.empty() && all_done) break;
            native::flush_trace();
            Sleep(20);
        }
        size_t removed = 0;
        for (const auto& removal : removals) removed += removal->state.load() == world::State::Done ? 1 : 0;
        if (removed == removals.size() && g_leftovers.empty()) {
            VLOG("preview: %zu prop(s) removed", removed);
        } else {
            VWARN("preview: %zu of %zu prop(s) removed, %zu not made yet; the rest stay in the world", removed,
                  removals.size(), g_leftovers.size());
        }
    } else if (!g_leftovers.empty() || !g_removals.empty()) {
        VWARN("preview: the native runner is not up: %zu prop(s) stay in the world", g_leftovers.size());
    }
    g_leftovers.clear();
    g_removals.clear();
    std::error_code ec;
    std::filesystem::remove(g_state, ec);
    std::filesystem::path tmp = g_state;
    tmp += L".tmp";
    std::filesystem::remove(tmp, ec);
    if (g_written_once.exchange(false)) VLOG("preview: %s removed", vmod::narrow(g_state.filename().wstring()).c_str());
    g_exit_file[0] = L'\0';
    g_source.clear();
}

void remove_at_exit() {
    if (g_exit_file[0] && g_written_once.load()) DeleteFileW(g_exit_file);
}

}  // namespace preview
