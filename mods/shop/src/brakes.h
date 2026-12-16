// Brake kits: what there is to buy (sdk/data/brakes.json), what a kit does to
// a vehicle, and how that vehicle then stops.
//
// Everything here is arithmetic on numbers it is given. Nothing reads or
// changes the game: where the game keeps a vehicle's brakes is not known
// (capability "vehicle.handling"). `workshop.h` has the one door through which
// a kit would reach the game, and it is closed until somebody finds out.
//
// The rules a kit follows, whatever the numbers in the file say:
//   - tyres stop a vehicle, brakes only use what the tyres have: more torque
//     than the tyres can hold buys a margin against fade, not a shorter stop;
//   - the rear wheels never lock before the front ones (`front_share`), so a
//     kit cannot turn a vehicle round;
//   - a vehicle without ABS is not given more torque than its tyres hold on a
//     dry road (`Effect::most_torque`), so a kit does not make it slide.
//
// Units: metres, kilograms, seconds, newton metres, degrees Celsius.
#pragma once

#include <algorithm>
#include <cstdint>
#include <optional>
#include <set>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#include "vmod/json.h"

namespace brakes {

struct Rotor {
    double radius = 0;
    double thickness = 0;
    double face = 0;  // how wide the ring is that the pads touch
    double fill = 1;  // how much of the ring is not air
    double hat_kg = 0;
    double density = 0;
    double specific_heat = 0;

    double ring_kg(double scale = 1) const;
    double inertia(double scale = 1) const;
    /// Of both faces.
    double area(double scale = 1) const;
};

struct Corner {
    Rotor rotor;
    double caliper_kg = 0;
    double caliper_over = 0;  // how far the caliper reaches beyond the disc
};

struct Kit {
    std::string id, name, description;
    int64_t price = 0;      // for the cheapest vehicles,
    int64_t price_top = 0;  // and for the most expensive ones
    /// Kits the player must own, on any vehicle, before this one is sold.
    std::vector<std::string> needs;
    double torque = 1;        // times what the vehicle's own brakes can do
    double response_s = 0.2;  // the pedal's delay (first order)
    double bias_margin = 0;   // how much more than needed the front wheels brake
    double cooling = 1;
    /// The brakes the vehicle was built with: what they can do beyond its best
    /// braking is a margin against fade, and stops nothing sooner.
    bool factory = false;
    double discs = 1;  // weight of the discs, times what front and rear say (`for_class`)
    /// Temperature and what is left of the torque there, hotter and hotter.
    std::vector<std::pair<double, double>> friction;
    Corner front, rear;

    double friction_at(double celsius) const;
    /// The share of the vehicle's own best braking it gets with such grip.
    double share(double grip) const { return factory ? std::min(1.0, torque * grip) : torque * grip; }
};

/// How a pair of brakes feels at a temperature.
enum class Feel { Cold, Right, Hot, Glowing };
Feel feel(const Kit& kit, double celsius);
/// Where the pads hold best, in degrees: [0.97 of it or more].
std::pair<double, double> best_at(const Kit& kit);

/// What kind of vehicle it is: how strong the brakes it was built with are, and
/// what brakes for it cost.
struct Class {
    std::string id, name;
    double level = 0;    // of price, 0 to 1
    double mass = 1500;
    double discs = 1;    // how large discs go into its wheels, by weight
    double top_kmh = 0;  // a vehicle nobody listed belongs to the first class that is as fast; 0: to none
    double stock_torque = 1, stock_discs = 1, stock_cooling = 1;
    std::vector<std::pair<double, double>> stock_friction;
    std::set<std::string> vehicles;  // names of models
};

struct Table {
    std::vector<Kit> kits;  // the first is "stock"
    std::vector<Class> classes;
    double clearance = 0;
    double smallest_scale = 1;

    const Kit* find(std::string_view id) const;
    const Class* find_class(std::string_view id) const;
    /// By how fast it can go; "standard" when that is not known (0).
    const Class& class_of_speed(double kmh) const;
    /// Nothing, and why, when anything in it is wrong: half a table of brakes
    /// is worse than none.
    static std::optional<Table> parse(const vmod::json::Value& doc, std::string* error);
    /// The table this mod was built with.
    static const Table& built_in();
};

/// The kit as it is on a vehicle of this class: the factory brakes are its own.
Kit for_class(const Kit& kit, const Class& of);
/// What it costs there, in whole fifties.
int64_t price_for(const Kit& kit, const Class& of);

struct Vehicle {
    double mass = 1500;
    double front_weight = 0.55;  // share of the weight on the front wheels, at rest
    double cg_height = 0.52;
    double wheelbase = 2.7;
    double wheel_radius = 0.33;
    double wheel_inertia = 1.1;  // one wheel with its tyre, without brakes
    double rim_radius = 0.2;     // inside the rim, where the brakes must fit
    double drag_area = 0.65;     // Cd times the front area
    double grip = 1.0;           // of its tyres on a dry road
    double stock_torque = 4000;  // of all four stock brakes together
    bool abs = true;

    bool sane() const;
};

/// How much a kit's discs have to shrink to fit the wheel: 1, or down to
/// `smallest_scale`. Nothing: the wheel is too small for it.
std::optional<double> fit(const Table& table, const Kit& kit, double rim_radius);

/// The smallest share of braking for the front wheels at which the rear ones
/// do not lock first, on any road up to `grip`.
double front_share(const Vehicle& vehicle, double grip);

/// What a kit changes, for whoever puts it into a game.
struct Effect {
    double scale = 1;
    double front_torque = 0, rear_torque = 0;  // both wheels of the axle, brakes at their best
    /// A vehicle without ABS: at most this much of either torque is used (both axles).
    double most_torque = 0;
    double front_share = 0.6;
    double response_s = 0.2;
    double wheel_kg = 0;       // more (or less) weight at all four wheels than stock
    double wheel_inertia = 0;  // the same for what has to be spun up
};

std::optional<Effect> effect(const Table& table, const Kit& kit, const Vehicle& vehicle);

struct Heat {
    double front = 20, rear = 20;
};

struct Stop {
    double metres = 0;
    double seconds = 0;
    double g = 0;  // mean
    bool front_locked = false, rear_locked = false;
    bool rear_first = false;  // the rear wheels locked while the front ones still rolled
    Heat after;
};

/// Full brakes from `from` to `to` (metres per second) in a straight line on a
/// road that gives `road` of the tyres' dry grip. `heat` is how hot the discs
/// are and is left as the stop leaves them.
Stop stop(const Table& table, const Kit& kit, const Vehicle& vehicle, double from, double to, double road, Heat& heat);

/// The discs after `seconds` of driving at `speed` without braking.
void cool(const Kit& kit, double scale, double speed, double seconds, Heat& heat);
/// The discs after braking has put this much heat into each axle's pair.
void warm(const Kit& kit, double scale, double front_joules, double rear_joules, Heat& heat);

// ---- measuring the game's own braking ----------------------------------------------

/// Finds hard stops in where the player was and when, and says how hard they
/// were: the first thing to know about the game's brakes, and all of it comes
/// from positions the mod reads anyway (live.h).
class Meter {
public:
    struct Result {
        double from_kmh = 0, to_kmh = 0, metres = 0, seconds = 0;
        double g = 0;       // mean over the stop
        double early = 0, late = 0;  // g in its first and its second half
        size_t samples = 0;
    };
    /// A place the player was at. A result when a stop has just ended.
    std::optional<Result> add(double seconds, double x, double y, double z);
    void reset();
    static std::string text_of(const Result& result);

private:
    struct Point { double t, v, way; };
    std::optional<Result> finish();
    bool have_ = false;
    double t_ = 0, x_ = 0, y_ = 0, z_ = 0, way_ = 0;
    std::vector<Point> run_;
};

}  // namespace brakes
