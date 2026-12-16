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
void settings(const fs::path& mods, const char* kit) {
    vmod::write_file_atomic(mods / "VodkaBrakes" / "settings.json",
                            std::string("{ \"kit\": \"") + kit + "\", \"start_after_s\": 0, \"watch_menus\": true, \"title\": { \"min_size_mb\": 0 } }");
}

}  // namespace

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    const fs::path mods = argv[1];
    settings(mods, "stock");
    const HMODULE mod = LoadLibraryW((mods / "VodkaBrakes.dll").c_str());
    // Anything by that name will do: the mod asks only whether it is there.
    const HMODULE shop = LoadLibraryW((mods / "VodkaShop.dll").c_str());
    check(shop != nullptr, "a mod by the name of VodkaShop loads");
    const HMODULE game = LoadLibraryW((fs::path(argv[2]) / "larp-image-00000000b4a4e500.dll").c_str());
    check(mod && game, "the mod and the made-up game load");
    if (!mod || !game) return 1;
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
    check(down == 1 && std::memcmp(before, after, sizeof before) == 0, "the mod leaves and puts the game's code back");
    FreeLibrary(mod);
    drive(0.3);
    check(true, "and the game runs on without it");
    std::printf("%d check(s), %d failed\n", g_checks, g_failed);
    if (g_failed) std::printf("---- the mod's log\n%s\n", log_of(mods).c_str());
    return g_failed ? 1 : 0;
}
