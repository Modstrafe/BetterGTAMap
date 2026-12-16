#include "purchases.h"

#include <utility>

#include "catalog.h"

namespace shop {

Purchases::Answer Purchases::request(const std::string& id) {
    Answer answer;
    const Item* item = shop_.catalog().find(id);
    if (!item) {
        answer.reason = "not in the catalog";
        return answer;
    }
    if (!shop_.record_readable()) {
        answer.reason = "the ownership record is unreadable: nothing is sold until it is repaired";
        return answer;
    }
    if (shop_.owns(id)) {
        answer.reason = "owned already";
        return answer;
    }
    if (!item->for_sale) {
        answer.reason = "not for sale";
        return answer;
    }
    Entry entry;
    entry.id = id;
    entry.price = item->price;
    if (item->price <= 0) {
        entry.charge = false;
        answer.reason = "free";
    } else {
        const std::string asked = format_money(item->price, "$");
        const std::optional<int64_t> have = wallet::money();
        if (!have) {
            if (!buy_without_money_) {
                answer.reason = "the money is not known (shop.json \"buy_without_money\" is false)";
                return answer;
            }
            entry.charge = false;
            answer.reason = "the money is not known: recorded, the price " + asked + " will NOT be charged";
        } else if (*have <= item->price) {
            // The game's take leaves at least 1 in the pocket.
            answer.reason = "not enough money: " + format_money(*have, "$") + " for " + asked;
            return answer;
        } else {
            answer.reason = asked + " will be asked of the pocket (" + format_money(*have, "$") +
                            " now) once the purchase is written down";
        }
    }
    {
        std::lock_guard<std::mutex> lock(mutex_);
        if (busy_locked(id)) {
            answer.reason = "being bought already";
            return answer;
        }
        entries_.push_back(std::move(entry));
    }
    answer.accepted = true;
    return answer;
}

std::vector<Purchases::Event> Purchases::recover() {
    std::vector<Event> out;
    bool saved = true;
    for (const Pending& left : shop_.adopt_pending(&saved)) {
        Event event;
        event.kind = Kind::Recovered;
        event.id = left.id;
        event.price = left.price;
        event.note = std::string("the last run wrote this purchase down and did not finish it (begun ") +
                     left.asked_at + "): owned now" +
                     (left.charge ? "; whether the money was taken is not known" : "; no charge was due") +
                     (saved ? "" : "; the record could NOT be written");
        out.push_back(std::move(event));
    }
    return out;
}

bool Purchases::advance(Entry& entry, std::vector<Event>& out) {
    for (;;) {
        switch (entry.stage) {
            case Stage::Requested: {
                // Owned meanwhile by another road, or written down already:
                // a second charge for the same property is never asked for.
                if (shop_.owns(entry.id) || shop_.pending_now(entry.id)) return true;
                if (!shop_.note_intent(entry.id, entry.price, entry.charge)) {
                    Event event;
                    event.kind = Kind::Refused;
                    event.id = entry.id;
                    event.price = entry.price;
                    event.note = "the purchase could not be written into the ownership record: nothing was charged";
                    out.push_back(std::move(event));
                    return true;
                }
                if (entry.charge) {
                    entry.handle = wallet::ask(entry.price);
                    entry.stage = Stage::Charging;
                } else {
                    entry.note = "no charge";
                    entry.stage = Stage::Owning;
                }
                break;
            }
            case Stage::Charging: {
                const wallet::ChargeState state = entry.handle ? entry.handle->state() : wallet::ChargeState::NotTaken;
                if (state == wallet::ChargeState::Waiting) return false;
                entry.note = entry.handle ? entry.handle->note() : "there was nothing to ask";
                if (state == wallet::ChargeState::NotTaken) {
                    Event event;
                    event.kind = Kind::Refused;
                    event.id = entry.id;
                    event.price = entry.price;
                    event.note = "the money was not taken (" + entry.note + "): not owned";
                    out.push_back(std::move(event));
                    // Until this is on the disk, the pending entry there would
                    // make the property owned at the next start.
                    entry.dropped = true;
                    if (shop_.drop_intent(entry.id)) return true;
                    entry.stage = Stage::Saving;
                    break;
                }
                entry.charged = state == wallet::ChargeState::Taken;
                if (!entry.charged) entry.note = "the charge was accepted but not seen to arrive (" + entry.note + ")";
                entry.stage = Stage::Owning;
                break;
            }
            case Stage::Owning: {
                const bool saved = shop_.own(entry.id, entry.price);
                Event event;
                event.kind = Kind::Bought;
                event.id = entry.id;
                event.price = entry.price;
                event.charged = entry.charged;
                event.note = entry.note;
                out.push_back(std::move(event));
                if (saved) return true;
                entry.stage = Stage::Saving;
                break;
            }
            case Stage::Saving: {
                if (entry.dropped) return shop_.write_record();
                if (shop_.write_record()) {
                    if (entry.told_not_saved) {
                        Event event;
                        event.kind = Kind::Saved;
                        event.id = entry.id;
                        event.price = entry.price;
                        event.charged = entry.charged;
                        event.note = "the ownership record is written now";
                        out.push_back(std::move(event));
                    }
                    return true;
                }
                if (!entry.told_not_saved) {
                    entry.told_not_saved = true;
                    Event event;
                    event.kind = Kind::NotSaved;
                    event.id = entry.id;
                    event.price = entry.price;
                    event.charged = entry.charged;
                    // The pending entry is still on the disk: should this run
                    // end before a write gets through, the next start makes
                    // the purchase owned (`recover`).
                    event.note = "owned, but the ownership record could not be written; it is tried again";
                    out.push_back(std::move(event));
                }
                return false;
            }
        }
    }
}

std::vector<Purchases::Event> Purchases::step() {
    std::vector<Event> out;
    std::vector<Entry> work;
    {
        // The files are written without the lock (a "Buy" on the game's
        // thread must not wait for the disk); `working_` keeps the ids in
        // sight meanwhile, so that a second "Buy" is still refused.
        std::lock_guard<std::mutex> lock(mutex_);
        work.swap(entries_);
        for (const Entry& entry : work) {
            if (!entry.dropped) working_.push_back(entry.id);
        }
    }
    std::vector<Entry> left;
    for (Entry& entry : work) {
        if (!advance(entry, out)) left.push_back(std::move(entry));
    }
    {
        // What was asked for meanwhile comes after what was already there.
        std::lock_guard<std::mutex> lock(mutex_);
        left.insert(left.end(), std::make_move_iterator(entries_.begin()), std::make_move_iterator(entries_.end()));
        entries_.swap(left);
        working_.clear();
    }
    return out;
}

bool Purchases::busy_locked(const std::string& id) const {
    for (const std::string& working : working_) {
        if (working == id) return true;
    }
    for (const Entry& entry : entries_) {
        // One that only waits for its "not owned" to reach the disk does not
        // stand in the way of buying it again.
        if (entry.id == id && !entry.dropped) return true;
    }
    return false;
}

bool Purchases::busy(const std::string& id) const {
    std::lock_guard<std::mutex> lock(mutex_);
    return busy_locked(id);
}

size_t Purchases::in_flight() const {
    std::lock_guard<std::mutex> lock(mutex_);
    return entries_.size();
}

}  // namespace shop
