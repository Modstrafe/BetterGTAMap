// A small JSON reader and writer: enough for catalogs, settings, build files
// and ownership records, with no outside library. Reading also accepts
// // and /* */ comments, so hand-edited files can carry notes.
#pragma once

#include <cstdint>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace vmod::json {

struct Value;
using Array = std::vector<Value>;
using Member = std::pair<std::string, Value>;
/// Members keep the order they were written in.
using Object = std::vector<Member>;

struct Value {
    enum class Type { Null, Bool, Int, Float, String, Array, Object };

    Type type = Type::Null;
    bool b = false;
    int64_t i = 0;
    double f = 0.0;
    std::string s;
    Array a;
    Object o;

    static Value null() { return {}; }
    static Value boolean(bool v);
    static Value integer(int64_t v);
    static Value number(double v);
    static Value string(std::string v);
    static Value array();
    static Value object();

    bool is_null() const { return type == Type::Null; }
    bool is_bool() const { return type == Type::Bool; }
    bool is_int() const { return type == Type::Int; }
    bool is_number() const { return type == Type::Int || type == Type::Float; }
    bool is_string() const { return type == Type::String; }
    bool is_array() const { return type == Type::Array; }
    bool is_object() const { return type == Type::Object; }

    /// A member of an object, or nullptr.
    const Value* find(std::string_view key) const;
    /// A member of an object, or a null value: lookups chain without checks.
    const Value& operator[](std::string_view key) const;

    bool as_bool(bool fallback = false) const;
    int64_t as_int(int64_t fallback = 0) const;
    double as_num(double fallback = 0.0) const;
    std::string as_str(std::string_view fallback = {}) const;

    /// Sets (or replaces) a member; turns a null value into an object.
    Value& set(std::string key, Value value);
    /// Appends to an array; turns a null value into an array.
    Value& push(Value value);
};

struct Parsed {
    Value value;
    /// Empty when the text parsed; else what is wrong and on which line.
    std::string error;
    bool ok() const { return error.empty(); }
};

Parsed parse(std::string_view text);
std::string dump(const Value& value, int indent = 2);

}  // namespace vmod::json
