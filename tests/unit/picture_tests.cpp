// The picture reader (vmod/picture.h) against a file made here: two by two
// pixels, written to the temp folder and read back at its own size and scaled.
#include <cstdint>
#include <cstdio>
#include <filesystem>
#include <fstream>

#include <windows.h>

#include "vmod/picture.h"
#include "vmod/ui.h"

void unit_check(bool ok, const char* expr, int line);

namespace {

#define CHECK(expr) unit_check(static_cast<bool>(expr), "picture_tests.cpp: " #expr, __LINE__)

// A PNG, 2 x 2, RGBA: red, green / blue, white at half alpha.
const uint8_t kPng[] = {
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x06, 0x00, 0x00, 0x00, 0x72, 0xB6, 0x0D,
    0x24, 0x00, 0x00, 0x00, 0x14, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x0C, 0x19, 0x18, 0xFE, 0x83, 0x40, 0x03, 0x00, 0x49, 0x49, 0x09, 0x78, 0x9C, 0x3D, 0x3C,
    0xBE, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
};

bool pixel_is(const vmod::Picture& p, uint32_t x, uint32_t y, int r, int g, int b, int a, int slack = 0) {
    const uint8_t* at = p.rgba.data() + (size_t{y} * p.width + x) * 4;
    const int want[4] = {r, g, b, a};
    for (int k = 0; k < 4; ++k) {
        const int off = static_cast<int>(at[k]) - want[k];
        if (off > slack || off < -slack) return false;
    }
    return true;
}

}  // namespace

/// One colour all over, kept with the window.
LRESULT CALLBACK one_colour(HWND window, UINT message, WPARAM wide, LPARAM more) {
    if (message == WM_ERASEBKGND) {
        RECT all{};
        GetClientRect(window, &all);
        HBRUSH brush = CreateSolidBrush(static_cast<COLORREF>(GetWindowLongPtrW(window, GWLP_USERDATA)));
        FillRect(reinterpret_cast<HDC>(wide), &all, brush);
        DeleteObject(brush);
        return 1;
    }
    return DefWindowProcW(window, message, wide, more);
}

/// What another program shows over a window must never get into its picture.
void test_picture_of_a_covered_window() {
    WNDCLASSW cls{};
    cls.lpfnWndProc = one_colour;
    cls.hInstance = GetModuleHandleW(nullptr);
    cls.lpszClassName = L"VmodUnitCovered";
    RegisterClassW(&cls);
    const auto make = [&](COLORREF colour) {
        HWND window = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, cls.lpszClassName, L"",
                                      WS_POPUP, 0, 0, 40, 30, nullptr, nullptr, cls.hInstance, nullptr);
        CHECK(window != nullptr);
        SetWindowLongPtrW(window, GWLP_USERDATA, static_cast<LONG_PTR>(colour));
        ShowWindow(window, SW_SHOWNOACTIVATE);
        UpdateWindow(window);
        return window;
    };
    HWND ours = make(RGB(0, 200, 0));
    Sleep(100);  // Windows puts a window together once per frame
    HWND over = make(RGB(200, 0, 0));
    const std::filesystem::path file = std::filesystem::temp_directory_path() / "vmod-picture-test-covered.png";
    CHECK(vmod::save_window_picture(ours, file));
    const auto picture = vmod::load_picture(file);
    CHECK(picture && picture->width == 40 && picture->height == 30);
    if (picture && picture->ok()) {
        for (uint32_t x : {0u, 20u, 39u}) CHECK(pixel_is(*picture, x, 15, 0, 200, 0, 255, 2));
    }
    DestroyWindow(over);
    DestroyWindow(ours);
    std::error_code ec;
    std::filesystem::remove(file, ec);
}

void test_picture_all() {
    test_picture_of_a_covered_window();

    std::printf("pictures\n");
    std::error_code ec;
    const std::filesystem::path folder = std::filesystem::temp_directory_path(ec);
    const std::filesystem::path file = folder / "vmod-picture-test.png";
    {
        std::ofstream out(file, std::ios::binary | std::ios::trunc);
        out.write(reinterpret_cast<const char*>(kPng), sizeof kPng);
    }

    // At its own size: the four pixels as written, colours not multiplied by alpha.
    const auto own = vmod::load_picture(file);
    CHECK(own.has_value());
    if (own) {
        CHECK(own->ok());
        CHECK(own->width == 2 && own->height == 2);
        CHECK(own->rgba.size() == 16);
        CHECK(pixel_is(*own, 0, 0, 255, 0, 0, 255));
        CHECK(pixel_is(*own, 1, 0, 0, 255, 0, 255));
        CHECK(pixel_is(*own, 0, 1, 0, 0, 255, 255));
        CHECK(pixel_is(*own, 1, 1, 255, 255, 255, 128, 2));
    }

    // Scaled to an exact size: that size, and the corners keep their colours.
    const auto big = vmod::load_picture(file, 16, 8);
    CHECK(big.has_value());
    if (big) {
        CHECK(big->ok());
        CHECK(big->width == 16 && big->height == 8);
        CHECK(pixel_is(*big, 0, 0, 255, 0, 0, 255, 40));
        CHECK(pixel_is(*big, 15, 0, 0, 255, 0, 255, 40));
        CHECK(pixel_is(*big, 0, 7, 0, 0, 255, 255, 40));
    }

    // Only a width: a picture that already fits is left as it is.
    const auto fits = vmod::load_picture(file, 64);
    CHECK(fits && fits->width == 2 && fits->height == 2);

    // No picture: a missing file, and a file that is not one.
    CHECK(!vmod::load_picture(folder / "vmod-picture-test-missing.png"));
    const std::filesystem::path junk = folder / "vmod-picture-test-junk.png";
    {
        std::ofstream out(junk, std::ios::binary | std::ios::trunc);
        out << "this is not a picture";
    }
    CHECK(!vmod::load_picture(junk));

    std::filesystem::remove(file, ec);
    std::filesystem::remove(junk, ec);
}
