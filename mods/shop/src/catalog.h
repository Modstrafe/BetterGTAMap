// What the shops sell: read from catalog.json beside the mod.
//
// The catalog is a list of apps for the phone. Each app is one shop: a car
// dealer, an estate agent, a jeweller, anything. An app holds items, in tabs
// when it has more than one category.
#pragma once

#include <array>
#include <cstdint>
#include <filesystem>
#include <map>
#include <optional>
#include <string>
#include <vector>

#include "leaf.h"
#include "transition.h"
#include "vmod/json.h"

namespace shop {

/// A prop of the game put at a property once it is owned.
struct PropSpec {
    std::string model;                     // the game's model name
    std::array<float, 3> offset{0, 0, 0};  // metres from the property's position (world axes)
    float heading = 0;                     // degrees
    std::optional<leaf::Spec> swing;       // a door of one's own (leaf.h)
};

struct Item {
    std::string id;
    std::string name;
    /// "vehicle", "property", or any word of the catalog's own when the item
    /// names its proc.
    std::string type;
    int64_t price = 0;
    /// The proc of the build file that hands the item over.
    std::string proc;
    /// What the proc is given: "model" for a vehicle, "key" for a property,
    /// plus anything under the item's "inputs".
    std::map<std::string, uint64_t> inputs;
    /// Whether an owned item can be handed over again: a car called again, a
    /// property unlocked again after a save is loaded.
    bool redeliver = true;

    // How it looks on the phone.
    std::string subtitle;     // one line under the name
    std::string description;  // the text of its page
    std::string image;        // a picture file beside the mod; empty: a symbol
    std::string glyph;        // the symbol ("car", "house", ...)
    size_t app = 0;           // index into Catalog::apps

    // A property in the game's own Real Estate app and in the world.
    std::string place;        // the second line of its listing ("Vice Beach")
    std::string picture;      // the listing's picture; "image" when not given
    /// Where it is in the world; [0, 0, 0] (or nothing) means "no place yet".
    std::array<float, 3> position{0, 0, 0};
    float heading = 0;        // degrees
    std::vector<PropSpec> props;
    /// Entrances that move the player to a spot inside, and back (transition.h).
    std::vector<transition::Spec> transitions;
    /// False (a premises file's "for_sale"): known, kept when owned, not offered.
    bool for_sale = true;

    bool has_position() const { return position[0] != 0 || position[1] != 0 || position[2] != 0; }
};

struct Category {
    std::string id;
    std::string name;
    std::vector<size_t> items;  // indexes into Catalog::items
};

struct App {
    std::string id;
    std::string name;
    /// "app": a dark screen with a coloured header. "web": a light page with
    /// an address bar.
    bool web = false;
    std::string address;      // shown in the address bar of a web page
    std::string tagline;
    std::string icon;         // a picture file beside the mod; empty: a symbol
    std::string glyph;
    uint32_t color = 0;       // 0xRRGGBB; 0: the theme's accent
    std::vector<Category> categories;

    size_t item_count() const;
};

/// What `Catalog::add_premises_folder` found.
struct PremisesLoad {
    size_t files = 0;
    size_t loaded = 0;
    /// One line per skipped file, naming it.
    std::vector<std::string> warnings;
    size_t skipped() const { return files - loaded; }
};

struct Catalog {
    std::string currency = "$";
    std::vector<App> apps;
    std::vector<Item> items;
    /// Entries that were skipped, and why.
    std::vector<std::string> warnings;

    const Item* find(const std::string& id) const;
    static Catalog parse(const vmod::json::Value& document);

    /// One property written by the premises editor (premises\<name>.json,
    /// "format": 1), added as an item of type "property". `file` is where the
    /// text came from: its "picture" is relative to that file's folder. False,
    /// with the reason in `error`, when the file is skipped.
    bool add_premises_file(const std::string& text, const std::filesystem::path& file, std::string* error);
    /// Every *.json in `folder`, in name order; a missing folder holds none.
    PremisesLoad add_premises_folder(const std::filesystem::path& folder);
};

/// Whether the game's Real Estate app lists the item: a property that is for
/// sale, or one that is owned.
bool listed(const Item& item, bool owned);

/// 1234567 -> "$1,234,567".
std::string format_money(int64_t amount, const std::string& currency);

}  // namespace shop
