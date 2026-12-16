#include "settings.h"

#include <algorithm>

#include <windows.h>

#include "brakes.h"
#include "vmod/json.h"
#include "vmod/ui.h"
#include "vmod/util.h"
#include "vmod/world.h"

namespace brakes_mod {

namespace {

int key_of(const std::string& name) {
    const std::string n = vmod::lower(name);
    if (n == "mouse1") return VK_LBUTTON;
    if (n == "mouse2") return VK_RBUTTON;
    if (n == "mouse3") return VK_MBUTTON;
    return vmod::key_from_name(name);
}

struct XState {
    DWORD packet;
    WORD buttons;
    BYTE left_trigger, right_trigger;
    SHORT lx, ly, rx, ry;
};
using XInputGetStateFn = DWORD(WINAPI*)(DWORD, XState*);
constexpr int kTriggerRest = 30;  // XINPUT_GAMEPAD_TRIGGER_THRESHOLD

}  // namespace

const std::string& Settings::kit_for(uint64_t model) const {
    const auto it = vehicles.find(model);
    return it == vehicles.end() ? kit : it->second;
}

Settings::Read Settings::parse(std::string_view text) {
    Read out;
    const auto doc = vmod::json::parse(text);
    if (!doc.ok()) {
        out.problems.push_back("settings.json is not valid: " + doc.error);
        return out;
    }
    const auto& v = doc.value;
    const auto known = [&](const std::string& id, const std::string& where) {
        if (brakes::Table::built_in().find(id)) return true;
        std::string all;
        for (const brakes::Kit& k : brakes::Table::built_in().kits) all += (all.empty() ? "" : ", ") + k.id;
        out.problems.push_back(where + ": there is no kit \"" + id + "\" (there are: " + all + ")");
        return false;
    };
    const auto number = [&](const char* name, double low, double high, double& into) {
        const double d = v[name].as_num(into);
        if (d >= low && d <= high) into = d;
        else out.problems.push_back(std::string(name) + " is out of range");
    };
    Settings s;
    s.enabled = v["enabled"].as_bool(s.enabled);
    if (const std::string id = v["kit"].as_str(s.kit); known(id, "kit")) s.kit = id;
    if (v["vehicles"].is_object()) {
        for (const auto& [model, kit] : v["vehicles"].o) {
            if (known(kit.as_str(), "vehicles, " + model)) s.vehicles[vmod::world::key_of(model)] = kit.as_str();
        }
    }
    if (v["classes"].is_object()) {
        for (const auto& [model, name] : v["classes"].o) {
            if (brakes::Table::built_in().find_class(name.as_str())) s.classes[vmod::world::key_of(model)] = name.as_str();
            else out.problems.push_back("classes, " + model + ": there is no class \"" + name.as_str() + "\"");
        }
    }
    s.fade = v["fade"].as_bool(s.fade);
    if (v["brake_keys"].is_array()) {
        s.keys.clear();
        for (const auto& k : v["brake_keys"].a) {
            if (const int vk = key_of(k.as_str())) s.keys.push_back(vk);
            else out.problems.push_back("brake_keys: \"" + k.as_str() + "\" is not a key");
        }
    }
    s.auto_shop = v["auto_shop"].as_bool(s.auto_shop);
    s.buy_without_money = v["buy_without_money"].as_bool(s.buy_without_money);
    s.change_calipers = v["change_calipers"].as_bool(s.change_calipers);
    if (v["calipers"].is_object()) {
        for (const auto& [id, n] : v["calipers"].o) {
            const int64_t which = n.as_int(-1);
            if (!known(id, "calipers")) continue;
            if (which >= 0 && which <= 64) s.calipers[id] = static_cast<int>(which);
            else out.problems.push_back("calipers, " + id + ": 0 to 64, please");
        }
    }
    s.test_text_lookup = static_cast<uint64_t>(v["title"]["text_lookup"].as_int(0));
    s.watch_menus = v["watch_menus"].as_bool(s.watch_menus);
    s.gamepad = v["gamepad"].as_bool(s.gamepad);
    number("strongest_g", 0.3, 6.0, s.strongest_g);
    number("glow", 0, 10, s.glow);
    number("start_after_s", 0, 600, s.start_after_s);
    s.min_size_mb = static_cast<int>(std::clamp<int64_t>(v["title"]["min_size_mb"].as_int(s.min_size_mb), 0, 4096));
    out.settings = std::move(s);
    return out;
}

float Pedal::read(const Settings& settings) {
    select_ = false;
    DWORD pid = 0;
    const HWND front = GetForegroundWindow();
    if (front) GetWindowThreadProcessId(front, &pid);
    if (pid != GetCurrentProcessId()) return 0;
    for (const int vk : settings.keys) {
        if (GetAsyncKeyState(vk) & 0x8000) return 1;
    }
    if (!settings.gamepad) return 0;
    if (!tried_) {
        tried_ = true;
        for (const wchar_t* dll : {L"xinput1_4.dll", L"xinput9_1_0.dll"}) {
            if (const HMODULE m = LoadLibraryExW(dll, nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32)) {
                get_state_ = reinterpret_cast<void*>(GetProcAddress(m, "XInputGetState"));
                if (get_state_) break;
            }
        }
    }
    // Asking for a pad that is not there is slow: once in two seconds.
    const uint64_t now = GetTickCount64();
    if (!get_state_ || (!there_ && now < look_again_)) return 0;
    there_ = false;
    int most = 0;
    for (DWORD user = 0; user < 4; ++user) {
        XState state{};
        if (reinterpret_cast<XInputGetStateFn>(get_state_)(user, &state) != ERROR_SUCCESS) continue;
        there_ = true;
        most = std::max<int>(most, state.left_trigger);
        select_ = (state.buttons & 0x1000) != 0;
        break;
    }
    if (!there_) look_again_ = now + 2000;
    return most <= kTriggerRest ? 0.0f : static_cast<float>(most - kTriggerRest) / static_cast<float>(255 - kTriggerRest);
}

}  // namespace brakes_mod
