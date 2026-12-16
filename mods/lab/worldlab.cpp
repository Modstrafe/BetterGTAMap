// WorldLab: a developer's experiment. Never part of a package.
//
// It tries the game's script commands ("natives", vmod/native.h) through the
// SDK's world calls (vmod/world.h): where the player is, a prop made in front
// of the player, deleted again, the player moved. Natives may only be called
// while a game script runs on the calling thread, so the lab hooks the first
// instruction of PLAYER_PED_ID (which scripts call all the time) and does its
// work inside those calls (the runner of vmod/native.h).
//
// What to do is in worldlab.json beside the log, read again whenever the file
// changes. Each new value of "run" does "command" once (the value the file has
// when the lab starts is only noted; with no file then, the first one counts):
//
//   {"run": 1, "command": "where"}
//   {"run": 2, "command": "spawn", "model": "prop_am_gurney_01a"}          3 m ahead
//   {"run": 3, "command": "spawn", "model": "0x69A90EE1885248A2", "ahead": 5}
//   {"run": 4, "command": "spawn", "model": "prop_am_gurney_01a", "at": [100.0, 200.0, 30.0]}
//   {"run": 5, "command": "list"}
//   {"run": 6, "command": "delete"}                                        everything it made
//   {"run": 7, "command": "delete", "index": 0}                            one, by its place in "list"
//   {"run": 8, "command": "teleport", "at": [100.0, 200.0, 30.0]}
//   {"run": 12, "command": "turn", "index": 0, "degrees": 90}              turns one it made (SET_ENTITY_HEADING)
//   {"run": 9, "command": "money"}                                         pocket, bank, stash, total
//   {"run": 10, "command": "pay", "amount": 100}                           takes 100 from the player
//   {"run": 11, "command": "pay", "amount": -100}                          gives 100 back
//   {"run": 13, "command": "ground"}                                       below the player, from 2 m above
//   {"run": 14, "command": "ground", "dx": 150, "dy": 0, "from_z": 1500}   150 m east, from z 1500
//   {"run": 15, "command": "ground", "at": [100.0, 200.0, 800.0]}
//   {"run": 16, "command": "grid", "n": 33, "step": 2, "per_frame": 64}    around the player, from 50 m above;
//                                  also "center": [x, y], "from_z", "above", "csv": "name.csv" (beside the log)
//   {"run": 17, "command": "fps"}                                          frames over 3 s
//   {"run": 18, "command": "status"}                                       position, health, collision, ground, water
//   {"run": 19, "command": "freeze", "on": true}                           FREEZE_ENTITY_POSITION on the player
//   {"run": 20, "command": "move", "at": [x, y, z], "freeze": true, "wait_s": 60, "probe_z": 1500, "land": 1.0}
//                                  frozen move, then watches the ground below until it answers (and puts the
//                                  player "land" m above it); "request": true asks for collision there first
//
// The door lab (natives from the public database, UNVERIFIED: see sdk/src/native.cpp):
//   {"run": 21, "command": "look"}                  a ray from the gameplay camera, 8 m; what it hits is
//                                  described and kept as "the looked entity". Also "m", "from": "eyes"
//                                  (the player's eyes along the heading), "cam_deg": true|false (the camera's
//                                  rotation unit; by default degrees only when a part is beyond 2 pi),
//                                  "flags" (-1), "options" (7), "result_flag" (false), "async": true
//   {"run": 22, "command": "fan", "half_deg": 60, "n": 25, "heights": [0.3, 1.0, 1.8], "m": 15}
//                                  horizontal rays from the player at those heights above the feet
//   {"run": 23, "command": "ent", "heading": 90}    on the looked entity (or "index": k, one the lab made):
//                                  "heading" deg, "move": [dx, dy, dz], "collision": false (with
//                                  "collision_flags": [a, b]), "visible", "alpha": 0..255, "freeze", "dynamic";
//                                  each read back where a getter exists, then the entity described again
//   {"run": 24, "command": "hide", "radius": 1.5}   CREATE_MODEL_HIDE at the looked entity, of its model;
//                                  or "at": [x, y, z], "model": "0x…" | name; "flags": [true, false];
//                                  "excluding_script": true for CREATE_MODEL_HIDE_EXCLUDING_SCRIPT_OBJECTS
//   {"run": 25, "command": "unhide"}                REMOVE_MODEL_HIDE of the last hide ("at", "model",
//                                  "radius", "flag" to give it otherwise)
//   {"run": 26, "command": "spawn", "model": "looked", "at": "looked", "heading": 90}
//                                  the looked entity's model where it stood, turned to 90 deg once made
//
// The game knows no native for a map blip or a waypoint that the research note
// names (docs/research/natives-and-spawning.md), so "blip" and "waypoint" only
// say so. Everything goes to worldlab.log.
//
// It is loaded into the running game by the probe (docs/kb/hot-reload.md):
//
//   tools\probe.ps1 "load <build>\WorldLab.dll <folder for its log and worldlab.json>"
//   tools\probe.ps1 "unload WorldLab.dll"
//
// The addresses are those of build 1.0.2.1 (image b99f876b74d4a77f); every
// native is checked against its bytes and its id before it is hooked or called.
#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#include <windows.h>

#include "vmod/hook.h"
#include "vmod/json.h"
#include "vmod/log.h"
#include "vmod/native.h"
#include "vmod/title.h"
#include "vmod/util.h"
#include "vmod/world.h"

namespace {

namespace native = vmod::native;
namespace world = vmod::world;
using native::Entity;
using native::Vec3;

HINSTANCE g_instance = nullptr;
vmod::ModHome g_home;
HANDLE g_stop_event = nullptr;
HANDLE g_thread = nullptr;
std::atomic<bool> g_stopped{false};
std::atomic<bool> g_hooked{false};
world::Init g_init;

/// Spawns and removals whose end has not been logged yet. Jobs add to it.
struct Pending {
    int run = 0;
    world::SpawnHandle spawn;
    world::RemovalHandle removal;
    world::PaymentHandle payment;
    std::optional<float> heading_deg;  // a spawn: turned to this once it is made
};
std::mutex g_pending_mutex;
std::vector<Pending> g_pending;

void add_pending(Pending pending) {
    std::lock_guard<std::mutex> lock(g_pending_mutex);
    g_pending.push_back(std::move(pending));
}

unsigned long long ull(uint64_t value) { return static_cast<unsigned long long>(value); }

void report_finished() {
    std::vector<Pending> done;
    {
        std::lock_guard<std::mutex> lock(g_pending_mutex);
        for (auto it = g_pending.begin(); it != g_pending.end();) {
            const bool finished = it->spawn     ? it->spawn->finished()
                                  : it->removal ? it->removal->finished()
                                                : it->payment->finished();
            if (finished) {
                done.push_back(std::move(*it));
                it = g_pending.erase(it);
            } else {
                ++it;
            }
        }
    }
    for (const Pending& p : done) {
        if (p.spawn) {
            const world::Spawn& s = *p.spawn;
            if (s.state.load() == world::State::Done) {
                VLOG("run %d: spawned %s (key %016llX): entity %016llX %016llX at %.3f %.3f %.3f", p.run,
                     s.model.c_str(), ull(s.key), ull(s.entity.a), ull(s.entity.b), s.position.x, s.position.y,
                     s.position.z);
                if (p.heading_deg) {
                    const int run = p.run;
                    const Entity entity = s.entity;
                    const float degrees = *p.heading_deg;
                    native::run_in_script([run, entity, degrees] {
                        const bool called = world::set_entity_heading(entity, native::radians(degrees));
                        const auto now = world::entity_heading(entity);
                        const auto at = world::entity_position(entity);
                        native::trace("run %d: spawned: heading %.2f deg: called %d, reads %.2f deg; at %.3f %.3f %.3f",
                                      run, degrees, called ? 1 : 0, now ? native::degrees(*now) : -999.0f,
                                      at ? at->x : 0.0f, at ? at->y : 0.0f, at ? at->z : 0.0f);
                    });
                }
            } else {
                VWARN("run %d: spawn of %s failed: %s%s", p.run, s.model.c_str(), s.error.c_str(),
                      s.left_pinned ? " (its task stays pinned)" : "");
            }
        } else if (p.payment) {
            const world::Payment& m = *p.payment;
            const auto ll = [](int64_t v) { return static_cast<long long>(v); };
            if (m.state.load() == world::State::Done) {
                VLOG(
                    "run %d: pay %lld done after %u ms (transaction %08X): pocket %lld -> %lld, bank %lld -> %lld, "
                    "stash %lld -> %lld, total %lld -> %lld",
                    p.run, ll(m.amount), m.waited_ms, m.transaction, ll(m.before.pocket), ll(m.after.pocket),
                    ll(m.before.bank), ll(m.after.bank), ll(m.before.stash), ll(m.after.stash), ll(m.before.total),
                    ll(m.after.total));
            } else {
                VWARN("run %d: pay %lld failed: %s", p.run, ll(m.amount), m.error.c_str());
            }
        } else {
            const world::Removal& r = *p.removal;
            if (r.state.load() == world::State::Done) {
                VLOG("run %d: deleted entity %016llX %016llX", p.run, ull(r.entity.a), ull(r.entity.b));
            } else {
                VWARN("run %d: delete of entity %016llX %016llX failed: %s", p.run, ull(r.entity.a), ull(r.entity.b),
                      r.error.c_str());
            }
        }
    }
}

std::optional<Vec3> vec3_of(const vmod::json::Value& value) {
    if (!value.is_array() || value.a.size() != 3) return std::nullopt;
    for (const auto& part : value.a) {
        if (!part.is_number()) return std::nullopt;
    }
    return Vec3{static_cast<float>(value.a[0].as_num()), static_cast<float>(value.a[1].as_num()),
                static_cast<float>(value.a[2].as_num())};
}

/// Queues a job; says so when the runner will not take it.
void in_script(int run, native::Job job) {
    if (!native::run_in_script(std::move(job))) VWARN("run %d: the runner is not running: nothing done", run);
}

void command_where(int run) {
    in_script(run, [run] {
        const auto ped = world::player_ped();
        if (!ped) {
            native::trace_warn("run %d: where: PLAYER_PED_ID gave no ped", run);
            return;
        }
        const auto at = world::entity_position(*ped);
        const auto heading = world::entity_heading(*ped);
        if (!at || !heading) {
            native::trace_warn("run %d: where: the position or the heading could not be read", run);
            return;
        }
        native::trace("run %d: where: ped %016llX %016llX at %.3f %.3f %.3f, heading %.4f rad (%.1f deg)", run,
                      ull(ped->a), ull(ped->b), at->x, at->y, at->z, *heading, native::degrees(*heading));
    });
}

// The door lab's looked entity (defined with the door lab below).
std::optional<uint64_t> looked_model();
std::optional<Vec3> looked_position();

void command_spawn(int run, const vmod::json::Value& settings) {
    if (!g_init.can_spawn) {
        VWARN("run %d: spawn: the prop native, pin or unpin is not bound (see the start of the log)", run);
        return;
    }
    std::string model = settings["model"].as_str("");
    if (model.empty()) {
        VWARN("run %d: spawn: no \"model\"", run);
        return;
    }
    if (model == "looked") {  // the model of the entity the last "look" hit
        const auto looked = looked_model();
        if (!looked) {
            VWARN("run %d: spawn: no looked entity with a model", run);
            return;
        }
        char hex[24];
        std::snprintf(hex, sizeof hex, "0x%016llX", ull(*looked));
        model = hex;
    }
    std::optional<float> heading_deg;
    if (settings["heading"].is_number()) heading_deg = static_cast<float>(settings["heading"].as_num());
    uint64_t key = 0;
    if (model.size() > 2 && model[0] == '0' && (model[1] == 'x' || model[1] == 'X')) {
        key = std::strtoull(model.c_str(), nullptr, 16);
        if (!key) {
            VWARN("run %d: spawn: \"%s\" is not a hash", run, model.c_str());
            return;
        }
    }
    VLOG("run %d: spawn %s (key %016llX)", run, model.c_str(), ull(key ? key : native::model_key(model)));
    std::optional<Vec3> exact = vec3_of(settings["at"]);
    if (!exact && settings["at"].as_str("") == "looked") {
        exact = looked_position();
        if (!exact) {
            VWARN("run %d: spawn: no looked entity with a position", run);
            return;
        }
    }
    if (exact) {
        VLOG("run %d: spawn at %.3f %.3f %.3f%s", run, exact->x, exact->y, exact->z,
             heading_deg ? ", then turned" : "");
        add_pending({run, world::spawn_object(model, key, *exact, run), nullptr, nullptr, heading_deg});
        return;
    }
    if (!settings["at"].is_null()) {
        VWARN("run %d: spawn: \"at\" is not [x, y, z] or \"looked\"", run);
        return;
    }
    const float ahead = static_cast<float>(settings["ahead"].as_num(3.0));
    in_script(run, [run, model, key, ahead, heading_deg] {
        const auto ped = world::player_ped();
        const auto at = ped ? world::entity_position(*ped) : std::nullopt;
        const auto heading = ped ? world::entity_heading(*ped) : std::nullopt;
        if (!at || !heading) {
            native::trace_warn("run %d: spawn: where the player is could not be read: nothing made", run);
            return;
        }
        const Vec3 there = world::ahead_of(*at, *heading, ahead);
        native::trace(
            "run %d: spawn: the player is at %.2f %.2f %.2f, heading %.1f deg: %.1f m ahead is %.2f %.2f %.2f", run,
            at->x, at->y, at->z, native::degrees(*heading), ahead, there.x, there.y, there.z);
        add_pending({run, world::spawn_object(model, key, there, run), nullptr, nullptr, heading_deg});
    });
}

void command_delete(int run, const vmod::json::Value& settings) {
    if (!g_init.can_delete) {
        VWARN("run %d: delete: DELETE_ENTITY is not bound", run);
        return;
    }
    const std::vector<world::Spawned> made = world::spawned();
    if (made.empty()) {
        VLOG("run %d: delete: nothing made by the lab is left", run);
        return;
    }
    if (const auto* index = settings.find("index")) {
        const int64_t k = index->as_int(-1);
        if (k < 0 || static_cast<size_t>(k) >= made.size()) {
            VWARN("run %d: delete: no entry %lld (there are %zu)", run, static_cast<long long>(k), made.size());
            return;
        }
        add_pending({run, nullptr, world::remove(made[static_cast<size_t>(k)].entity, run), nullptr});
        return;
    }
    VLOG("run %d: delete: all %zu", run, made.size());
    for (const world::Spawned& entry : made) add_pending({run, nullptr, world::remove(entry.entity, run), nullptr});
}

void command_money(int run) {
    if (!g_init.can_read_money) {
        VWARN("run %d: money: the balance getters are not bound (see the start of the log)", run);
        return;
    }
    in_script(run, [run] {
        const auto now = world::balances();
        if (!now) {
            native::trace_warn("run %d: money: the balances could not be read", run);
            return;
        }
        native::trace("run %d: money: pocket %lld, bank %lld, stash %lld, total %lld", run,
                      static_cast<long long>(now->pocket), static_cast<long long>(now->bank),
                      static_cast<long long>(now->stash), static_cast<long long>(now->total));
        if (!g_init.can_pay) return;
        const world::Purse purse = world::player_purse();
        if (purse.ok) {
            native::trace("run %d: money: entity %llX, inventory %llX, query %llX, cash items %lld", run,
                          ull(purse.entity), ull(purse.inventory), ull(purse.query),
                          static_cast<long long>(purse.cash_items));
        } else {
            native::trace_warn("run %d: money: the player's inventory: %s", run, purse.error.c_str());
        }
    });
}

void command_pay(int run, const vmod::json::Value& settings) {
    if (!g_init.can_pay) {
        VWARN("run %d: pay: the money functions are not all bound (see the start of the log)", run);
        return;
    }
    const auto* amount = settings.find("amount");
    if (!amount || !amount->is_number()) {
        VWARN("run %d: pay: no \"amount\" (above 0 takes, below 0 gives back)", run);
        return;
    }
    const int64_t value = amount->as_int(0);
    VLOG("run %d: pay %lld", run, static_cast<long long>(value));
    add_pending({run, nullptr, nullptr, world::pay(value, run)});
}

void command_list(int run) {
    const std::vector<world::Spawned> made = world::spawned();
    const native::RunnerStats stats = native::runner_stats();
    VLOG(
        "run %d: list: %zu made, %zu in flight; runner: %llu calls (%llu id), %llu jobs, %llu busy, %u threads, "
        "%zu queued",
        run, made.size(), world::in_flight(), ull(stats.calls), ull(stats.id_calls), ull(stats.jobs), ull(stats.busy),
        stats.threads, stats.queued);
    for (size_t k = 0; k < made.size(); ++k) {
        const world::Spawned& e = made[k];
        VLOG("  %zu: %s entity %016llX %016llX at %.2f %.2f %.2f, script context %016llX", k, e.model.c_str(),
             ull(e.entity.a), ull(e.entity.b), e.position.x, e.position.y, e.position.z, ull(e.script_context));
    }
}

void command_turn(int run, const vmod::json::Value& settings) {
    if (!g_init.can_turn) {
        VWARN("run %d: turn: SET_ENTITY_HEADING is not bound", run);
        return;
    }
    const std::vector<world::Spawned> made = world::spawned();
    const int64_t k = settings["index"].as_int(0);
    if (k < 0 || static_cast<size_t>(k) >= made.size()) {
        VWARN("run %d: turn: no entry %lld (there are %zu)", run, static_cast<long long>(k), made.size());
        return;
    }
    const world::Entity entity = made[static_cast<size_t>(k)].entity;
    const float degrees = static_cast<float>(settings["degrees"].as_num(90.0));
    const float radians = degrees * 3.14159265358979f / 180.0f;
    VLOG("run %d: turn: entry %lld to %.1f degrees (%.4f rad)", run, static_cast<long long>(k), degrees, radians);
    native::run_in_script([run, entity, radians] {
        const auto before = world::entity_heading(entity);
        const bool called = world::set_entity_heading(entity, radians);
        const auto after = world::entity_heading(entity);
        native::trace("run %d: turn: called %d; heading before %.4f, after %.4f", run, called ? 1 : 0,
                      before ? *before : -999.0f, after ? *after : -999.0f);
    });
}

// ---- ground, grid, frozen moves (run 17, F-0040) -----------------------------------

double now_ms() {
    static const double ticks_per_ms = [] {
        LARGE_INTEGER f;
        QueryPerformanceFrequency(&f);
        return static_cast<double>(f.QuadPart) / 1000.0;
    }();
    LARGE_INTEGER c;
    QueryPerformanceCounter(&c);
    return static_cast<double>(c.QuadPart) / ticks_per_ms;
}

/// The point a ground command asks about: "at" [x, y, z]; or the player's
/// x, y plus "dx", "dy", from "from_z" (absolute) or the player's z plus
/// "above" (default 2).
struct Where {
    bool absolute = false;
    Vec3 at;
    float dx = 0, dy = 0;
    std::optional<float> from_z;
    float above = 2.0f;
};

std::optional<Where> where_of(int run, const vmod::json::Value& settings, const char* command) {
    Where w;
    if (const auto at = vec3_of(settings["at"])) {
        w.absolute = true;
        w.at = *at;
        return w;
    }
    if (!settings["at"].is_null()) {
        VWARN("run %d: %s: \"at\" is not [x, y, z]", run, command);
        return std::nullopt;
    }
    w.dx = static_cast<float>(settings["dx"].as_num(0.0));
    w.dy = static_cast<float>(settings["dy"].as_num(0.0));
    if (settings["from_z"].is_number()) w.from_z = static_cast<float>(settings["from_z"].as_num());
    w.above = static_cast<float>(settings["above"].as_num(2.0));
    return w;
}

void command_ground(int run, const vmod::json::Value& settings) {
    if (!g_init.can_ground) {
        VWARN("run %d: ground: GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD is not bound", run);
        return;
    }
    const auto w = where_of(run, settings, "ground");
    if (!w) return;
    const Where where = *w;
    in_script(run, [run, where] {
        const auto ped = world::player_ped();
        const auto me = ped ? world::entity_position(*ped) : std::nullopt;
        Vec3 from = where.at;
        if (!where.absolute) {
            if (!me) {
                native::trace_warn("run %d: ground: where the player is could not be read", run);
                return;
            }
            from = Vec3{me->x + where.dx, me->y + where.dy, where.from_z ? *where.from_z : me->z + where.above};
        }
        const double t0 = now_ms();
        const auto hit = world::ground_below(from);
        const double took = now_ms() - t0;
        const auto water = world::water_height(from);
        if (!hit) {
            native::trace_warn("run %d: ground: the native could not be called", run);
            return;
        }
        native::trace(
            "run %d: ground from %.2f %.2f %.2f: hit %d, z %.3f, normal %.3f %.3f %.3f (%.1f us); water %s%.3f; "
            "player at %.3f %.3f %.3f (z - 1 = %.3f)",
            run, from.x, from.y, from.z, hit->hit ? 1 : 0, hit->z, hit->normal.x, hit->normal.y, hit->normal.z,
            took * 1000.0, water ? "" : "none ", water ? *water : 0.0f, me ? me->x : 0.0f, me ? me->y : 0.0f,
            me ? me->z : 0.0f, me ? me->z - 1.0f : 0.0f);
    });
}

/// A grid of ground samples, done a share per frame.
struct GridWork {
    int run = 0;
    float cx = 0, cy = 0;
    bool centre_given = false;
    int n = 0;
    float step = 0;
    std::optional<float> from_z;
    float above = 50.0f;
    int per_frame = 64;
    std::string csv;
    // progress
    int next = 0;
    uint32_t last_frame = 0;
    bool started = false;
    uint32_t first_frame = 0;
    uint32_t end_frame = 0;
    double t_start = 0, t_end = 0;
    double in_calls_ms = 0;
    double worst_chunk_ms = 0;
    int chunks = 0;
    world::HeightStats stats;
    int water_points = 0;
    std::vector<float> heights;  // NaN where nothing was hit
    std::atomic<bool> done{false};
    std::string error;
};
std::mutex g_grid_mutex;
std::vector<std::shared_ptr<GridWork>> g_grids;

void grid_step(const std::shared_ptr<GridWork>& work) {
    const auto frame = world::frame_count();
    if (!frame) {
        work->error = "GET_FRAME_COUNT could not be called";
        work->done = true;
        return;
    }
    if (!work->started) {
        work->started = true;
        const auto ped = world::player_ped();
        const auto me = ped ? world::entity_position(*ped) : std::nullopt;
        if (!work->centre_given || !work->from_z) {
            if (!me) {
                work->error = "where the player is could not be read";
                work->done = true;
                return;
            }
            if (!work->centre_given) work->cx = me->x, work->cy = me->y;
            if (!work->from_z) work->from_z = me->z + work->above;
        }
        work->first_frame = *frame;
        work->t_start = now_ms();
        work->heights.assign(static_cast<size_t>(work->n) * static_cast<size_t>(work->n), std::nanf(""));
    } else if (*frame == work->last_frame) {
        native::run_in_script([work] { grid_step(work); });  // one share per frame
        return;
    }
    work->last_frame = *frame;
    const int total = work->n * work->n;
    const int end = work->next + work->per_frame < total ? work->next + work->per_frame : total;
    const double t0 = now_ms();
    for (; work->next < end; ++work->next) {
        const Vec3 p = world::grid_point(work->cx, work->cy, work->n, work->step, work->next, *work->from_z);
        const auto hit = world::ground_below(p);
        const std::optional<float> z = hit && hit->hit ? std::optional<float>(hit->z) : std::nullopt;
        work->stats.add(z);
        if (z) work->heights[static_cast<size_t>(work->next)] = *z;
    }
    const double chunk = now_ms() - t0;
    work->in_calls_ms += chunk;
    if (chunk > work->worst_chunk_ms) work->worst_chunk_ms = chunk;
    ++work->chunks;
    if (work->next < total) {
        native::run_in_script([work] { grid_step(work); });
        return;
    }
    work->end_frame = *frame;
    work->t_end = now_ms();
    work->done = true;
}

void command_grid(int run, const vmod::json::Value& settings) {
    if (!g_init.can_ground) {
        VWARN("run %d: grid: GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD is not bound", run);
        return;
    }
    auto work = std::make_shared<GridWork>();
    work->run = run;
    const auto& centre = settings["center"];
    if (centre.is_array() && centre.a.size() == 2 && centre.a[0].is_number() && centre.a[1].is_number()) {
        work->centre_given = true;
        work->cx = static_cast<float>(centre.a[0].as_num());
        work->cy = static_cast<float>(centre.a[1].as_num());
    }
    work->n = static_cast<int>(settings["n"].as_int(33));
    work->step = static_cast<float>(settings["step"].as_num(2.0));
    if (settings["from_z"].is_number()) work->from_z = static_cast<float>(settings["from_z"].as_num());
    work->above = static_cast<float>(settings["above"].as_num(50.0));
    work->per_frame = static_cast<int>(settings["per_frame"].as_int(64));
    work->csv = settings["csv"].as_str("");
    if (work->n < 1 || work->n > 1025 || work->per_frame < 1 || work->step <= 0) {
        VWARN("run %d: grid: n 1..1025, per_frame >= 1, step > 0", run);
        return;
    }
    VLOG("run %d: grid %dx%d, step %.2f m, %d per frame", run, work->n, work->n, work->step, work->per_frame);
    {
        std::lock_guard<std::mutex> lock(g_grid_mutex);
        g_grids.push_back(work);
    }
    in_script(run, [work] { grid_step(work); });
}

void report_grids() {
    std::vector<std::shared_ptr<GridWork>> done;
    {
        std::lock_guard<std::mutex> lock(g_grid_mutex);
        for (auto it = g_grids.begin(); it != g_grids.end();) {
            if ((*it)->done.load()) {
                done.push_back(*it);
                it = g_grids.erase(it);
            } else {
                ++it;
            }
        }
    }
    for (const auto& w : done) {
        if (!w->error.empty()) {
            VWARN("run %d: grid: %s", w->run, w->error.c_str());
            continue;
        }
        const double wall = w->t_end - w->t_start;
        const uint32_t frames = w->end_frame - w->first_frame;
        VLOG(
            "run %d: grid done: centre %.1f %.1f from z %.1f, %d asked, %d answered, z min %.2f max %.2f mean %.2f; "
            "%.1f ms wall over %u frames (%.1f fps), %d shares, %.2f ms in calls (%.0f samples/s, %.1f us each), "
            "worst share %.2f ms",
            w->run, w->cx, w->cy, *w->from_z, w->stats.asked, w->stats.answered, w->stats.min, w->stats.max,
            w->stats.mean(), wall, frames, wall > 0 ? frames * 1000.0 / wall : 0.0, w->chunks, w->in_calls_ms,
            w->in_calls_ms > 0 ? w->stats.asked * 1000.0 / w->in_calls_ms : 0.0,
            w->stats.asked ? w->in_calls_ms * 1000.0 / w->stats.asked : 0.0, w->worst_chunk_ms);
        if (!w->csv.empty()) {
            const std::filesystem::path file = g_home.data / w->csv;
            FILE* f = nullptr;
            if (_wfopen_s(&f, file.c_str(), L"w") == 0 && f) {
                std::fprintf(f, "x,y,z\n");
                for (int k = 0; k < w->n * w->n; ++k) {
                    const Vec3 p = world::grid_point(w->cx, w->cy, w->n, w->step, k, 0.0f);
                    std::fprintf(f, "%.2f,%.2f,%.3f\n", p.x, p.y, w->heights[static_cast<size_t>(k)]);
                }
                std::fclose(f);
                VLOG("run %d: grid written to %s", w->run, w->csv.c_str());
            }
        }
    }
}

void command_fps(int run) {
    auto start = std::make_shared<std::pair<uint32_t, double>>(0, 0.0);
    in_script(run, [run, start] {
        const auto frame = world::frame_count();
        if (!frame) {
            native::trace_warn("run %d: fps: GET_FRAME_COUNT could not be called", run);
            return;
        }
        *start = {*frame, now_ms()};
        native::run_in_script(
            [run, start] {
                const auto frame = world::frame_count();
                const double wall = now_ms() - start->second;
                if (frame) {
                    native::trace("run %d: fps: %u frames in %.0f ms: %.1f fps", run, *frame - start->first, wall,
                                  (*frame - start->first) * 1000.0 / wall);
                }
            },
            3000);
    });
}

void command_status(int run) {
    in_script(run, [run] {
        const auto ped = world::player_ped();
        if (!ped) {
            native::trace_warn("run %d: status: PLAYER_PED_ID gave no ped", run);
            return;
        }
        const auto at = world::entity_position(*ped);
        const auto health = world::entity_health(*ped);
        const auto loaded = world::collision_loaded_around(*ped);
        const auto hit = at ? world::ground_below(Vec3{at->x, at->y, at->z + 2.0f}) : std::nullopt;
        const auto water = at ? world::water_height(*at) : std::nullopt;
        native::trace(
            "run %d: status: at %.3f %.3f %.3f, health %d, collision loaded %d, ground below %d %.3f, "
            "water %s%.3f",
            run, at ? at->x : 0.0f, at ? at->y : 0.0f, at ? at->z : 0.0f, health ? *health : -999,
            loaded ? (*loaded ? 1 : 0) : -1, hit ? (hit->hit ? 1 : 0) : -1, hit ? hit->z : 0.0f, water ? "" : "none ",
            water ? *water : 0.0f);
    });
}

void command_freeze(int run, const vmod::json::Value& settings) {
    if (!g_init.can_freeze) {
        VWARN("run %d: freeze: FREEZE_ENTITY_POSITION is not bound", run);
        return;
    }
    const bool on = settings["on"].as_bool(true);
    in_script(run, [run, on] {
        const auto ped = world::player_ped();
        if (!ped) return;
        const bool called = world::freeze_entity(*ped, on);
        native::trace("run %d: freeze %d: called %d", run, on ? 1 : 0, called ? 1 : 0);
    });
}

/// A move of the player and the watch on the ground below the new place.
struct MoveWork {
    int run = 0;
    Vec3 target;
    bool freeze = true;
    bool request = false;
    float probe_z = 1500.0f;
    std::optional<float> land_above;  // once ground is found, put the player this far above it
    double t0 = 0;
    double deadline = 0;
    int last_hit = -1;
    int last_loaded = -1;
    int polls = 0;
    bool landed = false;
};

void move_poll(const std::shared_ptr<MoveWork>& w) {
    const auto ped = world::player_ped();
    if (!ped) {
        native::run_in_script([w] { move_poll(w); }, 100);
        return;
    }
    ++w->polls;
    const double t = now_ms() - w->t0;
    const auto hit = world::ground_below(Vec3{w->target.x, w->target.y, w->probe_z});
    const auto loaded = world::collision_loaded_around(*ped);
    const auto at = world::entity_position(*ped);
    const auto health = world::entity_health(*ped);
    const int h = hit ? (hit->hit ? 1 : 0) : -1;
    const int l = loaded ? (*loaded ? 1 : 0) : -1;
    if (h != w->last_hit || l != w->last_loaded) {
        const auto water = world::water_height(Vec3{w->target.x, w->target.y, w->probe_z});
        native::trace(
            "run %d: move +%.0f ms: ground %d z %.3f, collision loaded %d, player %.2f %.2f %.2f, health %d, "
            "water %s%.3f",
            w->run, t, h, hit ? hit->z : 0.0f, l, at ? at->x : 0.0f, at ? at->y : 0.0f, at ? at->z : 0.0f,
            health ? *health : -999, water ? "" : "none ", water ? *water : 0.0f);
        w->last_hit = h;
        w->last_loaded = l;
    }
    if (h == 1 && w->land_above && !w->landed) {
        w->landed = true;
        const Vec3 there{w->target.x, w->target.y, hit->z + *w->land_above};
        world::set_entity_position(*ped, there);
        native::trace("run %d: move: landed at %.2f %.2f %.2f", w->run, there.x, there.y, there.z);
    }
    if ((h == 1 && l == 1) || now_ms() > w->deadline) {
        native::trace("run %d: move: %s after %.0f ms, %d polls; player %.2f %.2f %.2f, health %d", w->run,
                      h == 1 ? "done" : "GAVE UP", t, w->polls, at ? at->x : 0.0f, at ? at->y : 0.0f, at ? at->z : 0.0f,
                      health ? *health : -999);
        return;
    }
    native::run_in_script([w] { move_poll(w); }, 100);
}

void command_move(int run, const vmod::json::Value& settings) {
    if (!g_init.can_teleport || !g_init.can_ground) {
        VWARN("run %d: move: SET_ENTITY_COORDS or the ground native is not bound", run);
        return;
    }
    const auto at = vec3_of(settings["at"]);
    if (!at) {
        VWARN("run %d: move: \"at\" must be [x, y, z]", run);
        return;
    }
    auto w = std::make_shared<MoveWork>();
    w->run = run;
    w->target = *at;
    w->freeze = settings["freeze"].as_bool(true);
    w->request = settings["request"].as_bool(false);
    w->probe_z = static_cast<float>(settings["probe_z"].as_num(1500.0));
    if (settings["land"].is_number()) w->land_above = static_cast<float>(settings["land"].as_num());
    const double wait_s = settings["wait_s"].as_num(60.0);
    in_script(run, [w, wait_s] {
        const auto ped = world::player_ped();
        if (!ped) {
            native::trace_warn("run %d: move: PLAYER_PED_ID gave no ped", w->run);
            return;
        }
        const auto before = world::entity_position(*ped);
        bool froze = false;
        if (w->freeze) froze = world::freeze_entity(*ped, true);
        if (w->request) world::request_collision_at(w->target);
        const bool moved = world::set_entity_position(*ped, w->target);
        w->t0 = now_ms();
        w->deadline = w->t0 + wait_s * 1000.0;
        const auto after = world::entity_position(*ped);
        native::trace("run %d: move from %.2f %.2f %.2f to %.2f %.2f %.2f: frozen %d, moved %d, now %.2f %.2f %.2f",
                      w->run, before ? before->x : 0.0f, before ? before->y : 0.0f, before ? before->z : 0.0f,
                      w->target.x, w->target.y, w->target.z, froze ? 1 : 0, moved ? 1 : 0, after ? after->x : 0.0f,
                      after ? after->y : 0.0f, after ? after->z : 0.0f);
        native::run_in_script([w] { move_poll(w); }, 0);
    });
}

void command_teleport(int run, const vmod::json::Value& settings) {
    if (!g_init.can_teleport) {
        VWARN("run %d: teleport: SET_ENTITY_COORDS is not bound", run);
        return;
    }
    const auto at = vec3_of(settings["at"]);
    if (!at) {
        VWARN("run %d: teleport: \"at\" must be [x, y, z]", run);
        return;
    }
    const Vec3 target = *at;
    in_script(run, [run, target] {
        const auto ped = world::player_ped();
        if (!ped) {
            native::trace_warn("run %d: teleport: PLAYER_PED_ID gave no ped", run);
            return;
        }
        if (!world::set_entity_position(*ped, target)) {
            native::trace_warn("run %d: teleport: SET_ENTITY_COORDS could not be called", run);
            return;
        }
        const auto now = world::entity_position(*ped);
        native::trace("run %d: teleport: asked for %.2f %.2f %.2f; the ped is now at %.2f %.2f %.2f", run, target.x,
                      target.y, target.z, now ? now->x : 0.0f, now ? now->y : 0.0f, now ? now->z : 0.0f);
    });
}

// ---- the door lab: look, fan, ent, hide, unhide ----------------------------------
//
// The natives below are bound here, not in vmod::world: their ids, addresses
// and cell counts come from the public database and nobody has read their
// handlers yet (sdk/src/native.cpp says so at their entries). Each is bound by
// its handler's prologue and its id; one that is not is reported at the start
// and every call of it is refused with a "not bound" line.

const char* const kDoorNatives[] = {"GET_ENTITY_MODEL",
                                    "DOES_ENTITY_EXIST",
                                    "GET_ENTITY_TYPE",
                                    "IS_ENTITY_AN_OBJECT",
                                    "IS_ENTITY_STATIC",
                                    "IS_ENTITY_VISIBLE",
                                    "GET_ENTITY_COLLISION_DISABLED",
                                    "GET_ENTITY_ROTATION",
                                    "GET_MODEL_DIMENSIONS",
                                    "SET_ENTITY_COLLISION",
                                    "SET_ENTITY_VISIBLE",
                                    "SET_ENTITY_ALPHA",
                                    "SET_ENTITY_DYNAMIC",
                                    "CREATE_MODEL_HIDE",
                                    "CREATE_MODEL_HIDE_EXCLUDING_SCRIPT_OBJECTS",
                                    "REMOVE_MODEL_HIDE",
                                    "GET_GAMEPLAY_CAM_COORD",
                                    "GET_GAMEPLAY_CAM_ROT",
                                    "START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE",
                                    "START_SHAPE_TEST_LOS_PROBE",
                                    "GET_SHAPE_TEST_RESULT"};
constexpr size_t kDoorCount = sizeof kDoorNatives / sizeof kDoorNatives[0];
native::Bound g_door[kDoorCount];  // written once at the start, before the runner

void bind_door_natives(const vmod::Title& title) {
    for (size_t k = 0; k < kDoorCount; ++k) {
        const native::Spec* spec = native::spec(kDoorNatives[k]);
        if (!spec) {
            g_door[k] = native::Bound{};
            g_door[k].error = "not in the SDK's table";
        } else {
            g_door[k] = native::bind(title, *spec);
        }
        if (g_door[k].ok()) {
            uint8_t first[16] = {};
            vmod::safe_read(g_door[k].address, first, sizeof first);
            std::string text;
            for (int i = 0; i < 16; ++i) {
                char part[4];
                std::snprintf(part, sizeof part, i ? " %02X" : "%02X", first[i]);
                text += part;
            }
            VLOG("door lab: %s: t+0x%llX, id %016llX, cells %d in, %d out (public, UNVERIFIED); first bytes %s",
                 kDoorNatives[k], ull(spec->rva), ull(spec->id), spec->argc, spec->retc, text.c_str());
        } else {
            VWARN("door lab: %s: NOT bound: %s", kDoorNatives[k], g_door[k].error.c_str());
        }
    }
}

/// A door-lab native as bound; not ok (and every call refused) otherwise.
const native::Bound& door(const char* name) {
    for (size_t k = 0; k < kDoorCount; ++k) {
        if (std::string_view(name) == kDoorNatives[k]) return g_door[k];
    }
    static const native::Bound unknown = [] {
        native::Bound b;
        b.error = "not in the door lab's list";
        return b;
    }();
    return unknown;
}

bool door_ok(const char* name) { return door(name).ok(); }

/// Says which of `names` are not bound, in one line; true when all are.
bool need(int run, const char* command, std::initializer_list<const char*> names) {
    std::string missing;
    for (const char* name : names) {
        if (door_ok(name)) continue;
        if (!missing.empty()) missing += ", ";
        missing += name;
    }
    if (missing.empty()) return true;
    native::trace_warn("run %d: %s: not bound: %s: not called", run, command, missing.c_str());
    return false;
}

std::optional<uint64_t> one_cell(const char* name, const Entity& entity) {
    native::Call call(door(name));
    if (!call.entity(entity).quiet().run()) return std::nullopt;
    return call.ret();
}

int flag_of(const std::optional<uint64_t>& cell) { return cell ? ((*cell & 0xFF) != 0 ? 1 : 0) : -1; }

/// The entity the last `look` hit (or the one `ent` was last told about).
struct Looked {
    bool set = false;
    Entity entity;
    std::optional<uint64_t> model;
    std::optional<Vec3> position;
};
std::mutex g_looked_mutex;
Looked g_looked;

Looked looked() {
    std::lock_guard<std::mutex> lock(g_looked_mutex);
    return g_looked;
}

std::optional<uint64_t> looked_model() {
    const Looked l = looked();
    return l.set ? l.model : std::nullopt;
}

std::optional<Vec3> looked_position() {
    const Looked l = looked();
    return l.set ? l.position : std::nullopt;
}

/// The last hide, so that a bare `unhide` undoes it.
struct Hide {
    bool set = false;
    Vec3 at;
    float radius = 0;
    uint64_t model = 0;
};
std::mutex g_hide_mutex;
Hide g_last_hide;

/// In a script: everything the door lab can read about an entity, as one
/// block of lines. Returns its model key and position where they were read.
std::pair<std::optional<uint64_t>, std::optional<Vec3>> describe(int run, const Entity& entity) {
    const auto exists = one_cell("DOES_ENTITY_EXIST", entity);
    const auto type = one_cell("GET_ENTITY_TYPE", entity);
    const auto object = one_cell("IS_ENTITY_AN_OBJECT", entity);
    const auto fixed = one_cell("IS_ENTITY_STATIC", entity);
    const auto visible = one_cell("IS_ENTITY_VISIBLE", entity);
    const auto no_collision = one_cell("GET_ENTITY_COLLISION_DISABLED", entity);
    const auto model = one_cell("GET_ENTITY_MODEL", entity);
    native::trace(
        "run %d:   entity %016llX %016llX: exists %d, type %s%llX, object %d, static %d, visible %d, "
        "collision disabled %d, model %s%016llX",
        run, ull(entity.a), ull(entity.b), flag_of(exists), type ? "0x" : "(not read) ", ull(type.value_or(0)),
        flag_of(object), flag_of(fixed), flag_of(visible), flag_of(no_collision), model ? "0x" : "(not read) ",
        ull(model.value_or(0)));
    const auto at = world::entity_position(entity);
    const auto heading = world::entity_heading(entity);
    std::optional<Vec3> rotation;
    {
        native::Call call(door("GET_ENTITY_ROTATION"));
        if (call.entity(entity).i32(2).quiet().run()) rotation = call.ret_vec3();
    }
    native::trace("run %d:   position %s%.3f %.3f %.3f, heading %s%.2f deg, rotation (order 2) %s%.3f %.3f %.3f", run,
                  at ? "" : "(not read) ", at ? at->x : 0.0f, at ? at->y : 0.0f, at ? at->z : 0.0f,
                  heading ? "" : "(not read) ", heading ? native::degrees(*heading) : 0.0f,
                  rotation ? "" : "(not read) ", rotation ? rotation->x : 0.0f, rotation ? rotation->y : 0.0f,
                  rotation ? rotation->z : 0.0f);
    if (model && door_ok("GET_MODEL_DIMENSIONS")) {
        alignas(16) float low[8] = {};
        alignas(16) float high[8] = {};
        native::Call call(door("GET_MODEL_DIMENSIONS"));
        if (call.u64(*model)
                .u64(reinterpret_cast<uintptr_t>(low))
                .u64(reinterpret_cast<uintptr_t>(high))
                .quiet()
                .run()) {
            native::trace(
                "run %d:   model dimensions: min %.3f %.3f %.3f, max %.3f %.3f %.3f (size %.3f x %.3f x %.3f)", run,
                low[0], low[1], low[2], high[0], high[1], high[2], high[0] - low[0], high[1] - low[1],
                high[2] - low[2]);
        }
    }
    return {model, at};
}

/// One line-of-sight ray, as the shape test answers it.
struct Ray {
    bool called = false;  // the start and the result could both be called
    uint64_t handle = 0;
    uint64_t status = 0;  // raw; for GTA V 2 is "ready", 1 "not yet", 0 "failed" (UNVERIFIED here)
    int32_t hit = 0;
    Vec3 end;
    Vec3 normal;
    Entity entity;
};

struct RayOptions {
    int32_t flags = -1;   // what the ray hits; -1: everything (UNVERIFIED)
    int32_t options = 7;  // the last cell of the start (GTA V: 7)
    bool result_flag = false;
    bool async = false;  // START_SHAPE_TEST_LOS_PROBE instead of the synchronous one
};

RayOptions ray_options(const vmod::json::Value& settings) {
    RayOptions o;
    o.flags = static_cast<int32_t>(settings["flags"].as_int(-1));
    o.options = static_cast<int32_t>(settings["options"].as_int(7));
    o.result_flag = settings["result_flag"].as_bool(false);
    o.async = settings["async"].as_bool(false);
    return o;
}

uint64_t start_ray(const Vec3& from, const Vec3& to, const Entity& ignore, const RayOptions& o, bool& ok) {
    native::Call call(
        door(o.async ? "START_SHAPE_TEST_LOS_PROBE" : "START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE"));
    ok = call.vec3(from).vec3(to).i32(o.flags).entity(ignore).i32(o.options).quiet().run();
    return call.ret();
}

bool ray_result(Ray& ray, const RayOptions& o) {
    alignas(16) int32_t hit[8] = {};
    alignas(16) float end[8] = {};
    alignas(16) float normal[8] = {};
    alignas(16) uint64_t entity[4] = {};
    native::Call call(door("GET_SHAPE_TEST_RESULT"));
    call.u64(ray.handle)
        .u64(reinterpret_cast<uintptr_t>(hit))
        .u64(reinterpret_cast<uintptr_t>(end))
        .u64(reinterpret_cast<uintptr_t>(normal))
        .u64(reinterpret_cast<uintptr_t>(entity))
        .flag(o.result_flag);
    if (!call.quiet().run()) return false;
    ray.called = true;
    ray.status = call.ret();
    ray.hit = hit[0];
    ray.end = Vec3{end[0], end[1], end[2]};
    ray.normal = Vec3{normal[0], normal[1], normal[2]};
    ray.entity = Entity{entity[0], entity[1]};
    return true;
}

/// In a script: a synchronous ray, start and result in one go.
Ray cast(const Vec3& from, const Vec3& to, const Entity& ignore, const RayOptions& o) {
    Ray ray;
    bool ok = false;
    ray.handle = start_ray(from, to, ignore, o, ok);
    if (ok) ray_result(ray, o);
    return ray;
}

float distance(const Vec3& a, const Vec3& b) {
    const float dx = a.x - b.x, dy = a.y - b.y, dz = a.z - b.z;
    return std::sqrt(dx * dx + dy * dy + dz * dz);
}

void trace_ray(int run, const char* what, const Ray& ray, const Vec3& from, const std::optional<Vec3>& player) {
    native::trace(
        "run %d: %s: handle %llX, status %llu, hit %d, end %.3f %.3f %.3f, normal %.3f %.3f %.3f, "
        "%.2f m from the start%s%.2f m from the player; entity %016llX %016llX",
        run, what, ull(ray.handle), ull(ray.status), ray.hit, ray.end.x, ray.end.y, ray.end.z, ray.normal.x,
        ray.normal.y, ray.normal.z, distance(from, ray.end), player ? ", " : ", (player not read) ",
        player ? distance(*player, ray.end) : 0.0f, ull(ray.entity.a), ull(ray.entity.b));
}

/// After a ray: describe what it hit and keep it as the looked entity.
void keep_looked(int run, const Ray& ray) {
    if (!ray.called || !ray.hit || !ray.entity.valid()) {
        native::trace("run %d: look: no entity hit%s", run,
                      ray.called && ray.hit ? " (the ray hit something that has no entity: the map's collision)" : "");
        return;
    }
    const auto [model, at] = describe(run, ray.entity);
    std::lock_guard<std::mutex> lock(g_looked_mutex);
    g_looked = Looked{true, ray.entity, model, at};
    native::trace("run %d: look: kept as the looked entity", run);
}

void poll_async_look(int run, std::shared_ptr<Ray> ray, RayOptions o, Vec3 from, std::optional<Vec3> player,
                     int tries) {
    if (!ray_result(*ray, o)) {
        native::trace_warn("run %d: look: GET_SHAPE_TEST_RESULT could not be called", run);
        return;
    }
    native::trace("run %d: look: try %d: status %llu", run, tries, ull(ray->status));
    // GTA V: 1 is "not ready yet". Here UNVERIFIED: poll while it is 1, at most 20 times.
    if (ray->status == 1 && tries < 20) {
        native::run_in_script([=] { poll_async_look(run, ray, o, from, player, tries + 1); }, 50);
        return;
    }
    trace_ray(run, "look (async)", *ray, from, player);
    keep_looked(run, *ray);
}

void command_look(int run, const vmod::json::Value& settings) {
    const float length = static_cast<float>(settings["m"].as_num(8.0));
    const std::string source = settings["from"].as_str("camera");  // "camera" or "eyes"
    std::optional<bool> cam_degrees;
    if (settings["cam_deg"].is_bool() || settings["cam_deg"].is_int()) cam_degrees = settings["cam_deg"].as_bool();
    const RayOptions o = ray_options(settings);
    in_script(run, [=] {
        if (!need(run, "look",
                  {o.async ? "START_SHAPE_TEST_LOS_PROBE" : "START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE",
                   "GET_SHAPE_TEST_RESULT"})) {
            return;
        }
        const auto ped = world::player_ped();
        const auto me = ped ? world::entity_position(*ped) : std::nullopt;
        const auto heading = ped ? world::entity_heading(*ped) : std::nullopt;
        if (!ped || !me || !heading) {
            native::trace_warn("run %d: look: where the player is could not be read", run);
            return;
        }
        Vec3 from;
        Vec3 direction;
        const char* used = "eyes";
        bool from_camera = false;
        if (source == "camera" && door_ok("GET_GAMEPLAY_CAM_COORD") && door_ok("GET_GAMEPLAY_CAM_ROT")) {
            native::Call coord(door("GET_GAMEPLAY_CAM_COORD"));
            native::Call rot(door("GET_GAMEPLAY_CAM_ROT"));
            if (coord.quiet().run() && rot.i32(2).quiet().run()) {
                const Vec3 raw = rot.ret_vec3();
                const Vec3 r = world::rotation_radians(raw, cam_degrees);
                from = coord.ret_vec3();
                direction = world::direction_of(r.x, r.z);
                from_camera = true;
                used = "camera";
                native::trace(
                    "run %d: look: camera at %.3f %.3f %.3f, rotation as read %.3f %.3f %.3f (taken as %s), "
                    "player heading %.2f deg",
                    run, from.x, from.y, from.z, raw.x, raw.y, raw.z,
                    (r.x == raw.x && r.z == raw.z) ? "radians" : "degrees", native::degrees(*heading));
            }
        }
        if (!from_camera) {
            if (source == "camera") native::trace("run %d: look: no camera: from the player's eyes instead", run);
            from = Vec3{me->x, me->y, me->z + 0.6f};
            direction = world::direction_of(0.0f, *heading);
        }
        const Vec3 to{from.x + direction.x * length, from.y + direction.y * length, from.z + direction.z * length};
        native::trace("run %d: look from the %s: %.3f %.3f %.3f along %.3f %.3f %.3f, %.1f m; player at %.3f %.3f %.3f",
                      run, used, from.x, from.y, from.z, direction.x, direction.y, direction.z, length, me->x, me->y,
                      me->z);
        if (o.async) {
            auto ray = std::make_shared<Ray>();
            bool ok = false;
            ray->handle = start_ray(from, to, *ped, o, ok);
            if (!ok) return;
            const std::optional<Vec3> player = me;
            native::run_in_script([=] { poll_async_look(run, ray, o, from, player, 1); }, 0);
            return;
        }
        const Ray ray = cast(from, to, *ped, o);
        if (!ray.called) {
            native::trace_warn("run %d: look: the shape test could not be called", run);
            return;
        }
        trace_ray(run, "look", ray, from, me);
        keep_looked(run, ray);
    });
}

void command_fan(int run, const vmod::json::Value& settings) {
    const float half = native::radians(static_cast<float>(settings["half_deg"].as_num(60.0)));
    const int n = static_cast<int>(settings["n"].as_int(25));
    const float length = static_cast<float>(settings["m"].as_num(15.0));
    std::vector<float> heights;
    const auto& given = settings["heights"];
    if (given.is_array()) {
        for (const auto& h : given.a) {
            if (h.is_number()) heights.push_back(static_cast<float>(h.as_num()));
        }
    }
    if (heights.empty()) heights = {0.3f, 1.0f, 1.8f};  // above the feet
    if (n < 1 || n > 181 || heights.size() > 8) {
        VWARN("run %d: fan: n 1..181, at most 8 heights", run);
        return;
    }
    const RayOptions o = ray_options(settings);
    in_script(run, [=] {
        if (!need(run, "fan", {"START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE", "GET_SHAPE_TEST_RESULT"})) return;
        const auto ped = world::player_ped();
        const auto me = ped ? world::entity_position(*ped) : std::nullopt;
        const auto heading = ped ? world::entity_heading(*ped) : std::nullopt;
        if (!ped || !me || !heading) {
            native::trace_warn("run %d: fan: where the player is could not be read", run);
            return;
        }
        const float feet = me->z - 1.0f;
        RayOptions sync = o;
        sync.async = false;
        native::trace(
            "run %d: fan: player at %.3f %.3f %.3f, heading %.2f deg, feet at z %.3f; %d rays x %zu heights, "
            "+-%.1f deg, %.1f m",
            run, me->x, me->y, me->z, native::degrees(*heading), feet, n, heights.size(), native::degrees(half),
            length);
        struct Seen {
            Entity entity;
            int rays = 0;
            float nearest = 1e9f;
            Vec3 first_hit;
        };
        std::vector<Seen> seen;
        int world_hits = 0;
        int misses = 0;
        const std::vector<float> angles = world::fan_headings(*heading, half, n);
        for (const float h : heights) {
            for (const float a : angles) {
                const Vec3 from{me->x, me->y, feet + h};
                const Vec3 d = world::direction_of(0.0f, a);
                const Vec3 to{from.x + d.x * length, from.y + d.y * length, from.z};
                const Ray ray = cast(from, to, *ped, sync);
                const float off = native::degrees(a - *heading);
                if (!ray.called) {
                    native::trace_warn("run %d: fan h %.2f %+.1f deg: the shape test could not be called", run, h, off);
                    return;
                }
                if (!ray.hit) {
                    ++misses;
                    native::trace("run %d: fan h %.2f %+6.1f deg: free %.1f m (status %llu)", run, h, off, length,
                                  ull(ray.status));
                    continue;
                }
                const float dist = distance(from, ray.end);
                native::trace("run %d: fan h %.2f %+6.1f deg: %.2f m, entity %016llX %016llX", run, h, off, dist,
                              ull(ray.entity.a), ull(ray.entity.b));
                if (!ray.entity.valid()) {
                    ++world_hits;
                    continue;
                }
                auto it = std::find_if(seen.begin(), seen.end(), [&](const Seen& s) { return s.entity == ray.entity; });
                if (it == seen.end()) {
                    seen.push_back(Seen{ray.entity, 0, 1e9f, ray.end});
                    it = seen.end() - 1;
                }
                ++it->rays;
                if (dist < it->nearest) it->nearest = dist;
            }
        }
        native::trace("run %d: fan: %d free, %d on the map's collision (no entity), %zu distinct entities", run, misses,
                      world_hits, seen.size());
        for (const Seen& s : seen) {
            const auto model = one_cell("GET_ENTITY_MODEL", s.entity);
            const auto at = world::entity_position(s.entity);
            const auto object = one_cell("IS_ENTITY_AN_OBJECT", s.entity);
            native::trace(
                "run %d:   entity %016llX %016llX: %d ray(s), nearest %.2f m, model %s%016llX, object %d, "
                "position %s%.3f %.3f %.3f",
                run, ull(s.entity.a), ull(s.entity.b), s.rays, s.nearest, model ? "0x" : "(not read) ",
                ull(model.value_or(0)), flag_of(object), at ? "" : "(not read) ", at ? at->x : 0.0f, at ? at->y : 0.0f,
                at ? at->z : 0.0f);
        }
    });
}

void command_ent(int run, const vmod::json::Value& settings) {
    Entity target;
    std::string which;
    if (const auto* index = settings.find("index")) {
        const std::vector<world::Spawned> made = world::spawned();
        const int64_t k = index->as_int(-1);
        if (k < 0 || static_cast<size_t>(k) >= made.size()) {
            VWARN("run %d: ent: no entry %lld (there are %zu)", run, static_cast<long long>(k), made.size());
            return;
        }
        target = made[static_cast<size_t>(k)].entity;
        which = "the lab's entry " + std::to_string(k);
    } else {
        const Looked l = looked();
        if (!l.set) {
            VWARN("run %d: ent: nothing looked at yet (run \"look\" first, or give \"index\")", run);
            return;
        }
        target = l.entity;
        which = "the looked entity";
    }
    // What to do, in this order; each only when given.
    std::optional<float> heading_deg;
    std::optional<Vec3> move;
    std::optional<bool> collision, visible, freeze, dynamic;
    std::optional<int64_t> alpha;
    if (settings["heading"].is_number()) heading_deg = static_cast<float>(settings["heading"].as_num());
    if (const auto m = vec3_of(settings["move"])) move = *m;
    const auto truth = [&](const char* key) -> std::optional<bool> {
        const auto& v = settings[key];
        if (v.is_bool() || v.is_int()) return v.as_bool();
        return std::nullopt;
    };
    collision = truth("collision");
    visible = truth("visible");
    freeze = truth("freeze");
    dynamic = truth("dynamic");
    if (settings["alpha"].is_number()) alpha = settings["alpha"].as_int(255);
    bool flag2 = false, flag3 = false;  // SET_ENTITY_COLLISION's other two flags (UNVERIFIED)
    const auto& extra = settings["collision_flags"];
    if (extra.is_array() && extra.a.size() == 2) flag2 = extra.a[0].as_bool(), flag3 = extra.a[1].as_bool();
    if (!heading_deg && !move && !collision && !visible && !freeze && !dynamic && !alpha) {
        VLOG("run %d: ent: nothing asked: only described", run);
    }
    in_script(run, [=] {
        native::trace("run %d: ent on %s %016llX %016llX", run, which.c_str(), ull(target.a), ull(target.b));
        if (heading_deg) {
            const bool called = world::set_entity_heading(target, native::radians(*heading_deg));
            const auto now = world::entity_heading(target);
            native::trace("run %d: ent heading %.2f deg: called %d, reads %s%.2f deg", run, *heading_deg,
                          called ? 1 : 0, now ? "" : "(not read) ", now ? native::degrees(*now) : 0.0f);
        }
        if (move) {
            const auto before = world::entity_position(target);
            if (!before) {
                native::trace_warn("run %d: ent move: the position could not be read: not moved", run);
            } else {
                const Vec3 there{before->x + move->x, before->y + move->y, before->z + move->z};
                const bool called = world::set_entity_position(target, there);
                const auto now = world::entity_position(target);
                native::trace("run %d: ent move by %.3f %.3f %.3f: called %d, %.3f %.3f %.3f -> reads %.3f %.3f %.3f",
                              run, move->x, move->y, move->z, called ? 1 : 0, before->x, before->y, before->z,
                              now ? now->x : 0.0f, now ? now->y : 0.0f, now ? now->z : 0.0f);
            }
        }
        if (collision) {
            native::Call call(door("SET_ENTITY_COLLISION"));
            const bool called = call.entity(target).flag(*collision).flag(flag2).flag(flag3).run();
            native::trace("run %d: ent collision %d (flags %d %d): called %d, collision disabled reads %d", run,
                          *collision ? 1 : 0, flag2 ? 1 : 0, flag3 ? 1 : 0, called ? 1 : 0,
                          flag_of(one_cell("GET_ENTITY_COLLISION_DISABLED", target)));
        }
        if (visible) {
            native::Call call(door("SET_ENTITY_VISIBLE"));
            const bool called = call.entity(target).flag(*visible).run();
            native::trace("run %d: ent visible %d: called %d, visible reads %d", run, *visible ? 1 : 0, called ? 1 : 0,
                          flag_of(one_cell("IS_ENTITY_VISIBLE", target)));
        }
        if (alpha) {
            native::Call call(door("SET_ENTITY_ALPHA"));
            const bool called = call.entity(target).i32(static_cast<int32_t>(*alpha)).flag(false).run();
            native::trace("run %d: ent alpha %lld: called %d (no getter)", run, static_cast<long long>(*alpha),
                          called ? 1 : 0);
        }
        if (freeze) {
            const bool called = world::freeze_entity(target, *freeze);
            native::trace("run %d: ent freeze %d: called %d, static reads %d", run, *freeze ? 1 : 0, called ? 1 : 0,
                          flag_of(one_cell("IS_ENTITY_STATIC", target)));
        }
        if (dynamic) {
            native::Call call(door("SET_ENTITY_DYNAMIC"));
            const bool called = call.entity(target).flag(*dynamic).run();
            native::trace("run %d: ent dynamic %d: called %d, static reads %d", run, *dynamic ? 1 : 0, called ? 1 : 0,
                          flag_of(one_cell("IS_ENTITY_STATIC", target)));
        }
        describe(run, target);
    });
}

/// A model key from settings: "0x" and up to 16 hex digits, a name, or the
/// looked entity's (when absent or "looked").
std::optional<uint64_t> model_of(int run, const vmod::json::Value& settings, const char* command) {
    const std::string model = settings["model"].as_str("looked");
    if (model == "looked") {
        const Looked l = looked();
        if (!l.set || !l.model) {
            VWARN("run %d: %s: no \"model\" and no model of a looked entity", run, command);
            return std::nullopt;
        }
        return *l.model;
    }
    if (model.size() > 2 && model[0] == '0' && (model[1] == 'x' || model[1] == 'X')) {
        const uint64_t key = std::strtoull(model.c_str(), nullptr, 16);
        if (!key) VWARN("run %d: %s: \"%s\" is not a hash", run, command, model.c_str());
        return key ? std::optional<uint64_t>(key) : std::nullopt;
    }
    return native::model_key(model);
}

/// A position from settings: "at" [x, y, z], or the looked entity's.
std::optional<Vec3> place_of(int run, const vmod::json::Value& settings, const char* command) {
    if (const auto at = vec3_of(settings["at"])) return at;
    if (!settings["at"].is_null() && settings["at"].as_str("") != "looked") {
        VWARN("run %d: %s: \"at\" is not [x, y, z] or \"looked\"", run, command);
        return std::nullopt;
    }
    const Looked l = looked();
    if (!l.set || !l.position) {
        VWARN("run %d: %s: no \"at\" and no position of a looked entity", run, command);
        return std::nullopt;
    }
    return l.position;
}

void command_hide(int run, const vmod::json::Value& settings) {
    const auto at = place_of(run, settings, "hide");
    const auto model = at ? model_of(run, settings, "hide") : std::nullopt;
    if (!at || !model) return;
    const float radius = static_cast<float>(settings["radius"].as_num(1.5));
    const bool excluding = settings["excluding_script"].as_bool(false);
    bool f1 = true, f2 = false;  // the two flags (UNVERIFIED; GTA V passes true for the first)
    const auto& flags = settings["flags"];
    if (flags.is_array() && flags.a.size() >= 1) f1 = flags.a[0].as_bool(true);
    if (flags.is_array() && flags.a.size() >= 2) f2 = flags.a[1].as_bool(false);
    const Vec3 p = *at;
    const uint64_t key = *model;
    in_script(run, [=] {
        native::Call call(door(excluding ? "CREATE_MODEL_HIDE_EXCLUDING_SCRIPT_OBJECTS" : "CREATE_MODEL_HIDE"));
        call.vec3(p).f32(radius).u64(key).flag(f1);
        if (!excluding) call.flag(f2);
        const bool called = call.run();
        native::trace("run %d: hide%s model %016llX within %.2f m of %.3f %.3f %.3f (flags %d %d): called %d", run,
                      excluding ? " (excluding script objects)" : "", ull(key), radius, p.x, p.y, p.z, f1 ? 1 : 0,
                      excluding ? -1 : (f2 ? 1 : 0), called ? 1 : 0);
        if (called) {
            std::lock_guard<std::mutex> lock(g_hide_mutex);
            g_last_hide = Hide{true, p, radius, key};
        }
    });
}

void command_unhide(int run, const vmod::json::Value& settings) {
    Hide h;
    {
        std::lock_guard<std::mutex> lock(g_hide_mutex);
        h = g_last_hide;
    }
    const bool given = !settings["at"].is_null() || !settings["model"].is_null();
    if (given || !h.set) {
        const auto at = place_of(run, settings, "unhide");
        const auto model = at ? model_of(run, settings, "unhide") : std::nullopt;
        if (!at || !model) return;
        h = Hide{true, *at, static_cast<float>(settings["radius"].as_num(1.5)), *model};
    } else if (settings["radius"].is_number()) {
        h.radius = static_cast<float>(settings["radius"].as_num());
    }
    const bool flag = settings["flag"].as_bool(false);
    in_script(run, [=] {
        native::Call call(door("REMOVE_MODEL_HIDE"));
        const bool called = call.vec3(h.at).f32(h.radius).u64(h.model).flag(flag).run();
        native::trace("run %d: unhide model %016llX within %.2f m of %.3f %.3f %.3f (flag %d): called %d", run,
                      ull(h.model), h.radius, h.at.x, h.at.y, h.at.z, flag ? 1 : 0, called ? 1 : 0);
    });
}

void execute(int run, const vmod::json::Value& settings) {
    const std::string command = settings["command"].as_str("");
    if (command == "where")
        command_where(run);
    else if (command == "spawn")
        command_spawn(run, settings);
    else if (command == "delete")
        command_delete(run, settings);
    else if (command == "list")
        command_list(run);
    else if (command == "teleport")
        command_teleport(run, settings);
    else if (command == "turn")
        command_turn(run, settings);
    else if (command == "money")
        command_money(run);
    else if (command == "pay")
        command_pay(run, settings);
    else if (command == "ground")
        command_ground(run, settings);
    else if (command == "grid")
        command_grid(run, settings);
    else if (command == "fps")
        command_fps(run);
    else if (command == "status")
        command_status(run);
    else if (command == "freeze")
        command_freeze(run, settings);
    else if (command == "move")
        command_move(run, settings);
    else if (command == "look")
        command_look(run, settings);
    else if (command == "fan")
        command_fan(run, settings);
    else if (command == "ent")
        command_ent(run, settings);
    else if (command == "hide")
        command_hide(run, settings);
    else if (command == "unhide")
        command_unhide(run, settings);
    else if (command == "blip" || command == "waypoint") {
        VWARN("run %d: %s: no native for it is known for this build: nothing done", run, command.c_str());
    } else {
        VWARN(
            "run %d: unknown command \"%s\" (where, spawn, delete, list, teleport, turn, money, pay, ground, grid, "
            "fps, status, freeze, move, look, fan, ent, hide, unhide)",
            run, command.c_str());
    }
}

/// worldlab.json, when it has changed since it was last read.
void read_settings(std::filesystem::file_time_type& seen, std::optional<int64_t>& last_run) {
    const std::filesystem::path file = g_home.data / "worldlab.json";
    std::error_code ec;
    const auto changed = std::filesystem::last_write_time(file, ec);
    if (ec || changed == seen) return;
    seen = changed;
    const auto text = vmod::read_file(file);
    if (!text) return;
    const auto settings = vmod::json::parse(*text);
    if (!settings.ok()) {
        VWARN("worldlab.json: %s", settings.error.c_str());
        return;
    }
    const int64_t run = settings.value["run"].as_int(0);
    if (!last_run) {
        last_run = run;
        VLOG("worldlab.json: run %lld noted; a new \"run\" number does the command", static_cast<long long>(run));
        return;
    }
    if (run == *last_run) return;
    last_run = run;
    execute(static_cast<int>(run), settings.value);
}

DWORD WINAPI main_thread(void*) {
    vmod::log::open(g_home.data / (g_home.name + L".log"));
    VLOG("WorldLab %s: a developer's experiment", VMOD_VERSION);

    std::optional<vmod::Title> title;
    for (int waited = 0; !(title = vmod::find_title({})); waited += 250) {
        if (waited >= 10 * 60 * 1000) {
            VWARN("no title module after ten minutes: giving up");
            return 0;
        }
        if (WaitForSingleObject(g_stop_event, 250) != WAIT_TIMEOUT) return 0;
    }
    VLOG("title: build %s, base 0x%llX", title->build.c_str(), ull(title->base));
    if (title->build != native::kBuild) {
        VWARN("this is not build %s: nothing is hooked", native::kBuild);
        return 0;
    }
    native::open_trace();
    g_init = world::init(*title);
    for (const std::string& note : g_init.notes) VLOG("%s", note.c_str());
    bind_door_natives(*title);  // reads only; nothing is called until a command asks
    VLOG("can read %d, teleport %d, spawn %d, delete %d, read money %d, pay %d; faults %s", g_init.can_read ? 1 : 0,
         g_init.can_teleport ? 1 : 0, g_init.can_spawn ? 1 : 0, g_init.can_delete ? 1 : 0,
         g_init.can_read_money ? 1 : 0, g_init.can_pay ? 1 : 0,
         native::can_catch_faults() ? "are caught" : "are NOT caught (MinGW build)");
    if (!g_init.can_read) {
        VWARN("the natives that read where the player is are not all as expected: nothing is hooked");
        return 0;
    }
    const native::Bound& tick = world::bound("PLAYER_PED_ID");
    g_hooked = true;
    const vmod::HookResult hooked = native::start_runner(tick.address, tick.steal);
    if (!hooked.ok) {
        g_hooked = false;
        VWARN("runner: %s", hooked.error.c_str());
        return 0;
    }
    VLOG("runner: PLAYER_PED_ID hooked at 0x%llX (%zu bytes taken)", ull(tick.address), tick.steal);

    std::filesystem::file_time_type seen{};
    std::optional<int64_t> last_run;
    read_settings(seen, last_run);
    if (!last_run) last_run = 0;  // no file yet: the first one written counts
    ULONGLONG next_stats = GetTickCount64() + 10000;
    while (native::wait_trace(g_stop_event, 100)) {
        native::flush_trace();
        report_finished();
        report_grids();
        read_settings(seen, last_run);
        if (GetTickCount64() >= next_stats) {
            // Once, a while after the start: proof that scripts come by.
            const native::RunnerStats stats = native::runner_stats();
            VLOG("runner: %llu calls in the first seconds, on %u thread(s)", ull(stats.calls), stats.threads);
            next_stats = ~0ull;
        }
    }
    native::flush_trace();
    report_finished();
    return 0;
}

}  // namespace

/// 1 when the DLL can be unloaded: the hook is out and the thread has ended.
extern "C" __declspec(dllexport) int vmod_shutdown() {
    if (g_stopped.load()) return 1;
    if (g_hooked.load()) {
        const size_t dropped = native::stop_runner(2000);
        world::abandon_all("the lab was unloaded");
        if (dropped) VLOG("shutdown: %zu queued job(s) dropped", dropped);
        if (!vmod::unhook_all(3000)) {
            VWARN("shutdown: the hook could not be taken out; the DLL must stay loaded");
            return 0;
        }
        g_hooked = false;
    }
    if (g_stop_event) SetEvent(g_stop_event);
    if (g_thread && WaitForSingleObject(g_thread, 5000) != WAIT_OBJECT_0) {
        VWARN("shutdown: the thread did not end in time; the DLL must stay loaded");
        return 0;
    }
    native::flush_trace();
    native::close_trace();
    VLOG("shutdown: done; the DLL can be unloaded");
    vmod::log::close();
    g_stopped = true;
    return 1;
}

BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID reserved) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_instance = instance;
        DisableThreadLibraryCalls(instance);
        g_home = vmod::mod_home(instance);
        g_stop_event = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        g_thread = CreateThread(nullptr, 0, main_thread, nullptr, 0, nullptr);
    } else if (reason == DLL_PROCESS_DETACH && reserved == nullptr && g_stopped.load()) {
        if (g_thread) CloseHandle(g_thread);
        if (g_stop_event) CloseHandle(g_stop_event);
    }
    return TRUE;
}
