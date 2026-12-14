#include "vmod/proc.h"

#include <bit>
#include <cstdio>
#include <cstdlib>
#include <cstring>

#include "vmod/call.h"
#include "vmod/log.h"
#include "vmod/util.h"

namespace vmod {

namespace {

constexpr size_t kBufferSize = 256;

size_t type_size(const std::string& type) {
    if (type == "i8" || type == "u8" || type == "bool") return 1;
    if (type == "i16" || type == "u16") return 2;
    if (type == "i32" || type == "u32" || type == "f32") return 4;
    if (type == "i64" || type == "u64" || type == "f64" || type == "ptr") return 8;
    return 0;
}

/// Narrows a returned register to the type the function really returns: a
/// `bool` only sets the low byte, an `int` only the low half.
uint64_t shape(uint64_t bits, const std::string& type) {
    if (type.empty() || type == "u64" || type == "i64" || type == "ptr" || type == "f64") return bits;
    if (type == "u8" || type == "bool") return bits & 0xFF;
    if (type == "i8") return static_cast<uint64_t>(static_cast<int64_t>(static_cast<int8_t>(bits)));
    if (type == "u16") return bits & 0xFFFF;
    if (type == "i16") return static_cast<uint64_t>(static_cast<int64_t>(static_cast<int16_t>(bits)));
    if (type == "u32" || type == "f32") return bits & 0xFFFF'FFFFull;
    if (type == "i32") return static_cast<uint64_t>(static_cast<int64_t>(static_cast<int32_t>(bits)));
    return bits;
}

const char* const kSimpleOps[] = {"set",  "add",  "fadd",   "neg",     "read",   "write", "peek",
                                  "poke", "call", "native", "require", "result", "log"};

bool known_op(const std::string& op) {
    if (op == "poll" || op == "wait") return true;
    for (const char* simple : kSimpleOps) {
        if (op == simple) return true;
    }
    return false;
}

/// What a step needs from the build file, and whether the step is well formed.
void check_step(const json::Value& step, const Bindings& b, std::string& why) {
    if (!why.empty()) return;
    if (!step.is_object()) {
        why = "a step is not an object";
        return;
    }
    std::string op = step["op"].as_str();
    if (!known_op(op)) {
        why = "unknown op \"" + op + "\"";
        return;
    }
    if (op == "call" || op == "native") {
        std::string fn = step["fn"].as_str();
        if (!b.functions.count(fn)) why = "needs function \"" + fn + "\"";
    } else if (op == "read" || op == "write") {
        std::string value = step["value"].as_str();
        if (!b.values.count(value)) why = "needs value \"" + value + "\"";
    } else if (op == "poll") {
        const json::Value& inner = step["step"];
        std::string inner_op = inner["op"].as_str();
        if (inner_op == "poll" || inner_op == "wait") {
            why = "\"poll\" cannot hold a \"" + inner_op + "\" step";
            return;
        }
        if (inner["into"].as_str().empty()) {
            why = "the step inside \"poll\" needs \"into\"";
            return;
        }
        check_step(inner, b, why);
    } else if (op == "peek" || op == "poke") {
        if (type_size(step["type"].as_str()) == 0) why = "\"" + op + "\" needs a known \"type\"";
    }
}

}  // namespace

uintptr_t value_address(const ValueBinding& value) {
    if (value.chain.empty()) return value.address;
    uintptr_t p = 0;
    if (!safe_read(value.address, p) || p == 0) return 0;
    for (size_t k = 0; k + 1 < value.chain.size(); ++k) {
        if (!safe_read(p + static_cast<uintptr_t>(value.chain[k]), p) || p == 0) return 0;
    }
    return p + static_cast<uintptr_t>(value.chain.back());
}

bool read_typed(uintptr_t address, const std::string& type, uint64_t& out) {
    size_t size = type_size(type);
    if (size == 0 || address == 0) return false;
    uint64_t raw = 0;
    if (!safe_read(address, &raw, size)) return false;
    out = shape(raw, type);
    return true;
}

bool write_typed(uintptr_t address, const std::string& type, uint64_t bits) {
    size_t size = type_size(type);
    if (size == 0 || address == 0) return false;
    return safe_write(address, &bits, size);
}

Bindings Bindings::load(const Title& title, const json::Value& doc) {
    Bindings b;
    b.build = doc["build"].as_str(title.build);
    b.label = doc["label"].as_str();

    for (const json::Member& m : doc["functions"].o) {
        Resolved r = resolve_address(title, m.second);
        if (r.ok()) {
            b.functions[m.first] = r.address;
        } else {
            b.problems.push_back("function \"" + m.first + "\": " + r.error);
        }
    }

    for (const json::Member& m : doc["values"].o) {
        Resolved r = resolve_address(title, m.second["address"]);
        if (!r.ok()) {
            b.problems.push_back("value \"" + m.first + "\": " + r.error);
            continue;
        }
        ValueBinding v;
        v.address = r.address;
        v.type = m.second["type"].as_str("i32");
        if (type_size(v.type) == 0) {
            b.problems.push_back("value \"" + m.first + "\": unknown type \"" + v.type + "\"");
            continue;
        }
        bool chain_ok = true;
        for (const json::Value& link : m.second["chain"].a) {
            std::optional<int64_t> offset = link.is_int() ? std::optional<int64_t>(link.i) : parse_int(link.as_str());
            if (!offset) {
                chain_ok = false;
                break;
            }
            v.chain.push_back(*offset);
        }
        if (!chain_ok) {
            b.problems.push_back("value \"" + m.first + "\": bad \"chain\"");
            continue;
        }
        b.values[m.first] = std::move(v);
    }

    const json::Value& tick = doc["tick"];
    if (tick.is_object()) {
        std::string kind = tick["kind"].as_str();
        if (kind == "thread") {
            b.tick.kind = TickSpec::Kind::Thread;
            b.tick.interval_ms = static_cast<int>(tick["interval_ms"].as_int(50));
            if (b.tick.interval_ms < 1) b.tick.interval_ms = 1;
        } else if (kind == "entry" || kind == "callsite") {
            Resolved r = resolve_address(title, tick["address"]);
            if (!r.ok()) {
                b.problems.push_back("tick: " + r.error);
            } else {
                b.tick.kind = kind == "entry" ? TickSpec::Kind::Entry : TickSpec::Kind::Callsite;
                b.tick.address = r.address;
                b.tick.steal = static_cast<size_t>(tick["steal"].as_int(0));
            }
        } else if (!kind.empty()) {
            b.problems.push_back("tick: unknown kind \"" + kind + "\"");
        }
    }
    if (!tick.is_object() || tick["kind"].as_str().empty()) {
        b.problems.push_back("tick: none in the build file");
    }

    for (const json::Member& m : doc["procs"].o) {
        if (!m.second.is_array()) {
            b.unusable[m.first] = "its steps are not a list";
            continue;
        }
        std::string why;
        for (const json::Value& step : m.second.a) check_step(step, b, why);
        b.procs[m.first] = m.second;
        if (!why.empty()) b.unusable[m.first] = why;
    }
    return b;
}

bool Bindings::can_run(const std::string& proc) const { return procs.count(proc) != 0 && unusable.count(proc) == 0; }

std::string Bindings::why_not(const std::string& proc) const {
    if (!procs.count(proc)) return "no proc \"" + proc + "\" in the build file";
    auto it = unusable.find(proc);
    return it == unusable.end() ? std::string() : it->second;
}

ProcRun::ProcRun(const Bindings& bindings, std::string proc, std::map<std::string, uint64_t> inputs)
    : bindings_(bindings), proc_(std::move(proc)), vars_(std::move(inputs)) {
    auto it = bindings_.procs.find(proc_);
    if (it == bindings_.procs.end() || !bindings_.can_run(proc_)) {
        fail(bindings_.why_not(proc_));
        return;
    }
    steps_ = &it->second;
}

bool ProcRun::fail(std::string message) {
    state_ = State::Failed;
    error_ = std::move(message);
    return false;
}

uint64_t ProcRun::var(const std::string& name) const {
    auto it = vars_.find(name);
    return it == vars_.end() ? 0 : it->second;
}

bool ProcRun::has_var(const std::string& name) const { return vars_.count(name) != 0; }

uint8_t* ProcRun::buffer(const std::string& name) {
    auto& slot = buffers_[name];
    if (!slot) {
        slot = std::make_unique<uint8_t[]>(kBufferSize);
        std::memset(slot.get(), 0, kBufferSize);
    }
    return slot.get();
}

ProcRun::Eval ProcRun::eval(const json::Value& expr) {
    Eval out;
    switch (expr.type) {
        case json::Value::Type::Int:
            out.ok = true;
            out.bits = static_cast<uint64_t>(expr.i);
            return out;
        case json::Value::Type::Float:
            out.ok = true;
            out.is_float = true;
            out.bits = std::bit_cast<uint32_t>(static_cast<float>(expr.f));
            return out;
        case json::Value::Type::Bool:
            out.ok = true;
            out.bits = expr.b ? 1 : 0;
            return out;
        case json::Value::Type::String: break;
        default:
            fail("an expression is neither a number nor a string");
            return out;
    }
    std::string_view s = expr.s;
    if (s.rfind("f:", 0) == 0) {
        out = eval(json::Value::string(std::string(s.substr(2))));
        out.is_float = true;
        return out;
    }
    if (!s.empty() && s[0] == '$') {
        std::string name(s.substr(1));
        auto it = vars_.find(name);
        if (it == vars_.end()) {
            fail("variable \"" + name + "\" is used before it is set");
            return out;
        }
        out.ok = true;
        out.bits = it->second;
        return out;
    }
    if (s.rfind("f32:", 0) == 0 || s.rfind("f64:", 0) == 0) {
        std::string text(s.substr(4));
        char* end = nullptr;
        double v = std::strtod(text.c_str(), &end);
        if (text.empty() || end != text.c_str() + text.size()) {
            fail("bad number in \"" + std::string(s) + "\"");
            return out;
        }
        out.ok = true;
        out.is_float = true;
        out.bits = s[1] == '3' ? static_cast<uint64_t>(std::bit_cast<uint32_t>(static_cast<float>(v)))
                               : std::bit_cast<uint64_t>(v);
        return out;
    }
    if (s.rfind("joaat:", 0) == 0) {
        out.ok = true;
        out.bits = joaat(s.substr(6));
        return out;
    }
    if (!s.empty() && s[0] == '&') {
        std::string_view rest = s.substr(1);
        size_t plus = rest.find('+');
        std::string name(rest.substr(0, plus));
        int64_t offset = 0;
        if (plus != std::string_view::npos) {
            auto parsed = parse_int(rest.substr(plus + 1));
            if (!parsed || *parsed < 0 || static_cast<size_t>(*parsed) >= kBufferSize) {
                fail("bad buffer offset in \"" + std::string(s) + "\"");
                return out;
            }
            offset = *parsed;
        }
        if (name.empty()) {
            fail("a buffer needs a name");
            return out;
        }
        out.ok = true;
        out.bits = reinterpret_cast<uint64_t>(buffer(name)) + static_cast<uint64_t>(offset);
        return out;
    }
    if (auto parsed = parse_int(s)) {
        out.ok = true;
        out.bits = static_cast<uint64_t>(*parsed);
        return out;
    }
    fail("cannot read the expression \"" + std::string(s) + "\"");
    return out;
}

bool ProcRun::run_simple(const json::Value& step) {
    const std::string op = step["op"].as_str();

    if (op == "set" || op == "add" || op == "fadd") {
        std::string name = step["var"].as_str();
        if (name.empty()) return fail("\"" + op + "\" needs \"var\"");
        Eval e = eval(step["expr"]);
        if (!e.ok) return false;
        if (op == "set") {
            vars_[name] = e.bits;
        } else if (op == "add") {
            vars_[name] = static_cast<uint64_t>(static_cast<int64_t>(vars_[name]) + static_cast<int64_t>(e.bits));
        } else {
            float a = std::bit_cast<float>(static_cast<uint32_t>(vars_[name]));
            float b = std::bit_cast<float>(static_cast<uint32_t>(e.bits));
            vars_[name] = std::bit_cast<uint32_t>(a + b);
        }
        return true;
    }
    if (op == "neg") {
        std::string name = step["var"].as_str();
        if (name.empty()) return fail("\"neg\" needs \"var\"");
        vars_[name] = static_cast<uint64_t>(-static_cast<int64_t>(vars_[name]));
        return true;
    }
    if (op == "read" || op == "write") {
        std::string name = step["value"].as_str();
        auto it = bindings_.values.find(name);
        if (it == bindings_.values.end()) return fail("no value \"" + name + "\"");
        uintptr_t address = value_address(it->second);
        if (address == 0) return fail("value \"" + name + "\" is not reachable right now");
        if (op == "read") {
            uint64_t bits = 0;
            if (!read_typed(address, it->second.type, bits)) return fail("value \"" + name + "\" cannot be read");
            vars_[step["into"].as_str("result")] = bits;
        } else {
            Eval e = eval(step["from"]);
            if (!e.ok) return false;
            if (!write_typed(address, it->second.type, e.bits)) {
                return fail("value \"" + name + "\" cannot be written");
            }
        }
        return true;
    }
    if (op == "peek" || op == "poke") {
        Eval at = eval(step["at"]);
        if (!at.ok) return false;
        std::string type = step["type"].as_str();
        if (op == "peek") {
            uint64_t bits = 0;
            if (!read_typed(static_cast<uintptr_t>(at.bits), type, bits)) return fail("\"peek\" cannot read there");
            vars_[step["into"].as_str("result")] = bits;
        } else {
            Eval e = eval(step["from"]);
            if (!e.ok) return false;
            if (!write_typed(static_cast<uintptr_t>(at.bits), type, e.bits)) {
                return fail("\"poke\" cannot write there");
            }
        }
        return true;
    }
    if (op == "call" || op == "native") {
        std::string name = step["fn"].as_str();
        auto it = bindings_.functions.find(name);
        if (it == bindings_.functions.end()) return fail("no function \"" + name + "\"");
        uint64_t args[32] = {};
        size_t count = 0;
        unsigned mask = 0;
        const size_t limit = op == "call" ? kMaxCallArgs : 32;
        for (const json::Value& arg : step["args"].a) {
            if (count >= limit) return fail("too many arguments for \"" + name + "\"");
            Eval e = eval(arg);
            if (!e.ok) return false;
            if (e.is_float && count < 4) mask |= 1u << count;
            args[count++] = e.bits;
        }
        std::string ret = step["ret"].as_str();
        uint32_t fault = 0;
        uint64_t result = 0;
        if (op == "call") {
            bool float_return = ret == "f32" || ret == "f64";
            if (!call_win64_guarded(it->second, args, count, mask, float_return, &result, &fault)) {
                char buf[96];
                std::snprintf(buf, sizeof buf, "fault 0x%08X inside \"%s\"", fault, name.c_str());
                return fail(buf);
            }
        } else {
            uint64_t results[8] = {};
            size_t want = static_cast<size_t>(step["count"].as_int(1));
            if (want < 1) want = 1;
            if (want > 8) want = 8;
            if (!call_native_guarded(it->second, args, count, results, want, &fault)) {
                char buf[96];
                std::snprintf(buf, sizeof buf, "fault 0x%08X inside \"%s\"", fault, name.c_str());
                return fail(buf);
            }
            result = results[0];
            std::string into_buffer = step["results"].as_str();
            if (!into_buffer.empty()) std::memcpy(buffer(into_buffer), results, want * sizeof(uint64_t));
        }
        std::string into = step["into"].as_str();
        if (!into.empty()) vars_[into] = shape(result, ret);
        return true;
    }
    if (op == "require") {
        std::string name = step["var"].as_str();
        bool want_zero = step["is"].as_str("nonzero") == "zero";
        bool is_zero = var(name) == 0;
        if (is_zero != want_zero) return fail(step["error"].as_str("\"" + name + "\" is not what the proc requires"));
        return true;
    }
    if (op == "result") {
        Eval e = eval(step["expr"]);
        if (!e.ok) return false;
        vars_["result"] = e.bits;
        return true;
    }
    if (op == "log") {
        std::string name = step["var"].as_str();
        if (name.empty()) {
            VLOG("proc %s: %s", proc_.c_str(), step["text"].as_str().c_str());
        } else {
            VLOG("proc %s: %s %s = 0x%llX", proc_.c_str(), step["text"].as_str().c_str(), name.c_str(),
                 static_cast<unsigned long long>(var(name)));
        }
        return true;
    }
    return fail("unknown op \"" + op + "\"");
}

bool ProcRun::run_step(const json::Value& step, bool& advance) {
    const std::string op = step["op"].as_str();
    advance = true;
    if (op == "wait") {
        if (wait_left_ < 0) wait_left_ = step["frames"].as_int(1);
        if (wait_left_ <= 0) return true;
        --wait_left_;
        advance = false;
        return false;
    }
    if (op == "poll") {
        const json::Value& inner = step["step"];
        if (!run_simple(inner)) return true;  // failed: state_ says so
        bool want_zero = step["until"].as_str("nonzero") == "zero";
        bool is_zero = var(inner["into"].as_str()) == 0;
        if (is_zero == want_zero) return true;
        if (++poll_frames_ > step["timeout_frames"].as_int(600)) {
            fail(step["error"].as_str("the proc waited too long"));
            return true;
        }
        advance = false;
        return false;
    }
    run_simple(step);
    return true;
}

ProcRun::State ProcRun::step() {
    if (state_ != State::Running) return state_;
    if (!steps_) {
        fail("the proc has no steps");
        return state_;
    }
    // Steps run until one has to wait for the next frame. The bound stops a
    // proc that never waits from holding the title's thread.
    for (int budget = 0; budget < 4096; ++budget) {
        if (index_ >= steps_->a.size()) {
            state_ = State::Done;
            return state_;
        }
        bool advance = true;
        bool keep_going = run_step(steps_->a[index_], advance);
        if (state_ == State::Failed) return state_;
        if (advance) {
            ++index_;
            wait_left_ = -1;
            poll_frames_ = 0;
        }
        if (!keep_going) return state_;
    }
    fail("the proc ran too many steps in one frame");
    return state_;
}

}  // namespace vmod
