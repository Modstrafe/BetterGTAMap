// Stronger brakes for a vehicle of the game, from outside its physics.
//
// Where the game keeps a vehicle's brakes is not known. What can be done is
// to watch how hard the game itself slows the vehicle down while the driver
// brakes, and to take a little more speed off: what a kit (brakes.h) with that
// much more torque would. All of it is arithmetic on samples; the game is
// touched by dllmain.cpp alone.
//
// What follows from working that way:
//   - the game's own braking is the measure. On ice it is weak, and so is what
//     is added; without any braking nothing is added;
//   - direction is never changed, only the speed: a slide stays a slide;
//   - brakes that are too hot, or race pads that are cold, do less than the game's:
//     then a part of the speed the game took is given back. Never more than it
//     took since the last look: a vehicle does not speed up by it.
#pragma once

#include <optional>
#include <string>

#include "brakes.h"

namespace assist {

struct Vec {
    double x = 0, y = 0, z = 0;
    double length() const;
};

struct Settings {
    double strongest_g = 3.5;  // the game's braking and ours together
    double most_added_g = 1.5;
    double least_share = 0.4;   // of the game's braking stays, however hot the discs are
    bool fade = true;           // false: no brakes are worse than the game's
    double slowest = 1.5;       // m/s: below it the game stops the vehicle alone
    double mass = 1500;         // kg: only for how hot the discs get
};

struct Sample {
    double seconds = 0;
    Vec position, velocity;  // metres, metres per second
    double pedal = 0;        // 0 to 1
    bool on_wheels = false;
};

/// Whether the velocity the game gives is what it is taken for: it must agree
/// with how the vehicle moves before anything is written with it.
class Trust {
public:
    enum class State { Learning, Yes, No };
    State add(const Sample& sample);
    State state() const { return state_; }

private:
    State state_ = State::Learning;
    bool have_ = false;
    Sample last_;
    Vec moved_, expected_;
    double span_ = 0;
    int good_ = 0, bad_ = 0;
};

/// One whole use of the brakes, for the log.
struct Report {
    double from_kmh = 0, to_kmh = 0, metres = 0, seconds = 0;
    double game_g = 0, added_g = 0;  // mean
    double celsius = 0;              // of the front discs, at the end
    std::string text(const std::string& kit) const;
};

class Assist {
public:
    /// Brakes as they are on this vehicle (`brakes::for_class`); nothing: switched
    /// off. New ones are cold, the same ones stay as hot as they were.
    void use(std::optional<brakes::Kit> kit, const Settings& settings);
    /// The driver is back in a vehicle that was left this long ago.
    void back(const brakes::Heat& heat, double seconds);
    /// Another vehicle, or none: cold discs, nothing remembered.
    void reset();
    /// The velocity the vehicle should have now; nothing: leave it alone.
    std::optional<Vec> step(const Sample& sample);
    /// The braking that has just ended.
    std::optional<Report> report();
    const brakes::Heat& heat() const { return heat_; }

private:
    void finish();

    std::optional<brakes::Kit> kit_;
    Settings settings_;
    brakes::Heat heat_;
    bool have_ = false;
    Sample last_;
    double left_at_ = 0;     // the speed the vehicle was left with at the last sample
    double own_ = 0;         // the game's own braking, m/s2, smoothed
    double pedal_ = 0;
    double grounded_at_ = -1, hit_at_ = -1;
    // The braking under way.
    bool braking_ = false;
    double from_ = 0, began_ = 0, metres_ = 0, game_ = 0, added_ = 0;
    std::optional<Report> report_;
};

}  // namespace assist
