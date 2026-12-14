#include "vmod/picture.h"

#include <algorithm>

#include <windows.h>

#include <objbase.h>
#include <wincodec.h>

namespace vmod {

namespace {

/// Releases a COM pointer when it goes out of scope.
template <class T>
struct Held {
    T* p = nullptr;
    Held() = default;
    Held(const Held&) = delete;
    Held& operator=(const Held&) = delete;
    ~Held() {
        if (p) p->Release();
    }
    T* operator->() const { return p; }
    T** out() { return &p; }
};

/// COM on this thread for as long as the object lives. A thread that already
/// has COM in the other mode keeps it: that works as well.
struct ComOnThread {
    bool ours;
    ComOnThread() : ours(SUCCEEDED(CoInitializeEx(nullptr, COINIT_MULTITHREADED))) {}
    ~ComOnThread() {
        if (ours) CoUninitialize();
    }
};

std::optional<Picture> load(const std::filesystem::path& file, uint32_t width, uint32_t height) {
    Held<IWICImagingFactory> factory;
    if (FAILED(CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(factory.out())))) {
        return std::nullopt;
    }
    Held<IWICBitmapDecoder> decoder;
    if (FAILED(factory->CreateDecoderFromFilename(file.c_str(), nullptr, GENERIC_READ, WICDecodeMetadataCacheOnLoad,
                                                  decoder.out()))) {
        return std::nullopt;
    }
    Held<IWICBitmapFrameDecode> frame;
    if (FAILED(decoder->GetFrame(0, frame.out()))) return std::nullopt;

    UINT w = 0, h = 0;
    if (FAILED(frame->GetSize(&w, &h)) || w == 0 || h == 0 || w > 16384 || h > 16384) return std::nullopt;
    UINT to_w = w, to_h = h;
    if (width && height) {
        to_w = width;
        to_h = height;
    } else if (width && (w > width || h > width)) {
        const double scale = static_cast<double>(width) / (std::max)(w, h);
        to_w = (std::max)(1u, static_cast<UINT>(w * scale + 0.5));
        to_h = (std::max)(1u, static_cast<UINT>(h * scale + 0.5));
    }

    // Scaling mixes neighbouring pixels, which is only right for colours that
    // are multiplied by their alpha: so to that form first, then scale, then
    // back to plain colours.
    Held<IWICFormatConverter> multiplied;
    if (FAILED(factory->CreateFormatConverter(multiplied.out())) ||
        FAILED(multiplied->Initialize(frame.p, GUID_WICPixelFormat32bppPRGBA, WICBitmapDitherTypeNone, nullptr, 0.0,
                                      WICBitmapPaletteTypeCustom))) {
        return std::nullopt;
    }
    IWICBitmapSource* source = multiplied.p;
    Held<IWICBitmapScaler> scaler;
    if (to_w != w || to_h != h) {
        if (FAILED(factory->CreateBitmapScaler(scaler.out())) ||
            FAILED(scaler->Initialize(source, to_w, to_h, WICBitmapInterpolationModeFant))) {
            return std::nullopt;
        }
        source = scaler.p;
    }
    Held<IWICFormatConverter> plain;
    if (FAILED(factory->CreateFormatConverter(plain.out())) ||
        FAILED(plain->Initialize(source, GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, nullptr, 0.0,
                                 WICBitmapPaletteTypeCustom))) {
        return std::nullopt;
    }

    Picture picture;
    picture.width = to_w;
    picture.height = to_h;
    picture.rgba.resize(size_t{to_w} * to_h * 4);
    if (FAILED(plain->CopyPixels(nullptr, to_w * 4, static_cast<UINT>(picture.rgba.size()), picture.rgba.data()))) {
        return std::nullopt;
    }
    return picture;
}

}  // namespace

std::optional<Picture> load_picture(const std::filesystem::path& file, uint32_t width, uint32_t height) {
    if (width > 16384 || height > 16384) return std::nullopt;
    ComOnThread com;
    return load(file, width, height);  // every COM pointer is released before COM is left
}

}  // namespace vmod
