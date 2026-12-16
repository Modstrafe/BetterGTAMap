#include "reload.h"

#include <algorithm>
#include <utility>

#include "vmod/util.h"

namespace shop::package {

namespace fs = std::filesystem;

namespace {

bool list(const fs::path& folder, const std::string& prefix, std::vector<Seen>* out) {
    std::error_code ec;
    fs::directory_iterator it(folder, ec);
    if (ec) {
        std::error_code missing;
        return !fs::exists(folder, missing) && !missing;
    }
    for (const fs::directory_iterator end; it != end; it.increment(ec)) {
        if (ec) return false;
        std::error_code file_ec;
        if (!it->is_regular_file(file_ec) || !is_package_name(it->path())) continue;
        Seen seen;
        seen.file = prefix + vmod::narrow(it->path().filename().wstring());
        seen.size = fs::file_size(it->path(), file_ec);
        if (file_ec) seen.size = 0;
        const auto time = fs::last_write_time(it->path(), file_ec);
        if (!file_ec) seen.time = static_cast<int64_t>(time.time_since_epoch().count());
        out->push_back(std::move(seen));
    }
    return !ec;
}

bool same(const Item& a, const Item& b) {
    const auto same_prop = [](const PropSpec& x, const PropSpec& y) {
        return x.model == y.model && x.offset == y.offset && x.heading == y.heading && x.swing == y.swing;
    };
    const auto same_way = [](const transition::Spec& x, const transition::Spec& y) {
        return x.id == y.id && x.label == y.label && x.access == y.access && x.entrance == y.entrance &&
               x.entrance_heading == y.entrance_heading && x.entrance_radius == y.entrance_radius &&
               x.inside == y.inside && x.inside_heading == y.inside_heading && x.exit == y.exit &&
               x.exit_radius == y.exit_radius;
    };
    return a.name == b.name && a.price == b.price && a.place == b.place && a.description == b.description &&
           a.picture == b.picture && a.position == b.position && a.heading == b.heading && a.for_sale == b.for_sale &&
           std::equal(a.props.begin(), a.props.end(), b.props.begin(), b.props.end(), same_prop) &&
           std::equal(a.transitions.begin(), a.transitions.end(), b.transitions.begin(), b.transitions.end(), same_way);
}

}  // namespace

std::optional<std::vector<Seen>> look_at(const fs::path& folder) {
    std::vector<Seen> out;
    if (!list(folder, "", &out) || !list(folder / L"disabled", "disabled/", &out)) return std::nullopt;
    std::sort(out.begin(), out.end(), [](const Seen& a, const Seen& b) { return a.file < b.file; });
    return out;
}

void Watcher::read(std::vector<Seen> state, bool unreadable) {
    if (state != read_ || !unreadable) retries_ = 0;
    read_ = state;
    last_ = std::move(state);
    unreadable_ = unreadable;
}

bool Watcher::look(const std::vector<Seen>& now) {
    const bool at_rest = now == last_;
    last_ = now;
    if (!at_rest) return false;
    if (now != read_) return true;
    if (!unreadable_ || retries_ >= kRetries) return false;
    ++retries_;
    return true;
}

Changes changes_of(const Catalog& before, const Catalog& after) {
    Changes out;
    for (const Item& item : after.items) {
        if (item.type != "property") continue;
        const Item* old = before.find(item.id);
        if (!old)
            out.added.push_back(item.id);
        else if (!same(*old, item))
            out.changed.push_back(item.id);
    }
    for (const Item& item : before.items) {
        if (item.type == "property" && !after.find(item.id)) out.removed.push_back(item.id);
    }
    return out;
}

Packages::Packages(Setup setup) : setup_(std::move(setup)) {
    setup_.options.newest = setup_.updates;
    if (setup_.updates) kept_ = read_kept(setup_.folder / L".previous");
    current_ = setup_.base;
}

Packages::News Packages::settle() {
    // How the folder looks is taken first: a file that changes while it is
    // read makes the next look differ, and so is read again.
    std::vector<Seen> state = look_at(setup_.folder).value_or(std::vector<Seen>{});
    News news;
    news.catalog = setup_.base;
    Kept kept = kept_;
    const bool keeps = setup_.updates || setup_.live;
    news.report = add_folder(news.catalog, setup_.folder, setup_.options, keeps ? &kept : nullptr);
    news.changes = changes_of(current_, news.catalog);
    if (setup_.updates && !write_kept(setup_.folder / L".previous", kept)) {
        news.problem = "the copies of the packages that work could not all be written into packages\\.previous";
    }
    kept_ = std::move(kept);
    current_ = news.catalog;
    const bool unreadable = std::any_of(news.report.packages.begin(), news.report.packages.end(),
                                        [](const Result& r) { return r.code == Code::Unreadable; });
    watcher_.read(std::move(state), unreadable);
    return news;
}

Packages::News Packages::load() { return settle(); }

std::optional<Packages::News> Packages::look(uint64_t now, bool hold) {
    if (!setup_.live || hold || now < next_) return std::nullopt;
    next_ = now + setup_.look_every_ms;
    const auto state = look_at(setup_.folder);
    if (!state || !watcher_.look(*state)) return std::nullopt;
    return settle();
}

}  // namespace shop::package
