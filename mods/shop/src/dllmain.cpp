// VodkaShop: buy cars and properties with the game's money.
//
// The layer loads this DLL from its mods folder before the title starts. All
// the work happens on threads of our own (one waits for the title and
// resolves the build file, one shows the phone, one works the game's Real
// Estate app and the world) and, for anything that calls into the title, on
// the title's threads: through the tick, inside the native runner's jobs, or
// inside the Real Estate app's event filter (gamebridge.h).
//
// The properties are sold in the game's own phone app "Real Estate"
// (gamebridge.h). The mod's own phone-like window, its prompt and its keys
// exist only in the test host (`in_test_host`), never in the game.
//
// The DLL can also leave again while the game runs, so that a new build can
// take its place (docs/kb/hot-reload.md): `vmod_shutdown` ends every thread,
// takes every hook out and destroys every window, and only then is
// FreeLibrary safe.
#include <algorithm>
#include <atomic>
#include <cstring>
#include <mutex>
#include <optional>
#include <set>
#include <string>
#include <vector>

#include <windows.h>

#include "capabilities.h"
#include "gamebridge.h"
#include "live.h"
#include "menu.h"
#include "package.h"
#include "premises.h"
#include "preview.h"
#include "purchases.h"
#include "reload.h"
#include "scan.h"
#include "features.h"
#include "shop.h"
#include "transition.h"
#include "vmod/gamephone.h"
#include "vmod/hook.h"
#include "vmod/json.h"
#include "vmod/log.h"
#include "vmod/native.h"
#include "vmod/phone.h"
#include "vmod/title.h"
#include "vmod/ui.h"
#include "vmod/util.h"
#include "vmod/world.h"
#include "wallet.h"

namespace {

using vmod::json::Value;
namespace fs = std::filesystem;

HINSTANCE g_instance = nullptr;
vmod::ModHome g_home;  // asked in DllMain: see `vmod::mod_home`
fs::path g_data;       // mods\VodkaShop\ beside the DLL, or the folder the DLL was told

shop::Shop g_shop;
std::mutex g_menu_mutex;  // the menu is driven by the keys and by Exec
shop::Menu g_menu(g_shop);
vmod::PhoneTheme g_theme;
vmod::PromptStyle g_prompt_style;
vmod::InputConfig g_input;

/// How the shops hang on the game's own phone (shop.json, "game_phone").
struct PhoneLink {
    bool enabled = true;
    int key = 'G';            // on the game phone's home screen: opens the shops
    int exit_key = VK_CONTROL;  // puts the game's phone away when the shops open (0: leave it)
    int open_key = VK_UP;       // takes it out again when the shops are left by "back" (0: do not)
    bool prompts = true;        // the keys drawn as the game draws its own, in the corner
    int rows_below = 3;         // lines of the game's own prompts on its phone's home screen
    std::wstring label;         // of the line that opens the shops; empty: by language
};
PhoneLink g_link;

std::mutex g_game_phone_mutex;  // the search runs on a thread of its own
vmod::GamePhone g_game_phone;

std::atomic<DWORD> g_tick_thread{0};
std::atomic<bool> g_in_tick{false};

// ---- leaving (vmod_shutdown) ---------------------------------------------------
//
// Every loop of the mod ends once `g_stop` is set, and every wait in them is
// a wait for `g_stop_event`, so none of them sleeps through it.

HANDLE g_stop_event = nullptr;  // manual reset; set together with `g_stop`
std::atomic<bool> g_stop{false};
std::atomic<bool> g_stopped{false};  // `vmod_shutdown` has finished: nothing of the mod runs
std::mutex g_shutdown_mutex;         // one `vmod_shutdown` at a time

/// The threads the mod started, for `vmod_shutdown` to wait for. The lock
/// also orders "start a thread or hook something" against "stop": nothing is
/// started or hooked once `g_stop` is set.
std::mutex g_threads_mutex;
HANDLE g_main_handle = nullptr;
HANDLE g_ui_handle = nullptr;
HANDLE g_finder_handle = nullptr;
HANDLE g_tick_handle = nullptr;
HANDLE g_estate_handle = nullptr;

/// The mod's own phone-like window, its prompt on the game's phone and its
/// keys (and the keyboard hook for them): only in the test host (tests/host),
/// which marks itself by an export. In the game none of it exists, and no
/// setting turns it on.
bool g_own_phone = false;

bool in_test_host() {
    return GetProcAddress(GetModuleHandleW(nullptr), "vmod_test_host") != nullptr;
}
/// shop.json: a purchase is recorded when the money cannot be read.
std::atomic<bool> g_buy_without_money{false};
/// shop.json: what no session of the game has shown to work yet (features.h).
/// Read before the threads start, then not changed.
shop::features::Features g_features;
/// shop.json: live.json for the premises editor.
std::atomic<bool> g_live_position{true};
/// shop.json: the editor's place shown in the world (preview.json).
std::atomic<bool> g_live_preview{true};
/// shop.json: the editor's map scan (scan.json).
std::atomic<bool> g_map_scan{true};
vmod::Title g_title;  // written before the estate thread starts

/// The tick does no more work once it is asked to park and nothing is under
/// way (see `on_tick`); `g_ticks` tells whether the game runs the tick at all.
std::atomic<bool> g_parking{false};
std::atomic<bool> g_parked{false};
std::atomic<uint64_t> g_ticks{0};

std::atomic<int> g_exec_calls{0};      // callers inside VodkaShop_Exec right now
std::atomic<bool> g_key_hook{false};   // the keyboard hook is set (told by the phone's thread)
std::atomic<bool> g_test_hold{false};  // Exec "test-hold": the keys are held as if a screen were up

/// Waits `ms`, or less when the mod is asked to stop; true when it is.
bool stop_within(DWORD ms) {
    if (!g_stop_event) {
        Sleep(ms);
        return g_stop.load();
    }
    return WaitForSingleObject(g_stop_event, ms) == WAIT_OBJECT_0;
}

/// Starts one of the mod's threads and keeps its handle. Not once the mod
/// was asked to stop: nobody would wait for that thread.
bool start_thread(HANDLE& slot, LPTHREAD_START_ROUTINE entry, void* param) {
    std::lock_guard<std::mutex> lock(g_threads_mutex);
    if (g_stop.load() || slot) return false;
    slot = CreateThread(nullptr, 0, entry, param, 0, nullptr);
    return slot != nullptr;
}

struct Settings {
    std::string language = "en";
    std::string slot = "default";
    vmod::TitleQuery title;
    int settle_ms = 5000;
    bool backup = true;
    int backup_keep = 5;
    std::vector<std::wstring> backup_folders{L"%APPDATA%\\app.skuza.vodka\\data", L"%LOCALAPPDATA%\\larp\\data"};
};

Value load_json(const fs::path& file, const char* what) {
    auto text = vmod::read_file(file);
    if (!text) {
        VWARN("%s: %s is missing", what, file.string().c_str());
        return Value::null();
    }
    auto parsed = vmod::json::parse(*text);
    if (!parsed.ok()) {
        VERR("%s: %s: %s", what, file.filename().string().c_str(), parsed.error.c_str());
        return Value::null();
    }
    return parsed.value;
}

/// One key or a list of up to three; a list replaces all three.
void read_keys(const Value& value, int out[3]) {
    if (value.is_string()) {
        if (int vk = vmod::key_from_name(value.s)) {
            out[0] = vk;
            out[1] = out[2] = 0;
        }
        return;
    }
    if (!value.is_array() || value.a.empty()) return;
    int keys[3] = {};
    int count = 0;
    for (size_t k = 0; k < value.a.size() && count < 3; ++k) {
        if (int vk = vmod::key_from_name(value.a[k].as_str())) keys[count++] = vk;
    }
    if (count == 0) return;
    for (int k = 0; k < 3; ++k) out[k] = keys[k];
}

/// A key by name; "none" (or "") gives 0, anything unknown keeps `fallback`.
int read_key(const Value& value, int fallback) {
    if (!value.is_string()) return fallback;
    const std::string name = vmod::lower(value.s);
    if (name.empty() || name == "none") return 0;
    const int vk = vmod::key_from_name(name);
    return vk ? vk : fallback;
}

Settings load_settings() {
    Settings s;
    Value doc = load_json(g_data / "shop.json", "settings");
    s.language = doc["language"].as_str(s.language);
    s.slot = doc["slot"].as_str(s.slot);
    g_buy_without_money = doc["buy_without_money"].as_bool(false);
    std::vector<std::string> switch_warnings;
    g_features = shop::features::read(doc, &switch_warnings);
    for (const std::string& warning : switch_warnings) VWARN("settings: %s", warning.c_str());
    g_live_position = doc["live_position"].as_bool(true);
    g_live_preview = doc["live_preview"].as_bool(true);
    g_map_scan = doc["map_scan"].as_bool(true);

    const Value& keys = doc["keys"];
    if (int vk = vmod::key_from_name(keys["toggle"].as_str())) g_input.toggle = vk;
    read_keys(keys["up"], g_input.up);
    read_keys(keys["down"], g_input.down);
    read_keys(keys["left"], g_input.left);
    read_keys(keys["right"], g_input.right);
    read_keys(keys["select"], g_input.select);
    read_keys(keys["back"], g_input.back);
    g_input.close = read_key(keys["close"], g_input.close);
    g_input.need_foreground = keys["need_foreground"].as_bool(true);

    const Value& link = doc["game_phone"];
    g_link.enabled = link["enabled"].as_bool(true);
    g_link.key = read_key(link["key"], g_link.key);
    g_link.exit_key = read_key(link["exit_key"], g_link.exit_key);
    g_link.open_key = read_key(link["open_key"], g_link.open_key);
    g_link.prompts = link["prompts"].as_bool(true);
    g_link.rows_below = static_cast<int>(std::clamp<int64_t>(link["rows_below"].as_int(g_link.rows_below), 0, 8));
    g_link.label = vmod::widen(link["label"].as_str());
    if (g_link.key == 0) g_link.enabled = false;

    const Value& pad = doc["pad"];
    g_input.pad = pad["enabled"].as_bool(true);
    if (pad["toggle"].is_array()) {
        uint32_t combo = 0;
        for (const Value& button : pad["toggle"].a) combo |= vmod::pad_button_from_name(button.as_str());
        g_input.pad_toggle = combo;
    }

    // How the phone looks is a file of its own, so a look can be shared.
    if (fs::exists(g_data / "theme.json")) {
        const Value theme = load_json(g_data / "theme.json", "theme");
        g_theme.read(theme);
        g_prompt_style.read(theme["prompts"]);
    }
    g_menu.set_columns(g_theme.columns);

    const Value& title = doc["title"];
    if (title["module_prefixes"].is_array()) {
        s.title.prefixes.clear();
        for (const Value& prefix : title["module_prefixes"].a) {
            s.title.prefixes.push_back(vmod::widen(vmod::lower(prefix.as_str())));
        }
    }
    s.title.min_size = static_cast<size_t>(title["min_size_mb"].as_int(32)) << 20;
    s.settle_ms = static_cast<int>(title["settle_ms"].as_int(s.settle_ms));

    const Value& backup = doc["save_backup"];
    s.backup = backup["enabled"].as_bool(true);
    s.backup_keep = static_cast<int>(backup["keep"].as_int(s.backup_keep));
    if (backup["folders"].is_array()) {
        s.backup_folders.clear();
        for (const Value& folder : backup["folders"].a) s.backup_folders.push_back(vmod::widen(folder.as_str()));
    }
    return s;
}

/// Copies the layer's save folders aside before the mod can change anything
/// the game will save. The originals are only read.
void backup_saves(const Settings& s) {
    std::error_code ec;
    const fs::path root = g_data / "backups";
    const fs::path target = root / vmod::timestamp_compact();
    int copied = 0;
    for (const std::wstring& raw : s.backup_folders) {
        fs::path data = vmod::expand_env(raw);
        if (!fs::is_directory(data, ec)) continue;
        for (const fs::directory_entry& title : fs::directory_iterator(data, ec)) {
            fs::path saves = title.path() / "saves";
            if (!fs::is_directory(saves, ec)) continue;
            fs::path to = target / data.parent_path().filename() / title.path().filename() / "saves";
            fs::create_directories(to, ec);
            fs::copy(saves, to, fs::copy_options::recursive | fs::copy_options::overwrite_existing, ec);
            if (ec) {
                VWARN("save backup: %s: %s", saves.string().c_str(), ec.message().c_str());
                ec.clear();
            } else {
                ++copied;
            }
        }
    }
    if (copied == 0) {
        VLOG("save backup: no save folder found");
        return;
    }
    VLOG("save backup: %d save folder(s) copied to %s", copied, target.string().c_str());
    // Only the newest few are kept.
    std::vector<fs::path> all;
    for (const fs::directory_entry& entry : fs::directory_iterator(root, ec)) {
        if (entry.is_directory(ec)) all.push_back(entry.path());
    }
    std::sort(all.begin(), all.end());
    const size_t keep = static_cast<size_t>(std::max(1, s.backup_keep));
    for (size_t k = 0; k + keep < all.size(); ++k) fs::remove_all(all[k], ec);
}

/// The copy, once per game and not once per load of the mod. A build that is
/// swapped in while the game runs (docs/kb/hot-reload.md) finds the mark the
/// first one left in the process: a copy for every reload would push the
/// copies of earlier games out of `keep` within minutes.
void backup_saves_once(const Settings& s) {
    constexpr wchar_t kCopied[] = L"VMOD_VODKASHOP_SAVES_COPIED";
    wchar_t mark[4] = {};
    if (GetEnvironmentVariableW(kCopied, mark, 4) != 0) {
        VLOG("save backup: the saves were copied when this game started; not again for a new build of the mod");
        return;
    }
    backup_saves(s);
    SetEnvironmentVariableW(kCopied, L"1");
}

void on_tick() {
    // The first thread through the hook is the one we work on; a hooked
    // function may be called from others too.
    DWORD self = GetCurrentThreadId();
    DWORD expected = 0;
    if (!g_tick_thread.compare_exchange_strong(expected, self) && expected != self) return;
    if (g_in_tick.exchange(true)) return;
    try {
        // A mod that is leaving finishes the purchase that is under way (the
        // item and the money belong together) and starts nothing after it:
        // from the first tick that finds the shop idle, the title is no
        // longer called. What was only queued is dropped with the mod.
        if ((g_parking.load() || g_stop.load()) && !g_shop.status().busy) {
            g_parked = true;
        } else {
            g_parked = false;
            g_shop.tick();
        }
    } catch (...) {
        // Nothing of ours may unwind into the title.
    }
    ++g_ticks;
    g_in_tick = false;
}

DWORD WINAPI thread_tick(void* param) {
    const int interval = static_cast<int>(reinterpret_cast<intptr_t>(param));
    do {
        on_tick();
    } while (!stop_within(static_cast<DWORD>(interval)));
    return 0;
}

/// Looks for the game phone's home screen until it is found, and again when
/// it is gone. The search reads the game's heap, so it has a thread of its
/// own and is not hurried.
DWORD WINAPI game_phone_thread(void*) {
    bool said = false;
    while (!g_stop.load()) {
        bool found = false;
        {
            std::lock_guard<std::mutex> lock(g_game_phone_mutex);
            found = g_game_phone.read().found;
        }
        if (!found) {
            // On a copy, so the phone's thread never waits for the search.
            vmod::GamePhone search;
            {
                std::lock_guard<std::mutex> lock(g_game_phone_mutex);
                search = g_game_phone;
            }
            const ULONGLONG began = GetTickCount64();
            if (search.locate()) {
                std::lock_guard<std::mutex> lock(g_game_phone_mutex);
                g_game_phone = search;
                VLOG("game phone: its home screen is at 0x%llX (found in %llu ms)",
                     static_cast<unsigned long long>(search.screen()),
                     static_cast<unsigned long long>(GetTickCount64() - began));
                said = false;
            } else if (!said) {
                VLOG("game phone: not there yet (one look takes %llu ms); looking again every few seconds",
                     static_cast<unsigned long long>(GetTickCount64() - began));
                said = true;
            }
        }
        if (stop_within(found ? 2000 : 5000)) break;
    }
    return 0;
}

DWORD WINAPI ui_thread(void*) {
    vmod::PhoneOverlay phone;
    if (!phone.create(g_instance, g_theme, g_data)) {
        VERR("the phone's window could not be created (error %lu)", GetLastError());
        return 0;
    }
    vmod::PromptOverlay prompts;
    const bool have_prompts = g_link.prompts && prompts.create(g_instance, g_prompt_style);
    vmod::Input input;
    input.configure(g_input);
    vmod::PhoneView view;
    std::vector<vmod::Prompt> lines;
    bool trigger_was_down = false;
    bool from_game_phone = false;
    auto pump = [] {
        MSG msg;
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    };
    while (!g_stop.load()) {
        pump();

        // The game's own phone, and whether the game's window has the keys.
        vmod::GamePhoneState theirs;
        if (g_link.enabled && g_game_phone_mutex.try_lock()) {
            theirs = g_game_phone.read();
            g_game_phone_mutex.unlock();
        }
        HWND game = vmod::find_game_window(nullptr);
        const bool front = game && GetForegroundWindow() == game && vmod::game_window_settled(game);
        const bool on_their_home = theirs.found && theirs.open && theirs.home && front;

        bool open = false;
        {
            std::lock_guard<std::mutex> lock(g_menu_mutex);
            const bool was_open = g_menu.open();
            vmod::Nav nav = input.poll(was_open);
            // The shops' key on the game phone's home screen.
            const bool trigger_down = g_link.enabled && vmod::KeyHold::take(g_link.key);
            const bool trigger = trigger_down && !trigger_was_down;
            trigger_was_down = trigger_down;
            if (!was_open && on_their_home && trigger) {
                nav = vmod::Nav::Toggle;
                from_game_phone = true;
                // The game's phone goes down while ours is up.
                if (g_link.exit_key) vmod::KeyHold::tap(g_link.exit_key);
            } else if (nav == vmod::Nav::Toggle && !was_open) {
                from_game_phone = false;
                // While the game is starting the phone cannot be shown (see
                // `game_window_settled`), so it is not opened either.
                if (!vmod::game_window_settled(game)) {
                    static bool said = false;
                    if (!said) VLOG("the phone waits until the game shows its picture");
                    said = true;
                    nav = vmod::Nav::None;
                }
            }
            if (nav != vmod::Nav::None) g_menu.handle(nav);
            open = g_menu.open();
            if (was_open && !open) {
                // Left by "back" from where the game's phone led here: that
                // phone comes out again.
                if (from_game_phone && g_menu.take_left_by_back() && g_link.open_key) {
                    vmod::KeyHold::tap(g_link.open_key);
                }
                from_game_phone = false;
            }
            if (open) view = g_menu.view();
        }
        input.share_menu_state(open);

        // While a screen of ours is up the game gets no keys; on the game
        // phone's home screen it only does not get the key that opens the shops.
        if ((open && front) || g_test_hold.load()) {
            vmod::KeyHold::hold(vmod::KeyHold::Mode::All);
        } else if (on_their_home && !open) {
            vmod::KeyHold::hold(vmod::KeyHold::Mode::Some, &g_link.key, 1);
        } else {
            vmod::KeyHold::hold(vmod::KeyHold::Mode::None);
        }
        g_key_hook = vmod::KeyHold::active();

        // The keys, drawn where and how the game draws its own.
        if (have_prompts) {
            const shop::Lang lang = g_shop.language();
            lines.clear();
            int rows_below = 0;
            if (open) {
                view.hint.clear();
                lines.push_back({vmod::widen(shop::tr(lang, shop::Text::PromptSelect)), vmod::key_label(g_input.select[0])});
                lines.push_back({vmod::widen(shop::tr(lang, shop::Text::PromptBack)), vmod::key_label(g_input.back[0])});
                // A phone of the game's that stayed up keeps its own lines.
                if (theirs.open) rows_below = theirs.home ? g_link.rows_below : 2;
            } else if (on_their_home) {
                lines.push_back({g_link.label.empty() ? vmod::widen(shop::tr(lang, shop::Text::PromptShops)) : g_link.label,
                                 vmod::key_label(g_link.key)});
                rows_below = g_link.rows_below;
            }
            prompts.update(lines, rows_below, !lines.empty());
        }

        // While it slides away the phone keeps showing its last screen.
        phone.update(view, open);
        if (stop_within(open || phone.visible() || theirs.open ? 16 : 40)) break;
    }

    // The mod is leaving (vmod_shutdown). Whatever this thread put into the
    // process points at code that is about to be unloaded, so all of it goes,
    // here, on the thread that made it.
    input.share_menu_state(false);  // a layer that holds the pad's buttons back while the phone is open lets go
    // The keyboard goes back to the game the gentle way first: a key of ours
    // that is still down keeps the hook until it is released, three seconds
    // at most (`KeyHold::hold`). Then whatever is left is dropped.
    const ULONGLONG give_up = GetTickCount64() + 3500;
    do {
        vmod::KeyHold::hold(vmod::KeyHold::Mode::None);
        pump();
        if (!vmod::KeyHold::active()) break;
        Sleep(10);
    } while (GetTickCount64() < give_up);
    vmod::KeyHold::drop();
    g_key_hook = false;
    prompts.destroy();
    phone.destroy();
    // A message or a key that was already on its way to this thread is
    // answered now, while the code that answers it is still there.
    pump();
    return 0;
}

// ---- the game's Real Estate app and the world ------------------------------------

/// The purchases made in the Real Estate app (purchases.h): asked for on a
/// game thread, which writes no files and takes no money; written down, paid
/// for and owned on this mod's own thread, in that order.
shop::Purchases g_purchases(g_shop);

/// The packages folder (reload.h). Made by the main thread before the estate
/// thread starts, then only that thread's.
std::optional<shop::package::Packages> g_packages;

/// The catalog's properties as the Real Estate app shows them: those for
/// sale, and those owned.
std::vector<gamebridge::Listing> make_listings() {
    std::vector<gamebridge::Listing> out;
    for (const shop::Item& item : g_shop.catalog().items) {
        if (!shop::listed(item, g_shop.owns(item.id))) continue;
        gamebridge::Listing listing;
        listing.id = item.id;
        listing.name = item.name;
        listing.place = item.place;
        listing.price = item.price;
        if (!item.picture.empty()) listing.picture = g_data / fs::path(vmod::widen(item.picture));
        listing.owned = g_shop.owns(item.id);
        out.push_back(std::move(listing));
    }
    return out;
}

/// "Buy" in the Real Estate app, on a game thread: only looked at here. The
/// app shows it as bought at once; should the purchase be refused after all
/// (`take_purchases`), the listing is for sale again at the app's next opening.
gamebridge::BuyAnswer on_buy(const std::string& id) {
    const shop::Purchases::Answer asked = g_purchases.request(id);
    gamebridge::BuyAnswer answer;
    answer.bought = asked.accepted;
    answer.reason = asked.reason;
    return answer;
}

/// Says what became of the purchases and acts on it: the props of what is
/// owned now go up, and the app's listings follow.
void tell_purchases(const std::vector<shop::Purchases::Event>& events) {
    using Kind = shop::Purchases::Kind;
    bool changed = false;
    for (const shop::Purchases::Event& event : events) {
        const std::string price = shop::format_money(event.price, "$");
        switch (event.kind) {
            case Kind::Bought:
                VLOG("estate: %s bought for %s (%s): %s", event.id.c_str(), price.c_str(),
                     event.charged ? "charged" : "NOT charged", event.note.c_str());
                premises::bought(event.id);
                transition::bought(event.id);
                changed = true;
                break;
            case Kind::Recovered:
                VWARN("estate: %s (%s): %s", event.id.c_str(), price.c_str(), event.note.c_str());
                changed = true;
                break;
            case Kind::Refused:
                VWARN("estate: %s was NOT bought: %s", event.id.c_str(), event.note.c_str());
                changed = true;
                break;
            case Kind::NotSaved:
                VERR("estate: %s: %s", event.id.c_str(), event.note.c_str());
                break;
            case Kind::Saved:
                VLOG("estate: %s: %s", event.id.c_str(), event.note.c_str());
                break;
        }
    }
    if (changed) gamebridge::set_listings(make_listings());
}

/// What the catalog and the ownership record say about the world.
struct Estate {
    std::vector<shop::Item> properties;
    std::set<std::string> owned;
    std::vector<transition::Gate> gates;
};

Estate estate_now() {
    Estate out;
    for (const shop::Item& item : g_shop.catalog().items) {
        if (item.type != "property") continue;
        const bool owned = g_shop.owns(item.id);
        if (owned) out.owned.insert(item.id);
        for (const transition::Spec& spec : item.transitions) {
            out.gates.push_back(transition::gate_of(item.id, item.position, owned, spec));
        }
        out.properties.push_back(item);
    }
    return out;
}

/// Says what was done with every package, and writes packages-state.json.
void tell_packages(const shop::package::Packages::News& news) {
    namespace package = shop::package;
    const package::Report& report = news.report;
    for (const package::Result& r : report.packages) {
        const std::string who = r.id.empty() ? r.file : r.file + " (" + r.id + " " + r.version + " by " + r.creator + ")";
        if (r.state == package::State::Active) {
            VLOG("packages: %s is in: %zu property(ies)", who.c_str(), r.properties.size());
        } else if (r.state == package::State::Refused) {
            VWARN("packages: %s was refused: %s", who.c_str(), r.reason.c_str());
        } else {
            VLOG("packages: %s is switched off (it is in the disabled folder)", who.c_str());
        }
        for (const std::string& note : r.notes) VWARN("packages: %s: %s", r.file.c_str(), note.c_str());
    }
    VLOG("packages: %zu in %s: %zu in, %zu refused, %zu switched off", report.packages.size(),
         vmod::narrow((g_data / "packages").wstring()).c_str(), report.count(package::State::Active),
         report.count(package::State::Refused), report.count(package::State::Disabled));
    if (!news.problem.empty()) VWARN("packages: %s", news.problem.c_str());
    // Written only where there is something to say, so that a mod without
    // packages leaves no file behind.
    std::error_code ec;
    if (!report.packages.empty() || fs::exists(g_data / "packages-state.json", ec)) {
        vmod::write_file_atomic(g_data / "packages-state.json", package::state_text(report, vmod::timestamp_iso()));
    }
}

/// A package that came, changed or went while the game runs: the catalog, the
/// app and the world follow. The ownership record and the money do not.
void look_at_packages() {
    if (!g_packages) return;
    auto news = g_packages->look(GetTickCount64(), g_purchases.in_flight() > 0);
    if (!news) return;
    VLOG("packages: the folder changed: %zu property(ies) new, %zu changed, %zu gone", news->changes.added.size(),
         news->changes.changed.size(), news->changes.removed.size());
    tell_packages(*news);
    if (news->changes.none()) return;
    g_shop.set_catalog(std::move(news->catalog));
    Estate estate = estate_now();
    // First the entrances: whoever is in a room that goes is moved out of it.
    transition::configure(std::move(estate.gates));
    premises::update(std::move(estate.properties), estate.owned);
    gamebridge::set_listings(make_listings());
}

/// The purchases asked for since the last look, each taken as far as it can
/// go now: written down, then paid for, then owned.
void take_purchases() { tell_purchases(g_purchases.step()); }

/// capabilities.json in the mod's folder: what holds in this run of the game
/// (capabilities.h), for the editor. `init` and `bridged` are what was found;
/// nullptr: the build of the game is not the one this mod was made for.
void write_capabilities(const vmod::world::Init* init, bool runner, bool bridged) {
    namespace caps = shop::caps;
    caps::Table table = caps::built_in();
    if (!init) {
        table.turn_off("", std::string("this build of the game (") + g_title.build + ") is not the one this version of the mod was made for (" +
                               vmod::native::kBuild + ")");
    } else {
        if (!runner) table.turn_off("", "the mod could not attach to the game's scripts in this run");
        if (!bridged) table.turn_off("estate.", "the game's Real Estate app was not as expected in this run");
        if (!init->can_spawn) table.turn_off("world.props", "the native that makes objects was not as expected in this run");
        shop::features::apply(g_features, table);
        if (!init->can_spawn || !init->can_delete) {
            table.turn_off("world.prop_streaming", "objects cannot be made and taken away in this run");
        }
        if (!init->can_teleport) table.turn_off("interior.transition", "the player cannot be moved in this run");
        if (!init->can_turn || !init->can_teleport) table.turn_off("door.leaf", "objects cannot be moved and turned in this run");
        if (!init->can_turn) table.turn_off("world.prop_heading", "the native that turns objects was not as expected in this run");
        if (!init->can_ground) table.turn_off("world.heightmap", "the native that reads ground height was not as expected in this run");
        if (!init->can_spawn || !g_live_preview.load()) {
            table.turn_off("preview.live", g_live_preview.load() ? "objects cannot be made in this run"
                                                                 : "switched off in shop.json (\"live_preview\")");
        }
        if (!g_live_position.load()) table.turn_off("preview.player_position", "switched off in shop.json (\"live_position\")");
    }
    if (!vmod::write_file_atomic(g_data / "capabilities.json", caps::report_text(table, g_title.build, vmod::timestamp_iso()))) {
        VWARN("capabilities.json could not be written");
    }
}

DWORD WINAPI estate_thread(void*) {
    namespace native = vmod::native;
    namespace world = vmod::world;
    const vmod::Title& title = g_title;
    if (title.build != native::kBuild) {
        VLOG("estate: build %s is not %s: the Real Estate app and the world are left alone", title.build.c_str(),
             native::kBuild);
        write_capabilities(nullptr, false, false);
        return 0;
    }
    native::open_trace();
    // The natives, for the props and the teleport. Every hook takes seconds
    // to go in: this thread waits for them, nothing of the game does.
    const world::Init init = world::init(title);
    for (const std::string& note : init.notes) VLOG("world: %s", note.c_str());
    bool runner = false;
    if (!init.can_read) {
        VWARN("world: the natives that read where the player is are not all as expected: no props, no teleport");
    } else if (!g_stop.load()) {
        const native::Bound& tick = world::bound("PLAYER_PED_ID");
        const ULONGLONG began = GetTickCount64();
        const vmod::HookResult hooked = native::start_runner(tick.address, tick.steal);
        runner = hooked.ok;
        if (hooked.ok) {
            VLOG("world: the native runner is up on PLAYER_PED_ID (%llu ms); spawn %d, teleport %d, delete %d",
                 static_cast<unsigned long long>(GetTickCount64() - began), init.can_spawn ? 1 : 0,
                 init.can_teleport ? 1 : 0, init.can_delete ? 1 : 0);
        } else {
            VWARN("world: the native runner: %s", hooked.error.c_str());
        }
    }

    // What the last run began and did not finish, before anything is shown as
    // for sale. (The props of these go up with the other owned ones below.)
    g_purchases.set_buy_without_money(g_buy_without_money.load());
    for (const shop::Purchases::Event& event : g_purchases.recover()) {
        VWARN("estate: %s (%s): %s", event.id.c_str(), shop::format_money(event.price, "$").c_str(), event.note.c_str());
    }

    // Objects that could not be taken away again are made once and stay.
    if (init.can_delete) premises::stream_by(g_features.streaming);
    premises::swing_leaves(g_features.leaves && init.can_turn && init.can_teleport);
    Estate estate = estate_now();
    premises::configure(std::move(estate.properties), estate.owned);
    if (g_features.transitions && init.can_teleport) {
        transition::start();
        transition::configure(std::move(estate.gates));
    } else if (!estate.gates.empty()) {
        VLOG("transition: %zu entrance(s) are not used: %s", estate.gates.size(),
             g_features.transitions ? "the player cannot be moved in this run" : "switched off in shop.json");
    }

    gamebridge::set_listings(make_listings());
    gamebridge::Callbacks callbacks;
    callbacks.on_buy = on_buy;
    callbacks.on_go = [](const std::string& id) { premises::go(id); };
    const bool bridged = !g_stop.load() && gamebridge::start(title, std::move(callbacks), &g_stop);
    write_capabilities(&init, runner, bridged);

    if (g_live_position.load()) live::start(g_data / "live.json");
    if (g_live_preview.load()) preview::start(g_data);
    if (g_map_scan.load()) scan::start(g_data);
    while (native::wait_trace(g_stop_event, 100)) {
        native::flush_trace();
        if (bridged) gamebridge::poll();
        take_purchases();
        wallet::report();
        look_at_packages();
        premises::tick();
        transition::tick();
        live::tick();
        preview::tick();
        scan::tick();
    }
    // A scan puts the player back and unfreezes them while the runner still runs jobs.
    scan::stop(8000);
    live::stop();
    transition::stop();
    // Its props go while the runner still runs jobs (it stops after this thread).
    preview::stop(3000);
    native::flush_trace();
    take_purchases();
    wallet::report();
    if (const size_t left = g_purchases.in_flight()) {
        // Each is written down as pending: the next start makes it owned.
        VWARN("estate: %zu purchase(s) had not ended when the mod left; the next start finishes them", left);
    }
    return 0;
}

DWORD WINAPI main_thread(void*) {
    const fs::path dll = vmod::module_path(g_instance);
    g_data = g_home.data;
    vmod::log::open(g_data / (g_home.name + L".log"));
    VLOG("VodkaShop %s loaded from %s into %s", VMOD_VERSION, dll.string().c_str(),
         vmod::module_path(nullptr).filename().string().c_str());
    if (g_home.told) VLOG("its folder was given by whoever loaded it: %s", g_data.string().c_str());

    Settings settings = load_settings();
    // English unless Slovak is asked for.
    g_shop.set_language(vmod::lower(settings.language) == "sk" ? shop::Lang::Sk : shop::Lang::En);

    shop::Catalog catalog = shop::Catalog::parse(load_json(g_data / "catalog.json", "catalog"));
    for (const std::string& warning : catalog.warnings) VWARN("catalog: %s", warning.c_str());
    VLOG("catalog: %zu item(s) in %zu app(s)", catalog.items.size(), catalog.apps.size());
    // The premises editor's properties: one file each.
    const fs::path premises_folder = g_data / "premises";
    const shop::PremisesLoad premises_load = catalog.add_premises_folder(premises_folder);
    for (const std::string& warning : premises_load.warnings) VWARN("premises: %s", warning.c_str());
    VLOG("premises: %zu file(s) in %s: %zu loaded, %zu skipped", premises_load.files,
         vmod::narrow(premises_folder.wstring()).c_str(), premises_load.loaded, premises_load.skipped());
    // What creators share: one package file each, read by the mod itself.
    {
        static shop::caps::Table table = shop::caps::built_in();  // the packages look into it as long as the mod is there
        shop::features::apply(g_features, table);
        shop::package::Setup setup;
        setup.base = std::move(catalog);
        setup.folder = g_data / "packages";
        setup.options.runtime_version = VMOD_VERSION;
        setup.options.game_build = vmod::native::kBuild;
        setup.options.capabilities = &table;
        setup.options.cache = setup.folder / ".cache";
        setup.live = g_features.live_reload;
        setup.updates = g_features.updates;
        g_packages.emplace(std::move(setup));
        shop::package::Packages::News news = g_packages->load();
        tell_packages(news);
        g_shop.set_catalog(std::move(news.catalog));
    }
    if (!g_shop.open_store(g_data / "saves", settings.slot)) {
        g_shop.add_problem("the ownership record of slot \"" + settings.slot + "\" is unreadable");
    }

    g_own_phone = in_test_host();
    if (g_own_phone) {
        VLOG("own phone: shown, this is the test host");
        start_thread(g_ui_handle, ui_thread, nullptr);
    } else {
        VLOG("own phone: none (no window, no prompt, no keys): the properties are in the game's Real Estate app");
    }

    // Mods load before the title: wait for its module to be mapped.
    std::optional<vmod::Title> title;
    while (!(title = vmod::find_title(settings.title))) {
        if (stop_within(250)) return 0;
    }
    VLOG("title: build %s, base 0x%llX, %.1f MB, %s", title->build.c_str(),
         static_cast<unsigned long long>(title->base), static_cast<double>(title->size) / (1024.0 * 1024.0),
         vmod::narrow(title->path).c_str());
    g_shop.set_title(title->build);

    // The layer places its own patches right after mapping: look only after.
    if (stop_within(static_cast<DWORD>(std::max(0, settings.settle_ms)))) return 0;

    g_title = *title;
    // The Real Estate bridge takes the player's money and puts props into the
    // world, and the game saves what follows from both. The saves are copied
    // aside before that thread exists, whether or not it gets anywhere.
    if (settings.backup && title->build == vmod::native::kBuild) backup_saves_once(settings);
    start_thread(g_estate_handle, estate_thread, nullptr);

    const fs::path build_file = g_data / "builds" / (title->build + ".json");
    Value build_doc = load_json(build_file, "build file");
    if (!build_doc.is_object()) {
        VWARN("no usable build file for build %s: the menu works, buying does not", title->build.c_str());
        return 0;
    }
    vmod::Bindings bindings = vmod::Bindings::load(*title, build_doc);
    VLOG("build file: %zu function(s), %zu value(s), %zu proc(s) for \"%s\"", bindings.functions.size(),
         bindings.values.size(), bindings.procs.size(), bindings.label.c_str());
    for (const std::string& problem : bindings.problems) VWARN("build file: %s", problem.c_str());
    for (const auto& entry : bindings.unusable) {
        VWARN("build file: proc \"%s\" cannot run: %s", entry.first.c_str(), entry.second.c_str());
    }
    const vmod::TickSpec tick = bindings.tick;
    const bool anything_runs = bindings.unusable.size() < bindings.procs.size();
    g_shop.set_bindings(std::move(bindings));

    // The game's own phone: where its home screen keeps its state (for the
    // own phone's prompt on it).
    if (g_link.enabled && g_own_phone) {
        std::string problem;
        const vmod::GamePhoneSpec spec = vmod::GamePhoneSpec::read(*title, build_doc, &problem);
        if (spec.usable()) {
            {
                std::lock_guard<std::mutex> lock(g_game_phone_mutex);
                g_game_phone.configure(spec);
            }
            VLOG("game phone: the shops open from its home screen with %s", vmod::narrow(vmod::key_label(g_link.key)).c_str());
            start_thread(g_finder_handle, game_phone_thread, nullptr);
        } else {
            VWARN("game phone: %s", problem.empty() ? "the build file does not describe it: the shops open with their own key only"
                                                    : problem.c_str());
        }
    }

    // The build file's own way of buying (a tick and procs) changes the game
    // too. For the build the bridge knows, the copy was made above.
    if (settings.backup && anything_runs && tick.kind != vmod::TickSpec::Kind::None &&
        title->build != vmod::native::kBuild) {
        backup_saves_once(settings);
    }

    vmod::HookResult hooked;
    {
        // Under the lock that `vmod_shutdown` sets `g_stop` under: a hook that
        // went in after the mod was asked to stop would never come out.
        std::lock_guard<std::mutex> lock(g_threads_mutex);
        if (g_stop.load()) return 0;
        switch (tick.kind) {
            case vmod::TickSpec::Kind::Entry: hooked = vmod::hook_entry(tick.address, tick.steal, on_tick); break;
            case vmod::TickSpec::Kind::Callsite: hooked = vmod::hook_callsite(tick.address, on_tick); break;
            case vmod::TickSpec::Kind::Thread:
                g_tick_handle = CreateThread(nullptr, 0, thread_tick,
                                             reinterpret_cast<void*>(static_cast<intptr_t>(tick.interval_ms)), 0, nullptr);
                hooked.ok = g_tick_handle != nullptr;
                break;
            case vmod::TickSpec::Kind::None: hooked.error = "none in the build file"; break;
        }
    }
    if (hooked.ok) {
        VLOG("tick: running");
        g_shop.set_tick_running(true);
    } else {
        VWARN("tick: %s", hooked.error.c_str());
        if (tick.kind != vmod::TickSpec::Kind::None) g_shop.add_problem("tick: " + hooked.error);
    }
    return 0;
}

Value status_json() {
    shop::Status s = g_shop.status();
    Value doc = Value::object();
    doc.set("version", Value::string(VMOD_VERSION));
    doc.set("title_found", Value::boolean(s.title_found));
    doc.set("build", Value::string(s.build));
    doc.set("bindings_loaded", Value::boolean(s.bindings_loaded));
    doc.set("tick_running", Value::boolean(s.tick_running));
    doc.set("money_known", Value::boolean(s.money_known));
    doc.set("money", Value::integer(s.money));
    doc.set("busy", Value::boolean(s.busy));
    doc.set("result_seq", Value::integer(static_cast<int64_t>(s.result_seq)));
    doc.set("last_ok", Value::boolean(s.last_ok));
    doc.set("last_message", Value::string(s.last_message));
    doc.set("slot", Value::string(s.slot));
    Value problems = Value::array();
    for (const std::string& p : s.problems) problems.push(Value::string(p));
    doc.set("problems", std::move(problems));
    Value owned = Value::array();
    for (const shop::Owned& o : g_shop.owned()) owned.push(Value::string(o.id));
    doc.set("owned", std::move(owned));
    doc.set("data", Value::string(vmod::narrow(g_data.wstring())));
    doc.set("key_hook", Value::boolean(g_key_hook.load()));
    doc.set("stopping", Value::boolean(g_stop.load()));
    doc.set("stopped", Value::boolean(g_stopped.load()));
    return doc;
}

/// Asks the tick to start nothing new and waits until nothing is under way.
/// False when a purchase did not finish in time; the tick then goes on as
/// before.
bool park_tick(DWORD timeout_ms) {
    if (!g_shop.status().tick_running) return true;  // nothing of ours calls the title
    const uint64_t ticks_before = g_ticks.load();
    const ULONGLONG began = GetTickCount64();
    g_parking = true;
    while (GetTickCount64() - began < timeout_ms) {
        if (g_parked.load()) return true;
        // The game does not run the tick right now (it is paused or loading).
        // Then nothing moves either, and an idle shop stays idle: the first
        // tick that comes later parks.
        if (GetTickCount64() - began >= 500 && g_ticks.load() == ticks_before && !g_shop.status().busy) return true;
        Sleep(5);
    }
    if (g_parked.load()) return true;
    g_parking = false;
    return false;
}

/// Waits for one of the mod's threads to end and lets its handle go.
bool join(HANDLE& slot, const char* what, DWORD timeout_ms) {
    HANDLE thread = nullptr;
    {
        std::lock_guard<std::mutex> lock(g_threads_mutex);
        thread = slot;
    }
    if (!thread) return true;
    if (WaitForSingleObject(thread, timeout_ms) != WAIT_OBJECT_0) {
        VWARN("shutdown: the %s thread did not end within %lu ms", what, timeout_ms);
        return false;
    }
    std::lock_guard<std::mutex> lock(g_threads_mutex);
    CloseHandle(thread);
    slot = nullptr;
    return true;
}

}  // namespace

/// Stops the mod so that its DLL can be unloaded while the game runs
/// (docs/kb/hot-reload.md). Returns 1 when FreeLibrary is safe: every thread
/// the mod started has ended, the tick is out of the title's code and no
/// thread is inside it, the keyboard hook and the windows are gone, the log is
/// written and closed. Returns 0 when it is not, and then the DLL MUST stay
/// loaded:
///
///   - a purchase or delivery was under way and did not finish within five
///     seconds: nothing was stopped, the mod works on as before;
///   - a thread did not end in time, a caller is still inside VodkaShop_Exec,
///     or the tick could not be taken out (hook.h, `unhook_all`): the mod is
///     partly stopped and stays so; calling again goes on from there.
///
/// It waits (up to some seconds), so never call it under the loader's lock
/// (DllMain) or from the title's thread, which the tick runs on. Calling it
/// again after a 1 is harmless. What only lives in memory is lost: the open
/// screen, a queued purchase that had not begun, the game phone's position.
extern "C" __declspec(dllexport) int vmod_shutdown() {
    std::lock_guard<std::mutex> one(g_shutdown_mutex);
    if (g_stopped.load()) return 1;
    VLOG("shutdown: asked to stop");

    // The item and the money of a purchase belong together: what is under way
    // is finished before anything stops. (A second call, after a part stop,
    // has nothing to wait for: the tick parked or is being taken out.)
    if (!g_stop.load() && !park_tick(5000)) {
        VWARN("shutdown: a purchase is under way and did not finish in 5 s; the mod stays as it is");
        return 0;
    }

    {
        std::lock_guard<std::mutex> lock(g_threads_mutex);
        g_stop = true;
    }
    if (g_stop_event) SetEvent(g_stop_event);

    // The main thread first: it is the one that starts the others.
    bool clean = join(g_main_handle, "main", 15000);
    clean = join(g_ui_handle, "phone", 8000) && clean;
    clean = join(g_finder_handle, "game phone", 10000) && clean;
    clean = join(g_tick_handle, "tick", 5000) && clean;
    // A hook that is going in takes seconds: the estate thread finishes it first.
    if (join(g_estate_handle, "estate", 30000)) {
        // The props go while the runner still runs jobs; then the runner, then
        // every hook of the Real Estate app (and the runner's).
        premises::stop(5000);
        const size_t dropped = vmod::native::stop_runner(2000);
        vmod::world::abandon_all("the mod is leaving");
        if (dropped) VLOG("shutdown: %zu queued job(s) of the native runner dropped", dropped);
        if (!gamebridge::stop(3000)) {
            VWARN("shutdown: a hook of the Real Estate app could not be taken out");
            clean = false;
        }
        vmod::native::flush_trace();
    } else {
        clean = false;
    }

    // Whoever is inside VodkaShop_Exec leaves; new callers are turned away.
    const ULONGLONG began = GetTickCount64();
    while (g_exec_calls.load() != 0 && GetTickCount64() - began < 5000) Sleep(5);
    if (g_exec_calls.load() != 0) {
        VWARN("shutdown: a caller is still inside VodkaShop_Exec");
        clean = false;
    }

    if (vmod::unhook_all(3000)) {
        g_shop.set_tick_running(false);
    } else {
        VWARN("shutdown: the tick could not be taken out of the title's code");
        clean = false;
    }
    if (!clean) {
        VWARN("shutdown: not finished; the DLL must stay loaded");
        return 0;
    }

    vmod::shutdown_drawing();
    vmod::native::flush_trace();
    vmod::native::close_trace();
    VLOG("shutdown: done; the DLL can be unloaded");
    vmod::log::close();
    g_stopped = true;
    return 1;
}

/// A text interface to the shop for tests and for other mods:
///
///   status                 the shop's state as JSON
///   buy <id>               queue a purchase     deliver <id>   call an owned item again
///   money                  ask the game for the money again
///   nav toggle|up|down|left|right|select|back   what the keys do
///   dismiss                take the notification off the screen
///   view                   the phone's screen as text
///   snapshot <file.png>    the phone's screen as a picture
///   test-hold on|off       keep the keyboard from the game as while a screen is up (tests of the hook)
///
/// Returns 1 and the answer in `out`, or 0 and the reason. Once the mod was
/// asked to stop (`vmod_shutdown`) only `status` and `version` are answered.
///
/// It buys things for whoever calls it, so a build for players
/// (tools/release.ps1, VMOD_PLAYER_BUILD) does not offer it.
#ifdef VMOD_PLAYER_BUILD
#define VMOD_CONSOLE_EXPORT
#else
#define VMOD_CONSOLE_EXPORT __declspec(dllexport)
#endif
extern "C" VMOD_CONSOLE_EXPORT int VodkaShop_Exec(const char* command, char* out, unsigned out_size) {
    // `vmod_shutdown` waits until nobody is in here.
    struct Call {
        Call() { ++g_exec_calls; }
        ~Call() { --g_exec_calls; }
    } call;
    auto answer = [&](bool ok, const std::string& text) {
        if (out && out_size) {
            size_t n = std::min<size_t>(text.size(), out_size - 1);
            std::memcpy(out, text.data(), n);
            out[n] = '\0';
        }
        return ok ? 1 : 0;
    };
    if (!command) return answer(false, "no command");
    std::string line(command);
    std::string verb = line.substr(0, line.find(' '));
    std::string rest = line.size() > verb.size() ? line.substr(verb.size() + 1) : std::string();
    std::string error;

    if (verb == "status") return answer(true, vmod::json::dump(status_json(), 0));
    if (verb == "version") return answer(true, VMOD_VERSION);
    if (g_stop.load()) return answer(false, "the mod is shutting down");
    if (verb == "test-hold") {
        if (rest != "on" && rest != "off") return answer(false, "test-hold on|off");
        g_test_hold = rest == "on";
        return answer(true, "ok");
    }
    if (verb == "buy") return g_shop.request_buy(rest, &error) ? answer(true, "queued") : answer(false, error);
    if (verb == "deliver") return g_shop.request_deliver(rest, &error) ? answer(true, "queued") : answer(false, error);
    if (verb == "money") {
        g_shop.request_money();
        return answer(true, "queued");
    }
    if (verb == "nav") {
        vmod::Nav nav = vmod::Nav::None;
        if (rest == "toggle") nav = vmod::Nav::Toggle;
        else if (rest == "up") nav = vmod::Nav::Up;
        else if (rest == "down") nav = vmod::Nav::Down;
        else if (rest == "left") nav = vmod::Nav::Left;
        else if (rest == "right") nav = vmod::Nav::Right;
        else if (rest == "select") nav = vmod::Nav::Select;
        else if (rest == "back") nav = vmod::Nav::Back;
        else return answer(false, "unknown key");
        std::lock_guard<std::mutex> lock(g_menu_mutex);
        g_menu.handle(nav);
        return answer(true, g_menu.open() ? "open" : "closed");
    }
    if (verb == "dismiss") {
        std::lock_guard<std::mutex> lock(g_menu_mutex);
        g_menu.dismiss();
        return answer(true, "ok");
    }
    if (verb == "view") {
        std::lock_guard<std::mutex> lock(g_menu_mutex);
        return answer(true, g_menu.dump());
    }
    if (verb == "snapshot") {
        vmod::PhoneView view;
        {
            std::lock_guard<std::mutex> lock(g_menu_mutex);
            view = g_menu.view();
        }
        bool ok = vmod::PhoneOverlay::render_to_file(view, g_theme, g_data, fs::path(vmod::widen(rest)));
        return answer(ok, ok ? "written" : "could not write the picture");
    }
    return answer(false, "unknown command");
}

BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID reserved) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_instance = instance;
        DisableThreadLibraryCalls(instance);
        // Where the mod's files are is asked now: a DLL that was loaded as a
        // copy is told through the environment, and only until LoadLibrary
        // returns (`vmod::mod_home`).
        g_home = vmod::mod_home(instance);
        g_stop_event = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        // Nothing may wait or load libraries under the loader's lock: the
        // work starts on a thread of its own once the lock is released.
        g_main_handle = CreateThread(nullptr, 0, main_thread, nullptr, 0, nullptr);
    } else if (reason == DLL_PROCESS_DETACH && reserved != nullptr) {
        // The game ends without `vmod_shutdown`: live.json must not stay
        // behind looking alive, nor preview-state.json. Nothing but DeleteFileW.
        live::remove_at_exit();
        preview::remove_at_exit();
        scan::remove_at_exit();
    } else if (reason == DLL_PROCESS_DETACH && reserved == nullptr) {
        // Unloaded while the process goes on. The threads were ended by
        // `vmod_shutdown` (they cannot be waited for here, under the loader's
        // lock); only what nobody uses any more is given back.
        if (g_stop_event && g_stopped.load()) CloseHandle(g_stop_event);
    }
    return TRUE;
}
