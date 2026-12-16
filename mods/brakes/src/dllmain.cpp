// VodkaBrakes: stronger brakes as a mod of its own. It needs no other mod and
// gets along with VodkaShop: it never hooks a command that one uses.
//
//   mods\VodkaBrakes.dll
//   mods\VodkaBrakes\settings.json     which kit; read again when it changes
//   mods\VodkaBrakes\VodkaBrakes.log   every hard braking, and what went wrong
//
// Two threads of work. The mod's own finds the game's commands, watches the
// brake pedal and the settings, and writes the log. The rest is one short job
// that runs inside a script command of the game (vmod/native.h, the runner),
// about once a frame: where the vehicle is and how fast, and then, while the
// driver brakes, the speed it should have (assist.h).
//
// None of the vehicle commands was ever called by this project before this
// mod. So nothing is written until what is read makes sense: the velocity has
// to agree with how the vehicle moves (assist::Trust). A command that faults
// is not called again, nor any other.
#include <algorithm>
#include <atomic>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <vector>

#include <windows.h>

#include "assist.h"
#include "handlers.h"
#include "settings.h"
#include "watch.h"
#include "vmod/hook.h"
#include "vmod/log.h"
#include "vmod/native.h"
#include "vmod/title.h"
#include "vmod/util.h"

namespace {

namespace native = vmod::native;

vmod::ModHome g_home;
HANDLE g_stop_event = nullptr;
HANDLE g_thread = nullptr;
std::atomic<bool> g_stopped{false};

// ---- the game's commands -----------------------------------------------------------
//
// Names, ids and arguments: the public list of ViceHook and ScriptHook VI
// (names CC BY 4.0). An entity and a vector are two cells each.

enum Command { kPlayerPed, kSitting, kVehicle, kModel, kPosition, kVelocity, kOnWheels, kSetVelocity, kTimer, kFrameTime,
               kAppended, kChanged, kRegisterRoot, kCommands };

const std::vector<native::Spec>& specs() {
    static const std::vector<native::Spec> all = {
        {"PLAYER_PED_ID", 0x6471F11FF69D8A77ull, 0, nullptr, 0, 2},
        {"IS_PED_SITTING_IN_ANY_VEHICLE", 0x124601077D955A79ull, 0, nullptr, 2, 1},
        {"GET_VEHICLE_PED_IS_USING", 0xE5D157829F6B52FEull, 0, nullptr, 3, 2},
        {"GET_ENTITY_MODEL", 0x6DEF2C9A2589560Cull, 0, nullptr, 2, 1},
        {"GET_ENTITY_COORDS", 0x6C660BB25792A0F9ull, 0, nullptr, 3, 2},
        {"GET_ENTITY_SPEED_VECTOR", 0x95BE623A0D24F67Eull, 0, nullptr, 3, 2},
        {"IS_VEHICLE_ON_ALL_WHEELS", 0xD69AB11FF2A2EE6Aull, 0, nullptr, 2, 1},
        {"SET_ENTITY_VELOCITY", 0x91692E90E3664484ull, 0, nullptr, 4, 0},
        // Scripts ask for the time all the while, and VodkaShop does not use
        // these two: the job runs inside one of them.
        {"GET_GAME_TIMER", 0x582C0998B0981713ull, 0, nullptr, 0, 1},
        {"GET_FRAME_TIME", 0xEB31C3C7A18DFDD6ull, 0, nullptr, 0, 1},
        // Menus (watch.h).
        {"a list got an item", 0xBDA2D65CB47B15BEull, 0, nullptr, 1, 0},
        {"a field changed", 0x635B9DBEC306DF1Dull, 0, nullptr, 1, 0},
        // The last command VodkaShop hooks.
        {"register a menu", 0xA6F162820AC173A1ull, 0, nullptr, 2, 0},
    };
    return all;
}
std::vector<native::Bound> g_commands;

// ---- shared by the two threads -------------------------------------------------------

std::mutex g_settings_mutex;
std::shared_ptr<const brakes_mod::Settings> g_settings = std::make_shared<brakes_mod::Settings>();
std::shared_ptr<const brakes_mod::Settings> settings_now() {
    std::lock_guard<std::mutex> lock(g_settings_mutex);
    return g_settings;
}
std::atomic<float> g_pedal{0.0f};
#ifndef VMOD_PLAYER_BUILD
std::atomic<float> g_test_pedal{-1.0f};
#endif

// ---- the job: on a thread of the game, one at a time -----------------------------------

constexpr unsigned kEveryMs = 8;
constexpr unsigned kOnFootMs = 200;

struct Driving {
    native::Entity vehicle;
    std::shared_ptr<const brakes_mod::Settings> settings;
    const brakes::Kit* kit = nullptr;
    uint64_t model = 0;
    assist::Trust trust;
    assist::Trust::State told = assist::Trust::State::Learning;
    assist::Assist assist;
};
Driving g_driving;

double seconds_now() {
    LARGE_INTEGER count, rate;
    QueryPerformanceCounter(&count);
    QueryPerformanceFrequency(&rate);
    return static_cast<double>(count.QuadPart) / static_cast<double>(rate.QuadPart);
}

assist::Vec vec(const native::Vec3& v) { return {v.x, v.y, v.z}; }

void choose_kit(Driving& d) {
    const std::string id = d.settings->kit_for(d.model);
    d.kit = d.settings->enabled ? brakes::Table::built_in().find(id) : nullptr;
    assist::Settings s;
    s.strongest_g = d.settings->strongest_g;
    d.assist.use(d.kit, s);
}

void report(Driving& d) {
    if (const auto r = d.assist.report()) native::trace("braking: %s", r->text(d.kit ? d.kit->id : "stock").c_str());
}

/// False: nobody drives.
bool drive(Driving& d) {
    native::Call ped(g_commands[kPlayerPed]);
    if (!ped.quiet().run() || !ped.ret_entity().valid()) return false;
    const native::Entity who = ped.ret_entity();
    native::Call sitting(g_commands[kSitting]);
    if (!sitting.entity(who).quiet().run() || (sitting.ret() & 0xFF) == 0) return false;
    native::Call in(g_commands[kVehicle]);
    if (!in.entity(who).flag(false).quiet().run() || !in.ret_entity().valid()) return false;
    const native::Entity vehicle = in.ret_entity();

    auto settings = settings_now();
    if (!(vehicle == d.vehicle)) {
        d.assist.reset();
        report(d);
        d.vehicle = vehicle;
        native::Call model(g_commands[kModel]);
        d.model = model.entity(vehicle).quiet().run() ? model.ret() : 0;
        d.settings = settings;
        choose_kit(d);
        native::trace("vehicle 0x%016llX: %s", static_cast<unsigned long long>(d.model), d.kit ? d.kit->name.c_str() : "the mod is switched off");
    } else if (settings != d.settings) {
        d.settings = settings;
        choose_kit(d);
        native::trace("settings read again: %s", d.kit ? d.kit->name.c_str() : "the mod is switched off");
    }

    assist::Sample s;
    native::Call position(g_commands[kPosition]), velocity(g_commands[kVelocity]), wheels(g_commands[kOnWheels]);
    if (!position.entity(vehicle).flag(false).quiet().run() || !velocity.entity(vehicle).flag(false).quiet().run() ||
        !wheels.entity(vehicle).quiet().run()) {
        return false;
    }
    s.seconds = seconds_now();
    s.position = vec(position.ret_vec3());
    s.velocity = vec(velocity.ret_vec3());
    s.on_wheels = (wheels.ret() & 0xFF) != 0;
    s.pedal = g_pedal.load();

    const auto trust = d.trust.add(s);
    if (trust != d.told) {
        d.told = trust;
        if (trust == assist::Trust::State::Yes) native::trace("the game's velocity agrees with how the vehicle moves: the brakes are on");
        else native::trace_warn("the game's velocity does not agree with how the vehicle moves: nothing is changed in this run");
    }
    if (trust != assist::Trust::State::Yes) return true;

    if (const auto to = d.assist.step(s)) {
        native::Call set(g_commands[kSetVelocity]);
        set.entity(vehicle).vec3({static_cast<float>(to->x), static_cast<float>(to->y), static_cast<float>(to->z)}).quiet().run();
    }
    report(d);
    return true;
}

void job() {
    const bool driving = drive(g_driving);
    if (!driving && g_driving.vehicle.valid()) {
        g_driving.assist.reset();
        report(g_driving);
        g_driving.vehicle = {};
    }
    if (native::faults() != 0) {
        native::trace_warn("a command of the game failed: the mod does nothing more in this run");
        return;
    }
    native::run_in_script(job, driving ? kEveryMs : kOnFootMs);
}

// ---- the mod's own thread ----------------------------------------------------------------

/// True when the mod is to stop.
bool wait(DWORD ms) { return WaitForSingleObject(g_stop_event, ms) != WAIT_TIMEOUT; }

class SettingsFile {
public:
    explicit SettingsFile(std::filesystem::path file) : file_(std::move(file)) {}
    /// Reads it when it is new. A broken one leaves the last good one in force.
    void look() {
        std::error_code ec;
        const auto written = std::filesystem::last_write_time(file_, ec);
        if (ec) {
            if (!told_missing_) VLOG("settings: no settings.json, the mod's own are used");
            told_missing_ = true;
            return;
        }
        if (seen_ && *seen_ == written) return;
        seen_ = written;
        const auto text = vmod::read_file(file_);
        if (!text) {
            seen_.reset();  // an editor is writing it
            return;
        }
        auto read = brakes_mod::Settings::parse(*text);
        for (const std::string& problem : read.problems) VWARN("settings: %s", problem.c_str());
        if (!read.settings) return;
        VLOG("settings: %s, kit %s, %zu vehicle(s) with a kit of their own", read.settings->enabled ? "on" : "off",
             read.settings->kit.c_str(), read.settings->vehicles.size());
        std::lock_guard<std::mutex> lock(g_settings_mutex);
        g_settings = std::make_shared<brakes_mod::Settings>(std::move(*read.settings));
    }

private:
    std::filesystem::path file_;
    std::optional<std::filesystem::file_time_type> seen_;
    bool told_missing_ = false;
};

/// Starts the job inside the command `which`. Other threads of the game stand
/// still for a moment while the hook goes in.
bool start(Command which) {
    const native::Bound& at = g_commands[which];
    if (!at.ok() || at.steal == 0) {
        VWARN("%s cannot be used: %s", at.spec->name, at.ok() ? "another mod has it" : at.error.c_str());
        return false;
    }
    const vmod::HookResult hooked = native::start_runner(at.address, at.steal);
    if (!hooked.ok) {
        VWARN("%s cannot be used: %s", at.spec->name, hooked.error.c_str());
        return false;
    }
    VLOG("running inside %s", at.spec->name);
    native::run_in_script(job);
    return true;
}

bool stop_job() {
    native::stop_runner(2000);
    return vmod::unhook_all(3000);
}

/// Two mods that put hooks in at the same moment stop each other's threads,
/// and the game may stand still for good. VodkaShop takes over a minute in the
/// real game (73 s were seen). It is done when its last hook is in; when it
/// never comes (its Real Estate part is switched off), four minutes must do.
/// True when the mod is to stop.
bool let_the_shop_finish() {
    if (!GetModuleHandleW(L"VodkaShop.dll")) return false;
    const uintptr_t last = g_commands[kRegisterRoot].address;
    const auto done = [&] {
        uint8_t first = 0;
        return last != 0 && vmod::safe_read(last, first) && first == 0xE9;
    };
    if (last == 0) VWARN("%s: %s: no telling when VodkaShop is ready, four minutes must do", g_commands[kRegisterRoot].spec->name, g_commands[kRegisterRoot].error.c_str());
    if (!done()) VLOG("waiting for VodkaShop to get ready");
    for (int waited = 0; !done() && waited < 240; ++waited) {
        if (wait(1000)) return true;
    }
    VLOG("waited for VodkaShop: %s", done() ? "it is ready" : "it never was");
    return wait(3000);
}

void work() {
    vmod::log::open(g_home.data / (g_home.name + L".log"));
    VLOG("VodkaBrakes %s loaded into %s", VMOD_VERSION, vmod::module_path(nullptr).filename().string().c_str());
    if (brakes::Table::built_in().kits.empty()) {
        VWARN("the table of kits cannot be read");
        return;
    }
    SettingsFile file(g_home.data / "settings.json");
    file.look();

    vmod::TitleQuery query;
    query.min_size = static_cast<size_t>(settings_now()->min_size_mb) << 20;
    std::optional<vmod::Title> title;
    for (int waited = 0; !(title = vmod::find_title(query)); waited += 250) {
        if (waited >= 10 * 60 * 1000) {
            VWARN("the game did not come up in ten minutes");
            return;
        }
        if (wait(250)) return;
    }
    VLOG("game found: build %s", title->build.c_str());
    if (wait(static_cast<DWORD>(settings_now()->start_after_s * 1000))) return;

    g_commands = handlers::find(*title, specs());
    bool all = true;
    for (int i = 0; i < kTimer; ++i) {
        if (g_commands[i].ok()) continue;
        VWARN("%s: %s", g_commands[i].spec->name, g_commands[i].error.c_str());
        all = false;
    }
    if (!all) {
        VWARN("this build of the game lacks a command the mod needs: nothing is changed");
        return;
    }
    if (let_the_shop_finish()) return;
    native::open_trace();
    Command inside = kTimer;
    if (!start(kTimer)) {
        inside = kFrameTime;
        if (!start(kFrameTime)) return;
    }

    const bool watching = settings_now()->watch_menus && watch::start(g_commands[kAppended], g_commands[kChanged]);

    brakes_mod::Pedal pedal;
    ULONGLONG looked = GetTickCount64(), started = looked;
    // A folder for each run: the next one must not write over this one's.
    SYSTEMTIME st;
    GetLocalTime(&st);
    wchar_t run[32];
    swprintf_s(run, L"%04u%02u%02u-%02u%02u%02u", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond);
    bool told_quiet = false;
    while (!wait(8)) {
        const auto settings = settings_now();
        float down = pedal.read(*settings);
#ifndef VMOD_PLAYER_BUILD
        if (g_test_pedal.load() >= 0) down = g_test_pedal.load();
#endif
        g_pedal = down;
        native::flush_trace();
        if (watching) watch::snapshots(g_home.data / "menus" / run);
        const ULONGLONG now = GetTickCount64();
        if (now - looked < 1000) continue;
        looked = now;
        file.look();
        // Nobody came by: the other command may be the livelier one.
        if (!told_quiet && now - started > 120'000 && native::runner_stats().jobs == 0) {
            if (inside == kTimer && !watching && stop_job() && start(kFrameTime)) {
                inside = kFrameTime;
                started = now;
            } else {
                VWARN("no script of the game came by: the mod can do nothing in this run");
                told_quiet = true;
            }
        }
    }
}

DWORD WINAPI main_thread(void*) {
    work();
    return 0;
}

}  // namespace

/// As every mod's (docs/kb/hot-reload.md): 1 when the DLL can be unloaded, 0
/// when it must stay. Never under the loader's lock.
extern "C" __declspec(dllexport) int vmod_shutdown() {
    if (g_stopped.load()) return 1;
    if (g_stop_event) SetEvent(g_stop_event);
    if (g_thread && WaitForSingleObject(g_thread, 20000) != WAIT_OBJECT_0) return 0;
    if (!stop_job()) {
        VWARN("shutdown: the hook could not be taken out; the DLL must stay loaded");
        return 0;
    }
    native::flush_trace();
    native::close_trace();
    VLOG("shutdown: done; the DLL can be unloaded");
    vmod::log::close();
    g_stopped = true;
    return 1;
}

#ifndef VMOD_PLAYER_BUILD
/// For tests: the pedal, 0 to 1; below 0 the keys count again.
extern "C" __declspec(dllexport) void VodkaBrakes_TestPedal(float pedal) { g_test_pedal = pedal; }
#endif

BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID reserved) {
    if (reason == DLL_PROCESS_ATTACH) {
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
