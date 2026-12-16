#include "probe.h"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdarg>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <new>

#include <windows.h>

#include <psapi.h>
#include <tlhelp32.h>

#include "vmod/util.h"

namespace probe {

namespace {

constexpr size_t kChunk = size_t{4} << 20;
constexpr size_t kOverlap = 256;
constexpr size_t kMaxHits = 4'000'000;
constexpr uintptr_t kLowest = 0x10000;
constexpr uintptr_t kHighest = 0x7FFF'FFFE'FFFFull;

std::string format(const char* text, ...)
#if defined(__clang__)
    __attribute__((format(printf, 1, 2)))
#elif defined(__GNUC__)
    __attribute__((format(gnu_printf, 1, 2)))
#endif
    ;

std::string format(const char* text, ...) {
    char buffer[1024];
    va_list args;
    va_start(args, text);
    int n = std::vsnprintf(buffer, sizeof buffer, text, args);
    va_end(args);
    if (n < 0) return {};
    return std::string(buffer, std::min(static_cast<size_t>(n), sizeof buffer - 1));
}

std::vector<std::string> words(const std::string& line) {
    std::vector<std::string> out;
    size_t at = 0;
    while (at < line.size()) {
        while (at < line.size() && (line[at] == ' ' || line[at] == '\t')) ++at;
        size_t end = at;
        while (end < line.size() && line[end] != ' ' && line[end] != '\t') ++end;
        if (end > at) out.push_back(line.substr(at, end - at));
        at = end;
    }
    return out;
}

size_t count_arg(const std::vector<std::string>& a, size_t index, size_t fallback) {
    if (index >= a.size()) return fallback;
    auto n = vmod::parse_int(a[index]);
    return n && *n > 0 ? static_cast<size_t>(*n) : fallback;
}

uint64_t load(const uint8_t* at, size_t size) {
    uint64_t bits = 0;
    std::memcpy(&bits, at, size);
    return bits;
}

const char* kHelp =
    "Addresses are expressions: 0x1234, t (the title's base), t+0xab56e38, [x] (the 8 bytes at x),\n"
    "h3 (hit 3 of the last scan), and + or - between them: [[t+0xab56e38]+0x10]+0x248\n"
    "Types: i8 u8 i16 u16 i32 u32 i64 u64 f32 f64 ptr\n"
    "\n"
    "  info                      the title's module and sections\n"
    "  mods                      the modules loaded in the process\n"
    "  wnd                       the process's windows\n"
    "  rb ADDR [N]               N bytes\n"
    "  r TYPE ADDR               one value\n"
    "  str ADDR [N]              text\n"
    "  region ADDR               what kind of memory it is\n"
    "  watch TYPE ADDR [MS]      the value's changes over MS milliseconds\n"
    "  scan TYPE VALUE           every place in writable memory that holds VALUE (or LO..HI)\n"
    "  next VALUE|LO..HI|same|changed|up|down    keep the hits that now fit\n"
    "  hits [N]                  the hits and what they hold now\n"
    "  chain ADDR [DEPTH] [MAXOFF] [N]   pointer paths from the title's own data to ADDR\n"
    "  pat PATTERN...            a byte pattern in the title's code (?? for any byte)\n"
    "  xref ADDR [N]             code of the title that refers to ADDR (rel32)\n"
    "  findb PATTERN...          a byte pattern anywhere in readable memory\n"
    "  findstr TEXT              text anywhere in readable memory (findstrw: UTF-16)\n"
    "\n"
    "In the running game:\n"
    "  snap [LABEL]              save a snapshot of the memory to mods\\VodkaProbe\\rec\\<time>\\\n"
    "On a recording (tools\\snap.ps1), where every command above reads the snapshot in use:\n"
    "  snaps                     the snapshots of the recording\n"
    "  use N                     read snapshot N from now on (the hits stay: `next` compares across snapshots)\n"
    "  flag OFF ON [TYPE] [N]    places that hold one value in the snapshots OFF (\"1,3,5\") and another\n"
    "                            in the snapshots ON (\"2,4,6\"); they become the hits\n"
    "  seq LIST [TYPE] [N]       places whose value goes up or down by the same step through LIST (\"4,5,6\")\n"
    "\n"
    "Only in the running game, and only with lab.on beside probe.json (tools\\install.ps1 -Lab):\n"
    "  w TYPE ADDR VALUE         write one value (VALUE may be an address expression)\n"
    "  wb ADDR BYTE...           write bytes (hex)\n"
    "  cp DST SRC N              copy N bytes from SRC to DST\n"
    "  alloc N                   N zeroed bytes of our own, readable and writable; prints where\n"
    "  bp ADDR [LEN] [rw]        who writes there: a hardware watchpoint on every thread (bp help)\n"
    "And, with the same switch, a new build of a mod without restarting the game (docs\\kb\\hot-reload.md;\n"
    "a path with spaces goes in \"quotes\"):\n"
    "  load PATH [FOLDER]        load a mod's DLL from a copy of PATH, so that a build can overwrite PATH;\n"
    "                            FOLDER is the mod's own folder (without it: PATH less its \".dll\")\n"
    "  unload NAME               stop a mod (its vmod_shutdown) and unload it, also one the layer loaded\n"
    "  reload PATH [FOLDER]      unload the mod with PATH's file name if it is loaded, then load PATH;\n"
    "                            without FOLDER the mod keeps the folder it had\n"
    "  loaded                    the mods that can be unloaded\n";

}  // namespace

Probe::Probe() : memory_(&live_memory()) {
    try {
        buffer_ = static_cast<uint8_t*>(page_alloc(kChunk + kOverlap));
    } catch (const std::bad_alloc&) { buffer_ = nullptr; }
}

Probe::~Probe() { page_free(buffer_); }

// ---- types and values --------------------------------------------------------

const Probe::Type* Probe::type_named(const std::string& name) {
    static const Type types[] = {
        {"i8", 1, false, true},  {"u8", 1, false, false},  {"i16", 2, false, true},  {"u16", 2, false, false},
        {"i32", 4, false, true}, {"u32", 4, false, false}, {"i64", 8, false, true},  {"u64", 8, false, false},
        {"f32", 4, true, true},  {"f64", 8, true, true},   {"ptr", 8, false, false},
    };
    for (const Type& t : types) {
        if (name == t.name) return &t;
    }
    return nullptr;
}

double Probe::as_number(const Type& type, uint64_t bits) {
    if (type.is_float) {
        if (type.size == 4) {
            float f;
            std::memcpy(&f, &bits, 4);
            return f;
        }
        double d;
        std::memcpy(&d, &bits, 8);
        return d;
    }
    if (type.is_signed) {
        int64_t v = static_cast<int64_t>(bits);
        if (type.size < 8) {
            int shift = static_cast<int>(64 - 8 * type.size);
            v = static_cast<int64_t>(bits << shift) >> shift;
        }
        return static_cast<double>(v);
    }
    return static_cast<double>(bits);
}

std::string Probe::show(const Type& type, uint64_t bits) {
    if (type.is_float) return format("%.6g", as_number(type, bits));
    if (std::strcmp(type.name, "ptr") == 0) return format("0x%llX", static_cast<unsigned long long>(bits));
    if (type.is_signed) {
        return format("%lld (0x%llX)", static_cast<long long>(as_number(type, bits)),
                      static_cast<unsigned long long>(bits));
    }
    return format("%llu (0x%llX)", static_cast<unsigned long long>(bits), static_cast<unsigned long long>(bits));
}

namespace {

/// A number of the type as its bits ("12", "-3", "0x1F", "1.5").
bool bits_of(bool is_float, size_t size, const std::string& text, uint64_t& bits, double& number) {
    if (is_float) {
        char* end = nullptr;
        double d = std::strtod(text.c_str(), &end);
        if (end == text.c_str() || *end != 0) return false;
        number = d;
        if (size == 4) {
            float f = static_cast<float>(d);
            bits = 0;
            std::memcpy(&bits, &f, 4);
        } else {
            std::memcpy(&bits, &d, 8);
        }
        return true;
    }
    auto n = vmod::parse_int(text);
    if (!n) return false;
    bits = static_cast<uint64_t>(*n);
    if (size < 8) bits &= (uint64_t{1} << (8 * size)) - 1;
    number = static_cast<double>(*n);
    return true;
}

}  // namespace

bool Probe::parse_want(const Type& type, const std::string& text, bool first, Want& out, std::string& error) {
    if (!first) {
        if (text == "same") return out.kind = Want::Kind::Same, true;
        if (text == "changed") return out.kind = Want::Kind::Changed, true;
        if (text == "up") return out.kind = Want::Kind::Up, true;
        if (text == "down") return out.kind = Want::Kind::Down, true;
    }
    size_t dots = text.find("..");
    if (dots != std::string::npos) {
        uint64_t unused = 0;
        if (!bits_of(type.is_float, type.size, text.substr(0, dots), unused, out.lo) ||
            !bits_of(type.is_float, type.size, text.substr(dots + 2), unused, out.hi) || out.lo > out.hi) {
            error = "a range is LO..HI";
            return false;
        }
        out.kind = Want::Kind::Range;
        return true;
    }
    double number = 0;
    if (!bits_of(type.is_float, type.size, text, out.bits, number)) {
        error = "not a value of type " + std::string(type.name) + ": " + text;
        return false;
    }
    if (type.is_float) {
        // What a game shows is rounded: a float matches within a hair.
        double slack = std::max(1e-4, std::fabs(number) * 1e-5);
        out.kind = Want::Kind::Range;
        out.lo = number - slack;
        out.hi = number + slack;
    } else {
        out.kind = Want::Kind::Exact;
    }
    return true;
}

bool Probe::matches(const Type& type, const Want& want, uint64_t now, uint64_t before) {
    switch (want.kind) {
        case Want::Kind::Exact: return now == want.bits;
        case Want::Kind::Range: {
            double v = as_number(type, now);
            return v >= want.lo && v <= want.hi;
        }
        case Want::Kind::Same: return now == before;
        case Want::Kind::Changed: return now != before;
        case Want::Kind::Up: return as_number(type, now) > as_number(type, before);
        case Want::Kind::Down: return as_number(type, now) < as_number(type, before);
    }
    return false;
}

// ---- addresses ---------------------------------------------------------------

namespace {

struct Parser {
    const std::string& s;
    const std::optional<vmod::Title>& title;
    const PageVector<uintptr_t>& hits;
    const Memory& memory;
    size_t p = 0;
    std::string error;

    bool fail(std::string why) {
        if (error.empty()) error = std::move(why);
        return false;
    }

    bool expr(uint64_t& out) {
        if (!term(out)) return false;
        while (p < s.size() && (s[p] == '+' || s[p] == '-')) {
            char op = s[p++];
            uint64_t rhs = 0;
            if (!term(rhs)) return false;
            out = op == '+' ? out + rhs : out - rhs;
        }
        return true;
    }

    bool term(uint64_t& out) {
        if (p >= s.size()) return fail("an address is missing");
        if (s[p] == '[') {
            ++p;
            uint64_t inner = 0;
            if (!expr(inner)) return false;
            if (p >= s.size() || s[p] != ']') return fail("a ] is missing");
            ++p;
            uint64_t value = 0;
            if (!memory.read_exact(static_cast<uintptr_t>(inner), &value, sizeof value)) {
                return fail(format("nothing can be read at 0x%llX", static_cast<unsigned long long>(inner)));
            }
            out = value;
            return true;
        }
        if (s[p] == 't') {
            ++p;
            if (!title) return fail("the title is not mapped yet");
            out = title->base;
            return true;
        }
        size_t start = p;
        if (s[p] == 'h') {
            ++p;
            start = p;
            while (p < s.size() && s[p] >= '0' && s[p] <= '9') ++p;
            auto index = vmod::parse_int(s.substr(start, p - start));
            if (!index || static_cast<size_t>(*index) >= hits.size()) return fail("no such hit");
            out = hits[static_cast<size_t>(*index)];
            return true;
        }
        while (p < s.size() && (std::isalnum(static_cast<unsigned char>(s[p])) || s[p] == '_')) ++p;
        auto number = vmod::parse_int(s.substr(start, p - start));
        if (!number) return fail("not an address: " + s.substr(start, p - start));
        out = static_cast<uint64_t>(*number);
        return true;
    }
};

}  // namespace

bool Probe::address_of(const std::string& text, uint64_t& out, std::string& error) const {
    Parser parser{text, title_, hits_, *memory_, 0, {}};
    if (!parser.expr(out)) {
        error = parser.error;
        return false;
    }
    if (parser.p != text.size()) {
        error = "not understood: " + text.substr(parser.p);
        return false;
    }
    return true;
}

std::string Probe::where(uintptr_t address) const {
    if (title_ && title_->contains(address)) {
        std::string section;
        for (const vmod::Section& s : title_->sections) {
            if (address >= s.begin && address - s.begin < s.size) section = " " + s.name;
        }
        return format("t+0x%llx%s", static_cast<unsigned long long>(address - title_->base), section.c_str());
    }
    return memory_->where(address);
}

/// Memory of the probe's own that would echo what it looks for.
bool Probe::ours(uintptr_t begin, size_t size) const {
    if (!memory_->live()) return false;
    // The stack of the thread that scans holds the value it scans for.
    const NT_TIB* tib = reinterpret_cast<const NT_TIB*>(NtCurrentTeb());
    const uintptr_t low = reinterpret_cast<uintptr_t>(tib->StackLimit);
    const uintptr_t high = reinterpret_cast<uintptr_t>(tib->StackBase);
    return own_pages(begin, size) || (low < begin + size && begin < high);
}

/// Copies the region into the buffer a piece at a time; `f(data, size, address,
/// fresh)` sees each piece, of which the first `fresh` bytes are new (the rest
/// is the start of the next piece, for matches that span two).
template <class F>
size_t Probe::read_region(const Region& region, size_t overlap, F&& f) {
    size_t seen = 0;
    if (!buffer_) return 0;
    size_t offset = 0;
    while (offset < region.size) {
        const size_t fresh = std::min(kChunk, region.size - offset);
        const size_t want = std::min(fresh + overlap, region.size - offset);
        const size_t got = memory_->read(region.base + offset, buffer_, want);
        if (got == 0) {
            // Nothing to read here: on to the next page.
            offset += kPage - ((region.base + offset) & (kPage - 1));
            continue;
        }
        const size_t taken = std::min(fresh, got);
        f(static_cast<const uint8_t*>(buffer_), got, region.base + offset, taken);
        seen += taken;
        offset += taken;
    }
    return seen;
}

// ---- looking -----------------------------------------------------------------

std::string Probe::cmd_info() const {
    std::string out = format("process %lu, probe %s\n", GetCurrentProcessId(), VMOD_VERSION);
    if (session_) {
        const Snapshot& snap = session_->at(current_);
        out = format("recording %s, snapshot %zu of %zu (%s): %s\n", session_->dir().string().c_str(), current_ + 1,
                     session_->count(), snap.name().c_str(), snap.label().c_str());
    }
    if (!title_) return out + "the title is not mapped yet\n";
    out += format("title: build %s, base 0x%llX, %.1f MB\n", title_->build.c_str(),
                  static_cast<unsigned long long>(title_->base), static_cast<double>(title_->size) / 1048576.0);
    for (const vmod::Section& s : title_->sections) {
        out += format("  %-9s t+0x%08llx  0x%08llx%s\n", s.name.c_str(),
                      static_cast<unsigned long long>(s.begin - title_->base), static_cast<unsigned long long>(s.size),
                      s.executable ? "  code" : "");
    }
    return out;
}

namespace {

BOOL CALLBACK list_window(HWND hwnd, LPARAM param) {
    DWORD pid = 0;
    GetWindowThreadProcessId(hwnd, &pid);
    if (pid != GetCurrentProcessId()) return TRUE;
    std::string& out = *reinterpret_cast<std::string*>(param);
    wchar_t cls[128] = L"";
    wchar_t title[256] = L"";
    GetClassNameW(hwnd, cls, 128);
    GetWindowTextW(hwnd, title, 256);
    RECT r{};
    GetWindowRect(hwnd, &r);
    out += format("0x%llX  %s%s%s  %ld,%ld %ldx%ld  style 0x%lX ex 0x%lX  [%s] \"%s\"\n",
                  static_cast<unsigned long long>(reinterpret_cast<uintptr_t>(hwnd)),
                  IsWindowVisible(hwnd) ? "visible" : "hidden", IsIconic(hwnd) ? " minimized" : "",
                  GetForegroundWindow() == hwnd ? " FOREGROUND" : "", r.left, r.top, r.right - r.left, r.bottom - r.top,
                  static_cast<unsigned long>(GetWindowLongW(hwnd, GWL_STYLE)),
                  static_cast<unsigned long>(GetWindowLongW(hwnd, GWL_EXSTYLE)), vmod::narrow(cls).c_str(),
                  vmod::narrow(title).c_str());
    return TRUE;
}

}  // namespace

std::string Probe::cmd_windows() const {
    if (!memory_->live()) return "a snapshot has no windows: see the .txt and .png beside it\n";
    std::string out;
    EnumWindows(list_window, reinterpret_cast<LPARAM>(&out));
    HWND fg = GetForegroundWindow();
    DWORD pid = 0;
    GetWindowThreadProcessId(fg, &pid);
    out += format("foreground: 0x%llX of process %lu%s\n",
                  static_cast<unsigned long long>(reinterpret_cast<uintptr_t>(fg)), pid,
                  pid == GetCurrentProcessId() ? " (this one)" : "");
    return out;
}

std::string Probe::cmd_bytes(const std::vector<std::string>& a) const {
    uint64_t address = 0;
    std::string error;
    if (a.size() < 2 || !address_of(a[1], address, error)) return "rb ADDR [N]: " + error + "\n";
    size_t count = std::min<size_t>(count_arg(a, 2, 16), 4096);
    std::vector<uint8_t> bytes(count);
    if (!memory_->read_exact(static_cast<uintptr_t>(address), bytes.data(), count)) {
        return format("0x%llX (%s): cannot be read\n", static_cast<unsigned long long>(address),
                      where(static_cast<uintptr_t>(address)).c_str());
    }
    std::string out = format("0x%llX (%s):", static_cast<unsigned long long>(address),
                             where(static_cast<uintptr_t>(address)).c_str());
    for (size_t k = 0; k < count; ++k) {
        if (count > 16 && k % 16 == 0) out += format("\n  +0x%03zx ", k);
        out += format(" %02X", bytes[k]);
    }
    return out + "\n";
}

std::string Probe::cmd_read(const std::vector<std::string>& a) const {
    const Type* type = a.size() > 1 ? type_named(a[1]) : nullptr;
    uint64_t address = 0;
    std::string error;
    if (!type) return "r TYPE ADDR: the type is one of i8 u8 i16 u16 i32 u32 i64 u64 f32 f64 ptr\n";
    if (a.size() < 3 || !address_of(a[2], address, error)) return "r TYPE ADDR: " + error + "\n";
    uint64_t bits = 0;
    if (!memory_->read_exact(static_cast<uintptr_t>(address), &bits, type->size)) {
        return format("0x%llX (%s): cannot be read\n", static_cast<unsigned long long>(address),
                      where(static_cast<uintptr_t>(address)).c_str());
    }
    std::string out = format("0x%llX (%s) = %s", static_cast<unsigned long long>(address),
                             where(static_cast<uintptr_t>(address)).c_str(), show(*type, bits).c_str());
    if (std::strcmp(type->name, "ptr") == 0 && bits >= kLowest && bits < kHighest) {
        out += "  -> " + where(static_cast<uintptr_t>(bits));
    }
    return out + "\n";
}

std::string Probe::cmd_text(const std::vector<std::string>& a) const {
    uint64_t address = 0;
    std::string error;
    if (a.size() < 2 || !address_of(a[1], address, error)) return "str ADDR [N]: " + error + "\n";
    size_t count = std::min<size_t>(count_arg(a, 2, 64), 1024);
    std::string out = format("0x%llX: \"", static_cast<unsigned long long>(address));
    for (size_t k = 0; k < count; ++k) {
        char c = 0;
        if (!memory_->read_exact(static_cast<uintptr_t>(address + k), &c, 1) || c == 0) break;
        out += (c >= 32 && c < 127) ? c : '.';
    }
    return out + "\"\n";
}

std::string Probe::cmd_region(const std::vector<std::string>& a) const {
    uint64_t address = 0;
    std::string error;
    if (a.size() < 2 || !address_of(a[1], address, error)) return "region ADDR: " + error + "\n";
    Region region{};
    if (!memory_->region_at(static_cast<uintptr_t>(address), region)) {
        return format("0x%llX (%s): no memory there\n", static_cast<unsigned long long>(address),
                      where(static_cast<uintptr_t>(address)).c_str());
    }
    return format("0x%llX (%s): region 0x%llX + 0x%llx, block 0x%llX, protect 0x%lX, type 0x%lX\n",
                  static_cast<unsigned long long>(address), where(static_cast<uintptr_t>(address)).c_str(),
                  static_cast<unsigned long long>(region.base), static_cast<unsigned long long>(region.size),
                  static_cast<unsigned long long>(region.block), static_cast<unsigned long>(region.protect),
                  static_cast<unsigned long>(region.type));
}

std::string Probe::cmd_watch(const std::vector<std::string>& a) const {
    const Type* type = a.size() > 1 ? type_named(a[1]) : nullptr;
    uint64_t address = 0;
    std::string error;
    if (!type || a.size() < 3 || !address_of(a[2], address, error)) return "watch TYPE ADDR [MS]: " + error + "\n";
    if (!memory_->live()) return "watch needs the running game: a snapshot holds still\n";
    size_t ms = std::min<size_t>(count_arg(a, 3, 5000), 60000);
    std::string out;
    uint64_t before = 0;
    bool have = false;
    size_t changes = 0;
    const ULONGLONG started = GetTickCount64();
    while (GetTickCount64() - started < ms) {
        uint64_t bits = 0;
        if (!memory_->read_exact(static_cast<uintptr_t>(address), &bits, type->size)) return out + "cannot be read\n";
        if (!have || bits != before) {
            if (changes < 200) {
                out += format("%6llu ms  %s\n", static_cast<unsigned long long>(GetTickCount64() - started),
                              show(*type, bits).c_str());
            }
            ++changes;
            before = bits;
            have = true;
        }
        Sleep(20);
    }
    return out + format("%zu value(s) in %zu ms\n", changes, ms);
}

// ---- value scans -------------------------------------------------------------

std::string Probe::cmd_scan(const std::vector<std::string>& a) {
    const Type* type = a.size() > 1 ? type_named(a[1]) : nullptr;
    if (!type || a.size() < 3) return "scan TYPE VALUE (or LO..HI)\n";
    Want want;
    std::string error;
    if (!parse_want(*type, a[2], true, want, error)) return error + "\n";

    hits_.clear();
    last_.clear();
    scan_type_ = type;
    PageVector<Region> regions;
    memory_->regions(true, regions);

    const ULONGLONG started = GetTickCount64();
    size_t bytes = 0;
    bool capped = false;
    const size_t step = type->size;
    for (const Region& r : regions) {
        if (ours(r.base, r.size)) continue;
        bytes += read_region(r, 0, [&](const uint8_t* data, size_t size, uintptr_t address, size_t) {
            for (size_t k = 0; k + step <= size; k += step) {
                uint64_t bits = load(data + k, step);
                if (!matches(*type, want, bits, 0)) continue;
                if (hits_.size() >= kMaxHits) {
                    capped = true;
                    return;
                }
                hits_.push_back(address + k);
                last_.push_back(bits);
            }
        });
        if (capped) break;
    }
    return format("%zu hit(s)%s in %.1f MB of writable memory, %llu ms\n", hits_.size(),
                  capped ? " (stopped at the limit: narrow it with `next`)" : "",
                  static_cast<double>(bytes) / 1048576.0, static_cast<unsigned long long>(GetTickCount64() - started));
}

std::string Probe::cmd_next(const std::vector<std::string>& a) {
    if (!scan_type_) return "no scan yet\n";
    if (a.size() < 2) return "next VALUE|LO..HI|same|changed|up|down\n";
    Want want;
    std::string error;
    if (!parse_want(*scan_type_, a[1], false, want, error)) return error + "\n";
    size_t kept = 0;
    for (size_t k = 0; k < hits_.size(); ++k) {
        uint64_t bits = 0;
        if (!memory_->read_exact(hits_[k], &bits, scan_type_->size)) continue;
        if (!matches(*scan_type_, want, bits, last_[k])) continue;
        hits_[kept] = hits_[k];
        last_[kept] = bits;
        ++kept;
    }
    size_t before = hits_.size();
    hits_.resize(kept);
    last_.resize(kept);
    return format("%zu hit(s) left of %zu\n", kept, before);
}

std::string Probe::cmd_hits(const std::vector<std::string>& a) const {
    if (!scan_type_) return "no scan yet\n";
    size_t count = std::min(count_arg(a, 1, 40), hits_.size());
    std::string out = format("%zu hit(s)\n", hits_.size());
    for (size_t k = 0; k < count; ++k) {
        uint64_t bits = 0;
        bool ok = memory_->read_exact(hits_[k], &bits, scan_type_->size);
        out += format("h%-4zu 0x%llX  %-44s %s\n", k, static_cast<unsigned long long>(hits_[k]),
                      where(hits_[k]).c_str(), ok ? show(*scan_type_, bits).c_str() : "gone");
    }
    return out;
}

/// Pointer paths: who points at (or a little before) the address, who points
/// at those, and so on until a place in the title's own data is reached. Such
/// a place stays where it is from one run of the game to the next.
std::string Probe::cmd_chain(const std::vector<std::string>& a) {
    uint64_t address = 0;
    std::string error;
    if (a.size() < 2 || !address_of(a[1], address, error)) return "chain ADDR [DEPTH] [MAXOFF] [N]: " + error + "\n";
    if (!title_) return "the title is not mapped yet\n";
    if (title_->contains(static_cast<uintptr_t>(address))) {
        return format(
            "the address is in the title's own data, no path is needed:\n    {\"address\": {\"rva\": \"0x%llx\"}, "
            "\"chain\": []}\n",
            static_cast<unsigned long long>(address - title_->base));
    }
    const size_t depth = std::min<size_t>(count_arg(a, 2, 4), 7);
    const uint64_t max_offset = count_arg(a, 3, 0x400);
    const size_t shown = count_arg(a, 4, 30);
    constexpr size_t kWidth = 400;  // places followed per level

    struct Node {
        uintptr_t place;  // where the pointer is
        uint64_t offset;  // what is added to it
        int parent;       // the node this one leads to (-1: the address itself)
        bool fixed;       // the place is in the title's module
    };
    PageVector<Node> nodes;
    struct Target {
        uint64_t address;
        int node;
    };
    PageVector<Target> targets{Target{address, -1}};
    PageVector<Region> regions;
    memory_->regions(true, regions);

    std::string out;
    size_t found = 0;
    const ULONGLONG started = GetTickCount64();
    for (size_t level = 1; level <= depth && !targets.empty(); ++level) {
        std::sort(targets.begin(), targets.end(),
                  [](const Target& x, const Target& y) { return x.address < y.address; });
        const uint64_t lowest = targets.front().address - std::min(targets.front().address, max_offset);
        const uint64_t highest = targets.back().address;
        PageVector<Node> level_nodes;
        for (const Region& r : regions) {
            if (ours(r.base, r.size)) continue;
            read_region(r, 0, [&](const uint8_t* data, size_t size, uintptr_t base, size_t) {
                for (size_t k = 0; k + 8 <= size; k += 8) {
                    uint64_t value = load(data + k, 8);
                    if (value < lowest || value > highest) continue;
                    // The nearest target at or after the value.
                    auto it = std::lower_bound(targets.begin(), targets.end(), value,
                                               [](const Target& t, uint64_t v) { return t.address < v; });
                    if (it == targets.end() || it->address - value > max_offset) continue;
                    if (level_nodes.size() >= 200000) return;
                    uintptr_t place = base + k;
                    level_nodes.push_back(Node{place, it->address - value, it->node, title_->contains(place)});
                }
            });
        }
        // Fixed places are answers; of the others the nearest are followed.
        std::sort(level_nodes.begin(), level_nodes.end(), [](const Node& x, const Node& y) {
            if (x.fixed != y.fixed) return x.fixed;
            return x.offset < y.offset;
        });
        targets.clear();
        size_t fixed_here = 0;
        for (const Node& n : level_nodes) {
            if (n.fixed) {
                ++fixed_here;
                if (found >= shown) continue;
                ++found;
                // From the fixed place outward: [[t+rva]+a]+b
                std::vector<uint64_t> offsets{n.offset};
                for (int p = n.parent; p >= 0; p = nodes[static_cast<size_t>(p)].parent) {
                    offsets.push_back(nodes[static_cast<size_t>(p)].offset);
                }
                std::string expr = format("t+0x%llx", static_cast<unsigned long long>(n.place - title_->base));
                std::string list;
                for (uint64_t off : offsets) {
                    expr = "[" + expr + "]+" + format("0x%llx", static_cast<unsigned long long>(off));
                    list += format("%s\"0x%llx\"", list.empty() ? "" : ", ", static_cast<unsigned long long>(off));
                }
                out += format("%s\n    {\"address\": {\"rva\": \"0x%llx\"}, \"chain\": [%s]}\n", expr.c_str(),
                              static_cast<unsigned long long>(n.place - title_->base), list.c_str());
            } else if (targets.size() < kWidth) {
                nodes.push_back(n);
                targets.push_back(Target{n.place, static_cast<int>(nodes.size() - 1)});
            }
        }
        out += format("# level %zu: %zu pointer(s), %zu of them in the title's own data\n", level, level_nodes.size(),
                      fixed_here);
    }
    return out +
           format("# %zu path(s) shown, %llu ms\n", found, static_cast<unsigned long long>(GetTickCount64() - started));
}

// ---- code and bytes ----------------------------------------------------------

namespace {

/// The words of a command from `from` on as one pattern.
std::optional<vmod::Pattern> pattern_of(const std::vector<std::string>& a, size_t from) {
    std::string text;
    for (size_t k = from; k < a.size(); ++k) text += a[k] + " ";
    return vmod::parse_pattern(text);
}

bool fits(const uint8_t* data, const vmod::Pattern& pattern) {
    for (size_t k = 0; k < pattern.bytes.size(); ++k) {
        if ((data[k] & pattern.mask[k]) != (pattern.bytes[k] & pattern.mask[k])) return false;
    }
    return true;
}

}  // namespace

std::string Probe::cmd_pattern(const std::vector<std::string>& a) {
    if (!title_) return "the title is not mapped yet\n";
    const size_t count = 30;
    auto pattern = pattern_of(a, 1);
    if (!pattern || pattern->bytes.empty() || pattern->bytes.size() > kOverlap)
        return "pat PATTERN...: hex bytes, ?? for any\n";
    const size_t length = pattern->bytes.size();
    std::string out;
    size_t found = 0;
    for (const vmod::Section& s : title_->sections) {
        if (!s.executable) continue;
        read_region(Region{s.begin, s.size, 0, 0, title_->base}, length - 1,
                    [&](const uint8_t* data, size_t size, uintptr_t base, size_t fresh) {
                        for (size_t k = 0; k < fresh && k + length <= size; ++k) {
                            if (!fits(data + k, *pattern)) continue;
                            ++found;
                            if (found <= count) {
                                out += format("t+0x%llx\n", static_cast<unsigned long long>(base + k - title_->base));
                            }
                        }
                    });
    }
    return format("%zu%s match(es)\n", std::min(found, count), found > count ? "+" : "") + out;
}

std::string Probe::cmd_xref(const std::vector<std::string>& a) {
    uint64_t target = 0;
    std::string error;
    if (a.size() < 2 || !address_of(a[1], target, error)) return "xref ADDR [N]: " + error + "\n";
    if (!title_) return "the title is not mapped yet\n";
    const size_t shown = count_arg(a, 2, 40);
    std::string out;
    size_t found = 0;
    for (const vmod::Section& s : title_->sections) {
        if (!s.executable) continue;
        read_region(Region{s.begin, s.size, 0, 0, title_->base}, 8,
                    [&](const uint8_t* data, size_t size, uintptr_t base, size_t fresh) {
                        for (size_t k = 0; k < fresh && k + 4 <= size; ++k) {
                            int32_t rel;
                            std::memcpy(&rel, data + k, 4);
                            if (base + k + 4 + static_cast<int64_t>(rel) != target) continue;
                            ++found;
                            if (found > shown) continue;
                            // The operand is at k; show the bytes that lead up to it.
                            std::string lead;
                            for (size_t b = k >= 3 ? k - 3 : 0; b < k; ++b) lead += format("%02X ", data[b]);
                            const char* kind = k >= 1 && data[k - 1] == 0xE8   ? "  call"
                                               : k >= 1 && data[k - 1] == 0xE9 ? "  jmp"
                                                                               : "";
                            out += format("t+0x%llx  %s[rel32]%s\n",
                                          static_cast<unsigned long long>(base + k - title_->base), lead.c_str(), kind);
                        }
                    });
    }
    return out + format("%zu reference(s)\n", found);
}

std::string Probe::cmd_find(const std::vector<std::string>& a, const std::string& rest) {
    std::optional<vmod::Pattern> pattern;
    if (a[0] == "findb") {
        pattern = pattern_of(a, 1);
    } else {
        vmod::Pattern p;
        for (char c : rest) {
            p.bytes.push_back(static_cast<uint8_t>(c));
            p.mask.push_back(0xFF);
            if (a[0] == "findstrw") {
                p.bytes.push_back(0);
                p.mask.push_back(0xFF);
            }
        }
        if (!p.bytes.empty()) pattern = std::move(p);
    }
    if (!pattern || pattern->bytes.empty() || pattern->bytes.size() > kOverlap) return "nothing to look for\n";
    if (pattern->mask[0] != 0xFF) return "the first byte of the pattern must be given\n";

    PageVector<Region> regions;
    memory_->regions(false, regions);
    const size_t length = pattern->bytes.size();
    const uint8_t first = pattern->bytes[0];
    constexpr size_t kShown = 60;
    std::string out;
    size_t found = 0;
    size_t bytes = 0;
    const ULONGLONG started = GetTickCount64();
    for (const Region& r : regions) {
        if (ours(r.base, r.size)) continue;
        bytes += read_region(r, length - 1, [&](const uint8_t* data, size_t size, uintptr_t base, size_t fresh) {
            const uint8_t* at = data;
            const uint8_t* end = data + std::min(fresh, size);
            while (at < end &&
                   (at = static_cast<const uint8_t*>(std::memchr(at, first, static_cast<size_t>(end - at))))) {
                size_t k = static_cast<size_t>(at - data);
                if (k + length <= size && fits(at, *pattern)) {
                    ++found;
                    if (found <= kShown) {
                        out +=
                            format("0x%llX  %s\n", static_cast<unsigned long long>(base + k), where(base + k).c_str());
                    }
                }
                ++at;
            }
        });
    }
    return out + format("%zu match(es) in %.1f MB, %llu ms\n", found, static_cast<double>(bytes) / 1048576.0,
                        static_cast<unsigned long long>(GetTickCount64() - started));
}

// ---- snapshots ---------------------------------------------------------------

void Probe::set_record_root(const std::filesystem::path& root, const Recorder::Options& options) {
    record_root_ = root;
    record_options_ = options;
}

std::filesystem::path Probe::record_dir() const { return recorder_ ? recorder_->dir() : std::filesystem::path(); }

size_t Probe::snapshots_taken() const { return recorder_ ? recorder_->taken() : 0; }

bool Probe::start_recording(std::string& error) {
    if (recorder_) return true;
    if (!memory_->live()) {
        error = "a snapshot is taken in the running game";
        return false;
    }
    if (record_root_.empty()) {
        error = "no folder for recordings was set";
        return false;
    }
    try {
        auto recorder = std::make_unique<Recorder>();
        if (!recorder->open(record_root_ / vmod::timestamp_compact(), record_options_, error)) return false;
        recorder_ = std::move(recorder);
        return true;
    } catch (const std::exception&) {
        error = "no memory for the recorder";
        return false;
    }
}

bool Probe::snapshot(const std::string& label, Recorder::Result& out, std::string& error) {
    if (!start_recording(error)) return false;
    try {
        const std::string name = format("%02zu", recorder_->taken() + 1);
        const bool ok = recorder_->take(name, label, title_, out, error);
        if (!out.file.empty()) {
            std::string notes =
                format("snapshot %s  %s\n", name.c_str(), vmod::timestamp_iso().c_str()) + label + "\n\n";
            notes += format(
                "%zu region(s), %.1f MB: %llu page(s) of zeros, %llu known, %llu new (%.1f MB written), "
                "%llu missing, %u ms\n\n",
                out.regions, static_cast<double>(out.pages) * kPage / 1048576.0,
                static_cast<unsigned long long>(out.zero), static_cast<unsigned long long>(out.known),
                static_cast<unsigned long long>(out.fresh), static_cast<double>(out.bytes_written) / 1048576.0,
                static_cast<unsigned long long>(out.missing), out.ms);
            notes += cmd_info() + "\n" + cmd_windows();
            vmod::write_file_atomic(recorder_->dir() / (name + ".txt"), notes);
        }
        return ok;
    } catch (const std::exception&) {
        error = "no memory for the snapshot";
        return false;
    }
}

std::string Probe::cmd_snap(const std::string& label) {
    Recorder::Result result;
    std::string error;
    const bool ok = snapshot(label, result, error);
    std::string out;
    if (!result.file.empty()) {
        out = "saved " + result.file.string() +
              format(": %.1f MB of memory in %zu region(s), %.1f MB new on disk, %u ms\n",
                     static_cast<double>(result.pages) * kPage / 1048576.0, result.regions,
                     static_cast<double>(result.bytes_written) / 1048576.0, result.ms);
    }
    if (!ok) out += "no snapshot: " + error + "\n";
    return out;
}

bool Probe::open_session(const std::filesystem::path& dir, std::string& error) {
    auto session = Session::open(dir, error);
    if (!session) return false;
    session_ = std::move(session);
    hits_.clear();
    last_.clear();
    scan_type_ = nullptr;
    cmd_use({"use", "1"});
    return true;
}

std::string Probe::cmd_snaps() const {
    if (!session_) return "no recording is open (tools\\snap.ps1 opens one)\n";
    std::string out;
    for (size_t k = 0; k < session_->count(); ++k) {
        const Snapshot& snap = session_->at(k);
        FILETIME utc{static_cast<DWORD>(snap.header().time), static_cast<DWORD>(snap.header().time >> 32)};
        FILETIME local{};
        SYSTEMTIME st{};
        FileTimeToLocalFileTime(&utc, &local);
        FileTimeToSystemTime(&local, &st);
        out += format("%c%2zu  %-6s %02u:%02u:%02u  %8.1f MB  ", k == current_ ? '*' : ' ', k + 1, snap.name().c_str(),
                      st.wHour, st.wMinute, st.wSecond,
                      static_cast<double>(snap.header().page_count) * kPage / 1048576.0) +
               snap.label() + "\n";
    }
    return out;
}

std::string Probe::cmd_use(const std::vector<std::string>& a) {
    if (!session_) return "no recording is open (tools\\snap.ps1 opens one)\n";
    auto index = a.size() > 1 ? session_->find(a[1]) : std::nullopt;
    if (!index) return "use N: one of the snapshots that the command snaps lists\n";
    current_ = *index;
    const Snapshot& snap = session_->at(current_);
    memory_ = &snap;
    if (auto title = snap.title()) title_ = *title;
    return format("snapshot %zu (%s): ", current_ + 1, snap.name().c_str()) + snap.label() + "\n";
}

bool Probe::snapshots_of(const std::string& list, std::vector<const Snapshot*>& out, std::string& error) const {
    size_t at = 0;
    while (at <= list.size()) {
        size_t end = list.find(',', at);
        if (end == std::string::npos) end = list.size();
        const std::string one = list.substr(at, end - at);
        at = end + 1;
        if (one.empty()) continue;
        auto index = session_->find(one);
        if (!index) {
            error = "no snapshot " + one;
            return false;
        }
        out.push_back(&session_->at(*index));
    }
    if (out.empty()) error = "a list of snapshots is numbers with commas: 1,3,5";
    return !out.empty();
}

/// A state the game is in or not (a phone that is open, a menu, a car the
/// player sits in) shows as places that hold one value whenever it is off
/// and another whenever it is on. What merely changed over time fails one
/// of the two, as long as off and on take turns in the recording.
std::string Probe::cmd_flag(const std::vector<std::string>& a) {
    if (!session_) return "flag works on a recording (tools\\snap.ps1 opens one)\n";
    std::vector<const Snapshot*> off, on;
    std::string error;
    if (a.size() < 3 || !snapshots_of(a[1], off, error) || !snapshots_of(a[2], on, error)) {
        return "flag OFF ON [TYPE] [N], for example: flag 1,3,5 2,4,6 u32\n" + (error.empty() ? "" : error + "\n");
    }
    const Type* type = type_named(a.size() > 3 ? a[3] : "u32");
    if (!type) return "the type is one of i8 u8 i16 u16 i32 u32 i64 u64 f32 f64 ptr\n";
    const size_t shown = count_arg(a, 4, 60);
    const size_t step = type->size;

    hits_.clear();
    last_.clear();
    scan_type_ = type;
    PageVector<uint64_t> was;
    PageVector<Region> regions;
    off[0]->regions(true, regions);
    std::vector<const uint8_t*> content(off.size() + on.size());
    size_t pages = 0, differing = 0;
    bool capped = false;
    for (const Region& r : regions) {
        for (uintptr_t address = r.base; address < r.base + r.size && !capped; address += kPage) {
            ++pages;
            // Equal names are equal content: most pages are done here.
            if (off[0]->page_id(address) == on[0]->page_id(address)) continue;
            bool all = true;
            size_t n = 0;
            for (const Snapshot* s : off) all = (content[n++] = s->page(s->page_id(address))) != nullptr && all;
            for (const Snapshot* s : on) all = (content[n++] = s->page(s->page_id(address))) != nullptr && all;
            if (!all) continue;
            ++differing;
            const uint8_t* p_off = content[0];
            const uint8_t* p_on = content[off.size()];
            for (size_t k = 0; k + step <= kPage; k += step) {
                if (std::memcmp(p_off + k, p_on + k, step) == 0) continue;
                bool steady = true;
                for (size_t i = 1; i < off.size() && steady; ++i)
                    steady = std::memcmp(content[i] + k, p_off + k, step) == 0;
                for (size_t i = 1; i < on.size() && steady; ++i) {
                    steady = std::memcmp(content[off.size() + i] + k, p_on + k, step) == 0;
                }
                if (!steady) continue;
                if (hits_.size() >= kMaxHits) {
                    capped = true;
                    break;
                }
                hits_.push_back(address + k);
                was.push_back(load(p_off + k, step));
                last_.push_back(load(p_on + k, step));
            }
        }
        if (capped) break;
    }

    // The title's own data first: those places are the same in every run.
    size_t fixed = 0;
    if (title_) {
        auto first = std::lower_bound(hits_.begin(), hits_.end(), title_->base);
        auto last = std::lower_bound(hits_.begin(), hits_.end(), title_->base + title_->size);
        const auto from = first - hits_.begin();
        const auto to = last - hits_.begin();
        fixed = static_cast<size_t>(to - from);
        std::rotate(hits_.begin(), hits_.begin() + from, hits_.begin() + to);
        std::rotate(was.begin(), was.begin() + from, was.begin() + to);
        std::rotate(last_.begin(), last_.begin() + from, last_.begin() + to);
    }

    std::string out = format(
        "%zu place(s)%s hold one value in {%s} and another in {%s}; %zu of them in the title's own data\n"
        "(%zu of %zu page(s) differed)\n",
        hits_.size(), capped ? " (stopped at the limit)" : "", a[1].c_str(), a[2].c_str(), fixed, differing, pages);
    // Where they are, by block of memory: a state often lives in one object.
    struct Block {
        uintptr_t base;
        size_t count;
    };
    std::vector<Block> blocks;
    for (size_t k = fixed; k < hits_.size(); ++k) {
        Region region{};
        const uintptr_t block = memory_->region_at(hits_[k], region) ? region.block : 0;
        if (!blocks.empty() && blocks.back().base == block) {
            ++blocks.back().count;
            continue;
        }
        auto it = std::find_if(blocks.begin(), blocks.end(), [&](const Block& b) { return b.base == block; });
        if (it != blocks.end()) {
            ++it->count;
            std::swap(*it, blocks.back());  // the next hit is most likely in the same block
        } else {
            blocks.push_back(Block{block, 1});
        }
    }
    std::sort(blocks.begin(), blocks.end(), [](const Block& x, const Block& y) { return x.count > y.count; });
    for (size_t k = 0; k < blocks.size() && k < 12; ++k) {
        out += format("  block 0x%llX: %zu\n", static_cast<unsigned long long>(blocks[k].base), blocks[k].count);
    }
    for (size_t k = 0; k < hits_.size() && k < shown; ++k) {
        out += format("h%-4zu 0x%llX  %-40s %s -> %s\n", k, static_cast<unsigned long long>(hits_[k]),
                      where(hits_[k]).c_str(), show(*type, was[k]).c_str(), show(*type, last_[k]).c_str());
    }
    return out;
}

/// Something counted or moved through (the icon the cursor is on, a page, a
/// number that goes up with every step) shows as a value that changes by the
/// same amount from each snapshot of the list to the next.
std::string Probe::cmd_seq(const std::vector<std::string>& a) {
    if (!session_) return "seq works on a recording (tools\\snap.ps1 opens one)\n";
    std::vector<const Snapshot*> list;
    std::string error;
    if (a.size() < 2 || !snapshots_of(a[1], list, error) || list.size() < 3) {
        return "seq LIST [TYPE] [N] with three snapshots or more, for example: seq 4,5,6 u32\n" +
               (error.empty() ? "" : error + "\n");
    }
    const Type* type = type_named(a.size() > 2 ? a[2] : "u32");
    if (!type) return "the type is one of i8 u8 i16 u16 i32 u32 i64 u64 f32 f64 ptr\n";
    const size_t shown = count_arg(a, 3, 60);
    const size_t step = type->size;

    hits_.clear();
    last_.clear();
    scan_type_ = type;
    PageVector<uint64_t> first_value;
    PageVector<Region> regions;
    list[0]->regions(true, regions);
    std::vector<const uint8_t*> content(list.size());
    bool capped = false;
    for (const Region& r : regions) {
        for (uintptr_t address = r.base; address < r.base + r.size && !capped; address += kPage) {
            if (list[0]->page_id(address) == list[1]->page_id(address)) continue;
            bool all = true;
            for (size_t n = 0; n < list.size(); ++n) {
                all = (content[n] = list[n]->page(list[n]->page_id(address))) != nullptr && all;
            }
            if (!all) continue;
            for (size_t k = 0; k + step <= kPage; k += step) {
                if (std::memcmp(content[0] + k, content[1] + k, step) == 0) continue;
                const double v0 = as_number(*type, load(content[0] + k, step));
                const double d = as_number(*type, load(content[1] + k, step)) - v0;
                if (!(d != 0) || !std::isfinite(d)) continue;
                const double slack = type->is_float ? std::max(1e-6, std::fabs(d) * 1e-4) : 0.0;
                bool even = true;
                for (size_t n = 2; n < list.size() && even; ++n) {
                    const double expected = v0 + d * static_cast<double>(n);
                    even = std::fabs(as_number(*type, load(content[n] + k, step)) - expected) <= slack;
                }
                if (!even) continue;
                if (hits_.size() >= kMaxHits) {
                    capped = true;
                    break;
                }
                hits_.push_back(address + k);
                first_value.push_back(load(content[0] + k, step));
                last_.push_back(load(content[list.size() - 1] + k, step));
            }
        }
        if (capped) break;
    }
    std::string out = format("%zu place(s)%s change by the same step through {%s}\n", hits_.size(),
                             capped ? " (stopped at the limit)" : "", a[1].c_str());
    for (size_t k = 0; k < hits_.size() && k < shown; ++k) {
        out += format("h%-4zu 0x%llX  %-40s %s ... %s\n", k, static_cast<unsigned long long>(hits_[k]),
                      where(hits_[k]).c_str(), show(*type, first_value[k]).c_str(), show(*type, last_[k]).c_str());
    }
    return out;
}

// ---- writing: experiments only ------------------------------------------------

namespace {

bool poke(uint64_t address, const void* bytes, size_t size) {
    SIZE_T done = 0;
    return WriteProcessMemory(GetCurrentProcess(), reinterpret_cast<void*>(address), bytes, size, &done) &&
           done == size;
}

}  // namespace

std::string Probe::cmd_write(const std::vector<std::string>& a) {
    const Type* type = a.size() > 1 ? type_named(a[1]) : nullptr;
    uint64_t address = 0;
    std::string error;
    if (!type) return "w TYPE ADDR VALUE: the type is one of i8 u8 i16 u16 i32 u32 i64 u64 f32 f64 ptr\n";
    if (a.size() < 4 || !address_of(a[2], address, error)) return "w TYPE ADDR VALUE: " + error + "\n";
    uint64_t bits = 0;
    if (type->is_float) {
        char* end = nullptr;
        const double value = std::strtod(a[3].c_str(), &end);
        if (end == a[3].c_str() || *end != 0) return "w: not a number: " + a[3] + "\n";
        if (type->size == 4) {
            const float narrow = static_cast<float>(value);
            std::memcpy(&bits, &narrow, 4);
        } else {
            std::memcpy(&bits, &value, 8);
        }
    } else if (!a[3].empty() && a[3][0] == '-') {
        auto number = vmod::parse_int(a[3]);
        if (!number) return "w: not a number: " + a[3] + "\n";
        bits = static_cast<uint64_t>(*number);
    } else if (!address_of(a[3], bits, error)) {
        return "w: the value: " + error + "\n";
    }
    uint64_t before = 0;
    const bool had = memory_->read_exact(static_cast<uintptr_t>(address), &before, type->size);
    if (!poke(address, &bits, type->size)) {
        return format("0x%llX (%s): cannot be written\n", static_cast<unsigned long long>(address),
                      where(static_cast<uintptr_t>(address)).c_str());
    }
    uint64_t now = 0;
    std::memcpy(&now, &bits, type->size);
    return format("0x%llX: %s -> %s\n", static_cast<unsigned long long>(address),
                  had ? show(*type, before).c_str() : "?", show(*type, now).c_str());
}

std::string Probe::cmd_write_bytes(const std::vector<std::string>& a) {
    uint64_t address = 0;
    std::string error;
    if (a.size() < 3 || !address_of(a[1], address, error)) return "wb ADDR BYTE...: " + error + "\n";
    std::vector<uint8_t> bytes;
    for (size_t k = 2; k < a.size(); ++k) {
        char* end = nullptr;
        const unsigned long value = std::strtoul(a[k].c_str(), &end, 16);
        if (end == a[k].c_str() || *end != 0 || value > 0xFF) return "wb: not a byte: " + a[k] + "\n";
        bytes.push_back(static_cast<uint8_t>(value));
    }
    if (!poke(address, bytes.data(), bytes.size())) {
        return format("0x%llX (%s): cannot be written\n", static_cast<unsigned long long>(address),
                      where(static_cast<uintptr_t>(address)).c_str());
    }
    return format("0x%llX: %zu byte(s) written\n", static_cast<unsigned long long>(address), bytes.size());
}

std::string Probe::cmd_copy(const std::vector<std::string>& a) {
    uint64_t to = 0;
    uint64_t from = 0;
    std::string error;
    if (a.size() < 4 || !address_of(a[1], to, error) || !address_of(a[2], from, error)) {
        return "cp DST SRC N: " + error + "\n";
    }
    const size_t count = std::min<size_t>(count_arg(a, 3, 0), size_t{1} << 20);
    if (count == 0) return "cp DST SRC N: how many bytes?\n";
    std::vector<uint8_t> bytes(count);
    if (!memory_->read_exact(static_cast<uintptr_t>(from), bytes.data(), count)) {
        return format("0x%llX: cannot be read\n", static_cast<unsigned long long>(from));
    }
    if (!poke(to, bytes.data(), count))
        return format("0x%llX: cannot be written\n", static_cast<unsigned long long>(to));
    return format("0x%llX <- 0x%llX: %zu byte(s) copied\n", static_cast<unsigned long long>(to),
                  static_cast<unsigned long long>(from), count);
}

std::string Probe::cmd_alloc(const std::vector<std::string>& a) {
    const size_t count = std::min<size_t>(count_arg(a, 1, 0), size_t{64} << 20);
    if (count == 0) return "alloc N: how many bytes?\n";
    // Never given back: what the title was told about must stay readable.
    void* memory = VirtualAlloc(nullptr, count + 32, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    if (!memory) return format("alloc: no memory (error %lu)\n", GetLastError());
    // 32 bytes in: the 16 in front are there for a header like the title's heap writes.
    return format("0x%llX  (%zu zeroed bytes; 32 more in front)\n",
                  static_cast<unsigned long long>(reinterpret_cast<uintptr_t>(memory) + 32), count);
}

// ---- mods: a new build without a new game --------------------------------------
//
// The layer loads mods once, when it starts, so trying a change to a mod's
// code costs a restart of the game. Instead the probe can take a mod out of
// the running process and bring a new build of it in (docs/kb/hot-reload.md).
//
// What is mapped is always a copy under a name of its own: Windows keeps a
// mapped file locked, and the build has to write the next VodkaShop.dll
// while this one runs. A mod finds its folder by its DLL's name, so the copy
// is told the folder instead (`vmod::mod_home`).
//
// A DLL can only be unloaded once it has stopped: no thread of its own, no
// hook that leads into it, no window whose procedure it holds. Only the mod
// can see to that, in its exported `int vmod_shutdown()`, which answers 1
// when FreeLibrary is safe. The probe never unloads after a 0, never a DLL
// of the layer's that cannot be asked, and never one whose threads still run.

namespace {

/// The words of a command, where "..." keeps the spaces of a path together.
std::vector<std::string> quoted_words(const std::string& line) {
    std::vector<std::string> out;
    size_t at = 0;
    while (at < line.size()) {
        while (at < line.size() && (line[at] == ' ' || line[at] == '\t')) ++at;
        if (at >= line.size()) break;
        std::string word;
        bool quoted = false;
        for (; at < line.size(); ++at) {
            const char c = line[at];
            if (c == '"') {
                quoted = !quoted;
                continue;
            }
            if (!quoted && (c == ' ' || c == '\t')) break;
            word += c;
        }
        out.push_back(std::move(word));
    }
    return out;
}

std::string text_of(const std::filesystem::path& path) { return vmod::narrow(path.wstring()); }

std::string hex_of(uintptr_t value) { return format("0x%llX", static_cast<unsigned long long>(value)); }

bool same_file(const std::filesystem::path& a, const std::filesystem::path& b) {
    return _wcsicmp(a.c_str(), b.c_str()) == 0;
}

std::filesystem::path full_path(const std::string& text) {
    std::error_code ec;
    std::filesystem::path path = std::filesystem::absolute(std::filesystem::path(vmod::widen(text)), ec);
    return ec ? std::filesystem::path(vmod::widen(text)) : path.lexically_normal();
}

struct Image {
    uintptr_t base = 0;
    size_t size = 0;
    std::filesystem::path file;
};

/// What is mapped under this module handle now; false when nothing is.
bool image_of(HMODULE module, Image& out) {
    MODULEINFO info{};
    if (!module || !GetModuleInformation(GetCurrentProcess(), module, &info, sizeof info)) return false;
    out.base = reinterpret_cast<uintptr_t>(info.lpBaseOfDll);
    out.size = info.SizeOfImage;
    out.file = vmod::module_path(module);
    return !out.file.empty();
}

/// How many threads that began at an address inside the image are still
/// running: a mod's own threads. (Windows keeps where a thread was started.)
size_t threads_started_in(const Image& image) {
    using Query = LONG(NTAPI*)(HANDLE, int, void*, ULONG, ULONG*);
    constexpr int kWin32StartAddress = 9;  // ThreadQuerySetWin32StartAddress
    HMODULE ntdll = GetModuleHandleW(L"ntdll.dll");
    const auto query =
        ntdll ? reinterpret_cast<Query>(reinterpret_cast<void*>(GetProcAddress(ntdll, "NtQueryInformationThread")))
              : nullptr;
    if (!query) return 0;
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
    if (snap == INVALID_HANDLE_VALUE) return 0;
    size_t count = 0;
    THREADENTRY32 te{};
    te.dwSize = sizeof te;
    if (Thread32First(snap, &te)) {
        do {
            if (te.th32OwnerProcessID != GetCurrentProcessId()) continue;
            HANDLE thread = OpenThread(THREAD_QUERY_INFORMATION | SYNCHRONIZE, FALSE, te.th32ThreadID);
            if (!thread) continue;
            uintptr_t start = 0;
            if (query(thread, kWin32StartAddress, &start, sizeof start, nullptr) >= 0 && start >= image.base &&
                start - image.base < image.size && WaitForSingleObject(thread, 0) == WAIT_TIMEOUT) {
                ++count;
            }
            CloseHandle(thread);
        } while (Thread32Next(snap, &te));
    }
    CloseHandle(snap);
    return count;
}

/// The module this code is in: the probe's DLL (or a test's executable).
HMODULE own_module() {
    static const char anchor = 0;
    HMODULE self = nullptr;
    GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                       reinterpret_cast<LPCWSTR>(&anchor), &self);
    return self;
}

/// A copy `load` made: <name>.hot-<process>-<number>.dll.
bool is_shadow(const std::filesystem::path& file) {
    return file.filename().wstring().find(L".hot-") != std::wstring::npos &&
           _wcsicmp(file.extension().c_str(), L".dll") == 0;
}

}  // namespace

void Probe::set_shadow_dir(const std::filesystem::path& dir) {
    shadow_dir_ = dir;
    // Copies an earlier game left behind: nothing has them mapped any more.
    // (One that another running process still maps cannot be removed, and stays.)
    std::error_code ec;
    std::vector<std::filesystem::path> stale;
    for (const std::filesystem::directory_entry& entry : std::filesystem::directory_iterator(dir, ec)) {
        if (is_shadow(entry.path())) stale.push_back(entry.path());
    }
    for (const std::filesystem::path& file : stale) std::filesystem::remove(file, ec);
}

Probe::LoadedMod* Probe::find_loaded(const std::string& name) {
    for (LoadedMod& mod : loaded_) {
        if (vmod::lower(mod.name) == vmod::lower(name)) return &mod;
    }
    return nullptr;
}

std::string Probe::cmd_load(const std::vector<std::string>& a) {
    if (a.size() < 2 || a.size() > 3)
        return "load PATH [FOLDER]: the mod's DLL, and the folder it keeps its files in\n";
    const std::filesystem::path original = full_path(a[1]);
    std::error_code ec;
    if (!std::filesystem::is_regular_file(original, ec)) return "load: no such file: " + text_of(original) + "\n";
    const std::string name = text_of(original.filename());
    if (find_loaded(name)) return "load: " + name + " is loaded already (`reload` puts a new build in its place)\n";
    if (GetModuleHandleW(original.filename().c_str())) {
        return "load: a module called " + name + " is in the process already (`unload " + name +
               "` first, or `reload`)\n";
    }
    const std::filesystem::path data = a.size() > 2 ? full_path(a[2]) : original.parent_path() / original.stem();

    std::filesystem::path dir = shadow_dir_;
    if (dir.empty()) dir = std::filesystem::temp_directory_path(ec) / "vmod-hot";
    std::filesystem::create_directories(dir, ec);
    std::filesystem::path shadow;
    do {
        shadow = dir / (original.stem().wstring() + L".hot-" + std::to_wstring(GetCurrentProcessId()) + L"-" +
                        std::to_wstring(++loads_) + L".dll");
    } while (std::filesystem::exists(shadow, ec));
    if (!CopyFileW(original.c_str(), shadow.c_str(), TRUE)) {
        return format("load: the DLL could not be copied (error %lu) to ", GetLastError()) + text_of(shadow) + "\n";
    }

    // The mod asks for its folder while it is being loaded, and only then.
    const std::wstring variable = vmod::data_dir_variable(shadow);
    SetEnvironmentVariableW(variable.c_str(), data.c_str());
    HMODULE module = LoadLibraryW(shadow.c_str());
    const DWORD error = GetLastError();
    SetEnvironmentVariableW(variable.c_str(), nullptr);
    if (!module) {
        DeleteFileW(shadow.c_str());
        return format("load: Windows did not load %s (error %lu)\n", name.c_str(), error);
    }
    // Held twice. The layer keeps the handle of the build it loaded itself,
    // and a copy is often mapped at that very address: should the layer free
    // "its" mod when the game ends, this one stays mapped under its threads.
    LoadLibraryW(shadow.c_str());
    LoadedMod mod;
    mod.name = name;
    mod.original = original;
    mod.shadow = shadow;
    mod.data = data;
    mod.base = reinterpret_cast<uintptr_t>(module);
    loaded_.push_back(mod);
    std::string out = "loaded " + name + " at " + hex_of(mod.base) + " from a copy of " + text_of(original) + "\n";
    out += "  the copy: " + text_of(shadow) + "\n  its folder: " + text_of(data) + "\n";
    if (!GetProcAddress(module, "vmod_shutdown")) {
        out += "  it does not export vmod_shutdown: it can be unloaded only if it leaves no thread running\n";
    }
    return out;
}

bool Probe::unload_mod(const std::string& given, std::string& out) {
    // A file name and nothing else: what is unloaded is a mod, called what `loaded` calls it.
    if (given.empty() || given.find_first_of("\\/:") != std::string::npos) {
        out += "unload NAME: the mod's file name, such as VodkaShop.dll (see `loaded`)\n";
        return false;
    }
    const std::string name = given.find('.') == std::string::npos ? given + ".dll" : given;
    LoadedMod* ours = find_loaded(name);
    const HMODULE module = ours ? reinterpret_cast<HMODULE>(ours->base) : GetModuleHandleW(vmod::widen(name).c_str());
    Image image;
    const bool mapped = image_of(module, image) && (!ours || same_file(image.file, ours->shadow));
    if (!mapped) {
        if (!ours) {
            out += "unload: " + name + " is not loaded\n";
            return false;
        }
        // Somebody else unloaded it; only the copy is left to tidy up.
        std::error_code ec;
        std::filesystem::remove(ours->shadow, ec);
        loaded_.erase(loaded_.begin() + (ours - loaded_.data()));
        out += name + " was not loaded any more\n";
        return true;
    }
    if (module == GetModuleHandleW(nullptr) || module == own_module() || (title_ && title_->base == image.base)) {
        out += "unload: " + name + " is the game, its title or the probe itself: it stays\n";
        return false;
    }

    using Shutdown = int (*)();
    const auto shutdown = reinterpret_cast<Shutdown>(reinterpret_cast<void*>(GetProcAddress(module, "vmod_shutdown")));
    if (!shutdown && !ours) {
        out += "unload: " + name + " does not export vmod_shutdown: it cannot be asked to stop, so it stays loaded\n";
        return false;
    }
    if (shutdown && shutdown() == 0) {
        out +=
            "unload: " + name + " cannot stop now (its vmod_shutdown answered 0; its log says why): it stays loaded\n";
        return false;
    }
    // The mod's word is taken for its hooks and windows. Its threads can be
    // counted: one that is still running would run code that is gone.
    size_t threads = threads_started_in(image);
    for (int waited = 0; threads != 0 && waited < 1000; waited += 20) {
        Sleep(20);
        threads = threads_started_in(image);
    }
    if (threads != 0) {
        out +=
            format("unload: %zu thread(s) that %s started are still running: it stays loaded\n", threads, name.c_str());
        return false;
    }

    // Once for each time it was loaded: by the layer, by `load`, by anyone who
    // asked for it by name since. It is gone when its file is no longer what
    // is mapped there.
    int freed = 0;
    bool gone = false;
    while (!gone && freed < 64 && FreeLibrary(module)) {
        ++freed;
        Image now;
        gone = !image_of(module, now) || !same_file(now.file, image.file);
    }
    if (!gone) {
        out += "unload: " + name +
               " has stopped, but Windows keeps it mapped (it is pinned, or another module needs it)\n";
        return false;
    }
    // (`load` holds a mod twice, the layer once.)
    out += "unloaded " + name + " (it was at " + hex_of(image.base) +
           (freed > (ours ? 2 : 1) ? format(", held %d times", freed) : "") + ")\n";
    if (ours) {
        std::error_code ec;
        if (!std::filesystem::remove(ours->shadow, ec))
            out += "  its copy could not be removed: " + text_of(ours->shadow) + "\n";
        loaded_.erase(loaded_.begin() + (ours - loaded_.data()));
    }
    return true;
}

std::string Probe::cmd_unload(const std::vector<std::string>& a) {
    if (a.size() != 2) return "unload NAME: the mod's file name, such as VodkaShop.dll (see `loaded`)\n";
    std::string out;
    unload_mod(a[1], out);
    return out;
}

std::string Probe::cmd_reload(const std::vector<std::string>& a) {
    if (a.size() < 2 || a.size() > 3)
        return "reload PATH [FOLDER]: the mod's new DLL, and the folder it keeps its files in\n";
    const std::filesystem::path original = full_path(a[1]);
    std::error_code ec;
    // Before anything is taken out: with no new build there would be no mod.
    if (!std::filesystem::is_regular_file(original, ec)) return "reload: no such file: " + text_of(original) + "\n";
    const std::string name = text_of(original.filename());

    // The mod keeps its folder, unless another is given: the one it was told,
    // or the one beside the DLL the layer loaded.
    std::string folder = a.size() > 2 ? a[2] : std::string();
    const LoadedMod* ours = find_loaded(name);
    const HMODULE theirs = ours ? nullptr : GetModuleHandleW(original.filename().c_str());
    if (folder.empty() && ours) folder = text_of(ours->data);
    if (folder.empty() && theirs) {
        const std::filesystem::path file = vmod::module_path(theirs);
        folder = text_of(file.parent_path() / file.stem());
    }

    std::string out;
    const bool was_there = ours || theirs;
    if (was_there && !unload_mod(name, out)) return out + "reload: nothing was loaded, the mod is as it was\n";
    std::vector<std::string> load{"load", text_of(original)};
    if (!folder.empty()) load.push_back(folder);
    const std::string loaded = cmd_load(load);
    if (was_there && loaded.rfind("loaded ", 0) != 0) {
        return out + loaded + "reload: " + name +
               " is out and its new build did not come in: the game runs without it (`load` brings it back)\n";
    }
    return out + loaded;
}

std::string Probe::cmd_loaded() {
    std::string out;
    for (auto it = loaded_.begin(); it != loaded_.end();) {
        Image image;
        if (!image_of(reinterpret_cast<HMODULE>(it->base), image) || !same_file(image.file, it->shadow)) {
            it = loaded_.erase(it);  // unloaded by somebody else
            continue;
        }
        out += it->name + "  " + hex_of(it->base) + "  brought in by `load` from " + text_of(it->original) + "\n";
        out += "  the copy: " + text_of(it->shadow) + "\n  its folder: " + text_of(it->data) + "\n";
        ++it;
    }
    // And what the layer loaded itself, as far as it can be asked to stop.
    static HMODULE modules[2048];
    DWORD bytes = 0;
    if (EnumProcessModules(GetCurrentProcess(), modules, sizeof modules, &bytes)) {
        const size_t count = std::min<size_t>(bytes / sizeof(HMODULE), std::size(modules));
        for (size_t k = 0; k < count; ++k) {
            const uintptr_t base = reinterpret_cast<uintptr_t>(modules[k]);
            const bool ours =
                std::any_of(loaded_.begin(), loaded_.end(), [&](const LoadedMod& m) { return m.base == base; });
            if (ours || !GetProcAddress(modules[k], "vmod_shutdown")) continue;
            const std::filesystem::path file = vmod::module_path(modules[k]);
            out += text_of(file.filename()) + "  " + hex_of(base) + "  loaded when the game started, from " +
                   text_of(file) + "\n";
        }
    }
    return out.empty() ? "no mod that can be unloaded is loaded\n" : out;
}

std::string Probe::run(const std::string& line) {
    std::vector<std::string> a = words(line);
    if (a.empty()) return {};
    const std::string& verb = a[0];
    if (verb == "load" || verb == "unload" || verb == "reload" || verb == "loaded") {
        if (!memory_->live()) return verb + ": only in the running game\n";
        if (!writing_) return verb + ": writing is off (tools\\install.ps1 -Probe -Lab turns it on)\n";
        const std::vector<std::string> q = quoted_words(line);
        if (verb == "load") return cmd_load(q);
        if (verb == "unload") return cmd_unload(q);
        if (verb == "reload") return cmd_reload(q);
        return cmd_loaded();
    }
    if (verb == "w" || verb == "wb" || verb == "cp" || verb == "alloc") {
        if (!memory_->live()) return verb + ": only in the running game\n";
        if (!writing_) return verb + ": writing is off (tools\\install.ps1 -Probe -Lab turns it on)\n";
        if (verb == "w") return cmd_write(a);
        if (verb == "wb") return cmd_write_bytes(a);
        if (verb == "cp") return cmd_copy(a);
        return cmd_alloc(a);
    }
    if (verb == "help") return kHelp;
    if (verb == "bp") return cmd_watchpoint(a);
    if (verb == "info") return cmd_info();
    if (verb == "mods") return memory_->modules();
    if (verb == "wnd") return cmd_windows();
    if (verb == "rb") return cmd_bytes(a);
    if (verb == "r") return cmd_read(a);
    if (verb == "str") return cmd_text(a);
    if (verb == "region") return cmd_region(a);
    if (verb == "watch") return cmd_watch(a);
    if (verb == "scan") return cmd_scan(a);
    if (verb == "next") return cmd_next(a);
    if (verb == "hits") return cmd_hits(a);
    if (verb == "chain") return cmd_chain(a);
    if (verb == "pat") return cmd_pattern(a);
    if (verb == "xref") return cmd_xref(a);
    if (verb == "findb" || verb == "findstr" || verb == "findstrw") {
        size_t at = line.find(verb) + verb.size();
        while (at < line.size() && (line[at] == ' ' || line[at] == '\t')) ++at;
        return cmd_find(a, line.substr(at));
    }
    if (verb == "snap") {
        size_t at = line.find(verb) + verb.size();
        while (at < line.size() && (line[at] == ' ' || line[at] == '\t')) ++at;
        return cmd_snap(line.substr(at));
    }
    if (verb == "snaps") return cmd_snaps();
    if (verb == "use") return cmd_use(a);
    if (verb == "flag") return cmd_flag(a);
    if (verb == "seq") return cmd_seq(a);
    return "unknown command: " + verb + " (try `help`)\n";
}

}  // namespace probe
