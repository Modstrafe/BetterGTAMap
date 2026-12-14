#include "store.h"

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

}  // namespace

bool Store::open(const std::filesystem::path& folder, const std::string& slot) {
    slot_ = safe_name(slot);
    file_ = folder / (slot_ + ".json");
    owned_.clear();
    auto text = vmod::read_file(file_);
    if (!text) return true;  // nothing bought in this slot yet
    auto parsed = vmod::json::parse(*text);
    if (!parsed.ok()) {
        // Never start over an unreadable record: keep it for a person to look at.
        std::filesystem::path kept = file_;
        kept += L".unreadable-" + vmod::widen(vmod::timestamp_compact());
        std::error_code ec;
        std::filesystem::copy_file(file_, kept, ec);
        VERR("ownership record %s is unreadable (%s): kept a copy as %s", file_.string().c_str(),
             parsed.error.c_str(), kept.filename().string().c_str());
        return false;
    }
    for (const Value& entry : parsed.value["owned"].a) {
        Owned o;
        o.id = entry["id"].as_str();
        o.price = entry["price"].as_int(0);
        o.bought_at = entry["time"].as_str();
        if (!o.id.empty() && !owns(o.id)) owned_.push_back(std::move(o));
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
    return write ? save() : true;
}

bool Store::save() const {
    if (file_.empty()) return false;
    Value doc = Value::object();
    doc.set("version", Value::integer(1));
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
    return vmod::write_file_atomic(file_, vmod::json::dump(doc));
}

}  // namespace shop
