#include "vmod/util.h"

#include <algorithm>
#include <cstdio>
#include <fstream>
#include <sstream>

#include <bcrypt.h>

namespace vmod {

std::wstring widen(std::string_view utf8) {
    if (utf8.empty()) return {};
    int n = MultiByteToWideChar(CP_UTF8, 0, utf8.data(), static_cast<int>(utf8.size()), nullptr, 0);
    if (n <= 0) return {};
    std::wstring out(static_cast<size_t>(n), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, utf8.data(), static_cast<int>(utf8.size()), out.data(), n);
    return out;
}

std::string narrow(std::wstring_view wide) {
    if (wide.empty()) return {};
    int n = WideCharToMultiByte(CP_UTF8, 0, wide.data(), static_cast<int>(wide.size()), nullptr, 0, nullptr, nullptr);
    if (n <= 0) return {};
    std::string out(static_cast<size_t>(n), '\0');
    WideCharToMultiByte(CP_UTF8, 0, wide.data(), static_cast<int>(wide.size()), out.data(), n, nullptr, nullptr);
    return out;
}

std::filesystem::path module_path(HMODULE module) {
    std::wstring buf(512, L'\0');
    for (;;) {
        DWORD n = GetModuleFileNameW(module, buf.data(), static_cast<DWORD>(buf.size()));
        if (n == 0) return {};
        if (n < buf.size()) {
            buf.resize(n);
            return std::filesystem::path(buf);
        }
        buf.resize(buf.size() * 2);
    }
}

std::wstring data_dir_variable(const std::filesystem::path& dll) {
    return L"VMOD_DATA_DIR_" + dll.filename().wstring();
}

ModHome mod_home(HMODULE module) {
    ModHome home;
    const std::filesystem::path dll = module_path(module);
    home.data = dll.parent_path() / dll.stem();
    home.name = dll.stem().wstring();
    std::wstring told(1024, L'\0');
    const std::wstring variable = data_dir_variable(dll);
    const DWORD n = GetEnvironmentVariableW(variable.c_str(), told.data(), static_cast<DWORD>(told.size()));
    // Longer than a path can be is not a folder: the DLL's own stays.
    if (n > 0 && n < told.size()) {
        told.resize(n);
        home.data = std::filesystem::path(told);
        // "D:\mods\VodkaShop\" names the same mod as "D:\mods\VodkaShop".
        if (!home.data.has_filename()) home.data = home.data.parent_path();
        if (home.data.has_filename()) home.name = home.data.filename().wstring();
        home.told = true;
    }
    return home;
}

std::optional<std::string> read_file(const std::filesystem::path& path) {
    std::ifstream in(path, std::ios::binary);
    if (!in) return std::nullopt;
    std::ostringstream ss;
    ss << in.rdbuf();
    return ss.str();
}

bool write_file_atomic(const std::filesystem::path& path, std::string_view data) {
    std::error_code ec;
    if (path.has_parent_path()) std::filesystem::create_directories(path.parent_path(), ec);
    std::filesystem::path tmp = path;
    tmp += L".tmp";
    {
        std::ofstream out(tmp, std::ios::binary | std::ios::trunc);
        if (!out) return false;
        out.write(data.data(), static_cast<std::streamsize>(data.size()));
        out.flush();
        if (!out) return false;
    }
    if (!MoveFileExW(tmp.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
        std::filesystem::remove(tmp, ec);
        return false;
    }
    return true;
}

bool write_file_durable(const std::filesystem::path& path, std::string_view data) {
    std::error_code ec;
    if (path.has_parent_path()) std::filesystem::create_directories(path.parent_path(), ec);
    std::filesystem::path tmp = path;
    tmp += L".tmp";
    HANDLE file = CreateFileW(tmp.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE) return false;
    bool ok = true;
    size_t done = 0;
    while (ok && done < data.size()) {
        const DWORD want = static_cast<DWORD>(std::min<size_t>(data.size() - done, 1u << 20));
        DWORD wrote = 0;
        ok = WriteFile(file, data.data() + done, want, &wrote, nullptr) && wrote > 0;
        done += wrote;
    }
    // The data first, then the name: a file that is renamed before its bytes
    // are on the disk can come back empty after a power cut.
    ok = ok && FlushFileBuffers(file);
    CloseHandle(file);
    if (!ok || !MoveFileExW(tmp.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
        std::filesystem::remove(tmp, ec);
        return false;
    }
    return true;
}

std::string sha256_hex(std::string_view data) {
    BCRYPT_ALG_HANDLE algorithm = nullptr;
    if (BCryptOpenAlgorithmProvider(&algorithm, BCRYPT_SHA256_ALGORITHM, nullptr, 0) < 0) return {};
    unsigned char digest[32] = {};
    bool ok = true;
    BCRYPT_HASH_HANDLE hash = nullptr;
    ok = BCryptCreateHash(algorithm, &hash, nullptr, 0, nullptr, 0, 0) >= 0;
    size_t done = 0;
    while (ok && done < data.size()) {
        const ULONG part = static_cast<ULONG>(std::min<size_t>(data.size() - done, 1u << 24));
        ok = BCryptHashData(hash, reinterpret_cast<PUCHAR>(const_cast<char*>(data.data() + done)), part, 0) >= 0;
        done += part;
    }
    ok = ok && BCryptFinishHash(hash, digest, sizeof digest, 0) >= 0;
    if (hash) BCryptDestroyHash(hash);
    BCryptCloseAlgorithmProvider(algorithm, 0);
    if (!ok) return {};
    static const char kHex[] = "0123456789abcdef";
    std::string out;
    out.reserve(64);
    for (unsigned char byte : digest) {
        out += kHex[byte >> 4];
        out += kHex[byte & 15];
    }
    return out;
}

uint32_t crc32(std::string_view data) {
    static uint32_t table[256];
    static bool made = false;
    if (!made) {
        // Racing threads write the same values.
        for (uint32_t n = 0; n < 256; ++n) {
            uint32_t c = n;
            for (int k = 0; k < 8; ++k) c = (c & 1) ? 0xEDB88320u ^ (c >> 1) : c >> 1;
            table[n] = c;
        }
        made = true;
    }
    uint32_t crc = 0xFFFFFFFFu;
    for (char raw : data) crc = table[(crc ^ static_cast<unsigned char>(raw)) & 0xFF] ^ (crc >> 8);
    return crc ^ 0xFFFFFFFFu;
}

uint32_t joaat(std::string_view text) {
    uint32_t h = 0;
    for (char raw : text) {
        unsigned char c = static_cast<unsigned char>(raw);
        if (c >= 'A' && c <= 'Z') c = static_cast<unsigned char>(c + 32);
        if (c == '\\') c = '/';
        h += c;
        h += h << 10;
        h ^= h >> 6;
    }
    h += h << 3;
    h ^= h >> 11;
    h += h << 15;
    return h;
}

std::optional<int64_t> parse_int(std::string_view text) {
    while (!text.empty() && (text.front() == ' ' || text.front() == '\t')) text.remove_prefix(1);
    while (!text.empty() && (text.back() == ' ' || text.back() == '\t')) text.remove_suffix(1);
    bool negative = false;
    if (!text.empty() && (text.front() == '-' || text.front() == '+')) {
        negative = text.front() == '-';
        text.remove_prefix(1);
    }
    if (text.empty()) return std::nullopt;
    uint64_t value = 0;
    if (text.size() > 2 && text[0] == '0' && (text[1] == 'x' || text[1] == 'X')) {
        text.remove_prefix(2);
        if (text.empty() || text.size() > 16) return std::nullopt;
        for (char c : text) {
            unsigned digit;
            if (c >= '0' && c <= '9')
                digit = static_cast<unsigned>(c - '0');
            else if (c >= 'a' && c <= 'f')
                digit = static_cast<unsigned>(c - 'a' + 10);
            else if (c >= 'A' && c <= 'F')
                digit = static_cast<unsigned>(c - 'A' + 10);
            else if (c == '_')
                continue;
            else
                return std::nullopt;
            value = (value << 4) | digit;
        }
    } else {
        for (char c : text) {
            if (c == '_') continue;
            if (c < '0' || c > '9') return std::nullopt;
            uint64_t next = value * 10 + static_cast<unsigned>(c - '0');
            if (next < value) return std::nullopt;
            value = next;
        }
    }
    int64_t out = static_cast<int64_t>(value);
    return negative ? -out : out;
}

std::wstring expand_env(std::wstring_view text) {
    std::wstring in(text);
    DWORD n = ExpandEnvironmentStringsW(in.c_str(), nullptr, 0);
    if (n == 0) return in;
    std::wstring out(n, L'\0');
    DWORD written = ExpandEnvironmentStringsW(in.c_str(), out.data(), n);
    if (written == 0) return in;
    out.resize(written - 1);
    return out;
}

static std::string format_time(const char* format) {
    SYSTEMTIME st;
    GetLocalTime(&st);
    char buf[64];
    std::snprintf(buf, sizeof buf, format, st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond);
    return buf;
}

std::string timestamp_iso() { return format_time("%04u-%02u-%02uT%02u:%02u:%02u"); }
std::string timestamp_compact() { return format_time("%04u%02u%02u-%02u%02u%02u"); }

std::string lower(std::string_view text) {
    std::string out(text);
    for (char& c : out) {
        if (c >= 'A' && c <= 'Z') c = static_cast<char>(c + 32);
    }
    return out;
}

}  // namespace vmod
