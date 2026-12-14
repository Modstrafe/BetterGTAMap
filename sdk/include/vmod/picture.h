// Pictures as plain pixels: what a texture of the game is made from.
#pragma once

#include <cstdint>
#include <filesystem>
#include <optional>
#include <vector>

namespace vmod {

/// Rows from the top, four bytes a pixel: red, green, blue, alpha. The colours
/// are not multiplied by the alpha.
struct Picture {
    uint32_t width = 0;
    uint32_t height = 0;
    std::vector<uint8_t> rgba;

    bool ok() const { return width && height && rgba.size() == size_t{width} * height * 4; }
};

/// Reads a .png, .jpg or .bmp file (whatever Windows itself can read). With
/// `width` and `height` the picture is scaled to exactly that size; with only
/// `width`, a picture wider or taller than `width` is scaled down to fit in a
/// square of that side, keeping its shape. Nothing when the file is missing
/// or is no picture.
///
/// Uses the Windows Imaging Component: not for DllMain.
std::optional<Picture> load_picture(const std::filesystem::path& file, uint32_t width = 0, uint32_t height = 0);

}  // namespace vmod
