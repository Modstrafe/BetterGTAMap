#include "store.h"

#include <atomic>

#include "vmod/json.h"
#include "vmod/log.h"
#include "vmod/util.h"

namespace shop {

using vmod::json::Value;

namespace {

/// Slot names come from the title or from a config file: keep them to
/// characters that are safe in a file name.
std::string safe_name(const std::string& slot) {
    std::string out;
    for (char c : slot) {
        bool ok = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '-' || c == '_';
        out += ok ? c : '_';
    }
    if (out.empty()) out = "default";
    if (out.size() > 64) out.resize(64);
    return out;
}

std::atomic<int> g_fail_writes{0};

/// True when this write is one a test asked to fail.
bool write_fails_for_test() {
    int left = g_fail_writes.load();
    while (left != 0) {
        if (left < 0) return true;
        if (g_fail_writes.compare_exchange_weak(left, left - 1)) return true;
    }
    return false;
}

}  // namespace

namespace testing {
void fail_record_writes(int count) { g_fail_writes = count; }
}  // namespace testing

bool Store::open(const std::filesystem::path& folder, const std::string& slot) {
    slot_ = safe_name(slot);
    file_ = folder / (slot_ + ".json");
    owned_.clear();
    pending_.clear();
    readable_ = true;
    auto text = vmod::read_file(file_);
    if (!text) return true;  // nothing bought in this slot yet
    auto parsed = vmod::json::parse(*text);
    if (!parsed.ok() || !parsed.value.is_object()) {
        // Never start over an unreadable record: keep it for a person to look at.
        std::filesystem::path kept = file_;
        kept += L".unreadable-" + vmod::widen(vmod::timestamp_compact());
        std::error_code ec;
        std::filesystem::copy_file(file_, kept, ec);
        VERR(
            "ownership record %s is unreadable (%s): kept a copy as %s; nothing is sold or written until it is "
            "repaired "
            "or moved away",
            file_.string().c_str(), parsed.ok() ? "not an object" : parsed.error.c_str(),
            kept.filename().string().c_str());
        readable_ = false;
        return false;
    }
    for (const Value& entry : parsed.value["owned"].a) {
        Owned o;
        o.id = entry["id"].as_str();
        o.price = entry["price"].as_int(0);
        o.bought_at = entry["time"].as_str();
        if (!o.id.empty() && !owns(o.id)) owned_.push_back(std::move(o));
    }
    for (const Value& entry : parsed.value["pending"].a) {
        Pending p;
        p.id = entry["id"].as_str();
        p.price = entry["price"].as_int(0);
        p.asked_at = entry["time"].as_str();
        p.charge = entry["charge"].as_bool(true);
        if (!p.id.empty()) set_pending(std::move(p));
    }
    return true;
}

bool Store::owns(const std::string& id) const {
    for (const Owned& o : owned_) {
        if (o.id == id) return true;
    }
    return false;
}

int64_t Store::spent() const {
    int64_t total = 0;
    for (const Owned& o : owned_) total += o.price;
    return total;
}

bool Store::add(const std::string& id, int64_t price, bool write) {
    if (!owns(id)) owned_.push_back(Owned{id, price, vmod::timestamp_iso()});
    drop_pending(id);
    return write ? save() : true;
}

bool Store::is_pending(const std::string& id) const {
    for (const Pending& p : pending_) {
        if (p.id == id) return true;
    }
    return false;
}

void Store::set_pending(Pending entry) {
    if (entry.id.empty() || owns(entry.id)) return;
    if (entry.asked_at.empty()) entry.asked_at = vmod::timestamp_iso();
    for (Pending& p : pending_) {
        if (p.id == entry.id) {
            p = std::move(entry);
            return;
        }
    }
    pending_.push_back(std::move(entry));
}

void Store::drop_pending(const std::string& id) {
    for (auto it = pending_.begin(); it != pending_.end();) {
        if (it->id == id)
            it = pending_.erase(it);
        else
            ++it;
    }
}

bool Store::save() const {
    if (file_.empty() || !readable_) return false;
    if (write_fails_for_test()) return false;
    Value doc = Value::object();
    doc.set("version", Value::integer(2));
    doc.set("slot", Value::string(slot_));
    Value list = Value::array();
    for (const Owned& o : owned_) {
        Value entry = Value::object();
        entry.set("id", Value::string(o.id));
        entry.set("price", Value::integer(o.price));
        entry.set("time", Value::string(o.bought_at));
        list.push(std::move(entry));
    }
    doc.set("owned", std::move(list));
    // Left out when there is none, so that a record with nothing under way
    // reads the same as the ones written before pending purchases existed.
    if (!pending_.empty()) {
        Value waiting = Value::array();
        for (const Pending& p : pending_) {
            Value entry = Value::object();
            entry.set("id", Value::string(p.id));
            entry.set("price", Value::integer(p.price));
            entry.set("time", Value::string(p.asked_at));
            entry.set("charge", Value::boolean(p.charge));
            waiting.push(std::move(entry));
        }
        doc.set("pending", std::move(waiting));
    }
    return vmod::write_file_durable(file_, vmod::json::dump(doc));
}

}  // namespace shop
