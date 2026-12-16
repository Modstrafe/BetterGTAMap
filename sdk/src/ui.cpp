#include "vmod/ui.h"

#include <algorithm>
#include <cstring>
#include <cwchar>

#include "vmod/title.h"
#include "vmod/util.h"

namespace vmod {

// ---- input -----------------------------------------------------------------

int key_from_name(std::string_view raw) {
    std::string name = lower(raw);
    struct Named {
        const char* name;
        int vk;
    };
    static const Named table[] = {
        {"up", VK_UP},         {"down", VK_DOWN},       {"left", VK_LEFT},     {"right", VK_RIGHT},
        {"enter", VK_RETURN},  {"return", VK_RETURN},   {"backspace", VK_BACK}, {"esc", VK_ESCAPE},
        {"escape", VK_ESCAPE}, {"space", VK_SPACE},     {"tab", VK_TAB},       {"insert", VK_INSERT},
        {"delete", VK_DELETE}, {"home", VK_HOME},       {"end", VK_END},       {"pgup", VK_PRIOR},
        {"pgdn", VK_NEXT},     {"pause", VK_PAUSE},     {"multiply", VK_MULTIPLY},
        {"add", VK_ADD},       {"subtract", VK_SUBTRACT}, {"divide", VK_DIVIDE}, {"decimal", VK_DECIMAL},
        {"ctrl", VK_CONTROL},  {"control", VK_CONTROL}, {"shift", VK_SHIFT},   {"alt", VK_MENU},
    };
    for (const Named& n : table) {
        if (name == n.name) return n.vk;
    }
    if (name.size() >= 2 && name[0] == 'f') {
        auto n = parse_int(name.substr(1));
        if (n && *n >= 1 && *n <= 24) return VK_F1 + static_cast<int>(*n) - 1;
    }
    if (name.rfind("numpad", 0) == 0 && name.size() == 7 && name[6] >= '0' && name[6] <= '9') {
        return VK_NUMPAD0 + (name[6] - '0');
    }
    if (name.size() == 1) {
        char c = name[0];
        if (c >= 'a' && c <= 'z') return 'A' + (c - 'a');
        if (c >= '0' && c <= '9') return c;
    }
    return 0;
}

std::wstring key_label(int vk) {
    switch (vk) {
        case VK_SPACE: return L"Space";
        case VK_RETURN: return L"Enter";
        case VK_CONTROL: case VK_LCONTROL: case VK_RCONTROL: return L"Ctrl";
        case VK_SHIFT: case VK_LSHIFT: case VK_RSHIFT: return L"Shift";
        case VK_MENU: case VK_LMENU: case VK_RMENU: return L"Alt";
        case VK_BACK: return L"Bksp";
        case VK_ESCAPE: return L"Esc";
        case VK_TAB: return L"Tab";
        case VK_INSERT: return L"Ins";
        case VK_DELETE: return L"Del";
        case VK_HOME: return L"Home";
        case VK_END: return L"End";
        case VK_PRIOR: return L"PgUp";
        case VK_NEXT: return L"PgDn";
        case VK_UP: return L"\u2191";
        case VK_DOWN: return L"\u2193";
        case VK_LEFT: return L"\u2190";
        case VK_RIGHT: return L"\u2192";
        default: break;
    }
    if ((vk >= 'A' && vk <= 'Z') || (vk >= '0' && vk <= '9')) return std::wstring(1, static_cast<wchar_t>(vk));
    if (vk >= VK_F1 && vk <= VK_F24) return L"F" + std::to_wstring(vk - VK_F1 + 1);
    if (vk >= VK_NUMPAD0 && vk <= VK_NUMPAD9) return L"Num" + std::to_wstring(vk - VK_NUMPAD0);
    return L"?";
}

namespace {

constexpr uint32_t kPadUp = 0x0001, kPadDown = 0x0002, kPadLeft = 0x0004, kPadRight = 0x0008;
constexpr uint32_t kPadStart = 0x0010, kPadBack = 0x0020, kPadLS = 0x0040, kPadRS = 0x0080;
constexpr uint32_t kPadLB = 0x0100, kPadRB = 0x0200;
constexpr uint32_t kPadA = 0x1000, kPadB = 0x2000, kPadX = 0x4000, kPadY = 0x8000;

struct XState {
    DWORD packet;
    WORD buttons;
    BYTE left_trigger;
    BYTE right_trigger;
    SHORT lx, ly, rx, ry;
};
using XInputGetStateFn = DWORD(WINAPI*)(DWORD, XState*);

/// The page larp shares with an in-game menu when LARP_TRAINER=1: it holds
/// the pads' buttons, and while the menu says it is open the layer keeps the
/// menu's buttons from the game. Absent on layers that do not map it.
struct SharedMenuPage {
    uint32_t magic;
    uint32_t version;
    uint32_t buttons;
    uint32_t menu_open;
    uint32_t heartbeat;
};
constexpr uintptr_t kSharedPageAt = 0x5A52'4F58'0000ull;
constexpr uint32_t kSharedPageMagic = 0x5A52'4F58;

SharedMenuPage* shared_page() {
    MEMORY_BASIC_INFORMATION mbi{};
    if (!VirtualQuery(reinterpret_cast<void*>(kSharedPageAt), &mbi, sizeof mbi)) return nullptr;
    if (mbi.State != MEM_COMMIT || mbi.Protect != PAGE_READWRITE) return nullptr;
    auto* page = reinterpret_cast<SharedMenuPage*>(kSharedPageAt);
    uint32_t magic = 0;
    if (!safe_read(kSharedPageAt, magic) || magic != kSharedPageMagic) return nullptr;
    return page;
}

/// The page's buttons are GameInput's bits; ours are XInput's.
uint32_t from_gameinput(uint32_t g) {
    uint32_t x = 0;
    if (g & 0x001) x |= kPadStart;
    if (g & 0x002) x |= kPadBack;
    if (g & 0x004) x |= kPadA;
    if (g & 0x008) x |= kPadB;
    if (g & 0x010) x |= kPadX;
    if (g & 0x020) x |= kPadY;
    if (g & 0x040) x |= kPadUp;
    if (g & 0x080) x |= kPadDown;
    if (g & 0x100) x |= kPadLeft;
    if (g & 0x200) x |= kPadRight;
    if (g & 0x400) x |= kPadLB;
    if (g & 0x800) x |= kPadRB;
    return x;
}

bool foreground_is_ours() {
    HWND fg = GetForegroundWindow();
    if (!fg) return false;
    DWORD pid = 0;
    GetWindowThreadProcessId(fg, &pid);
    return pid == GetCurrentProcessId();
}

}  // namespace

uint32_t pad_button_from_name(std::string_view raw) {
    std::string name = lower(raw);
    struct Named {
        const char* name;
        uint32_t bit;
    };
    static const Named table[] = {
        {"dpad_up", kPadUp}, {"dpad_down", kPadDown}, {"dpad_left", kPadLeft}, {"dpad_right", kPadRight},
        {"start", kPadStart}, {"back", kPadBack},     {"ls", kPadLS},          {"rs", kPadRS},
        {"lb", kPadLB},       {"rb", kPadRB},         {"a", kPadA},            {"b", kPadB},
        {"x", kPadX},         {"y", kPadY},
    };
    for (const Named& n : table) {
        if (name == n.name) return n.bit;
    }
    return 0;
}

uint32_t Input::pad_buttons() {
    if (SharedMenuPage* page = shared_page()) return from_gameinput(page->buttons);
    if (!xinput_tried_) {
        xinput_tried_ = true;
        for (const wchar_t* dll : {L"xinput1_4.dll", L"xinput9_1_0.dll"}) {
            if (HMODULE m = LoadLibraryW(dll)) {
                xinput_get_state_ = reinterpret_cast<void*>(GetProcAddress(m, "XInputGetState"));
                if (xinput_get_state_) break;
            }
        }
    }
    if (!xinput_get_state_) return 0;
    auto get = reinterpret_cast<XInputGetStateFn>(xinput_get_state_);
    uint32_t buttons = 0;
    for (DWORD user = 0; user < 4; ++user) {
        XState state{};
        if (get(user, &state) == ERROR_SUCCESS) buttons |= state.buttons;
    }
    return buttons;
}

bool Input::edge(int slot, bool down) {
    bool pressed = down && !was_down_[slot];
    was_down_[slot] = down;
    return pressed;
}

bool Input::repeat(int slot, bool down) {
    DWORD now = GetTickCount();
    if (!down) {
        was_down_[slot] = false;
        return false;
    }
    if (!was_down_[slot]) {
        was_down_[slot] = true;
        held_since_[slot] = now;
        last_repeat_[slot] = now;
        return true;
    }
    if (now - held_since_[slot] > 380 && now - last_repeat_[slot] > 85) {
        last_repeat_[slot] = now;
        return true;
    }
    return false;
}

// ---- keys kept from the game -------------------------------------------------

namespace {

struct Hold {
    HHOOK hook = nullptr;
    KeyHold::Mode mode = KeyHold::Mode::None;
    int keys[8] = {};
    int count = 0;
    bool ours[256] = {};      // downs we swallowed: their repeats and their release are ours too
    bool pressed[256] = {};   // pressed since last asked
    ULONGLONG idle_since = 0; // nothing to hold since then, yet a key of ours is still down
    // Keys pressed for the game on purpose (`tap`).
    struct Tap {
        int vk = 0;
        ULONGLONG release_at = 0;
    } taps[4];
    ULONGLONG own_until[256] = {};  // pressed by `tap`: not the player's until then
    void (*send)(int vk, bool up) = nullptr;
};
Hold g_hold;

/// How long after its release a key of ours still counts as ours: the
/// keyboard's state is told of the release a moment after it is sent.
constexpr ULONGLONG kOwnGrace = 150;

void mark_own(int vk, ULONGLONG until) {
    g_hold.own_until[vk] = until;
    // The keyboard's state names the side as well.
    if (vk == VK_CONTROL) g_hold.own_until[VK_LCONTROL] = g_hold.own_until[VK_RCONTROL] = until;
    if (vk == VK_SHIFT) g_hold.own_until[VK_LSHIFT] = g_hold.own_until[VK_RSHIFT] = until;
    if (vk == VK_MENU) g_hold.own_until[VK_LMENU] = g_hold.own_until[VK_RMENU] = until;
}

/// Marks the key events we send ourselves, so the hook lets them through.
constexpr ULONG_PTR kOwnInput = 0x564D4F44;  // "VMOD"

void send_key(int vk, bool up) {
    if (g_hold.send) {
        g_hold.send(vk, up);
        return;
    }
    INPUT input{};
    input.type = INPUT_KEYBOARD;
    input.ki.wVk = static_cast<WORD>(vk);
    input.ki.wScan = static_cast<WORD>(MapVirtualKeyW(static_cast<UINT>(vk), MAPVK_VK_TO_VSC));
    const bool extended = (vk >= VK_PRIOR && vk <= VK_DOWN) || vk == VK_INSERT || vk == VK_DELETE || vk == VK_RCONTROL ||
                          vk == VK_RMENU;
    input.ki.dwFlags = (up ? KEYEVENTF_KEYUP : 0u) | (extended ? KEYEVENTF_EXTENDEDKEY : 0u);
    input.ki.dwExtraInfo = kOwnInput;
    SendInput(1, &input, sizeof input);
}

LRESULT CALLBACK hold_proc(int code, WPARAM wparam, LPARAM lparam) {
    if (code == HC_ACTION) {
        const auto* key = reinterpret_cast<const KBDLLHOOKSTRUCT*>(lparam);
        const int vk = static_cast<int>(key->vkCode & 0xFF);
        if (key->dwExtraInfo == kOwnInput) return CallNextHookEx(g_hold.hook, code, wparam, lparam);
        if (key->flags & LLKHF_UP) {
            if (g_hold.ours[vk]) {
                g_hold.ours[vk] = false;
                return 1;
            }
        } else if (g_hold.ours[vk]) {
            return 1;  // the key repeating
        } else if (KeyHold::keeps(g_hold.mode, g_hold.keys, g_hold.count, vk, (key->flags & LLKHF_ALTDOWN) != 0) &&
                   foreground_is_ours() && ((GetAsyncKeyState(vk) & 0x8000) == 0 || KeyHold::tapping(vk))) {
            // Down already: the game knows of it, and keeps it. Unless it is we
            // who press it (`tap`): then this is the player's own press.
            g_hold.ours[vk] = true;
            g_hold.pressed[vk] = true;
            return 1;
        }
    }
    return CallNextHookEx(g_hold.hook, code, wparam, lparam);
}

bool any_ours() {
    for (bool held : g_hold.ours) {
        if (held) return true;
    }
    return false;
}

}  // namespace

bool KeyHold::keeps(Mode mode, const int* keys, int count, int vk, bool alt_down) {
    if (mode == Mode::None || alt_down || vk < 0x08 || vk > 0xFE) return false;
    if (mode == Mode::Some) {
        for (int k = 0; k < count; ++k) {
            const int want = keys[k];
            if (want == vk) return true;
            // The hook is told which side's key it was.
            if (want == VK_CONTROL && (vk == VK_LCONTROL || vk == VK_RCONTROL)) return true;
            if (want == VK_SHIFT && (vk == VK_LSHIFT || vk == VK_RSHIFT)) return true;
        }
        return false;
    }
    if (vk == VK_MENU || vk == VK_LMENU || vk == VK_RMENU) return false;        // Alt
    if (vk == VK_LWIN || vk == VK_RWIN || vk == VK_APPS || vk == VK_SLEEP) return false;
    if (vk >= VK_F1 && vk <= VK_F24) return false;                             // the layer's keys, ours to open
    if (vk == VK_CAPITAL || vk == VK_NUMLOCK || vk == VK_SCROLL) return false;  // their lights would lie
    if (vk == VK_SNAPSHOT || vk == VK_PAUSE) return false;
    if (vk >= VK_BROWSER_BACK && vk <= VK_LAUNCH_APP2) return false;           // browser, volume, media
    return true;
}

void KeyHold::hold(Mode mode, const int* keys, int count) {
    Hold& h = g_hold;
    h.mode = mode;
    h.count = 0;
    if (mode == Mode::Some) {
        for (int k = 0; k < count && h.count < 8; ++k) {
            if (keys[k] != 0) h.keys[h.count++] = keys[k];
        }
        if (h.count == 0) h.mode = Mode::None;
    }
    const ULONGLONG now = GetTickCount64();
    bool tapping = false;
    for (Hold::Tap& tap : h.taps) {
        if (tap.vk == 0) continue;
        if (now >= tap.release_at) {
            send_key(tap.vk, true);
            mark_own(tap.vk, now + kOwnGrace);
            tap.vk = 0;
        } else {
            tapping = true;
        }
    }
    if (h.mode != Mode::None) {
        h.idle_since = 0;
        if (!h.hook) h.hook = SetWindowsHookExW(WH_KEYBOARD_LL, hold_proc, GetModuleHandleW(nullptr), 0);
        return;
    }
    if (!h.hook) return;
    // A key of ours that is still down keeps the hook until it is released,
    // so its release does not reach a game that never saw it pressed. A
    // release that never comes (the window lost the keyboard) is not waited
    // for long.
    if (any_ours() || tapping) {
        if (h.idle_since == 0) h.idle_since = now;
        if (now - h.idle_since < 3000) return;
    }
    UnhookWindowsHookEx(h.hook);
    h.hook = nullptr;
    h.idle_since = 0;
    std::memset(h.ours, 0, sizeof h.ours);
}

bool KeyHold::take(int vk) {
    if (vk <= 0 || vk > 0xFE) return false;
    auto one = [](int key) {
        const bool was = g_hold.pressed[key];
        g_hold.pressed[key] = false;
        return was || g_hold.ours[key];
    };
    bool down = one(vk);
    if (vk == VK_CONTROL) down = one(VK_LCONTROL) | one(VK_RCONTROL) | down;
    if (vk == VK_SHIFT) down = one(VK_LSHIFT) | one(VK_RSHIFT) | down;
    if (vk == VK_MENU) down = one(VK_LMENU) | one(VK_RMENU) | down;
    // A key we press for the game ourselves is not a press of the player's.
    return down || (!tapping(vk) && (GetAsyncKeyState(vk) & 0x8000) != 0);
}

void KeyHold::tap(int vk, int ms) {
    if (vk <= 0 || vk > 0xFE) return;
    for (Hold::Tap& tap : g_hold.taps) {
        if (tap.vk != 0) continue;
        tap.vk = vk;
        tap.release_at = GetTickCount64() + static_cast<ULONGLONG>(std::max(20, ms));
        // Ours from before it is sent until a moment after its release;
        // the release (in `hold`) may come late and moves this on.
        mark_own(vk, tap.release_at + 1000);
        send_key(vk, false);
        return;
    }
}

bool KeyHold::tapping(int vk) { return vk > 0 && vk <= 0xFE && GetTickCount64() < g_hold.own_until[vk]; }

void KeyHold::set_sender(void (*send)(int vk, bool up)) { g_hold.send = send; }

bool KeyHold::active() { return g_hold.hook != nullptr; }

void KeyHold::drop() {
    Hold& h = g_hold;
    for (Hold::Tap& tap : h.taps) {
        if (tap.vk == 0) continue;
        // The game saw the key go down: without this it would stay down.
        send_key(tap.vk, true);
        tap.vk = 0;
    }
    if (h.hook) UnhookWindowsHookEx(h.hook);
    h.hook = nullptr;
    h.mode = Mode::None;
    h.count = 0;
    h.idle_since = 0;
    std::memset(h.ours, 0, sizeof h.ours);
    std::memset(h.pressed, 0, sizeof h.pressed);
}

Nav Input::poll(bool menu_open) {
    const bool front = !config_.need_foreground || foreground_is_ours();
    auto key = [&](int vk) { return vk != 0 && KeyHold::take(vk) && front; };
    auto any = [&](const int keys[3]) { return key(keys[0]) | key(keys[1]) | key(keys[2]); };
    const uint32_t pad = config_.pad && front ? pad_buttons() : 0;
    const bool combo = config_.pad_toggle != 0 && (pad & config_.pad_toggle) == config_.pad_toggle;

    // Every slot is fed each time, so a key held while the menu was closed is
    // not taken for a fresh press when it opens.
    const bool toggle = edge(0, key(config_.toggle) || combo);
    const bool up = repeat(1, any(config_.up) || (!combo && (pad & kPadUp)));
    const bool down = repeat(2, any(config_.down) || (!combo && (pad & kPadDown)));
    const bool select = edge(3, any(config_.select) || (!combo && (pad & kPadA)));
    const bool back = edge(4, any(config_.back) || (!combo && (pad & kPadB)));
    const bool left = repeat(5, any(config_.left) || (!combo && (pad & kPadLeft)));
    const bool right = repeat(6, any(config_.right) || (!combo && (pad & kPadRight)));
    const bool close = edge(7, key(config_.close));

    if (toggle) return Nav::Toggle;
    if (!menu_open) return Nav::None;
    if (close) return Nav::Toggle;
    if (up) return Nav::Up;
    if (down) return Nav::Down;
    if (left) return Nav::Left;
    if (right) return Nav::Right;
    if (select) return Nav::Select;
    if (back) return Nav::Back;
    return Nav::None;
}

void Input::share_menu_state(bool menu_open) {
    SharedMenuPage* page = shared_page();
    if (!page) return;
    page->menu_open = menu_open ? 1u : 0u;
    page->heartbeat = ++heartbeat_;
}

// ---- the game's window -----------------------------------------------------

namespace {

struct FoundWindow {
    HWND skip;
    HWND best;
    LONG area;
};

BOOL CALLBACK enum_proc(HWND hwnd, LPARAM param) {
    auto* found = reinterpret_cast<FoundWindow*>(param);
    if (hwnd == found->skip || !IsWindowVisible(hwnd)) return TRUE;
    DWORD pid = 0;
    GetWindowThreadProcessId(hwnd, &pid);
    if (pid != GetCurrentProcessId()) return TRUE;
    // Windows of the SDK itself (any mod's phone) are not the game.
    wchar_t cls[64] = {};
    GetClassNameW(hwnd, cls, 64);
    if (std::wcsncmp(cls, L"Vmod", 4) == 0) return TRUE;
    RECT rc{};
    if (!GetClientRect(hwnd, &rc)) return TRUE;
    LONG area = (rc.right - rc.left) * (rc.bottom - rc.top);
    if (area > found->area) {
        found->area = area;
        found->best = hwnd;
    }
    return TRUE;
}

}  // namespace

HWND find_game_window(HWND skip) {
    FoundWindow found{skip, nullptr, 0};
    EnumWindows(enum_proc, reinterpret_cast<LPARAM>(&found));
    return found.best;
}

bool window_settled(bool framed, const RECT& window, const RECT& monitor, uint64_t process_ms, uint64_t settle_ms) {
    if (process_ms >= settle_ms) return true;
    if (framed) return false;
    const double monitor_area = static_cast<double>(monitor.right - monitor.left) * (monitor.bottom - monitor.top);
    RECT both{};
    if (monitor_area <= 0.0 || !IntersectRect(&both, &window, &monitor)) return false;
    // Nearly all of it: the layer's composed borderless mode is a pixel short.
    return static_cast<double>(both.right - both.left) * (both.bottom - both.top) >= 0.95 * monitor_area;
}

bool game_window_settled(HWND game) {
    if (!game || !IsWindowVisible(game)) return false;
    static const ULONGLONG first_asked = GetTickCount64();
    uint64_t process_ms = GetTickCount64() - first_asked;
    FILETIME created{}, exited{}, kernel{}, user{}, now{};
    if (GetProcessTimes(GetCurrentProcess(), &created, &exited, &kernel, &user)) {
        GetSystemTimeAsFileTime(&now);
        const uint64_t from = (static_cast<uint64_t>(created.dwHighDateTime) << 32) | created.dwLowDateTime;
        const uint64_t to = (static_cast<uint64_t>(now.dwHighDateTime) << 32) | now.dwLowDateTime;
        if (to > from) process_ms = (to - from) / 10'000;
    }
    uint64_t settle_ms = kSettleMs;
    wchar_t text[32] = {};
    const DWORD length = GetEnvironmentVariableW(L"VMOD_SETTLE_MS", text, 32);
    if (length > 0 && length < 32) settle_ms = std::wcstoull(text, nullptr, 10);
    const LONG_PTR style = GetWindowLongPtrW(game, GWL_STYLE);
    const bool framed = (style & (WS_CAPTION | WS_THICKFRAME)) != 0;
    RECT window{};
    MONITORINFO monitor{};
    monitor.cbSize = sizeof monitor;
    if (!GetWindowRect(game, &window) ||
        !GetMonitorInfoW(MonitorFromWindow(game, MONITOR_DEFAULTTONEAREST), &monitor)) {
        return process_ms >= settle_ms;
    }
    return window_settled(framed, window, monitor.rcMonitor, process_ms, settle_ms);
}

}  // namespace vmod
