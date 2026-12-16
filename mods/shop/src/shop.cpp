#include "shop.h"

#include <windows.h>

#include "vmod/log.h"

namespace shop {

const char* tr(Lang lang, Text text) {
    const bool sk = lang == Lang::Sk;
    switch (text) {
        case Text::Home: return sk ? "Obchody" : "Shops";
        case Text::MyItems: return sk ? "Moje veci" : "My items";
        case Text::ModStatus: return sk ? "Stav módu" : "Mod status";
        case Text::Money: return sk ? "Peniaze" : "Money";
        case Text::MoneyUnknown: return sk ? "nezistené" : "unknown";
        case Text::Owned: return sk ? "vlastníš" : "owned";
        case Text::CallButton: return sk ? "Privolať" : "Call";
        case Text::UnlockButton: return sk ? "Odomknúť znova" : "Unlock again";
        case Text::BuyFor: return sk ? "Kúpiť za" : "Buy for";
        case Text::BuyQuestion: return sk ? "Kúpiť?" : "Buy it?";
        case Text::YouHave: return sk ? "Na účte máš" : "You have";
        case Text::Yes: return sk ? "Áno, kúpiť" : "Yes, buy";
        case Text::No: return sk ? "Nie, späť" : "No, back";
        case Text::Back: return sk ? "Späť" : "Back";
        case Text::Empty: return sk ? "Zatiaľ tu nič nie je" : "Nothing here yet";
        case Text::NothingOwned:
            return sk ? "Zatiaľ nič nevlastníš. Čo kúpiš v obchodoch, nájdeš tu."
                      : "You own nothing yet. What you buy in the shops shows up here.";
        case Text::WaitingForGame: return sk ? "Čakám, kým sa hra načíta" : "Waiting for the game to load";
        case Text::NoBuildFile:
            return sk ? "Pre tento build hry chýba súbor builds" : "No builds file for this build of the game";
        case Text::NoTick:
            return sk ? "Mód nemá prístup k hernému vláknu (tick)" : "The mod has no tick on the game's thread";
        case Text::Missing: return sk ? "Chýba" : "Missing";
        case Text::NotEnoughMoney: return sk ? "Nemáš dosť peňazí" : "Not enough money";
        case Text::Bought: return sk ? "Kúpené" : "Bought";
        case Text::Delivered: return sk ? "Doručené" : "Delivered";
        case Text::DeliveryFailed:
            return sk ? "Doručenie zlyhalo, peniaze ostali" : "Delivery failed, no money was taken";
        case Text::ChargeFailed:
            return sk ? "Vec je tvoja, ale peniaze sa nepodarilo odpočítať"
                      : "The item is yours, but the money could not be taken";
        case Text::RecordNotSaved:
            return sk ? "Kúpené, ale záznam sa nepodarilo uložiť" : "Bought, but the record could not be saved";
        case Text::AlreadyOwned: return sk ? "Toto už vlastníš" : "You already own this";
        case Text::Busy: return sk ? "Ešte beží predošlá akcia" : "The previous action is still running";
        case Text::UnknownItem: return sk ? "Neznáma položka" : "Unknown item";
        case Text::Build: return sk ? "Build hry" : "Game build";
        case Text::Tick: return sk ? "Herné vlákno" : "Game thread";
        case Text::TickOn: return sk ? "pripojené" : "attached";
        case Text::TickOff: return sk ? "nepripojené" : "not attached";
        case Text::Slot: return sk ? "Slot" : "Slot";
        case Text::Items: return sk ? "Položiek v katalógu" : "Items in the catalog";
        case Text::Problems: return sk ? "Čo chýba" : "What is missing";
        case Text::NoProblems: return sk ? "Všetko potrebné je nájdené" : "Everything needed was found";
        case Text::NotInCatalog: return sk ? "už nie je v katalógu" : "no longer in the catalog";
        case Text::HintHome:
            return sk ? "Šípky výber · Space otvoriť · Ctrl zavrieť" : "Arrows move · Space open · Ctrl close";
        case Text::HintList: return sk ? "↑↓ výber · Space otvoriť · Ctrl späť" : "↑↓ move · Space open · Ctrl back";
        case Text::HintTabs:
            return sk ? "↑↓ výber · ←→ karty · Space otvoriť · Ctrl späť"
                      : "↑↓ move · ←→ tabs · Space open · Ctrl back";
        case Text::HintDetail:
            return sk ? "↑↓ výber · Space potvrdiť · Ctrl späť" : "↑↓ move · Space confirm · Ctrl back";
        case Text::PromptShops: return sk ? "Obchody" : "Shops";
        case Text::PromptSelect: return sk ? "Vybrať" : "Select";
        case Text::PromptBack: return sk ? "Späť" : "Back";
        case Text::PromptClose: return sk ? "Zavrieť" : "Close";
    }
    return "";
}

std::string Shop::say(Text text, const std::string& detail) const {
    std::string out = tr(lang_, text);
    if (!detail.empty()) out += ": " + detail;
    return out;
}

void Shop::set_catalog(Catalog catalog) {
    std::lock_guard<std::mutex> lock(mutex_);
    catalogs_.push_back(std::make_unique<const Catalog>(std::move(catalog)));
    catalog_.store(catalogs_.back().get(), std::memory_order_release);
}

bool Shop::open_store(const std::filesystem::path& folder, const std::string& slot) {
    std::lock_guard<std::mutex> lock(mutex_);
    bool ok = store_.open(folder, slot);
    status_.slot = store_.slot();
    return ok;
}

void Shop::set_title(const std::string& build) {
    std::lock_guard<std::mutex> lock(mutex_);
    status_.title_found = true;
    status_.build = build;
}

void Shop::set_bindings(vmod::Bindings bindings) {
    std::lock_guard<std::mutex> lock(mutex_);
    bindings_ = std::move(bindings);
    status_.bindings_loaded = true;
    status_.build_label = bindings_.label;
    for (const std::string& problem : bindings_.problems) status_.problems.push_back(problem);
    for (const auto& entry : bindings_.unusable) {
        status_.problems.push_back("proc \"" + entry.first + "\": " + entry.second);
    }
}

void Shop::set_tick_running(bool running) {
    std::lock_guard<std::mutex> lock(mutex_);
    status_.tick_running = running;
}

void Shop::add_problem(const std::string& problem) {
    std::lock_guard<std::mutex> lock(mutex_);
    status_.problems.push_back(problem);
}

bool Shop::owns(const std::string& id) const {
    std::lock_guard<std::mutex> lock(mutex_);
    return store_.owns(id);
}

std::vector<Owned> Shop::owned() const {
    std::lock_guard<std::mutex> lock(mutex_);
    return store_.owned();
}

std::string Shop::blocked(const Item& item, bool charge) const {
    std::lock_guard<std::mutex> lock(mutex_);
    if (!status_.title_found) return say(Text::WaitingForGame);
    if (!status_.bindings_loaded) return say(Text::NoBuildFile, status_.build);
    if (!status_.tick_running) return say(Text::NoTick);
    if (!bindings_.can_run(item.proc)) return say(Text::Missing, bindings_.why_not(item.proc));
    if (charge && item.price > 0) {
        for (const char* proc : {"money.get", "money.add"}) {
            if (!bindings_.can_run(proc)) return say(Text::Missing, bindings_.why_not(proc));
        }
    }
    return {};
}

bool Shop::enqueue(Job::Kind kind, const std::string& id, std::string* error) {
    std::lock_guard<std::mutex> lock(mutex_);
    // One action at a time: the player sees each result before the next.
    for (const Job& queued : queue_) {
        if (queued.kind != Job::Kind::Money) {
            if (error) *error = say(Text::Busy);
            return false;
        }
    }
    if (job_ && job_->kind != Job::Kind::Money) {
        if (error) *error = say(Text::Busy);
        return false;
    }
    Job job;
    job.kind = kind;
    job.item_id = id;
    queue_.push_back(std::move(job));
    return true;
}

bool Shop::record_purchase(const std::string& id, int64_t price, bool write) {
    const Item* item = catalog().find(id);
    std::lock_guard<std::mutex> lock(mutex_);
    if (!item || store_.owns(id)) return false;
    const bool saved = store_.add(id, price, write);
    status_.last_ok = true;
    status_.last_message = saved ? say(Text::Bought, item->name) : say(Text::RecordNotSaved, item->name);
    ++status_.result_seq;
    status_.result_at = GetTickCount64();
    return saved;
}

bool Shop::write_record() {
    std::lock_guard<std::mutex> lock(mutex_);
    return store_.save();
}

bool Shop::record_readable() const {
    std::lock_guard<std::mutex> lock(mutex_);
    return store_.readable();
}

bool Shop::pending_now(const std::string& id) const {
    std::lock_guard<std::mutex> lock(mutex_);
    return store_.is_pending(id);
}

std::vector<Pending> Shop::pending() const {
    std::lock_guard<std::mutex> lock(mutex_);
    return store_.pending();
}

bool Shop::note_intent(const std::string& id, int64_t price, bool charge) {
    std::lock_guard<std::mutex> lock(mutex_);
    if (store_.owns(id)) return false;
    Pending entry;
    entry.id = id;
    entry.price = price;
    entry.charge = charge;
    store_.set_pending(std::move(entry));
    if (store_.save()) return true;
    store_.drop_pending(id);
    return false;
}

bool Shop::own(const std::string& id, int64_t price) {
    const Item* item = catalog().find(id);
    std::lock_guard<std::mutex> lock(mutex_);
    const bool saved = store_.add(id, price, true);
    status_.last_ok = true;
    const std::string name = item ? item->name : id;
    status_.last_message = saved ? say(Text::Bought, name) : say(Text::RecordNotSaved, name);
    ++status_.result_seq;
    status_.result_at = GetTickCount64();
    return saved;
}

bool Shop::drop_intent(const std::string& id) {
    std::lock_guard<std::mutex> lock(mutex_);
    store_.drop_pending(id);
    return store_.save();
}

std::vector<Pending> Shop::adopt_pending(bool* saved) {
    std::lock_guard<std::mutex> lock(mutex_);
    const std::vector<Pending> left = store_.pending();
    if (saved) *saved = true;
    if (left.empty()) return left;
    for (const Pending& entry : left) store_.add(entry.id, entry.price, false);
    const bool written = store_.save();
    if (saved) *saved = written;
    return left;
}

bool Shop::request_buy(const std::string& id, std::string* error) {
    const Item* item = catalog().find(id);
    if (!item || !item->for_sale) {  // one that is not for sale is not offered
        if (error) *error = say(Text::UnknownItem, id);
        return false;
    }
    if (owns(id)) {
        if (error) *error = say(Text::AlreadyOwned);
        return false;
    }
    std::string why = blocked(*item, true);
    if (!why.empty()) {
        if (error) *error = why;
        return false;
    }
    return enqueue(Job::Kind::Buy, id, error);
}

bool Shop::request_deliver(const std::string& id, std::string* error) {
    const Item* item = catalog().find(id);
    if (!item || !owns(id)) {
        if (error) *error = say(Text::UnknownItem, id);
        return false;
    }
    std::string why = blocked(*item, false);
    if (!why.empty()) {
        if (error) *error = why;
        return false;
    }
    return enqueue(Job::Kind::Deliver, id, error);
}

void Shop::request_money() {
    std::lock_guard<std::mutex> lock(mutex_);
    if (!status_.tick_running || !bindings_.can_run("money.get")) return;
    for (const Job& queued : queue_) {
        if (queued.kind == Job::Kind::Money) return;
    }
    Job job;
    job.kind = Job::Kind::Money;
    queue_.push_back(std::move(job));
}

Status Shop::status() const {
    std::lock_guard<std::mutex> lock(mutex_);
    return status_;
}

void Shop::start(Job& job, const std::string& proc, std::map<std::string, uint64_t> inputs) {
    job.run = std::make_unique<vmod::ProcRun>(bindings_, proc, std::move(inputs));
}

void Shop::finish(Job& job, bool ok, std::string message) {
    if (job.kind != Job::Kind::Money) {
        VLOG("%s %s: %s", job.kind == Job::Kind::Buy ? "buy" : "deliver", job.item_id.c_str(), message.c_str());
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (job.kind != Job::Kind::Money) {
        status_.last_ok = ok;
        status_.last_message = std::move(message);
        ++status_.result_seq;
        status_.result_at = GetTickCount64();
    }
    status_.busy = false;
    job_.reset();
}

void Shop::advance(Job& job) {
    using State = vmod::ProcRun::State;

    if (job.kind == Job::Kind::Money) {
        if (!job.run) start(job, "money.get", {});
        State state = job.run->step();
        if (state == State::Running) return;
        if (state == State::Done) {
            std::lock_guard<std::mutex> lock(mutex_);
            status_.money_known = true;
            status_.money = static_cast<int64_t>(job.run->var("result"));
        }
        finish(job, state == State::Done, {});
        return;
    }

    const Item* item = catalog().find(job.item_id);
    if (!item) {
        finish(job, false, say(Text::UnknownItem, job.item_id));
        return;
    }
    const bool charge = job.kind == Job::Kind::Buy && item->price > 0;

    // Phases: 0 read the money, 1 hand the item over, 2 take the money, 3 record.
    for (;;) {
        if (!job.run) {
            if (job.phase == 0) {
                if (!charge) {
                    job.phase = 1;
                    continue;
                }
                start(job, "money.get", {});
            } else if (job.phase == 1) {
                start(job, item->proc, item->inputs);
            } else if (job.phase == 2) {
                if (!charge) {
                    job.phase = 3;
                    continue;
                }
                start(job, "money.add", {{"amount", static_cast<uint64_t>(-item->price)}});
            } else {
                if (job.kind == Job::Kind::Deliver) {
                    finish(job, true, say(Text::Delivered, item->name));
                    return;
                }
                bool saved = false;
                {
                    std::lock_guard<std::mutex> lock(mutex_);
                    saved = store_.add(item->id, item->price);
                    if (charge && status_.money_known) status_.money -= item->price;
                }
                finish(job, true, saved ? say(Text::Bought, item->name) : say(Text::RecordNotSaved, item->name));
                return;
            }
        }

        State state = job.run->step();
        if (state == State::Running) return;
        if (state == State::Failed) {
            VWARN("proc %s failed: %s", job.run->name().c_str(), job.run->error().c_str());
            if (job.phase == 2) {
                // The item is already in the world: it stays the player's.
                {
                    std::lock_guard<std::mutex> lock(mutex_);
                    store_.add(item->id, item->price);
                }
                finish(job, false, say(Text::ChargeFailed));
            } else if (job.phase == 1) {
                finish(job, false, say(Text::DeliveryFailed, job.run->error()));
            } else {
                finish(job, false, say(Text::Missing, job.run->error()));
            }
            return;
        }
        if (job.phase == 0) {
            const int64_t money = static_cast<int64_t>(job.run->var("result"));
            {
                std::lock_guard<std::mutex> lock(mutex_);
                status_.money_known = true;
                status_.money = money;
            }
            if (money < item->price) {
                finish(job, false, say(Text::NotEnoughMoney));
                return;
            }
        }
        job.run.reset();
        ++job.phase;
    }
}

void Shop::tick() {
    {
        std::lock_guard<std::mutex> lock(mutex_);
        if (!job_ && !queue_.empty()) {
            job_ = std::make_unique<Job>(std::move(queue_.front()));
            queue_.pop_front();
            status_.busy = job_->kind != Job::Kind::Money;
        }
    }
    if (job_) advance(*job_);
}

}  // namespace shop
