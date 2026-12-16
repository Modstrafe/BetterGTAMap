#include "vmod/phone.h"

#include <algorithm>
#include <cmath>
#include <cwchar>
#include <cwctype>
#include <map>
#include <mutex>
#include <tuple>

#include <objidl.h>

// GDI+ (part of Windows) draws the phone: pictures, smooth edges, see-through
// pixels. Its headers want the min/max macros this project switches off.
namespace Gdiplus {
using std::max;
using std::min;
}  // namespace Gdiplus
#include <gdiplus.h>

#include "vmod/ui.h"
#include "vmod/util.h"

namespace vmod {

namespace fs = std::filesystem;
using Gdiplus::Color;
using Gdiplus::PointF;
using Gdiplus::RectF;

Rgb rgb_from_text(std::string_view text, Rgb fallback) {
    if (!text.empty() && text[0] == '#') text.remove_prefix(1);
    if (text.size() != 6) return fallback;
    auto value = parse_int("0x" + std::string(text));
    return value ? static_cast<Rgb>(*value & 0xFFFFFF) : fallback;
}

namespace {

void read_rgb(const json::Value& object, const char* key, Rgb& out) {
    if (const json::Value* v = object.find(key)) out = rgb_from_text(v->as_str(), out);
}

void read_int(const json::Value& object, const char* key, int& out, int low, int high) {
    if (const json::Value* v = object.find(key)) {
        if (v->is_number()) out = std::clamp(static_cast<int>(v->as_int(out)), low, high);
    }
}

void read_palette(const json::Value& object, PhonePalette& p) {
    read_rgb(object, "screen", p.screen);
    read_rgb(object, "surface", p.surface);
    read_rgb(object, "surface_selected", p.surface_selected);
    read_rgb(object, "text", p.text);
    read_rgb(object, "text_dim", p.text_dim);
    read_rgb(object, "line", p.line);
}

}  // namespace

void PhoneTheme::read(const json::Value& doc) {
    if (!doc.is_object()) return;
    read_int(doc, "width", width, 240, 900);
    read_int(doc, "height", height, 360, 1400);
    if (doc["anchor"].is_string()) anchor = lower(doc["anchor"].s);
    read_int(doc, "margin_x", margin_x, 0, 2000);
    read_int(doc, "margin_y", margin_y, -400, 2000);
    read_int(doc, "corner", corner, 0, 120);
    read_int(doc, "bezel", bezel, 0, 60);
    if (doc["scale"].is_number()) scale = std::clamp(doc["scale"].as_num(1.0), 0.4, 3.0);
    read_rgb(doc, "body", body);
    read_rgb(doc, "body_edge", body_edge);
    read_rgb(doc, "accent", accent);
    read_rgb(doc, "good", good);
    read_rgb(doc, "bad", bad);
    read_palette(doc["app_colors"], dark);
    read_palette(doc["web_colors"], light);
    if (doc["font"].is_string()) font = widen(doc["font"].s);
    if (doc["icon_font"].is_string()) icon_font = widen(doc["icon_font"].s);
    if (doc["wallpaper"].is_string()) wallpaper = widen(doc["wallpaper"].s);
    read_int(doc, "columns", columns, 2, 5);
    if (doc["clock"].is_bool()) clock = doc["clock"].b;
    if (doc["shadow"].is_bool()) shadow = doc["shadow"].b;
    if (doc["animate"].is_bool()) animate = doc["animate"].b;
    read_int(doc, "opacity", opacity, 40, 255);
    read_int(doc, "dim", dim, 0, 255);
}

void PromptStyle::read(const json::Value& doc) {
    if (!doc.is_object()) return;
    if (doc["font"].is_string()) font = widen(doc["font"].s);
    read_int(doc, "text_size", text_size, 8, 120);
    read_int(doc, "text_stretch", text_stretch, 50, 150);
    read_int(doc, "text_shift", text_shift, -40, 40);
    if (doc["bold"].is_bool()) bold = doc["bold"].b;
    read_int(doc, "row", row, 12, 200);
    read_int(doc, "cap", cap, 8, 120);
    read_int(doc, "cap_corner", cap_corner, 0, 60);
    read_int(doc, "right", right, 0, 2000);
    read_int(doc, "bottom", bottom, 0, 2000);
    read_int(doc, "gap", gap, 0, 200);
    read_rgb(doc, "text", text);
    read_rgb(doc, "cap_color", cap_color);
    read_rgb(doc, "cap_text", cap_text);
    read_int(doc, "shadow", shadow, 0, 255);
}

namespace {

// ---- GDI+ ------------------------------------------------------------------

std::mutex g_gdiplus_mutex;
ULONG_PTR g_gdiplus_token = 0;
bool g_gdiplus_on = false;
bool g_gdiplus_closed = false;  // `shutdown_drawing` was called: it stays off

bool ensure_gdiplus() {
    std::lock_guard<std::mutex> lock(g_gdiplus_mutex);
    if (g_gdiplus_closed) return false;
    if (!g_gdiplus_on) {
        Gdiplus::GdiplusStartupInput input;
        g_gdiplus_on = Gdiplus::GdiplusStartup(&g_gdiplus_token, &input, nullptr) == Gdiplus::Ok;
    }
    return g_gdiplus_on;
}

Color col(Rgb rgb, int alpha = 255) {
    return Color(static_cast<BYTE>(std::clamp(alpha, 0, 255)), static_cast<BYTE>(rgb >> 16),
                 static_cast<BYTE>(rgb >> 8), static_cast<BYTE>(rgb));
}

Rgb mix(Rgb a, Rgb b, double t) {
    auto channel = [&](int shift) {
        const double x = static_cast<double>((a >> shift) & 0xFF);
        const double y = static_cast<double>((b >> shift) & 0xFF);
        return static_cast<Rgb>(std::lround(x + (y - x) * t)) << shift;
    };
    return channel(16) | channel(8) | channel(0);
}

/// Text on a coloured ground: white unless the ground is light.
Rgb on(Rgb ground) {
    const double luma = 0.2126 * ((ground >> 16) & 0xFF) + 0.7152 * ((ground >> 8) & 0xFF) + 0.0722 * (ground & 0xFF);
    return luma > 165.0 ? 0x14161C : 0xFFFFFF;
}

void round_rect(Gdiplus::GraphicsPath& path, const RectF& r, float radius) {
    const float d = std::min({radius * 2.0f, r.Width, r.Height});
    if (d < 1.0f) {
        path.AddRectangle(r);
        return;
    }
    path.AddArc(r.X, r.Y, d, d, 180.0f, 90.0f);
    path.AddArc(r.X + r.Width - d, r.Y, d, d, 270.0f, 90.0f);
    path.AddArc(r.X + r.Width - d, r.Y + r.Height - d, d, d, 0.0f, 90.0f);
    path.AddArc(r.X, r.Y + r.Height - d, d, d, 90.0f, 90.0f);
    path.CloseFigure();
}

/// Names for the symbols of Segoe MDL2 Assets that suit shops.
wchar_t symbol(std::wstring_view name) {
    struct Named {
        const wchar_t* name;
        wchar_t code;
    };
    static const Named table[] = {
        {L"home", 0xE80F},    {L"house", 0xEA8A},      {L"car", 0xE804},    {L"garage", 0xE7EC},
        {L"bag", 0xE719},     {L"shop", 0xE719},       {L"cart", 0xE7BF},   {L"key", 0xE8D7},
        {L"info", 0xE946},    {L"settings", 0xE713},   {L"list", 0xE8FD},   {L"star", 0xE735},
        {L"heart", 0xEB51},   {L"lock", 0xE72E},       {L"globe", 0xE774},  {L"pin", 0xE707},
        {L"tag", 0xE8EC},     {L"bank", 0xE825},       {L"card", 0xE8C7},   {L"phone", 0xE717},
        {L"back", 0xE76B},    {L"next", 0xE76C},       {L"check", 0xE73E},  {L"building", 0xE731},
        {L"estate", 0xE913},  {L"train", 0xEB4D},      {L"bus", 0xE806},    {L"ship", 0xE7E3},
        {L"gauge", 0xEC4A},   {L"wrench", 0xE90F},     {L"shield", 0xEA18}, {L"person", 0xE77B},
        {L"gamepad", 0xE7FC}, {L"food", 0xED56},       {L"fire", 0xECAD},   {L"leaf", 0xEC0A},
        {L"bolt", 0xE945},    {L"music", 0xE7F6},      {L"laptop", 0xE7F8}, {L"book", 0xE82D},
        {L"like", 0xE8E1},    {L"calculator", 0xE8EF},
    };
    for (const Named& n : table) {
        if (name == n.name) return n.code;
    }
    return 0;
}

// ---- pictures --------------------------------------------------------------

/// Pictures by file name, read once. A missing file is remembered as missing.
class Images {
public:
    explicit Images(fs::path assets) : assets_(std::move(assets)) {}

    Gdiplus::Bitmap* get(const std::wstring& name) {
        if (name.empty()) return nullptr;
        auto found = cache_.find(name);
        if (found != cache_.end()) return found->second.get();
        std::unique_ptr<Gdiplus::Bitmap> copy;
        fs::path file(name);
        if (file.is_relative()) file = assets_ / file;
        std::error_code ec;
        if (fs::is_regular_file(file, ec)) {
            std::unique_ptr<Gdiplus::Bitmap> loaded(Gdiplus::Bitmap::FromFile(file.c_str()));
            if (loaded && loaded->GetLastStatus() == Gdiplus::Ok && loaded->GetWidth() > 0 && loaded->GetHeight() > 0) {
                // A copy in memory: the file itself is not kept open, so it
                // can be replaced while the game runs.
                copy.reset(loaded->Clone(0, 0, static_cast<INT>(loaded->GetWidth()),
                                         static_cast<INT>(loaded->GetHeight()), PixelFormat32bppPARGB));
                if (copy && copy->GetLastStatus() != Gdiplus::Ok) copy.reset();
            }
        }
        Gdiplus::Bitmap* result = copy.get();
        cache_[name] = std::move(copy);
        return result;
    }

private:
    fs::path assets_;
    std::map<std::wstring, std::unique_ptr<Gdiplus::Bitmap>> cache_;
};

// ---- painting --------------------------------------------------------------

enum class Align { Left, Center, Right };

/// Draws one screen. Every size given to it is in units of a phone at scale 1.
class Painter {
public:
    Painter(Gdiplus::Graphics& g, const PhoneTheme& theme, const PhonePalette& palette, Images& images, float s,
            float width, float height)
        : g_(g),
          theme_(theme),
          p_(palette),
          images_(images),
          s_(s),
          w_(width),
          h_(height),
          family_(theme.font.c_str()),
          icons_(theme.icon_font.c_str()) {
        has_icons_ = icons_.IsAvailable() != FALSE;
    }

    float width() const { return w_; }
    float height() const { return h_; }
    const PhonePalette& palette() const { return p_; }

    RectF rect(float x, float y, float w, float h) const { return RectF(x * s_, y * s_, w * s_, h * s_); }

    void fill(float x, float y, float w, float h, float radius, Color color) {
        Gdiplus::GraphicsPath path;
        round_rect(path, rect(x, y, w, h), radius * s_);
        Gdiplus::SolidBrush brush(color);
        g_.FillPath(&brush, &path);
    }

    void fill_gradient(float x, float y, float w, float h, float radius, Color top, Color bottom) {
        Gdiplus::GraphicsPath path;
        round_rect(path, rect(x, y, w, h), radius * s_);
        Gdiplus::LinearGradientBrush brush(PointF(0.0f, (y - 1.0f) * s_), PointF(0.0f, (y + h + 1.0f) * s_), top,
                                           bottom);
        brush.SetWrapMode(Gdiplus::WrapModeTileFlipXY);
        g_.FillPath(&brush, &path);
    }

    void stroke(float x, float y, float w, float h, float radius, Color color, float thickness) {
        Gdiplus::GraphicsPath path;
        round_rect(path, rect(x, y, w, h), radius * s_);
        Gdiplus::Pen pen(color, thickness * s_);
        g_.DrawPath(&pen, &path);
    }

    /// Text in a box: one line cut with an ellipsis, or wrapped lines.
    void text(const std::wstring& value, float x, float y, float w, float h, float size, bool bold, Color color,
              Align align = Align::Left, bool wrap = false, bool top = false) {
        if (value.empty() || w <= 0.0f || h <= 0.0f) return;
        Gdiplus::Font font(face(), size * s_, bold ? Gdiplus::FontStyleBold : Gdiplus::FontStyleRegular,
                           Gdiplus::UnitPixel);
        Gdiplus::StringFormat format(Gdiplus::StringFormat::GenericTypographic());
        INT flags = format.GetFormatFlags() | Gdiplus::StringFormatFlagsMeasureTrailingSpaces;
        if (!wrap) flags |= Gdiplus::StringFormatFlagsNoWrap;
        flags |= Gdiplus::StringFormatFlagsLineLimit;
        format.SetFormatFlags(flags);
        format.SetTrimming(wrap ? Gdiplus::StringTrimmingEllipsisWord : Gdiplus::StringTrimmingEllipsisCharacter);
        format.SetAlignment(align == Align::Left     ? Gdiplus::StringAlignmentNear
                            : align == Align::Center ? Gdiplus::StringAlignmentCenter
                                                     : Gdiplus::StringAlignmentFar);
        format.SetLineAlignment(top ? Gdiplus::StringAlignmentNear : Gdiplus::StringAlignmentCenter);
        Gdiplus::SolidBrush brush(color);
        g_.DrawString(value.c_str(), static_cast<INT>(value.size()), &font, rect(x, y, w, h), &format, &brush);
    }

    /// The width one line of text takes.
    float measure(const std::wstring& value, float size, bool bold) {
        if (value.empty()) return 0.0f;
        Gdiplus::Font font(face(), size * s_, bold ? Gdiplus::FontStyleBold : Gdiplus::FontStyleRegular,
                           Gdiplus::UnitPixel);
        Gdiplus::StringFormat format(Gdiplus::StringFormat::GenericTypographic());
        format.SetFormatFlags(format.GetFormatFlags() | Gdiplus::StringFormatFlagsMeasureTrailingSpaces |
                              Gdiplus::StringFormatFlagsNoWrap);
        RectF box;
        g_.MeasureString(value.c_str(), static_cast<INT>(value.size()), &font, RectF(0, 0, 100000.0f, 1000.0f), &format,
                         &box);
        return box.Width / s_ + 0.5f;
    }

    /// The height wrapped text takes in a column `w` wide.
    float measure_wrapped(const std::wstring& value, float w, float size, bool bold) {
        if (value.empty()) return 0.0f;
        Gdiplus::Font font(face(), size * s_, bold ? Gdiplus::FontStyleBold : Gdiplus::FontStyleRegular,
                           Gdiplus::UnitPixel);
        Gdiplus::StringFormat format(Gdiplus::StringFormat::GenericTypographic());
        RectF box;
        g_.MeasureString(value.c_str(), static_cast<INT>(value.size()), &font, RectF(0, 0, w * s_, 100000.0f), &format,
                         &box);
        return box.Height / s_ + 1.0f;
    }

    /// A symbol by name, or the text itself when it is not a symbol's name.
    void glyph(const std::wstring& name, float x, float y, float w, float h, float size, Color color) {
        if (name.empty()) return;
        const wchar_t code = symbol(name);
        if (code != 0 && has_icons_) {
            Gdiplus::Font font(&icons_, size * s_, Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
            Gdiplus::StringFormat format(Gdiplus::StringFormat::GenericTypographic());
            format.SetAlignment(Gdiplus::StringAlignmentCenter);
            format.SetLineAlignment(Gdiplus::StringAlignmentCenter);
            Gdiplus::SolidBrush brush(color);
            const wchar_t one[2] = {code, 0};
            g_.DrawString(one, 1, &font, rect(x, y, w, h), &format, &brush);
            return;
        }
        // No such symbol (or no symbol font): the first letter stands in.
        std::wstring letters = code != 0 ? name.substr(0, 1) : name.substr(0, std::min<size_t>(name.size(), 2));
        if (code != 0 && !letters.empty()) letters[0] = static_cast<wchar_t>(std::towupper(letters[0]));
        text(letters, x, y, w, h, size * 0.86f, true, color, Align::Center);
    }

    /// A picture scaled to cover the box, with round corners.
    bool picture(const std::wstring& file, float x, float y, float w, float h, float radius) {
        Gdiplus::Bitmap* image = images_.get(file);
        if (!image) return false;
        const RectF box = rect(x, y, w, h);
        const float iw = static_cast<float>(image->GetWidth());
        const float ih = static_cast<float>(image->GetHeight());
        const float k = std::max(box.Width / iw, box.Height / ih);
        Gdiplus::TextureBrush brush(image, Gdiplus::WrapModeClamp);
        Gdiplus::Matrix place(k, 0.0f, 0.0f, k, box.X + (box.Width - iw * k) / 2.0f,
                              box.Y + (box.Height - ih * k) / 2.0f);
        brush.SetTransform(&place);
        Gdiplus::GraphicsPath path;
        round_rect(path, box, radius * s_);
        g_.FillPath(&brush, &path);
        return true;
    }

    /// A picture, or where there is none a tile of `color` with a symbol.
    void art(const std::wstring& file, const std::wstring& symbol_name, Rgb color, float x, float y, float w, float h,
             float radius, float glyph_size) {
        if (picture(file, x, y, w, h, radius)) return;
        fill_gradient(x, y, w, h, radius, col(mix(color, 0xFFFFFF, 0.16)), col(mix(color, 0x000000, 0.22)));
        glyph(symbol_name, x, y, w, h, glyph_size, col(on(color), 235));
    }

    void clip(float x, float y, float w, float h) { g_.SetClip(rect(x, y, w, h)); }
    void unclip() { g_.ResetClip(); }

private:
    const Gdiplus::FontFamily* face() {
        if (family_.IsAvailable()) return &family_;
        return Gdiplus::FontFamily::GenericSansSerif();
    }

    Gdiplus::Graphics& g_;
    const PhoneTheme& theme_;
    const PhonePalette& p_;
    Images& images_;
    float s_;
    float w_;
    float h_;
    Gdiplus::FontFamily family_;
    Gdiplus::FontFamily icons_;
    bool has_icons_ = false;
};

constexpr float kStatusBar = 36.0f;
constexpr float kFooter = 46.0f;  // the hint and the home bar

void status_bar(Painter& p, const PhoneTheme& theme, Rgb ink) {
    if (theme.clock) {
        SYSTEMTIME now{};
        GetLocalTime(&now);
        wchar_t clock[16];
        swprintf(clock, 16, L"%02u:%02u", static_cast<unsigned>(now.wHour), static_cast<unsigned>(now.wMinute));
        p.text(clock, 24.0f, 8.0f, 80.0f, 24.0f, 13.5f, true, col(ink));
    }
    // Signal and battery, drawn: no font needed.
    const float right = p.width() - 24.0f;
    p.stroke(right - 24.0f, 14.5f, 22.0f, 11.0f, 3.2f, col(ink, 150), 1.1f);
    p.fill(right - 22.0f, 16.5f, 14.0f, 7.0f, 1.6f, col(ink));
    p.fill(right + 0.2f, 18.0f, 1.8f, 4.0f, 0.9f, col(ink, 150));
    for (int bar = 0; bar < 4; ++bar) {
        const float height = 4.0f + 2.4f * static_cast<float>(bar);
        p.fill(right - 52.0f + 5.0f * static_cast<float>(bar), 25.5f - height, 3.2f, height, 1.0f,
               col(ink, bar < 3 ? 255 : 110));
    }
}

void footer(Painter& p, const PhoneView& view, Rgb ink) {
    p.text(view.hint, 12.0f, p.height() - 40.0f, p.width() - 24.0f, 18.0f, 10.5f, false, col(ink, 150), Align::Center);
    p.fill(p.width() / 2.0f - 56.0f, p.height() - 14.0f, 112.0f, 4.5f, 2.25f, col(ink, 120));
}

void pill(Painter& p, const std::wstring& value, float right, float y, Rgb ground, int ground_alpha, Rgb ink) {
    if (value.empty()) return;
    const float w = p.measure(value, 12.5f, true) + 22.0f;
    p.fill(right - w, y, w, 26.0f, 13.0f, col(ground, ground_alpha));
    p.text(value, right - w, y, w, 26.0f, 12.5f, true, col(ink), Align::Center);
}

void button(Painter& p, const PhoneButton& b, float x, float y, float w, float h, Rgb accent) {
    const PhonePalette& c = p.palette();
    const int alpha = b.dim ? 110 : 255;
    if (b.primary) {
        p.fill(x, y, w, h, h / 2.0f, col(accent, alpha));
        p.text(b.label, x + 12.0f, y, w - 24.0f, h, 14.5f, true, col(on(accent), alpha), Align::Center);
    } else {
        p.fill(x, y, w, h, h / 2.0f, col(c.surface, 255));
        p.stroke(x, y, w, h, h / 2.0f, col(c.line), 1.0f);
        p.text(b.label, x + 12.0f, y, w - 24.0f, h, 14.5f, true, col(c.text, alpha), Align::Center);
    }
    if (b.selected) p.stroke(x - 3.5f, y - 3.5f, w + 7.0f, h + 7.0f, h / 2.0f + 3.5f, col(c.text), 2.2f);
}

/// The top of an app's screens. Returns where the content starts.
float app_header(Painter& p, const PhoneTheme& theme, const PhoneView& view, Rgb accent, bool large) {
    const float bottom = kStatusBar + (large ? (view.subtitle.empty() ? 62.0f : 80.0f) : 50.0f);
    p.fill_gradient(0.0f, 0.0f, p.width(), bottom, 0.0f, col(mix(accent, 0xFFFFFF, 0.08)),
                    col(mix(accent, 0x000000, 0.18)));
    const Rgb ink = on(accent);
    status_bar(p, theme, ink);
    float x = 18.0f;
    const float row = kStatusBar + (large ? 6.0f : 4.0f);
    const float row_h = large ? 40.0f : 36.0f;
    if (!large) {
        p.glyph(L"back", x - 6.0f, row, 24.0f, row_h, 15.0f, col(ink, 220));
        x += 20.0f;
    }
    if (!view.icon.empty() && p.picture(view.icon, x, row + (row_h - 30.0f) / 2.0f, 30.0f, 30.0f, 8.0f)) {
        x += 40.0f;
    } else if (!view.glyph.empty()) {
        p.glyph(view.glyph, x, row, 30.0f, row_h, large ? 22.0f : 18.0f, col(ink));
        x += 38.0f;
    }
    const float pill_w = view.balance.empty() ? 0.0f : p.measure(view.balance, 12.5f, true) + 34.0f;
    p.text(view.title, x, row, p.width() - x - 12.0f - pill_w, row_h, large ? 21.0f : 16.0f, true, col(ink));
    pill(p, view.balance, p.width() - 14.0f, row + (row_h - 26.0f) / 2.0f, ink, 44, ink);
    if (large && !view.subtitle.empty()) {
        p.text(view.subtitle, 18.0f, row + row_h - 2.0f, p.width() - 36.0f, 22.0f, 12.5f, false, col(ink, 215));
    }
    return bottom;
}

/// The top of a web page: the browser's address bar, then the site's banner.
float web_header(Painter& p, const PhoneTheme& theme, const PhoneView& view, Rgb accent, bool large) {
    const PhonePalette& c = p.palette();
    status_bar(p, theme, c.text);
    const float bar_y = kStatusBar + 2.0f;
    p.fill(12.0f, bar_y, p.width() - 24.0f, 34.0f, 17.0f, col(c.surface));
    p.stroke(12.0f, bar_y, p.width() - 24.0f, 34.0f, 17.0f, col(c.line), 1.0f);
    p.glyph(L"lock", 22.0f, bar_y, 20.0f, 34.0f, 11.5f, col(c.text_dim));
    p.text(view.address, 44.0f, bar_y, p.width() - 92.0f, 34.0f, 12.5f, false, col(c.text_dim));
    p.glyph(L"globe", p.width() - 44.0f, bar_y, 20.0f, 34.0f, 12.5f, col(c.text_dim));
    float y = bar_y + 44.0f;
    if (!large) {
        // Inside the site: a slim bar with its name.
        p.fill(12.0f, y, p.width() - 24.0f, 40.0f, 12.0f, col(accent));
        const Rgb ink = on(accent);
        p.glyph(L"back", 16.0f, y, 24.0f, 40.0f, 14.0f, col(ink, 220));
        const float pill_w = view.balance.empty() ? 0.0f : p.measure(view.balance, 12.5f, true) + 34.0f;
        p.text(view.title, 42.0f, y, p.width() - 66.0f - pill_w, 40.0f, 15.0f, true, col(ink));
        pill(p, view.balance, p.width() - 20.0f, y + 7.0f, ink, 44, ink);
        return y + 40.0f;
    }
    const float banner_h = view.subtitle.empty() ? 76.0f : 92.0f;
    p.fill_gradient(12.0f, y, p.width() - 24.0f, banner_h, 16.0f, col(mix(accent, 0xFFFFFF, 0.10)),
                    col(mix(accent, 0x000000, 0.20)));
    const Rgb ink = on(accent);
    float x = 28.0f;
    if (!view.icon.empty() && p.picture(view.icon, x, y + 16.0f, 34.0f, 34.0f, 9.0f)) {
        x += 44.0f;
    } else if (!view.glyph.empty()) {
        p.glyph(view.glyph, x - 2.0f, y + 14.0f, 34.0f, 38.0f, 24.0f, col(ink));
        x += 42.0f;
    }
    const float pill_w = view.balance.empty() ? 0.0f : p.measure(view.balance, 12.5f, true) + 34.0f;
    p.text(view.title, x, y + 12.0f, p.width() - x - 22.0f - pill_w, 40.0f, 21.0f, true, col(ink));
    pill(p, view.balance, p.width() - 24.0f, y + 19.0f, ink, 44, ink);
    if (!view.subtitle.empty()) {
        p.text(view.subtitle, 28.0f, y + 54.0f, p.width() - 56.0f, 24.0f, 12.5f, false, col(ink, 220));
    }
    return y + banner_h;
}

void paint_home(Painter& p, const PhoneTheme& theme, const PhoneView& view) {
    const PhonePalette& c = p.palette();
    const Rgb accent = view.accent ? view.accent : theme.accent;
    if (!p.picture(theme.wallpaper, 0.0f, 0.0f, p.width(), p.height(), 0.0f)) {
        p.fill_gradient(0.0f, 0.0f, p.width(), p.height(), 0.0f, col(mix(accent, c.screen, 0.45)), col(c.screen));
        p.fill_gradient(0.0f, p.height() * 0.45f, p.width(), p.height() * 0.55f, 0.0f, col(c.screen, 0), col(c.screen));
    }
    status_bar(p, theme, c.text);
    p.text(view.title, 24.0f, 58.0f, p.width() - 48.0f, 40.0f, 29.0f, true, col(c.text));
    p.text(view.subtitle, 24.0f, 98.0f, p.width() - 48.0f, 22.0f, 13.5f, false, col(c.text, 200));

    const int columns = std::max(2, theme.columns);
    const float side = 16.0f;
    const float cell = (p.width() - side * 2.0f) / static_cast<float>(columns);
    const float icon = std::min(68.0f, cell - 30.0f);
    const float row_h = icon + 46.0f;
    const float top = 146.0f;
    const float bottom = p.height() - kFooter;
    // Rows scroll so the chosen app stays on screen.
    int selected = 0;
    for (size_t k = 0; k < view.tiles.size(); ++k) {
        if (view.tiles[k].selected) selected = static_cast<int>(k);
    }
    const int rows_shown = std::max(1, static_cast<int>((bottom - top) / row_h));
    const int rows = (static_cast<int>(view.tiles.size()) + columns - 1) / columns;
    const int first_row = std::clamp(selected / columns - rows_shown + 1, 0, std::max(0, rows - rows_shown));

    for (size_t k = 0; k < view.tiles.size(); ++k) {
        const PhoneTile& tile = view.tiles[k];
        const int row = static_cast<int>(k) / columns - first_row;
        if (row < 0 || row >= rows_shown) continue;
        const float cx = side + cell * (static_cast<float>(static_cast<int>(k) % columns) + 0.5f);
        const float y = top + row_h * static_cast<float>(row);
        const float x = cx - icon / 2.0f;
        if (tile.selected) {
            p.fill(cx - cell / 2.0f + 4.0f, y - 8.0f, cell - 8.0f, row_h - 6.0f, 20.0f, col(c.text, 30));
        }
        const Rgb color = tile.color ? tile.color : accent;
        p.art(tile.icon, tile.glyph.empty() ? tile.label : tile.glyph, color, x, y, icon, icon, icon * 0.27f,
              icon * 0.46f);
        if (tile.selected)
            p.stroke(x - 3.0f, y - 3.0f, icon + 6.0f, icon + 6.0f, icon * 0.27f + 3.0f, col(c.text), 2.2f);
        if (!tile.badge.empty()) {
            const float bw = std::max(20.0f, p.measure(tile.badge, 10.5f, true) + 12.0f);
            p.fill(x + icon - bw + 7.0f, y - 7.0f, bw, 20.0f, 10.0f, col(theme.bad));
            p.text(tile.badge, x + icon - bw + 7.0f, y - 7.0f, bw, 20.0f, 10.5f, true, col(0xFFFFFF), Align::Center);
        }
        p.text(tile.label, cx - cell / 2.0f + 4.0f, y + icon + 6.0f, cell - 8.0f, 20.0f, 12.0f, tile.selected,
               col(c.text, tile.selected ? 255 : 220), Align::Center);
    }
    footer(p, view, c.text);
}

void paint_tabs(Painter& p, const PhoneView& view, Rgb accent, float y) {
    const PhonePalette& c = p.palette();
    std::vector<float> widths;
    float total = 0.0f;
    for (const std::wstring& tab : view.tabs) {
        widths.push_back(p.measure(tab, 12.5f, true) + 26.0f);
        total += widths.back() + 8.0f;
    }
    // The row slides so the chosen tab is in view.
    float chosen_left = 0.0f;
    for (int k = 0; k < view.tab && k < static_cast<int>(widths.size()); ++k)
        chosen_left += widths[static_cast<size_t>(k)] + 8.0f;
    const float room = p.width() - 24.0f;
    float shift = 0.0f;
    if (total - 8.0f > room && view.tab >= 0 && view.tab < static_cast<int>(widths.size())) {
        shift =
            std::clamp(chosen_left - (room - widths[static_cast<size_t>(view.tab)]) / 2.0f, 0.0f, total - 8.0f - room);
    }
    p.clip(0.0f, y - 2.0f, p.width(), 36.0f);
    float x = 12.0f - shift;
    for (size_t k = 0; k < view.tabs.size(); ++k) {
        const bool chosen = static_cast<int>(k) == view.tab;
        p.fill(x, y, widths[k], 30.0f, 15.0f, col(chosen ? accent : c.surface));
        if (!chosen) p.stroke(x, y, widths[k], 30.0f, 15.0f, col(c.line), 1.0f);
        p.text(view.tabs[k], x, y, widths[k], 30.0f, 12.5f, true, col(chosen ? on(accent) : c.text_dim), Align::Center);
        x += widths[k] + 8.0f;
    }
    p.unclip();
}

/// A card with a picture, a plain line, or a line with a second line under it.
float card_height(const PhoneCard& card) {
    if (!card.compact) return 84.0f;
    return card.subtitle.empty() ? 44.0f : 60.0f;
}

void paint_list(Painter& p, const PhoneTheme& theme, const PhoneView& view) {
    const PhonePalette& c = p.palette();
    const Rgb accent = view.accent ? view.accent : theme.accent;
    p.fill(0.0f, 0.0f, p.width(), p.height(), 0.0f, col(c.screen));
    float y = view.chrome == PhoneView::Chrome::Web ? web_header(p, theme, view, accent, true)
                                                    : app_header(p, theme, view, accent, true);
    y += 12.0f;
    if (view.tabs.size() > 1) {
        paint_tabs(p, view, accent, y);
        y += 42.0f;
    }
    const float bottom = p.height() - kFooter;
    const float room = bottom - y;
    if (view.cards.empty()) {
        p.text(view.empty, 24.0f, y, p.width() - 48.0f, std::min(room, 120.0f), 13.5f, false, col(c.text_dim),
               Align::Center, true);
        footer(p, view, c.text);
        return;
    }
    // Where each card is, and how far the list is scrolled.
    std::vector<float> tops;
    float total = 0.0f;
    float chosen_top = 0.0f;
    float chosen_h = 0.0f;
    for (const PhoneCard& card : view.cards) {
        const float h = card_height(card);
        tops.push_back(total);
        if (card.selected) {
            chosen_top = total;
            chosen_h = h;
        }
        total += h + 8.0f;
    }
    total -= 8.0f;
    const float scroll = total > room ? std::clamp(chosen_top - (room - chosen_h) / 2.0f, 0.0f, total - room) : 0.0f;

    p.clip(0.0f, y, p.width(), room);
    for (size_t k = 0; k < view.cards.size(); ++k) {
        const PhoneCard& card = view.cards[k];
        const float h = card_height(card);
        const float top = y + tops[k] - scroll;
        if (top + h < y || top > bottom) continue;
        const float x = 12.0f;
        const float w = p.width() - 24.0f;
        const int alpha = card.dim ? 120 : 255;
        p.fill(x, top, w, h, card.compact ? 12.0f : 18.0f, col(card.selected ? c.surface_selected : c.surface));
        if (card.selected) {
            p.stroke(x + 1.0f, top + 1.0f, w - 2.0f, h - 2.0f, card.compact ? 11.0f : 17.0f, col(accent), 2.0f);
        } else if (view.chrome == PhoneView::Chrome::Web) {
            p.stroke(x + 0.5f, top + 0.5f, w - 1.0f, h - 1.0f, card.compact ? 12.0f : 18.0f, col(c.line), 1.0f);
        }
        const float right_w =
            card.right.empty() ? 0.0f : p.measure(card.right, card.compact ? 12.5f : 14.0f, true) + 2.0f;
        const Rgb right_ink = card.good ? theme.good : (card.compact ? c.text_dim : c.text);
        if (card.compact) {
            const float left_room = w - 28.0f - (right_w > 0.0f ? std::min(right_w, w * 0.6f) + 10.0f : 0.0f);
            if (card.subtitle.empty()) {
                p.text(card.title, x + 14.0f, top, left_room, h, 13.0f, false, col(card.dim ? c.text_dim : c.text));
            } else {
                p.text(card.title, x + 14.0f, top + 9.0f, left_room, 20.0f, 13.0f, true, col(c.text));
                p.text(card.subtitle, x + 14.0f, top + 30.0f, w - 28.0f, 20.0f, 11.5f, false, col(c.text_dim));
            }
            p.text(card.right, x + 14.0f + left_room + 10.0f, top, w - 38.0f - left_room, h, 12.5f, true,
                   col(right_ink, alpha), Align::Right);
            continue;
        }
        const Rgb color = card.color ? card.color : accent;
        p.art(card.image, card.glyph, color, x + 10.0f, top + 10.0f, 64.0f, 64.0f, 13.0f, 28.0f);
        const float text_x = x + 86.0f;
        const float text_w = w - 86.0f - 14.0f;
        p.text(card.title, text_x, top + 13.0f, text_w, 22.0f, 15.0f, true, col(c.text, alpha));
        p.text(card.subtitle, text_x, top + 34.0f, text_w, 18.0f, 12.0f, false, col(c.text_dim, alpha));
        p.text(card.right, text_x, top + 54.0f, text_w, 20.0f, 14.0f, true,
               col(card.good ? theme.good : accent, alpha));
    }
    p.unclip();
    if (total > room) {
        const float track = room - 8.0f;
        const float thumb = std::max(24.0f, track * room / total);
        const float at = y + 4.0f + (track - thumb) * (scroll / (total - room));
        p.fill(p.width() - 6.0f, at, 3.0f, thumb, 1.5f, col(c.text, 70));
    }
    footer(p, view, c.text);
}

void paint_detail(Painter& p, const PhoneTheme& theme, const PhoneView& view) {
    const PhonePalette& c = p.palette();
    const Rgb accent = view.accent ? view.accent : theme.accent;
    p.fill(0.0f, 0.0f, p.width(), p.height(), 0.0f, col(c.screen));
    float y = view.chrome == PhoneView::Chrome::Web ? web_header(p, theme, view, accent, false)
                                                    : app_header(p, theme, view, accent, false);
    y += 12.0f;
    const PhoneCard& hero = view.hero;
    const Rgb color = hero.color ? hero.color : accent;
    p.art(hero.image, hero.glyph, color, 12.0f, y, p.width() - 24.0f, 178.0f, 20.0f, 78.0f);
    y += 190.0f;
    p.text(hero.title, 18.0f, y, p.width() - 36.0f, 30.0f, 21.0f, true, col(c.text));
    y += 30.0f;
    if (!hero.subtitle.empty()) {
        p.text(hero.subtitle, 18.0f, y, p.width() - 36.0f, 20.0f, 12.5f, false, col(c.text_dim));
        y += 22.0f;
    }
    p.text(hero.right, 18.0f, y, p.width() - 36.0f, 28.0f, 18.0f, true, col(hero.good ? theme.good : accent));
    y += 34.0f;

    // The buttons stand at the bottom; the text takes what is between.
    float buttons_top = p.height() - kFooter - 6.0f;
    for (size_t k = view.buttons.size(); k-- > 0;) {
        buttons_top -= 46.0f;
        button(p, view.buttons[k], 16.0f, buttons_top, p.width() - 32.0f, 46.0f, accent);
        buttons_top -= 10.0f;
    }
    if (!view.note.empty()) {
        const float note_h = std::min(54.0f, p.measure_wrapped(view.note, p.width() - 40.0f, 12.0f, false) + 4.0f);
        buttons_top -= note_h;
        p.text(view.note, 20.0f, buttons_top, p.width() - 40.0f, note_h, 12.0f, false,
               col(view.note_bad ? theme.bad : c.text_dim), Align::Center, true);
        buttons_top -= 6.0f;
    }
    if (buttons_top - y > 16.0f) {
        p.text(view.body, 18.0f, y, p.width() - 36.0f, buttons_top - y, 13.0f, false, col(c.text_dim), Align::Left,
               true, true);
    }
    footer(p, view, c.text);
}

void paint_sheet(Painter& p, const PhoneTheme& theme, const PhoneView& view) {
    const PhonePalette& c = p.palette();
    const Rgb accent = view.accent ? view.accent : theme.accent;
    p.fill(0.0f, 0.0f, p.width(), p.height(), 0.0f, Color(150, 0, 0, 0));
    const float text_h =
        view.sheet_text.empty()
            ? 0.0f
            : std::min(120.0f, p.measure_wrapped(view.sheet_text, p.width() - 48.0f, 13.5f, false) + 6.0f);
    const float buttons_h = static_cast<float>(view.sheet_buttons.size()) * 56.0f;
    const float h = 30.0f + 34.0f + text_h + 14.0f + buttons_h + 30.0f;
    const float top = p.height() - h;
    p.fill(0.0f, top, p.width(), h + 40.0f, 28.0f, col(c.surface));
    p.stroke(0.5f, top + 0.5f, p.width() - 1.0f, h + 40.0f, 28.0f, col(c.line), 1.0f);
    p.fill(p.width() / 2.0f - 20.0f, top + 10.0f, 40.0f, 4.5f, 2.25f, col(c.text_dim, 140));
    float y = top + 28.0f;
    p.text(view.sheet_title, 24.0f, y, p.width() - 48.0f, 30.0f, 18.0f, true, col(c.text));
    y += 34.0f;
    if (text_h > 0.0f) {
        p.text(view.sheet_text, 24.0f, y, p.width() - 48.0f, text_h, 13.5f, false, col(c.text_dim), Align::Left, true,
               true);
        y += text_h;
    }
    y += 14.0f;
    for (const PhoneButton& b : view.sheet_buttons) {
        button(p, b, 20.0f, y, p.width() - 40.0f, 46.0f, accent);
        y += 56.0f;
    }
}

void paint_toast(Painter& p, const PhoneTheme& theme, const PhoneView& view) {
    const bool web = view.chrome == PhoneView::Chrome::Web && view.screen != PhoneView::Screen::Home;
    const Rgb ground = web ? 0x1C1F29 : 0x2A2E3C;
    const float w = p.width() - 20.0f;
    const float text_h = std::min(58.0f, p.measure_wrapped(view.toast, w - 44.0f, 13.0f, true) + 2.0f);
    const float h = std::max(44.0f, text_h + 22.0f);
    const float y = kStatusBar + 4.0f;
    p.fill(10.0f, y + 3.0f, w, h, 16.0f, Color(70, 0, 0, 0));
    p.fill(10.0f, y, w, h, 16.0f, col(ground, 248));
    p.stroke(10.5f, y + 0.5f, w - 1.0f, h - 1.0f, 16.0f, Color(40, 255, 255, 255), 1.0f);
    p.fill(22.0f, y + h / 2.0f - 5.0f, 10.0f, 10.0f, 5.0f, col(view.toast_bad ? theme.bad : theme.good));
    p.text(view.toast, 42.0f, y, w - 44.0f, h, 13.0f, true, col(0xF3F4F8), Align::Left, true);
}

/// Room around the body for its shadow, in units of a phone at scale 1.
constexpr float kPad = 30.0f;

SIZE surface_size(const PhoneTheme& theme, float s) {
    return SIZE{static_cast<LONG>(std::ceil((static_cast<float>(theme.width) + kPad * 2.0f) * s)),
                static_cast<LONG>(std::ceil((static_cast<float>(theme.height) + kPad * 2.0f) * s))};
}

/// The whole phone onto a surface of surface_size(): shadow, body, screen.
void paint_phone(Gdiplus::Graphics& g, const PhoneView& view, const PhoneTheme& theme, Images& images, float s) {
    g.SetSmoothingMode(Gdiplus::SmoothingModeAntiAlias);
    g.SetPixelOffsetMode(Gdiplus::PixelOffsetModeHalf);
    g.Clear(Color(0, 0, 0, 0));

    const float w = static_cast<float>(theme.width);
    const float h = static_cast<float>(theme.height);
    const float corner = static_cast<float>(theme.corner);
    const float bezel = static_cast<float>(theme.bezel);
    const RectF body((kPad)*s, (kPad)*s, w * s, h * s);

    if (theme.shadow) {
        for (int k = 12; k >= 1; --k) {
            const float grow = static_cast<float>(k) * 2.0f * s;
            Gdiplus::GraphicsPath path;
            round_rect(
                path,
                RectF(body.X - grow, body.Y - grow + 8.0f * s, body.Width + grow * 2.0f, body.Height + grow * 2.0f),
                corner * s + grow);
            Gdiplus::SolidBrush brush(Color(static_cast<BYTE>(4 + (12 - k)), 0, 0, 0));
            g.FillPath(&brush, &path);
        }
    }
    {
        Gdiplus::GraphicsPath path;
        round_rect(path, body, corner * s);
        Gdiplus::LinearGradientBrush brush(PointF(body.X, body.Y - 1.0f),
                                           PointF(body.X + body.Width, body.Y + body.Height + 1.0f),
                                           col(mix(theme.body, 0xFFFFFF, 0.10)), col(theme.body));
        g.FillPath(&brush, &path);
        Gdiplus::Pen edge(col(theme.body_edge), 1.4f * s);
        g.DrawPath(&edge, &path);
    }

    // The screen is drawn flat on its own, then set into the body through a
    // round-cornered brush: that keeps its corners smooth.
    const float sw = w - bezel * 2.0f;
    const float sh = h - bezel * 2.0f;
    const INT pixel_w = std::max(1, static_cast<INT>(std::lround(sw * s)));
    const INT pixel_h = std::max(1, static_cast<INT>(std::lround(sh * s)));
    Gdiplus::Bitmap screen(pixel_w, pixel_h, PixelFormat32bppPARGB);
    {
        Gdiplus::Graphics sg(&screen);
        sg.SetSmoothingMode(Gdiplus::SmoothingModeAntiAlias);
        sg.SetPixelOffsetMode(Gdiplus::PixelOffsetModeHalf);
        sg.SetTextRenderingHint(Gdiplus::TextRenderingHintAntiAlias);
        sg.SetInterpolationMode(Gdiplus::InterpolationModeHighQualityBicubic);
        const bool web = view.chrome == PhoneView::Chrome::Web && view.screen != PhoneView::Screen::Home;
        Painter p(sg, theme, web ? theme.light : theme.dark, images, s, sw, sh);
        switch (view.screen) {
            case PhoneView::Screen::Home: paint_home(p, theme, view); break;
            case PhoneView::Screen::List: paint_list(p, theme, view); break;
            case PhoneView::Screen::Detail: paint_detail(p, theme, view); break;
        }
        if (view.sheet) paint_sheet(p, theme, view);
        if (!view.toast.empty()) paint_toast(p, theme, view);
    }
    const float sx = body.X + bezel * s;
    const float sy = body.Y + bezel * s;
    Gdiplus::TextureBrush brush(&screen, Gdiplus::WrapModeClamp);
    brush.TranslateTransform(sx, sy);
    Gdiplus::GraphicsPath path;
    round_rect(path, RectF(sx, sy, static_cast<float>(pixel_w), static_cast<float>(pixel_h)),
               std::max(0.0f, corner - bezel) * s);
    g.FillPath(&brush, &path);
}

bool encoder_for(const wchar_t* mime, CLSID& out) {
    UINT count = 0;
    UINT bytes = 0;
    if (Gdiplus::GetImageEncodersSize(&count, &bytes) != Gdiplus::Ok || bytes == 0) return false;
    std::vector<BYTE> buffer(bytes);
    auto* codecs = reinterpret_cast<Gdiplus::ImageCodecInfo*>(buffer.data());
    if (Gdiplus::GetImageEncoders(count, bytes, codecs) != Gdiplus::Ok) return false;
    for (UINT k = 0; k < count; ++k) {
        if (std::wcscmp(codecs[k].MimeType, mime) == 0) {
            out = codecs[k].Clsid;
            return true;
        }
    }
    return false;
}

const wchar_t kPhoneClass[] = L"VmodPhoneWindow";
const wchar_t kDimClass[] = L"VmodPhoneDim";
const wchar_t kPromptClass[] = L"VmodPromptWindow";

double ease(double t) {
    t = std::clamp(t, 0.0, 1.0);
    return 1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t);
}

/// A window class stays registered when its DLL is unloaded, and its window
/// procedure then points at code that is gone: the next build of the mod,
/// mapped where the last one was, would get that class back for its window.
/// So a class goes with its last window (while another window of the class
/// is left, this fails and changes nothing).
void forget_class(const wchar_t* name, HINSTANCE instance) {
    if (instance) UnregisterClassW(name, instance);
}

}  // namespace

void shutdown_drawing() {
    std::lock_guard<std::mutex> lock(g_gdiplus_mutex);
    if (g_gdiplus_on) Gdiplus::GdiplusShutdown(g_gdiplus_token);
    g_gdiplus_on = false;
    g_gdiplus_token = 0;
    g_gdiplus_closed = true;
}

// ---- the window ------------------------------------------------------------

struct PhoneOverlay::Impl {
    HWND hwnd = nullptr;
    HINSTANCE instance = nullptr;  // whose window classes these are
    PhoneTheme theme;
    std::unique_ptr<Images> images;

    // What is drawn right now.
    HDC dc = nullptr;
    HBITMAP bitmap = nullptr;
    HGDIOBJ old_bitmap = nullptr;
    void* bits = nullptr;
    SIZE size{0, 0};
    PhoneView drawn;
    bool has_drawn = false;
    float drawn_scale = 0.0f;
    int drawn_minute = -1;

    double progress = 0.0;  // 0 away, 1 in place
    ULONGLONG last = 0;
    bool on_screen = false;

    // The game's picture goes darker behind the open phone (the theme's "dim").
    HWND dim = nullptr;
    bool dim_on = false;
    int dim_alpha = -1;
    RECT dim_rect{};

    static LRESULT CALLBACK wndproc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
        if (message == WM_MOUSEACTIVATE) return MA_NOACTIVATE;
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }

    void release_surface() {
        if (dc) {
            if (old_bitmap) SelectObject(dc, old_bitmap);
            DeleteDC(dc);
        }
        if (bitmap) DeleteObject(bitmap);
        dc = nullptr;
        bitmap = nullptr;
        old_bitmap = nullptr;
        bits = nullptr;
        size = SIZE{0, 0};
    }

    bool make_surface(SIZE wanted) {
        if (dc && wanted.cx == size.cx && wanted.cy == size.cy) return true;
        release_surface();
        HDC screen = GetDC(nullptr);
        dc = CreateCompatibleDC(screen);
        ReleaseDC(nullptr, screen);
        if (!dc) return false;
        BITMAPINFO info{};
        info.bmiHeader.biSize = sizeof info.bmiHeader;
        info.bmiHeader.biWidth = wanted.cx;
        info.bmiHeader.biHeight = -wanted.cy;  // top-down
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &bits, nullptr, 0);
        if (!bitmap || !bits) {
            release_surface();
            return false;
        }
        old_bitmap = SelectObject(dc, bitmap);
        size = wanted;
        return true;
    }

    void draw(const PhoneView& view, float s) {
        if (!make_surface(surface_size(theme, s))) return;
        Gdiplus::Bitmap surface(size.cx, size.cy, size.cx * 4, PixelFormat32bppPARGB, static_cast<BYTE*>(bits));
        Gdiplus::Graphics g(&surface);
        paint_phone(g, view, theme, *images, s);
        g.Flush();
    }
};

PhoneOverlay::PhoneOverlay() : impl_(std::make_unique<Impl>()) {}
PhoneOverlay::~PhoneOverlay() { destroy(); }

bool PhoneOverlay::create(HINSTANCE instance, const PhoneTheme& theme, const fs::path& assets) {
    if (!ensure_gdiplus()) return false;
    impl_->theme = theme;
    impl_->instance = instance;
    impl_->images = std::make_unique<Images>(assets);
    WNDCLASSEXW wc{};
    wc.cbSize = sizeof wc;
    wc.lpfnWndProc = Impl::wndproc;
    wc.hInstance = instance;
    wc.lpszClassName = kPhoneClass;
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    RegisterClassExW(&wc);  // fails harmlessly when another mod registered it
    impl_->hwnd =
        CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                        kPhoneClass, L"", WS_POPUP, 0, 0, 16, 16, nullptr, nullptr, instance, nullptr);
    if (impl_->hwnd && theme.dim > 0) {
        WNDCLASSEXW dim{};
        dim.cbSize = sizeof dim;
        dim.lpfnWndProc = Impl::wndproc;
        dim.hInstance = instance;
        dim.lpszClassName = kDimClass;
        dim.hbrBackground = static_cast<HBRUSH>(GetStockObject(BLACK_BRUSH));
        RegisterClassExW(&dim);
        impl_->dim =
            CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                            kDimClass, L"", WS_POPUP, 0, 0, 16, 16, nullptr, nullptr, instance, nullptr);
    }
    return impl_->hwnd != nullptr;
}

void PhoneOverlay::destroy() {
    if (!impl_) return;
    if (impl_->dim) DestroyWindow(impl_->dim);
    impl_->dim = nullptr;
    impl_->dim_on = false;
    if (impl_->hwnd) DestroyWindow(impl_->hwnd);
    impl_->hwnd = nullptr;
    forget_class(kDimClass, impl_->instance);
    forget_class(kPhoneClass, impl_->instance);
    impl_->instance = nullptr;
    impl_->release_surface();
    impl_->images.reset();
    impl_->on_screen = false;
}

bool PhoneOverlay::visible() const { return impl_->on_screen; }

void PhoneOverlay::update(const PhoneView& view, bool open) {
    Impl& m = *impl_;
    if (!m.hwnd) return;
    const ULONGLONG now = GetTickCount64();
    const double dt = m.last ? static_cast<double>(now - m.last) : 0.0;
    m.last = now;

    // The phone belongs to the game's window: shown only over it, only while
    // it is the window in front, and never before the layer has taken that
    // window for the game's picture (`game_window_settled`).
    HWND game = find_game_window(m.hwnd);
    RECT client{};
    const bool have_game = game && GetClientRect(game, &client) && client.bottom > 0 && client.right > 0;
    const bool wanted = open && have_game && GetForegroundWindow() == game && game_window_settled(game);

    if (!m.theme.animate) {
        m.progress = wanted ? 1.0 : 0.0;
    } else if (wanted) {
        m.progress = std::min(1.0, m.progress + dt / 220.0);
    } else {
        m.progress = std::max(0.0, m.progress - dt / 160.0);
    }
    if (m.progress <= 0.0 || !have_game) {
        if (m.on_screen) ShowWindow(m.hwnd, SW_HIDE);
        if (m.dim_on) ShowWindow(m.dim, SW_HIDE);
        m.on_screen = false;
        m.dim_on = false;
        m.dim_alpha = -1;
        m.progress = 0.0;
        return;
    }

    // Sizes follow the game's window; a small window gets a smaller phone.
    const double window_scale = static_cast<double>(client.bottom) / 1080.0;
    const double fit = static_cast<double>(client.bottom) / (static_cast<double>(m.theme.height) + 24.0);
    const float s = static_cast<float>(std::clamp(std::min(window_scale * m.theme.scale, fit), 0.35, 4.0));

    SYSTEMTIME time{};
    GetLocalTime(&time);
    const int minute = m.theme.clock ? time.wHour * 60 + time.wMinute : 0;
    if (wanted && (!m.has_drawn || !(m.drawn == view) || m.drawn_scale != s || m.drawn_minute != minute)) {
        m.draw(view, s);
        m.drawn = view;
        m.has_drawn = true;
        m.drawn_scale = s;
        m.drawn_minute = minute;
    }
    if (!m.dc) return;

    const float pad = kPad * m.drawn_scale;
    const double body_w = m.theme.width * static_cast<double>(m.drawn_scale);
    const double body_h = m.theme.height * static_cast<double>(m.drawn_scale);
    const double mx = m.theme.margin_x * static_cast<double>(m.drawn_scale);
    const double my = m.theme.margin_y * static_cast<double>(m.drawn_scale);
    double x = 0.0;
    double y = 0.0;
    const std::string& anchor = m.theme.anchor;
    if (anchor == "center") {
        x = (client.right - body_w) / 2.0;
        y = (client.bottom - body_h) / 2.0;
    } else {
        const bool left = anchor.find("left") != std::string::npos;
        const bool bottom = anchor.find("bottom") != std::string::npos;
        x = left ? mx : client.right - mx - body_w;
        y = bottom ? client.bottom - my - body_h : (client.bottom - body_h) / 2.0;
    }
    const double eased = ease(m.progress);
    y += (1.0 - eased) * body_h * 0.22;  // it rises into place

    POINT origin{0, 0};
    ClientToScreen(game, &origin);
    POINT at{origin.x + static_cast<LONG>(std::lround(x - pad)), origin.y + static_cast<LONG>(std::lround(y - pad))};
    POINT zero{0, 0};
    BLENDFUNCTION blend{};
    blend.BlendOp = AC_SRC_OVER;
    blend.SourceConstantAlpha = static_cast<BYTE>(std::clamp(std::lround(eased * m.theme.opacity), 0L, 255L));
    blend.AlphaFormat = AC_SRC_ALPHA;
    UpdateLayeredWindow(m.hwnd, nullptr, &at, &m.size, m.dc, &zero, 0, &blend, ULW_ALPHA);
    if (!m.on_screen) {
        SetWindowPos(m.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        m.on_screen = true;
    }
    if (m.dim) {
        // Right behind the phone, over the whole of the game's picture.
        const int alpha = static_cast<int>(std::clamp(std::lround(eased * m.theme.dim), 0L, 255L));
        const RECT over{origin.x, origin.y, origin.x + client.right, origin.y + client.bottom};
        if (alpha != m.dim_alpha) SetLayeredWindowAttributes(m.dim, 0, static_cast<BYTE>(alpha), LWA_ALPHA);
        if (!m.dim_on || !EqualRect(&over, &m.dim_rect)) {
            SetWindowPos(m.dim, m.hwnd, over.left, over.top, client.right, client.bottom,
                         SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        m.dim_alpha = alpha;
        m.dim_rect = over;
        m.dim_on = true;
    }
}

bool PhoneOverlay::render_to_file(const PhoneView& view, const PhoneTheme& theme, const fs::path& assets,
                                  const fs::path& file, double scale) {
    if (!ensure_gdiplus()) return false;
    const float s = static_cast<float>(std::clamp(scale, 0.35, 4.0));
    Images images(assets);
    const SIZE size = surface_size(theme, s);
    Gdiplus::Bitmap surface(size.cx, size.cy, PixelFormat32bppPARGB);
    {
        Gdiplus::Graphics g(&surface);
        paint_phone(g, view, theme, images, s);
    }
    const std::wstring extension = widen(lower(narrow(file.extension().wstring())));
    CLSID encoder{};
    if (!encoder_for(extension == L".bmp" ? L"image/bmp" : L"image/png", encoder)) return false;
    std::error_code ec;
    fs::create_directories(file.parent_path(), ec);
    return surface.Save(file.c_str(), &encoder, nullptr) == Gdiplus::Ok;
}

// ---- key prompts -----------------------------------------------------------

namespace {

/// Room around the lines for the text's shadow, in pixels at scale 1.
constexpr float kPromptPad = 6.0f;

struct PromptFonts {
    explicit PromptFonts(const PromptStyle& style) : wanted(style.font.c_str()), plain(L"Segoe UI") {}
    const Gdiplus::FontFamily* face() const {
        return wanted.IsAvailable() ? &wanted : Gdiplus::FontFamily::GenericSansSerif();
    }
    const Gdiplus::FontFamily* words() const { return plain.IsAvailable() ? &plain : face(); }
    Gdiplus::FontFamily wanted;
    Gdiplus::FontFamily plain;
};

float prompt_text_width(Gdiplus::Graphics& g, const std::wstring& text, const Gdiplus::Font& font) {
    if (text.empty()) return 0.0f;
    Gdiplus::StringFormat format(Gdiplus::StringFormat::GenericTypographic());
    format.SetFormatFlags(format.GetFormatFlags() | Gdiplus::StringFormatFlagsNoWrap);
    RectF box;
    g.MeasureString(text.c_str(), static_cast<INT>(text.size()), &font, RectF(0, 0, 100000.0f, 1000.0f), &format, &box);
    return box.Width;
}

std::wstring upper(std::wstring text) {
    if (!text.empty()) CharUpperBuffW(text.data(), static_cast<DWORD>(text.size()));
    return text;
}

SIZE prompt_size(Gdiplus::Graphics& g, const std::vector<Prompt>& lines, const PromptStyle& style, float s) {
    PromptFonts fonts(style);
    Gdiplus::Font font(fonts.face(), static_cast<float>(style.text_size) * s,
                       style.bold ? Gdiplus::FontStyleBold : Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
    float widest = 0.0f;
    for (const Prompt& line : lines) widest = std::max(widest, prompt_text_width(g, upper(line.label), font));
    widest = widest * static_cast<float>(style.text_stretch) / 100.0f + 2.0f * s;
    const float width = widest + static_cast<float>(style.gap + style.cap) * s + kPromptPad * 2.0f * s;
    const float rows = static_cast<float>(std::max<size_t>(lines.size(), 1) - 1) * static_cast<float>(style.row);
    const float height = (rows + static_cast<float>(style.cap)) * s + kPromptPad * 2.0f * s;
    return SIZE{static_cast<LONG>(std::ceil(width)), static_cast<LONG>(std::ceil(height))};
}

/// The lines onto a surface of prompt_size(): the caps end kPromptPad from
/// its right edge, the lowest one kPromptPad from its bottom.
void paint_prompts(Gdiplus::Graphics& g, const std::vector<Prompt>& lines, const PromptStyle& style, float s,
                   SIZE size) {
    g.SetSmoothingMode(Gdiplus::SmoothingModeAntiAlias);
    g.SetPixelOffsetMode(Gdiplus::PixelOffsetModeHalf);
    g.SetTextRenderingHint(Gdiplus::TextRenderingHintAntiAlias);
    PromptFonts fonts(style);
    const float pad = kPromptPad * s;
    const float cap = static_cast<float>(style.cap) * s;
    const float cap_x = static_cast<float>(size.cx) - pad - cap;
    Gdiplus::Font font(fonts.face(), static_cast<float>(style.text_size) * s,
                       style.bold ? Gdiplus::FontStyleBold : Gdiplus::FontStyleRegular, Gdiplus::UnitPixel);
    Gdiplus::StringFormat right(Gdiplus::StringFormat::GenericTypographic());
    right.SetFormatFlags(right.GetFormatFlags() | Gdiplus::StringFormatFlagsNoWrap);
    right.SetAlignment(Gdiplus::StringAlignmentFar);
    right.SetLineAlignment(Gdiplus::StringAlignmentCenter);
    Gdiplus::StringFormat middle(Gdiplus::StringFormat::GenericTypographic());
    middle.SetFormatFlags(middle.GetFormatFlags() | Gdiplus::StringFormatFlagsNoWrap);
    middle.SetAlignment(Gdiplus::StringAlignmentCenter);
    middle.SetLineAlignment(Gdiplus::StringAlignmentCenter);

    for (size_t k = 0; k < lines.size(); ++k) {
        const float y = pad + static_cast<float>(k) * static_cast<float>(style.row) * s;
        // The text: a soft shadow first, so it reads over a bright picture.
        const std::wstring label = upper(lines[k].label);
        const float text_right = cap_x - static_cast<float>(style.gap) * s;
        // Drawn from its right end, so the stretch keeps that end in place.
        const float stretch = static_cast<float>(style.text_stretch) / 100.0f;
        const Gdiplus::GraphicsState before = g.Save();
        g.TranslateTransform(text_right, 0.0f);
        g.ScaleTransform(stretch, 1.0f);
        const RectF box(-text_right / stretch, y + static_cast<float>(style.text_shift) * s, text_right / stretch, cap);
        if (style.shadow > 0) {
            for (const auto& [dx, dy, share] : {std::tuple{0.0f, 1.6f, 1.0f}, std::tuple{0.0f, 3.0f, 0.45f},
                                                std::tuple{-1.2f, 1.0f, 0.35f}, std::tuple{1.2f, 1.0f, 0.35f}}) {
                Gdiplus::SolidBrush shade(Color(static_cast<BYTE>(static_cast<float>(style.shadow) * share), 0, 0, 0));
                RectF moved(box.X + dx * s, box.Y + dy * s, box.Width, box.Height);
                g.DrawString(label.c_str(), static_cast<INT>(label.size()), &font, moved, &right, &shade);
            }
        }
        Gdiplus::SolidBrush ink(col(style.text));
        g.DrawString(label.c_str(), static_cast<INT>(label.size()), &font, box, &right, &ink);
        // Once more, a hair to the side: the game's letters are a little heavier.
        const RectF again(box.X + 0.45f * s / stretch, box.Y, box.Width, box.Height);
        g.DrawString(label.c_str(), static_cast<INT>(label.size()), &font, again, &right, &ink);
        g.Restore(before);

        // The key cap.
        const RectF cap_box(cap_x, y, cap, cap);
        if (style.shadow > 0) {
            Gdiplus::GraphicsPath under;
            round_rect(under, RectF(cap_box.X, cap_box.Y + 1.6f * s, cap, cap),
                       static_cast<float>(style.cap_corner) * s);
            Gdiplus::SolidBrush shade(Color(static_cast<BYTE>(style.shadow), 0, 0, 0));
            g.FillPath(&shade, &under);
        }
        Gdiplus::GraphicsPath path;
        round_rect(path, cap_box, static_cast<float>(style.cap_corner) * s);
        Gdiplus::SolidBrush ground(col(style.cap_color));
        g.FillPath(&ground, &path);
        const std::wstring& key = lines[k].key;
        if (key.empty()) continue;
        // One letter fills the cap; a word is set small enough to fit it.
        const bool letter = key.size() == 1;
        float key_size = (letter ? 0.80f : 0.40f) * cap;
        const Gdiplus::FontFamily* family = letter ? fonts.face() : fonts.words();
        const std::wstring shown = letter ? upper(key) : key;
        {
            Gdiplus::Font probe(family, key_size, Gdiplus::FontStyleBold, Gdiplus::UnitPixel);
            const float width = prompt_text_width(g, shown, probe);
            const float room = cap - 3.0f * s;
            if (width > room && width > 0.0f) key_size *= room / width;
        }
        Gdiplus::Font key_font(family, key_size, Gdiplus::FontStyleBold, Gdiplus::UnitPixel);
        Gdiplus::SolidBrush key_ink(col(style.cap_text));
        const RectF key_box(cap_box.X, cap_box.Y + (letter ? 0.05f * cap : 0.0f), cap, cap);
        g.DrawString(shown.c_str(), static_cast<INT>(shown.size()), &key_font, key_box, &middle, &key_ink);
    }
}

}  // namespace

struct PromptOverlay::Impl {
    HWND hwnd = nullptr;
    HINSTANCE instance = nullptr;  // whose window class this is
    PromptStyle style;
    HDC dc = nullptr;
    HBITMAP bitmap = nullptr;
    HGDIOBJ old_bitmap = nullptr;
    void* bits = nullptr;
    SIZE size{0, 0};
    std::vector<Prompt> drawn;
    float drawn_scale = 0.0f;
    bool has_drawn = false;
    bool on_screen = false;
    POINT at{0, 0};

    static LRESULT CALLBACK wndproc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
        if (message == WM_MOUSEACTIVATE) return MA_NOACTIVATE;
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }

    void release_surface() {
        if (dc) {
            if (old_bitmap) SelectObject(dc, old_bitmap);
            DeleteDC(dc);
        }
        if (bitmap) DeleteObject(bitmap);
        dc = nullptr;
        bitmap = nullptr;
        old_bitmap = nullptr;
        bits = nullptr;
        size = SIZE{0, 0};
    }

    bool draw(const std::vector<Prompt>& lines, float s) {
        HDC screen = GetDC(nullptr);
        SIZE wanted{0, 0};
        {
            Gdiplus::Graphics measure(screen);
            wanted = prompt_size(measure, lines, style, s);
        }
        if (!dc || wanted.cx != size.cx || wanted.cy != size.cy) {
            release_surface();
            dc = CreateCompatibleDC(screen);
            BITMAPINFO info{};
            info.bmiHeader.biSize = sizeof info.bmiHeader;
            info.bmiHeader.biWidth = wanted.cx;
            info.bmiHeader.biHeight = -wanted.cy;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            if (dc) bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &bits, nullptr, 0);
            if (!dc || !bitmap || !bits) {
                ReleaseDC(nullptr, screen);
                release_surface();
                return false;
            }
            old_bitmap = SelectObject(dc, bitmap);
            size = wanted;
        }
        ReleaseDC(nullptr, screen);
        Gdiplus::Bitmap surface(size.cx, size.cy, size.cx * 4, PixelFormat32bppPARGB, static_cast<BYTE*>(bits));
        Gdiplus::Graphics g(&surface);
        g.Clear(Color(0, 0, 0, 0));
        paint_prompts(g, lines, style, s, size);
        g.Flush();
        return true;
    }
};

PromptOverlay::PromptOverlay() : impl_(std::make_unique<Impl>()) {}
PromptOverlay::~PromptOverlay() { destroy(); }

bool PromptOverlay::create(HINSTANCE instance, const PromptStyle& style) {
    if (!ensure_gdiplus()) return false;
    impl_->style = style;
    impl_->instance = instance;
    WNDCLASSEXW wc{};
    wc.cbSize = sizeof wc;
    wc.lpfnWndProc = Impl::wndproc;
    wc.hInstance = instance;
    wc.lpszClassName = kPromptClass;
    RegisterClassExW(&wc);
    impl_->hwnd =
        CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                        kPromptClass, L"", WS_POPUP, 0, 0, 16, 16, nullptr, nullptr, instance, nullptr);
    return impl_->hwnd != nullptr;
}

void PromptOverlay::destroy() {
    if (!impl_) return;
    if (impl_->hwnd) DestroyWindow(impl_->hwnd);
    impl_->hwnd = nullptr;
    forget_class(kPromptClass, impl_->instance);
    impl_->instance = nullptr;
    impl_->release_surface();
    impl_->on_screen = false;
}

bool PromptOverlay::visible() const { return impl_->on_screen; }

void PromptOverlay::update(const std::vector<Prompt>& lines, int rows_below, bool show) {
    Impl& m = *impl_;
    if (!m.hwnd) return;
    HWND game = find_game_window(m.hwnd);
    RECT client{};
    const bool have_game = game && GetClientRect(game, &client) && client.bottom > 0 && client.right > 0;
    const bool wanted =
        show && !lines.empty() && have_game && GetForegroundWindow() == game && game_window_settled(game);
    if (!wanted) {
        if (m.on_screen) ShowWindow(m.hwnd, SW_HIDE);
        m.on_screen = false;
        return;
    }
    const float s = static_cast<float>(std::clamp(static_cast<double>(client.bottom) / 1080.0, 0.35, 4.0));
    if (!m.has_drawn || m.drawn != lines || m.drawn_scale != s) {
        if (!m.draw(lines, s)) return;
        m.drawn = lines;
        m.drawn_scale = s;
        m.has_drawn = true;
        m.on_screen = false;  // placed again below
    }
    const float pad = kPromptPad * s;
    POINT origin{0, 0};
    ClientToScreen(game, &origin);
    const double right = client.right - m.style.right * static_cast<double>(s);
    const double bottom = client.bottom - (m.style.bottom + rows_below * m.style.row) * static_cast<double>(s);
    POINT at{origin.x + static_cast<LONG>(std::lround(right + pad)) - m.size.cx,
             origin.y + static_cast<LONG>(std::lround(bottom + pad)) - m.size.cy};
    if (m.on_screen && at.x == m.at.x && at.y == m.at.y) return;
    POINT zero{0, 0};
    BLENDFUNCTION blend{};
    blend.BlendOp = AC_SRC_OVER;
    blend.SourceConstantAlpha = 255;
    blend.AlphaFormat = AC_SRC_ALPHA;
    UpdateLayeredWindow(m.hwnd, nullptr, &at, &m.size, m.dc, &zero, 0, &blend, ULW_ALPHA);
    SetWindowPos(m.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    m.at = at;
    m.on_screen = true;
}

bool PromptOverlay::render_to_file(const std::vector<Prompt>& lines, const PromptStyle& style, const fs::path& file,
                                   double scale, Rgb ground) {
    if (!ensure_gdiplus()) return false;
    const float s = static_cast<float>(std::clamp(scale, 0.35, 4.0));
    SIZE size{0, 0};
    {
        Gdiplus::Bitmap one(1, 1, PixelFormat32bppPARGB);
        Gdiplus::Graphics measure(&one);
        size = prompt_size(measure, lines, style, s);
    }
    Gdiplus::Bitmap surface(size.cx, size.cy, PixelFormat32bppPARGB);
    {
        Gdiplus::Graphics g(&surface);
        g.Clear(col(ground));
        paint_prompts(g, lines, style, s, size);
    }
    const std::wstring extension = widen(lower(narrow(file.extension().wstring())));
    CLSID encoder{};
    if (!encoder_for(extension == L".bmp" ? L"image/bmp" : L"image/png", encoder)) return false;
    std::error_code ec;
    fs::create_directories(file.parent_path(), ec);
    return surface.Save(file.c_str(), &encoder, nullptr) == Gdiplus::Ok;
}

bool save_window_picture(HWND window, const fs::path& file) {
    RECT client{};
    if (!window || !ensure_gdiplus() || !GetClientRect(window, &client) || client.right <= 0 || client.bottom <= 0) {
        return false;
    }
    HDC screen = GetDC(nullptr);  // only for the kind of bitmap; nothing is read from it
    if (!screen) return false;
    HDC memory = CreateCompatibleDC(screen);
    HBITMAP bitmap = CreateCompatibleBitmap(screen, client.right, client.bottom);
    bool ok = memory && bitmap;
    if (ok) {
        HGDIOBJ before = SelectObject(memory, bitmap);
        // The window draws itself: a copy of the screen would hold whatever lies over it.
        constexpr UINT kClientAsDrawn = 3;  // PW_CLIENTONLY | PW_RENDERFULLCONTENT
        ok = PrintWindow(window, memory, kClientAsDrawn) != 0;
        SelectObject(memory, before);
    }
    if (ok) {
        Gdiplus::Bitmap picture(bitmap, nullptr);
        const std::wstring extension = widen(lower(narrow(file.extension().wstring())));
        CLSID encoder{};
        std::error_code ec;
        fs::create_directories(file.parent_path(), ec);
        ok = encoder_for(extension == L".bmp" ? L"image/bmp" : L"image/png", encoder) &&
             picture.Save(file.c_str(), &encoder, nullptr) == Gdiplus::Ok;
    }
    if (bitmap) DeleteObject(bitmap);
    if (memory) DeleteDC(memory);
    ReleaseDC(nullptr, screen);
    return ok;
}

}  // namespace vmod
