// A stand-in for the layer, for testing mods with no game.
//
//   vmod_host <mods folder> <title dll> <fresh|restart|locked|probe> [pictures]
//   vmod_host <mods folder> <title dll> probe [screen]
//   vmod_host <mods folder> <title dll> reload [cycles] [nokeys]
//   vmod_host <mods folder> <title dll> hot <new VodkaShop.dll>
//   vmod_host <mods folder> <title dll> serve <swapped|same>
//
// It does what the layer does, in its order: load every .dll and .asi of the
// mods folder with LoadLibraryW, then map the title with LoadLibraryExW, then
// run the title's frames on one thread. Meanwhile it drives VodkaShop through
// its Exec interface and checks what the fake title saw. With [pictures], a
// path and the start of a file name, the phone's screens are saved as
// <pictures>-<screen>.png. "fresh" buys things;
// "restart" is a second run over the same folder and checks they are still owned;
// "locked" runs the data that ships for a build in which nothing is found yet;
// "probe" talks to VodkaProbe alone and has it record; with "screen" it also
// shows a stand-in for the game's window (small, in a corner, for a few
// seconds) and checks that no window of a mod is visible before the layer
// would have taken the game's window for its picture.
//
// The last three are about a new build of a mod without a new game
// (docs/kb/hot-reload.md), and each ends by itself if something hangs:
// "reload" takes VodkaShop out of the running "game" and loads it again,
// [cycles] times (20), and looks each time for what it left behind: threads,
// windows, a keyboard hook, handles ("nokeys" leaves the keyboard hook out);
// "hot" has the probe do the same with its `load`, `unload` and `reload`,
// from a copy of <new VodkaShop.dll>;
// "serve" only keeps the game running until a file host.stop appears in the
// mods folder, for tools\reload.ps1 to be tried against, and then checks
// that the shop is a swapped-in copy (or, after a refused reload, the same).
#include <algorithm>
#include <atomic>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <filesystem>
#include <functional>
#include <iterator>
#include <string>
#include <vector>

#include <windows.h>

#include <psapi.h>
#include <tlhelp32.h>

#include "probe.h"
#include "vmod/json.h"
#include "vmod/util.h"

namespace fs = std::filesystem;
using vmod::json::Value;

// Marks this program as the test host: VodkaShop shows its own phone window
// (and its keys) only in a program that exports this, never in the game.
extern "C" {
__declspec(dllexport) int vmod_test_host = 1;
}

namespace {

int g_checks = 0;
int g_failed = 0;

void check(bool ok, const std::string& what) {
    ++g_checks;
    if (!ok) ++g_failed;
    std::printf("  [%s] %s\n", ok ? "ok" : "FAIL", what.c_str());
}

using ExecFn = int (*)(const char*, char*, unsigned);
ExecFn g_exec = nullptr;

std::string exec(const std::string& command, bool* ok = nullptr) {
    std::vector<char> out(16384);
    int result = g_exec(command.c_str(), out.data(), static_cast<unsigned>(out.size()));
    if (ok) *ok = result != 0;
    return out.data();
}

Value status() { return vmod::json::parse(exec("status")).value; }

bool wait_for(const std::function<bool()>& done, int timeout_ms) {
    for (int waited = 0; waited < timeout_ms; waited += 10) {
        if (done()) return true;
        Sleep(10);
    }
    return done();
}

/// Sends a buy or deliver, waits for its result and returns the status after.
Value act(const std::string& command, bool* queued) {
    const int64_t before = status()["result_seq"].as_int();
    bool ok = false;
    std::string answer = exec(command, &ok);
    if (queued) *queued = ok;
    if (!ok) {
        Value refused = Value::object();
        refused.set("refused", Value::string(answer));
        return refused;
    }
    wait_for([&] { return status()["result_seq"].as_int() > before; }, 8000);
    return status();
}

bool owns(const Value& st, const std::string& id) {
    for (const Value& v : st["owned"].a) {
        if (v.as_str() == id) return true;
    }
    return false;
}

template <class F>
F proc(HMODULE module, const char* name) {
    return reinterpret_cast<F>(reinterpret_cast<void*>(GetProcAddress(module, name)));
}

// ---- a window as the title makes one ------------------------------------------
//
// Framed, visible, and there before the layer makes its swap chain. It takes
// no focus and sits in a corner of the screen.

std::atomic<HWND> g_game_window{nullptr};

LRESULT CALLBACK game_window_proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == WM_DESTROY) {
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(hwnd, message, wparam, lparam);
}

DWORD WINAPI game_window_thread(void*) {
    WNDCLASSW cls{};
    cls.lpfnWndProc = game_window_proc;
    cls.hInstance = GetModuleHandleW(nullptr);
    cls.lpszClassName = L"HostTitleWindow";
    cls.hbrBackground = reinterpret_cast<HBRUSH>(COLOR_WINDOW + 1);
    RegisterClassW(&cls);
    RECT work{0, 0, 1280, 720};
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &work, 0);
    HWND hwnd = CreateWindowExW(WS_EX_NOACTIVATE, cls.lpszClassName, L"vmod_host: a stand-in for the game's window",
                                WS_OVERLAPPEDWINDOW, work.right - 680, work.bottom - 440, 660, 420, nullptr, nullptr,
                                cls.hInstance, nullptr);
    if (hwnd) ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    g_game_window.store(hwnd);
    MSG message{};
    while (hwnd && GetMessageW(&message, nullptr, 0, 0) > 0) {
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
    return 0;
}

struct Seen {
    HWND first = nullptr;     // what larp's `title_window` finds
    HWND of_a_mod = nullptr;  // a visible window of the SDK
};

BOOL CALLBACK see_window(HWND hwnd, LPARAM param) {
    auto* seen = reinterpret_cast<Seen*>(param);
    DWORD pid = 0;
    GetWindowThreadProcessId(hwnd, &pid);
    if (pid != GetCurrentProcessId() || !IsWindowVisible(hwnd)) return TRUE;
    if (!seen->first) seen->first = hwnd;
    wchar_t cls[64] = {};
    GetClassNameW(hwnd, cls, 64);
    if (!seen->of_a_mod && std::wcsncmp(cls, L"Vmod", 4) == 0) seen->of_a_mod = hwnd;
    return TRUE;
}

/// The visible top-level windows of this process, in the order the layer
/// meets them: from the front.
Seen see_windows() {
    Seen seen;
    EnumWindows(see_window, reinterpret_cast<LPARAM>(&seen));
    return seen;
}

// ---- a mod that leaves while the game runs --------------------------------------
//
// After a mod's vmod_shutdown nothing of it may be left in the process that
// Windows would still call once its DLL is unloaded. What can be counted from
// outside the mod is counted here.

/// A scenario that hangs must fail, not keep whoever runs the tests waiting.
/// The thread uses nothing a stuck thread could hold (no C runtime output).
void end_after(DWORD seconds) {
    static DWORD limit_ms = 0;
    limit_ms = seconds * 1000;
    HANDLE thread = CreateThread(
        nullptr, 0,
        [](void*) -> DWORD {
            Sleep(limit_ms);
            const char text[] = "\n  [FAIL] the scenario did not finish in time: something hangs\n";
            DWORD written = 0;
            WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), text, sizeof text - 1, &written, nullptr);
            TerminateProcess(GetCurrentProcess(), 3);
            return 0;
        },
        nullptr, 0, nullptr);
    if (thread) CloseHandle(thread);
}

struct Image {
    uintptr_t base = 0;
    size_t size = 0;
};

Image image_of(HMODULE module) {
    Image image;
    MODULEINFO info{};
    if (module && GetModuleInformation(GetCurrentProcess(), module, &info, sizeof info)) {
        image.base = reinterpret_cast<uintptr_t>(info.lpBaseOfDll);
        image.size = info.SizeOfImage;
    }
    return image;
}

struct Threads {
    size_t all = 0;       // running threads of this process
    size_t of_image = 0;  // of them, those that were started at an address inside the image
};

/// Windows keeps the address every thread was started at: a thread of a mod
/// began in the mod's DLL.
Threads count_threads(const Image& image) {
    using Query = LONG(NTAPI*)(HANDLE, int, void*, ULONG, ULONG*);
    const auto query = reinterpret_cast<Query>(
        reinterpret_cast<void*>(GetProcAddress(GetModuleHandleW(L"ntdll.dll"), "NtQueryInformationThread")));
    Threads threads;
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
    if (snap == INVALID_HANDLE_VALUE) return threads;
    THREADENTRY32 te{};
    te.dwSize = sizeof te;
    if (Thread32First(snap, &te)) {
        do {
            if (te.th32OwnerProcessID != GetCurrentProcessId()) continue;
            HANDLE thread = OpenThread(THREAD_QUERY_INFORMATION | SYNCHRONIZE, FALSE, te.th32ThreadID);
            if (!thread) continue;
            if (WaitForSingleObject(thread, 0) == WAIT_TIMEOUT) {
                ++threads.all;
                uintptr_t start = 0;
                if (query &&
                    query(thread, 9 /* ThreadQuerySetWin32StartAddress */, &start, sizeof start, nullptr) >= 0 &&
                    start >= image.base && start - image.base < image.size) {
                    ++threads.of_image;
                }
            }
            CloseHandle(thread);
        } while (Thread32Next(snap, &te));
    }
    CloseHandle(snap);
    return threads;
}

struct WindowCount {
    HINSTANCE instance;
    int count;
};

BOOL CALLBACK count_window(HWND hwnd, LPARAM param) {
    auto* found = reinterpret_cast<WindowCount*>(param);
    DWORD pid = 0;
    GetWindowThreadProcessId(hwnd, &pid);
    if (pid == GetCurrentProcessId() &&
        reinterpret_cast<HINSTANCE>(GetWindowLongPtrW(hwnd, GWLP_HINSTANCE)) == found->instance) {
        ++found->count;
    }
    return TRUE;
}

/// The top-level windows, shown or not, that the module made.
int windows_of(HMODULE module) {
    WindowCount found{module, 0};
    EnumWindows(count_window, reinterpret_cast<LPARAM>(&found));
    return found.count;
}

/// The SDK's window classes the module still has registered. One that
/// outlived its DLL would hand its window procedure, code that is gone, to
/// the next build that is mapped at the same address.
int classes_of(HMODULE module) {
    int count = 0;
    for (const wchar_t* name : {L"VmodPhoneWindow", L"VmodPhoneDim", L"VmodPromptWindow"}) {
        WNDCLASSEXW cls{};
        cls.cbSize = sizeof cls;
        if (GetClassInfoExW(module, name, &cls)) ++count;
    }
    return count;
}

/// What a leak would show in.
struct Usage {
    DWORD handles = 0;
    DWORD gdi = 0;
    DWORD user = 0;
    size_t threads = 0;
    size_t private_kb = 0;
};

Usage usage_now() {
    Usage usage;
    GetProcessHandleCount(GetCurrentProcess(), &usage.handles);
    usage.gdi = GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS);
    usage.user = GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS);
    usage.threads = count_threads(Image{}).all;
    PROCESS_MEMORY_COUNTERS_EX memory{};
    memory.cb = sizeof memory;
    if (GetProcessMemoryInfo(GetCurrentProcess(), reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&memory), sizeof memory)) {
        usage.private_kb = memory.PrivateUsage / 1024;
    }
    return usage;
}

/// The module that is the shop right now: the layer's VodkaShop.dll, or the
/// copy of a new build that the probe mapped in its place.
HMODULE find_shop() {
    static HMODULE modules[2048];
    DWORD bytes = 0;
    if (!EnumProcessModules(GetCurrentProcess(), modules, sizeof modules, &bytes)) return nullptr;
    const size_t count = std::min<size_t>(bytes / sizeof(HMODULE), std::size(modules));
    for (size_t k = 0; k < count; ++k) {
        if (GetProcAddress(modules[k], "VodkaShop_Exec")) return modules[k];
    }
    return nullptr;
}

/// Asks the probe the way tools\probe.ps1 and tools\reload.ps1 do: commands go
/// in through a file in its folder, the answer comes back in another.
std::string ask_probe(const fs::path& dir, const std::string& commands, int timeout_ms = 20000) {
    static int asked = 0;
    const std::string id = "#host" + std::to_string(++asked);
    vmod::write_file_atomic(dir / "cmd.txt", id + "\n" + commands + "\n");
    std::string answer;
    wait_for(
        [&] {
            auto text = vmod::read_file(dir / "out.txt");
            if (!text || text->rfind(id, 0) != 0) return false;
            answer = *text;
            return true;
        },
        timeout_ms);
    return answer;
}

bool has(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

/// The text after `label` up to the end of its line, in a probe's answer.
std::string line_after(const std::string& text, const std::string& label) {
    const size_t at = text.find(label);
    if (at == std::string::npos) return {};
    const size_t from = at + label.size();
    size_t end = text.find('\n', from);
    if (end == std::string::npos) end = text.size();
    std::string out = text.substr(from, end - from);
    while (!out.empty() && (out.back() == '\r' || out.back() == ' ')) out.pop_back();
    return out;
}

}  // namespace

int wmain(int argc, wchar_t** argv) {
    if (argc < 4) {
        std::printf("usage: vmod_host <mods folder> <title dll> <fresh|restart|locked|probe|reload|hot|serve> [...]\n");
        return 2;
    }
    const fs::path mods_dir = argv[1];
    const fs::path title_path = argv[2];
    const std::wstring scenario = argv[3];
    // The scenarios that swap a mod take other arguments than pictures.
    const bool swaps = scenario == L"reload" || scenario == L"hot" || scenario == L"serve";
    const std::wstring pictures = argc > 4 && !swaps ? argv[4] : L"";
    if (swaps) {
        // What was checked before a hang must be in the output when the
        // process is ended from outside.
        std::setvbuf(stdout, nullptr, _IONBF, 0);
        end_after(scenario == L"serve" ? 300 : 240);
    }
    // The phone's screen as a picture, when pictures were asked for.
    auto snap = [&](const wchar_t* screen) {
        if (pictures.empty()) return;
        const fs::path file = pictures + L"-" + screen + L".png";
        bool drawn = false;
        exec("snapshot " + vmod::narrow(file.wstring()), &drawn);
        check(drawn && fs::exists(file), "the phone draws to a picture: " + file.filename().string());
    };

    // 1. The mods, as the layer loads them: before the title is there.
    std::vector<fs::path> mods;
    for (const fs::directory_entry& entry : fs::directory_iterator(mods_dir)) {
        std::wstring ext = entry.path().extension().wstring();
        std::transform(ext.begin(), ext.end(), ext.begin(), ::towlower);
        if (entry.is_regular_file() && (ext == L".dll" || ext == L".asi")) mods.push_back(entry.path());
    }
    std::sort(mods.begin(), mods.end());
    HMODULE shop = nullptr;
    for (const fs::path& mod : mods) {
        HMODULE loaded = LoadLibraryW(mod.c_str());
        std::printf("Mod %s %s\n", mod.stem().string().c_str(), loaded ? "loaded" : "did not load");
        if (loaded && mod.stem() == L"VodkaShop") shop = loaded;
    }
    if (scenario == L"probe") {
        // The probe alone, the way tools\probe.ps1 talks to it: commands go
        // in through a file in its folder and the answer comes back in another.
        HMODULE probe_title = LoadLibraryExW(title_path.c_str(), nullptr, 0);
        check(probe_title != nullptr, "the fake title maps");
        if (!probe_title) return 1;
        auto set_money = proc<void (*)(int64_t)>(probe_title, "fake_set_money");
        const fs::path dir = mods_dir / "VodkaProbe";
        auto ask = [&](const std::string& commands) { return ask_probe(dir, commands); };

        // The game's window appears, and the layer has not made its swap
        // chain yet. It will make it in the first visible window of the
        // process that it finds, so that must be the game's, not a note of
        // the probe's (which has steps to announce and is topmost).
        const bool on_screen = pictures == L"screen";
        HANDLE window_thread = nullptr;
        if (on_screen) {
            window_thread = CreateThread(nullptr, 0, game_window_thread, nullptr, 0, nullptr);
            wait_for([] { return g_game_window.load() != nullptr; }, 5000);
            HWND game = g_game_window.load();
            check(game != nullptr, "a stand-in for the game's window is shown");
            Sleep(1500);  // several turns of the probe's loop and of the note's timer
            Seen seen = see_windows();
            check(seen.first == game, "while the game starts the layer finds the game's window first");
            check(seen.of_a_mod == nullptr, "and no window of a mod can be seen");
            // The layer has made its swap chain and switched the window.
            SetEnvironmentVariableW(L"VMOD_SETTLE_MS", L"0");
            const bool shown = wait_for([] { return see_windows().of_a_mod != nullptr; }, 4000);
            check(shown, "once the game's window is settled the probe's note shows");
        }
        set_money(987'654'321);
        std::string info = ask("info\nwnd");
        check(has(info, "build 00000000fa4e7173"), "the probe finds the title");
        check(has(info, "foreground:"), "and lists the windows");
        // Swapping mods changes the process: without lab.on none of it works.
        std::string swap = ask("loaded\nload nothing.dll\nunload VodkaProbe.dll\nreload nothing.dll");
        check(has(swap, "loaded: writing is off") && has(swap, "load: writing is off") &&
                  has(swap, "unload: writing is off") && has(swap, "reload: writing is off"),
              "without lab.on the probe loads and unloads nothing");
        std::string scan = ask("scan i64 987654321\nhits 5");
        check(has(scan, "t+0x"), "a scan finds the money in the title's data");
        set_money(987'654'000);
        std::string next = ask("next 987654000\nhits 5\nchain h0\nr i64 h0");
        check(has(next, "1 hit(s) left of"), "after the money changed one place is left");
        check(has(next, "no path is needed"), "which is in the title's own data");
        check(has(next, "= 987654000 "), "and reads as the new amount");

        // A recording, the way the key makes one (`mark` is the key as a
        // command): four steps with the money going back and forth. Then it
        // is read as it is read once the game is closed.
        const int64_t amounts[] = {111'000, 222'000, 111'000, 222'000};
        std::string marks;
        for (int64_t amount : amounts) {
            set_money(amount);
            marks += ask("mark");
        }
        fs::path recording;
        std::error_code ec;
        for (const fs::directory_entry& entry : fs::directory_iterator(dir / "rec", ec)) {
            if (entry.is_directory() && entry.path() > recording) recording = entry.path();
        }
        check(has(marks, "saved ") && !has(marks, "no snapshot"), "the recording key saves a snapshot each time");
        check(!recording.empty() && fs::exists(recording / "04.snap") && fs::exists(recording / "04.txt"),
              "four of them are in the recording's folder");
        if (on_screen) {
            check(!recording.empty() && fs::exists(recording / "01.png") && fs::exists(recording / "04.png"),
                  "each with a picture of the game's window");
            check(see_windows().of_a_mod != nullptr, "the note is still there after the pictures");
            if (HWND game = g_game_window.load()) PostMessageW(game, WM_CLOSE, 0, 0);
            if (window_thread) {
                WaitForSingleObject(window_thread, 3000);
                CloseHandle(window_thread);
            }
        }
        if (!recording.empty()) {
            probe::Probe offline;
            std::string error;
            const bool opened = offline.open_session(recording, error);
            check(opened, "the recording opens without the probe's DLL " + error);
            if (opened) {
                const std::string steps = offline.run("snaps");
                check(has(steps, "step two") && has(steps, "step four"),
                      "each snapshot carries the step it was taken at");
                const std::string flags = offline.run("flag 1,3 2,4 i64");
                check(has(flags, "111000 (0x") && has(flags, "-> 222000 (0x") && has(flags, "t+0x"),
                      "comparing the steps finds the money in the title's data");
                std::printf("%s\n", flags.c_str());
            }
        }
        std::printf("%s\n%d check(s), %d failed\n", next.c_str(), g_checks, g_failed);
        return g_failed == 0 ? 0 : 1;
    }
    check(shop != nullptr, "VodkaShop.dll loads with LoadLibraryW");
    if (!shop) return 1;
    g_exec = proc<ExecFn>(shop, "VodkaShop_Exec");
    check(g_exec != nullptr, "VodkaShop_Exec is exported");
    if (!g_exec) return 1;

    Sleep(400);
    check(!status()["title_found"].as_bool(), "before the title is mapped, the mod waits");
    bool early_ok = true;
    std::string early = exec("buy car.alpha", &early_ok);
    check(!early_ok, "buying is refused while there is no title (" + early + ")");

    // 2. The title.
    HMODULE title = LoadLibraryExW(title_path.c_str(), nullptr, 0);
    check(title != nullptr, "the fake title maps");
    if (!title) return 1;
    auto title_frame = proc<void (*)()>(title, "title_frame");
    auto fake_money = proc<int64_t (*)()>(title, "fake_money");
    auto fake_set_money = proc<void (*)(int64_t)>(title, "fake_set_money");
    auto fake_spawn_count = proc<int (*)()>(title, "fake_spawn_count");
    auto fake_last_model = proc<uint32_t (*)()>(title, "fake_last_model");
    auto fake_last_pos = proc<void (*)(float*)>(title, "fake_last_pos");
    auto fake_unlock_count = proc<int (*)()>(title, "fake_unlock_count");
    auto fake_last_unlock = proc<uint32_t (*)()>(title, "fake_last_unlock");
    auto fake_frames = proc<uint64_t (*)()>(title, "fake_frames");
    auto fake_frame2_ok = proc<int (*)()>(title, "fake_frame2_ok");
    auto fake_frame2_bad = proc<int (*)()>(title, "fake_frame2_bad");
    auto fake_wrong_thread = proc<int (*)()>(title, "fake_wrong_thread_calls");
    fake_set_money(1'000'000);

    // 3. Its frames, on its own thread.
    static std::atomic<bool> stop{false};
    static void (*frame)() = nullptr;
    frame = title_frame;
    HANDLE game = CreateThread(
        nullptr, 0,
        [](void*) -> DWORD {
            while (!stop) {
                frame();
                Sleep(2);
            }
            return 0;
        },
        nullptr, 0, nullptr);

    // What every scenario ends with.
    auto finish = [&]() -> int {
        // The hook stays in place: the title must go on drawing frames through it.
        const uint64_t frames_before = fake_frames();
        const int calls_before = fake_frame2_ok();
        wait_for([&] { return fake_frames() >= frames_before + 30; }, 5000);
        check(fake_frames() >= frames_before + 30,
              "the title's frames keep running through the hook: " + std::to_string(fake_frames()));
        check(fake_frame2_bad() == 0 && fake_frame2_ok() >= calls_before + 30,
              "and its other function sees its arguments unchanged");
        check(fake_wrong_thread() == 0, "every call into the title came from the title's thread");

        stop = true;
        WaitForSingleObject(game, 2000);
        std::printf("%d check(s), %d failed\n", g_checks, g_failed);
        return g_failed == 0 ? 0 : 1;
    };

    if (scenario == L"locked") {
        // The data a player gets while nothing of this build is found yet:
        // the menu must work, buying must be refused with the reason, and
        // the title must not be touched.
        check(wait_for([] { return status()["bindings_loaded"].as_bool(); }, 15000),
              "the build file that ships for this build is loaded");
        Sleep(300);
        Value st = status();
        check(st["title_found"].as_bool(), "the title is recognised: build " + st["build"].as_str());
        check(!st["tick_running"].as_bool(), "with no tick in the build file, nothing is hooked");
        check(!st["problems"].a.empty(),
              "the mod lists what is missing: " + std::to_string(st["problems"].a.size()) + " entr(ies)");
        for (const Value& p : st["problems"].a) std::printf("      %s\n", p.as_str().c_str());
        bool queued = true;
        std::string refused = exec("buy car.example_compact", &queued);
        check(!queued && !refused.empty(), "buying is refused, with the reason (" + refused + ")");
        exec("nav toggle");
        std::string home = exec("view");
        // The shipped data is English (the mod's default); Slovak is what the
        // other scenarios run in, with "language": "sk" in tests\data\shop.json.
        check(home.find("[home] Shops") == 0 && home.find("Mod status (!)") != std::string::npos,
              "the phone opens in English, and its status app is flagged");
        std::printf("%s", home.c_str());
        snap(L"home");
        exec("nav select");
        std::string goods = exec("view");
        check(goods.find("[web] ") == 0 && goods.find("Sample: compact") != std::string::npos,
              "the first shop shows its goods");
        snap(L"shop");
        exec("nav select");
        std::string item = exec("view");
        check(item.find("[web detail]") == 0 && item.find("  note: ") != std::string::npos,
              "an item's page says why it cannot be bought");
        std::printf("%s", item.c_str());
        snap(L"item");
        exec("nav select");
        std::string told = exec("view");
        check(told.find("\n! ") != std::string::npos && told.find("sheet:") == std::string::npos,
              "pressing its button does not start a purchase");
        exec("nav back");
        exec("nav back");
        exec("nav left");
        exec("nav select");
        exec("dismiss");
        std::string state = exec("view");
        check(state.find("[app] Mod status") == 0 && state.find("cmd.create_vehicle") != std::string::npos,
              "the status app lists what is missing");
        snap(L"status");
        exec("nav toggle");
        check(fake_money() == 1'000'000 && fake_spawn_count() == 0 && fake_unlock_count() == 0,
              "the title's state is untouched");
        // The editor's live preview (tools\test.ps1 puts a preview.json there):
        // answered with its seq; there is no world here to show it in.
        const fs::path data = mods_dir / L"VodkaShop";
        if (fs::exists(data / L"preview.json")) {
            const Value asked = vmod::json::parse(vmod::read_file(data / L"preview.json").value_or("")).value;
            Value answer;
            wait_for(
                [&] {
                    answer = vmod::json::parse(vmod::read_file(data / L"preview-state.json").value_or("")).value;
                    return answer.is_object();
                },
                5000);
            check(answer.is_object() && answer["seq"].as_int(-1) == asked["seq"].as_int(-2) &&
                      answer["in_world"].is_bool() && !answer["in_world"].as_bool(),
                  "the editor's preview.json is answered in preview-state.json: seq " +
                      std::to_string(answer["seq"].as_int(-1)) + ", in_world false (\"" + answer["note"].as_str() +
                      "\")");
        }
        // The editor's map scan (tools\test.ps1 puts a scan.json there): answered
        // with its seq; there is no world here, so nothing is scanned.
        if (fs::exists(data / L"scan.json")) {
            const Value asked = vmod::json::parse(vmod::read_file(data / L"scan.json").value_or("")).value;
            Value answer;
            wait_for(
                [&] {
                    answer = vmod::json::parse(vmod::read_file(data / L"scan-state.json").value_or("")).value;
                    return answer.is_object();
                },
                5000);
            check(answer.is_object() && answer["seq"].as_int(-1) == asked["seq"].as_int(-2) &&
                      answer["in_world"].is_bool() && !answer["in_world"].as_bool() &&
                      !answer["active"].as_bool(true) && !answer["player_moved"].as_bool(true) &&
                      answer["tiles_done"].as_int(-1) == 0,
                  "the editor's scan.json is answered in scan-state.json: seq " +
                      std::to_string(answer["seq"].as_int(-1)) + ", in_world false, nothing scanned (\"" +
                      answer["note"].as_str() + "\")");
        }
        return finish();
    }

    check(wait_for([] { return status()["tick_running"].as_bool(); }, 15000),
          "the mod's tick runs on the title's thread");
    Value st = status();
    check(st["build"].as_str() == "00000000fa4e7173",
          "the build is read from the module's name: " + st["build"].as_str());
    check(st["bindings_loaded"].as_bool(), "the build file is loaded");
    check(st["problems"].a.empty(), "every address in the build file resolves");
    for (const Value& p : st["problems"].a) std::printf("      problem: %s\n", p.as_str().c_str());

    exec("money");
    check(wait_for([] { return status()["money_known"].as_bool(); }, 3000) && status()["money"].as_int() == 1'000'000,
          "the mod reads the money through the pointer chain: 1,000,000");

    // ---- a new build of the mod without a new game ---------------------------------

    auto bind_shop = [&](HMODULE module) {
        shop = module;
        g_exec = module ? proc<ExecFn>(module, "VodkaShop_Exec") : nullptr;
    };
    // The title's thread is neither stuck in code that went away nor dead of it.
    auto frames_go_on = [&](uint64_t more) {
        const uint64_t before = fake_frames();
        return wait_for([&] { return fake_frames() >= before + more; }, 5000);
    };
    auto same_path = [](const fs::path& a, const fs::path& b) { return _wcsicmp(a.c_str(), b.c_str()) == 0; };

    if (scenario == L"reload") {
        const int cycles = argc > 4 ? std::max(1, _wtoi(argv[4])) : 20;
        const bool keys = !(argc > 5 && std::wstring(argv[5]) == L"nokeys");
        const fs::path shop_file = mods_dir / "VodkaShop.dll";
        bool bought = false;
        st = act("buy car.alpha", &bought);
        check(bought && st["last_ok"].as_bool() && owns(st, "car.alpha"),
              "something is bought before the mod is unloaded for the first time");

        // A cycle that goes well says one line; whatever fails says its own.
        const int failed_before = g_failed;
        int cycle = 0;
        auto expect = [&](bool ok, const std::string& what) {
            ++g_checks;
            if (ok) return;
            ++g_failed;
            std::printf("  [FAIL] cycle %d: %s\n", cycle, what.c_str());
        };
        Usage first_usage;
        Usage last_usage;
        DWORD slowest = 0;
        for (cycle = 1; cycle <= cycles; ++cycle) {
            const int failed_at_start = g_failed;
            // The worst moment to leave: the phone is open, a screen deep, and
            // the keyboard is held back from the game.
            exec("nav toggle");
            exec("dismiss");
            exec("nav select");
            expect(exec("view").find("[web] Autá") == 0, "the phone is open in a shop");
            if (keys) {
                exec("test-hold on");
                expect(wait_for([] { return status()["key_hook"].as_bool(); }, 3000),
                       "the keyboard hook is set while a screen holds the keys");
            }
            const Image image = image_of(shop);
            expect(count_threads(image).of_image >= 1 && windows_of(shop) >= 1 && classes_of(shop) >= 1,
                   "while it runs the mod has a thread, a window and a window class of its own");

            auto shutdown = proc<int (*)()>(shop, "vmod_shutdown");
            expect(shutdown != nullptr, "vmod_shutdown is exported");
            if (!shutdown) break;
            const ULONGLONG began = GetTickCount64();
            const int safe = shutdown();
            const DWORD took = static_cast<DWORD>(GetTickCount64() - began);
            slowest = std::max(slowest, took);
            expect(safe == 1, "vmod_shutdown says the DLL can be unloaded");
            expect(shutdown() == 1, "asking a second time changes nothing");
            const Value after = status();
            expect(after["stopped"].as_bool() && !after["key_hook"].as_bool(),
                   "the mod says it has stopped and its keyboard hook is off");
            bool taken = true;
            exec("nav toggle", &taken);
            expect(!taken, "a mod that has stopped takes no orders");
            expect(windows_of(shop) == 0 && classes_of(shop) == 0, "none of its windows or window classes is left");
            // A keyboard hook lives and dies with the thread that set it.
            expect(count_threads(image).of_image == 0, "none of its threads is left");
            if (safe != 1) break;  // after a 0 the DLL must stay

            const HMODULE old = shop;
            bind_shop(nullptr);
            int freed = 0;
            while (GetModuleHandleW(L"VodkaShop.dll") && freed < 8) {
                FreeLibrary(old);
                ++freed;
            }
            expect(GetModuleHandleW(L"VodkaShop.dll") == nullptr && freed == 1,
                   "one FreeLibrary, and the module is gone");
            expect(count_threads(image).of_image == 0 && windows_of(old) == 0,
                   "and nothing runs or shows where it was");
            expect(frames_go_on(20) && fake_frame2_bad() == 0, "the title's frames go on without the mod");

            const HMODULE again = LoadLibraryW(shop_file.c_str());
            expect(again != nullptr, "the mod loads again");
            if (!again) break;
            bind_shop(again);
            expect(g_exec != nullptr && wait_for([] { return status()["tick_running"].as_bool(); }, 15000),
                   "its tick runs on the title's thread again");
            if (!g_exec) break;
            st = status();
            expect(owns(st, "car.alpha") && st["problems"].a.empty(), "what was bought before is still owned");
            // And it does its work, through the hook that was put in anew.
            bool queued = false;
            if (cycle == 1) {
                st = act("buy prop.garage", &queued);
                expect(queued && st["last_ok"].as_bool() && fake_unlock_count() == 1 && fake_money() == 825'000,
                       "a purchase goes through after the reload: " + st["last_message"].as_str());
            } else {
                const int spawned = fake_spawn_count();
                st = act("deliver car.alpha", &queued);
                expect(
                    queued && st["last_ok"].as_bool() && fake_spawn_count() == spawned + 1 && owns(st, "prop.garage"),
                    "an owned car is delivered after the reload");
            }
            if (cycle == std::min(3, cycles)) first_usage = usage_now();
            if (cycle == cycles) last_usage = usage_now();
            std::printf("  cycle %2d: %s (shutdown took %lu ms)\n", cycle,
                        g_failed == failed_at_start ? "ok" : "FAILED", took);
        }
        check(g_failed == failed_before,
              std::to_string(cycles) +
                  " time(s) stopped, unloaded and loaded again, each time checked for what was left");
        check(slowest < 5000, "the slowest shutdown took " + std::to_string(slowest) + " ms");
        // Nothing may pile up from one reload to the next. Counted from the
        // third cycle on, when everything that is made once has been made.
        if (!g_exec) {
            // The mod is not there to be asked anything more.
            stop = true;
            WaitForSingleObject(game, 2000);
            std::printf("%d check(s), %d failed\n", g_checks, g_failed);
            return 1;
        }
        std::printf(
            "  cycle %d -> %d: handles %lu -> %lu, GDI %lu -> %lu, USER %lu -> %lu, threads %lu -> %lu, "
            "private memory %lu -> %lu KB\n",
            std::min(3, cycles), cycles, first_usage.handles, last_usage.handles, first_usage.gdi, last_usage.gdi,
            first_usage.user, last_usage.user, static_cast<unsigned long>(first_usage.threads),
            static_cast<unsigned long>(last_usage.threads), static_cast<unsigned long>(first_usage.private_kb),
            static_cast<unsigned long>(last_usage.private_kb));
        const int span = std::max(1, cycles - std::min(3, cycles));
        check(last_usage.handles <= first_usage.handles + 8 && last_usage.gdi <= first_usage.gdi + 4 &&
                  last_usage.user <= first_usage.user + 4,
              "no handles, GDI objects or windows pile up");
        check(last_usage.threads <= first_usage.threads + 2, "no threads pile up");
        check(last_usage.private_kb <= first_usage.private_kb + static_cast<size_t>(span) * 256,
              "memory grows by less than 256 KB a reload");
        // The copies of earlier games must not be pushed out by reloads.
        size_t backups = 0;
        std::error_code ec;
        for (const fs::directory_entry& entry : fs::directory_iterator(mods_dir / "VodkaShop" / "backups", ec)) {
            if (entry.is_directory()) ++backups;
        }
        check(backups == 1, "the saves were copied aside once, when the game started, not at every reload");

        exec("nav toggle");
        exec("dismiss");
        std::string home = exec("view");
        check(home.find("[home] Obchody") == 0 && home.find("Moje veci (") != std::string::npos,
              "after the last reload the phone opens on its home screen");
        exec("nav toggle");
        return finish();
    }

    if (scenario == L"hot") {
        if (argc < 5) {
            std::printf("usage: vmod_host <mods folder> <title dll> hot <new VodkaShop.dll>\n");
            return 2;
        }
        const fs::path fresh_build = fs::absolute(argv[4]);
        const fs::path probe_dir = mods_dir / "VodkaProbe";
        const fs::path folder = fs::absolute(mods_dir / "VodkaShop");
        auto ask = [&](const std::string& commands) { return ask_probe(probe_dir, commands, 60000); };
        auto quoted = [](const fs::path& path) { return "\"" + vmod::narrow(path.wstring()) + "\""; };
        bool queued = false;
        st = act("buy car.alpha", &queued);
        check(queued && st["last_ok"].as_bool() && owns(st, "car.alpha"),
              "something is bought before the mod is swapped");

        std::string listed = ask("loaded");
        check(has(listed, "VodkaShop.dll") && has(listed, "loaded when the game started"),
              "the probe lists the mod the layer loaded as one it can unload");
        std::printf("%s", listed.c_str());

        // What must not work.
        std::string odd =
            ask("unload nosuch.dll\nunload kernel32.dll\nunload VodkaProbe.dll\nunload ..\\VodkaShop.dll\n"
                "load nosuch.dll\nload " +
                quoted(fresh_build));
        check(has(odd, "nosuch.dll is not loaded"), "a mod that is not there cannot be unloaded");
        check(has(odd, "kernel32.dll does not export vmod_shutdown"),
              "a DLL that cannot be asked to stop stays loaded");
        check(has(odd, "VodkaProbe.dll is the game, its title or the probe itself"),
              "the probe does not unload itself");
        check(has(odd, "unload NAME: the mod's file name"), "a path is not a mod's name");
        check(has(odd, "load: no such file"), "a file that is not there is not loaded");
        check(has(odd, "a module called VodkaShop.dll is in the process already"),
              "the new build is not loaded beside the old one");
        check(GetModuleHandleW(L"VodkaShop.dll") == shop && status()["tick_running"].as_bool(),
              "and none of that touched the mod");

        // The mod the layer loaded goes.
        Image image = image_of(shop);
        bind_shop(nullptr);
        std::string gone = ask("unload VodkaShop.dll");
        check(has(gone, "unloaded VodkaShop.dll"), "the probe stops and unloads the mod the layer loaded");
        std::printf("%s", gone.c_str());
        check(GetModuleHandleW(L"VodkaShop.dll") == nullptr && find_shop() == nullptr &&
                  count_threads(image).of_image == 0,
              "its module and its threads are gone");
        check(frames_go_on(20) && fake_frame2_bad() == 0, "the title's frames go on without it");

        // The new build comes in, from a copy.
        std::string loaded = ask("load " + quoted(fresh_build) + " " + quoted(folder));
        check(has(loaded, "loaded VodkaShop.dll at 0x"), "the probe loads the new build");
        std::printf("%s", loaded.c_str());
        fs::path copy = vmod::widen(line_after(loaded, "the copy: "));
        check(!copy.empty() && fs::exists(copy) && has(vmod::narrow(copy.filename().wstring()), ".hot-") &&
                  same_path(copy.parent_path(), fs::absolute(probe_dir / "hot")),
              "from a copy in the probe's own folder");
        bind_shop(find_shop());
        check(shop != nullptr && g_exec != nullptr && same_path(vmod::module_path(shop), copy),
              "the copy is what is mapped");
        if (!g_exec) {
            stop = true;
            WaitForSingleObject(game, 2000);
            return 1;
        }
        HANDLE writable = CreateFileW(fresh_build.c_str(), GENERIC_WRITE, 0, nullptr, OPEN_EXISTING, 0, nullptr);
        check(writable != INVALID_HANDLE_VALUE, "the next build can be written over the original while the copy runs");
        if (writable != INVALID_HANDLE_VALUE) CloseHandle(writable);
        check(wait_for([] { return status()["tick_running"].as_bool(); }, 15000), "the new build's tick runs");
        st = status();
        check(same_path(vmod::widen(st["data"].as_str()), folder),
              "the copy uses the mod's own folder: " + st["data"].as_str());
        check(owns(st, "car.alpha") && st["problems"].a.empty(), "what was bought before the swap is still owned");
        const std::string log = vmod::read_file(folder / "VodkaShop.log").value_or("");
        check(has(log, "its folder was given by whoever loaded it"), "and writes its log there, under the mod's name");
        st = act("buy prop.garage", &queued);
        check(queued && st["last_ok"].as_bool() && fake_unlock_count() == 1,
              "a purchase goes through in the new build");
        std::string twice = ask("load " + quoted(fresh_build));
        check(has(twice, "VodkaShop.dll is loaded already"), "a mod is not loaded twice");

        // And again, the way tools\reload.ps1 asks: one command, the folder kept.
        for (int n = 1; n <= 3; ++n) {
            const fs::path old_copy = copy;
            bind_shop(nullptr);
            std::string again = ask("reload " + quoted(fresh_build));
            const bool swapped = has(again, "unloaded VodkaShop.dll") && has(again, "loaded VodkaShop.dll at 0x");
            copy = vmod::widen(line_after(again, "the copy: "));
            bind_shop(find_shop());
            check(
                swapped && g_exec != nullptr && same_path(vmod::module_path(shop), copy) && !same_path(copy, old_copy),
                "reload " + std::to_string(n) + ": the mod is swapped for a fresh copy");
            if (!swapped) std::printf("%s", again.c_str());
            if (!g_exec) {
                stop = true;
                WaitForSingleObject(game, 2000);
                return 1;
            }
            // (The old copy's threads cannot be counted here: the new one is
            // often mapped where the old one was. The probe counts them
            // before it lets go of a DLL, and "reload" above counts them too.)
            check(!fs::exists(old_copy), "the old copy is deleted");
            check(same_path(vmod::widen(line_after(again, "its folder: ")), folder), "it keeps the folder it had");
            check(wait_for([] { return status()["tick_running"].as_bool(); }, 15000), "its tick runs");
            const int spawned = fake_spawn_count();
            st = act("deliver car.alpha", &queued);
            check(queued && st["last_ok"].as_bool() && fake_spawn_count() == spawned + 1 && owns(st, "prop.garage"),
                  "and it delivers what is owned");
        }
        listed = ask("loaded");
        check(has(listed, "brought in by `load`") && !has(listed, "loaded when the game started"),
              "the probe lists the mod as one it brought in");
        std::printf("%s", listed.c_str());
        return finish();
    }

    if (scenario == L"serve") {
        const std::wstring expected = argc > 4 ? argv[4] : L"swapped";
        bool queued = false;
        st = act("buy car.alpha", &queued);
        check(queued && st["last_ok"].as_bool() && owns(st, "car.alpha"),
              "something is bought before anyone swaps the mod");
        // From here somebody else (tools\reload.ps1, through the probe) may
        // swap the mod at any moment: nothing of it is held or called.
        const HMODULE first = shop;
        bind_shop(nullptr);
        const fs::path stop_file = mods_dir / "host.stop";
        vmod::write_file_atomic(mods_dir / "host.ready", "the game runs\n");
        std::printf("  the game runs until %s appears\n", stop_file.string().c_str());
        std::error_code ec;
        while (!fs::exists(stop_file, ec)) Sleep(100);

        bind_shop(find_shop());
        check(shop != nullptr && g_exec != nullptr, "a shop is loaded when the game is told to stop");
        if (!g_exec) {
            stop = true;
            WaitForSingleObject(game, 2000);
            return 1;
        }
        const fs::path file = vmod::module_path(shop);
        const bool is_copy = has(vmod::narrow(file.filename().wstring()), ".hot-");
        if (expected == L"swapped") {
            check(is_copy && GetModuleHandleW(L"VodkaShop.dll") == nullptr,
                  "the shop is a copy of the new build, the layer's own is gone: " + file.filename().string());
        } else {
            check(!is_copy && shop == first, "the shop is still the one the layer loaded");
        }
        check(wait_for([] { return status()["tick_running"].as_bool(); }, 15000), "its tick runs");
        st = status();
        check(owns(st, "car.alpha"), "what was bought is still owned");
        check(same_path(vmod::widen(st["data"].as_str()), fs::absolute(mods_dir / "VodkaShop")),
              "its folder is the mod's folder in the mods folder");
        const int spawned = fake_spawn_count();
        st = act("deliver car.alpha", &queued);
        check(queued && st["last_ok"].as_bool() && fake_spawn_count() == spawned + 1, "and it delivers what is owned");
        return finish();
    }

    bool queued = false;
    if (scenario == L"fresh") {
        check(st["owned"].a.empty(), "nothing is owned at the start");

        st = act("buy car.alpha", &queued);
        check(queued && st["last_ok"].as_bool(), "buy car.alpha: " + st["last_message"].as_str());
        check(fake_money() == 975'000, "the game's money went down by the price: " + std::to_string(fake_money()));
        check(fake_spawn_count() == 1, "the game created one vehicle");
        check(fake_last_model() == vmod::joaat("alpha_model"), "with the model the catalog names");
        float pos[4] = {};
        fake_last_pos(pos);
        check(pos[0] == 104.0f && pos[1] == 200.0f && pos[2] == 30.0f && pos[3] == 90.0f,
              "at the player's position plus the offset, floats intact");
        check(owns(st, "car.alpha"), "the purchase is recorded");
        check(st["money"].as_int() == 975'000, "the menu's money follows");

        st = act("buy car.alpha", &queued);
        check(!queued, "an owned item cannot be bought twice (" + st["refused"].as_str() + ")");

        st = act("buy prop.garage", &queued);
        check(queued && st["last_ok"].as_bool(), "buy prop.garage: " + st["last_message"].as_str());
        check(fake_unlock_count() == 1 && fake_last_unlock() == vmod::joaat("garage_a"),
              "the game unlocked that property");
        check(fake_money() == 825'000, "money after the property: " + std::to_string(fake_money()));

        st = act("buy car.yacht", &queued);
        check(queued && !st["last_ok"].as_bool(), "too expensive is refused: " + st["last_message"].as_str());
        check(fake_money() == 825'000 && fake_spawn_count() == 1 && !owns(st, "car.yacht"),
              "and costs nothing, creates nothing, records nothing");

        st = act("buy car.ghost", &queued);
        check(queued && !st["last_ok"].as_bool(), "a model that never loads fails: " + st["last_message"].as_str());
        check(fake_money() == 825'000 && !owns(st, "car.ghost"), "and the money stays");

        st = act("buy car.dupe", &queued);
        check(!queued, "an item the catalog could not read is not for sale (" + st["refused"].as_str() + ")");

        st = act("deliver car.alpha", &queued);
        check(queued && st["last_ok"].as_bool() && fake_spawn_count() == 2 && fake_money() == 825'000,
              "an owned car is called again for free");

        // The same through the phone's own screens: the shop, the item, "yes".
        const int64_t before = status()["result_seq"].as_int();
        exec("nav toggle");
        exec("dismiss");
        exec("nav right");
        exec("nav select");
        exec("nav down");
        exec("nav select");
        std::string item = exec("view");
        check(item.find("[app detail] Nehnuteľnosti") == 0 && item.find("Prsteň") != std::string::npos,
              "the phone shows an item's page");
        exec("nav select");
        std::string sheet = exec("view");
        check(sheet.find("sheet: Prsteň | Kúpiť za $700? Na účte máš $825,000.") != std::string::npos,
              "buying on the phone asks first");
        snap(L"sheet");
        exec("nav up");
        exec("nav select");
        wait_for([&] { return status()["result_seq"].as_int() > before; }, 8000);
        st = status();
        check(st["last_ok"].as_bool() && owns(st, "gem.ring") && fake_money() == 824'300 && fake_unlock_count() == 2,
              "a purchase made on the phone goes through: " + st["last_message"].as_str());
        snap(L"bought");
        exec("nav toggle");
    } else {
        check(owns(st, "car.alpha") && owns(st, "prop.garage"), "what was bought before the restart is still owned");
        check(!owns(st, "car.yacht") && !owns(st, "car.ghost"), "and nothing that failed");
        st = act("buy car.alpha", &queued);
        check(!queued, "it still cannot be bought twice");
        st = act("deliver car.alpha", &queued);
        check(queued && st["last_ok"].as_bool() && fake_spawn_count() == 1 && fake_money() == 1'000'000,
              "the owned car is delivered again after the restart, for free");
        st = act("deliver prop.garage", &queued);
        check(queued && st["last_ok"].as_bool() && fake_unlock_count() == 1, "the owned property unlocks again");
    }

    // The phone, through the same interface the keys use.
    exec("nav toggle");
    exec("dismiss");
    std::string home = exec("view");
    check(home.find("[home] Obchody") == 0 && home.find("> Autá") != std::string::npos &&
              home.find("Moje veci (") != std::string::npos,
          "the phone opens on its home screen, with the shops as apps");
    std::printf("%s", home.c_str());
    snap(L"home");
    exec("nav select");
    std::string cars = exec("view");
    check(cars.find("[web] Autá | www.auta.test") == 0 && cars.find("> Alpha  [vlastníš]") != std::string::npos,
          "the car shop opens as a web page and marks the owned car");
    std::printf("%s", cars.c_str());
    snap(L"shop");
    exec("nav right");
    check(exec("view").find("tabs: Bežné [Drahé]") != std::string::npos, "left and right change the shop's tab");
    exec("nav left");
    exec("nav select");
    std::string item = exec("view");
    check(item.find("[web detail] Autá | www.auta.test/alpha") == 0 && item.find("> (Privolať)") != std::string::npos,
          "an owned car's page offers to call it");
    snap(L"item");
    exec("nav back");
    exec("nav back");
    exec("nav left");
    exec("nav left");
    exec("nav select");
    std::string mine = exec("view");
    check(mine.find("[app] Moje veci") == 0 && mine.find("Alpha") != std::string::npos &&
              mine.find("Garáž A") != std::string::npos,
          "\"My items\" lists what was bought");
    snap(L"owned");
    exec("nav back");
    exec("nav back");
    check(exec("nav up") == "closed", "back on the home screen puts the phone away");

    return finish();
}
