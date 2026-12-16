#include "brakes.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <numbers>
#include <set>
#include <sstream>

#include "brakes_data.h"

namespace brakes {

using vmod::json::Value;

namespace {

constexpr double kPi = std::numbers::pi;
constexpr double kG = 9.81;
constexpr double kAir = 20.0;            // degrees
constexpr double kIntoDiscs = 0.92;      // of the heat; the rest goes into the pads
constexpr double kPeakSlip = 0.12;       // where a tyre holds best
constexpr double kSliding = 0.75;        // what a locked wheel has left of that
constexpr double kAbsHigh = 0.16, kAbsLow = 0.11;

double kelvin4(double celsius) { return std::pow(celsius + 273.15, 4); }

double capacity(const Rotor& r, double scale, double discs) { return 2.0 * r.ring_kg(scale) * r.specific_heat * discs; }

/// Watts the two discs of an axle lose.
double loss(const Rotor& r, double scale, double discs, double cooling, double speed, double celsius) {
    const double area = 2.0 * r.area(scale) * std::pow(discs, 2.0 / 3.0);  // a heavier disc of the same shape
    const double vents = r.fill < 0.8 ? 2.0 : 1.0;  // a vented disc has more surface than its faces
    const double air = (12.0 + 9.0 * std::pow(std::max(speed, 0.0), 0.8)) * area * vents * cooling * (celsius - kAir);
    return air + 0.8 * 5.67e-8 * area * (kelvin4(celsius) - kelvin4(kAir));
}

/// The grip of a tyre at `slip` (0 rolls, 1 locked), as a share of its best.
double tyre(double slip) {
    if (slip <= 0) return 0;
    if (slip < kPeakSlip) {
        const double s = slip / kPeakSlip;
        return s * (2.0 - s);
    }
    return 1.0 - (1.0 - kSliding) * std::min(1.0, (slip - kPeakSlip) / (1.0 - kPeakSlip));
}

bool within(const Value& v, double lo, double hi, double& out) {
    if (!v.is_number()) return false;
    out = v.as_num();
    return std::isfinite(out) && out >= lo && out <= hi;
}

bool read_friction(const Value& points, std::vector<std::pair<double, double>>& out) {
    for (const Value& p : points.a) {
        double t = 0, f = 0;
        if (p.a.size() != 2 || !within(p.a[0], -50, 3000, t) || !within(p.a[1], 0.05, 1, f)) return false;
        if (!out.empty() && t <= out.back().first) return false;
        out.emplace_back(t, f);
    }
    return out.size() >= 2;
}

}  // namespace

// ---- the table ---------------------------------------------------------------------

double Rotor::ring_kg(double scale) const {
    const double ro = radius * scale, ri = (radius - face) * scale;
    return kPi * (ro * ro - ri * ri) * thickness * fill * density;
}

double Rotor::inertia(double scale) const {
    const double ro = radius * scale, ri = (radius - face) * scale;
    return 0.5 * ring_kg(scale) * (ro * ro + ri * ri) + 0.5 * hat_kg * ri * ri;
}

double Rotor::area(double scale) const {
    const double ro = radius * scale, ri = (radius - face) * scale;
    return 2.0 * kPi * (ro * ro - ri * ri);
}

double Kit::friction_at(double celsius) const {
    if (friction.empty()) return 1.0;
    if (celsius <= friction.front().first) return friction.front().second;
    for (size_t i = 1; i < friction.size(); ++i) {
        const auto& [t0, f0] = friction[i - 1];
        const auto& [t1, f1] = friction[i];
        if (celsius <= t1) return f0 + (f1 - f0) * (celsius - t0) / (t1 - t0);
    }
    return friction.back().second;
}

const Kit* Table::find(std::string_view id) const {
    for (const Kit& k : kits) {
        if (k.id == id) return &k;
    }
    return nullptr;
}

const Class* Table::find_class(std::string_view id) const {
    for (const Class& c : classes) {
        if (c.id == id) return &c;
    }
    return nullptr;
}

const Class& Table::class_of_speed(double kmh) const {
    for (const Class& c : classes) {
        if (kmh > 0 && c.top_kmh > 0 && kmh <= c.top_kmh) return c;
    }
    return *find_class("standard");
}

Kit for_class(const Kit& kit, const Class& of) {
    Kit k = kit;
    k.discs = kit.factory ? of.stock_discs : of.discs;
    if (!kit.factory) return k;
    k.torque = of.stock_torque;
    k.cooling = of.stock_cooling;
    k.friction = of.stock_friction;
    return k;
}

int64_t price_for(const Kit& kit, const Class& of) {
    const double price = static_cast<double>(kit.price) + of.level * static_cast<double>(kit.price_top - kit.price);
    return static_cast<int64_t>(std::llround(price / 50.0)) * 50;
}

std::pair<double, double> best_at(const Kit& kit) {
    constexpr double kGood = 0.97;
    double from = kit.friction.front().first, to = kit.friction.back().first;
    // The first crossing upwards and the last one downwards.
    for (size_t i = 1; i < kit.friction.size(); ++i) {
        const auto& [t0, f0] = kit.friction[i - 1];
        const auto& [t1, f1] = kit.friction[i];
        if (f0 < kGood && f1 >= kGood) from = t0 + (t1 - t0) * (kGood - f0) / (f1 - f0);
        if (f0 >= kGood && f1 < kGood) to = t0 + (t1 - t0) * (f0 - kGood) / (f0 - f1);
    }
    return {from, to};
}

Feel feel(const Kit& kit, double celsius) {
    const auto [from, to] = best_at(kit);
    if (celsius > std::max(600.0, to)) return Feel::Glowing;
    if (celsius > to) return Feel::Hot;
    return celsius < from ? Feel::Cold : Feel::Right;
}

std::optional<Table> Table::parse(const Value& doc, std::string* error) {
    const auto fail = [&](const std::string& what) {
        if (error) *error = what;
        return std::nullopt;
    };
    if (doc["format"].as_int() != 1) return fail("not a table of brakes of format 1");
    Table table;
    double mm = 0;
    if (!within(doc["fit"]["clearance_mm"], 0, 50, mm)) return fail("fit.clearance_mm");
    table.clearance = mm / 1000.0;
    if (!within(doc["fit"]["smallest_scale"], 0.5, 1, table.smallest_scale)) return fail("fit.smallest_scale");

    for (const Value& v : doc["kits"].a) {
        Kit k;
        k.id = v["id"].as_str();
        k.name = v["name"].as_str();
        k.description = v["description"].as_str();
        const auto bad = [&](const std::string& what) { return fail("kit \"" + k.id + "\": " + what); };
        if (k.id.empty() || k.name.empty()) return bad("id or name is missing");
        if (table.find(k.id)) return bad("is there twice");
        k.price = v["price"].as_int(-1);
        if (k.price < 0) return bad("price");
        k.price_top = v["price_top"].as_int(k.price);
        if (k.price_top < k.price) return bad("price_top is less than price");
        for (const Value& n : v["needs"].a) k.needs.push_back(n.as_str());
        if (!within(v["torque"], 0.5, 2.5, k.torque)) return bad("torque is not between 0.5 and 2.5");
        if (!within(v["response_s"], 0.02, 1, k.response_s)) return bad("response_s");
        // Below 0 the rear wheels would lock first.
        if (!within(v["bias_margin"], 0, 0.3, k.bias_margin)) return bad("bias_margin is not between 0 and 0.3");
        if (!within(v["cooling"], 0.1, 5, k.cooling)) return bad("cooling");
        if (!read_friction(v["friction"], k.friction)) return bad("friction: two points or more, hotter and hotter");
        for (const auto& [key, corner] : {std::pair<const char*, Corner*>{"front", &k.front}, {"rear", &k.rear}}) {
            const Value& r = v[key]["rotor"];
            const Value& c = v[key]["caliper"];
            const Value& m = doc["materials"][r["material"].as_str()];
            Rotor& o = corner->rotor;
            double diameter = 0, thickness = 0, face = 0, over = 0;
            if (!within(r["diameter_mm"], 150, 480, diameter) || !within(r["thickness_mm"], 4, 60, thickness) ||
                !within(r["face_mm"], 15, 120, face) || face * 2 >= diameter || !within(r["fill"], 0.2, 1, o.fill) ||
                !within(r["hat_kg"], 0, 10, o.hat_kg) || !within(m["density"], 1000, 20000, o.density) ||
                !within(m["specific_heat"], 100, 5000, o.specific_heat)) {
                return bad(std::string(key) + ".rotor");
            }
            if (!within(c["kg"], 0.2, 20, corner->caliper_kg) || !within(c["over_mm"], 5, 80, over)) {
                return bad(std::string(key) + ".caliper");
            }
            o.radius = diameter / 2000.0;
            o.thickness = thickness / 1000.0;
            o.face = face / 1000.0;
            corner->caliper_over = over / 1000.0;
        }
        table.kits.push_back(std::move(k));
    }
    if (table.kits.empty() || table.kits.front().id != "stock" || table.kits.front().torque != 1.0 || !table.kits.front().needs.empty()) {
        return fail("the first kit must be \"stock\", with torque 1");
    }
    table.kits.front().factory = true;
    for (const Value& v : doc["classes"].a) {
        Class c;
        c.id = v["id"].as_str();
        c.name = v["name"].as_str();
        const Value& s = v["stock"];
        if (c.id.empty() || table.find_class(c.id) || !within(v["level"], 0, 1, c.level) || !within(v["mass"], 80, 80000, c.mass) ||
            !within(v["discs"], 0.05, 5, c.discs) || !within(v["top_kmh"], 0, 2000, c.top_kmh) || !within(s["torque"], 1, 2.5, c.stock_torque) ||
            !within(s["discs"], 0.05, 5, c.stock_discs) || !within(s["cooling"], 0.1, 5, c.stock_cooling) || !read_friction(s["friction"], c.stock_friction)) {
            return fail("class \"" + c.id + "\"");
        }
        std::istringstream names(v["vehicles"].as_str());
        for (std::string name; names >> name;) c.vehicles.insert(name);
        table.classes.push_back(std::move(c));
    }
    // Without any, every vehicle is taken for an ordinary car.
    if (!table.find_class("standard")) {
        if (!table.classes.empty()) return fail("there is no class \"standard\"");
        Class c;
        c.id = "standard";
        c.name = "car";
        c.stock_friction = table.kits.front().friction;
        table.classes.push_back(std::move(c));
    }
    // What a kit needs stands before it, so nothing needs itself in a circle.
    for (size_t i = 0; i < table.kits.size(); ++i) {
        for (const std::string& n : table.kits[i].needs) {
            const Kit* k = table.find(n);
            if (!k || k >= &table.kits[i]) return fail("kit \"" + table.kits[i].id + "\" needs \"" + n + "\", which does not come before it");
        }
    }
    return table;
}

const Table& Table::built_in() {
    static const Table table = [] {
        const auto parsed = vmod::json::parse({reinterpret_cast<const char*>(kBrakesData), sizeof kBrakesData});
        std::string error = parsed.error;
        auto t = parsed.ok() ? parse(parsed.value, &error) : std::nullopt;
        // The unit tests read the same bytes: a broken table does not get this far.
        return t ? std::move(*t) : Table{};
    }();
    return table;
}

// ---- a kit on a vehicle -------------------------------------------------------------

bool Vehicle::sane() const {
    const auto in = [](double v, double lo, double hi) { return std::isfinite(v) && v >= lo && v <= hi; };
    return in(mass, 80, 80000) && in(front_weight, 0.2, 0.8) && in(cg_height, 0.1, 3) && in(wheelbase, 0.8, 12) &&
           in(wheel_radius, 0.12, 1.2) && in(wheel_inertia, 0.05, 80) && in(rim_radius, 0.05, 1) && in(drag_area, 0, 20) &&
           in(grip, 0.2, 3) && in(stock_torque, 50, 200000);
}

std::optional<double> fit(const Table& table, const Kit& kit, double rim_radius) {
    double scale = 1.0;
    for (const Corner* c : {&kit.front, &kit.rear}) {
        scale = std::min(scale, (rim_radius - table.clearance - c->caliper_over) / c->rotor.radius);
    }
    // What the factory put there fits, by definition.
    if (kit.id == "stock") return std::max(scale, 0.4);
    if (scale < table.smallest_scale) return std::nullopt;
    return scale;
}

double front_share(const Vehicle& v, double grip) {
    // Braking at z moves z*h/L of the weight forward. An axle that carries a
    // share w of the weight and does a share b of the braking uses b*z/w of its
    // grip; the two are equal at b = w.
    return std::clamp(v.front_weight + grip * v.cg_height / v.wheelbase, 0.2, 0.95);
}

std::optional<Effect> effect(const Table& table, const Kit& kit, const Vehicle& v) {
    if (!v.sane() || table.kits.empty()) return std::nullopt;
    const auto scale = fit(table, kit, v.rim_radius);
    if (!scale) return std::nullopt;
    const Kit& stock = table.kits.front();
    const double stock_scale = fit(table, stock, v.rim_radius).value_or(1.0);

    Effect e;
    e.scale = *scale;
    e.response_s = kit.response_s;
    e.front_share = std::min(0.95, front_share(v, v.grip) + kit.bias_margin);
    // A smaller disc has a shorter lever. The stock torque is the vehicle's own,
    // whatever size its discs are.
    const double torque = v.stock_torque * kit.torque * (kit.id == "stock" ? 1.0 : *scale);
    e.front_torque = torque * e.front_share;
    e.rear_torque = torque - e.front_torque;
    // The front wheels lock first, when their share reaches what they carry.
    const double at_lock = v.front_weight / std::max(0.05, e.front_share - v.grip * v.cg_height / v.wheelbase);
    e.most_torque = 0.97 * std::min(1.0, at_lock) * v.grip * v.mass * kG * v.wheel_radius;
    for (const auto& [now, was] : {std::pair{&kit.front, &stock.front}, {&kit.rear, &stock.rear}}) {
        e.wheel_kg += 2.0 * (now->rotor.ring_kg(*scale) + now->rotor.hat_kg + now->caliper_kg);
        e.wheel_kg -= 2.0 * (was->rotor.ring_kg(stock_scale) + was->rotor.hat_kg + was->caliper_kg);
        e.wheel_inertia += 2.0 * (now->rotor.inertia(*scale) - was->rotor.inertia(stock_scale));
    }
    return e;
}

Stop stop(const Table& table, const Kit& kit, const Vehicle& v, double from, double to, double road, Heat& heat) {
    Stop out;
    out.after = heat;
    const auto e = effect(table, kit, v);
    if (!e || !(from > 0) || !(to >= 0) || from <= to || !(road > 0)) return out;

    struct Axle {
        const Rotor* rotor;
        double torque, inertia, spin, hold = 1, slid = 0;
        double* celsius;
    };
    Axle axles[2] = {
        {&kit.front.rotor, e->front_torque, 2 * (v.wheel_inertia + kit.front.rotor.inertia(e->scale)), from / v.wheel_radius, 1, 0, &heat.front},
        {&kit.rear.rotor, e->rear_torque, 2 * (v.wheel_inertia + kit.rear.rotor.inertia(e->scale)), from / v.wheel_radius, 1, 0, &heat.rear},
    };
    const double grip = v.grip * road;
    constexpr double dt = 0.0002;
    double speed = from, pedal = 0, slowing = 0, leaning = 0;
    const double end = std::max(to, 1.0);
    while (speed > end && out.seconds < 120) {
        pedal += (1.0 - pedal) * dt / e->response_s;
        leaning += (slowing - leaning) * dt / 0.08;  // the springs take a moment
        const double moved = leaning * v.cg_height / v.wheelbase / kG;
        const double carried[2] = {v.front_weight + moved, 1.0 - v.front_weight - moved};
        double want[2] = {}, sum = 0;
        for (int i = 0; i < 2; ++i) {
            want[i] = axles[i].torque * kit.friction_at(*axles[i].celsius);
            sum += want[i];
        }
        const double limit = v.abs || sum <= e->most_torque ? 1.0 : e->most_torque / sum;
        double force = 0.5 * 1.2 * v.drag_area * speed * speed + 0.012 * v.mass * kG;
        for (int i = 0; i < 2; ++i) {
            Axle& a = axles[i];
            const double slip = std::clamp(1.0 - a.spin * v.wheel_radius / speed, 0.0, 1.0);
            if (v.abs) {
                if (slip > kAbsHigh) a.hold = std::max(0.0, a.hold - 12.0 * dt);
                else if (slip < kAbsLow) a.hold = std::min(1.0, a.hold + 5.0 * dt);
            }
            const double braking = want[i] * limit * pedal * a.hold;
            const double push = tyre(slip) * grip * std::max(0.0, carried[i]) * v.mass * kG;
            *a.celsius += dt * (kIntoDiscs * braking * a.spin - loss(*a.rotor, e->scale, kit.discs, kit.cooling, speed, *a.celsius)) /
                          capacity(*a.rotor, e->scale, kit.discs);
            a.spin = std::max(0.0, a.spin + dt * (push * v.wheel_radius - braking) / a.inertia);
            a.slid = slip > 0.9 && speed > 5 ? a.slid + dt : 0;
            if (a.slid > 0.1) {
                (i == 0 ? out.front_locked : out.rear_locked) = true;
                if (i == 1 && !out.front_locked) out.rear_first = true;
            }
            force += push;
        }
        slowing = force / v.mass;
        out.metres += speed * dt;
        speed -= slowing * dt;
        out.seconds += dt;
    }
    if (to < end && slowing > 0.1) {  // the last metre per second
        out.metres += (speed * speed - to * to) / (2 * slowing);
        out.seconds += (speed - to) / slowing;
    }
    out.g = (from - to) / out.seconds / kG;
    out.after = heat;
    return out;
}

void cool(const Kit& kit, double scale, double speed, double seconds, Heat& heat) {
    for (double left = seconds; left > 1e-9;) {
        const double dt = std::min(0.05, left);
        left -= dt;
        heat.front -= dt * loss(kit.front.rotor, scale, kit.discs, kit.cooling, speed, heat.front) / capacity(kit.front.rotor, scale, kit.discs);
        heat.rear -= dt * loss(kit.rear.rotor, scale, kit.discs, kit.cooling, speed, heat.rear) / capacity(kit.rear.rotor, scale, kit.discs);
    }
}

void warm(const Kit& kit, double scale, double front_joules, double rear_joules, Heat& heat) {
    heat.front += front_joules / capacity(kit.front.rotor, scale, kit.discs);
    heat.rear += rear_joules / capacity(kit.rear.rotor, scale, kit.discs);
}

// ---- measuring ---------------------------------------------------------------------

namespace {
constexpr double kHard = 0.25 * kG;       // slowing less than this is not braking
constexpr double kJump = 120.0;           // m/s: faster is a teleport or a loading
constexpr double kWorthwhile = 40 / 3.6;  // a stop must take this much speed off
constexpr double kRest = 1.0;
}  // namespace

void Meter::reset() {
    have_ = false;
    way_ = 0;
    run_.clear();
}

std::optional<Meter::Result> Meter::add(double t, double x, double y, double z) {
    if (!have_) {
        have_ = true;
        t_ = t, x_ = x, y_ = y, z_ = z;
        return std::nullopt;
    }
    const double dt = t - t_;
    if (dt < 0.02) return std::nullopt;
    const double way = std::hypot(x - x_, y - y_, z - z_);
    const double v = way / dt;
    if (dt > 1.5 || v > kJump) {
        reset();
        have_ = true;
        t_ = t, x_ = x, y_ = y, z_ = z;
        return std::nullopt;
    }
    const double middle = t - dt / 2;
    t_ = t, x_ = x, y_ = y, z_ = z;
    way_ += way;
    const Point now{middle, v, way_ - way / 2};
    if (run_.empty()) {
        run_.push_back(now);
        return std::nullopt;
    }
    const Point& last = run_.back();
    const bool slowing = (last.v - v) / (middle - last.t) > kHard;
    if (slowing && v > kRest) {
        run_.push_back(now);
        return std::nullopt;
    }
    // At rest, or let go. The step into standing still is cut short by it and
    // says nothing about the brakes.
    auto done = finish();
    run_.assign(1, now);
    return done;
}

std::optional<Meter::Result> Meter::finish() {
    if (run_.size() < 4 || run_.front().v - run_.back().v < kWorthwhile) return std::nullopt;
    Result r;
    const Point &a = run_.front(), &b = run_.back(), &m = run_[run_.size() / 2];
    r.from_kmh = a.v * 3.6;
    r.to_kmh = b.v * 3.6;
    r.metres = b.way - a.way;
    r.seconds = b.t - a.t;
    r.g = (a.v - b.v) / r.seconds / kG;
    r.early = (a.v - m.v) / (m.t - a.t) / kG;
    r.late = (m.v - b.v) / (b.t - m.t) / kG;
    r.samples = run_.size();
    return r;
}

std::string Meter::text_of(const Result& r) {
    char text[200];
    std::snprintf(text, sizeof text, "%.0f to %.0f km/h in %.1f m and %.2f s: %.2f g (first half %.2f, second half %.2f; %zu samples)",
                  r.from_kmh, r.to_kmh, r.metres, r.seconds, r.g, r.early, r.late, r.samples);
    return text;
}

}  // namespace brakes
