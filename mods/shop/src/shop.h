// The shop itself: what can be bought right now, and the purchase as a
// sequence of procs run on the title's thread.
//
// A purchase is: read the money, hand the item over, take the money, record
// the purchase. The item comes before the money, so a failed delivery costs
// the player nothing.
#pragma once

#include <atomic>
#include <cstdint>
#include <deque>
#include <filesystem>
#include <memory>
#include <mutex>
#include <string>
#include <vector>

#include "catalog.h"
#include "store.h"
#include "vmod/proc.h"

namespace shop {

enum class Lang { Sk, En };

enum class Text {
    Home,
    MyItems,
    ModStatus,
    Money,
    MoneyUnknown,
    Owned,
    CallButton,
    UnlockButton,
    BuyFor,
    BuyQuestion,
    YouHave,
    Yes,
    No,
    Back,
    Empty,
    NothingOwned,
    WaitingForGame,
    NoBuildFile,
    NoTick,
    Missing,
    NotEnoughMoney,
    Bought,
    Delivered,
    DeliveryFailed,
    ChargeFailed,
    RecordNotSaved,
    AlreadyOwned,
    Busy,
    UnknownItem,
    Build,
    Tick,
    TickOn,
    TickOff,
    Slot,
    Items,
    Problems,
    NoProblems,
    NotInCatalog,
    HintHome,
    HintList,
    HintTabs,
    HintDetail,
    PromptShops,
    PromptSelect,
    PromptBack,
    PromptClose,
};

/// The interface text in the chosen language (UTF-8).
const char* tr(Lang lang, Text text);

struct Status {
    bool title_found = false;
    std::string build;
    std::string build_label;
    bool bindings_loaded = false;
    bool tick_running = false;
    std::vector<std::string> problems;
    bool money_known = false;
    int64_t money = 0;
    bool busy = false;
    /// Goes up with every finished purchase or delivery.
    uint64_t result_seq = 0;
    /// When the last one finished (GetTickCount64).
    uint64_t result_at = 0;
    bool last_ok = false;
    std::string last_message;
    std::string slot;
};

class Shop {
public:
    void set_language(Lang lang) { lang_ = lang; }
    Lang language() const { return lang_; }
    /// May be called again while the game runs (packages that changed): the
    /// catalog is swapped in one step. The one before is kept, not freed: a
    /// game thread may hold an item of it.
    void set_catalog(Catalog catalog);
    bool open_store(const std::filesystem::path& folder, const std::string& slot);
    void set_title(const std::string& build);
    /// Before the tick starts: the tick alone uses the bindings afterwards.
    void set_bindings(vmod::Bindings bindings);
    void set_tick_running(bool running);
    void add_problem(const std::string& problem);

    const Catalog& catalog() const { return *catalog_.load(std::memory_order_acquire); }
    bool owns(const std::string& id) const;
    std::vector<Owned> owned() const;

    /// Why the item cannot be bought or called right now; empty when it can.
    std::string blocked(const Item& item, bool charge) const;

    /// A purchase made outside the procs (in the game's own Real Estate app):
    /// recorded at once. `write` false keeps it in memory until `write_record`
    /// (for a caller on a game thread, which must not write files). False when
    /// the item is unknown or already owned, or the record cannot be written.
    bool record_purchase(const std::string& id, int64_t price, bool write = true);
    /// Writes the ownership record; false when it cannot be written.
    bool write_record();

    // ---- what the purchases (purchases.h) keep in the record ------------------
    //
    // All on the mod's own thread except `record_readable` and `pending_now`,
    // which only read and may be asked on a game thread.

    /// False when the record on the disk could not be read at `open_store`:
    /// nothing is sold then.
    bool record_readable() const;
    /// True while a purchase of `id` is written down as under way.
    bool pending_now(const std::string& id) const;
    std::vector<Pending> pending() const;
    /// Writes down that `id` is about to be paid for. False when it could not
    /// be written: then it is not kept in memory either, and nothing may be
    /// charged.
    bool note_intent(const std::string& id, int64_t price, bool charge);
    /// The purchase is the player's: owned, no longer pending, written. False
    /// when the write failed: owned in memory, `write_record` tries again.
    bool own(const std::string& id, int64_t price);
    /// A purchase that was refused: no longer pending, written. False when
    /// the write failed: `write_record` tries again.
    bool drop_intent(const std::string& id);
    /// At the start: what the last run wrote down and did not finish becomes
    /// owned (the money may have been taken; see purchases.h). `saved` tells
    /// whether the record was written.
    std::vector<Pending> adopt_pending(bool* saved);

    bool request_buy(const std::string& id, std::string* error);
    bool request_deliver(const std::string& id, std::string* error);
    void request_money();

    /// One frame of work. Only ever called from the title's thread (or the
    /// mod's own, with a "thread" tick).
    void tick();

    Status status() const;

private:
    struct Job {
        enum class Kind { Buy, Deliver, Money } kind = Kind::Money;
        std::string item_id;
        int phase = 0;
        std::unique_ptr<vmod::ProcRun> run;
    };

    bool enqueue(Job::Kind kind, const std::string& id, std::string* error);
    void advance(Job& job);
    void finish(Job& job, bool ok, std::string message);
    void start(Job& job, const std::string& proc, std::map<std::string, uint64_t> inputs);
    std::string say(Text text, const std::string& detail = {}) const;

    Lang lang_ = Lang::Sk;
    std::atomic<const Catalog*> catalog_{&no_catalog_};
    const Catalog no_catalog_{};
    std::vector<std::unique_ptr<const Catalog>> catalogs_;  // every one there was; guarded by mutex_
    vmod::Bindings bindings_;

    mutable std::mutex mutex_;  // guards everything below
    Store store_;
    Status status_;
    std::deque<Job> queue_;
    std::unique_ptr<Job> job_;
};

}  // namespace shop
