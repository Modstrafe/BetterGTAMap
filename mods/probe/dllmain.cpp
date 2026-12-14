// VodkaProbe.dll: the probe (probe.h) inside the layer's process.
//
// It takes commands from mods\VodkaProbe\cmd.txt and answers in out.txt
// beside it; tools\probe.ps1 writes the one and reads the other. The first
// line of a command file may be "#<anything>": the answer starts with the
// same line, so a sender knows the answer is to its own question.
//
// It also records: a key (F11 unless probe.json says otherwise) saves a
// picture of the game's window and a snapshot of the memory to
// mods\VodkaProbe\rec\<time>\. With a session.txt beside probe.json, each
// line of it is one step the player is asked to take before the next press;
// a note at the top of the game's window says which. The recording is read
// afterwards, without the game: tools\snap.ps1.
//
// A developer's tool. It reads memory and never writes to the title, unless
// a file lab.on lies beside probe.json when the game starts: then it may
// write (experiments), and it may take a mod out of the running game and
// bring a new build of it in (tools\reload.ps1, docs/kb/hot-reload.md).
#include <algorithm>
#include <atomic>
#include <cstdio>
#include <filesystem>
#include <mutex>
#include <optional>
#include <string>
#include <vector>

#include <windows.h>

#include "probe.h"
#include "vmod/json.h"
#include "vmod/log.h"
#include "vmod/title.h"
#include "vmod/ui.h"
#include "vmod/util.h"

namespace {

namespace fs = std::filesystem;

HINSTANCE g_instance = nullptr;
/// When the DLL was loaded: a command file older than this is left over from
/// an earlier run of the game.
FILETIME g_loaded{};

bool left_over(const fs::path& file) {
    WIN32_FILE_ATTRIBUTE_DATA info{};
    if (!GetFileAttributesExW(file.c_str(), GetFileExInfoStandard, &info)) return false;
    return CompareFileTime(&info.ftLastWriteTime, &g_loaded) < 0;
}

// ---- the note at the top of the game's window --------------------------------
//
// A window of its own thread, so that it is drawn while the probe is busy.
// Clicks and keys go through it; it never takes the focus.

namespace note {

const wchar_t kClass[] = L"VmodProbeNote";
const UINT kUpdate = WM_APP + 1;

std::atomic<HWND> g_window{nullptr};
std::mutex g_lock;
std::wstring g_text;
/// The note shows, and the key counts, only while the game's window is the
/// one in front (off in a test, which must not take the front).
std::atomic<bool> g_need_foreground{true};

int font_height(HWND game) {
    RECT client{};
    if (game && GetClientRect(game, &client) && client.bottom > 0) return std::max(18L, client.bottom / 46);
    return 22;
}

HFONT make_font(int height) {
    return CreateFontW(-height, 0, 0, 0, FW_SEMIBOLD, FALSE, FALSE, FALSE, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
                       CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH | FF_SWISS, L"Segoe UI");
}

void layout(HWND hwnd) {
    std::wstring text;
    {
        std::lock_guard<std::mutex> hold(g_lock);
        text = g_text;
    }
    HWND game = vmod::find_game_window(hwnd);
    RECT client{};
    // Never before the layer has taken the game's window for its picture: a
    // note that is visible then gets the picture itself (F-0018).
    const bool wanted = !text.empty() && game && vmod::game_window_settled(game) &&
                        (!g_need_foreground.load() || GetForegroundWindow() == game) && GetClientRect(game, &client) &&
                        client.right > 200;
    if (!wanted) {
        ShowWindow(hwnd, SW_HIDE);
        return;
    }
    const int height = font_height(game);
    const int pad_x = height, pad_y = height / 2;
    const int max_width = std::min(static_cast<int>(client.right) - 80, height * 46);
    HDC dc = GetDC(hwnd);
    HFONT font = make_font(height);
    HGDIOBJ before = SelectObject(dc, font);
    RECT box{0, 0, max_width - 2 * pad_x, 0};
    DrawTextW(dc, text.c_str(), -1, &box, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
    SelectObject(dc, before);
    DeleteObject(font);
    ReleaseDC(hwnd, dc);
    const int width = box.right + 2 * pad_x;
    const int tall = box.bottom + 2 * pad_y;
    POINT origin{0, 0};
    ClientToScreen(game, &origin);
    SetWindowPos(hwnd, HWND_TOPMOST, origin.x + (client.right - width) / 2, origin.y + height, width, tall,
                 SWP_NOACTIVATE | SWP_SHOWWINDOW);
    InvalidateRect(hwnd, nullptr, TRUE);
}

LRESULT CALLBACK proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    switch (message) {
        case kUpdate:
        case WM_TIMER:
            layout(hwnd);
            return 0;
        case WM_NCHITTEST:
            return HTTRANSPARENT;
        case WM_ERASEBKGND:
            return 1;
        case WM_PAINT: {
            std::wstring text;
            {
                std::lock_guard<std::mutex> hold(g_lock);
                text = g_text;
            }
            PAINTSTRUCT ps{};
            HDC dc = BeginPaint(hwnd, &ps);
            RECT client{};
            GetClientRect(hwnd, &client);
            HBRUSH ground = CreateSolidBrush(RGB(16, 18, 24));
            FillRect(dc, &client, ground);
            DeleteObject(ground);
            RECT bar{0, 0, 6, client.bottom};
            HBRUSH accent = CreateSolidBrush(RGB(255, 176, 32));
            FillRect(dc, &bar, accent);
            DeleteObject(accent);
            const int height = font_height(vmod::find_game_window(hwnd));
            HFONT font = make_font(height);
            HGDIOBJ before = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, RGB(246, 246, 246));
            RECT box{height, height / 2, client.right - height, client.bottom - height / 2};
            DrawTextW(dc, text.c_str(), -1, &box, DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(dc, before);
            DeleteObject(font);
            EndPaint(hwnd, &ps);
            return 0;
        }
        default:
            return DefWindowProcW(hwnd, message, wparam, lparam);
    }
}

DWORD WINAPI thread(void*) {
    WNDCLASSW cls{};
    cls.lpfnWndProc = proc;
    cls.hInstance = g_instance;
    cls.lpszClassName = kClass;
    RegisterClassW(&cls);
    HWND hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                                kClass, L"", WS_POPUP, 0, 0, 10, 10, nullptr, nullptr, g_instance, nullptr);
    if (!hwnd) return 0;
    SetLayeredWindowAttributes(hwnd, 0, 236, LWA_ALPHA);
    SetTimer(hwnd, 1, 400, nullptr);  // the game's window moves, loses and regains the front
    g_window.store(hwnd);
    MSG message{};
    while (GetMessageW(&message, nullptr, 0, 0) > 0) {
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
    return 0;
}

void start() {
    if (HANDLE handle = CreateThread(nullptr, 0, thread, nullptr, 0, nullptr)) CloseHandle(handle);
}

void show(const std::string& utf8) {
    {
        std::lock_guard<std::mutex> hold(g_lock);
        g_text = vmod::widen(utf8);
    }
    if (HWND hwnd = g_window.load()) PostMessageW(hwnd, kUpdate, 0, 0);
}

}  // namespace note

// ---- recording ---------------------------------------------------------------

struct Recording {
    int key = VK_F11;
    std::string key_name = "F11";
    bool picture = true;
    bool sound = true;
    /// What the player is asked to do before each press, in order.
    std::vector<std::string> steps;
    // What the note says. {n} the step, {m} how many there are, {next} the
    // step to take now, {key} the key, {error} what went wrong.
    std::string text_start = "Recording is ready. Step 1 of {m}: {next} Then press {key}.";
    std::string text_saving = "Step {n}: saving, about 20 seconds. Leave everything as it is.";
    std::string text_next = "Step {n} of {m} is saved. Now: {next} Then press {key}.";
    std::string text_done = "All {m} steps are saved. You can close the game.";
    std::string text_plain = "Snapshot {n} is saved.";
    std::string text_failed = "Step {n} was not saved: {error}";
    bool announced = false;
    bool was_down = false;
    ULONGLONG hide_at = 0;
};

std::string fill(std::string text, const Recording& rec, size_t n, const std::string& error) {
    auto put = [&](const std::string& what, const std::string& with) {
        for (size_t at = text.find(what); at != std::string::npos; at = text.find(what, at + with.size())) {
            text.replace(at, what.size(), with);
        }
    };
    put("{n}", std::to_string(n));
    put("{m}", std::to_string(rec.steps.size()));
    put("{next}", n < rec.steps.size() ? rec.steps[n] : std::string());
    put("{key}", rec.key_name);
    put("{error}", error);
    return text;
}

void read_settings(const fs::path& data, vmod::TitleQuery& query, Recording& rec, probe::Recorder::Options& options) {
    if (auto text = vmod::read_file(data / "probe.json")) {
        auto settings = vmod::json::parse(*text);
        if (settings.ok()) {
            const vmod::json::Value& doc = settings.value;
            query.min_size = static_cast<size_t>(doc["title"]["min_size_mb"].as_int(32)) << 20;
            const vmod::json::Value& r = doc["rec"];
            if (r["key"].is_string()) {
                if (int vk = vmod::key_from_name(r["key"].s)) {
                    rec.key = vk;
                    rec.key_name = r["key"].s;
                } else if (vmod::lower(r["key"].s) == "none") {
                    rec.key = 0;
                }
            }
            if (r["picture"].is_bool()) rec.picture = r["picture"].b;
            if (r["sound"].is_bool()) rec.sound = r["sound"].b;
            if (r["need_foreground"].is_bool()) note::g_need_foreground.store(r["need_foreground"].b);
            options.max_store_bytes = static_cast<uint64_t>(std::max<int64_t>(1, r["max_gb"].as_int(60))) << 30;
            options.min_free_bytes = static_cast<uint64_t>(std::max<int64_t>(0, r["min_free_gb"].as_int(20))) << 30;
            const vmod::json::Value& t = r["text"];
            auto phrase = [&](const char* key, std::string& out) {
                if (t[key].is_string()) out = t[key].s;
            };
            phrase("start", rec.text_start);
            phrase("saving", rec.text_saving);
            phrase("next", rec.text_next);
            phrase("done", rec.text_done);
            phrase("plain", rec.text_plain);
            phrase("failed", rec.text_failed);
        } else {
            VWARN("probe.json: %s", settings.error.c_str());
        }
    }
    if (auto text = vmod::read_file(data / "session.txt")) {
        size_t at = 0;
        if (text->rfind("\xEF\xBB\xBF", 0) == 0) at = 3;  // a byte order mark from an editor
        while (at <= text->size()) {
            size_t end = text->find('\n', at);
            if (end == std::string::npos) end = text->size();
            std::string line = text->substr(at, end - at);
            at = end + 1;
            while (!line.empty() && (line.back() == '\r' || line.back() == ' ' || line.back() == '\t')) line.pop_back();
            size_t lead = line.find_first_not_of(" \t");
            if (lead == std::string::npos || line[lead] == '#') continue;
            rec.steps.push_back(line.substr(lead));
        }
    }
}

/// One step of a recording: the picture, then the memory.
std::string mark(probe::Probe& probe, Recording& rec) {
    const size_t n = probe.snapshots_taken() + 1;
    const std::string label = n <= rec.steps.size() ? rec.steps[n - 1] : std::string();
    std::string error;
    std::string out;
    if (!probe.start_recording(error)) {
        note::show(fill(rec.text_failed, rec, n, error));
        VWARN("step %zu: %s", n, error.c_str());
        return "no snapshot: " + error + "\n";
    }
    char name[16];
    std::snprintf(name, sizeof name, "%02zu", n);
    if (rec.picture) {
        // The note stays where it is: the picture then says which step it
        // is of, and nothing about how the game is shown changes for it.
        const fs::path file = probe.record_dir() / (std::string(name) + ".png");
        const bool saved = vmod::save_window_picture(vmod::find_game_window(note::g_window.load()), file);
        out += saved ? "picture " + file.string() + "\n" : std::string("no picture: the game's window could not be copied\n");
        if (!saved) VWARN("step %zu: no picture", n);
    }
    note::show(fill(rec.text_saving, rec, n, {}));
    if (rec.sound) Beep(880, 70);
    probe::Recorder::Result result;
    const bool ok = probe.snapshot(label, result, error);
    if (!result.file.empty()) {
        VLOG("step %zu \"%s\": %.1f MB in %zu region(s), %.1f MB new, %llu missing, %u ms", n, label.c_str(),
             static_cast<double>(result.pages) * probe::kPage / 1048576.0, result.regions,
             static_cast<double>(result.bytes_written) / 1048576.0, static_cast<unsigned long long>(result.missing),
             result.ms);
        out += "saved " + result.file.string() + "\n";
    }
    if (!ok) {
        VWARN("step %zu: %s", n, error.c_str());
        note::show(fill(rec.text_failed, rec, n, error));
        if (rec.sound) Beep(220, 400);
        return out + "no snapshot: " + error + "\n";
    }
    if (rec.sound) {
        Beep(1320, 70);
        Beep(1760, 110);
    }
    rec.hide_at = 0;
    if (rec.steps.empty()) {
        note::show(fill(rec.text_plain, rec, n, {}));
        rec.hide_at = GetTickCount64() + 6000;
    } else if (n < rec.steps.size()) {
        note::show(fill(rec.text_next, rec, n, {}));
    } else {
        note::show(fill(rec.text_done, rec, n, {}));
        rec.hide_at = GetTickCount64() + 30000;
    }
    return out;
}

DWORD WINAPI main_thread(void*) {
    const fs::path dll = vmod::module_path(g_instance);
    const fs::path data = dll.parent_path() / dll.stem();
    vmod::log::open(data / (dll.stem().wstring() + L".log"));
    VLOG("VodkaProbe %s loaded into %s", VMOD_VERSION, vmod::module_path(nullptr).filename().string().c_str());
    // The game's own threads come first.
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);

    vmod::TitleQuery query;
    Recording rec;
    probe::Recorder::Options options;
    read_settings(data, query, rec, options);
    if (!rec.steps.empty()) VLOG("session.txt: %zu step(s), key %s", rec.steps.size(), rec.key_name.c_str());

    const fs::path commands = data / "cmd.txt";
    const fs::path answer = data / "out.txt";
    std::error_code ec;
    if (left_over(commands)) fs::remove(commands, ec);
    fs::remove(answer, ec);

    probe::Probe probe;
    probe.set_record_root(data / "rec", options);
    if (fs::exists(data / "lab.on")) {
        probe.set_writing(true);
        VWARN("lab.on is there: the probe may write to the title's memory (w, wb, cp, alloc) and swap mods (load, unload, reload)");
        // The copies `load` maps are kept in the probe's own folder: in the
        // mods folder itself the next game would load them as mods.
        probe.set_shadow_dir(data / "hot");
    }
    note::start();
    for (unsigned tick = 0;; ++tick) {
        if (!probe.has_title() && tick % 8 == 0) {
            if (auto title = vmod::find_title(query)) {
                probe.set_title(*title);
                VLOG("title found: build %s, base 0x%llX", title->build.c_str(),
                     static_cast<unsigned long long>(title->base));
            }
        }

        // The recording key, while the game's window is the one in front.
        if (rec.key != 0) {
            DWORD pid = 0;
            GetWindowThreadProcessId(GetForegroundWindow(), &pid);
            const bool in_front = pid == GetCurrentProcessId() || !note::g_need_foreground.load();
            // Not while the game is starting: the key counts from when the
            // note can be seen.
            const bool down = in_front && (GetAsyncKeyState(rec.key) & 0x8000) != 0 &&
                              vmod::game_window_settled(vmod::find_game_window(note::g_window.load()));
            if (down && !rec.was_down) {
                try {
                    mark(probe, rec);
                } catch (const std::exception&) {
                    VWARN("a step failed for lack of memory");
                }
            }
            rec.was_down = down;
        }
        if (!rec.announced && !rec.steps.empty() && probe.has_title() && note::g_window.load() &&
            vmod::find_game_window(note::g_window.load())) {
            note::show(fill(rec.text_start, rec, 0, {}));
            rec.announced = true;
        }
        if (rec.hide_at != 0 && GetTickCount64() > rec.hide_at) {
            note::show({});
            rec.hide_at = 0;
        }

        if (tick % 4 == 0) {
            if (auto text = vmod::read_file(commands)) {
                fs::remove(commands, ec);
                std::string out;
                size_t at = 0;
                bool first = true;
                while (at <= text->size()) {
                    size_t end = text->find('\n', at);
                    if (end == std::string::npos) end = text->size();
                    std::string line = text->substr(at, end - at);
                    while (!line.empty() && (line.back() == '\r' || line.back() == ' ')) line.pop_back();
                    at = end + 1;
                    if (line.empty()) continue;
                    if (first && line[0] == '#') {
                        out += line + "\n";
                        first = false;
                        continue;
                    }
                    first = false;
                    const ULONGLONG started = GetTickCount64();
                    std::string result;
                    try {
                        // `mark` is the recording key, sent as a command.
                        result = line == "mark" ? mark(probe, rec) : probe.run(line);
                    } catch (const std::exception&) {
                        result = "the command ran out of memory\n";
                    }
                    VLOG("%s -> %zu byte(s), %llu ms", line.c_str(), result.size(),
                         static_cast<unsigned long long>(GetTickCount64() - started));
                    out += "> " + line + "\n" + result;
                    if (!result.empty() && result.back() != '\n') out += "\n";
                }
                if (!vmod::write_file_atomic(answer, out)) VWARN("the answer could not be written");
            }
        }
        Sleep(25);
    }
}

}  // namespace

BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_instance = instance;
        GetSystemTimeAsFileTime(&g_loaded);
        DisableThreadLibraryCalls(instance);
        if (HANDLE thread = CreateThread(nullptr, 0, main_thread, nullptr, 0, nullptr)) CloseHandle(thread);
    }
    return TRUE;
}
