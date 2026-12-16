#include "transition.h"

#include <algorithm>
#include <cmath>
#include <utility>

#include <windows.h>

#include "premises.h"
#include "vmod/log.h"

namespace transition {

using vmod::json::Value;

namespace {

bool id_ok(const std::string& id) {
    if (id.empty() || id.size() > 48) return false;
    for (char ch : id) {
        const bool ok = (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') || ch == '.' ||
                        ch == '_' || ch == '-';
        if (!ok) return false;
    }
    return true;
}

bool number_within(const Value& value, double limit) {
    return value.is_number() && std::isfinite(value.as_num()) && std::fabs(value.as_num()) <= limit;
}

bool read_offset(const Value& value, float limit, Vec* out) {
    if (!value.is_array() || value.a.size() != 3) return false;
    for (size_t k = 0; k < 3; ++k) {
        if (!number_within(value.a[k], limit)) return false;
        (*out)[k] = static_cast<float>(value.a[k].as_num());
    }
    return true;
}

/// Missing: as it is. False for anything that is not a number in the range.
bool read_number(const Value& value, double low, double high, float* out) {
    if (value.is_null()) return true;
    if (!number_within(value, std::max(std::fabs(low), std::fabs(high))) || value.as_num() < low) return false;
    *out = static_cast<float>(value.as_num());
    return true;
}

float metres(const Vec& a, const Vec& b) {
    const float x = a[0] - b[0], y = a[1] - b[1], z = a[2] - b[2];
    return std::sqrt(x * x + y * y + z * z);
}

std::string problem_of(const Value& entry, const std::vector<Spec>& before, Spec* out) {
    if (!entry.is_object()) return "one is not a JSON object";
    Spec s;
    s.id = entry["id"].as_str();
    if (!id_ok(s.id))
        return "an \"id\" is empty, longer than 48 bytes or holds other than letters, digits, '.', '_', '-'";
    for (const Spec& other : before) {
        if (other.id == s.id) return s.id + " is there twice";
    }
    s.label = entry["label"].as_str();
    if (s.label.size() > 95) return s.id + ": \"label\" is longer than 95 bytes";
    const Value& access = entry["access"];
    if (!access.is_null()) {
        if (access.as_str() == "everyone")
            s.access = Access::Everyone;
        else if (access.as_str() != "owner")
            return s.id + ": \"access\" is not \"owner\" or \"everyone\"";
    }
    const Value& entrance = entry["entrance"];
    const Value& inside = entry["inside"];
    const Value& exit = entry["exit"];
    if (!read_offset(entrance["offset"], kMaxEntranceOffset, &s.entrance)) {
        return s.id + ": the \"offset\" of its \"entrance\" is not a usable [x, y, z]";
    }
    if (!read_offset(inside["offset"], kMaxInsideOffset, &s.inside)) {
        return s.id + ": the \"offset\" of its \"inside\" is not a usable [x, y, z]";
    }
    s.exit = s.inside;
    if (!exit["offset"].is_null() && !read_offset(exit["offset"], kMaxInsideOffset, &s.exit)) {
        return s.id + ": the \"offset\" of its \"exit\" is not a usable [x, y, z]";
    }
    if (!read_number(entrance["heading"], -100000.0, 100000.0, &s.entrance_heading) ||
        !read_number(inside["heading"], -100000.0, 100000.0, &s.inside_heading)) {
        return s.id + ": a \"heading\" is not a usable number";
    }
    if (!read_number(entrance["radius"], kMinRadius, kMaxRadius, &s.entrance_radius) ||
        !read_number(exit["radius"], kMinRadius, kMaxRadius, &s.exit_radius)) {
        return s.id + ": a \"radius\" is not between 0.5 and 5 metres";
    }
    if (metres(s.entrance, s.exit) <= s.entrance_radius + s.exit_radius ||
        metres(s.entrance, s.inside) <= s.entrance_radius) {
        return s.id + ": the way in and the way out are in the same place";
    }
    if (metres(s.inside, s.exit) > kMaxExitFromInside) {
        return s.id + ": the way out is more than 200 metres from where the player arrives";
    }
    *out = std::move(s);
    return {};
}

}  // namespace

const char* name(Access access) { return access == Access::Everyone ? "everyone" : "owner"; }

bool parse(const Value& list, std::vector<Spec>* out, std::string* error) {
    std::string problem;
    std::vector<Spec> specs;
    if (list.is_null()) {
        // None.
    } else if (!list.is_array()) {
        problem = "not a list";
    } else if (list.a.size() > kMaxPerProperty) {
        problem = "more than " + std::to_string(kMaxPerProperty) + " of one property";
    } else {
        for (const Value& entry : list.a) {
            Spec spec;
            problem = problem_of(entry, specs, &spec);
            if (!problem.empty()) break;
            specs.push_back(std::move(spec));
        }
    }
    if (!problem.empty()) {
        if (error) *error = "transitions: " + problem;
        return false;
    }
    if (out) *out = std::move(specs);
    return true;
}

Gate gate_of(const std::string& property, const Vec& position, bool owned, const Spec& spec) {
    Gate gate;
    gate.property = property;
    gate.owned = owned;
    gate.spec = spec;
    for (size_t k = 0; k < 3; ++k) {
        gate.entrance[k] = position[k] + spec.entrance[k];
        gate.inside[k] = position[k] + spec.inside[k];
        gate.exit[k] = position[k] + spec.exit[k];
    }
    return gate;
}

bool in_circle(const Vec& at, const Vec& centre, float radius) {
    const float x = at[0] - centre[0], y = at[1] - centre[1];
    return x * x + y * y <= radius * radius && std::fabs(at[2] - centre[2]) <= 1.8f;
}

// ---- the decisions -----------------------------------------------------------------

void Walker::configure(std::vector<Gate> gates) { gates_ = std::move(gates); }

std::optional<Walker::Trigger> Walker::trigger_at(const Vec& at) const {
    std::optional<Trigger> best;
    float nearest = 0;
    const auto offer = [&](const Gate& gate, bool entering) {
        const Trigger trigger{gate, entering};
        if (!in_circle(at, trigger.centre(), trigger.radius())) return;
        const float away = metres(at, trigger.centre());
        if (best && nearest <= away) return;
        best = trigger;
        nearest = away;
    };
    for (const Gate& gate : gates_) {
        if (gate.may_enter() && !broken_.count(gate.key())) offer(gate, true);
        offer(gate, false);  // out: always, and for everyone
    }
    return best;
}

Move Walker::move_for(const Trigger& trigger) const {
    Move move;
    move.to = trigger.target();
    move.heading = trigger.entering ? trigger.gate.spec.inside_heading : trigger.gate.spec.entrance_heading;
    move.from = std::make_pair(trigger.centre(), trigger.radius());
    move.what = (trigger.entering ? "the transition in through " : "the transition out through ") + trigger.gate.what();
    return move;
}

Move Walker::back_outside(const Gate& gate) const {
    Move move = move_for(Trigger{gate, false});
    move.from.reset();  // wherever they are
    return move;
}

std::optional<Move> Walker::leave() {
    std::optional<Move> move;
    if (inside_)
        move = back_outside(*inside_);
    else if (state_ == State::Moving && current_->entering)
        move = back_outside(current_->gate);
    inside_.reset();
    current_.reset();
    state_ = State::Idle;
    armed_ = false;
    return move;
}

void Walker::disarm(uint64_t now) {
    state_ = State::Idle;
    current_.reset();
    armed_ = false;
    quiet_until_ = now + settings_.cool_down_ms;
}

Step Walker::step(const Sample& sample, const std::function<Ready(const Gate&, const Vec& to)>& ready) {
    Step out;

    // The entrance somebody went in through is gone: they are put back
    // outside, whether or not this look tells where they are.
    if (inside_) {
        const auto same =
            std::find_if(gates_.begin(), gates_.end(), [&](const Gate& g) { return g.key() == inside_->key(); });
        if (same == gates_.end() || same->inside != inside_->inside || same->entrance != inside_->entrance) {
            out.move = back_outside(*inside_);
            out.note = "the player was inside " + inside_->what() + ", which is gone or was changed: put back outside";
            out.warning = true;
            inside_.reset();
            disarm(sample.now);
            return out;
        }
    }

    if (!sample.known) {
        last_.reset();
        // A wait or a watch ends here; a move that was asked for may well be
        // the reason that nobody can be read for a moment.
        if (state_ == State::Waiting) disarm(sample.now);
        if (state_ == State::Idle) armed_ = false;
        return out;
    }
    if (!seen_ && !gates_.empty()) {
        seen_ = true;
        for (const Gate& gate : gates_) {
            const float from_inside = metres(sample.at, gate.inside);
            if (from_inside > 30.0f || from_inside >= metres(sample.at, gate.entrance)) continue;
            out.move = back_outside(gate);
            out.note =
                "the game began with the player inside " + gate.what() + ", where nothing is up yet: put back outside";
            out.warning = true;
            last_ = sample.at;
            disarm(sample.now);
            return out;
        }
    }
    const bool jumped = last_ && metres(*last_, sample.at) > settings_.jump_metres;
    last_ = sample.at;
    if (inside_ && state_ == State::Idle && metres(sample.at, inside_->inside) > kMaxExitFromInside + kMaxRadius)
        inside_.reset();

    switch (state_) {
        case State::Moving: {
            out.needed = current_->target();
            if (metres(sample.at, current_->target()) <= 5.0f) {
                state_ = State::Watching;
                since_ = sample.now;
                if (current_->entering)
                    inside_ = current_->gate;
                else
                    inside_.reset();
                out.note = "the player arrived by " + move_for(*current_).what;
            } else if (sample.now - since_ > settings_.arrive_ms) {
                out.note = "the player did not arrive by " + move_for(*current_).what;
                out.warning = true;
                disarm(sample.now);
            }
            return out;
        }
        case State::Watching: {
            out.needed = current_->target();
            if (current_->entering && sample.at[2] < current_->target()[2] - settings_.fall_metres) {
                out.move = back_outside(current_->gate);
                out.note =
                    "the player fell after " + move_for(*current_).what +
                    ": nothing carries them there. Put back outside; this entrance is not used again in this run";
                out.warning = true;
                broken_.insert(current_->gate.key());
                inside_.reset();
                disarm(sample.now);
            } else if (sample.now - since_ > settings_.watch_ms) {
                disarm(since_);  // the cool-down counts from the arrival
            }
            return out;
        }
        case State::Idle:
        case State::Waiting: break;
    }

    if (jumped) {  // loaded, respawned, or "Set Destination"
        disarm(sample.now);
        return out;
    }
    const std::optional<Trigger> here = trigger_at(sample.at);
    if (!here) {
        if (state_ == State::Waiting) out.note = "the player walked away from " + current_->gate.what();
        state_ = State::Idle;
        current_.reset();
        armed_ = true;
        return out;
    }
    if (!armed_ || sample.now < quiet_until_) return out;
    if (sample.in_vehicle.value_or(false)) {
        state_ = State::Idle;
        current_.reset();
        return out;
    }
    if (!current_ || !current_->same(*here)) {
        state_ = State::Idle;
        current_ = here;
        stood_at_ = sample.at;
        since_ = sample.now;
        return out;
    }
    if (state_ == State::Idle) {
        if (metres(stood_at_, sample.at) > settings_.stand_metres) {
            stood_at_ = sample.at;
            since_ = sample.now;
            return out;
        }
        if (sample.now - since_ < settings_.stand_ms) return out;
        state_ = State::Waiting;
        since_ = sample.now;
    }
    // Waiting: for what the player will stand on.
    out.needed = current_->target();
    const Ready there = ready ? ready(current_->gate, current_->target()) : Ready::Yes;
    if (there == Ready::Yes) {
        out.move = move_for(*current_);
        state_ = State::Moving;
        since_ = sample.now;
        armed_ = false;
    } else if (there == Ready::Never || sample.now - since_ > settings_.wait_ms) {
        out.note = "no transition through " + current_->gate.what() +
                   (there == Ready::Never
                        ? ": the objects on the other side cannot be there (the property is not owned, or the "
                          "game did not make them)"
                        : ": the objects on the other side were not there in time");
        out.warning = true;
        disarm(sample.now);
    }
    return out;
}

// ---- in the game ---------------------------------------------------------------------

namespace {

// All of it on the estate thread.
bool g_on = false;
Walker g_walker;

void carry_out(const Step& step) {
    premises::focus(step.needed);
    if (!step.note.empty()) {
        if (step.warning)
            VWARN("transition: %s", step.note.c_str());
        else
            VLOG("transition: %s", step.note.c_str());
    }
    if (step.move) premises::move_player(step.move->what, step.move->to, step.move->heading, step.move->from);
}

void look() {
    Sample sample;
    sample.now = GetTickCount64();
    if (const auto player = premises::player()) {
        sample.known = true;
        sample.at = player->at;
    }
    carry_out(g_walker.step(sample, [](const Gate& gate, const Vec& to) {
        switch (premises::ready_at(gate.property, to)) {
            case premises::Ready::Yes: return Ready::Yes;
            case premises::Ready::NotYet: return Ready::NotYet;
            case premises::Ready::Never: return Ready::Never;
        }
        return Ready::Never;
    }));
}

}  // namespace

void start(const Settings& settings) {
    g_walker = Walker(settings);
    g_on = true;
}

void configure(std::vector<Gate> gates) {
    if (!g_on) return;
    VLOG("transition: %zu entrance(s) with a way inside", gates.size());
    g_walker.configure(std::move(gates));
    if (g_walker.inside()) look();
}

void bought(const std::string& property) {
    if (!g_on) return;
    std::vector<Gate> gates = g_walker.gates();
    for (Gate& gate : gates) gate.owned = gate.owned || gate.property == property;
    g_walker.configure(std::move(gates));
}

void tick() {
    if (g_on && !g_walker.gates().empty())
        look();
    else if (g_on && g_walker.inside())
        look();
}

void stop() {
    if (!g_on) return;
    g_on = false;
    if (const std::optional<Move> move = g_walker.leave()) {
        VLOG("transition: the mod leaves and the player is inside: put back outside");
        premises::move_player(move->what, move->to, move->heading, move->from);
    }
    premises::focus(std::nullopt);
}

}  // namespace transition
