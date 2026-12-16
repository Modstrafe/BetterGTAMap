#include "catalog.h"

#include <algorithm>
#include <bit>
#include <optional>
#include <set>
#include <utility>

#include "vmod/phone.h"
#include "vmod/util.h"

namespace shop {

using vmod::json::Value;

const Item* Catalog::find(const std::string& id) const {
    for (const Item& item : items) {
        if (item.id == id) return &item;
    }
    return nullptr;
}

size_t App::item_count() const {
    size_t count = 0;
    for (const Category& category : categories) count += category.items.size();
    return count;
}

namespace {

/// A model or key given by name ("model": "name") or by hash ("model_hash": "0x...").
bool name_or_hash(const Value& entry, const char* name_key, const char* hash_key, uint64_t& out) {
    if (const Value* hash = entry.find(hash_key)) {
        std::optional<int64_t> v = hash->is_int() ? std::optional<int64_t>(hash->i) : vmod::parse_int(hash->as_str());
        if (!v) return false;
        out = static_cast<uint32_t>(*v);
        return true;
    }
    std::string name = entry[name_key].as_str();
    if (name.empty()) return false;
    out = vmod::joaat(name);
    return true;
}

/// [x, y, z] of numbers into `out`; false (and `out` unchanged) for anything else.
bool read_vec3(const Value& value, std::array<float, 3>& out) {
    if (!value.is_array() || value.a.size() != 3) return false;
    for (const Value& part : value.a) {
        if (!part.is_number()) return false;
    }
    for (size_t k = 0; k < 3; ++k) out[k] = static_cast<float>(value.a[k].as_num());
    return true;
}

/// What only a property has: its place, picture, position and props.
void parse_property(const Value& entry, Item& item, std::vector<std::string>& warnings) {
    item.place = entry["place"].as_str();
    item.picture = entry["picture"].as_str(item.image);
    if (!entry["position"].is_null() && !read_vec3(entry["position"], item.position)) {
        warnings.push_back("property \"" + item.id + "\": \"position\" is not [x, y, z]");
    }
    item.heading = static_cast<float>(entry["heading"].as_num(0.0));
    for (const Value& prop : entry["props"].a) {
        PropSpec spec;
        spec.model = prop["model"].as_str();
        if (spec.model.empty()) {
            warnings.push_back("property \"" + item.id + "\": a prop without \"model\" is skipped");
            continue;
        }
        if (!prop["offset"].is_null() && !read_vec3(prop["offset"], spec.offset)) {
            warnings.push_back("property \"" + item.id + "\": the \"offset\" of " + spec.model + " is not [x, y, z]");
        }
        spec.heading = static_cast<float>(prop["heading"].as_num(0.0));
        std::string problem;
        if (!leaf::parse(prop["swing"], &spec.swing, &problem)) {
            warnings.push_back("property \"" + item.id + "\": " + spec.model + ": " + problem + "; it does not open");
        }
        item.props.push_back(std::move(spec));
    }
    std::string problem;
    if (!transition::parse(entry["transitions"], &item.transitions, &problem)) {
        warnings.push_back("property \"" + item.id + "\": " + problem);
    } else if (!item.transitions.empty() && !item.has_position()) {
        item.transitions.clear();
        warnings.push_back("property \"" + item.id + "\": \"transitions\" need a \"position\"");
    }
}

/// One item of a shop, or nothing and a warning.
std::optional<Item> parse_item(const Value& entry, const std::string& where, std::set<std::string>& seen,
                               std::vector<std::string>& warnings) {
    Item item;
    item.id = entry["id"].as_str();
    item.name = entry["name"].as_str(item.id);
    item.type = entry["type"].as_str("vehicle");
    item.price = entry["price"].as_int(-1);
    if (item.id.empty()) {
        warnings.push_back("an item in \"" + where + "\" has no \"id\"");
        return std::nullopt;
    }
    if (!seen.insert(item.id).second) {
        warnings.push_back("item \"" + item.id + "\" is listed twice: the second is skipped");
        return std::nullopt;
    }
    if (item.price < 0) {
        warnings.push_back("item \"" + item.id + "\" has no valid \"price\"");
        return std::nullopt;
    }
    if (item.type == "vehicle") {
        uint64_t model = 0;
        if (!name_or_hash(entry, "model", "model_hash", model)) {
            warnings.push_back("vehicle \"" + item.id + "\" needs \"model\" or \"model_hash\"");
            return std::nullopt;
        }
        item.inputs["model"] = model;
        item.proc = "vehicle.deliver";
        item.glyph = "car";
    } else if (item.type == "property") {
        // "unlock" is for the build file's proc; a property sold in the game's
        // own Real Estate app needs none.
        uint64_t key = 0;
        if (name_or_hash(entry, "unlock", "unlock_hash", key)) item.inputs["key"] = key;
        item.proc = "property.unlock";
        item.glyph = "estate";
    } else if (entry["proc"].as_str().empty()) {
        // Any other kind of goods is welcome, as long as it says which proc
        // of the build file hands it over.
        warnings.push_back("item \"" + item.id + "\" of type \"" + item.type + "\" needs a \"proc\"");
        return std::nullopt;
    }
    item.proc = entry["proc"].as_str(item.proc);
    item.redeliver = entry["redeliver"].as_bool(true);
    for (const vmod::json::Member& input : entry["inputs"].o) {
        if (input.second.is_int()) {
            item.inputs[input.first] = static_cast<uint64_t>(input.second.i);
        } else if (input.second.type == Value::Type::Float) {
            item.inputs[input.first] = std::bit_cast<uint32_t>(static_cast<float>(input.second.f));
        } else if (auto v = vmod::parse_int(input.second.as_str())) {
            item.inputs[input.first] = static_cast<uint64_t>(*v);
        } else if (input.second.is_string() && input.second.s.rfind("joaat:", 0) == 0) {
            item.inputs[input.first] = vmod::joaat(input.second.s.substr(6));
        } else {
            warnings.push_back("item \"" + item.id + "\": input \"" + input.first + "\" is not a number");
        }
    }
    item.subtitle = entry["subtitle"].as_str();
    item.description = entry["description"].as_str();
    item.image = entry["image"].as_str();
    item.glyph = entry["glyph"].as_str(item.glyph);
    if (item.type == "property") parse_property(entry, item, warnings);
    return item;
}

void parse_category(const Value& source, const std::string& fallback_name, Catalog& c, App& app, size_t app_index,
                    std::set<std::string>& seen) {
    Category category;
    category.id = source["id"].as_str();
    category.name = source["name"].as_str(category.id.empty() ? fallback_name : category.id);
    for (const Value& entry : source["items"].a) {
        std::optional<Item> item =
            parse_item(entry, category.name.empty() ? app.name : category.name, seen, c.warnings);
        if (!item) continue;
        item->app = app_index;
        if (item->glyph.empty()) item->glyph = app.glyph;
        category.items.push_back(c.items.size());
        c.items.push_back(std::move(*item));
    }
    if (category.id.empty()) category.id = "category" + std::to_string(app.categories.size());
    app.categories.push_back(std::move(category));
}

}  // namespace

Catalog Catalog::parse(const Value& doc) {
    Catalog c;
    c.currency = doc["currency"].as_str("$");
    std::set<std::string> seen;
    std::set<std::string> app_ids;

    for (const Value& source : doc["apps"].a) {
        App app;
        app.id = source["id"].as_str();
        app.name = source["name"].as_str(app.id);
        if (app.id.empty()) app.id = "app" + std::to_string(c.apps.size());
        if (!app_ids.insert(app.id).second) {
            c.warnings.push_back("app \"" + app.id + "\" is listed twice: the second is skipped");
            continue;
        }
        const std::string style = vmod::lower(source["style"].as_str("app"));
        if (style != "app" && style != "web") {
            c.warnings.push_back("app \"" + app.id + "\": \"style\" is \"app\" or \"web\", not \"" + style + "\"");
        }
        app.web = style == "web";
        app.address = source["address"].as_str();
        app.tagline = source["tagline"].as_str();
        app.icon = source["icon"].as_str();
        app.glyph = source["glyph"].as_str("bag");
        app.color = vmod::rgb_from_text(source["color"].as_str(), 0);
        const size_t index = c.apps.size();
        for (const Value& category : source["categories"].a) parse_category(category, "", c, app, index, seen);
        // A shop with no tabs lists its items directly.
        if (source["items"].is_array()) parse_category(source, "", c, app, index, seen);
        if (app.categories.empty()) app.categories.push_back(Category{"all", "", {}});
        // With one category there are no tabs to name.
        if (app.categories.size() == 1 && source["items"].is_array()) app.categories[0].name.clear();
        c.apps.push_back(std::move(app));
    }

    // The first format of this file: categories at the top. Each is a shop.
    for (const Value& source : doc["categories"].a) {
        App app;
        app.id = source["id"].as_str("app" + std::to_string(c.apps.size()));
        app.name = source["name"].as_str(app.id);
        if (!app_ids.insert(app.id).second) {
            c.warnings.push_back("category \"" + app.id + "\" is listed twice: the second is skipped");
            continue;
        }
        const size_t index = c.apps.size();
        parse_category(source, "", c, app, index, seen);
        app.categories[0].name.clear();
        // Its symbol follows what it sells.
        if (!app.categories[0].items.empty()) app.glyph = c.items[app.categories[0].items[0]].glyph;
        if (app.glyph.empty()) app.glyph = "bag";
        c.apps.push_back(std::move(app));
    }
    return c;
}

namespace {

/// Letters, digits, '.', '_' and '-'; not empty.
bool valid_id(const std::string& id) {
    if (id.empty()) return false;
    for (char ch : id) {
        const bool ok = (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') || ch == '.' ||
                        ch == '_' || ch == '-';
        if (!ok) return false;
    }
    return true;
}

/// Where a property of a premises file joins the shops (app, category): the
/// first category that holds a property, or a new app.
std::pair<size_t, size_t> estate_place(Catalog& c) {
    for (size_t a = 0; a < c.apps.size(); ++a) {
        for (size_t k = 0; k < c.apps[a].categories.size(); ++k) {
            for (size_t index : c.apps[a].categories[k].items) {
                if (c.items[index].type == "property") return {a, k};
            }
        }
    }
    App app;
    app.id = "premises";
    app.name = "Real Estate";
    app.glyph = "estate";
    app.categories.push_back(Category{"all", "", {}});
    c.apps.push_back(std::move(app));
    return {c.apps.size() - 1, 0};
}

}  // namespace

bool Catalog::add_premises_file(const std::string& text, const std::filesystem::path& file, std::string* error) {
    auto fail = [&](std::string why) {
        if (error) *error = std::move(why);
        return false;
    };
    const vmod::json::Parsed parsed = vmod::json::parse(text);
    if (!parsed.ok()) return fail("not JSON: " + parsed.error);
    const Value& doc = parsed.value;
    if (!doc.is_object()) return fail("not a JSON object");
    if (!doc["format"].is_number() || doc["format"].as_num() != 1.0) return fail("\"format\" is not 1");

    Item item;
    item.id = doc["id"].as_str();
    if (item.id.empty()) return fail("no \"id\"");
    if (!valid_id(item.id)) return fail("\"id\" \"" + item.id + "\" may hold only letters, digits, '.', '_' and '-'");
    if (find(item.id)) return fail("\"id\" \"" + item.id + "\" is taken by the catalog or an earlier file");
    item.name = doc["name"].as_str();
    if (item.name.empty()) return fail("no \"name\"");
    const Value& for_sale = doc["for_sale"];
    if (!for_sale.is_null() && !for_sale.is_bool()) return fail("\"for_sale\" is not true or false");
    item.for_sale = for_sale.as_bool(true);
    const Value& price = doc["price"];
    if (!(price.is_null() && !item.for_sale) && (!price.is_number() || price.as_num() < 0)) {
        return fail("\"price\" is not a number of 0 or more");
    }
    item.price = static_cast<int64_t>(price.as_num(0.0) + 0.5);

    item.type = "property";
    item.proc = "property.unlock";
    item.glyph = "estate";
    item.description = doc["description"].as_str();
    std::vector<std::string> problems;
    parse_property(doc, item, problems);
    if (!problems.empty()) return fail(problems.front());
    if (!item.picture.empty()) {
        item.picture = vmod::narrow((file.parent_path() / std::filesystem::path(vmod::widen(item.picture))).wstring());
    }

    const auto [app, category] = estate_place(*this);
    item.app = app;
    if (item.for_sale) apps[app].categories[category].items.push_back(items.size());
    items.push_back(std::move(item));
    return true;
}

PremisesLoad Catalog::add_premises_folder(const std::filesystem::path& folder) {
    namespace fs = std::filesystem;
    PremisesLoad load;
    std::vector<fs::path> files;
    std::error_code ec;
    for (fs::directory_iterator it(folder, ec), end; !ec && it != end; it.increment(ec)) {
        std::error_code type_ec;
        if (!it->is_regular_file(type_ec)) continue;
        if (vmod::lower(vmod::narrow(it->path().extension().wstring())) == ".json") files.push_back(it->path());
    }
    std::sort(files.begin(), files.end());
    for (const fs::path& path : files) {
        ++load.files;
        const std::string name = vmod::narrow(path.filename().wstring());
        std::string error;
        const std::optional<std::string> text = vmod::read_file(path);
        if (!text) {
            error = "cannot be read";
        } else if (add_premises_file(*text, path, &error)) {
            ++load.loaded;
            continue;
        }
        load.warnings.push_back(name + " skipped: " + error);
    }
    return load;
}

bool listed(const Item& item, bool owned) { return item.type == "property" && (item.for_sale || owned); }

std::string format_money(int64_t amount, const std::string& currency) {
    const bool negative = amount < 0;
    uint64_t magnitude = negative ? 0 - static_cast<uint64_t>(amount) : static_cast<uint64_t>(amount);
    std::string digits = std::to_string(magnitude);
    std::string grouped;
    for (size_t k = 0; k < digits.size(); ++k) {
        if (k && (digits.size() - k) % 3 == 0) grouped += ',';
        grouped += digits[k];
    }
    return (negative ? "-" : "") + currency + grouped;
}

}  // namespace shop
