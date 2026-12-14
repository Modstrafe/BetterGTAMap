// One log file per mod, beside its data. Safe from any thread.
#pragma once

#include <filesystem>

namespace vmod::log {

/// Starts a fresh log; the previous one is kept as <name>.previous.log.
void open(const std::filesystem::path& file);

/// Writes out what is pending and lets the file go: the last thing a mod does
/// before it is unloaded. What is logged afterwards reaches a debugger only.
void close();

void write(const char* level, const char* format, ...)
#if defined(__clang__)
    __attribute__((format(printf, 2, 3)))
#elif defined(__GNUC__)
    // MinGW's plain `printf` means the old msvcrt rules, which lack %zu.
    __attribute__((format(gnu_printf, 2, 3)))
#endif
    ;

}  // namespace vmod::log

#define VLOG(...) ::vmod::log::write("info", __VA_ARGS__)
#define VWARN(...) ::vmod::log::write("warn", __VA_ARGS__)
#define VERR(...) ::vmod::log::write("error", __VA_ARGS__)
