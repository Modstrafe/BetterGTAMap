// HelloVodka: the smallest mod. Copy this folder to start a new one.
//
// It proves the three things every mod builds on:
//   1. the layer loads the DLL (a log line, written from a thread of our own);
//   2. the title's module can be found, and which build it is;
//   3. a byte pattern can be looked up in the title's code.
//
// The log is mods\HelloVodka\HelloVodka.log beside the DLL.
//
// It also shows the two things a mod needs so that a new build of it can be
// loaded while the game runs (docs/kb/hot-reload.md): it asks `vmod::mod_home`
// where its files are, and it exports `vmod_shutdown`.
#include <atomic>
#include <optional>

#include <windows.h>

#include "vmod/json.h"
#include "vmod/log.h"
#include "vmod/title.h"
#include "vmod/util.h"

namespace {

HINSTANCE g_instance = nullptr;
vmod::ModHome g_home;  // asked in DllMain: see `vmod::mod_home`

// Leaving: the one thread ends when `g_stop_event` is set, and its handle is
// kept so that `vmod_shutdown` can wait for it.
HANDLE g_stop_event = nullptr;
HANDLE g_thread = nullptr;
std::atomic<bool> g_stopped{false};

DWORD WINAPI main_thread(void*) {
    const std::filesystem::path& data = g_home.data;
    vmod::log::open(data / (g_home.name + L".log"));
    VLOG("HelloVodka %s loaded into %s", VMOD_VERSION, vmod::module_path(nullptr).filename().string().c_str());

    // Optional settings beside the log: mods\HelloVodka\hello.json.
    vmod::TitleQuery query;
    if (auto text = vmod::read_file(data / "hello.json")) {
        auto settings = vmod::json::parse(*text);
        if (settings.ok()) {
            query.min_size = static_cast<size_t>(settings.value["title"]["min_size_mb"].as_int(32)) << 20;
        } else {
            VWARN("hello.json: %s", settings.error.c_str());
        }
    }

    // Mods load before the title does: ask until its module is mapped. The
    // wait is on the event, so that it ends at once when the mod is to stop.
    std::optional<vmod::Title> title;
    for (int waited = 0; !(title = vmod::find_title(query)); waited += 250) {
        if (waited >= 10 * 60 * 1000) {
            VWARN("no title module after ten minutes: giving up");
            return 0;
        }
        if (WaitForSingleObject(g_stop_event, 250) != WAIT_TIMEOUT) return 0;
    }
    VLOG("title found: build %s, base 0x%llX, %.1f MB, %zu section(s)", title->build.c_str(),
         static_cast<unsigned long long>(title->base), static_cast<double>(title->size) / (1024.0 * 1024.0),
         title->sections.size());

    // A pattern lookup, timed: `push rsi / push rdi / push rbx / sub rsp, 20h`,
    // the way a function of this title begins (build 1.0.2.1 has one at
    // offset 0xb69900).
    if (auto pattern = vmod::parse_pattern("56 57 53 48 83 EC 20")) {
        const DWORD started = GetTickCount();
        auto hits = vmod::scan_title(*title, *pattern, false, 100000);
        VLOG("pattern scan: %zu function start(s) of that shape in %lu ms", hits.size(), GetTickCount() - started);
    }
    return 0;
}

}  // namespace

/// Stops the mod so that its DLL can be unloaded while the game runs: the
/// same promise every mod makes (docs/kb/hot-reload.md). Returns 1 when
/// FreeLibrary is safe (the thread has ended, the log is closed) and 0 when
/// the thread did not end in time: then the DLL must stay loaded, and calling
/// again waits again. Never under the loader's lock: it waits for a thread.
extern "C" __declspec(dllexport) int vmod_shutdown() {
    if (g_stopped.load()) return 1;
    if (g_stop_event) SetEvent(g_stop_event);
    // The scan of the title's code cannot be cut short; it takes a second or so.
    if (g_thread && WaitForSingleObject(g_thread, 15000) != WAIT_OBJECT_0) {
        VWARN("shutdown: the thread did not end in time; the DLL must stay loaded");
        return 0;
    }
    VLOG("shutdown: done; the DLL can be unloaded");
    vmod::log::close();
    g_stopped = true;
    return 1;
}

BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID reserved) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_instance = instance;
        DisableThreadLibraryCalls(instance);
        g_home = vmod::mod_home(instance);
        g_stop_event = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        // Never work under the loader's lock: start a thread and return.
        g_thread = CreateThread(nullptr, 0, main_thread, nullptr, 0, nullptr);
    } else if (reason == DLL_PROCESS_DETACH && reserved == nullptr && g_stopped.load()) {
        // Unloaded after `vmod_shutdown`: nothing waits on these any more.
        if (g_thread) CloseHandle(g_thread);
        if (g_stop_event) CloseHandle(g_stop_event);
    }
    return TRUE;
}
