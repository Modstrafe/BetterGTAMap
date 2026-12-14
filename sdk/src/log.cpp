#include "vmod/log.h"

#include <cstdarg>
#include <cstdio>

#include <windows.h>

namespace vmod::log {

namespace {
HANDLE g_file = INVALID_HANDLE_VALUE;
SRWLOCK g_lock = SRWLOCK_INIT;
}  // namespace

void open(const std::filesystem::path& file) {
    std::error_code ec;
    if (file.has_parent_path()) std::filesystem::create_directories(file.parent_path(), ec);
    std::filesystem::path previous = file;
    previous.replace_extension(L".previous.log");

    AcquireSRWLockExclusive(&g_lock);
    if (g_file != INVALID_HANDLE_VALUE) {
        CloseHandle(g_file);
        g_file = INVALID_HANDLE_VALUE;
    }
    MoveFileExW(file.c_str(), previous.c_str(), MOVEFILE_REPLACE_EXISTING);
    g_file = CreateFileW(file.c_str(), GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_DELETE, nullptr,
                         CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    ReleaseSRWLockExclusive(&g_lock);
}

void close() {
    AcquireSRWLockExclusive(&g_lock);
    if (g_file != INVALID_HANDLE_VALUE) {
        FlushFileBuffers(g_file);
        CloseHandle(g_file);
        g_file = INVALID_HANDLE_VALUE;
    }
    ReleaseSRWLockExclusive(&g_lock);
}

void write(const char* level, const char* format, ...) {
    char message[2048];
    va_list args;
    va_start(args, format);
    std::vsnprintf(message, sizeof message, format, args);
    va_end(args);

    SYSTEMTIME st;
    GetLocalTime(&st);
    char line[2200];
    int n = std::snprintf(line, sizeof line, "%02u:%02u:%02u.%03u [%s] %s\r\n", st.wHour, st.wMinute,
                          st.wSecond, st.wMilliseconds, level, message);
    if (n < 0) return;
    if (n >= static_cast<int>(sizeof line)) n = static_cast<int>(sizeof line) - 1;

    AcquireSRWLockExclusive(&g_lock);
    if (g_file != INVALID_HANDLE_VALUE) {
        DWORD written = 0;
        WriteFile(g_file, line, static_cast<DWORD>(n), &written, nullptr);
    }
    ReleaseSRWLockExclusive(&g_lock);
    OutputDebugStringA(line);
}

}  // namespace vmod::log
