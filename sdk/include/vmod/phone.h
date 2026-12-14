// A phone on screen: the way a mod shows its pages inside the game.
//
// The game has a phone the player opens to pick an app. A mod's shop belongs
// there too, so the SDK draws a phone of its own: a home screen with app
// icons, and inside each app a list of cards, a page for one thing with its
// picture, and a sheet that asks before money is spent. An app can look like
// an app (dark, a coloured header) or like a web page (light, an address bar).
//
// The mod only describes a screen (PhoneView); everything about looks comes
// from a PhoneTheme, read from a file, so the phone can be matched to the
// game's own without a new DLL. Pictures are the mod's own files.
//
// Like the SDK's first menu, the phone is a window of ours above the game's:
// always on top, see-through to the mouse, never taking focus. It does not
// touch the title's rendering.
#pragma once

#include <cstdint>
#include <filesystem>
#include <memory>
#include <string>
#include <vector>

#include <windows.h>

#include "vmod/json.h"

namespace vmod {

/// A colour as 0xRRGGBB.
using Rgb = uint32_t;

/// "#EC4899" (or "EC4899"); `fallback` when the text is not a colour.
Rgb rgb_from_text(std::string_view text, Rgb fallback);

/// The colours of one kind of screen.
struct PhonePalette {
    Rgb screen = 0x0F1117;        // the page behind everything
    Rgb surface = 0x1A1D26;       // cards, fields
    Rgb surface_selected = 0x272B38;
    Rgb text = 0xF3F4F8;
    Rgb text_dim = 0x9299A8;
    Rgb line = 0x2A2E3A;          // hairlines and outlines
};

struct PhoneTheme {
    // Sizes are for a game window 1080 lines high and grow with it.
    int width = 372;
    int height = 760;
    /// Where the phone sits in the game's window: "bottom-right", "bottom-left",
    /// "right", "left" or "center".
    std::string anchor = "bottom-right";
    int margin_x = 64;
    int margin_y = 28;
    int corner = 46;              // of the body
    int bezel = 9;                // body around the screen
    double scale = 1.0;           // on top of the window's own

    Rgb body = 0x08090C;
    Rgb body_edge = 0x3A3D48;
    Rgb accent = 0xEC4899;
    Rgb good = 0x34D399;
    Rgb bad = 0xF87171;
    PhonePalette dark;            // apps
    PhonePalette light{0xF4F5F7, 0xFFFFFF, 0xE9EBF0, 0x14161C, 0x6B7280, 0xDADDE4};  // web pages

    std::wstring font = L"Segoe UI";
    /// The font app icons without a picture are drawn from, by symbol name
    /// ("car", "home", ...). Without it they show the app's first letter.
    std::wstring icon_font = L"Segoe MDL2 Assets";
    /// A picture behind the home screen (a file beside the mod); empty: a
    /// gradient of the accent colour.
    std::wstring wallpaper;
    int columns = 3;              // of the home screen
    bool clock = true;
    bool shadow = true;
    bool animate = true;
    int opacity = 255;
    /// How dark the game's picture goes behind the open phone, 0 (not at all)
    /// to 255. The game darkens its own picture while one of its apps is open.
    int dim = 0;

    /// Reads the members present in a theme file; the rest keep their values.
    void read(const json::Value& document);
};

/// One line of key prompts: what a key does, and the key.
struct Prompt {
    std::wstring label;  // drawn in capitals
    std::wstring key;    // on the key cap: "G", "Space", "Ctrl"
    bool operator==(const Prompt&) const = default;
};

/// How key prompts are drawn. The values are the game's own prompts measured
/// at 1080 lines (docs/kb/nalezy.md, F-0021); sizes grow with the window.
struct PromptStyle {
    std::wstring font = L"Bahnschrift SemiCondensed";
    int text_size = 27;
    int text_stretch = 90;  // the text's width in percent: between the font's two widths
    int text_shift = 1;     // the text moved down against the cap's middle
    bool bold = true;
    int row = 52;      // from one line to the next
    int cap = 28;      // the key cap's side
    int cap_corner = 6;
    int right = 40;    // from the window's right edge to the cap's
    int bottom = 30;   // from the window's bottom edge to the lowest cap's
    int gap = 12;      // between the text and the cap
    Rgb text = 0xFFFFFF;
    Rgb cap_color = 0xFFFFFF;
    Rgb cap_text = 0x16181D;
    int shadow = 110;  // 0 to 255

    /// Reads the members present in a theme file's "prompts".
    void read(const json::Value& object);
    bool operator==(const PromptStyle&) const = default;
};

/// Key prompts in the bottom right corner of the game's window, where the
/// game shows its own. A window of ours like the phone: on top, see-through
/// to the mouse, never taking focus, shown only once the game's window is
/// settled and in front.
class PromptOverlay {
public:
    PromptOverlay();
    ~PromptOverlay();
    PromptOverlay(const PromptOverlay&) = delete;
    PromptOverlay& operator=(const PromptOverlay&) = delete;

    bool create(HINSTANCE instance, const PromptStyle& style);
    void destroy();
    /// Call every frame. `lines` from the top one down; `rows_below` lines of
    /// the game's own stay visible under them.
    void update(const std::vector<Prompt>& lines, int rows_below, bool show);
    bool visible() const;

    /// Draws the lines to a .png or .bmp file with no window, on `ground`.
    static bool render_to_file(const std::vector<Prompt>& lines, const PromptStyle& style,
                               const std::filesystem::path& file, double scale = 1.0, Rgb ground = 0x20242C);

private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

/// An app on the home screen.
struct PhoneTile {
    std::wstring label;
    std::wstring icon;            // picture file; empty: `glyph` on `color`
    std::wstring glyph;           // a symbol name ("car"), or text drawn as it is
    Rgb color = 0;                // 0: the theme's accent
    std::wstring badge;           // a small count at the corner
    bool selected = false;
    bool operator==(const PhoneTile&) const = default;
};

/// A row of a list, and the thing a detail page is about.
struct PhoneCard {
    std::wstring title;
    std::wstring subtitle;
    std::wstring right;           // a price, a state
    std::wstring image;           // picture file; empty: `glyph` on `color`
    std::wstring glyph;
    Rgb color = 0;
    bool compact = false;         // no picture: a line of a settings page
    bool selected = false;
    bool dim = false;
    bool good = false;            // `right` in the "good" colour (owned)
    bool operator==(const PhoneCard&) const = default;
};

struct PhoneButton {
    std::wstring label;
    bool primary = false;
    bool selected = false;
    bool dim = false;
    bool operator==(const PhoneButton&) const = default;
};

/// One screen of the phone, fully described.
struct PhoneView {
    enum class Screen { Home, List, Detail };
    enum class Chrome { App, Web };

    Screen screen = Screen::Home;
    Chrome chrome = Chrome::App;

    // The top of the screen: the home screen's greeting, an app's header, or a
    // web page's address bar and banner.
    std::wstring title;
    std::wstring subtitle;
    std::wstring address;         // web pages
    std::wstring balance;         // the money, shown as a pill
    std::wstring glyph;           // the app's symbol, beside its title
    std::wstring icon;            // or its picture
    Rgb accent = 0;               // 0: the theme's

    std::vector<std::wstring> tabs;
    int tab = 0;

    std::vector<PhoneTile> tiles;     // Home
    std::vector<PhoneCard> cards;     // List
    std::wstring empty;               // List with no cards
    PhoneCard hero;                   // Detail
    std::wstring body;                // Detail: the description
    std::wstring note;                // Detail: why the button is dim
    bool note_bad = false;
    std::vector<PhoneButton> buttons; // Detail

    // A sheet that slides over the screen to ask a question.
    bool sheet = false;
    std::wstring sheet_title;
    std::wstring sheet_text;
    std::vector<PhoneButton> sheet_buttons;

    // A notification at the top, for a few seconds.
    std::wstring toast;
    bool toast_bad = false;

    std::wstring hint;            // the keys, at the bottom

    bool operator==(const PhoneView&) const = default;
};

/// The phone as a window over the game. Everything here runs on one thread,
/// the one that created it, which must pump messages.
class PhoneOverlay {
public:
    PhoneOverlay();
    ~PhoneOverlay();
    PhoneOverlay(const PhoneOverlay&) = delete;
    PhoneOverlay& operator=(const PhoneOverlay&) = delete;

    /// `assets` is the folder picture names are looked up in.
    bool create(HINSTANCE instance, const PhoneTheme& theme, const std::filesystem::path& assets);
    void destroy();

    /// Call every frame of the UI loop: draws `view` when it changed, slides
    /// the phone in and out, keeps it in place over the game's window and
    /// hides it while the game is not in front.
    void update(const PhoneView& view, bool open);
    /// On screen right now (also while it slides away).
    bool visible() const;

    /// Draws a view to a .png or .bmp file with no window (tests, documentation).
    static bool render_to_file(const PhoneView& view, const PhoneTheme& theme, const std::filesystem::path& assets,
                               const std::filesystem::path& file, double scale = 1.0);

private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

/// Gives back what drawing took from Windows (GDI+ is started by the first
/// overlay or picture). Only for a mod that is about to be unloaded: GDI+
/// must not be left counting on a DLL that goes away. Every overlay has to
/// be destroyed first, and from here on nothing draws: `create` and
/// `render_to_file` fail. Not under the loader's lock.
void shutdown_drawing();

}  // namespace vmod
