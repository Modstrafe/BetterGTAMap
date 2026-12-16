// The keys and buttons that drive a mod's screens, and the game's window.
// What is drawn lives in phone.h.
#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <string_view>

#include <windows.h>

namespace vmod {

/// "F4", "NUMPAD8", "UP", "ENTER", "BACKSPACE", "A", "7", ...: a virtual key
/// code, or 0 for a name we do not know.
int key_from_name(std::string_view name);

/// What a key cap shows for the key: "G", "Space", "Ctrl", "F4", "Num5".
std::wstring key_label(int vk);

/// XInput button bits by name ("LB", "DPAD_DOWN", "A", ...), or 0.
uint32_t pad_button_from_name(std::string_view name);

enum class Nav { None, Toggle, Up, Down, Left, Right, Select, Back };

/// Keeps the keyboard from the game while a screen of a mod has it.
///
/// The layer reads the keyboard with GetAsyncKeyState whenever a window of
/// the process is in front, so the game acts on every key a mod's screen is
/// driven with. A low-level keyboard hook that swallows a key keeps it from
/// that reading (checked in the game: docs/kb/nalezy.md, F-0020). The hook is
/// Windows' own (SetWindowsHookEx), touches nothing of the layer, and is set
/// only while something is held: never while the game is simply played.
///
/// Rules: keys are kept only while a window of this process is in front; a
/// key that was already down when the hold began is left to the game until
/// it is released (its release must reach the game); with Alt down nothing
/// is kept (Alt+Tab, Alt+F4, Alt+Enter), and the function keys, the Windows
/// keys, the lock keys and the media keys never are.
///
/// All of it runs on the thread that calls `hold`, which must pump messages.
class KeyHold {
public:
    enum class Mode { None, Some, All };

    /// Call every frame. `Some` keeps only `keys` (virtual key codes, at most 8).
    static void hold(Mode mode, const int* keys = nullptr, int count = 0);
    /// Whether the key is down or was pressed since it was last asked about,
    /// counting presses kept from the game, and not counting our own (`tap`).
    /// VK_CONTROL, VK_SHIFT and VK_MENU stand for either side.
    static bool take(int vk);
    /// Presses `vk` for the game for `ms` milliseconds: it passes the hold.
    /// `hold` must keep being called for the key to be released.
    static void tap(int vk, int ms = 120);
    /// Whether `vk` is being pressed by `tap`, or was until a moment ago:
    /// such a press is the mod's word to the game, not the player's to the mod.
    static bool tapping(int vk);
    /// Who presses the keys for `tap`; null: the real keyboard input. For tests.
    static void set_sender(void (*send)(int vk, bool up));
    /// The rule for one key on its own.
    static bool keeps(Mode mode, const int* keys, int count, int vk, bool alt_down);
    /// Whether the hook is set right now.
    static bool active();
    /// Lets go of everything at once: releases the keys `tap` still holds for
    /// the game and takes the hook off, whatever is down. For a mod that is
    /// being unloaded, after `hold(Mode::None)` was given time to do it the
    /// gentle way; the hook's code is about to go away with the mod's DLL.
    static void drop();
};

struct InputConfig {
    int toggle = VK_F4;
    /// Up to three keys each. The first ones are the keys the game's own phone
    /// is driven with (VODKA's bindings: D-pad on the arrows, A on Space and
    /// Enter, B on Ctrl and Backspace); the number pad is what trainers use.
    int up[3] = {VK_UP, VK_NUMPAD8, 0};
    int down[3] = {VK_DOWN, VK_NUMPAD2, 0};
    int left[3] = {VK_LEFT, VK_NUMPAD4, 0};
    int right[3] = {VK_RIGHT, VK_NUMPAD6, 0};
    int select[3] = {VK_SPACE, VK_RETURN, VK_NUMPAD5};
    int back[3] = {VK_CONTROL, VK_BACK, VK_NUMPAD0};
    /// Closes the phone from any screen (while it is open).
    int close = VK_ESCAPE;
    bool pad = true;
    /// Buttons held together to open or close the phone.
    uint32_t pad_toggle = 0x0100 | 0x0200 | 0x0002;  // LB + RB + D-pad down
    /// Keys only count while the game's window is the one in front.
    bool need_foreground = true;
};

class Input {
public:
    void configure(const InputConfig& config) { config_ = config; }
    /// One action per call at most; call it a few dozen times a second.
    /// `open` lets the arrows and the pad's own buttons count.
    Nav poll(bool open);
    /// Tells a layer that maps the shared menu page (larp's LARP_TRAINER=1)
    /// to hold the phone's buttons back from the game while it is open.
    void share_menu_state(bool open);

private:
    bool edge(int slot, bool down);
    bool repeat(int slot, bool down);
    uint32_t pad_buttons();

    InputConfig config_;
    bool was_down_[16] = {};
    DWORD held_since_[16] = {};
    DWORD last_repeat_[16] = {};
    void* xinput_get_state_ = nullptr;
    bool xinput_tried_ = false;
    uint32_t heartbeat_ = 0;
};

/// The largest visible top-level window of this process that is not one of
/// the SDK's own (and not `skip`): the game's.
HWND find_game_window(HWND skip);

/// How long a game that stays in a framed window is given to start showing
/// its picture before a window of ours may appear over it.
constexpr uint64_t kSettleMs = 90'000;

/// Whether a window of ours may be shown over the game's window.
///
/// The layer shows the game in the first visible top-level window of the
/// process that it finds when it makes its swap chain (larp's
/// `title_window`), and ours are topmost, so they come first. One that is
/// visible at that moment gets the game's picture; the game's own window
/// stays white and framed. So nothing of ours shows until that moment is
/// past: the game's window has no frame and covers its monitor (the layer
/// switches it right after the swap chain is made), or the process has run
/// `kSettleMs` (a game kept in a framed window). The environment variable
/// VMOD_SETTLE_MS replaces `kSettleMs`, for tests.
bool game_window_settled(HWND game);

/// The rule of `game_window_settled` on its own.
bool window_settled(bool framed, const RECT& window, const RECT& monitor, uint64_t process_ms,
                    uint64_t settle_ms = kSettleMs);

/// Saves the inside of the window as the window itself draws it, as a PNG (or a
/// .bmp). Never a copy of the screen: what other programs show over the window
/// is not in it. For notes on how the game looks; nothing of the game is read.
bool save_window_picture(HWND window, const std::filesystem::path& file);

}  // namespace vmod
