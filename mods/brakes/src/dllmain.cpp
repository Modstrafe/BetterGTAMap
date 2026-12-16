// VodkaBrakes: stronger brakes as a mod of its own. It needs no other mod and
// gets along with VodkaShop: it never hooks a command that one uses.
//
//   mods\VodkaBrakes.dll
//   mods\VodkaBrakes\settings.json     which kit; read again when it changes
//   mods\VodkaBrakes\garage.json       what was bought in the auto shop
//   mods\VodkaBrakes\VodkaBrakes.log   every hard braking, and what went wrong
//
// Two threads of work. The mod's own finds the game's commands, watches the
// brake pedal and the settings, and writes the log. The rest is one short job
// that runs inside a script command of the game (vmod/native.h, the runner),
// about once a frame: where the vehicle is and how fast, and then, while the
// driver brakes, the speed it should have (assist.h). In the auto shop the same
// job keeps the row "Brakes" in the menu (shoprow.h), and the mod's thread
// stands at its counter: the keys, the payment, garage.json (garage.h).
//
// None of the vehicle commands was ever called by this project before this
// mod. So nothing is written until what is read makes sense: the velocity has
// to agree with how the vehicle moves (assist::Trust). A command that faults
// is not called again, nor any other.
#include <algorithm>
#include <atomic>
#include <cmath>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <thread>
#include <vector>

#include <windows.h>

#include "assist.h"
#include "caliper.h"
#include "garage.h"
#include "glow.h"
#include "handlers.h"
#include "settings.h"
#include "shoprow.h"
#include "watch.h"
#include "vmod/hook.h"
#include "vmod/log.h"
#include "vmod/native.h"
#include "vmod/title.h"
#include "vmod/ui.h"
#include "vmod/util.h"
#include "vmod/world.h"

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
               kAppended, kChanged, kRegisterRoot, kTopSpeed, kBoneIndex, kBonePosition, kLight, kCommands };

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
        // What kind of vehicle a model nobody listed is, and the glow of hot
        // discs. The mod does without any of them.
        {"GET_VEHICLE_ESTIMATED_MAX_SPEED", 0x6EAD60F401AD0CBBull, 0, nullptr, 2, 1},
        {"GET_ENTITY_BONE_INDEX_BY_NAME", 0x3893EDB145357016ull, 0, nullptr, 3, 1},
        {"GET_WORLD_POSITION_OF_ENTITY_BONE", 0xCB97E35A7D305AF1ull, 0, nullptr, 3, 2},
        {"DRAW_LIGHT_WITH_RANGE", 0xF206D80B2D261FB3ull, 0, nullptr, 7, 0},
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
std::shared_ptr<const garage::Garage> g_garage = std::make_shared<garage::Garage>();
std::shared_ptr<const garage::Garage> garage_now() {
    std::lock_guard<std::mutex> lock(g_settings_mutex);
    return g_garage;
}
/// The kit a vehicle has: the one bought for it, or what the settings say.
std::string kit_of(uint64_t model, const garage::Garage& garage, const brakes_mod::Settings& settings) {
    const std::string& bought = garage.fitted(model);
    return bought.empty() ? settings.kit_for(model) : bought;
}
std::atomic<float> g_pedal{0.0f};
#ifndef VMOD_PLAYER_BUILD
std::atomic<float> g_test_pedal{-1.0f};
std::atomic<int> g_test_key{0};
std::atomic<bool> g_test_sender{false};
#endif

// The auto shop's row: what the job sees, and the line it shows.
std::atomic<bool> g_selling{false}, g_watching{false};
std::atomic<uint64_t> g_model{0};       // the vehicle the player drove last
std::atomic<const brakes::Class*> g_class{nullptr};  // and what kind it is
std::atomic<int> g_feel{0};             // brakes::Feel of its front discs
std::atomic<uint64_t> g_page_at{0};     // when its page was last seen open, by GetTickCount64; 0: it is not
std::atomic<int64_t> g_cash{-1};        // in the wallet; -1: not known
std::atomic<int64_t> g_wealth{-1};      // all the player has, the bank too; -1: not known
std::atomic<uint64_t> g_caliper{0};     // on the page: which caliper is on the wheel, and above it of how many
std::atomic<int64_t> g_caliper_price{-1};  // what the shop asks for it; -1: it shows no price
std::atomic<bool> g_can_pay{false};
std::mutex g_offer_mutex;
row::Offer g_offer;

// ---- the job: on a thread of the game, one at a time -----------------------------------

constexpr unsigned kEveryMs = 8;
constexpr unsigned kOnFootMs = 200;

struct Driving {
    native::Entity vehicle;
    std::shared_ptr<const brakes_mod::Settings> settings;
    std::shared_ptr<const garage::Garage> garage;
    const brakes::Kit* kit = nullptr;
    const brakes::Class* of = nullptr;
    std::optional<brakes::Kit> fitted;  // the kit as it is on this vehicle
    uint64_t model = 0;
    int32_t wheels[4] = {-1, -1, -1, -1};  // the bones: front left and right, rear left and right
    // The vehicle that was left last: its discs cool while the driver is away.
    native::Entity left;
    brakes::Heat left_heat;
    double left_at = 0;
    double speed = 0;  // metres per second, as the game tells it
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

/// The class the settings or the table give this model, or the one that is as fast.
const brakes::Class& class_of(uint64_t model, const native::Entity& vehicle, const brakes_mod::Settings& settings) {
    const brakes::Table& table = brakes::Table::built_in();
    static const std::map<uint64_t, const brakes::Class*> listed = [&] {
        std::map<uint64_t, const brakes::Class*> m;
        for (const brakes::Class& c : table.classes) {
            for (const std::string& name : c.vehicles) m[native::model_key(name)] = &c;
        }
        return m;
    }();
    const auto own = settings.classes.find(model);
    if (own != settings.classes.end()) return *table.find_class(own->second);
    const auto it = listed.find(model);
    if (it != listed.end()) return *it->second;
    double kmh = 0;
    if (g_commands[kTopSpeed].ok()) {
        native::Call top(g_commands[kTopSpeed]);
        if (top.entity(vehicle).quiet().run()) kmh = top.ret_f32() * 3.6;
    }
    if (!std::isfinite(kmh) || kmh < 30 || kmh > 900) kmh = 0;
    const brakes::Class& c = table.class_of_speed(kmh);
    native::trace("a model that is not in the table: up to %.0f km/h, taken for a %s", kmh, c.name.c_str());
    return c;
}

void choose_kit(Driving& d) {
    const std::string id = kit_of(d.model, *d.garage, *d.settings);
    d.of = &class_of(d.model, d.vehicle, *d.settings);
    g_class = d.of;
    d.kit = d.settings->enabled ? brakes::Table::built_in().find(id) : nullptr;
    d.fitted = d.kit ? std::optional<brakes::Kit>(brakes::for_class(*d.kit, *d.of)) : std::nullopt;
    assist::Settings s;
    s.strongest_g = d.settings->strongest_g;
    s.fade = d.settings->fade;
    s.mass = d.of->mass;
    d.assist.use(d.fitted, s);
}

double length(const native::Vec3& a, const assist::Vec& b) { return std::hypot(a.x - b.x, a.y - b.y, a.z - b.z); }

/// Where the wheels are in the vehicle's skeleton. A bone that is not near the
/// vehicle is not one.
void find_wheels(Driving& d, const assist::Vec& at) {
    static constexpr const char* kNames[4] = {"wheel_lf", "wheel_rf", "wheel_lr", "wheel_rr"};
    if (!g_commands[kBoneIndex].ok() || !g_commands[kBonePosition].ok() || !g_commands[kLight].ok()) return;
    int found = 0;
    for (int k = 0; k < 4; ++k) {
        d.wheels[k] = -1;
        native::Call index(g_commands[kBoneIndex]);
        if (!index.entity(d.vehicle).i32(static_cast<int32_t>(vmod::joaat(kNames[k]))).quiet().run()) return;
        const auto bone = static_cast<int32_t>(index.ret());
        if (bone < 0) continue;
        native::Call where(g_commands[kBonePosition]);
        if (!where.entity(d.vehicle).i32(bone).quiet().run()) return;
        const double away = length(where.ret_vec3(), at);
        if (away < 0.2 || away > 8) continue;
        d.wheels[k] = bone;
        ++found;
    }
    native::trace("wheels: %d of 4 found", found);
}

/// Hot discs light their wheels up. A light lasts one frame.
void light_up(const Driving& d) {
    const double wanted = d.settings->glow;
    if (wanted <= 0 || !d.fitted) return;
    const brakes::Heat& heat = d.assist.heat();
    static bool said = false;
    for (int k = 0; k < 4; ++k) {
        const auto light = glow::of(k < 2 ? heat.front : heat.rear);
        if (!light || d.wheels[k] < 0) continue;
        native::Call where(g_commands[kBonePosition]);
        if (!where.entity(d.vehicle).i32(d.wheels[k]).quiet().run()) return;
        native::Call draw(g_commands[kLight]);
        draw.vec3(where.ret_vec3()).i32(light->r).i32(light->g).i32(light->b).f32(0.55f).f32(static_cast<float>(wanted * 6.0 * light->strength)).quiet().run();
        if (!said) native::trace("the discs glow: %.0f C in front, %.0f C behind", heat.front, heat.rear);
        said = true;
    }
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
    auto garage = garage_now();
    const bool other = !(vehicle == d.vehicle);
    if (other) {
        d.assist.reset();
        report(d);
        d.vehicle = vehicle;
        native::Call model(g_commands[kModel]);
        d.model = model.entity(vehicle).quiet().run() ? model.ret() : 0;
        if (d.model) g_model = d.model;
        d.settings = settings;
        d.garage = garage;
        choose_kit(d);
        if (vehicle == d.left) d.assist.back(d.left_heat, seconds_now() - d.left_at);
        native::trace("vehicle 0x%016llX: %s", static_cast<unsigned long long>(d.model), d.kit ? d.kit->name.c_str() : "the mod is switched off");
        native::trace("it is a %s of %.0f kg: factory brakes cost $%lld, the best ones $%lld", d.of->name.c_str(), d.of->mass,
                      static_cast<long long>(brakes::price_for(brakes::Table::built_in().kits.front(), *d.of)),
                      static_cast<long long>(brakes::price_for(brakes::Table::built_in().kits.back(), *d.of)));
    } else if (settings != d.settings || garage != d.garage) {
        const bool bought = garage != d.garage;
        d.settings = settings;
        d.garage = garage;
        choose_kit(d);
        native::trace("%s: %s", bought ? "brakes fitted" : "settings read again", d.kit ? d.kit->name.c_str() : "the mod is switched off");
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
    d.speed = std::sqrt(s.velocity.x * s.velocity.x + s.velocity.y * s.velocity.y + s.velocity.z * s.velocity.z);
    s.on_wheels = (wheels.ret() & 0xFF) != 0;
    s.pedal = g_pedal.load();
    if (other) find_wheels(d, s.position);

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
    if (d.fitted) g_feel = static_cast<int>(brakes::feel(*d.fitted, d.assist.heat().front));
    light_up(d);
    report(d);
    return true;
}

row::Seen look_at_shop(bool driving) {
    if (!g_selling.load() || g_model.load() == 0 || !settings_now()->auto_shop) return {};
    // Nobody shops while the car rolls: whatever is left of the menu then, the
    // keys stay the game's.
    if (driving && g_driving.speed > 1.0) return {};
    row::Offer offer;
    {
        std::lock_guard<std::mutex> lock(g_offer_mutex);
        offer = g_offer;
    }
    return row::step(offer);
}

/// The row in the auto shop. True while the shop's menu is open.
bool sell(bool driving) {
    const row::Seen seen = look_at_shop(driving);
    const uint64_t now = GetTickCount64();
    g_caliper = seen.page ? seen.caliper | static_cast<uint64_t>(seen.calipers) << 32 : 0;
    g_caliper_price = seen.page ? seen.caliper_price : -1;
    g_page_at = seen.page ? now : 0;
    static uint64_t counted = 0;
    if ((seen.shown || seen.page) && g_can_pay.load() && now - counted > 200) {
        counted = now;
        const auto money = vmod::world::balances();
        g_cash = money ? money->pocket : -1;
        g_wealth = money ? money->total : -1;
    }
    return seen.open;
}

void job() {
    const bool driving = drive(g_driving);
    if (!driving && g_driving.vehicle.valid()) {
        g_driving.left = g_driving.vehicle;
        g_driving.left_heat = g_driving.assist.heat();
        g_driving.left_at = seconds_now();
        g_driving.assist.reset();
        report(g_driving);
        g_driving.vehicle = {};
    }
    const bool shopping = sell(driving);
    if (native::faults() != 0) {
        native::trace_warn("a command of the game failed: the mod does nothing more in this run");
        return;
    }
    native::run_in_script(job, driving || shopping ? kEveryMs : kOnFootMs);
}

// ---- the mod's own thread ----------------------------------------------------------------

/// True when the mod is to stop.
bool wait(DWORD ms) { return WaitForSingleObject(g_stop_event, ms) != WAIT_TIMEOUT; }
/// The same for the thread that holds keys: Windows hands them over as messages.
bool wait_for_keys(DWORD ms) {
    const DWORD woke = MsgWaitForMultipleObjectsEx(1, &g_stop_event, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    MSG message;
    while (PeekMessageW(&message, nullptr, 0, 0, PM_REMOVE)) DispatchMessageW(&message);
    return woke == WAIT_OBJECT_0;
}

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

// ---- the counter in the auto shop ---------------------------------------------------------

void field_changed(uintptr_t rcx, uintptr_t, uintptr_t, uintptr_t) {
    const auto* call = reinterpret_cast<const native::Context*>(rcx);
    if (!call || call->argc < 1 || !call->args) return;
    if (g_selling.load()) row::on_changed(call->args[0]);
    if (g_watching.load()) watch::on_changed(call->args[0]);
}

class Shop {
public:
    explicit Shop(std::filesystem::path file) : file_(std::move(file)) {
        const auto text = vmod::read_file(file_);
        if (!text) return;
        if (auto read = garage::Garage::parse(*text)) {
            VLOG("garage: brakes for %zu vehicle model(s)", read->vehicles.size());
            put(std::move(*read));
            return;
        }
        // Not lost: somebody may want to mend it.
        std::error_code ec;
        std::filesystem::rename(file_, file_.parent_path() / "garage.broken.json", ec);
        VWARN("garage.json cannot be read; it is kept as garage.broken.json");
    }

    /// Every few milliseconds, on the thread that pumps messages.
    /// `pad`: the pad's Select is down. The game sees that one too.
    void look(bool pad) {
        const auto settings = settings_now();
        const bool free = settings->buy_without_money, pad_hit = pad && !pad_down_;
        pad_down_ = pad;
        // The job may have stopped coming: the game loads, or a script ended.
        const uint64_t seen = g_page_at.load(), model = g_model.load();
        const bool open = seen != 0 && GetTickCount64() - seen < 500;
        const brakes::Class* of = g_class.load();
        if (open && of && (!there_ || counter_.model() != model) && !payment_ && !order_) {
            caliper_.leave();
            had_ = kit_of(model, *garage_now(), *settings);
            counter_.arrive(model, *of, had_);
            for (Key& key : keys_) key.down = vmod::KeyHold::take(key.vk);  // what is down now opened the page
        }
        there_ = open;
        static constexpr int kKeys[] = {VK_SPACE, VK_RETURN, VK_LEFT, VK_RIGHT, 'A', 'D'};
        vmod::KeyHold::hold(open ? vmod::KeyHold::Mode::Some : vmod::KeyHold::Mode::None, kKeys, 6);
        pay_day();
        turn_caliper(open, *settings);
        run_order(open);
        row::Offer offer;
        const brakes::Kit* fitted = brakes::Table::built_in().find(kit_of(model, *garage_now(), *settings));
        static constexpr const char* kFeels[] = {"Cold discs", "Warm discs: they bite best now", "Discs too hot", "The discs glow"};
        offer.line = "Discs, pads and calipers.  Fitted: " + (fitted ? fitted->name : std::string("Factory Brakes")) + ".  " + kFeels[g_feel.load() & 3] + ".";
        if (!open) {
            publish(std::move(offer));
            return;
        }

        const auto cash = [] {
            const int64_t c = g_cash.load();
            return c < 0 ? std::optional<int64_t>() : std::optional<int64_t>(c);
        };
        for (Key& key : keys_) {
            bool hit = false;
            if (foreground()) {
                const bool down = vmod::KeyHold::take(key.vk);
                hit = down && !key.down;
                key.down = down;
            }
#ifndef VMOD_PLAYER_BUILD
            int test = key.vk;
            hit = g_test_key.compare_exchange_strong(test, 0) || hit;
#endif
            if (!hit || order_) continue;
            if (key.turn != 0) {
                turn(key.turn, *settings);
                continue;
            }
            select(cash(), free, false);
        }
        if (pad_hit && !order_) select(cash(), free, true);
        offer.page = counter_.page(*garage_now(), cash(), free);
        // Ours costs nothing then, the shop's caliper may.
        if (const int64_t asks = g_caliper_price.load(); asks > 0 && caliper_.there() && !caliper_.own() && !offer.page->applied && (free || offer.page->price < 0)) {
            offer.page->status += "  (calipers: $" + std::to_string(asks) + ")";
        }
        publish(std::move(offer));
    }

    static void leave() {
        vmod::KeyHold::hold(vmod::KeyHold::Mode::None);
        vmod::KeyHold::drop();
    }

private:
    static void publish(row::Offer offer) {
        std::lock_guard<std::mutex> lock(g_offer_mutex);
        g_offer = std::move(offer);
    }

    struct Key {
        int vk;
        int turn;
        bool down = false;
    };

    static bool foreground() {
        DWORD pid = 0;
        const HWND front = GetForegroundWindow();
        if (front) GetWindowThreadProcessId(front, &pid);
        return pid == GetCurrentProcessId();
    }

    /// The kit that was bought, while its caliper goes on the wheel.
    struct Order {
        const brakes::Kit* kit;
        bool pays;          // the kit still has to be paid
        bool selected;      // the shop was told to fit the caliper
        int64_t had;        // all the player's money before that; -1: not known
        uint64_t until;
    };

    void select(std::optional<int64_t> cash, bool free, bool pad) {
        const auto press = counter_.press(*garage_now(), cash, free);
        if (press.what == garage::Counter::Press::What::Nothing) return;
        // The caliper goes on first: what the shop takes for it is part of the price.
        const bool pays = press.what == garage::Counter::Press::What::Pay;
        if (pays) VLOG("auto shop: %s for $%lld", press.kit->name.c_str(), static_cast<long long>(counter_.price()));
        else fit(*press.kit);
        const bool done = pad && caliper_.works() && caliper_.there() && !caliper_.own();  // the pad told the shop already
        order_ = Order{press.kit, pays, done, g_wealth.load(), GetTickCount64() + (done ? 2000 : 5000)};
    }

    static bool keys_reach_the_game() {
#ifndef VMOD_PLAYER_BUILD
        if (g_test_sender.load()) return true;
#endif
        return foreground();
    }
    static bool pressing() {
        return vmod::KeyHold::tapping(VK_LEFT) || vmod::KeyHold::tapping(VK_RIGHT) || vmod::KeyHold::tapping(VK_SPACE);
    }

    void turn(int by, const brakes_mod::Settings& settings) {
        counter_.turn(by);
        const std::string& kit = counter_.kit().id;
        const auto it = settings.calipers.find(kit);
        // The kit that is on the vehicle goes with the caliper that is on it.
        caliper_.want(kit == had_ || it == settings.calipers.end() ? 0 : static_cast<uint32_t>(it->second));
    }

    void turn_caliper(bool open, const brakes_mod::Settings& settings) {
        const uint64_t shown = g_caliper.load(), now = GetTickCount64();
        if (!open || shown == 0 || !settings.change_calipers) return;
        if (const int by = caliper_.see(static_cast<uint32_t>(shown), static_cast<uint32_t>(shown >> 32), now); by != 0 && !order_) turn(by, settings);
        if (pressing() || !keys_reach_the_game() || (order_ && order_->selected)) return;
        const bool worked = caliper_.works();
        if (const int way = caliper_.press(now)) vmod::KeyHold::tap(way < 0 ? VK_LEFT : VK_RIGHT, 60);
        if (worked && caliper_.stuck()) VWARN("auto shop: the shop's calipers do not turn: the vehicle keeps the ones it has");
    }

    void run_order(bool open) {
        if (!order_) return;
        const uint64_t now = GetTickCount64();
        if (!order_->selected) {
            // No such page, or it is the one on the vehicle already.
            if (!open || !caliper_.works() || caliper_.own() || now > order_->until) return finish_order(0, false);
            if (!caliper_.there() || pressing() || !keys_reach_the_game()) return;
            order_->had = g_wealth.load();
            order_->selected = true;
            order_->until = now + 2000;
            vmod::KeyHold::tap(VK_SPACE, 80);
            return;
        }
        const int64_t has = g_wealth.load();
        if (order_->had >= 0 && has >= 0 && has < order_->had) return finish_order(order_->had - has, true);
        if (now > order_->until) finish_order(0, true);
    }

    void finish_order(int64_t took, bool fitted) {
        const Order order = *order_;
        order_.reset();
        if (fitted) {
            caliper_.keep();
            VLOG("auto shop: the calipers of %s went on, the shop took $%lld", order.kit->name.c_str(), static_cast<long long>(took));
        }
        had_ = order.kit->id;
        if (!order.pays) return;
        if (const int64_t rest = counter_.price() - took; rest > 0) {
            payment_ = vmod::world::pay(rest, 1);
            return;
        }
        fit(*order.kit);
        counter_.paid(true);
    }

    void pay_day() {
        if (!payment_ || !payment_->finished()) return;
        const bool done = payment_->state.load() == vmod::world::State::Done;
        if (!done) VWARN("auto shop: the payment: %s", payment_->error.c_str());
        // One the game took and did not show in time is the player's all the same.
        const bool paid = done || payment_->accepted;
        payment_.reset();
        if (paid) fit(counter_.kit());
        counter_.paid(paid);
    }

    void fit(const brakes::Kit& kit) {
        garage::Garage garage = *garage_now();
        garage::Vehicle& vehicle = garage.vehicles[counter_.model()];
        if (kit.id != brakes::Table::built_in().kits.front().id) vehicle.owned.insert(kit.id);
        vehicle.fitted = kit.id;
        if (!vmod::write_file_atomic(file_, garage.text())) VWARN("garage.json cannot be written: these brakes are gone after the next start");
        VLOG("auto shop: vehicle 0x%016llX has %s now", static_cast<unsigned long long>(counter_.model()), kit.name.c_str());
        put(std::move(garage));
    }

    static void put(garage::Garage garage) {
        std::lock_guard<std::mutex> lock(g_settings_mutex);
        g_garage = std::make_shared<garage::Garage>(std::move(garage));
    }

    std::filesystem::path file_;
    garage::Counter counter_;
    vmod::world::PaymentHandle payment_;
    caliper::Follower caliper_;
    std::optional<Order> order_;
    std::string had_;  // the kit the vehicle has, whose caliper is on it
    bool there_ = false, pad_down_ = false;
    Key keys_[6] = {{VK_SPACE, 0}, {VK_RETURN, 0}, {VK_LEFT, -1}, {VK_RIGHT, 1}, {'A', -1}, {'D', 1}};
};

/// How long a hook took: the game may stand still meanwhile.
std::string took(const vmod::HookResult& hooked) {
    return "near " + std::to_string(hooked.near_ms) + " ms, written in " + std::to_string(hooked.write_ms) + " ms, " + std::to_string(hooked.attempts) + " attempt(s)";
}

/// Texts, money and the hook that finds the shop's page.
void open_shop(const vmod::Title& title) {
    const auto settings = settings_now();
    if (settings->auto_shop) {
        row::Places places;
        std::string why;
        if (settings->test_text_lookup) places.text_lookup = static_cast<uintptr_t>(settings->test_text_lookup);
        else places = row::places(title, &why);
        if (!places.text_lookup) {
            VWARN("auto shop: no brakes there: %s", why.c_str());
        } else if (!g_commands[kChanged].ok() || g_commands[kChanged].steal == 0) {
            VWARN("auto shop: no brakes there: another mod has \"%s\"", g_commands[kChanged].spec->name);
        } else {
            const vmod::world::Init money = vmod::world::init(title);
            g_can_pay = money.can_pay;
            if (!money.can_pay && !settings->buy_without_money) VWARN("auto shop: the game's money cannot be reached: nothing can be bought");
            g_selling = row::start(places, g_commands[kChanged]);
        }
    }
    const bool watching = settings->watch_menus;
    if (!g_selling.load() && !watching) return;
    const native::Bound& at = g_commands[kChanged];
    const vmod::HookResult hooked = at.ok() && at.steal ? vmod::hook_entry_args(at.address, at.steal, &field_changed) : vmod::HookResult{};
    if (hooked.ok) {
        VLOG("auto shop: ready (%s)", took(hooked).c_str());
        // Last: the shop does not wait for it.
        g_watching = watching && watch::start(g_commands[kAppended]);
        return;
    }
    VWARN("auto shop: \"%s\" cannot be watched: %s", at.spec->name, at.ok() ? hooked.error.c_str() : at.error.c_str());
    g_selling = false;
    g_watching = false;
}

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
    VLOG("running inside %s (%s)", at.spec->name, took(hooked).c_str());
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
    Shop shop(g_home.data / "garage.json");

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
    for (int i = kTopSpeed; i < kCommands; ++i) {
        if (!g_commands[i].ok()) VWARN("%s: %s: the mod does without", g_commands[i].spec->name, g_commands[i].error.c_str());
    }
    if (!all) {
        VWARN("this build of the game lacks a command the mod needs: nothing is changed");
        return;
    }
    if (let_the_shop_finish()) return;
    file.look();
    native::open_trace();
    Command inside = kTimer;
    if (!start(kTimer)) {
        inside = kFrameTime;
        if (!start(kFrameTime)) return;
    }

    open_shop(*title);

    brakes_mod::Pedal pedal;
    ULONGLONG looked = GetTickCount64(), started = looked;
    // A folder for each run: the next one must not write over this one's.
    SYSTEMTIME st;
    GetLocalTime(&st);
    wchar_t run[32];
    swprintf_s(run, L"%04u%02u%02u-%02u%02u%02u", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond);
    // On a thread of its own: a picture takes a while, and Windows waits for
    // this one with every key while the shop's row is chosen.
    std::thread pictures;
    if (g_watching.load()) {
        pictures = std::thread([folder = g_home.data / "menus" / run] {
            while (!wait(50)) watch::snapshots(folder);
        });
    }
    bool told_quiet = false;
    while (!wait_for_keys(8)) {
        const auto settings = settings_now();
        float down = pedal.read(*settings);
#ifndef VMOD_PLAYER_BUILD
        if (g_test_pedal.load() >= 0) down = g_test_pedal.load();
#endif
        g_pedal = down;
        shop.look(pedal.select());
        native::flush_trace();
        const ULONGLONG now = GetTickCount64();
        if (now - looked < 1000) continue;
        looked = now;
        file.look();
        // Nobody came by: the other command may be the livelier one.
        if (!told_quiet && now - started > 120'000 && native::runner_stats().jobs == 0) {
            if (inside == kTimer && !g_watching.load() && !g_selling.load() && stop_job() && start(kFrameTime)) {
                inside = kFrameTime;
                started = now;
            } else {
                VWARN("no script of the game came by: the mod can do nothing in this run");
                told_quiet = true;
            }
        }
    }
    Shop::leave();
    if (pictures.joinable()) pictures.join();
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
/// For tests: a key pressed at the auto shop's counter.
extern "C" __declspec(dllexport) void VodkaBrakes_TestKey(int vk) { g_test_key = vk; }
/// For tests: who gets the keys the mod presses, instead of the keyboard.
extern "C" __declspec(dllexport) void VodkaBrakes_TestSender(void (*send)(int vk, bool up)) {
    vmod::KeyHold::set_sender(send);
    g_test_sender = send != nullptr;
}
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
