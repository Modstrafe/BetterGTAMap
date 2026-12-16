#include "assist.h"

#include <algorithm>
#include <cmath>
#include <cstdio>

namespace assist {

namespace {
constexpr double kG = 9.81;
constexpr double kPressed = 0.05;
constexpr double kSmooth = 0.10;      // s: the game's braking is noisy from frame to frame
constexpr double kGap = 0.25;         // s without a sample: start over
// Slowing harder than this is not brakes. The game's own do 2.1 to 2.5 g, once
// 3.6 (measured 2026-12-16, a Progen Emerus); a wall does ten times that.
constexpr double kHit = 6 * kG;
constexpr double kAfterHit = 0.4;     // s
constexpr double kWheelsOff = 0.2;    // s a wheel may be in the air
constexpr double kIntoDiscs = 0.9;
constexpr double kRolling = 0.04 * kG;  // slowing less than this is not braking

Vec minus(const Vec& a, const Vec& b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
}  // namespace

double Vec::length() const { return std::sqrt(x * x + y * y + z * z); }

// ---- is the velocity one ------------------------------------------------------

Trust::State Trust::add(const Sample& s) {
    if (state_ != State::Learning) return state_;
    const auto again = [&] {
        moved_ = expected_ = {};
        span_ = 0;
    };
    const double dt = s.seconds - last_.seconds;
    if (!have_ || dt <= 0 || dt > kGap) {
        have_ = true;
        last_ = s;
        again();
        return state_;
    }
    const Vec step = minus(s.position, last_.position);
    moved_ = {moved_.x + step.x, moved_.y + step.y, moved_.z + step.z};
    expected_.x += (s.velocity.x + last_.velocity.x) / 2 * dt;
    expected_.y += (s.velocity.y + last_.velocity.y) / 2 * dt;
    expected_.z += (s.velocity.z + last_.velocity.z) / 2 * dt;
    span_ += dt;
    last_ = s;
    if (span_ < 0.5) return state_;
    // Standing still proves nothing: a wrong command may well answer zero.
    const double way = std::max(moved_.length(), expected_.length());
    if (way >= 2.0) {
        if (minus(moved_, expected_).length() < 0.15 * way) {
            if (++good_ >= 4) state_ = State::Yes;
        } else {
            good_ = 0;
            if (++bad_ >= 40) state_ = State::No;
        }
    }
    again();
    return state_;
}

// ---- braking --------------------------------------------------------------------

std::string Report::text(const std::string& kit) const {
    char line[240];
    std::snprintf(line, sizeof line, "%s: %.0f to %.0f km/h in %.1f m and %.1f s; the game %.2f g, the kit %+.2f g; front discs %.0f C",
                  kit.c_str(), from_kmh, to_kmh, metres, seconds, game_g, added_g, celsius);
    return line;
}

void Assist::use(std::optional<brakes::Kit> kit, const Settings& settings) {
    if (!kit || !kit_ || kit->id != kit_->id) heat_ = {};
    kit_ = std::move(kit);
    settings_ = settings;
}

void Assist::back(const brakes::Heat& heat, double seconds) {
    heat_ = heat;
    if (kit_) brakes::cool(*kit_, 1.0, 0, std::clamp(seconds, 0.0, 3600.0), heat_);
}

void Assist::reset() {
    finish();
    heat_ = {};
    have_ = false;
    own_ = pedal_ = 0;
    grounded_at_ = hit_at_ = -1;
}

void Assist::finish() {
    if (braking_ && from_ - left_at_ > 20 / 3.6 && last_.seconds > began_) {
        Report r;
        r.from_kmh = from_ * 3.6;
        r.to_kmh = left_at_ * 3.6;
        r.metres = metres_;
        r.seconds = last_.seconds - began_;
        r.game_g = game_ / r.seconds / kG;
        r.added_g = added_ / r.seconds / kG;
        r.celsius = heat_.front;
        report_ = r;
    }
    braking_ = false;
}

std::optional<Report> Assist::report() {
    auto r = report_;
    report_.reset();
    return r;
}

std::optional<Vec> Assist::step(const Sample& s) {
    const double speed = s.velocity.length();
    if (!std::isfinite(speed) || !std::isfinite(s.seconds)) return std::nullopt;
    const double dt = s.seconds - last_.seconds;
    if (have_ && dt >= 0 && dt < 0.004) return std::nullopt;  // the same frame again
    if (!have_ || dt < 0 || dt > kGap) {
        finish();
        have_ = true;
        own_ = pedal_ = 0;
        last_ = s;
        left_at_ = speed;
        return std::nullopt;
    }

    // Against the speed the vehicle was left with, so what was taken off last
    // time does not count as the game's. If the game ignored it, the vehicle
    // comes out faster than that and less is added: it cannot run away.
    double slowing = (left_at_ - speed) / dt;
    if (speed > 0.5) slowing -= kG * s.velocity.z / speed;  // uphill is not braking
    if (slowing > kHit) hit_at_ = s.seconds;
    const bool hit = hit_at_ >= 0 && s.seconds - hit_at_ < kAfterHit;
    if (s.on_wheels) grounded_at_ = s.seconds;
    const bool grounded = grounded_at_ >= 0 && s.seconds - grounded_at_ <= kWheelsOff;

    const bool pressed = s.pedal > kPressed && speed > settings_.slowest && grounded;
    const double before = left_at_;
    double off = 0;
    if (pressed && kit_) {
        if (!hit) own_ += (slowing - own_) * (1 - std::exp(-dt / kSmooth));
        pedal_ += (std::min(1.0, s.pedal) - pedal_) * (1 - std::exp(-dt / kit_->response_s));
        const double game = std::max(0.0, own_);
        const double grip = 0.65 * kit_->friction_at(heat_.front) + 0.35 * kit_->friction_at(heat_.rear);
        double more = (std::max(kit_->share(grip), settings_.least_share) - 1) * game;
        // Room is left for what the game does right now, not only on average.
        if (more > 0) more = std::max(0.0, std::min({more, settings_.strongest_g * kG - std::max(game, slowing), settings_.most_added_g * kG}));
        if (!hit && game > kRolling) {
            if (more > 0) off = std::max(0.0, std::min(more * pedal_ * dt, speed - settings_.slowest));
            else if (settings_.fade) off = -std::min(-more * pedal_ * dt, std::max(0.0, before - speed));
        }
        if (!braking_) {
            braking_ = true;
            from_ = before;
            began_ = last_.seconds;
            metres_ = game_ = added_ = 0;
        }
        game_ += before - speed;
        added_ += off;
        metres_ += (before + speed) / 2 * dt;
        const double joules = kIntoDiscs * settings_.mass * speed * (game * dt + off);
        brakes::warm(*kit_, 1.0, 0.65 * joules, 0.35 * joules, heat_);
    } else {
        finish();
        own_ = pedal_ = 0;
    }
    if (kit_) brakes::cool(*kit_, 1.0, speed, dt, heat_);

    last_ = s;
    left_at_ = speed - off;
    if (off == 0) return std::nullopt;
    const double keep = left_at_ / speed;
    return Vec{s.velocity.x * keep, s.velocity.y * keep, s.velocity.z * keep};
}

}  // namespace assist
