// Plays a made-up game (fake_car.cpp) with VodkaBrakes.dll loaded the way the
// layer loads it, in real time, and measures whether the car stops sooner.
//
//   brakes_host <mods folder> <folder of the fake game>
//
// Opens no window and presses no key: the pedal goes through the mod's test
// export.
#include <cmath>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <string>

#include <windows.h>

#include "vmod/util.h"

namespace fs = std::filesystem;

namespace {

int g_checks = 0, g_failed = 0;
void check(bool ok, const char* what) {
    ++g_checks;
    if (!ok) ++g_failed;
    std::printf("  [%s] %s\n", ok ? "ok" : "FAIL", what);
}

double now() {
    LARGE_INTEGER c, r;
    QueryPerformanceCounter(&c);
    QueryPerformanceFrequency(&r);
    return static_cast<double>(c.QuadPart) / static_cast<double>(r.QuadPart);
}

void (*car_frame)(double, double);
void (*car_set)(double, double, bool, double);
void (*car_get)(double*);
int (*car_writes)();
int (*car_wrong)();
void (*timer_bytes)(unsigned char*);
void (*test_pedal)(float);

double g_last = 0;
void frame(double pedal) {
    Sleep(10);
    const double t = now();
    car_frame(g_last > 0 && t - g_last < 0.2 ? t - g_last : 0.016, pedal);
    g_last = t;
}
void drive(double seconds, double pedal = 0) {
    for (const double end = now() + seconds; now() < end;) frame(pedal);
}
double speed() {
    double c[4];
    car_get(c);
    return std::hypot(c[2], c[3]);
}
/// Metres from 30 m/s to 5 m/s.
double stop(double lies = 1) {
    car_set(24, 18, true, lies);
    double a[4], b[4];
    drive(0.3);
    car_set(24, 18, true, lies);
    car_get(a);
    test_pedal(1);
    const double end = now() + 20;
    while (speed() > 5 && now() < end) frame(1);
    test_pedal(0);
    car_get(b);
    drive(0.2);
    return std::hypot(b[0] - a[0], b[1] - a[1]);
}
std::string log_of(const fs::path& mods) { return vmod::read_file(mods / "VodkaBrakes" / "VodkaBrakes.log").value_or(""); }
bool says(const fs::path& mods, const char* text) {
    for (int k = 0; k < 40; ++k, drive(0.05)) {
        if (log_of(mods).find(text) != std::string::npos) return true;
    }
    return false;
}
unsigned long long g_lookup = 0;
bool g_free = false;
void settings(const fs::path& mods, const char* kit) {
    vmod::write_file_atomic(mods / "VodkaBrakes" / "settings.json",
                            std::string("{ \"kit\": \"") + kit + "\", \"start_after_s\": 0, \"watch_menus\": true, \"buy_without_money\": " + (g_free ? "true" : "false") +
                                ", \"title\": { \"min_size_mb\": 0, \"text_lookup\": " + std::to_string(g_lookup) + " } }");
}

}  // namespace

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    const fs::path mods = argv[1];
    // The mod is the last to come: it must not look at code that is still being
    // put together, or before the settings say where the texts are.
    const HMODULE game = LoadLibraryW((fs::path(argv[2]) / "larp-image-00000000b4a4e500.dll").c_str());
    // Anything by that name will do: the mod asks only whether it is there.
    const HMODULE shop = LoadLibraryW((mods / "VodkaShop.dll").c_str());
    unsigned char* (*shop_lookup)() = nullptr;
    if (game) shop_lookup = reinterpret_cast<unsigned char* (*)()>(GetProcAddress(game, "shop_lookup"));
    if (shop_lookup) g_lookup = reinterpret_cast<unsigned long long>(shop_lookup());
    settings(mods, "stock");
    unsigned char texts_before[8];
    if (shop_lookup) std::memcpy(texts_before, shop_lookup(), sizeof texts_before);
    const HMODULE mod = LoadLibraryW((mods / "VodkaBrakes.dll").c_str());
    check(shop != nullptr, "a mod by the name of VodkaShop loads");
    check(mod && game && shop_lookup, "the mod and the made-up game load");
    if (!mod || !game || !shop_lookup) return 1;
    const auto get = [](HMODULE m, const char* name, auto& f) { f = reinterpret_cast<std::remove_reference_t<decltype(f)>>(GetProcAddress(m, name)); };
    get(game, "car_frame", car_frame);
    get(game, "car_set", car_set);
    get(game, "car_get", car_get);
    get(game, "car_writes", car_writes);
    get(game, "car_wrong_calls", car_wrong);
    get(game, "car_timer_bytes", timer_bytes);
    get(mod, "VodkaBrakes_TestPedal", test_pedal);
    int (*shutdown)() = nullptr;
    get(mod, "vmod_shutdown", shutdown);
    unsigned char before[8], after[8];
    timer_bytes(before);
    void (*shop_open)(int) = nullptr, (*shop_close)() = nullptr, (*shop_choose)(uint32_t) = nullptr, (*test_key)(int) = nullptr;
    int (*shop_performance)(int) = nullptr, (*shop_told)() = nullptr;
    const char *(*shop_row)(int) = nullptr, *(*shop_bottom)() = nullptr, *(*shop_text)(uint32_t) = nullptr;
    get(game, "shop_open", shop_open);
    get(game, "shop_close", shop_close);
    void (*shop_back)(uint32_t) = nullptr;
    get(game, "shop_back", shop_back);
    void (*shop_select)() = nullptr, (*shop_part)(uint32_t, uint32_t, bool) = nullptr;
    const char *(*shop_title)() = nullptr, *(*shop_page)() = nullptr;
    get(game, "shop_select", shop_select);
    get(game, "shop_part", shop_part);
    get(game, "shop_title", shop_title);
    get(game, "shop_page", shop_page);
    get(game, "shop_choose", shop_choose);
    get(game, "shop_performance", shop_performance);
    get(game, "shop_told", shop_told);
    get(game, "shop_row", shop_row);
    get(game, "shop_bottom", shop_bottom);
    get(game, "shop_text", shop_text);
    get(mod, "VodkaBrakes_TestKey", test_key);

    check(says(mods, "waiting for VodkaShop to get ready"), "it waits for VodkaShop");
    drive(1.5);
    timer_bytes(after);
    check(std::memcmp(before, after, sizeof before) == 0, "and touches nothing meanwhile");
    void (*shop_ready)() = nullptr;
    get(game, "car_shop_ready", shop_ready);
    shop_ready();
    drive(4);
    check(says(mods, "running inside GET_GAME_TIMER"), "the mod finds the game's commands by their ids");
    car_set(24, 18, true, 1);
    check(says(mods, "vehicle 0x01A1AE9AB2380F78: Stock Brakes"), "it sees the vehicle the player drives");
    // A velocity that is not the car's: nothing may be written with it.
    settings(mods, "carbon");
    check(says(mods, "settings read again: Carbon Ceramic Brakes"), "new settings count while the game runs");
    stop(0.5);
    check(car_writes() == 0, "nothing is changed while the velocity does not agree with the movement");
    for (int k = 0; k < 12 && log_of(mods).find("the brakes are on") == std::string::npos; ++k) {
        car_set(24, 18, true, 1);
        drive(0.5);
    }
    check(says(mods, "the brakes are on"), "the mod finds the velocity right and begins");
    drive(0.5);
    check(car_writes() == 0, "without braking the car is left alone");

    settings(mods, "stock");
    drive(2.2);
    const double stock = stop();
    check(car_writes() == 0, "the stock kit changes nothing");
    settings(mods, "carbon");
    drive(2.2);
    const double carbon = stop();
    std::printf("  30 to 5 m/s: stock %.1f m, carbon %.1f m\n", stock, carbon);
    check(std::fabs(stock - 88) < 6, "the made-up game brakes as it should by itself");
    check(carbon < 0.80 * stock && carbon > 0.5 * stock, "the carbon kit stops the car in a fifth less, or better");
    double c[4];
    car_set(24, 18, true, 1);
    test_pedal(1);
    drive(0.6, 1);
    car_get(c);
    test_pedal(0);
    check(std::fabs(c[2] / c[3] - 24.0 / 18.0) < 0.01, "the direction stays");
    check(says(mods, "braking: carbon:"), "each braking is in the log");

    void (*menu)() = nullptr;
    get(game, "car_menu", menu);
    menu();
    menu();
    check(says(mods, "menu: list +10 of 356E8A54 got item 2 (room 4)"), "a shop's menu is written down");
    check(says(mods, "says \"Exhaust\""), "with its texts");
    check(says(mods, "menu: field +C of 356E8A54 is now 7A7"), "a field that changed is written down");
    drive(1.5);
    std::string all;
    std::error_code ec;
    for (const auto& run : fs::directory_iterator(mods / "VodkaBrakes" / "menus", ec)) all += vmod::read_file(run.path() / "menu-001.txt").value_or("");
    check(all.find("\"Engine\"") != std::string::npos && all.find("\"Exhaust\"") != std::string::npos, "and the whole menu, from its object down");
    const std::string log = log_of(mods);
    const size_t once = log.find("got item 2");
    check(once != std::string::npos && log.find("got item 2", once + 1) == std::string::npos, "each item once");

    // ---- the auto shop
    const auto shows = [&](const char* text) {
        for (int k = 0; k < 40; ++k, drive(0.05)) {
            if (std::string(shop_bottom()).find(text) != std::string::npos) return true;
        }
        std::printf("       it says \"%s\"\n", shop_bottom());
        return false;
    };
    settings(mods, "stock");
    car_set(0, 0, true, 1);
    check(says(mods, "auto shop: ready"), "the mod is ready for the auto shop");
    check(std::string(shop_text(0x1234)) == "Lighthouse", "the other mod's texts are still there");
    shop_open(0);
    drive(0.5);
    check(shop_performance(0) == 4, "the shop's own script shows a row more");
    shop_choose(0);
    drive(0.3);
    check(std::string(shop_row(0)) == "Full Engine" && std::string(shop_row(2)) == "Boost" && std::string(shop_row(3)) == "Brakes",
          "the last one is called Brakes, the others are as they were");
    const int told = shop_told();
    drive(0.5);
    check(shop_told() == told, "and the interface is left in peace");
    const auto page_shows = [&](const char* text) {
        for (int k = 0; k < 40; ++k, drive(0.05)) {
            if (std::string(shop_page()).find(text) != std::string::npos) return true;
        }
        std::printf("       it shows \"%s\"\n", shop_page());
        return false;
    };
    shop_choose(3);
    check(shows("momentary speed boost"), "the row before it says what it always said");
    shop_choose(5);
    check(shows("Stop sooner and fade less.  Fitted: Stock Brakes"), "ours says what it is for, and what the vehicle has");
    drive(0.6);
    shop_select();
    check(page_shows("Stock Brakes | - | 1 / 5 | v Applied | The brakes the vehicle left"), "Select opens its page, with the brakes the vehicle has");
    check(std::string(shop_title()) == "Brakes", "and the page is called Brakes");
    test_key(VK_SPACE);
    drive(0.3);
    test_key(0);
    test_key(VK_RIGHT);
    check(page_shows("Street Sport Brakes | $2500 | 2 / 5 | Not enough cash in your wallet | Drilled steel"), "Right shows the first kit, with its price");
    test_key(VK_SPACE);
    drive(0.3);
    check(log_of(mods).find("has Street") == std::string::npos, "without money nothing is sold");
    g_free = true;
    settings(mods, "stock");
    check(page_shows("Street Sport Brakes | - | 2 / 5 | Free.  Space: install"), "the setting makes them free");
    test_key('D');
    check(page_shows("Race Brakes | - | 3 / 5 | Free"), "D shows the next kit too");
    test_key(VK_SPACE);
    check(page_shows("Race Brakes | - | 3 / 5 | v Applied"), "Select installs it, and the page says so");
    check(says(mods, "brakes fitted: Race Brakes"), "and the car brakes with it");
    const std::string bought = vmod::read_file(mods / "VodkaBrakes" / "garage.json").value_or("");
    check(bought.find("0x01A1AE9AB2380F78") != std::string::npos && bought.find("\"fitted\": \"race\"") != std::string::npos, "the purchase is written down");
    test_key(VK_LEFT);
    check(page_shows("Street Sport Brakes | - | 2 / 5"), "Left goes back");
    shop_back(5);
    check(shows("Fitted: Race Brakes"), "back in the list the row says what is fitted now");
    drive(0.5);
    shop_choose(0);
    drive(0.5);
    shop_select();
    drive(0.5);
    check(std::string(shop_title()) == "Full Engine" && std::string(shop_page()).find("Engine Upgrade Stage 4 | - | 5 / 5 | v Applied") == 0,
          "the page of the first part is as it always was");
    shop_back(0);
    drive(0.3);
    shop_choose(5);
    drive(0.6);
    shop_select();
    check(page_shows("Race Brakes | - | 3 / 5 | v Applied"), "our page opens again, with the kit the vehicle has");
    shop_part(0x43F97EB7, 4, false);
    drive(0.5);
    check(std::string(shop_page()).find("Engine Upgrade Stage 3 | $7200 | 4 / 5") == 0, "when the shop's own part is turned after all, the page says so");
    test_key(VK_SPACE);
    drive(0.3);
    test_key(0);
    check(vmod::read_file(mods / "VodkaBrakes" / "garage.json").value_or("") == bought, "and the keys are the shop's");
    shop_back(5);
    drive(0.3);
    shop_choose(3);
    check(shows("momentary speed boost"), "back on the row before it");
    shop_back(3);
    drive(0.3);
    check(shop_performance(0) == 4, "the page is drawn again, after a visit to the part before it");
    drive(0.3);
    check(std::string(shop_row(3)) == "Brakes", "with the row");
    shop_choose(5);
    check(shows("Fitted: Race Brakes"), "and its line");
    shop_close();
    drive(0.5);
    test_key(VK_SPACE);
    drive(0.3);
    check(vmod::read_file(mods / "VodkaBrakes" / "garage.json").value_or("") == bought, "after the shop no key is ours");
    test_key(0);
    for (int visit = 2; visit <= 3; ++visit) {
        shop_open(1);
        drive(0.5);
        check(shop_performance(1) == 4, "the shop opens once more, with every place marked as seen");
        shop_choose(0);
        drive(0.3);
        check(std::string(shop_row(0)) == "Full Engine" && std::string(shop_row(3)) == "Brakes", "and the row is called Brakes again");
        shop_choose(5);
        check(shows("Fitted: Race Brakes"), "and its line is there");
        drive(0.6);
        shop_select();
        check(page_shows("Race Brakes | - | 3 / 5 | v Applied") && std::string(shop_title()) == "Brakes", "and its page");
        shop_back(5);
        drive(0.3);
        shop_close();
        drive(0.3);
    }

    car_set(24, 18, false, 1);
    drive(0.6);
    const int writes = car_writes();
    test_pedal(1);
    drive(0.5, 1);
    check(car_writes() == writes, "on foot nothing is changed");
    check(car_wrong() == 0, "every command got the arguments it expects");

    int down = 0;
    const HANDLE t = CreateThread(nullptr, 0, [](void* f) -> DWORD { return static_cast<DWORD>(reinterpret_cast<int (*)()>(f)()); },
                                  reinterpret_cast<void*>(shutdown), 0, nullptr);
    while (WaitForSingleObject(t, 0) == WAIT_TIMEOUT) frame(0);
    GetExitCodeThread(t, reinterpret_cast<DWORD*>(&down));
    timer_bytes(after);
    check(down == 1 && std::memcmp(before, after, sizeof before) == 0 && std::memcmp(texts_before, shop_lookup(), sizeof texts_before) == 0,
          "the mod leaves and puts the game's code back");
    FreeLibrary(mod);
    drive(0.3);
    check(true, "and the game runs on without it");
    std::printf("%d check(s), %d failed\n", g_checks, g_failed);
    if (g_failed) std::printf("---- the mod's log\n%s\n", log_of(mods).c_str());
    return g_failed ? 1 : 0;
}
