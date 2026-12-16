// Unit tests of the SDK and of the shop's logic. No game, no layer: where a
// test needs "title code", it assembles a few bytes of its own.
#include <bit>
#include <cstdio>
#include <cstring>
#include <algorithm>
#include <filesystem>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <windows.h>

#include "catalog.h"
#include "menu.h"
#include "shop.h"
#include "store.h"
#include "probe.h"
#include "vmod/call.h"
#include "vmod/gamephone.h"
#include "vmod/hook.h"
#include "vmod/json.h"
#include "vmod/phone.h"
#include "vmod/proc.h"
#include "vmod/title.h"
#include "vmod/ui.h"
#include "vmod/util.h"

namespace fs = std::filesystem;
using vmod::json::Value;

// The tests in other files (world_tests.cpp) report through `unit_check`.
void unit_check(bool ok, const char* expr, int line);
void test_world_all();
void test_estate_all();
void test_stream_all();
void test_transition_all();
void test_premises_all();
void test_reload_all();
void test_picture_all();
void test_brakes_all();
void test_assist_all();
void test_garage_all();
void test_preview_all();
void test_scan_all();
void test_purchase_all();
void test_package_all();

namespace {

int g_checks = 0;
int g_failed = 0;

void check_at(bool ok, const char* expr, int line) {
    ++g_checks;
    if (!ok) {
        ++g_failed;
        std::printf("  FAIL line %d: %s\n", line, expr);
    }
}
#define CHECK(expr) check_at(static_cast<bool>(expr), #expr, __LINE__)

void section(const char* name) { std::printf("%s\n", name); }

Value json_of(const std::string& text) {
    auto parsed = vmod::json::parse(text);
    if (!parsed.ok()) std::printf("  (test JSON does not parse: %s)\n", parsed.error.c_str());
    return parsed.value;
}

std::string hex(uint64_t v) {
    char buf[32];
    std::snprintf(buf, sizeof buf, "0x%llX", static_cast<unsigned long long>(v));
    return buf;
}

// ---- JSON and helpers ----------------------------------------------------------

void test_json() {
    section("json");
    auto p = vmod::json::parse(R"({
        // a comment
        "a": 1, "b": -2.5, "c": "x\nyá😀", /* another */
        "d": [true, false, null, ],
        "e": {"k": "v"},
    })");
    CHECK(p.ok());
    CHECK(p.value["a"].as_int() == 1);
    CHECK(p.value["a"].is_int());
    CHECK(p.value["b"].as_num() == -2.5);
    CHECK(!p.value["b"].is_int());
    CHECK(p.value["c"].as_str() == "x\ny\xC3\xA1\xF0\x9F\x98\x80");
    CHECK(p.value["d"].a.size() == 3);
    CHECK(p.value["d"].a[0].as_bool());
    CHECK(p.value["e"]["k"].as_str() == "v");
    CHECK(p.value["missing"]["deeper"].is_null());
    CHECK(p.value["missing"].as_int(7) == 7);

    auto again = vmod::json::parse(vmod::json::dump(p.value));
    CHECK(again.ok());
    CHECK(vmod::json::dump(again.value, 0) == vmod::json::dump(p.value, 0));

    auto bad = vmod::json::parse("{\n\"a\": 1,\n\"b\" 2}");
    CHECK(!bad.ok());
    CHECK(bad.error.find("line 3") != std::string::npos);
    CHECK(!vmod::json::parse("").ok());
    CHECK(!vmod::json::parse("[1, 2] x").ok());
    CHECK(vmod::json::parse("\xEF\xBB\xBF{\"bom\": true}").value["bom"].as_bool());
    CHECK(vmod::json::parse("9007199254740993").value.as_int() == 9007199254740993ll);
}

void test_util() {
    section("util");
    CHECK(vmod::joaat("adder") == 0xB779A091u);  // a model hash known from GTA V
    CHECK(vmod::joaat("ADDER") == vmod::joaat("adder"));
    CHECK(vmod::parse_int("0x1F") == 31);
    CHECK(vmod::parse_int("-20") == -20);
    CHECK(vmod::parse_int("1_000") == 1000);
    CHECK(!vmod::parse_int("12ab"));
    CHECK(!vmod::parse_int(""));
    CHECK(vmod::narrow(vmod::widen("Autá")) == "Autá");
    CHECK(shop::format_money(1234567, "$") == "$1,234,567");
    CHECK(shop::format_money(0, "$") == "$0");
    CHECK(shop::format_money(-999, "$") == "-$999");
    CHECK(shop::format_money(1000, "$") == "$1,000");

    // A mod's folder is the one named like its DLL, unless whoever loaded a
    // copy of the DLL under another name said where it is (hot reload).
    HMODULE self = GetModuleHandleW(nullptr);
    const fs::path exe = vmod::module_path(self);
    vmod::ModHome home = vmod::mod_home(self);
    CHECK(!home.told && home.data == exe.parent_path() / exe.stem() && home.name == exe.stem().wstring());
    CHECK(vmod::data_dir_variable(L"C:\\mods\\VodkaProbe\\hot\\VodkaShop.hot-12-3.dll") ==
          L"VMOD_DATA_DIR_VodkaShop.hot-12-3.dll");
    const std::wstring variable = vmod::data_dir_variable(exe);
    SetEnvironmentVariableW(variable.c_str(), L"C:\\game\\mods\\VodkaShop");
    home = vmod::mod_home(self);
    CHECK(home.told && home.data == fs::path(L"C:\\game\\mods\\VodkaShop") && home.name == L"VodkaShop");
    SetEnvironmentVariableW(variable.c_str(), L"C:\\game\\mods\\Vodka Shop\\");
    home = vmod::mod_home(self);
    CHECK(home.told && home.data == fs::path(L"C:\\game\\mods\\Vodka Shop") && home.name == L"Vodka Shop");
    SetEnvironmentVariableW(variable.c_str(), nullptr);
    CHECK(!vmod::mod_home(self).told);
}

// ---- patterns and addresses -----------------------------------------------------

void test_scan() {
    section("pattern scan and address resolution");
    CHECK(!vmod::parse_pattern(""));
    CHECK(!vmod::parse_pattern("?? ??"));
    CHECK(!vmod::parse_pattern("4G"));
    auto pat = vmod::parse_pattern("48 8B 05 ?? ?? ?? ?? C3");
    CHECK(pat && pat->bytes.size() == 8 && pat->mask[3] == 0 && pat->mask[7] == 0xFF);

    const size_t size = 0x4000;
    auto* mem = static_cast<uint8_t*>(VirtualAlloc(nullptr, size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE));
    std::memset(mem, 0x90, size);
    // mov rax, [rip+0x100] ; ret   at 0x1000: the operand ends at 0x1007, so it names 0x1107
    const uint8_t code[] = {0x48, 0x8B, 0x05, 0x00, 0x01, 0x00, 0x00, 0xC3};
    std::memcpy(mem + 0x1000, code, sizeof code);
    // The same first bytes with another ending, and a twin pair for "not unique".
    const uint8_t other[] = {0x48, 0x8B, 0x05, 0x00, 0x01, 0x00, 0x00, 0xCC};
    std::memcpy(mem + 0x2000, other, sizeof other);
    const uint8_t twin[] = {0xDE, 0xAD, 0xBE, 0xEF, 0x01};
    std::memcpy(mem + 0x3000, twin, sizeof twin);
    std::memcpy(mem + 0x3100, twin, sizeof twin);
    std::memcpy(mem + size - sizeof twin + 1, twin, sizeof twin - 1);  // cut off by the end: no match

    vmod::Title title = vmod::make_title(reinterpret_cast<uintptr_t>(mem), size, "test", true);
    auto hits = vmod::scan_title(title, *pat, false, 10);
    CHECK(hits.size() == 1 && hits[0] == title.base + 0x1000);
    CHECK(vmod::scan_title(title, *vmod::parse_pattern("DE AD BE EF 01"), false, 10).size() == 2);
    CHECK(vmod::scan_title(title, *vmod::parse_pattern("DE AD BE EF 01"), false, 1).size() == 1);

    auto r = vmod::resolve_address(title, json_of(R"({"pattern":"48 8B 05 ?? ?? ?? ?? C3","rip":{"at":3,"len":7}})"));
    CHECK(r.ok() && r.address == title.base + 0x1107);
    r = vmod::resolve_address(title, json_of(R"({"pattern":"48 8B 05 ?? ?? ?? ?? C3","offset":7,"add":1})"));
    CHECK(r.ok() && r.address == title.base + 0x1008);
    r = vmod::resolve_address(title, json_of(R"({"pattern":"DE AD BE EF 01"})"));
    CHECK(!r.ok() && r.error.find("more than once") != std::string::npos);
    r = vmod::resolve_address(title, json_of(R"({"pattern":"11 22 33 44 55 66"})"));
    CHECK(!r.ok() && r.error.find("not found") != std::string::npos);
    r = vmod::resolve_address(title, json_of(R"({"rva":"0x1000","verify":"48 8B 05"})"));
    CHECK(r.ok() && r.address == title.base + 0x1000);
    r = vmod::resolve_address(title, json_of(R"({"rva":"0x1000","verify":"48 8B 06"})"));
    CHECK(!r.ok() && r.error.find("another build") != std::string::npos);
    r = vmod::resolve_address(title, json_of(R"({"rva":"0x9000"})"));
    CHECK(!r.ok());
    r = vmod::resolve_address(title, json_of(R"({"todo":"find me"})"));
    CHECK(!r.ok() && r.error.find("not found yet (find me)") != std::string::npos);

    // A section that is not executable is only searched on request.
    vmod::Title data = vmod::make_title(title.base, size, "test", false);
    CHECK(vmod::scan_title(data, *pat, false, 10).empty());
    CHECK(vmod::scan_title(data, *pat, true, 10).size() == 1);

    // Memory that is not there is skipped, not read.
    DWORD old = 0;
    VirtualProtect(mem + 0x1000, 0x1000, PAGE_NOACCESS, &old);
    CHECK(vmod::scan_title(title, *pat, false, 10).empty());
    uint8_t byte = 0;
    CHECK(!vmod::safe_read(title.base + 0x1000, byte));
    CHECK(vmod::safe_read(title.base + 0x2000, byte) && byte == 0x48);
    CHECK(!vmod::safe_read(0, byte));
    VirtualFree(mem, 0, MEM_RELEASE);
}

// ---- calls ----------------------------------------------------------------------

uint64_t ints12(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e, uint64_t f, uint64_t g, uint64_t h,
                uint64_t i, uint64_t j, uint64_t k, uint64_t l) {
    return a + 2 * b + 3 * c + 4 * d + 5 * e + 6 * f + 7 * g + 8 * h + 9 * i + 10 * j + 11 * k + 12 * l;
}

float mixed(float a, uint32_t b, float c, double d, float e, uint64_t f) {
    return a + static_cast<float>(b) + c + static_cast<float>(d) + e + static_cast<float>(f);
}

double doubles(double a, double b) { return a * b; }

bool is_seven(uint32_t v) { return v == 7; }

void fault_now(int* p) { *p = 1; }

struct TestContext {
    uint64_t* result;
    uint32_t arg_count;
    uint64_t* args;
};

void native_sum3(TestContext* c) {
    uint64_t sum = 0;
    for (uint32_t k = 0; k < c->arg_count; ++k) sum += c->args[k];
    c->result[0] = sum;
    c->result[1] = c->arg_count;
    c->result[2] = 0xC0FFEE;
}

template <class F>
uintptr_t addr(F f) {
    return reinterpret_cast<uintptr_t>(reinterpret_cast<void*>(f));
}

uint64_t f32(float v) { return std::bit_cast<uint32_t>(v); }
uint64_t f64(double v) { return std::bit_cast<uint64_t>(v); }

void test_call() {
    section("calls");
    uint64_t a[12] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12};
    uint64_t expect = 0;
    for (uint64_t k = 1; k <= 12; ++k) expect += k * k;
    CHECK(vmod::call_win64(addr(&ints12), a, 12, 0, false) == expect);

    // float, int, float, double in registers by class; float and int on the stack.
    uint64_t m[6] = {f32(1.5f), 10, f32(2.25f), f64(100.0), f32(0.25f), 1000};
    uint64_t raw = vmod::call_win64(addr(&mixed), m, 6, 0b1101, true);
    CHECK(std::bit_cast<float>(static_cast<uint32_t>(raw)) == 1114.0f);

    uint64_t d[2] = {f64(1.5), f64(4.0)};
    CHECK(std::bit_cast<double>(vmod::call_win64(addr(&doubles), d, 2, 0b11, true)) == 6.0);

    uint64_t seven[1] = {7};
    CHECK((vmod::call_win64(addr(&is_seven), seven, 1, 0, false) & 0xFF) == 1);

    uint64_t result = 0;
    uint32_t fault = 0;
    CHECK(vmod::call_win64_guarded(addr(&ints12), a, 12, 0, false, &result, &fault) && result == expect);
#if defined(_MSC_VER)
    uint64_t null_arg[1] = {0};
    CHECK(!vmod::call_win64_guarded(addr(&fault_now), null_arg, 1, 0, false, &result, &fault));
    CHECK(fault == 0xC0000005u);
#endif

    uint64_t n[3] = {5, 6, 7};
    uint64_t out[3] = {};
    CHECK(vmod::call_native_guarded(addr(&native_sum3), n, 3, out, 3, &fault));
    CHECK(out[0] == 18 && out[1] == 3 && out[2] == 0xC0FFEE);
    CHECK(sizeof(vmod::NativeContext) == 256);
    CHECK(offsetof(vmod::NativeContext, args) == 0x10 && offsetof(vmod::NativeContext, data_count) == 0x18);
}

// ---- hooks ----------------------------------------------------------------------

int g_tick_calls = 0;
void tick_handler() {
    ++g_tick_calls;
    // Use the registers a real handler would, so the stub's saving is exercised.
    volatile double noise = 3.5;
    volatile uint64_t junk = 99;
    noise = noise * 2.0 + static_cast<double>(junk);
}

/// A handler that a thread stays inside until it is let go.
HANDLE g_slow_entered = nullptr;
HANDLE g_slow_release = nullptr;
void slow_handler() {
    SetEvent(g_slow_entered);
    WaitForSingleObject(g_slow_release, 10000);
}

struct FrameArgs {
    uint64_t frames;
};
int g_body_calls = 0;
void frame_body(FrameArgs* f) {
    ++f->frames;
    ++g_body_calls;
}

int g_body2_ok = 0;
int g_body2_bad = 0;
uint64_t body2(uint64_t a, double b, uint64_t c, float d, uint64_t e) {
    if (a == 11 && b == 2.5 && c == 33 && d == 4.5f && e == 55) ++g_body2_ok;
    else ++g_body2_bad;
    return 0x1234'5678'9ABC'DEF0ull;
}

// hook_entry_args: the handler sees what the function was called with.
uint64_t g_seen_args[4] = {};
int g_seen_calls = 0;
void args_handler(uintptr_t a, uintptr_t b, uintptr_t c, uintptr_t d) {
    g_seen_args[0] = a, g_seen_args[1] = b, g_seen_args[2] = c, g_seen_args[3] = d;
    ++g_seen_calls;
}

// hook_replace: a function of six arguments (two of them on the stack), a
// detour that changes one, calls the original and changes the result.
using Six = uint64_t (*)(uint64_t, double, uint64_t, float, uint64_t, uint64_t);
int g_six_calls = 0;
uint64_t six_body(uint64_t a, double b, uint64_t c, float d, uint64_t e, uint64_t f) {
    ++g_six_calls;
    if (b != 2.5 || d != 4.5f) return 0;
    return a + 10 * c + 100 * e + 1000 * f;
}
Six g_six_original = nullptr;
int g_six_detours = 0;
uint64_t six_detour(uint64_t a, double b, uint64_t c, float d, uint64_t e, uint64_t f) {
    ++g_six_detours;
    if (a == 9) return 0xD00D;  // answers by itself, the function is not called
    return g_six_original(a, b, c, d, e, f + 1) + 1'000'000;
}
HANDLE g_six_entered = nullptr;
HANDLE g_six_release = nullptr;
uint64_t six_slow_detour(uint64_t a, double b, uint64_t c, float d, uint64_t e, uint64_t f) {
    SetEvent(g_six_entered);
    WaitForSingleObject(g_six_release, 10000);
    return g_six_original(a, b, c, d, e, f);
}

void emit(uint8_t*& p, std::initializer_list<uint8_t> bytes) {
    for (uint8_t b : bytes) *p++ = b;
}
void emit64(uint8_t*& p, uint64_t v) {
    std::memcpy(p, &v, 8);
    p += 8;
}

void test_hooks() {
    section("hooks");
    auto* mem = static_cast<uint8_t*>(VirtualAlloc(nullptr, 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE));
    std::memset(mem, 0xCC, 0x1000);

    // A function with a common prologue that calls frame_body(rcx).
    uint8_t* p = mem;
    emit(p, {0x48, 0x89, 0x5C, 0x24, 0x08, 0x57, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0xD9, 0x48, 0xB8});
    emit64(p, addr(&frame_body));
    emit(p, {0xFF, 0xD0, 0x48, 0x8B, 0x5C, 0x24, 0x30, 0x48, 0x83, 0xC4, 0x20, 0x5F, 0xC3});
    auto frame = reinterpret_cast<void (*)(FrameArgs*)>(mem);

    FrameArgs args{};
    frame(&args);
    CHECK(args.frames == 1 && g_tick_calls == 0);

    CHECK(!vmod::hook_entry(reinterpret_cast<uintptr_t>(mem), 4, tick_handler).ok);
    vmod::HookResult entry = vmod::hook_entry(reinterpret_cast<uintptr_t>(mem), 10, tick_handler);
    CHECK(entry.ok);
    if (!entry.ok) std::printf("  (%s)\n", entry.error.c_str());
    CHECK(mem[0] == 0xE9);
    for (int k = 0; k < 100; ++k) frame(&args);
    CHECK(args.frames == 101 && g_tick_calls == 100 && g_body_calls == 101);
    // A second hook on a hooked entry would jump into the middle of the first.
    CHECK(!vmod::hook_entry(reinterpret_cast<uintptr_t>(mem), 10, tick_handler).ok);

    // A function whose body is `call target`; the target jumps to body2. Five
    // arguments of both classes go through the hooked call, one on the stack.
    uint8_t* target = mem + 0x200;
    p = target;
    emit(p, {0x48, 0xB8});
    emit64(p, addr(&body2));
    emit(p, {0xFF, 0xE0});  // jmp rax
    uint8_t* caller = mem + 0x100;
    p = caller;
    // sub rsp, 38h ; mov rax, [rsp+60h] ; mov [rsp+20h], rax ; call target ; add rsp, 38h ; ret
    emit(p, {0x48, 0x83, 0xEC, 0x38, 0x48, 0x8B, 0x44, 0x24, 0x60, 0x48, 0x89, 0x44, 0x24, 0x20});
    uint8_t* site = p;
    emit(p, {0xE8});
    int32_t rel = static_cast<int32_t>(target - (site + 5));
    std::memcpy(p, &rel, 4);
    p += 4;
    emit(p, {0x48, 0x83, 0xC4, 0x38, 0xC3});
    auto call2 = reinterpret_cast<uint64_t (*)(uint64_t, double, uint64_t, float, uint64_t)>(caller);

    CHECK(call2(11, 2.5, 33, 4.5f, 55) == 0x1234'5678'9ABC'DEF0ull);
    CHECK(g_body2_ok == 1 && g_body2_bad == 0);

    const int before = g_tick_calls;
    CHECK(!vmod::hook_callsite(reinterpret_cast<uintptr_t>(caller), tick_handler).ok);  // not a call there
    vmod::HookResult cs = vmod::hook_callsite(reinterpret_cast<uintptr_t>(site), tick_handler);
    CHECK(cs.ok);
    if (!cs.ok) std::printf("  (%s)\n", cs.error.c_str());
    for (int k = 0; k < 100; ++k) CHECK(call2(11, 2.5, 33, 4.5f, 55) == 0x1234'5678'9ABC'DEF0ull);
    CHECK(g_tick_calls == before + 100);
    CHECK(g_body2_ok == 101 && g_body2_bad == 0);

    // Everything goes back as it was, and nobody is left on the way through.
    CHECK(vmod::unhook_all());
    const int after = g_tick_calls;
    frame(&args);
    call2(11, 2.5, 33, 4.5f, 55);
    CHECK(g_tick_calls == after && args.frames == 102 && g_body2_ok == 102);
    CHECK(mem[0] == 0x48);
    CHECK(vmod::unhook_all());  // with nothing hooked there is nothing to wait for

    // A mod that is about to be unloaded must know that no thread is left in
    // its handler. While one is, unhook_all says no; the way in is closed at
    // once all the same, and the call that was under way ends as it should.
    g_slow_entered = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    g_slow_release = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    CHECK(vmod::hook_entry(reinterpret_cast<uintptr_t>(mem), 10, slow_handler).ok);
    static FrameArgs slow_args{};
    slow_args.frames = 0;
    HANDLE caller_thread = CreateThread(
        nullptr, 0,
        [](void* function) -> DWORD {
            reinterpret_cast<void (*)(FrameArgs*)>(function)(&slow_args);
            return 0;
        },
        mem, 0, nullptr);
    CHECK(WaitForSingleObject(g_slow_entered, 5000) == WAIT_OBJECT_0);
    CHECK(!vmod::unhook_all(150));
    CHECK(mem[0] == 0x48 && slow_args.frames == 0);
    frame(&args);  // goes straight into the function now
    CHECK(args.frames == 103);
    SetEvent(g_slow_release);
    CHECK(WaitForSingleObject(caller_thread, 5000) == WAIT_OBJECT_0);
    CHECK(vmod::unhook_all());
    CHECK(slow_args.frames == 1);
    CloseHandle(caller_thread);
    CloseHandle(g_slow_entered);
    CloseHandle(g_slow_release);

    // A handler that looks at the arguments: it gets them, and the function
    // still gets them too.
    static FrameArgs seen_args{};
    seen_args.frames = 0;
    CHECK(vmod::hook_entry_args(reinterpret_cast<uintptr_t>(mem), 10, args_handler).ok);
    frame(&seen_args);
    CHECK(g_seen_calls == 1 && g_seen_args[0] == addr(&seen_args) && seen_args.frames == 1);
    CHECK(vmod::unhook_all());
    frame(&seen_args);
    CHECK(g_seen_calls == 1 && seen_args.frames == 2);

    // A function that is replaced. Its prologue: mov [rsp+8], rbx ; push rdi ;
    // sub rsp, 40h; it hands all six arguments on to six_body.
    uint8_t* six = mem + 0x300;
    p = six;
    emit(p, {0x48, 0x89, 0x5C, 0x24, 0x08, 0x57, 0x48, 0x83, 0xEC, 0x40});
    emit(p, {0x48, 0x8B, 0x44, 0x24, 0x70, 0x48, 0x89, 0x44, 0x24, 0x20});  // fifth: [rsp+70h] -> [rsp+20h]
    emit(p, {0x48, 0x8B, 0x44, 0x24, 0x78, 0x48, 0x89, 0x44, 0x24, 0x28});  // sixth: [rsp+78h] -> [rsp+28h]
    emit(p, {0x48, 0xB8});
    emit64(p, addr(&six_body));
    emit(p, {0xFF, 0xD0, 0x48, 0x83, 0xC4, 0x40, 0x5F, 0x48, 0x8B, 0x5C, 0x24, 0x08, 0xC3});
    auto call6 = reinterpret_cast<Six>(six);
    CHECK(call6(1, 2.5, 3, 4.5f, 5, 6) == 6531);

    void* six_original = nullptr;
    CHECK(!vmod::hook_replace(reinterpret_cast<uintptr_t>(six), 4, reinterpret_cast<void*>(&six_detour),&six_original, 2).ok);
    CHECK(!vmod::hook_replace(reinterpret_cast<uintptr_t>(six), 10, reinterpret_cast<void*>(&six_detour),&six_original, 9).ok);
    CHECK(!vmod::hook_replace(reinterpret_cast<uintptr_t>(six), 10, reinterpret_cast<void*>(&six_detour),nullptr, 2).ok);
    vmod::HookResult replaced = vmod::hook_replace(reinterpret_cast<uintptr_t>(six), 10, reinterpret_cast<void*>(&six_detour),&six_original, 2);
    CHECK(replaced.ok);
    if (!replaced.ok) std::printf("  (%s)\n", replaced.error.c_str());
    g_six_original = reinterpret_cast<Six>(six_original);
    CHECK(six[0] == 0xE9 && six_original != nullptr);
    g_six_calls = 0;
    // The detour saw every argument, changed the sixth and the result.
    CHECK(call6(1, 2.5, 3, 4.5f, 5, 6) == 1'000'000 + 1 + 30 + 500 + 7000);
    CHECK(g_six_detours == 1 && g_six_calls == 1);
    CHECK(call6(9, 2.5, 3, 4.5f, 5, 6) == 0xD00D);
    CHECK(g_six_detours == 2 && g_six_calls == 1);
    // The function as it was can still be called by anybody.
    CHECK(g_six_original(1, 2.5, 3, 4.5f, 5, 6) == 6531);
    for (int k = 0; k < 1000; ++k) call6(1, 2.5, 3, 4.5f, 5, static_cast<uint64_t>(k));
    CHECK(g_six_detours == 1002);
    CHECK(vmod::unhook_all());
    CHECK(six[0] == 0x48 && call6(1, 2.5, 3, 4.5f, 5, 6) == 6531 && g_six_detours == 1002);

    // A call that is inside the detour keeps the DLL: unhook_all says no
    // until it has returned, and that call still ends with the right answer.
    g_six_entered = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    g_six_release = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    CHECK(vmod::hook_replace(reinterpret_cast<uintptr_t>(six), 10, reinterpret_cast<void*>(&six_slow_detour),&six_original, 2).ok);
    g_six_original = reinterpret_cast<Six>(six_original);
    static uint64_t slow_answer = 0;
    HANDLE six_thread = CreateThread(
        nullptr, 0,
        [](void* function) -> DWORD {
            slow_answer = reinterpret_cast<Six>(function)(1, 2.5, 3, 4.5f, 5, 6);
            return 0;
        },
        six, 0, nullptr);
    CHECK(WaitForSingleObject(g_six_entered, 5000) == WAIT_OBJECT_0);
    CHECK(!vmod::unhook_all(150));
    CHECK(six[0] == 0x48);  // the way in is closed all the same
    SetEvent(g_six_release);
    CHECK(WaitForSingleObject(six_thread, 5000) == WAIT_OBJECT_0);
    CHECK(vmod::unhook_all());
    CHECK(slow_answer == 6531);
    CloseHandle(six_thread);
    CloseHandle(g_six_entered);
    CloseHandle(g_six_release);

    // Somebody else's hook on top of ours: taking ours out would cut theirs,
    // so it stays, and the DLL with it.
    CHECK(vmod::hook_entry(reinterpret_cast<uintptr_t>(mem), 10, tick_handler).ok);
    const uint8_t ours = mem[1];
    mem[1] = static_cast<uint8_t>(ours ^ 0x55);
    CHECK(!vmod::unhook_all(150));
    CHECK(mem[0] == 0xE9);
    mem[1] = ours;
    CHECK(vmod::unhook_all());
    CHECK(mem[0] == 0x48);
    VirtualFree(mem, 0, MEM_RELEASE);
}

// ---- procs ----------------------------------------------------------------------

int64_t g_cash = 5000;
int64_t* g_cash_ptr = &g_cash;
struct Holder {
    uint64_t pad;
    int64_t* cash;  // +8
};
Holder g_holder{0, &g_cash};
Holder* g_holder_ptr = &g_holder;

int g_ready_polls = 0;
bool ready_after_three() { return ++g_ready_polls >= 3; }
bool never_ready() { return false; }
uint32_t g_made_model = 0;
float g_made_at[3] = {};
bool g_deliver_works = true;
uint32_t make_thing(uint32_t model, float x, float y, float z) {
    if (!g_deliver_works) return 0;
    g_made_model = model;
    g_made_at[0] = x;
    g_made_at[1] = y;
    g_made_at[2] = z;
    return 42;
}
void native_pos(TestContext* c) {
    const float pos[3] = {10.0f, 20.0f, 30.0f};
    for (int k = 0; k < 3; ++k) {
        c->result[k] = 0xFFFF'FFFF'0000'0000ull;  // rubbish above the float, as a real handler leaves
        std::memcpy(&c->result[k], &pos[k], 4);
    }
}

std::string test_build_json() {
    std::string j = R"({
      "build": "unit", "label": "unit test",
      "tick": {"kind": "thread", "interval_ms": 5},
      "functions": {
        "ready":   {"abs": "READY"},
        "never":   {"abs": "NEVER"},
        "make":    {"abs": "MAKE"},
        "pos":     {"abs": "POS"},
        "sum":     {"abs": "SUM"},
        "fault":   {"abs": "FAULT"},
        "missing": {"todo": "not mapped"}
      },
      "values": {
        "cash":       {"address": {"abs": "CASHPTR"}, "chain": [0], "type": "i64"},
        "cash.deep":  {"address": {"abs": "HOLDERPTR"}, "chain": [8, 0], "type": "i64"},
        "cash.plain": {"address": {"abs": "CASH"}, "type": "i32"}
      },
      "procs": {
        "money.get": [ {"op": "read", "value": "cash", "into": "result"} ],
        "money.add": [
          {"op": "read", "value": "cash.deep", "into": "c"},
          {"op": "add", "var": "c", "expr": "$amount"},
          {"op": "write", "value": "cash", "from": "$c"}
        ],
        "vehicle.deliver": [
          {"op": "poll", "step": {"op": "call", "fn": "ready", "into": "ok", "ret": "u8"}, "timeout_frames": 10},
          {"op": "native", "fn": "pos", "results": "p", "count": 3},
          {"op": "peek", "at": "&p", "type": "f32", "into": "x"},
          {"op": "peek", "at": "&p+8", "type": "f32", "into": "y"},
          {"op": "peek", "at": "&p+16", "type": "f32", "into": "z"},
          {"op": "fadd", "var": "x", "expr": 2.5},
          {"op": "wait", "frames": 2},
          {"op": "call", "fn": "make", "args": ["$model", "f:$x", "f:$y", "f:$z"], "into": "made", "ret": "u32"},
          {"op": "require", "var": "made", "error": "nothing was made"}
        ],
        "property.unlock": [ {"op": "native", "fn": "missing", "args": ["$key"]} ],
        "math": [
          {"op": "set", "var": "a", "expr": "0x10"},
          {"op": "add", "var": "a", "expr": -6},
          {"op": "neg", "var": "a"},
          {"op": "set", "var": "h", "expr": "joaat:adder"},
          {"op": "native", "fn": "sum", "args": [1, 2, "$h"], "into": "s"},
          {"op": "poke", "at": "&buf+4", "type": "u16", "from": "0xBEEF"},
          {"op": "peek", "at": "&buf+4", "type": "u32", "into": "b"},
          {"op": "read", "value": "cash.plain", "into": "plain"},
          {"op": "result", "expr": "$a"}
        ],
        "timeout": [ {"op": "poll", "step": {"op": "call", "fn": "never", "into": "ok", "ret": "u8"}, "timeout_frames": 5, "error": "gave up"} ],
        "unset":   [ {"op": "set", "var": "a", "expr": "$nobody"} ],
        "faulty":  [ {"op": "call", "fn": "fault", "args": [0]} ],
        "badop":   [ {"op": "explode"} ],
        "item.test": [ {"op": "log", "text": "test delivered"} ]
      }
    })";
    auto put = [&](const std::string& key, uintptr_t value) {
        size_t at;
        std::string quoted = "\"" + key + "\"";
        while ((at = j.find(quoted)) != std::string::npos) j.replace(at, quoted.size(), "\"" + hex(value) + "\"");
    };
    put("READY", addr(&ready_after_three));
    put("NEVER", addr(&never_ready));
    put("MAKE", addr(&make_thing));
    put("POS", addr(&native_pos));
    put("SUM", addr(&native_sum3));
    put("FAULT", addr(&fault_now));
    put("CASHPTR", reinterpret_cast<uintptr_t>(&g_cash_ptr));
    put("HOLDERPTR", reinterpret_cast<uintptr_t>(&g_holder_ptr));
    put("CASH", reinterpret_cast<uintptr_t>(&g_cash));
    return j;
}

vmod::Bindings test_bindings() {
    vmod::Title title = vmod::make_title(0x10000, 0x1000, "unit", true);
    return vmod::Bindings::load(title, json_of(test_build_json()));
}

int run_to_end(vmod::ProcRun& run, int max_frames = 100) {
    int frames = 0;
    while (run.step() == vmod::ProcRun::State::Running && frames < max_frames) ++frames;
    return frames;
}

void test_procs() {
    section("procs");
    vmod::Bindings b = test_bindings();
    CHECK(b.functions.size() == 6 && b.values.size() == 3);
    CHECK(b.tick.kind == vmod::TickSpec::Kind::Thread && b.tick.interval_ms == 5);
    CHECK(b.problems.size() == 1 && b.problems[0].find("missing") != std::string::npos);
    CHECK(b.can_run("money.get") && b.can_run("vehicle.deliver"));
    CHECK(!b.can_run("property.unlock") && b.why_not("property.unlock").find("\"missing\"") != std::string::npos);
    CHECK(!b.can_run("badop") && b.why_not("badop").find("explode") != std::string::npos);
    CHECK(!b.can_run("nope") && !b.why_not("nope").empty());

    g_cash = 5000;
    vmod::ProcRun get(b, "money.get", {});
    CHECK(run_to_end(get) == 0 && get.state() == vmod::ProcRun::State::Done && get.var("result") == 5000);

    vmod::ProcRun add(b, "money.add", {{"amount", static_cast<uint64_t>(-1200)}});
    run_to_end(add);
    CHECK(add.state() == vmod::ProcRun::State::Done && g_cash == 3800);

    g_ready_polls = 0;
    g_deliver_works = true;
    vmod::ProcRun deliver(b, "vehicle.deliver", {{"model", 0xABCD}});
    int frames = run_to_end(deliver);
    CHECK(deliver.state() == vmod::ProcRun::State::Done);
    CHECK(frames == 4);  // two frames of polling, two of waiting
    CHECK(g_made_model == 0xABCD && g_made_at[0] == 12.5f && g_made_at[1] == 20.0f && g_made_at[2] == 30.0f);
    CHECK(deliver.var("made") == 42);

    g_ready_polls = 0;
    g_deliver_works = false;
    vmod::ProcRun refused(b, "vehicle.deliver", {{"model", 1}});
    run_to_end(refused);
    CHECK(refused.state() == vmod::ProcRun::State::Failed && refused.error() == "nothing was made");

    vmod::ProcRun math(b, "math", {});
    run_to_end(math);
    CHECK(math.state() == vmod::ProcRun::State::Done);
    CHECK(static_cast<int64_t>(math.var("result")) == -10);
    CHECK(math.var("s") == 3 + 0xB779A091ull);
    CHECK(math.var("b") == 0xBEEF);
    g_cash = 3800;
    CHECK(math.var("plain") == 3800);

    // A proc that touches nothing of the title: how a purchase is tried out
    // before any of the title's functions is found (docs/kb/postupy.md, P-06).
    vmod::ProcRun nothing(b, "item.test", {});
    CHECK(b.can_run("item.test") && run_to_end(nothing) == 0 && nothing.state() == vmod::ProcRun::State::Done);

    vmod::ProcRun timeout(b, "timeout", {});
    frames = run_to_end(timeout);
    CHECK(timeout.state() == vmod::ProcRun::State::Failed && timeout.error() == "gave up" && frames == 5);

    vmod::ProcRun unset(b, "unset", {});
    run_to_end(unset);
    CHECK(unset.state() == vmod::ProcRun::State::Failed && unset.error().find("nobody") != std::string::npos);

    vmod::ProcRun blocked(b, "property.unlock", {{"key", 1}});
    CHECK(blocked.step() == vmod::ProcRun::State::Failed);

#if defined(_MSC_VER)
    vmod::ProcRun faulty(b, "faulty", {});
    run_to_end(faulty);
    CHECK(faulty.state() == vmod::ProcRun::State::Failed && faulty.error().find("0xC0000005") != std::string::npos);
#endif

    // A value behind a pointer that is not there yet is a failure, not a crash.
    Holder* saved = g_holder_ptr;
    g_holder_ptr = nullptr;
    vmod::ProcRun unreachable(b, "money.add", {{"amount", 1}});
    run_to_end(unreachable);
    CHECK(unreachable.state() == vmod::ProcRun::State::Failed && g_cash == 3800);
    g_holder_ptr = saved;
}

// ---- the shop -------------------------------------------------------------------

const char* const kCatalog = R"({
  "currency": "$",
  "categories": [
    {"id": "cars", "name": "Autá", "items": [
      {"id": "car.a", "name": "Auto A", "type": "vehicle", "price": 1000, "model": "model_a"},
      {"id": "car.b", "name": "Auto B", "type": "vehicle", "price": 999999, "model_hash": "0x1234"},
      {"id": "car.a", "name": "Duplicate", "type": "vehicle", "price": 1, "model": "x"},
      {"id": "car.c", "name": "No model", "type": "vehicle", "price": 1},
      {"id": "car.d", "name": "No price", "type": "vehicle", "model": "x"},
      {"id": "car.free", "name": "Zadarmo", "type": "vehicle", "price": 0, "model": "free_model", "inputs": {"extra": 5}}
    ]},
    {"id": "props", "name": "Nehnuteľnosti", "items": [
      {"id": "prop.a", "name": "Garáž", "type": "property", "price": 500, "unlock": "garage_a"},
      {"id": "odd", "name": "?", "type": "spaceship", "price": 5}
    ]}
  ]
})";

// The shops in the format of today: apps, tabs, looks, goods of any kind.
const char* const kApps = R"({
  "currency": "$",
  "apps": [
    {"id": "cars", "name": "Autá", "style": "web", "address": "www.auta.test", "glyph": "car", "color": "#E11D48",
     "categories": [
       {"id": "a", "name": "Bežné", "items": [
         {"id": "car.a", "name": "Auto A", "type": "vehicle", "price": 1000, "model": "model_a",
          "subtitle": "4 dvere", "description": "Opis auta A.", "image": "images/a.png"},
         {"id": "car.b", "name": "Auto B", "type": "vehicle", "price": 999999, "model_hash": "0x1234"}
       ]},
       {"id": "b", "name": "Zadarmo", "items": [
         {"id": "car.free", "name": "Zadarmo", "type": "vehicle", "price": 0, "model": "free_model"}
       ]}
     ]},
    {"id": "props", "name": "Reality", "glyph": "estate", "items": [
       {"id": "prop.a", "name": "Garáž", "type": "property", "price": 500, "unlock": "garage_a"},
       {"id": "gem.a", "name": "Prsteň", "type": "jewel", "price": 50, "proc": "vehicle.deliver",
        "inputs": {"model": "joaat:ring"}, "redeliver": false, "glyph": "star"},
       {"id": "gem.b", "name": "No proc", "type": "jewel", "price": 50}
    ]},
    {"id": "cars", "name": "Twice"},
    {"id": "odd", "name": "Odd", "style": "hologram"}
  ]
})";

void test_catalog() {
    section("catalog");
    // The first format: categories at the top, each a shop of its own.
    shop::Catalog c = shop::Catalog::parse(json_of(kCatalog));
    CHECK(c.items.size() == 4);
    CHECK(c.warnings.size() == 4);
    CHECK(c.apps.size() == 2 && c.apps[0].categories.size() == 1 && c.apps[0].categories[0].items.size() == 3);
    CHECK(c.apps[1].item_count() == 1 && c.apps[0].name == "Autá" && c.apps[0].glyph == "car");
    const shop::Item* a = c.find("car.a");
    CHECK(a && a->name == "Auto A" && a->proc == "vehicle.deliver" && a->inputs.at("model") == vmod::joaat("model_a"));
    CHECK(c.find("car.b")->inputs.at("model") == 0x1234);
    CHECK(c.find("car.free")->inputs.at("extra") == 5);
    CHECK(c.find("prop.a")->proc == "property.unlock" && c.find("prop.a")->inputs.at("key") == vmod::joaat("garage_a"));
    CHECK(c.find("prop.a")->app == 1 && c.find("prop.a")->glyph == "estate");
    CHECK(!c.find("car.c") && !c.find("odd"));

    shop::Catalog apps = shop::Catalog::parse(json_of(kApps));
    CHECK(apps.apps.size() == 3);
    CHECK(apps.warnings.size() == 3);  // the item without a proc, the app listed twice, the unknown style
    const shop::App& cars = apps.apps[0];
    CHECK(cars.web && cars.address == "www.auta.test" && cars.color == 0xE11D48 && cars.categories.size() == 2);
    CHECK(cars.categories[0].name == "Bežné" && cars.categories[1].items.size() == 1 && cars.item_count() == 3);
    const shop::App& props = apps.apps[1];
    CHECK(!props.web && props.color == 0 && props.categories.size() == 1 && props.categories[0].name.empty());
    CHECK(props.item_count() == 2);
    const shop::Item* ring = apps.find("gem.a");
    CHECK(ring && ring->type == "jewel" && ring->proc == "vehicle.deliver" && !ring->redeliver);
    CHECK(ring && ring->inputs.at("model") == vmod::joaat("ring") && ring->glyph == "star" && ring->app == 1);
    CHECK(!apps.find("gem.b"));
    const shop::Item* car = apps.find("car.a");
    CHECK(car && car->subtitle == "4 dvere" && car->description == "Opis auta A." && car->image == "images/a.png");
    CHECK(apps.apps[2].id == "odd" && !apps.apps[2].web && apps.apps[2].item_count() == 0);
    CHECK(vmod::rgb_from_text("#0D9488", 1) == 0x0D9488 && vmod::rgb_from_text("nonsense", 7) == 7);
}

fs::path temp_dir(const char* name) {
    fs::path dir = fs::temp_directory_path() / ("vmod-unit-" + std::to_string(GetCurrentProcessId())) / name;
    std::error_code ec;
    fs::remove_all(dir, ec);
    fs::create_directories(dir, ec);
    return dir;
}

void test_store() {
    section("store");
    fs::path dir = temp_dir("store");
    {
        shop::Store s;
        CHECK(s.open(dir, "slot 1/..\\x"));
        CHECK(s.slot() == "slot_1____x");  // nothing that could leave the folder
        CHECK(!s.owns("car.a"));
        CHECK(s.add("car.a", 1000));
        CHECK(s.add("prop.a", 500));
        CHECK(s.add("car.a", 1000));  // twice is once
        CHECK(s.owned().size() == 2 && s.spent() == 1500);
    }
    {
        shop::Store s;
        CHECK(s.open(dir, "slot 1/..\\x"));
        CHECK(s.owns("car.a") && s.owns("prop.a") && s.owned().size() == 2);
        CHECK(!s.owned()[0].bought_at.empty());
    }
    {
        shop::Store other;
        CHECK(other.open(dir, "another"));
        CHECK(!other.owns("car.a"));  // each slot has its own record
    }
    // A damaged record is kept aside and never overwritten silently.
    vmod::write_file_atomic(dir / "broken.json", "{ this is not json");
    shop::Store broken;
    CHECK(!broken.open(dir, "broken"));
    int kept = 0;
    for (const auto& entry : fs::directory_iterator(dir)) {
        if (entry.path().filename().string().find("broken.json.unreadable-") == 0) ++kept;
    }
    CHECK(kept == 1);
}

void run_ticks(shop::Shop& s, int n) {
    for (int k = 0; k < n; ++k) s.tick();
}

void test_shop() {
    section("shop");
    fs::path dir = temp_dir("shop");
    shop::Shop s;
    s.set_language(shop::Lang::En);
    s.set_catalog(shop::Catalog::parse(json_of(kCatalog)));
    CHECK(s.open_store(dir, "t"));
    const shop::Item& car = *s.catalog().find("car.a");
    std::string error;

    CHECK(!s.blocked(car, true).empty());  // no title yet
    CHECK(!s.request_buy("car.a", &error) && !error.empty());
    s.set_title("unit");
    CHECK(s.blocked(car, true).find("unit") != std::string::npos);  // no build file
    s.set_bindings(test_bindings());
    CHECK(s.blocked(car, true).find("tick") != std::string::npos);  // no tick
    s.set_tick_running(true);
    CHECK(s.blocked(car, true).empty());
    CHECK(!s.blocked(*s.catalog().find("prop.a"), true).empty());  // its proc needs a function that is missing
    CHECK(s.status().problems.size() == 3);  // the missing function and the two procs that cannot run

    g_cash = 5000;
    g_ready_polls = 0;
    g_deliver_works = true;
    CHECK(s.request_buy("car.a", &error));
    CHECK(!s.request_buy("car.free", &error));  // one action at a time
    run_ticks(s, 20);
    shop::Status st = s.status();
    CHECK(st.result_seq == 1 && st.last_ok && st.last_message.find("Auto A") != std::string::npos);
    CHECK(g_cash == 4000 && st.money_known && st.money == 4000);
    CHECK(g_made_model == vmod::joaat("model_a"));
    CHECK(s.owns("car.a") && !s.request_buy("car.a", &error));

    CHECK(s.request_buy("car.b", &error));  // too expensive
    run_ticks(s, 20);
    st = s.status();
    CHECK(st.result_seq == 2 && !st.last_ok && g_cash == 4000 && !s.owns("car.b"));

    g_ready_polls = 0;
    g_deliver_works = false;  // the game refuses: the money must stay
    CHECK(s.request_buy("car.free", &error));
    run_ticks(s, 20);
    st = s.status();
    CHECK(st.result_seq == 3 && !st.last_ok && g_cash == 4000 && !s.owns("car.free"));

    g_ready_polls = 0;
    g_deliver_works = true;
    CHECK(s.request_buy("car.free", &error));  // price 0: no money procs at all
    run_ticks(s, 20);
    CHECK(s.status().result_seq == 4 && s.status().last_ok && g_cash == 4000 && s.owns("car.free"));

    g_made_model = 0;
    g_ready_polls = 0;
    CHECK(s.request_deliver("car.a", &error));
    run_ticks(s, 20);
    CHECK(s.status().result_seq == 5 && s.status().last_ok && g_cash == 4000 && g_made_model == vmod::joaat("model_a"));
    CHECK(!s.request_deliver("car.b", &error));  // not owned

    g_cash = 123;
    s.request_money();
    run_ticks(s, 3);
    CHECK(s.status().money == 123 && s.status().result_seq == 5);

    // A second shop over the same folder: the record was written.
    shop::Shop again;
    again.set_catalog(shop::Catalog::parse(json_of(kCatalog)));
    CHECK(again.open_store(dir, "t"));
    CHECK(again.owns("car.a") && again.owns("car.free") && !again.owns("car.b"));
}

bool has(const std::string& page, const char* what) { return page.find(what) != std::string::npos; }

void test_menu() {
    section("phone screens");
    fs::path dir = temp_dir("menu");
    shop::Shop s;
    s.set_catalog(shop::Catalog::parse(json_of(kApps)));
    s.open_store(dir, "m");
    s.set_title("unit");
    s.set_bindings(test_bindings());
    s.set_tick_running(true);
    shop::Menu menu(s);
    using vmod::Nav;
    std::vector<std::pair<std::string, vmod::PhoneView>> shots;

    CHECK(!menu.open());
    menu.handle(Nav::Right);  // closed: nothing moves
    menu.handle(Nav::Toggle);
    CHECK(menu.open());
    std::string page = menu.dump();
    CHECK(page.find("[home] Obchody | Peniaze: nezistené") == 0);
    CHECK(has(page, "> Autá\n") && has(page, "  Reality\n") && has(page, "  Odd\n") && has(page, "  Moje veci\n"));
    CHECK(has(page, "  Stav módu (!)\n"));  // a function of the build file is missing

    g_cash = 5000;
    run_ticks(s, 3);  // the money asked for when the phone opened
    CHECK(has(menu.dump(), "Peniaze: $5,000"));
    shots.emplace_back("home", menu.view());

    // Five apps in rows of three: 0 1 2 / 3 4.
    menu.handle(Nav::Right);
    CHECK(has(menu.dump(), "> Reality\n"));
    menu.handle(Nav::Down);
    CHECK(has(menu.dump(), "> Stav módu"));
    menu.handle(Nav::Right);  // wraps
    CHECK(has(menu.dump(), "> Autá\n"));
    menu.handle(Nav::Left);
    CHECK(has(menu.dump(), "> Stav módu"));
    menu.handle(Nav::Up);
    CHECK(has(menu.dump(), "> Reality\n"));
    menu.handle(Nav::Right);
    menu.handle(Nav::Down);  // under the third app there is none: the last one
    CHECK(has(menu.dump(), "> Stav módu"));

    menu.handle(Nav::Select);
    page = menu.dump();
    CHECK(page.find("[app] Stav módu | $5,000") == 0);
    CHECK(has(page, "> Build hry  [unit test · unit]") && has(page, "Herné vlákno  [pripojené]"));
    CHECK(has(page, "function \"missing\": not found yet (not mapped)"));
    shots.emplace_back("status", menu.view());
    menu.handle(Nav::Down);
    CHECK(has(menu.dump(), "> Herné vlákno"));
    menu.handle(Nav::Back);
    CHECK(has(menu.dump(), "[home]"));

    // A shop that looks like a web page, with tabs.
    menu.handle(Nav::Right);
    menu.handle(Nav::Select);
    page = menu.dump();
    CHECK(page.find("[web] Autá | www.auta.test | $5,000") == 0);
    CHECK(has(page, "tabs: [Bežné] Zadarmo\n"));
    CHECK(has(page, "> Auto A  [$1,000]\n") && has(page, "  Auto B  [$999,999]\n"));
    shots.emplace_back("web-list", menu.view());
    menu.handle(Nav::Right);
    page = menu.dump();
    CHECK(has(page, "tabs: Bežné [Zadarmo]\n") && has(page, "> Zadarmo  [$0]\n"));
    menu.handle(Nav::Right);  // wraps to the first tab
    menu.handle(Nav::Down);
    CHECK(has(menu.dump(), "> Auto B"));
    menu.handle(Nav::Down);  // wraps
    CHECK(has(menu.dump(), "> Auto A"));

    // One item: its page, then the sheet that asks.
    menu.handle(Nav::Select);
    page = menu.dump();
    CHECK(page.find("[web detail] Autá | www.auta.test/a\n") == 0);
    CHECK(has(page, "  Auto A  [$1,000]\n") && has(page, "  text: Opis auta A.\n"));
    CHECK(has(page, "> (Kúpiť za $1,000)\n") && has(page, "  (Späť)\n") && !has(page, "sheet:"));
    shots.emplace_back("web-detail", menu.view());
    menu.handle(Nav::Select);
    page = menu.dump();
    CHECK(has(page, "sheet: Auto A | Kúpiť za $1,000? Na účte máš $5,000.\n"));
    CHECK(has(page, "  (Áno, kúpiť)\n") && has(page, "> (Nie, späť)\n"));
    shots.emplace_back("sheet", menu.view());
    menu.handle(Nav::Select);  // "no"
    run_ticks(s, 20);
    CHECK(!s.owns("car.a") && g_cash == 5000 && !has(menu.dump(), "sheet:"));

    g_ready_polls = 0;
    g_deliver_works = true;
    menu.handle(Nav::Select);
    menu.handle(Nav::Up);
    CHECK(has(menu.dump(), "> (Áno, kúpiť)\n"));
    menu.handle(Nav::Select);  // "yes"
    run_ticks(s, 20);
    page = menu.dump();
    CHECK(s.owns("car.a") && g_cash == 4000);
    CHECK(has(page, "  Auto A  [vlastníš]\n") && has(page, "> (Privolať)\n") && has(page, "* Kúpené: Auto A\n"));
    shots.emplace_back("bought", menu.view());

    g_ready_polls = 0;
    g_made_model = 0;
    menu.handle(Nav::Select);  // call it again
    run_ticks(s, 20);
    CHECK(g_made_model == vmod::joaat("model_a") && g_cash == 4000 && has(menu.dump(), "* Doručené: Auto A\n"));
    menu.handle(Nav::Down);
    menu.handle(Nav::Select);  // "back"
    page = menu.dump();
    CHECK(page.find("[web] Autá") == 0 && has(page, "> Auto A  [vlastníš]\n") && has(page, "| $4,000"));
    menu.handle(Nav::Back);
    CHECK(has(menu.dump(), "  Moje veci (1)\n"));

    // A shop that looks like an app; its first item cannot be handed over.
    menu.handle(Nav::Right);
    menu.handle(Nav::Select);
    page = menu.dump();
    CHECK(page.find("[app] Reality | $4,000") == 0 && !has(page, "tabs:"));
    CHECK(has(page, "> Garáž  [$500]  (dim)\n") && has(page, "  Prsteň  [$50]\n"));
    shots.emplace_back("app-list", menu.view());
    menu.handle(Nav::Left);  // no tabs: nothing moves
    menu.handle(Nav::Select);
    page = menu.dump();
    CHECK(page.find("[app detail] Reality\n") == 0);
    CHECK(has(page, "  note: Chýba") && has(page, "> (Kúpiť za $500)  (dim)\n"));
    shots.emplace_back("blocked", menu.view());
    menu.handle(Nav::Select);
    page = menu.dump();
    CHECK(has(page, "! Chýba") && !has(page, "sheet:") && !s.owns("prop.a"));
    menu.handle(Nav::Back);

    // Goods of a kind of their own, bought once and for all.
    menu.handle(Nav::Down);
    menu.handle(Nav::Select);
    CHECK(has(menu.dump(), "> (Kúpiť za $50)\n"));
    g_ready_polls = 0;
    menu.handle(Nav::Select);
    menu.handle(Nav::Back);  // "back" closes the sheet only
    CHECK(has(menu.dump(), "[app detail]") && !has(menu.dump(), "sheet:"));
    menu.handle(Nav::Select);
    menu.handle(Nav::Down);
    menu.handle(Nav::Select);
    run_ticks(s, 20);
    page = menu.dump();
    CHECK(s.owns("gem.a") && g_cash == 3950 && g_made_model == vmod::joaat("ring"));
    CHECK(has(page, "  Prsteň  [vlastníš]\n") && has(page, "> (Späť)\n") && !has(page, "Privolať"));
    menu.handle(Nav::Select);
    CHECK(menu.dump().find("[app] Reality") == 0);
    menu.handle(Nav::Back);

    // What was bought.
    menu.handle(Nav::Right);
    menu.handle(Nav::Right);
    CHECK(has(menu.dump(), "> Moje veci (2)\n"));
    menu.handle(Nav::Select);
    page = menu.dump();
    CHECK(page.find("[app] Moje veci | $3,950") == 0);
    CHECK(has(page, "> Auto A  [$1,000]\n") && has(page, "  Prsteň  [$50]\n"));
    shots.emplace_back("owned", menu.view());
    menu.handle(Nav::Select);
    CHECK(menu.dump().find("[web detail] Autá") == 0);
    menu.handle(Nav::Back);
    CHECK(menu.dump().find("[app] Moje veci") == 0);
    menu.handle(Nav::Back);
    menu.handle(Nav::Back);
    CHECK(!menu.open());
    menu.handle(Nav::Toggle);
    CHECK(menu.open() && has(menu.dump(), "[home]"));

    // The screens as pictures: into VMOD_PICTURES when it is set (to look at
    // them), else into the test's own folder.
    wchar_t wanted[MAX_PATH] = {};
    const fs::path pictures = GetEnvironmentVariableW(L"VMOD_PICTURES", wanted, MAX_PATH) ? fs::path(wanted) : dir;
    vmod::PhoneTheme theme;
    theme.read(json_of(R"({"width": 372, "accent": "#EC4899", "columns": 3, "app_colors": {"screen": "#0F1117"},
                          "anchor": "Bottom-Left", "font": "Segoe UI", "clock": true, "nonsense": 1})"));
    CHECK(theme.anchor == "bottom-left" && theme.accent == 0xEC4899 && theme.dark.screen == 0x0F1117);
    std::error_code ec;
    for (const auto& [name, view] : shots) {
        const fs::path file = pictures / ("phone-" + name + ".png");
        CHECK(vmod::PhoneOverlay::render_to_file(view, theme, dir, file));
        CHECK(fs::file_size(file, ec) > 8000);
    }
    // A picture of the mod's own in place of a symbol, and a file that is not one.
    CHECK(fs::copy_file(pictures / "phone-home.png", dir / "icon.png", fs::copy_options::overwrite_existing, ec));
    vmod::write_file_atomic(dir / "broken.png", "this is not a picture");
    vmod::PhoneView with_pictures = shots.front().second;
    with_pictures.tiles[0].icon = L"icon.png";
    with_pictures.tiles[1].icon = L"broken.png";
    with_pictures.tiles[2].icon = L"missing.png";
    CHECK(vmod::PhoneOverlay::render_to_file(with_pictures, theme, dir, pictures / "phone-pictures.png"));
    CHECK(vmod::PhoneOverlay::render_to_file(shots.front().second, theme, dir, dir / "half.bmp", 0.5));
    CHECK(fs::file_size(dir / "half.bmp", ec) > 8000);
}

void test_keys() {
    section("keys");
    CHECK(vmod::key_from_name("F4") == VK_F4);
    CHECK(vmod::key_from_name("f12") == VK_F12);
    CHECK(vmod::key_from_name("NUMPAD8") == VK_NUMPAD8);
    CHECK(vmod::key_from_name("Enter") == VK_RETURN);
    CHECK(vmod::key_from_name("k") == 'K');
    CHECK(vmod::key_from_name("nonsense") == 0);
    CHECK(vmod::pad_button_from_name("LB") == 0x0100);
    CHECK(vmod::pad_button_from_name("dpad_down") == 0x0002);
    CHECK(vmod::pad_button_from_name("?") == 0);
}

void test_key_hold() {
    section("keys kept from the game");
    using Mode = vmod::KeyHold::Mode;
    CHECK(vmod::key_from_name("Ctrl") == VK_CONTROL && vmod::key_from_name("shift") == VK_SHIFT);
    CHECK(vmod::key_from_name("space") == VK_SPACE && vmod::key_from_name("g") == 'G');
    CHECK(vmod::key_label('G') == L"G" && vmod::key_label(VK_SPACE) == L"Space" && vmod::key_label(VK_CONTROL) == L"Ctrl");
    CHECK(vmod::key_label(VK_F4) == L"F4" && vmod::key_label(VK_NUMPAD5) == L"Num5" && vmod::key_label(0) == L"?");

    // Nothing is kept while nothing is asked for.
    CHECK(!vmod::KeyHold::keeps(Mode::None, nullptr, 0, VK_SPACE, false));
    // A screen of ours is up: the game's keys are kept...
    for (int vk : {VK_SPACE, VK_RETURN, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_LCONTROL, VK_RCONTROL, VK_BACK,
                   VK_ESCAPE, VK_TAB, VK_LSHIFT, int{'W'}, int{'B'}, int{'T'}, int{'1'}, VK_NUMPAD5}) {
        CHECK(vmod::KeyHold::keeps(Mode::All, nullptr, 0, vk, false));
    }
    // ...but never Alt and what goes with it, the layer's function keys,
    // the Windows keys, the lock keys or the media keys.
    for (int vk : {VK_MENU, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN, VK_F4, VK_F5, VK_F10, VK_F11, VK_CAPITAL,
                   VK_NUMLOCK, VK_SNAPSHOT, VK_VOLUME_UP, VK_MEDIA_PLAY_PAUSE}) {
        CHECK(!vmod::KeyHold::keeps(Mode::All, nullptr, 0, vk, false));
    }
    CHECK(!vmod::KeyHold::keeps(Mode::All, nullptr, 0, VK_TAB, true));     // Alt+Tab
    CHECK(!vmod::KeyHold::keeps(Mode::All, nullptr, 0, VK_RETURN, true));  // Alt+Enter, the layer's
    CHECK(!vmod::KeyHold::keeps(Mode::All, nullptr, 0, 0x07, false) && !vmod::KeyHold::keeps(Mode::All, nullptr, 0, 0xFF, false));
    // On the game phone's home screen only the shops' key is kept.
    const int only[] = {'G'};
    CHECK(vmod::KeyHold::keeps(Mode::Some, only, 1, 'G', false));
    CHECK(!vmod::KeyHold::keeps(Mode::Some, only, 1, VK_SPACE, false) && !vmod::KeyHold::keeps(Mode::Some, only, 1, 'G', true));
    const int sides[] = {VK_CONTROL, VK_SHIFT};
    CHECK(vmod::KeyHold::keeps(Mode::Some, sides, 2, VK_LCONTROL, false) && vmod::KeyHold::keeps(Mode::Some, sides, 2, VK_RSHIFT, false));
    CHECK(!vmod::KeyHold::keeps(Mode::Some, sides, 2, VK_LMENU, false));
    // No hook is set by asking for nothing.
    vmod::KeyHold::hold(Mode::None);
    CHECK(!vmod::KeyHold::active());

    // A key the mod presses for the game is not a press of the player's:
    // the mod's own menu must not take it for "back" (it did, in the game:
    // the shops closed in the same moment they opened). The test presses no
    // real key.
    static std::vector<std::pair<int, bool>> sent;
    sent.clear();
    vmod::KeyHold::set_sender([](int vk, bool up) { sent.push_back({vk, up}); });
    CHECK(!vmod::KeyHold::tapping(VK_CONTROL) && !vmod::KeyHold::tapping(VK_UP));
    vmod::KeyHold::tap(VK_CONTROL, 30);
    CHECK(sent.size() == 1 && sent[0] == std::make_pair(int{VK_CONTROL}, false));
    CHECK(vmod::KeyHold::tapping(VK_CONTROL) && vmod::KeyHold::tapping(VK_LCONTROL) && vmod::KeyHold::tapping(VK_RCONTROL));
    CHECK(!vmod::KeyHold::tapping(VK_UP) && !vmod::KeyHold::take(VK_CONTROL));
    vmod::KeyHold::hold(Mode::None);  // too early to let go
    CHECK(sent.size() == 1);
    Sleep(60);
    vmod::KeyHold::hold(Mode::None);
    CHECK(sent.size() == 2 && sent[1] == std::make_pair(int{VK_CONTROL}, true));
    CHECK(vmod::KeyHold::tapping(VK_CONTROL));  // the keyboard's state hears of the release a moment later
    Sleep(250);
    CHECK(!vmod::KeyHold::tapping(VK_CONTROL) && !vmod::KeyHold::tapping(VK_LCONTROL));
    vmod::KeyHold::hold(Mode::None);
    CHECK(sent.size() == 2 && !vmod::KeyHold::active());
    vmod::KeyHold::set_sender(nullptr);
}

void test_game_phone() {
    section("the game's own phone");
    // A stand-in for the game's heap: 4 MB of our own. The game has many
    // objects of the state's class, all alike; the phone's is the one the
    // home screen's own object leads to: screen -> record -> slot -> object.
    const size_t size = size_t{4} << 20;
    auto* heap = static_cast<uint8_t*>(VirtualAlloc(nullptr, size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE));
    CHECK(heap != nullptr);
    if (!heap) return;
    const uintptr_t base = reinterpret_cast<uintptr_t>(heap);
    static const uint8_t kTitle[0x2000] = {};
    vmod::Title title = vmod::make_title(reinterpret_cast<uintptr_t>(kTitle), sizeof kTitle, "unit", false);
    const uint64_t table = title.base + 0x1F10;         // the state's class
    const uint64_t screen_table = title.base + 0x17F0;  // the home screen's
    const uint32_t kHome = 0x7D42FA3B;                  // the home screen's name
    auto put = [&](size_t at, auto value) { std::memcpy(heap + at, &value, sizeof value); };
    auto allocation = [&](size_t at, uint64_t first, uint32_t alloc_size) {
        put(at - 16, static_cast<uint32_t>(base + at - 16));  // the header: its own address, its size
        put(at - 12, alloc_size);
        put(at, first);
    };
    auto state_object = [&](size_t at) {
        allocation(at, table, 0x1C0);
        put(at + 0x150, int32_t{-1});
    };
    // A phone: its screen, the record, the slot and the state's object,
    // each somewhere else on the heap. It starts put away.
    struct Phone {
        size_t screen, record, slot, object;
    };
    auto make_phone = [&](const Phone& p) {
        allocation(p.screen, screen_table, 0x1D0);
        put(p.screen + 0x134, kHome);
        put(p.screen + 0x78, uint64_t{base + p.record});
        put(p.record, uint64_t{base + p.slot});
        put(p.record + 0x10, uint64_t{0});
        put(p.slot, uint64_t{base + p.object});
        state_object(p.object);
    };
    // Up: the record points back at the screen, the object at the record.
    auto raise = [&](const Phone& p, bool up) {
        put(p.record + 0x10, up ? uint64_t{base + p.screen} : uint64_t{0});
        put(p.object + 0x30, up ? uint64_t{base + p.record} : uint64_t{0});
        put(p.object + 0x148, up ? uint32_t{10} : uint32_t{0});
        put(p.object + 0x150, up ? int32_t{0} : int32_t{-1});
        put(p.object + 0x1A8, up ? uint32_t{14} : uint32_t{0});
        put(p.object + 0x1B1, up ? uint8_t{1} : uint8_t{0});
    };

    // Objects of the state's class that belong to other screens, one of them
    // "up" with fourteen things to choose from.
    state_object(0x1040);
    state_object(0x200040);
    put(0x200040 + 0x148, uint32_t{10});
    put(0x200040 + 0x1A8, uint32_t{14});
    put(0x200040 + 0x1B1, uint8_t{1});
    allocation(0x2C0040, screen_table, 0x2D0);  // the screen's class in an allocation of another size
    put(0x2C0040 + 0x134, kHome);
    allocation(0x2E0040, screen_table, 0x1D0);  // the screen's class under another name
    put(0x2E0040 + 0x134, uint32_t{0x11111111});
    put(0x250048, screen_table);                // the table's address, not on a 16-byte step

    const std::string build = R"({"game_phone": {
        "screen": {"table": {"rva": "0x17f0"}, "alloc_size": "0x1d0",
                   "name": {"at": "0x134", "value": "0x7D42FA3B"}, "link": "0x78"},
        "link": {"slot": "0x0", "screen": "0x10"},
        "object": {"table": {"rva": "0x1f10"}, "alloc_size": "0x1c0", "link": "0x30"},
        "state": {"at": "0x148", "open": 10}, "index": "0x150", "app": "0x168", "count": "0x1a8", "home": "0x1b1",
        "search": [")" + hex(base) + R"(", ")" + hex(base + size) + R"("]}})";
    std::string problem;
    vmod::GamePhoneSpec spec = vmod::GamePhoneSpec::read(title, json_of(build), &problem);
    CHECK(spec.usable() && problem.empty());
    CHECK(spec.screen_table == screen_table && spec.screen_alloc_size == 0x1D0 && spec.screen_name_at == 0x134);
    CHECK(spec.screen_name == kHome && spec.screen_link_at == 0x78 && spec.link_slot_at == 0 && spec.link_screen_at == 0x10);
    CHECK(spec.table == table && spec.alloc_size == 0x1C0 && spec.object_link_at == 0x30 && spec.state_open == 10);
    CHECK(spec.search_begin == base && spec.search_end == base + size);
    // A build file that says nothing about the phone is no mistake; a broken one is.
    CHECK(!vmod::GamePhoneSpec::read(title, json_of("{}"), &problem).usable() && problem.empty());
    CHECK(!vmod::GamePhoneSpec::read(title, json_of(R"({"game_phone": {"screen": {"table": {"rva": "0x999999"}}}})"), &problem).usable());
    CHECK(problem.find("screen") != std::string::npos);
    problem.clear();
    CHECK(!vmod::GamePhoneSpec::read(title, json_of(R"({"game_phone": {"screen": {"table": {"rva": "0x17f0"}}}})"), &problem).usable());
    CHECK(problem.find("link") != std::string::npos);  // the screen says nothing of where it leads
    problem.clear();
    CHECK(!vmod::GamePhoneSpec::read(title, json_of(R"({"game_phone": {"screen": {"table": {"rva": "0x17f0"}, "link": "0x78"}}})"), &problem).usable());
    CHECK(problem.find("object") != std::string::npos);
    problem.clear();
    CHECK(!vmod::GamePhoneSpec::read(title, json_of(R"({"game_phone": {"screen": {"table": {"rva": "0x17f0"}, "link": "0x78"},
        "object": {"table": {"rva": "0x1f10"}}}})"), &problem).usable());
    CHECK(problem.find("state") != std::string::npos);

    // No home screen anywhere yet (the game is still loading): not found.
    vmod::GamePhone early;
    early.configure(spec);
    CHECK(!early.locate() && !early.read().found);

    // The phone's parts lie where the game happened to put them: the state's
    // object is not next to the screen (it was, in four runs, and then not).
    const Phone first{0x300040, 0x100040, 0x180000, 0x340040};
    make_phone(first);
    const size_t at = first.object;

    vmod::GamePhone phone;
    CHECK(!phone.configured() && !phone.locate() && !phone.read().found);
    phone.configure(spec);
    CHECK(phone.configured() && !phone.read().found);  // not looked for yet
    CHECK(phone.locate());
    CHECK(phone.screen() == base + first.screen);

    // Away: nothing but "found".
    vmod::GamePhoneState state = phone.read();
    CHECK(state.found && !state.open && !state.home && state.index == -1 && state.count == 0 && phone.object() == 0);
    // Up, on its home screen, the second app chosen.
    raise(first, true);
    put(at + 0x150, int32_t{1});
    put(at + 0x168, uint32_t{0x4AF7EA83});
    state = phone.read();
    CHECK(state.found && state.open && state.home && state.index == 1 && state.app == 0x4AF7EA83 && state.count == 14);
    CHECK(phone.object() == base + at);
    // An app is open: the phone is up, its home screen does not have the keys.
    put(at + 0x1B1, uint8_t{0});
    state = phone.read();
    CHECK(state.open && !state.home && state.index == 1);
    put(at + 0x1B1, uint8_t{1});
    // The pointers that lead back are what says "up": an object that only
    // looks up (it may be another screen's by now) is not taken for the phone.
    put(first.record + 0x10, uint64_t{0});
    CHECK(phone.read() == (vmod::GamePhoneState{true, false, false, -1, 0, 0}));
    put(first.record + 0x10, uint64_t{base + first.screen});
    put(at + 0x30, uint64_t{base + 0x1040});
    CHECK(phone.read() == (vmod::GamePhoneState{true, false, false, -1, 0, 0}));
    put(at + 0x30, uint64_t{base + first.record});
    CHECK(phone.read().open);
    // The slot leads somewhere that is no object of the state's class, or nowhere.
    put(first.slot, uint64_t{base + 0x2E0040});
    CHECK(phone.read().found && !phone.read().open && phone.object() == 0);
    put(first.slot, uint64_t{0});
    CHECK(phone.read().found && !phone.read().open);
    put(first.slot, uint64_t{0x10});  // not memory at all
    CHECK(phone.read().found && !phone.read().open);
    put(first.slot, uint64_t{base + at});
    CHECK(phone.read().open);
    // Away again.
    raise(first, false);
    CHECK(phone.read() == (vmod::GamePhoneState{true, false, false, -1, 0, 0}));

    // Two home screens at once: none is taken while both phones are away,
    // and the one that is up when one is.
    const Phone second{0x380040, 0x108040, 0x188000, 0x3C0040};
    make_phone(second);
    vmod::GamePhone other;
    other.configure(spec);
    CHECK(!other.locate());
    raise(second, true);
    CHECK(other.locate() && other.screen() == base + second.screen && other.read().open);
    CHECK(phone.locate() && phone.screen() == base + first.screen);  // the one already known is kept while it is there

    // The screen is gone (the game freed it): not found, and found again
    // where the other one is.
    put(first.screen, uint64_t{0});
    CHECK(!phone.read().found && phone.screen() == 0);
    CHECK(phone.locate() && phone.screen() == base + second.screen);
    put(second.screen + 0x134, uint32_t{0});  // the same class, no longer the home screen
    CHECK(!phone.read().found && !phone.locate());
    put(second.screen + 0x134, kHome);
    CHECK(phone.locate() && phone.read().open);
    // Memory that goes away under it is an answer too, not a crash.
    vmod::GamePhone lost = phone;
    VirtualFree(heap, 0, MEM_RELEASE);
    CHECK(!lost.read().found);
    CHECK(!lost.locate());
}

void test_prompts() {
    section("key prompts");
    fs::path dir = temp_dir("prompts");
    wchar_t wanted[MAX_PATH] = {};
    const fs::path pictures = GetEnvironmentVariableW(L"VMOD_PICTURES", wanted, MAX_PATH) ? fs::path(wanted) : dir;
    vmod::PromptStyle style;
    style.read(json_of(R"({"text_size": 30, "row": 50, "cap_text": "#101010", "font": "No Such Font", "nonsense": true})"));
    CHECK(style.text_size == 30 && style.row == 50 && style.cap_text == 0x101010 && style.cap == 28);
    std::error_code ec;
    const std::vector<vmod::Prompt> lines = {{L"Obchody", L"G"}, {L"Vybrať", L"Space"}, {L"Späť", L"Ctrl"}};
    // A font that is not installed falls back to one that is.
    CHECK(vmod::PromptOverlay::render_to_file(lines, style, dir / "fallback.png"));
    CHECK(fs::file_size(dir / "fallback.png", ec) > 600);
    const vmod::PromptStyle shipped;
    CHECK(vmod::PromptOverlay::render_to_file(lines, shipped, pictures / "prompts.png"));
    CHECK(fs::file_size(pictures / "prompts.png", ec) > 600);
    // The game's own three lines, to lay beside a picture of the game.
    CHECK(vmod::PromptOverlay::render_to_file({{L"Reminders", L"B"}, {L"Select", L"Space"}, {L"Exit", L"Ctrl"}}, shipped,
                                              pictures / "prompts-like-game.png", 1.0, 0x0C0D10));
    CHECK(vmod::PromptOverlay::render_to_file({{L"Shops", L"G"}}, shipped, dir / "one.bmp", 2.0));
    CHECK(fs::file_size(dir / "one.bmp", ec) > 2000);
    CHECK(!vmod::PromptOverlay::render_to_file(lines, shipped, dir / "no-such-folder?" / "x.png"));

    // How the shop's phone tells where it was closed from.
    shop::Shop s;
    s.set_catalog(shop::Catalog::parse(json_of(kApps)));
    shop::Menu menu(s);
    using vmod::Nav;
    menu.handle(Nav::Toggle);
    menu.handle(Nav::Toggle);
    CHECK(!menu.open() && !menu.take_left_by_back());  // put away by its own key
    menu.handle(Nav::Toggle);
    menu.handle(Nav::Select);
    menu.handle(Nav::Back);
    CHECK(menu.open() && !menu.take_left_by_back());   // back to the home screen
    menu.handle(Nav::Back);
    CHECK(!menu.open() && menu.take_left_by_back());   // back from the home screen
    CHECK(!menu.take_left_by_back());                  // asked once
    menu.handle(Nav::Toggle);
    CHECK(menu.open() && !menu.take_left_by_back());
}

void test_window_settled() {
    section("when a mod's window may show");
    const RECT monitor{0, 0, 1920, 1080};
    const RECT left_monitor{-1280, 54, 0, 1078};
    // The game's window as it is while the layer has not made its swap
    // chain: framed and smaller than the screen (about what the session of
    // 2026-12-12 21:41 had, with an inside of 1818x993).
    const RECT framed{43, 0, 1877, 1032};
    CHECK(!vmod::window_settled(true, framed, monitor, 9'000));
    CHECK(!vmod::window_settled(true, monitor, monitor, 9'000));  // maximized is still framed
    // Borderless over its monitor: the layer's switch, made after the swap chain.
    CHECK(vmod::window_settled(false, monitor, monitor, 9'000));
    CHECK(vmod::window_settled(false, RECT{0, 0, 1920, 1079}, monitor, 9'000));  // the composed mode, a pixel short
    CHECK(vmod::window_settled(false, left_monitor, left_monitor, 9'000));
    // A window without a frame that is not the game's full picture yet.
    CHECK(!vmod::window_settled(false, RECT{0, 0, 640, 400}, monitor, 9'000));
    CHECK(!vmod::window_settled(false, RECT{-32000, -32000, -31840, -31972}, monitor, 9'000));  // minimized
    CHECK(!vmod::window_settled(false, monitor, RECT{0, 0, 0, 0}, 9'000));
    // A game kept in a framed window: after the wait.
    CHECK(!vmod::window_settled(true, framed, monitor, vmod::kSettleMs - 1));
    CHECK(vmod::window_settled(true, framed, monitor, vmod::kSettleMs));
    CHECK(vmod::window_settled(true, framed, monitor, 5, 0));
    // No window, no answer.
    CHECK(!vmod::game_window_settled(nullptr));
}

// ---- the probe ---------------------------------------------------------------

struct Wallet {
    uint64_t pad[6];
    int32_t cash;  // +0x30
};
struct Owner {
    uint64_t pad;
    Wallet* wallet;  // +8
};
alignas(16) uint8_t g_probe_image[4096];
char g_probe_marker[] = "vmod-probe-marker-7731";

bool has(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

void test_probe() {
    section("probe");
    // A "title" over memory of our own: a call at +0x10 to +0x80, and at
    // +0x100 the pointer a path to the cash starts from.
    auto wallet = std::make_unique<Wallet>();
    auto owner = std::make_unique<Owner>();
    owner->wallet = wallet.get();
    wallet->cash = 99418593;
    std::memset(g_probe_image, 0, sizeof g_probe_image);
    const uint8_t call[] = {0xE8, 0x6B, 0x00, 0x00, 0x00};
    std::memcpy(g_probe_image + 0x10, call, sizeof call);
    Owner* root = owner.get();
    std::memcpy(g_probe_image + 0x100, &root, sizeof root);

    probe::Probe p;
    CHECK(has(p.run("info"), "not mapped yet"));
    CHECK(has(p.run("r i32 t+0x10"), "not mapped yet"));
    p.set_title(vmod::make_title(reinterpret_cast<uintptr_t>(g_probe_image), sizeof g_probe_image, "unit", true));
    CHECK(has(p.run("info"), "build unit"));

    CHECK(has(p.run("rb t+0x10 5"), "E8 6B 00 00 00"));
    CHECK(has(p.run("r i32 [[t+0x100]+0x8]+0x30"), "= 99418593 "));
    char root_at[32];
    std::snprintf(root_at, sizeof root_at, "= 0x%llX", static_cast<unsigned long long>(reinterpret_cast<uintptr_t>(root)));
    CHECK(has(p.run("r ptr t+0x100"), root_at));
    CHECK(has(p.run("r i32 [0x10]"), "nothing can be read"));
    CHECK(has(p.run("r i32 t+"), "missing"));
    CHECK(has(p.run("fly"), "unknown command"));
    CHECK(has(p.run("pat E8 6B 00 00 00"), "t+0x10"));
    CHECK(has(p.run("xref t+0x80"), "t+0x11") && has(p.run("xref t+0x80"), "call"));
    char marker_at[32];
    std::snprintf(marker_at, sizeof marker_at, "0x%llX",
                  static_cast<unsigned long long>(reinterpret_cast<uintptr_t>(g_probe_marker)));
    CHECK(has(p.run("findstr vmod-probe-marker-7731"), marker_at));

    // The value, then the value after it changed: one place is left.
    const uintptr_t cash_at = reinterpret_cast<uintptr_t>(&wallet->cash);
    CHECK(has(p.run("next 5"), "no scan yet"));
    CHECK(has(p.run("scan i32 99418593"), "hit(s)"));
    CHECK(std::find(p.hits().begin(), p.hits().end(), cash_at) != p.hits().end());
    wallet->cash = 99418000;
    CHECK(has(p.run("next down"), "left"));
    CHECK(has(p.run("next 99418000"), "1 hit(s) left"));
    CHECK(p.hits().size() == 1 && p.hits()[0] == cash_at);
    CHECK(has(p.run("hits"), "99418000 (0x"));
    CHECK(has(p.run("r i32 h0"), "99418000"));
    wallet->cash = 5;
    CHECK(has(p.run("next 99418000"), "0 hit(s) left"));

    // A float is found within a hair, and by a range.
    static float g_speed = 0;
    g_speed = 327.4375f;
    CHECK(has(p.run("scan f32 327.4375"), "hit(s)"));
    CHECK(std::find(p.hits().begin(), p.hits().end(), reinterpret_cast<uintptr_t>(&g_speed)) != p.hits().end());
    CHECK(has(p.run("scan f32 327..328"), "hit(s)"));
    CHECK(std::find(p.hits().begin(), p.hits().end(), reinterpret_cast<uintptr_t>(&g_speed)) != p.hits().end());

    // The path from the title's own data to the cash, as the build file takes it.
    char ask[64];
    std::snprintf(ask, sizeof ask, "chain 0x%llX", static_cast<unsigned long long>(cash_at));
    std::string paths = p.run(ask);
    if (!has(paths, "[[t+0x100]+0x8]+0x30")) std::printf("%s\n", paths.c_str());
    CHECK(has(paths, "[[t+0x100]+0x8]+0x30"));
    CHECK(has(paths, "{\"address\": {\"rva\": \"0x100\"}, \"chain\": [\"0x8\", \"0x30\"]}"));
    CHECK(has(p.run("chain t+0x100"), "no path is needed"));

    // Taking a mod out of the process, or bringing one in, changes the
    // process: off unless writing was switched on.
    for (const char* command : {"loaded", "load x.dll", "unload x.dll", "reload x.dll"}) {
        CHECK(has(p.run(command), "writing is off"));
    }
    CHECK(p.loaded_mods().empty());
}

/// `load`, `unload` and `reload` with a real mod: HelloVodka, which is built
/// beside this test. No title is mapped here, so its thread waits for one,
/// which is the state a mod has to be able to leave at once.
void test_probe_loads() {
    section("probe: load, unload, reload");
    const fs::path dll = vmod::module_path(nullptr).parent_path() / "HelloVodka.dll";
    if (!fs::exists(dll)) {
        std::printf("  (no HelloVodka.dll beside the test: left out)\n");
        return;
    }
    const fs::path root = fs::temp_directory_path() / ("vmod-unit-" + std::to_string(GetCurrentProcessId())) / "hot";
    const fs::path copies = root / "copies";
    const fs::path folder = root / "Hello Vodka";  // a path with a space in it, and not the DLL's name
    fs::create_directories(folder);
    fs::create_directories(copies);
    // A copy an earlier game left behind goes when the folder is taken over.
    const fs::path stale = copies / "HelloVodka.hot-1-1.dll";
    vmod::write_file_atomic(stale, "not a DLL");
    auto quoted = [](const fs::path& path) { return "\"" + vmod::narrow(path.wstring()) + "\""; };
    auto copies_left = [&] {
        size_t count = 0;
        std::error_code ec;
        for (const fs::directory_entry& entry : fs::directory_iterator(copies, ec)) {
            if (entry.is_regular_file()) ++count;
        }
        return count;
    };

    probe::Probe p;
    p.set_writing(true);
    p.set_shadow_dir(copies);
    CHECK(!fs::exists(stale));
    CHECK(has(p.run("loaded"), "no mod that can be unloaded is loaded"));
    CHECK(has(p.run("load"), "load PATH [FOLDER]"));
    CHECK(has(p.run("load " + quoted(root / "nosuch.dll")), "load: no such file"));
    CHECK(has(p.run("reload " + quoted(root / "nosuch.dll")), "reload: no such file"));
    CHECK(has(p.run("unload HelloVodka.dll"), "HelloVodka.dll is not loaded"));
    CHECK(has(p.run("unload C:\\HelloVodka.dll"), "unload NAME"));
    CHECK(has(p.run("unload kernel32.dll"), "does not export vmod_shutdown"));
    CHECK(has(p.run("unload " + vmod::narrow(vmod::module_path(nullptr).filename().wstring())), "it stays"));

    const std::string loaded = p.run("load " + quoted(dll) + " " + quoted(folder));
    CHECK(has(loaded, "loaded HelloVodka.dll at 0x") && has(loaded, "its folder: " + vmod::narrow(folder.wstring())));
    if (p.loaded_mods().size() != 1) {
        CHECK(false);
        std::printf("%s", loaded.c_str());
        return;
    }
    const fs::path copy = p.loaded_mods()[0].shadow;
    CHECK(fs::exists(copy) && copy.parent_path() == copies && copies_left() == 1);
    // Mapped under the copy's name: the file that was built stays free for the next build.
    CHECK(GetModuleHandleW(copy.filename().c_str()) != nullptr && GetModuleHandleW(L"HelloVodka.dll") == nullptr);
    HANDLE writable = CreateFileW(dll.c_str(), GENERIC_WRITE, 0, nullptr, OPEN_EXISTING, 0, nullptr);
    CHECK(writable != INVALID_HANDLE_VALUE);
    if (writable != INVALID_HANDLE_VALUE) CloseHandle(writable);
    // It keeps its files where it was told, under the folder's name.
    const fs::path log = folder / "Hello Vodka.log";
    for (int waited = 0; waited < 5000 && !fs::exists(log); waited += 20) Sleep(20);
    CHECK(fs::exists(log));
    CHECK(has(p.run("load " + quoted(dll)), "HelloVodka.dll is loaded already"));
    CHECK(has(p.run("loaded"), "HelloVodka.dll") && has(p.run("loaded"), "brought in by `load`"));

    // A new build in its place: the folder is kept without being named again.
    const std::string again = p.run("reload " + quoted(dll));
    CHECK(has(again, "unloaded HelloVodka.dll") && has(again, "loaded HelloVodka.dll at 0x") &&
          has(again, "its folder: " + vmod::narrow(folder.wstring())));
    CHECK(!fs::exists(copy) && copies_left() == 1 && p.loaded_mods().size() == 1);
    // The build that left said so in its log, which the new one puts aside
    // when it opens its own. Only the one put aside is read, and asked for
    // more than once: the log itself must not be held open while it is being
    // moved, and for a moment after the move the file cannot be opened.
    const fs::path previous = folder / "Hello Vodka.previous.log";
    std::string left;
    for (int waited = 0; waited < 5000 && !has(left, "shutdown: done"); waited += 20) {
        Sleep(20);
        left = vmod::read_file(previous).value_or("");
    }
    CHECK(has(left, "shutdown: done"));

    // And out again: its thread has ended, its module and its copy are gone.
    const fs::path last = p.loaded_mods().empty() ? fs::path() : p.loaded_mods()[0].shadow;
    CHECK(has(p.run("unload HelloVodka"), "unloaded HelloVodka.dll"));
    CHECK(p.loaded_mods().empty() && copies_left() == 0);
    CHECK(!last.empty() && GetModuleHandleW(last.filename().c_str()) == nullptr);
    CHECK(has(p.run("unload HelloVodka.dll"), "HelloVodka.dll is not loaded"));
    CHECK(has(p.run("loaded"), "no mod that can be unloaded is loaded"));
}

// ---- recordings ----------------------------------------------------------------

/// What plays the game's state in the snapshots below.
struct PhoneState {
    uint32_t pad0[4];
    uint32_t open;  // +0x10
    uint32_t pad1[3];
    uint32_t counter;  // +0x20
    uint32_t pad2[3];
    int32_t cursor;  // +0x30
    char text[32];
};

LRESULT CALLBACK plain_window(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcW(hwnd, message, wparam, lparam);
}

void test_snapshots() {
    section("snapshots");
    const fs::path root = fs::temp_directory_path() / ("vmod-unit-" + std::to_string(GetCurrentProcessId())) / "rec";

    // Four pages of our own: the state, two with the same content, one of zeros.
    auto* pages = static_cast<uint8_t*>(VirtualAlloc(nullptr, 4 * 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE));
    CHECK(pages != nullptr);
    if (!pages) return;
    auto* state = reinterpret_cast<PhoneState*>(pages + 0x100);
    std::memset(pages + 4096, 0x5A, 2 * 4096);
    std::snprintf(state->text, sizeof state->text, "vmod-snap-marker-4412");
    // A "title" again: code at +0x10, a pointer at +0x100 that leads to the
    // cash, the money itself at +0x200 and a copy of the flag at +0x300.
    auto wallet = std::make_unique<Wallet>();
    auto owner = std::make_unique<Owner>();
    owner->wallet = wallet.get();
    wallet->cash = 77001234;
    std::memset(g_probe_image, 0, sizeof g_probe_image);
    const uint8_t call[] = {0xE8, 0x6B, 0x00, 0x00, 0x00};
    std::memcpy(g_probe_image + 0x10, call, sizeof call);
    Owner* owner_at = owner.get();
    std::memcpy(g_probe_image + 0x100, &owner_at, sizeof owner_at);
    auto set_title_data = [&](int64_t money, uint32_t open) {
        std::memcpy(g_probe_image + 0x200, &money, sizeof money);
        std::memcpy(g_probe_image + 0x300, &open, sizeof open);
    };
    const uintptr_t title_base = reinterpret_cast<uintptr_t>(g_probe_image);

    probe::Recorder::Options options;
    options.min_free_bytes = 0;
    options.first_slots = 64;  // so that the table has to grow, several times
    fs::path dir;
    {
        probe::Probe live;
        live.set_title(vmod::make_title(title_base, sizeof g_probe_image, "unit", true));
        CHECK(has(live.run("snaps"), "no recording is open"));
        CHECK(has(live.run("use 1"), "no recording is open"));
        CHECK(has(live.run("flag 1 2"), "works on a recording"));
        CHECK(has(live.run("snap"), "no folder for recordings"));
        live.set_record_root(root, options);

        // 1 closed, 2 open, 3 closed, 4-6 open with the cursor moving, 7 closed.
        // The counter changes every time, by no rule.
        const uint32_t open_in[] = {0, 1, 0, 1, 1, 1, 0};
        const int32_t cursor_in[] = {0, 0, 0, 1, 2, 3, 0};
        const uint32_t counter_in[] = {3, 4, 9, 11, 30, 31, 77};
        const int64_t money_in[] = {500, 500, 500, 450, 450, 450, 450};
        probe::Recorder::Result first, second;
        for (int k = 0; k < 7; ++k) {
            state->open = open_in[k];
            state->cursor = cursor_in[k];
            state->counter = counter_in[k];
            set_title_data(money_in[k], open_in[k]);
            std::string error;
            if (k == 0) {
                CHECK(live.snapshot("phone closed", first, error));
            } else if (k == 1) {
                CHECK(live.snapshot("phone open: \xC3\xBAvodn\xC3\xA1 obrazovka", second, error));
            } else {
                CHECK(has(live.run(open_in[k] ? "snap phone open" : "snap phone closed"), "saved "));
            }
            if (!error.empty()) std::printf("  (%s)\n", error.c_str());
        }
        dir = live.record_dir();
        CHECK(live.snapshots_taken() == 7);
        CHECK(fs::exists(dir / "pages.bin") && fs::exists(dir / "01.snap") && fs::exists(dir / "07.snap"));
        CHECK(fs::exists(dir / "01.txt") && !fs::exists(dir / "08.snap"));
        // Zeros are not stored, equal pages once, and what did not change is
        // not written again.
        CHECK(first.pages > 0 && first.zero > 0 && first.known > 0 && first.fresh > 0);
        CHECK(first.bytes_written == first.fresh * 4096);
        CHECK(second.fresh * 2 < first.fresh);
        CHECK(fs::file_size(dir / "pages.bin") < first.pages * 4096 * 2);
        if (auto notes = vmod::read_file(dir / "02.txt")) {
            CHECK(has(*notes, "phone open: \xC3\xBAvodn\xC3\xA1 obrazovka") && has(*notes, "build unit"));
        } else {
            CHECK(false);
        }
        // A second recorder cannot take the folder over.
        probe::Recorder other;
        std::string why;
        CHECK(!other.open(dir, options, why) && !why.empty());
    }

    // The memory goes on changing; the recording does not.
    state->open = 9;
    state->cursor = 99;
    wallet->cash = 1;
    set_title_data(1, 9);
    std::memset(pages + 4096, 0, 4096);

    char at[64];
    auto addr = [&](const void* p) {
        std::snprintf(at, sizeof at, "0x%llX", static_cast<unsigned long long>(reinterpret_cast<uintptr_t>(p)));
        return std::string(at);
    };
    auto found = [](const probe::Probe& p, const void* place) {
        return std::find(p.hits().begin(), p.hits().end(), reinterpret_cast<uintptr_t>(place)) != p.hits().end();
    };
    {
        probe::Probe p;
        std::string error;
        CHECK(!p.open_session(root / "nothing-here", error) && has(error, "not a recording"));
        error.clear();
        CHECK(p.open_session(dir, error));
        if (!error.empty()) std::printf("  (%s)\n", error.c_str());
        const std::string list = p.run("snaps");
        CHECK(has(list, "* 1  01") && has(list, "  7  07") && has(list, "phone open: \xC3\xBAvodn\xC3\xA1 obrazovka"));
        CHECK(has(p.run("info"), "snapshot 1 of 7") && has(p.run("info"), "build unit"));
        CHECK(has(p.run("wnd"), "no windows") && has(p.run("watch u32 t+0x300"), "running game"));
        CHECK(has(p.run("snap"), "running game"));
        // A recording has no process to load a mod into, whatever is switched on.
        p.set_writing(true);
        CHECK(has(p.run("loaded"), "only in the running game") && has(p.run("reload x.dll"), "only in the running game"));
        p.set_writing(false);
        CHECK(has(p.run("mods"), "vmod_unit"));

        // Each snapshot reads as the memory was then.
        CHECK(has(p.run("r u32 " + addr(&state->open)), "= 0 "));
        CHECK(has(p.run("r i64 t+0x200"), "= 500 "));
        CHECK(has(p.run("use 2"), "snapshot 2 (02)"));
        CHECK(has(p.run("r u32 " + addr(&state->open)), "= 1 "));
        CHECK(has(p.run("r u32 t+0x300"), "= 1 "));
        CHECK(has(p.run("use 6"), "snapshot 6"));
        CHECK(has(p.run("r i32 " + addr(&state->cursor)), "= 3 "));
        CHECK(has(p.run("r i64 t+0x200"), "= 450 "));
        CHECK(has(p.run("str " + addr(state->text)), "vmod-snap-marker-4412"));
        CHECK(has(p.run("rb " + addr(pages + 4096 + 8) + " 4"), "5A 5A 5A 5A"));
        CHECK(has(p.run("rb " + addr(pages + 3 * 4096) + " 4"), "00 00 00 00"));
        CHECK(has(p.run("r u32 0x10"), "cannot be read") && has(p.run("r u32 0x10"), "not in the snapshot"));
        CHECK(has(p.run("region " + addr(pages)), "region " + addr(pages)));
        CHECK(has(p.run("use 9"), "use N"));

        // The commands that look through all of memory, on the snapshot.
        CHECK(has(p.run("findstr vmod-snap-marker-4412"), addr(state->text)));
        CHECK(has(p.run("pat E8 6B 00 00 00"), "t+0x10"));
        CHECK(has(p.run("xref t+0x80"), "t+0x11"));
        std::string paths = p.run("chain " + addr(&wallet->cash));
        if (!has(paths, "[[t+0x100]+0x8]+0x30")) std::printf("%s\n", paths.c_str());
        CHECK(has(paths, "[[t+0x100]+0x8]+0x30"));

        // A value that is known, followed from one snapshot to another.
        CHECK(has(p.run("use 1"), "snapshot 1"));
        CHECK(has(p.run("scan i64 500"), "hit(s)"));
        CHECK(found(p, g_probe_image + 0x200));
        CHECK(has(p.run("use 4"), "snapshot 4"));
        CHECK(has(p.run("next 450"), "left"));
        CHECK(found(p, g_probe_image + 0x200));
        CHECK(has(p.run("r i64 h0"), "= 450 "));

        // The state: one value whenever the phone is closed, another whenever it is open.
        const std::string flags = p.run("flag 1,3,7 2,4,5,6 u32");
        if (!found(p, &state->open)) std::printf("%s\n", flags.c_str());
        CHECK(found(p, &state->open));
        CHECK(!found(p, &state->counter) && !found(p, &state->cursor) && !found(p, g_probe_image + 0x200));
        CHECK(has(flags, "of them in the title's own data") && !has(flags, " 0 of them in the title"));
        CHECK(!p.hits().empty() && p.hits()[0] == title_base + 0x300);
        CHECK(has(flags, "t+0x300") && has(flags, "0 (0x0) -> 1 (0x1)"));
        CHECK(has(p.run("flag 1,3,7 2,4,5,6 u8"), "place(s)") && found(p, &state->open));
        CHECK(has(p.run("flag 1,3 x"), "no snapshot x"));
        // What is being moved through: the cursor on its way 1, 2, 3.
        const std::string steps = p.run("seq 4,5,6 i32");
        if (!found(p, &state->cursor)) std::printf("%s\n", steps.c_str());
        CHECK(found(p, &state->cursor));
        CHECK(!found(p, &state->counter) && !found(p, &state->open));
        CHECK(has(p.run("seq 4,5"), "three snapshots or more"));
    }
    VirtualFree(pages, 0, MEM_RELEASE);

    // A picture of what the screen shows inside a window: one of our own.
    WNDCLASSW cls{};
    cls.lpfnWndProc = plain_window;
    cls.hInstance = GetModuleHandleW(nullptr);
    cls.lpszClassName = L"VmodUnitPicture";
    cls.hbrBackground = static_cast<HBRUSH>(GetStockObject(GRAY_BRUSH));
    RegisterClassW(&cls);
    HWND window = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, cls.lpszClassName, L"",
                                  WS_POPUP, 0, 0, 48, 32, nullptr, nullptr, cls.hInstance, nullptr);
    CHECK(window != nullptr);
    if (window) {
        ShowWindow(window, SW_SHOWNOACTIVATE);
        UpdateWindow(window);
        const fs::path picture = root / "picture.png";
        CHECK(vmod::save_window_picture(window, picture));
        auto bytes = vmod::read_file(picture);
        CHECK(bytes && bytes->size() > 60 && bytes->compare(1, 3, "PNG") == 0);
        CHECK(!vmod::save_window_picture(nullptr, root / "none.png"));
        DestroyWindow(window);
    }
}

}  // namespace

void unit_check(bool ok, const char* expr, int line) { check_at(ok, expr, line); }

int main() {
    SetConsoleOutputCP(CP_UTF8);
    test_json();
    test_util();
    test_scan();
    test_call();
    test_hooks();
    test_procs();
    test_catalog();
    test_store();
    test_shop();
    test_menu();
    test_keys();
    test_key_hold();
    test_game_phone();
    test_prompts();
    test_window_settled();
    test_probe();
    test_probe_loads();
    test_snapshots();
    test_world_all();
    test_estate_all();
    test_stream_all();
    test_transition_all();
    test_premises_all();
    test_reload_all();
    test_picture_all();
    test_brakes_all();
    test_assist_all();
    test_garage_all();
    test_preview_all();
    test_scan_all();
    test_purchase_all();
    test_package_all();
    std::error_code ec;
    fs::remove_all(fs::temp_directory_path() / ("vmod-unit-" + std::to_string(GetCurrentProcessId())), ec);
    std::printf("%d check(s), %d failed\n", g_checks, g_failed);
    return g_failed == 0 ? 0 : 1;
}
