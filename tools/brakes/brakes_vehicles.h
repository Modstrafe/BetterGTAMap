// SYNTHETIC vehicles to try brakes on: one of each class, made up from what
// such cars are like in general. They are not the game's vehicles, whose
// values nobody has read.
#pragma once

#include <string>
#include <utility>
#include <vector>

#include "brakes.h"

namespace brakes::made_up {

/// Stock brakes that slow a vehicle by `g`: what its tyres would hold is more.
inline Vehicle of(Vehicle v, double g) {
    v.stock_torque = g * v.mass * 9.81 * v.wheel_radius;
    return v;
}

//                                  mass  front  height base  wheel inert. rim    air   grip
inline Vehicle compact() { return of({1120, 0.61, 0.53, 2.50, 0.300, 0.75, 0.177, 0.66, 0.92, 0, true}, 0.82); }
inline Vehicle sedan() { return of({1620, 0.54, 0.55, 2.85, 0.330, 1.10, 0.205, 0.64, 0.96, 0, true}, 0.84); }
inline Vehicle sports() { return of({1480, 0.52, 0.47, 2.60, 0.335, 1.15, 0.232, 0.68, 1.06, 0, true}, 0.90); }
inline Vehicle supercar() { return of({1430, 0.42, 0.44, 2.65, 0.345, 1.30, 0.246, 0.72, 1.15, 0, true}, 0.95); }
inline Vehicle muscle() { return of({1760, 0.55, 0.52, 2.75, 0.340, 1.20, 0.218, 0.82, 0.98, 0, true}, 0.78); }
/// An old car without ABS.
inline Vehicle classic() { return of({1540, 0.56, 0.58, 2.80, 0.330, 1.15, 0.195, 0.95, 0.85, 0, false}, 0.62); }
inline Vehicle van() { return of({2350, 0.53, 0.80, 3.40, 0.345, 1.50, 0.205, 1.45, 0.88, 0, true}, 0.72); }

inline std::vector<std::pair<std::string, Vehicle>> all() {
    return {{"compact", compact()}, {"sedan", sedan()}, {"sports", sports()}, {"supercar", supercar()},
            {"muscle", muscle()}, {"classic, no ABS", classic()}, {"van", van()}};
}

}  // namespace brakes::made_up
