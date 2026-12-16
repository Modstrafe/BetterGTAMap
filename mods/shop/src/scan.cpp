#include "scan.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <memory>
#include <mutex>
#include <numeric>

#include <windows.h>

#include "vmod/json.h"
#include "vmod/log.h"
#include "vmod/native.h"
#include "vmod/util.h"
#include "vmod/world.h"

namespace scan {

using vmod::json::Value;

// ---- tiles ---------------------------------------------------------------------------

Key tile_of(double x, double y) {
    return Key{static_cast<int>(std::floor(x / kTile)), static_cast<int>(std::floor(y / kTile))};
}

std::string file_name(Key key) { return "t_" + std::to_string(key.ix) + "_" + std::to_string(key.iy) + ".vmt"; }

namespace {

std::optional<int> parse_whole(std::string_view text) {
    if (text.empty() || text.size() > 10) return std::nullopt;
    size_t k = 0;
    bool minus = false;
    if (text[0] == '-') {
        minus = true;
        k = 1;
        if (text.size() == 1) return std::nullopt;
    }
    int64_t v = 0;
    for (; k < text.size(); ++k) {
        if (text[k] < '0' || text[k] > '9') return std::nullopt;
        v = v * 10 + (text[k] - '0');
    }
    if (v > 1000000) return std::nullopt;
    return static_cast<int>(minus ? -v : v);
}

}  // namespace

std::optional<Key> parse_file_name(std::string_view name) {
    if (name.size() < 8 || name.substr(0, 2) != "t_" || name.substr(name.size() - 4) != ".vmt") return std::nullopt;
    const std::string_view rest = name.substr(2, name.size() - 6);
    // The first number may be negative: the "_" after its first character.
    const size_t cut = rest.find('_', 1);
    if (cut == std::string_view::npos) return std::nullopt;
    const auto ix = parse_whole(rest.substr(0, cut));
    const auto iy = parse_whole(rest.substr(cut + 1));
    if (!ix || !iy) return std::nullopt;
    return Key{*ix, *iy};
}

std::array<double, 2> origin(Key key) { return {key.ix * kTile, key.iy * kTile}; }

double tile_distance(Key key, double x, double y) {
    const auto o = origin(key);
    const double dx = std::max({o[0] - x, x - (o[0] + kTile), 0.0});
    const double dy = std::max({o[1] - y, y - (o[1] + kTile), 0.0});
    return std::sqrt(dx * dx + dy * dy);
}

bool in_box(Key key, const Box& box) {
    const auto o = origin(key);
    return o[0] < box.x1 && o[0] + kTile > box.x0 && o[1] < box.y1 && o[1] + kTile > box.y0;
}

int samples_for(float step) { return static_cast<int>(std::lround(kTile / step)) + 1; }

std::string tile_bytes(Key key, float step, const std::vector<float>& heights) {
    const int n = samples_for(step);
    const size_t count = static_cast<size_t>(n) * static_cast<size_t>(n);
    std::string out;
    out.reserve(32 + count * 4);
    auto put = [&out](const void* p, size_t size) { out.append(static_cast<const char*>(p), size); };
    out.append("VMT1", 4);
    const uint32_t n32 = static_cast<uint32_t>(n);
    const float reserved = 0.0f;
    const auto o = origin(key);
    put(&n32, 4);
    put(&step, 4);
    put(&reserved, 4);
    put(&o[0], 8);
    put(&o[1], 8);
    const float none = std::nanf("");
    for (size_t k = 0; k < count; ++k) {
        const float h = k < heights.size() ? heights[k] : none;
        put(&h, 4);
    }
    return out;
}

std::optional<float> step_for_size(uint64_t file_size) {
    if (file_size < 32 + 4 * 4 || (file_size - 32) % 4 != 0) return std::nullopt;
    const uint64_t count = (file_size - 32) / 4;
    const uint64_t n = static_cast<uint64_t>(std::llround(std::sqrt(static_cast<double>(count))));
    if (n < 2 || n > 1025 || n * n != count) return std::nullopt;
    return static_cast<float>(kTile / static_cast<double>(n - 1));
}

std::optional<float> median(std::vector<float> values) {
    values.erase(std::remove_if(values.begin(), values.end(), [](float v) { return !std::isfinite(v); }), values.end());
    if (values.empty()) return std::nullopt;
    const size_t mid = values.size() / 2;
    std::nth_element(values.begin(), values.begin() + static_cast<std::ptrdiff_t>(mid), values.end());
    return values[mid];
}

std::optional<TileInfo> read_tile(std::string_view bytes) {
    if (bytes.size() < 32 || bytes.substr(0, 4) != "VMT1") return std::nullopt;
    uint32_t n = 0;
    float step = 0;
    double x0 = 0, y0 = 0;
    std::memcpy(&n, bytes.data() + 4, 4);
    std::memcpy(&step, bytes.data() + 8, 4);
    std::memcpy(&x0, bytes.data() + 16, 8);
    std::memcpy(&y0, bytes.data() + 24, 8);
    if (n < 2 || n > 1025 || !std::isfinite(step) || std::fabs((n - 1) * static_cast<double>(step) - kTile) > 0.01) {
        return std::nullopt;
    }
    if (!std::isfinite(x0) || !std::isfinite(y0)) return std::nullopt;
    const size_t count = static_cast<size_t>(n) * n;
    if (bytes.size() != 32 + count * 4) return std::nullopt;
    std::vector<float> heights(count);
    std::memcpy(heights.data(), bytes.data() + 32, count * 4);
    TileInfo info;
    info.key = tile_of(x0 + 1.0, y0 + 1.0);
    info.n = static_cast<int>(n);
    info.step = step;
    for (float h : heights) info.answered += std::isfinite(h) ? 1 : 0;
    info.level = median(std::move(heights)).value_or(0.0f);
    return info;
}

// ---- scan.json -----------------------------------------------------------------------

namespace {

bool finite_pair(const Value& v, std::array<double, 2>& out) {
    if (!v.is_array() || v.a.size() != 2 || !v.a[0].is_number() || !v.a[1].is_number()) return false;
    const double x = v.a[0].as_num(), y = v.a[1].as_num();
    if (!std::isfinite(x) || !std::isfinite(y) || std::fabs(x) > 1e6 || std::fabs(y) > 1e6) return false;
    out = {x, y};
    return true;
}

bool absolute_path(const std::string& p) {
    return (p.size() >= 3 && ((p[0] >= 'A' && p[0] <= 'Z') || (p[0] >= 'a' && p[0] <= 'z')) && p[1] == ':' &&
            (p[2] == '\\' || p[2] == '/')) ||
           (p.size() >= 3 && p[0] == '\\' && p[1] == '\\');
}

}  // namespace

Request parse(std::string_view text) {
    Request r;
    const vmod::json::Parsed parsed = vmod::json::parse(text);
    if (!parsed.ok()) {
        r.error = "not JSON: " + parsed.error;
        return r;
    }
    const Value& doc = parsed.value;
    if (!doc.is_object()) {
        r.error = "not a JSON object";
        return r;
    }
    if (!doc["format"].is_number() || doc["format"].as_num() != 1.0) {
        r.error = "\"format\" is not 1";
        return r;
    }
    if (!doc["seq"].is_number()) {
        r.error = "\"seq\" is not a number";
        return r;
    }
    if (!doc["active"].is_bool()) {
        r.error = "\"active\" is not true or false";
        return r;
    }
    r.seq = doc["seq"].as_int();
    r.active = doc["active"].as_bool();
    r.all = doc["all"].as_bool(false);
    r.cache = doc["cache"].as_str();
    if (const Value* pf = doc.find("per_frame"); pf && pf->is_number()) {
        r.per_frame = static_cast<int>(std::clamp<int64_t>(pf->as_int(), 64, 4096));
    }
    if (!r.active) {
        r.ok = true;  // a stop needs nothing else
        return r;
    }
    if (r.cache.empty()) {
        r.error = "no \"cache\" (the tile folder)";
        return r;
    }
    if (!absolute_path(r.cache)) {
        r.error = "\"cache\" is not a full path";
        return r;
    }
    std::array<double, 2> c{0, 0};
    if (!finite_pair(doc["center"], c)) {
        r.error = "\"center\" is not two numbers";
        return r;
    }
    r.cx = c[0];
    r.cy = c[1];
    const Value& step = doc["step"];
    if (!step.is_number() || (step.as_num() != 1.0 && step.as_num() != 2.0 && step.as_num() != 4.0)) {
        r.error = "\"step\" is not 1, 2 or 4";
        return r;
    }
    r.step = static_cast<float>(step.as_num());
    const Value& radius = doc["radius"];
    if (!r.all) {
        if (!radius.is_number() || !(radius.as_num() > 0) || radius.as_num() > kMaxRadius) {
            r.error = "\"radius\" is not above 0 and at most 1024";
            return r;
        }
    }
    r.radius = radius.as_num(0.0);
    const Value& seeds = doc["seeds"];
    if (!seeds.is_null() && !seeds.is_array()) {
        r.error = "\"seeds\" is not a list";
        return r;
    }
    for (const Value& s : seeds.a) {
        std::array<double, 2> p{0, 0};
        if (r.seeds.size() >= kMaxSeeds || !finite_pair(s, p)) {
            ++r.seeds_left_out;
            continue;
        }
        r.seeds.push_back(p);
    }
    r.ok = true;
    return r;
}

// ---- the empty index -------------------------------------------------------------------

std::set<Key> parse_empty(std::string_view text) {
    std::set<Key> out;
    size_t at = 0;
    while (at < text.size()) {
        size_t end = text.find('\n', at);
        if (end == std::string_view::npos) end = text.size();
        std::string_view line = text.substr(at, end - at);
        at = end + 1;
        while (!line.empty() && (line.back() == '\r' || line.back() == ' ')) line.remove_suffix(1);
        if (line.empty() || line[0] == '#') continue;
        const size_t space = line.find(' ');
        if (space == std::string_view::npos) continue;
        const auto ix = parse_whole(line.substr(0, space));
        const auto iy = parse_whole(line.substr(space + 1));
        if (ix && iy) out.insert(Key{*ix, *iy});
    }
    return out;
}

std::string text_of_empty(const std::set<Key>& empty) {
    std::string out =
        "# VodkaShop map scan: tiles that were visited and had no ground (ix iy). A scan skips them.\n"
        "# Delete this file to have them visited again.\n";
    for (const Key& k : empty) out += std::to_string(k.ix) + " " + std::to_string(k.iy) + "\n";
    return out;
}

// ---- the plan --------------------------------------------------------------------------

Plan::Plan(const Options& options, std::map<Key, Known> known, const std::vector<Key>& starts)
    : options_(options), known_(std::move(known)) {
    // How many tiles may be visited at all.
    const Key lo = options_.all ? tile_of(options_.box.x0, options_.box.y0)
                                : tile_of(options_.cx - options_.radius, options_.cy - options_.radius);
    const Key hi = options_.all ? tile_of(options_.box.x1, options_.box.y1)
                                : tile_of(options_.cx + options_.radius, options_.cy + options_.radius);
    for (int iy = lo.iy; iy <= hi.iy; ++iy) {
        for (int ix = lo.ix; ix <= hi.ix; ++ix) allowed_total_ += allowed(Key{ix, iy}) ? 1 : 0;
    }
    for (const Key& k : starts) admit(k);
}

bool Plan::allowed(Key key) const {
    if (!in_box(key, options_.box)) return false;
    return options_.all || tile_distance(key, options_.cx, options_.cy) <= options_.radius;
}

void Plan::admit(Key key) {
    if (!allowed(key) || !seen_.insert(key).second) return;
    const auto it = known_.find(key);
    if (it == known_.end()) {
        queue_.insert(key);
    } else if (it->second == Known::Ground) {
        ++skipped_ground;
        expand(key);
    } else {
        ++skipped_empty;
    }
}

void Plan::expand(Key from) {
    // Known ground lets its neighbours in at once; a stack, not recursion.
    std::vector<Key> stack{from};
    while (!stack.empty()) {
        const Key k = stack.back();
        stack.pop_back();
        for (int dy = -1; dy <= 1; ++dy) {
            for (int dx = -1; dx <= 1; ++dx) {
                if (dx == 0 && dy == 0) continue;
                const Key m{k.ix + dx, k.iy + dy};
                if (!allowed(m) || !seen_.insert(m).second) continue;
                const auto it = known_.find(m);
                if (it == known_.end()) {
                    queue_.insert(m);
                } else if (it->second == Known::Ground) {
                    ++skipped_ground;
                    stack.push_back(m);
                } else {
                    ++skipped_empty;
                }
            }
        }
    }
}

std::optional<Key> Plan::next(Key from) {
    if (queue_.empty()) return std::nullopt;
    auto best = queue_.begin();
    double best_score = 0;
    bool first = true;
    for (auto it = queue_.begin(); it != queue_.end(); ++it) {
        double score;
        if (options_.all) {
            const double dx = it->ix - from.ix, dy = it->iy - from.iy;
            score = dx * dx + dy * dy;
        } else {
            // Nearest the centre; within a ring, nearest its middle.
            const double d = tile_distance(*it, options_.cx, options_.cy);
            const auto o = origin(*it);
            const double mx = o[0] + kTile / 2 - options_.cx, my = o[1] + kTile / 2 - options_.cy;
            score = d * 1e6 + std::sqrt(mx * mx + my * my);
        }
        if (first || score < best_score) {
            best = it;
            best_score = score;
            first = false;
        }
    }
    const Key k = *best;
    queue_.erase(best);
    ++out_;
    return k;
}

void Plan::report(Key key, bool ground) {
    if (out_ > 0) --out_;
    if (ground) {
        ++visited_ground;
        expand(key);
    } else {
        ++visited_empty;
    }
}

void Plan::put_back(Key key) {
    if (out_ > 0) --out_;
    queue_.insert(key);
}

size_t Plan::untouched() const { return allowed_total_ > seen_.size() ? allowed_total_ - seen_.size() : 0; }

float base_for(const std::vector<float>& neighbour_levels, float fallback) {
    double sum = 0;
    int count = 0;
    for (float v : neighbour_levels) {
        if (!std::isfinite(v)) continue;
        sum += v;
        ++count;
    }
    float base = count ? static_cast<float>(sum / count) : fallback;
    if (!std::isfinite(base)) base = 0.0f;
    return std::max(0.0f, base);
}

std::vector<float> ladder(float base) {
    const float z0 = std::max(kLowest, base + kAbove);
    std::vector<float> out;
    for (float z : {z0, z0 + kLadderStep, std::max(kLowest, z0 - kLadderStep)}) {
        bool near_one = false;
        for (float o : out) near_one |= std::fabs(o - z) < 30.0f;
        if (!near_one) out.push_back(z);
    }
    return out;
}

// ---- scan-state.json ------------------------------------------------------------------

std::string text_of(const std::string& time, const Report& report) {
    Value doc = Value::object();
    doc.set("format", Value::integer(1));
    doc.set("time", Value::string(time));
    doc.set("seq", Value::integer(report.seq));
    doc.set("active", Value::boolean(report.active));
    doc.set("in_world", Value::boolean(report.in_world));
    doc.set("all", Value::boolean(report.all));
    doc.set("step", Value::number(report.step));
    doc.set("tiles_total", Value::integer(static_cast<int64_t>(report.tiles_total)));
    doc.set("tiles_done", Value::integer(static_cast<int64_t>(report.tiles_done)));
    if (report.last_tile) {
        Value last = Value::array();
        last.push(Value::integer(report.last_tile->ix));
        last.push(Value::integer(report.last_tile->iy));
        doc.set("last_tile", std::move(last));
    } else {
        doc.set("last_tile", Value::null());
    }
    if (report.all) {
        doc.set("stops_total", Value::integer(static_cast<int64_t>(report.stops_total)));
        doc.set("stops_done", Value::integer(static_cast<int64_t>(report.stops_done)));
    }
    doc.set("player_moved", Value::boolean(report.player_moved));
    doc.set("tiles_written", Value::integer(static_cast<int64_t>(report.tiles_written)));
    doc.set("tiles_empty", Value::integer(static_cast<int64_t>(report.tiles_empty)));
    doc.set("tiles_skipped", Value::integer(static_cast<int64_t>(report.tiles_skipped)));
    doc.set("queued", Value::integer(static_cast<int64_t>(report.queued)));
    doc.set("events", Value::integer(report.events));
    doc.set("seconds_per_stop", Value::number(std::round(report.seconds_per_stop * 100.0) / 100.0));
    doc.set("eta_s", Value::integer(report.eta_s));
    doc.set("note", Value::string(report.note));
    return vmod::json::dump(doc, 2);
}

int64_t eta_seconds(double seconds_per_stop, size_t queued, size_t untouched, bool all) {
    if (!(seconds_per_stop > 0)) return -1;
    const double left = static_cast<double>(queued) + (all ? 0.75 * static_cast<double>(untouched) : 0.0);
    return static_cast<int64_t>(std::llround(seconds_per_stop * left));
}

// ---- in the game ------------------------------------------------------------------------

namespace {

namespace native = vmod::native;
namespace world = vmod::world;
using native::Vec3;

constexpr uint64_t kLookEveryMs = 500;  // a script job asks whether the player is in the world
constexpr uint64_t kNoAnswerMs = 2000;  // a job not run by then: no script runs (menu, loading)
constexpr float kThrownMetres = 15.0f;  // the player this far from where they were put: moved by the game
constexpr uint64_t kProgressEveryMs = 60000;

/// How far above the ground the player is released when a scan ends, metres.
constexpr float kLandDrop = 0.4f;

enum class Phase { Begin, Next, Move, Wait, Settle, Sample, Retry, Recover, Restore, RestoreWait, Landing };

/// One visited tile, handed from the job to the estate thread.
struct Result {
    Key key;
    bool ground = false;
    std::vector<float> heights;  // with ground only
    float level = 0;
    int answered = 0;
    unsigned ms = 0;
    int rung = 0;
};

struct Worker {
    // Set before the first job, then only read.
    Request req;
    int n = 65;
    Key start;

    // Shared with the estate thread, under `m`.
    std::mutex m;
    Plan plan;
    std::map<Key, float> levels;  // median ground of tiles with ground
    std::set<Key> no_level;       // tiles whose file gave none (no file, or unreadable)
    std::vector<Result> results;
    std::string note;
    std::optional<Key> last;
    uint64_t stops = 0;
    uint64_t stop_ms = 0;
    bool out = false;  // a tile is being visited

    std::atomic<bool> want_stop{false};
    std::atomic<bool> hurry{false};      // the mod is leaving: put the player back quickly
    std::atomic<bool> finished{false};   // no job of this worker runs any more
    std::atomic<bool> moved{false};      // the player is frozen or away from where they stood
    std::atomic<bool> completed{false};  // the plan ran out (not stopped)
    std::atomic<bool> restored{false};
    std::atomic<int> events{0};
    std::atomic<bool> in_world{false};

    // The jobs' own (one job at a time).
    Phase phase = Phase::Begin;
    bool begun = false;
    Vec3 home;
    float home_heading = 0;
    float fallback = 0;  // the last ground level known
    bool have_cur = false;
    Key cur;
    float base = 0;
    std::vector<float> rungs;
    size_t rung = 0;
    Vec3 put;
    ULONGLONG since = 0;
    ULONGLONG tile_began = 0;
    std::vector<float> heights;
    std::vector<int> order;
    size_t next = 0;
    uint32_t frame = 0;
    bool frame_known = false;
    int pass = 0;                   // 0: every sample; 1, 2: the missing ones again
    int missing[3] = {-1, -1, -1};  // after each pass
    int tile_events = 0;
    ULONGLONG event_at = 0;
    Vec3 seen_at;
    ULONGLONG stable_since = 0;
    float land_z = 0;    // Landing: the ground the player must come down to
    int land_tries = 0;  // Landing: how often the player was released again
};

void step(const std::shared_ptr<Worker>& w);

void schedule(const std::shared_ptr<Worker>& w, unsigned after_ms) {
    if (!native::run_in_script([w] { step(w); }, after_ms)) w->finished = true;
}

void add_note(Worker& w, const std::string& text) {
    std::lock_guard<std::mutex> lock(w.m);
    w.note += (w.note.empty() ? "" : "; ") + text;
}

/// The tile being visited goes back into the queue (the scan stops before it is done).
void give_back(Worker& w) {
    std::lock_guard<std::mutex> lock(w.m);
    if (w.out) {
        w.plan.put_back(w.cur);
        w.out = false;
    }
}

std::optional<float> hit_at(float x, float y, float z) {
    const auto g = world::ground_below(Vec3{x, y, z});
    if (g && g->hit) return g->z;
    return std::nullopt;
}

void finish_tile(const std::shared_ptr<Worker>& w, bool sampled, ULONGLONG now) {
    Result r;
    r.key = w->cur;
    r.ms = static_cast<unsigned>(now - w->tile_began);
    r.rung = static_cast<int>(w->rung);
    if (sampled) {
        for (float h : w->heights) r.answered += std::isfinite(h) ? 1 : 0;
        r.ground = r.answered > 0;
        if (r.ground) {
            r.level = median(w->heights).value_or(0.0f);
            r.heights = std::move(w->heights);
        }
    }
    w->heights.clear();
    native::trace(
        "scan: tile %d %d: %s after %u ms (height %d: z %.0f), %d of %d answered (missing %d, %d, %d), level %.2f",
        r.key.ix, r.key.iy, r.ground ? "ground" : "NO GROUND", r.ms, r.rung + 1, w->put.z, r.answered, w->n * w->n,
        w->missing[0], w->missing[1], w->missing[2], r.level);
    w->missing[0] = w->missing[1] = w->missing[2] = -1;
    if (r.ground) w->fallback = r.level;
    {
        std::lock_guard<std::mutex> lock(w->m);
        w->plan.report(r.key, r.ground);
        if (r.ground) w->levels[r.key] = r.level;
        w->last = r.key;
        ++w->stops;
        w->stop_ms += r.ms;
        w->out = false;
        w->results.push_back(std::move(r));
    }
    w->have_cur = true;
    w->phase = Phase::Next;
}

/// The player killed, or not where they were put: counted, and the job waits
/// for them to be back. True when that happened.
bool check_event(const std::shared_ptr<Worker>& w, const world::Entity& ped, const Vec3& at, ULONGLONG now) {
    const auto health = world::entity_health(ped);
    const bool killed = health && *health <= 0;
    const float dx = at.x - w->put.x, dy = at.y - w->put.y;
    const bool thrown = std::sqrt(dx * dx + dy * dy) > kThrownMetres;
    if (!killed && !thrown) return false;
    const int count = ++w->events;
    char text[256];
    std::snprintf(text, sizeof text, "event %d: the player was %s over tile %d %d (health %d, now at %.0f %.0f %.0f)",
                  count, killed ? "killed" : "moved by the game", w->cur.ix, w->cur.iy, health ? *health : -1, at.x,
                  at.y, at.z);
    native::trace_warn("scan: %s", text);
    add_note(*w, text);
    if (count >= kMaxEvents && !w->want_stop.exchange(true)) {
        add_note(*w, "stopped after " + std::to_string(count) + " such events; the player was put back");
    }
    ++w->tile_events;
    w->event_at = now;
    w->stable_since = 0;
    w->seen_at = at;
    w->phase = Phase::Recover;
    return true;
}

void step(const std::shared_ptr<Worker>& w) {
    const auto ped = world::player_ped();
    const auto at = ped ? world::entity_position(*ped) : std::nullopt;
    const bool here = at && (at->x != 0 || at->y != 0 || at->z != 0);
    w->in_world = here;
    if (!here) {
        schedule(w, 250);
        return;
    }
    const ULONGLONG now = GetTickCount64();
    if (w->want_stop.load()) {
        if (!w->begun) {
            w->finished = true;  // the player was never touched
            return;
        }
        const bool restoring =
            w->phase == Phase::Restore || w->phase == Phase::RestoreWait || w->phase == Phase::Landing;
        const bool recovering = w->phase == Phase::Recover && !w->hurry.load();  // it restores once the player is back
        if (!restoring && !recovering) {
            give_back(*w);
            w->phase = Phase::Restore;
        }
    }
    switch (w->phase) {
        case Phase::Begin: {
            w->home = *at;
            w->home_heading = world::entity_heading(*ped).value_or(0.0f);
            const auto below = hit_at(at->x, at->y, at->z + 2.0f);
            w->fallback = below ? *below : at->z - 1.0f;
            if (!world::freeze_entity(*ped, true)) {
                native::trace_warn("scan: FREEZE_ENTITY_POSITION could not be called: no scan");
                add_note(*w, "the player could not be frozen: no scan");
                w->finished = true;
                return;
            }
            w->moved = true;
            w->begun = true;
            native::trace(
                "scan: the player stood at %.2f %.2f %.2f (ground %.2f), heading %.3f; frozen, the scan begins", at->x,
                at->y, at->z, w->fallback, w->home_heading);
            w->phase = Phase::Next;
            schedule(w, 0);
            return;
        }
        case Phase::Next: {
            std::optional<Key> k;
            std::vector<float> beside;
            {
                std::lock_guard<std::mutex> lock(w->m);
                k = w->plan.next(w->have_cur ? w->cur : w->start);
                if (k) w->out = true;
            }
            if (k) {
                // The ground level of the tiles beside: from this scan, or
                // from their files (nine small reads at most, once a tile).
                std::vector<Key> unread;
                {
                    std::lock_guard<std::mutex> lock(w->m);
                    for (int dy = -1; dy <= 1; ++dy) {
                        for (int dx = -1; dx <= 1; ++dx) {
                            const Key b{k->ix + dx, k->iy + dy};
                            if (!w->levels.count(b) && !w->no_level.count(b)) unread.push_back(b);
                        }
                    }
                }
                std::vector<std::pair<Key, std::optional<float>>> read;
                const std::filesystem::path cache(vmod::widen(w->req.cache));
                for (const Key& b : unread) {
                    const auto bytes = vmod::read_file(cache / file_name(b));
                    const auto info = bytes ? read_tile(*bytes) : std::nullopt;
                    read.emplace_back(b, info && info->answered > 0 ? std::optional<float>(info->level) : std::nullopt);
                }
                std::lock_guard<std::mutex> lock(w->m);
                for (const auto& [b, level] : read) {
                    if (level && !w->levels.count(b)) w->levels[b] = *level;
                    if (!level) w->no_level.insert(b);
                }
                for (int dy = -1; dy <= 1; ++dy) {
                    for (int dx = -1; dx <= 1; ++dx) {
                        const auto it = w->levels.find(Key{k->ix + dx, k->iy + dy});
                        if (it != w->levels.end()) beside.push_back(it->second);
                    }
                }
            }
            if (!k) {
                w->completed = true;
                native::trace("scan: every tile is done; the player is put back");
                w->phase = Phase::Restore;
                schedule(w, 0);
                return;
            }
            w->cur = *k;
            w->tile_events = 0;
            w->base = base_for(beside, w->fallback);
            w->rungs = ladder(w->base);
            w->rung = 0;
            w->tile_began = now;
            w->phase = Phase::Move;
            schedule(w, 0);
            return;
        }
        case Phase::Move: {
            const auto o = origin(w->cur);
            w->put =
                Vec3{static_cast<float>(o[0] + kTile / 2), static_cast<float>(o[1] + kTile / 2), w->rungs[w->rung]};
            if (!world::set_entity_position(*ped, w->put)) {
                native::trace_warn("scan: SET_ENTITY_COORDS could not be called: the scan stops");
                add_note(*w, "the player could not be moved: stopped");
                w->want_stop = true;
                schedule(w, 0);
                return;
            }
            w->since = now;
            w->phase = Phase::Wait;
            schedule(w, 100);
            return;
        }
        case Phase::Wait: {
            if (check_event(w, *ped, *at, now)) {
                schedule(w, 500);
                return;
            }
            if (hit_at(w->put.x, w->put.y, kProbeZ)) {
                w->since = now;
                w->phase = Phase::Settle;
                schedule(w, 0);
                return;
            }
            if (now - w->since < kWaitMs) {
                schedule(w, 50);
                return;
            }
            // No answer at this height. Over water next to low ground it is the
            // sea without a bottom: nothing is gained by waiting at other heights.
            const bool sea = w->base < 50.0f && world::water_height(Vec3{w->put.x, w->put.y, 5.0f}).has_value();
            if (!sea && w->rung + 1 < w->rungs.size()) {
                ++w->rung;
                native::trace("scan: tile %d %d: no ground below at z %.0f in %u ms; trying z %.0f", w->cur.ix,
                              w->cur.iy, w->put.z, kWaitMs, w->rungs[w->rung]);
                w->phase = Phase::Move;
                schedule(w, 0);
                return;
            }
            finish_tile(w, false, now);
            schedule(w, 0);
            return;
        }
        case Phase::Settle: {
            if (check_event(w, *ped, *at, now)) {
                schedule(w, 500);
                return;
            }
            const auto o = origin(w->cur);
            int hits = 0;
            for (int c = 0; c < 4; ++c) {
                const float x = static_cast<float>(o[0] + (c & 1 ? kTile : 0.0));
                const float y = static_cast<float>(o[1] + (c & 2 ? kTile : 0.0));
                hits += hit_at(x, y, kProbeZ) ? 1 : 0;
            }
            if (hits < 3 && now - w->since < kSettleMs) {
                schedule(w, 50);
                return;
            }
            const size_t count = static_cast<size_t>(w->n) * static_cast<size_t>(w->n);
            w->heights.assign(count, std::nanf(""));
            w->order.resize(count);
            std::iota(w->order.begin(), w->order.end(), 0);
            w->next = 0;
            w->pass = 0;
            w->missing[0] = w->missing[1] = w->missing[2] = -1;
            w->frame_known = false;
            w->phase = Phase::Sample;
            schedule(w, 0);
            return;
        }
        case Phase::Sample: {
            if (check_event(w, *ped, *at, now)) {
                schedule(w, 500);
                return;
            }
            const auto frame = world::frame_count();
            if (frame && w->frame_known && *frame == w->frame) {
                schedule(w, 0);  // one share per frame
                return;
            }
            if (frame) {
                w->frame = *frame;
                w->frame_known = true;
            }
            const auto o = origin(w->cur);
            const float s = w->req.step;
            // A point exactly on a boundary of the game's collision cells (seen at x -512)
            // can miss both: the later passes ask 5 cm beside it.
            const float off = w->pass == 0 ? 0.0f : (w->pass == 1 ? 0.05f : -0.05f);
            const size_t end = std::min(w->order.size(), w->next + static_cast<size_t>(w->req.per_frame));
            for (; w->next < end; ++w->next) {
                const int k = w->order[w->next];
                const int i = k % w->n, j = k / w->n;
                if (const auto z = hit_at(static_cast<float>(o[0] + i * s) + off,
                                          static_cast<float>(o[1] + j * s) + off, kProbeZ)) {
                    w->heights[static_cast<size_t>(k)] = *z;
                }
            }
            if (w->next < w->order.size()) {
                schedule(w, 0);
                return;
            }
            std::vector<int> missing;
            for (size_t k = 0; k < w->heights.size(); ++k) {
                if (!std::isfinite(w->heights[k])) missing.push_back(static_cast<int>(k));
            }
            w->missing[w->pass] = static_cast<int>(missing.size());
            const bool some = !missing.empty() && missing.size() < w->heights.size();
            // Pass 1 at once, 5 cm beside the missing ones; pass 2 a little later
            // (some may not have been loaded yet), only when many are still missing.
            const bool again = some && (w->pass == 0 || (w->pass == 1 && missing.size() * 50 > w->heights.size()));
            if (again) {
                ++w->pass;
                w->order = std::move(missing);
                w->next = 0;
                if (w->pass == 2) {
                    w->frame_known = false;
                    w->phase = Phase::Retry;
                    schedule(w, kRetryMs);
                } else {
                    schedule(w, 0);
                }
                return;
            }
            finish_tile(w, true, now);
            schedule(w, 0);
            return;
        }
        case Phase::Retry: {
            if (check_event(w, *ped, *at, now)) {
                schedule(w, 500);
                return;
            }
            w->phase = Phase::Sample;
            schedule(w, 0);
            return;
        }
        case Phase::Recover: {
            // The player died or was moved: once alive and still, frozen again.
            const auto health = world::entity_health(*ped);
            const bool alive = health && *health > 0;
            const float dx = at->x - w->seen_at.x, dy = at->y - w->seen_at.y;
            if (alive && std::sqrt(dx * dx + dy * dy) < 2.0f) {
                if (!w->stable_since) w->stable_since = now;
            } else {
                w->stable_since = 0;
            }
            w->seen_at = *at;
            const bool ready = alive && w->stable_since && now - w->stable_since >= 2000 && now - w->event_at >= 3000;
            if (!ready && now - w->event_at < 60000) {
                schedule(w, 500);
                return;
            }
            world::freeze_entity(*ped, true);
            native::trace("scan: the player is back (health %d at %.0f %.0f %.0f) and frozen again",
                          health ? *health : -1, at->x, at->y, at->z);
            if (w->want_stop.load()) {
                give_back(*w);
                w->phase = Phase::Restore;
            } else if (w->tile_events < 2) {
                w->rung = 0;  // the same tile once more
                w->tile_began = now;
                w->phase = Phase::Move;
            } else {
                finish_tile(w, false, now);
            }
            schedule(w, 0);
            return;
        }
        case Phase::Restore: {
            world::freeze_entity(*ped, true);
            // SET_ENTITY_COORDS puts the player 0.94 m above what is asked (F-0040).
            w->put = Vec3{w->home.x, w->home.y, w->home.z - 0.94f};
            world::set_entity_position(*ped, w->put);
            w->since = now;
            w->phase = Phase::RestoreWait;
            schedule(w, 100);
            return;
        }
        case Phase::RestoreWait: {
            const auto below = hit_at(w->home.x, w->home.y, w->home.z + 2.0f);
            const unsigned limit = w->hurry.load() ? 5000u : 30000u;
            if (!below && now - w->since < limit) {
                schedule(w, 100);
                return;
            }
            if (below && !w->hurry.load()) {
                // Put a little above the ground and released: an unfrozen
                // player comes down, a stuck one hangs (seen once after a
                // whole-map scan of two hours). Landing watches which.
                w->land_z = *below;
                w->land_tries = 0;
                world::set_entity_position(*ped, Vec3{w->home.x, w->home.y, *below + kLandDrop});
                world::set_entity_heading(*ped, w->home_heading);
                world::freeze_entity(*ped, false);
                w->since = now;
                w->phase = Phase::Landing;
                schedule(w, 250);
                return;
            }
            const Vec3 there{w->home.x, w->home.y, below ? *below : w->home.z - 0.94f};
            world::set_entity_position(*ped, there);
            world::set_entity_heading(*ped, w->home_heading);
            world::freeze_entity(*ped, false);
            const auto now_at = world::entity_position(*ped);
            if (below) {
                native::trace("scan: the player is back at %.2f %.2f %.2f after %llu ms and unfrozen",
                              now_at ? now_at->x : 0.0f, now_at ? now_at->y : 0.0f, now_at ? now_at->z : 0.0f,
                              static_cast<unsigned long long>(now - w->since));
            } else {
                native::trace_warn(
                    "scan: the ground where the player stood did not answer in %u ms; the player was put "
                    "back there and unfrozen anyway",
                    limit);
                add_note(*w, "the ground where the player stood did not answer: put back without it");
            }
            w->moved = false;
            w->restored = true;
            w->finished = true;
            return;
        }
        case Phase::Landing: {
            // The player stands 0.94 m above the ground under their feet (F-0040).
            const float feet = at->z - 0.94f;
            const bool landed = feet <= w->land_z + kLandDrop * 0.5f;
            const bool leaving = w->hurry.load();  // the mod is going: no waiting
            if (!landed && !leaving && now - w->since < 1500) {
                schedule(w, 100);
                return;
            }
            if (!landed && !leaving && w->land_tries < 3) {
                ++w->land_tries;
                native::trace_warn(
                    "scan: the player hangs %.2f m above the ground after the release; released again (%d)",
                    feet - w->land_z, w->land_tries);
                world::freeze_entity(*ped, false);
                world::set_entity_position(*ped, Vec3{w->home.x, w->home.y, w->land_z + kLandDrop});
                world::set_entity_heading(*ped, w->home_heading);
                world::freeze_entity(*ped, false);
                w->since = now;
                schedule(w, 250);
                return;
            }
            if (landed) {
                native::trace("scan: the player is back at %.2f %.2f %.2f, came down in %llu ms and is free", at->x,
                              at->y, at->z, static_cast<unsigned long long>(now - w->since));
            } else if (leaving) {
                native::trace(
                    "scan: the player is back at %.2f %.2f %.2f and released; the mod is leaving, the landing was not "
                    "waited for",
                    at->x, at->y, at->z);
            } else {
                native::trace_warn(
                    "scan: the player still hangs %.2f m above the ground at %.2f %.2f %.2f: it may be "
                    "stuck until the game is started again",
                    feet - w->land_z, at->x, at->y, at->z);
                add_note(*w,
                         "the player does not come down where the scan put it back: if it cannot move, start the game "
                         "again");
            }
            w->moved = false;
            w->restored = true;
            w->finished = true;
            return;
        }
    }
}

// ---- the estate thread ------------------------------------------------------------------

std::filesystem::path g_folder;  // the mod's folder
std::filesystem::path g_source;  // scan.json
std::filesystem::path g_state;   // scan-state.json
wchar_t g_exit_file[1024] = {};
std::atomic<bool> g_written_once{false};

std::atomic<bool> g_reading{false};
std::atomic<bool> g_in_world{false};
ULONGLONG g_next_look = 0;
ULONGLONG g_asked_at = 0;

ULONGLONG g_next_check = 0;
bool g_present = false;
bool g_stamp_known = false;
uint64_t g_stamp_time = 0;
uint64_t g_stamp_size = 0;
bool g_seen = false;
std::string g_file_error;
Request g_wanted;  // the last good version; not active when none

std::shared_ptr<Worker> g_worker;  // the scan that runs or ran last
bool g_started_any = false;
int64_t g_started_seq = 0;  // the seq a worker was last started for
std::string g_start_error;  // why the asked scan cannot start
bool g_told_stop = false;
bool g_told_end = false;
std::filesystem::path g_cache;
std::set<Key> g_empty;
uint64_t g_tiles_written = 0;
uint64_t g_write_failures = 0;
ULONGLONG g_began = 0;
ULONGLONG g_next_progress = 0;
size_t g_logged_tiles = 0;

ULONGLONG g_written_at = 0;
bool g_any_written = false;
std::string g_written_body;
bool g_write_failed = false;

std::string utc_now() {
    SYSTEMTIME st;
    GetSystemTime(&st);
    char text[32];
    std::snprintf(text, sizeof text, "%04u-%02u-%02uT%02u:%02u:%02uZ", st.wYear, st.wMonth, st.wDay, st.wHour,
                  st.wMinute, st.wSecond);
    return text;
}

void read_player() {
    const auto ped = world::player_ped();
    const auto at = ped ? world::entity_position(*ped) : std::nullopt;
    g_in_world = at && (at->x != 0 || at->y != 0 || at->z != 0);
    g_reading = false;
}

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

void check_file() {
    WIN32_FILE_ATTRIBUTE_DATA data;
    if (!GetFileAttributesExW(g_source.c_str(), GetFileExInfoStandard, &data)) {
        if (g_present) {
            g_present = false;
            g_stamp_known = false;
            g_file_error.clear();
            const int64_t seq = g_wanted.seq;
            g_wanted = Request{};
            g_wanted.ok = true;
            g_wanted.seq = seq;
            VLOG("scan: scan.json is gone: no scan");
        }
        return;
    }
    const uint64_t time =
        (static_cast<uint64_t>(data.ftLastWriteTime.dwHighDateTime) << 32) | data.ftLastWriteTime.dwLowDateTime;
    const uint64_t size = (static_cast<uint64_t>(data.nFileSizeHigh) << 32) | data.nFileSizeLow;
    g_present = true;
    g_seen = true;
    if (g_stamp_known && time == g_stamp_time && size == g_stamp_size) return;
    const auto text = vmod::read_file(g_source);
    if (!text) return;
    g_stamp_known = true;
    g_stamp_time = time;
    g_stamp_size = size;
    Request r = parse(*text);
    if (!r.ok) {
        if (r.error != g_file_error) VWARN("scan: scan.json is not used: %s", r.error.c_str());
        g_file_error = r.error;
        return;
    }
    g_file_error.clear();
    if (r.seq != g_wanted.seq || r.active != g_wanted.active) {
        if (r.active) {
            VLOG("scan: scan.json seq %lld asks for %s, step %.0f m, tiles to %s%s", static_cast<long long>(r.seq),
                 r.all ? "the whole map"
                       : ("radius " + std::to_string(static_cast<int>(r.radius)) + " m around " +
                          std::to_string(static_cast<int>(r.cx)) + " " + std::to_string(static_cast<int>(r.cy)))
                             .c_str(),
                 r.step, r.cache.c_str(),
                 r.seeds.empty() ? "" : (", " + std::to_string(r.seeds.size()) + " seed(s)").c_str());
        } else {
            VLOG("scan: scan.json seq %lld: \"active\": false", static_cast<long long>(r.seq));
        }
    }
    g_wanted = std::move(r);
}

std::string lower_path(const std::filesystem::path& p) {
    std::error_code ec;
    std::filesystem::path full = std::filesystem::weakly_canonical(p, ec);
    if (ec) full = p;
    std::string s = vmod::lower(vmod::narrow(full.wstring()));
    std::replace(s.begin(), s.end(), '/', '\\');
    while (!s.empty() && s.back() == '\\') s.pop_back();
    return s;
}

bool is_inside(const std::filesystem::path& folder, const std::filesystem::path& outer) {
    const std::string f = lower_path(folder), o = lower_path(outer);
    return f == o || f.rfind(o + "\\", 0) == 0;
}

/// Starts a worker for `r`; false (and `g_start_error`) when it cannot.
bool begin(const Request& r) {
    g_start_error.clear();
    const std::filesystem::path cache(vmod::widen(r.cache));
    if (is_inside(cache, g_folder)) {
        g_start_error = "the tile folder is inside the mod's folder; tiles do not go there";
        VWARN("scan: %s (%s)", g_start_error.c_str(), r.cache.c_str());
        return false;
    }
    std::error_code ec;
    std::filesystem::create_directories(cache, ec);
    if (!std::filesystem::is_directory(cache, ec)) {
        g_start_error = "the tile folder could not be made";
        VWARN("scan: %s: %s", g_start_error.c_str(), r.cache.c_str());
        return false;
    }
    const ULONGLONG t0 = GetTickCount64();
    // What the folder holds already.
    std::map<Key, Known> known;
    std::map<Key, float> levels;
    size_t files = 0, coarser = 0;
    for (const auto& entry : std::filesystem::directory_iterator(cache, ec)) {
        const auto key = parse_file_name(vmod::narrow(entry.path().filename().wstring()));
        if (!key) continue;
        // The size says the step (a whole map is some ten thousand files:
        // opening each took 13 s to over a minute, and the mod stood still
        // meanwhile). Only tiles with ground are ever written; the levels
        // the plan needs are read when a neighbour is visited.
        std::error_code size_ec;
        const auto step = step_for_size(entry.file_size(size_ec));
        if (size_ec || !step) continue;
        ++files;
        if (*step <= r.step + 1e-4f) {
            known[*key] = Known::Ground;
        } else {
            ++coarser;
        }
    }
    g_empty = parse_empty(vmod::read_file(cache / kEmptyIndex).value_or(""));
    for (const Key& k : g_empty) known.emplace(k, Known::Empty);

    Plan::Options options;
    options.all = r.all;
    options.cx = r.cx;
    options.cy = r.cy;
    options.radius = r.radius;
    std::vector<Key> starts{tile_of(r.cx, r.cy)};
    for (const auto& s : r.seeds) starts.push_back(tile_of(s[0], s[1]));

    auto w = std::make_shared<Worker>();
    w->req = r;
    w->n = samples_for(r.step);
    w->start = starts[0];
    w->plan = Plan(options, std::move(known), starts);
    w->levels = std::move(levels);
    VLOG(
        "scan: seq %lld: %zu tile file(s) in the folder (%zu coarser than %.0f m), %zu empty tile(s) known; %zu "
        "tile(s) "
        "skipped, %zu to visit now, %zu allowed in all (listed in %llu ms)",
        static_cast<long long>(r.seq), files, coarser, r.step, g_empty.size(),
        w->plan.skipped_ground + w->plan.skipped_empty, w->plan.queued(), w->plan.allowed_total(),
        static_cast<unsigned long long>(GetTickCount64() - t0));
    g_cache = cache;
    g_worker = w;
    g_tiles_written = 0;
    g_write_failures = 0;
    g_began = GetTickCount64();
    g_next_progress = g_began + kProgressEveryMs;
    g_logged_tiles = 0;
    g_told_stop = false;
    g_told_end = false;
    if (w->plan.finished()) {
        VLOG("scan: nothing to visit: the player is not moved");
        w->completed = true;
        w->finished = true;
        return true;
    }
    schedule(w, 0);
    return true;
}

/// The tiles the jobs finished: written, or put in the empty index.
void drain() {
    if (!g_worker) return;
    std::vector<Result> results;
    {
        std::lock_guard<std::mutex> lock(g_worker->m);
        results.swap(g_worker->results);
    }
    bool empty_changed = false;
    for (Result& r : results) {
        if (r.ground) {
            const std::filesystem::path file = g_cache / file_name(r.key);
            if (vmod::write_file_atomic(file, tile_bytes(r.key, g_worker->req.step, r.heights))) {
                ++g_tiles_written;
            } else if (g_write_failures++ < 5) {
                VWARN("scan: %s could not be written", vmod::narrow(file.wstring()).c_str());
            }
        } else if (g_empty.insert(r.key).second) {
            empty_changed = true;
        }
    }
    if (empty_changed && !vmod::write_file_atomic(g_cache / kEmptyIndex, text_of_empty(g_empty))) {
        VWARN("scan: the empty-tile index could not be written");
    }
}

Report make_report() {
    Report r;
    r.seq = g_wanted.seq;
    r.in_world = g_in_world.load();
    std::vector<std::string> notes;
    if (!g_file_error.empty()) notes.push_back("scan.json is not used: " + g_file_error);
    const std::shared_ptr<Worker>& w = g_worker;
    if (w && w->req.seq == g_wanted.seq) {
        const bool running = !w->finished.load();
        r.active = running;
        r.all = w->req.all;
        r.step = w->req.step;
        if (running) r.in_world = w->in_world.load() || r.in_world;
        r.player_moved = w->moved.load();
        r.events = w->events.load();
        std::lock_guard<std::mutex> lock(w->m);
        const Plan& p = w->plan;
        const bool completed = w->completed.load();
        const uint64_t in_hand = w->out ? 1 : 0;
        r.tiles_done = p.decided();
        r.tiles_total = r.all ? p.decided() + p.queued() + in_hand : p.allowed_total();
        if (completed) {
            r.tiles_done = r.tiles_total;
            if (!r.all && p.allowed_total() > p.decided()) {
                notes.push_back(std::to_string(p.allowed_total() - p.decided()) +
                                " tile(s) of the circle not reached: no ground next to them");
            }
        }
        r.last_tile = w->last;
        r.stops_done = w->stops;
        r.stops_total = completed ? w->stops : w->stops + p.queued() + in_hand;
        r.tiles_written = g_tiles_written;
        r.tiles_empty = p.visited_empty;
        r.tiles_skipped = p.skipped_ground + p.skipped_empty;
        r.queued = p.queued();
        r.seconds_per_stop = w->stops ? static_cast<double>(w->stop_ms) / 1000.0 / static_cast<double>(w->stops) : 0;
        r.eta_s = completed ? 0 : eta_seconds(r.seconds_per_stop, p.queued() + in_hand, p.untouched(), r.all);
        if (!w->note.empty()) notes.push_back(w->note);
        if (completed && !running) notes.push_back("done");
    } else if (g_wanted.active) {
        r.all = g_wanted.all;
        r.step = g_wanted.step;
        if (!g_start_error.empty())
            notes.push_back(g_start_error);
        else if (!native::runner_started())
            notes.push_back("the mod's world side is not up: no scan can run");
        else
            notes.push_back("starting");
    }
    if (g_wanted.active && !r.in_world && native::runner_started()) {
        notes.push_back("the player is not in the world: the scan waits");
    }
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
        VWARN("scan: %s could not be written", vmod::narrow(g_state.wstring()).c_str());
        g_write_failed = true;
    }
}

void log_progress(bool final_line) {
    const std::shared_ptr<Worker>& w = g_worker;
    if (!w) return;
    const Report r = make_report();
    const double minutes = static_cast<double>(GetTickCount64() - g_began) / 60000.0;
    const double per_minute = minutes > 0 ? static_cast<double>(r.stops_done) / minutes : 0.0;
    VLOG(
        "scan: %s%llu stop(s) in %.1f min (%.1f a minute, %.2f s each): %llu tile(s) written, %llu empty, %llu "
        "skipped, %llu queued, %d event(s)%s%s",
        final_line ? "ended: " : "", static_cast<unsigned long long>(r.stops_done), minutes, per_minute,
        r.seconds_per_stop, static_cast<unsigned long long>(r.tiles_written),
        static_cast<unsigned long long>(r.tiles_empty), static_cast<unsigned long long>(r.tiles_skipped),
        static_cast<unsigned long long>(r.queued), r.events,
        r.eta_s >= 0 && !final_line ? (", about " + std::to_string(r.eta_s / 60) + " min left").c_str() : "",
        r.note.empty() ? "" : (" (" + r.note + ")").c_str());
}

void manage() {
    const std::shared_ptr<Worker> w = g_worker;
    if (w && !w->finished.load()) {
        if ((!g_wanted.active || g_wanted.seq != w->req.seq) && !w->want_stop.load()) {
            VLOG("scan: asked to stop (seq %lld, active %d): the player is put back",
                 static_cast<long long>(g_wanted.seq), g_wanted.active ? 1 : 0);
            w->want_stop = true;
            g_told_stop = true;
        }
        if (GetTickCount64() >= g_next_progress) {
            g_next_progress = GetTickCount64() + kProgressEveryMs;
            log_progress(false);
        }
        return;
    }
    if (w && !g_told_end) {
        g_told_end = true;
        drain();
        log_progress(true);
    }
    if (!g_wanted.active) return;
    if (g_started_any && g_wanted.seq == g_started_seq) return;
    if (!native::runner_started()) return;  // the note says so; tried again later
    g_started_any = true;
    g_started_seq = g_wanted.seq;
    if (!begin(g_wanted)) g_worker.reset();
}

}  // namespace

void start(const std::filesystem::path& folder) {
    g_folder = folder;
    g_source = folder / L"scan.json";
    g_state = folder / L"scan-state.json";
    const std::wstring wide = g_state.wstring();
    if (wide.size() < std::size(g_exit_file)) std::copy(wide.c_str(), wide.c_str() + wide.size() + 1, g_exit_file);
    g_next_look = g_next_check = 0;
    g_present = g_stamp_known = g_seen = false;
    g_file_error.clear();
    g_wanted = Request{};
    g_worker.reset();
    g_started_any = false;
    g_started_seq = 0;
    g_start_error.clear();
    g_any_written = false;
    g_written_body.clear();
    std::error_code ec;
    std::filesystem::remove(g_state, ec);
    VLOG("scan: the editor's map scan is read from %s", vmod::narrow(g_source.wstring()).c_str());
}

void tick() {
    if (g_source.empty()) return;
    look();
    const ULONGLONG now = GetTickCount64();
    if (now >= g_next_check) {
        g_next_check = now + kCheckEveryMs;
        check_file();
    }
    manage();
    drain();
    if (g_worker && g_logged_tiles < g_tiles_written && g_logged_tiles == 0) {
        g_logged_tiles = static_cast<size_t>(g_tiles_written);
        VLOG("scan: the first tile is written to %s", vmod::narrow(g_cache.wstring()).c_str());
    }
    write_state();
}

void stop(unsigned timeout_ms) {
    if (g_source.empty()) return;
    const std::shared_ptr<Worker> w = g_worker;
    if (w && !w->finished.load()) {
        w->hurry = true;
        w->want_stop = true;
        add_note(*w, "the mod stopped");
        if (native::runner_started()) {
            const ULONGLONG deadline = GetTickCount64() + timeout_ms;
            while (!w->finished.load() && GetTickCount64() < deadline) {
                native::flush_trace();
                Sleep(20);
            }
        }
        native::flush_trace();
        if (w->finished.load() && w->restored.load()) {
            VLOG("scan: the mod stops: the player was put back and unfrozen");
        } else if (w->moved.load()) {
            VWARN(
                "scan: the mod stops and the player could not be put back in time: they may stay frozen where they "
                "are");
        }
    }
    drain();
    if (w && !g_told_end) {
        g_told_end = true;
        log_progress(true);
    }
    std::error_code ec;
    std::filesystem::remove(g_state, ec);
    std::filesystem::path tmp = g_state;
    tmp += L".tmp";
    std::filesystem::remove(tmp, ec);
    if (g_written_once.exchange(false)) VLOG("scan: %s removed", vmod::narrow(g_state.filename().wstring()).c_str());
    g_exit_file[0] = L'\0';
    g_source.clear();
}

void remove_at_exit() {
    if (g_exit_file[0] && g_written_once.load()) DeleteFileW(g_exit_file);
}

}  // namespace scan
