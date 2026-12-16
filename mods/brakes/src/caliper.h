// The game's caliper on the wheel goes along with the kit on offer: the mod
// turns the shop's own page to it, one press at a time, and looks after each
// where that page is now. Only what to press; no game and no keyboard in here.
#pragma once

#include <cstdint>

namespace caliper {

class Follower {
public:
    /// The page is closed, or another vehicle stands there.
    void leave() { *this = Follower(); }

    /// What the page shows, counted from 1. The first one is the vehicle's own.
    /// Returns -1 or 1 when somebody else turned it (a pad: its buttons cannot be
    /// kept from the game), otherwise 0.
    int see(uint32_t at, uint32_t of, uint64_t now) {
        if (at == 0 || of == 0) return 0;
        if (home_ == 0) home_ = want_ = at;
        const uint32_t was = at_;
        at_ = at;
        of_ = of;
        if (was == 0 || was == at) return 0;
        tries_ = 0;
        int by = at > was ? 1 : -1;
        if ((at > was ? at - was : was - at) > 1) by = -by;  // round the end
        if (pressed_ == by && now - pressed_at_ < 1000) return 0;
        stuck_ = false;
        return by;
    }

    /// The kit on offer goes with this one; 0, or one the shop has not: the vehicle's own.
    void want(uint32_t which) { want_ = which == 0 || which > of_ ? home_ : which; }
    /// The one on the wheel was bought: it is the vehicle's own now.
    void keep() { home_ = want_; }

    /// Which way to press now: -1 left, 1 right, 0 not at all.
    int press(uint64_t now) {
        if (home_ == 0 || stuck_ || at_ == want_) return 0;
        if (tries_ != 0 && now - pressed_at_ < 400) return 0;
        if (tries_ == 4) {
            stuck_ = true;
            return 0;
        }
        ++tries_;
        pressed_at_ = now;
        pressed_ = want_ > at_ ? 1 : -1;
        return pressed_;
    }

    /// There is a page to turn, and it turns.
    bool works() const { return home_ != 0 && !stuck_; }
    bool stuck() const { return stuck_; }
    bool there() const { return home_ != 0 && at_ == want_; }
    /// Select would change nothing: the vehicle has it.
    bool own() const { return want_ == home_; }

private:
    uint32_t home_ = 0, want_ = 0, at_ = 0, of_ = 0;
    uint64_t pressed_at_ = 0;
    int pressed_ = 0, tries_ = 0;
    bool stuck_ = false;
};

}  // namespace caliper
