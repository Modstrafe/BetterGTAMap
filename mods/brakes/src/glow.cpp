#include "glow.h"

#include <algorithm>
#include <cmath>

namespace glow {

std::optional<Light> of(double celsius) {
    constexpr double kDark = 480, kBright = 1000;  // a red nobody sees by day; orange
    if (!(celsius > kDark)) return std::nullopt;
    const double t = std::min(1.0, (celsius - kDark) / (kBright - kDark));
    Light l;
    l.r = static_cast<int>(170 + 85 * std::min(1.0, 2 * t));
    l.g = static_cast<int>(14 + 120 * t * t);
    l.b = static_cast<int>(2 + 26 * t * t * t);
    l.strength = static_cast<float>(0.08 + 0.92 * std::pow(t, 1.6));
    return l;
}

}  // namespace glow
