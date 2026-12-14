// What a mod knows about one build of the title, read from a build file, and
// the small step machine that acts on it.
//
// A build file (builds/<16 hex>.json) holds three things:
//
//   "functions": {name: address}              code the mod may call
//   "values":    {name: {address, chain, type}}   data the mod may read or write
//   "procs":     {name: [step, ...]}          what the mod does with them
//
// plus "tick": where the mod gets to run on a thread of the title's own.
//
// The mod's C++ only asks for procs by name ("money.get", "vehicle.deliver").
// Everything about the title lives in the file, so a new finding, or a new
// build of the title, is a text edit and not a new DLL.
//
// A proc is a list of steps run in order, one or more per frame:
//
//   {"op":"set","var":"x","expr":E}            x = E
//   {"op":"add","var":"x","expr":E}            x += E as 64-bit integers
//   {"op":"fadd","var":"x","expr":E}           x += E as 32-bit floats
//   {"op":"neg","var":"x"}                     x = -x
//   {"op":"read","value":"name","into":"x"}    x = the value
//   {"op":"write","value":"name","from":E}     the value = E
//   {"op":"peek","at":E,"type":T,"into":"x"}   x = memory at address E
//   {"op":"poke","at":E,"type":T,"from":E}     memory at address E = E
//   {"op":"call","fn":"name","args":[E...],"into":"x","ret":"f32"}
//                                              a function of the Windows x64 convention
//   {"op":"native","fn":"name","args":[E...],"into":"x","results":"buf","count":3}
//                                              a script command handler
//   {"op":"poll","step":{...},"until":"nonzero","timeout_frames":600,"error":"..."}
//                                              the inner step once per frame until its
//                                              "into" variable is non-zero (or "zero")
//   {"op":"wait","frames":N}
//   {"op":"require","var":"x","is":"nonzero","error":"..."}   else the proc fails
//   {"op":"result","expr":E}                   the proc's answer (variable "result")
//   {"op":"log","text":"..."}
//
// An expression E is a JSON number (a whole number is an integer, any other a
// 32-bit float) or a string:
//
//   "$x"          variable x (raw 64 bits)
//   "f:$x"        the same, marked as a float so `call` passes it in an XMM register
//   "f32:1.5"     a 32-bit float         "f64:1.5"   a 64-bit float
//   "0x1F" "-20"  an integer
//   "joaat:name"  the 32-bit name hash RAGE uses
//   "&buf"        the address of a 256-byte scratch buffer named buf ("&buf+16" inside it)
//
// Types T: i8 u8 i16 u16 i32 u32 i64 u64 f32 f64 ptr.
#pragma once

#include <cstdint>
#include <map>
#include <memory>
#include <string>
#include <vector>

#include "vmod/json.h"
#include "vmod/title.h"

namespace vmod {

struct ValueBinding {
    /// Where the chain starts (the value itself when the chain is empty).
    uintptr_t address = 0;
    /// Cheat Engine order: p = *address; p = *(p + chain[k]) for all but the
    /// last; the value is at p + chain.back().
    std::vector<int64_t> chain;
    std::string type = "i32";
};

struct TickSpec {
    enum class Kind { None, Entry, Callsite, Thread } kind = Kind::None;
    uintptr_t address = 0;
    size_t steal = 0;
    int interval_ms = 50;
};

struct Bindings {
    std::string build;
    std::string label;
    std::map<std::string, uintptr_t> functions;
    std::map<std::string, ValueBinding> values;
    std::map<std::string, json::Value> procs;
    /// Why a proc cannot run, by proc name (absent: it can).
    std::map<std::string, std::string> unusable;
    TickSpec tick;
    /// Everything that did not resolve, for the log and the status page.
    std::vector<std::string> problems;

    /// Resolves a build file against the mapped title.
    static Bindings load(const Title& title, const json::Value& document);

    bool can_run(const std::string& proc) const;
    /// Why not (empty when it can).
    std::string why_not(const std::string& proc) const;
};

/// One run of a proc. Step it once per frame on the title's thread.
class ProcRun {
public:
    enum class State { Running, Done, Failed };

    ProcRun(const Bindings& bindings, std::string proc, std::map<std::string, uint64_t> inputs);

    State step();
    State state() const { return state_; }
    const std::string& error() const { return error_; }
    const std::string& name() const { return proc_; }

    /// A variable's raw 64 bits (0 when never set).
    uint64_t var(const std::string& name) const;
    bool has_var(const std::string& name) const;

private:
    struct Eval {
        bool ok = false;
        uint64_t bits = 0;
        bool is_float = false;
    };

    Eval eval(const json::Value& expr);
    /// Runs one step; false when the proc must wait for the next frame.
    bool run_step(const json::Value& step, bool& advance);
    bool run_simple(const json::Value& step);
    bool fail(std::string message);
    uint8_t* buffer(const std::string& name);

    const Bindings& bindings_;
    std::string proc_;
    const json::Value* steps_ = nullptr;
    size_t index_ = 0;
    State state_ = State::Running;
    std::string error_;
    std::map<std::string, uint64_t> vars_;
    std::map<std::string, std::unique_ptr<uint8_t[]>> buffers_;
    int64_t wait_left_ = -1;
    int64_t poll_frames_ = 0;
};

/// The address a value binding points at right now, or 0.
uintptr_t value_address(const ValueBinding& value);
bool read_typed(uintptr_t address, const std::string& type, uint64_t& out);
bool write_typed(uintptr_t address, const std::string& type, uint64_t bits);

}  // namespace vmod
