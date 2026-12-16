// settings.json of VodkaBrakes, and the brake pedal.
#pragma once

#include <cstdint>
#include <map>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace brakes_mod {

struct Settings {
    bool enabled = true;
    std::string kit = "stock";
    /// Model key (vmod/native.h, `model_key`) and the kit of that vehicle.
    std::map<uint64_t, std::string> vehicles;
    std::vector<int> keys{'S'};
    bool gamepad = true;
    double strongest_g = 3.5;
    bool fade = true;   // brakes that are too hot do less than the game's
    double glow = 1.0;  // how strongly hot discs light up; 0: not at all
    /// Model key and the class (sdk/data/brakes.json) of vehicles the table lacks.
    std::map<uint64_t, std::string> classes;
    double start_after_s = 45;
    bool auto_shop = true;           // shoprow.h
    bool buy_without_money = false;  // in the auto shop
    /// The game's own calipers change with the kit. Which one a kit gets, counted
    /// from 1 as the shop shows them: black, grey, silver, red, orange, yellow, and
    /// more that were not seen yet. 0: the vehicle keeps the one it has.
    bool change_calipers = true;
    std::map<std::string, int> calipers{{"stock", 2}, {"comfort", 8}, {"street", 4}, {"heavy", 1}, {"rally", 9}, {"drag", 3}, {"tow", 10}, {"touring", 5},
                                        {"wave", 11}, {"track", 12}, {"race", 7}, {"carbon", 6}, {"carbon_race", 13}, {"ceramic_ten", 14}};
    bool watch_menus = false;  // watch.h
    uint64_t test_text_lookup = 0;  // tests: where the stand-in keeps its texts
    int min_size_mb = 32;  // tests: the stand-in for the game is small

    const std::string& kit_for(uint64_t model) const;

    struct Read;
    /// A value that is wrong is named and left at what it is above. Nothing
    /// at all when the text is not JSON.
    static Read parse(std::string_view text);
};

struct Settings::Read {
    std::optional<Settings> settings;
    std::vector<std::string> problems;
};

/// How far the brake is down, 0 to 1: a key, or the left trigger of a pad
/// Windows knows as an Xbox one. 0 while another program is in front.
class Pedal {
public:
    float read(const Settings& settings);
    /// Whether the pad's button A was down at the last `read`.
    bool select() const { return select_; }

private:
    void* get_state_ = nullptr;
    bool tried_ = false;
    bool there_ = false;
    bool select_ = false;
    uint64_t look_again_ = 0;
};

}  // namespace brakes_mod
