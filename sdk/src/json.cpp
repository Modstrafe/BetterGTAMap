#include "vmod/json.h"

#include <charconv>
#include <cmath>
#include <cstdio>
#include <cstdlib>

namespace vmod::json {

Value Value::boolean(bool v) {
    Value out;
    out.type = Type::Bool;
    out.b = v;
    return out;
}
Value Value::integer(int64_t v) {
    Value out;
    out.type = Type::Int;
    out.i = v;
    out.f = static_cast<double>(v);
    return out;
}
Value Value::number(double v) {
    Value out;
    out.type = Type::Float;
    out.f = v;
    out.i = static_cast<int64_t>(v);
    return out;
}
Value Value::string(std::string v) {
    Value out;
    out.type = Type::String;
    out.s = std::move(v);
    return out;
}
Value Value::array() {
    Value out;
    out.type = Type::Array;
    return out;
}
Value Value::object() {
    Value out;
    out.type = Type::Object;
    return out;
}

const Value* Value::find(std::string_view key) const {
    if (type != Type::Object) return nullptr;
    for (const Member& m : o) {
        if (m.first == key) return &m.second;
    }
    return nullptr;
}

const Value& Value::operator[](std::string_view key) const {
    static const Value none;
    const Value* found = find(key);
    return found ? *found : none;
}

bool Value::as_bool(bool fallback) const {
    if (type == Type::Bool) return b;
    if (type == Type::Int) return i != 0;
    return fallback;
}
int64_t Value::as_int(int64_t fallback) const {
    if (type == Type::Int) return i;
    if (type == Type::Float) return static_cast<int64_t>(f);
    return fallback;
}
double Value::as_num(double fallback) const {
    if (type == Type::Int) return static_cast<double>(i);
    if (type == Type::Float) return f;
    return fallback;
}
std::string Value::as_str(std::string_view fallback) const {
    if (type == Type::String) return s;
    return std::string(fallback);
}

Value& Value::set(std::string key, Value value) {
    if (type == Type::Null) type = Type::Object;
    for (Member& m : o) {
        if (m.first == key) {
            m.second = std::move(value);
            return m.second;
        }
    }
    o.emplace_back(std::move(key), std::move(value));
    return o.back().second;
}

Value& Value::push(Value value) {
    if (type == Type::Null) type = Type::Array;
    a.push_back(std::move(value));
    return a.back();
}

namespace {

constexpr int kMaxDepth = 64;

struct Parser {
    std::string_view t;
    size_t p = 0;
    std::string error;

    bool fail(const char* what) {
        if (error.empty()) {
            size_t line = 1;
            for (size_t k = 0; k < p && k < t.size(); ++k) {
                if (t[k] == '\n') ++line;
            }
            error = std::string(what) + " (line " + std::to_string(line) + ")";
        }
        return false;
    }

    void skip() {
        for (;;) {
            while (p < t.size() && (t[p] == ' ' || t[p] == '\t' || t[p] == '\r' || t[p] == '\n')) ++p;
            if (p + 1 < t.size() && t[p] == '/' && t[p + 1] == '/') {
                while (p < t.size() && t[p] != '\n') ++p;
                continue;
            }
            if (p + 1 < t.size() && t[p] == '/' && t[p + 1] == '*') {
                p += 2;
                while (p + 1 < t.size() && !(t[p] == '*' && t[p + 1] == '/')) ++p;
                p = p + 2 <= t.size() ? p + 2 : t.size();
                continue;
            }
            return;
        }
    }

    static void utf8(std::string& out, uint32_t cp) {
        if (cp < 0x80) {
            out += static_cast<char>(cp);
        } else if (cp < 0x800) {
            out += static_cast<char>(0xC0 | (cp >> 6));
            out += static_cast<char>(0x80 | (cp & 0x3F));
        } else if (cp < 0x10000) {
            out += static_cast<char>(0xE0 | (cp >> 12));
            out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
            out += static_cast<char>(0x80 | (cp & 0x3F));
        } else {
            out += static_cast<char>(0xF0 | (cp >> 18));
            out += static_cast<char>(0x80 | ((cp >> 12) & 0x3F));
            out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
            out += static_cast<char>(0x80 | (cp & 0x3F));
        }
    }

    bool hex4(uint32_t& out) {
        if (p + 4 > t.size()) return fail("short \\u escape");
        out = 0;
        for (int k = 0; k < 4; ++k) {
            char c = t[p++];
            out <<= 4;
            if (c >= '0' && c <= '9')
                out |= static_cast<uint32_t>(c - '0');
            else if (c >= 'a' && c <= 'f')
                out |= static_cast<uint32_t>(c - 'a' + 10);
            else if (c >= 'A' && c <= 'F')
                out |= static_cast<uint32_t>(c - 'A' + 10);
            else
                return fail("bad \\u escape");
        }
        return true;
    }

    bool string(std::string& out) {
        if (p >= t.size() || t[p] != '"') return fail("expected a string");
        ++p;
        for (;;) {
            if (p >= t.size()) return fail("unterminated string");
            char c = t[p++];
            if (c == '"') return true;
            if (c != '\\') {
                out += c;
                continue;
            }
            if (p >= t.size()) return fail("unterminated escape");
            char e = t[p++];
            switch (e) {
                case '"': out += '"'; break;
                case '\\': out += '\\'; break;
                case '/': out += '/'; break;
                case 'b': out += '\b'; break;
                case 'f': out += '\f'; break;
                case 'n': out += '\n'; break;
                case 'r': out += '\r'; break;
                case 't': out += '\t'; break;
                case 'u': {
                    uint32_t cp = 0;
                    if (!hex4(cp)) return false;
                    if (cp >= 0xD800 && cp <= 0xDBFF && p + 1 < t.size() && t[p] == '\\' && t[p + 1] == 'u') {
                        p += 2;
                        uint32_t low = 0;
                        if (!hex4(low)) return false;
                        if (low >= 0xDC00 && low <= 0xDFFF) {
                            cp = 0x10000 + ((cp - 0xD800) << 10) + (low - 0xDC00);
                        } else {
                            return fail("bad surrogate pair");
                        }
                    }
                    utf8(out, cp);
                    break;
                }
                default: return fail("unknown escape");
            }
        }
    }

    bool number(Value& out) {
        size_t start = p;
        bool integral = true;
        if (p < t.size() && t[p] == '-') ++p;
        while (p < t.size() && t[p] >= '0' && t[p] <= '9') ++p;
        if (p < t.size() && t[p] == '.') {
            integral = false;
            ++p;
            while (p < t.size() && t[p] >= '0' && t[p] <= '9') ++p;
        }
        if (p < t.size() && (t[p] == 'e' || t[p] == 'E')) {
            integral = false;
            ++p;
            if (p < t.size() && (t[p] == '+' || t[p] == '-')) ++p;
            while (p < t.size() && t[p] >= '0' && t[p] <= '9') ++p;
        }
        std::string text(t.substr(start, p - start));
        if (text.empty() || text == "-") return fail("expected a number");
        if (integral) {
            int64_t v = 0;
            auto res = std::from_chars(text.data(), text.data() + text.size(), v);
            if (res.ec == std::errc() && res.ptr == text.data() + text.size()) {
                out = Value::integer(v);
                return true;
            }
        }
        char* end = nullptr;
        double v = std::strtod(text.c_str(), &end);
        if (end != text.c_str() + text.size()) return fail("bad number");
        out = Value::number(v);
        return true;
    }

    bool literal(std::string_view word) {
        if (t.substr(p, word.size()) == word) {
            p += word.size();
            return true;
        }
        return false;
    }

    bool value(Value& out, int depth) {
        if (depth > kMaxDepth) return fail("nested too deep");
        skip();
        if (p >= t.size()) return fail("unexpected end");
        char c = t[p];
        if (c == '{') {
            ++p;
            out = Value::object();
            skip();
            if (p < t.size() && t[p] == '}') {
                ++p;
                return true;
            }
            for (;;) {
                skip();
                std::string key;
                if (!string(key)) return false;
                skip();
                if (p >= t.size() || t[p] != ':') return fail("expected ':'");
                ++p;
                Value member;
                if (!value(member, depth + 1)) return false;
                out.o.emplace_back(std::move(key), std::move(member));
                skip();
                if (p < t.size() && t[p] == ',') {
                    ++p;
                    skip();
                    // A trailing comma is forgiven: these files are edited by hand.
                    if (p < t.size() && t[p] == '}') {
                        ++p;
                        return true;
                    }
                    continue;
                }
                if (p < t.size() && t[p] == '}') {
                    ++p;
                    return true;
                }
                return fail("expected ',' or '}'");
            }
        }
        if (c == '[') {
            ++p;
            out = Value::array();
            skip();
            if (p < t.size() && t[p] == ']') {
                ++p;
                return true;
            }
            for (;;) {
                Value element;
                if (!value(element, depth + 1)) return false;
                out.a.push_back(std::move(element));
                skip();
                if (p < t.size() && t[p] == ',') {
                    ++p;
                    skip();
                    if (p < t.size() && t[p] == ']') {
                        ++p;
                        return true;
                    }
                    continue;
                }
                if (p < t.size() && t[p] == ']') {
                    ++p;
                    return true;
                }
                return fail("expected ',' or ']'");
            }
        }
        if (c == '"') {
            out = Value::string({});
            return string(out.s);
        }
        if (literal("true")) {
            out = Value::boolean(true);
            return true;
        }
        if (literal("false")) {
            out = Value::boolean(false);
            return true;
        }
        if (literal("null")) {
            out = Value::null();
            return true;
        }
        if (c == '-' || (c >= '0' && c <= '9')) return number(out);
        return fail("unexpected character");
    }
};

void escape(std::string& out, std::string_view s) {
    out += '"';
    for (char raw : s) {
        unsigned char c = static_cast<unsigned char>(raw);
        switch (c) {
            case '"': out += "\\\""; break;
            case '\\': out += "\\\\"; break;
            case '\n': out += "\\n"; break;
            case '\r': out += "\\r"; break;
            case '\t': out += "\\t"; break;
            default:
                if (c < 0x20) {
                    char buf[8];
                    std::snprintf(buf, sizeof buf, "\\u%04x", c);
                    out += buf;
                } else {
                    out += raw;
                }
        }
    }
    out += '"';
}

void write(std::string& out, const Value& v, int indent, int level) {
    auto newline = [&](int lv) {
        if (indent <= 0) return;
        out += '\n';
        out.append(static_cast<size_t>(indent) * static_cast<size_t>(lv), ' ');
    };
    switch (v.type) {
        case Value::Type::Null: out += "null"; break;
        case Value::Type::Bool: out += v.b ? "true" : "false"; break;
        case Value::Type::Int: out += std::to_string(v.i); break;
        case Value::Type::Float: {
            if (!std::isfinite(v.f)) {
                out += "null";
                break;
            }
            char buf[40];
            std::snprintf(buf, sizeof buf, "%.9g", v.f);
            out += buf;
            break;
        }
        case Value::Type::String: escape(out, v.s); break;
        case Value::Type::Array:
            if (v.a.empty()) {
                out += "[]";
                break;
            }
            out += '[';
            for (size_t k = 0; k < v.a.size(); ++k) {
                if (k) out += ',';
                newline(level + 1);
                write(out, v.a[k], indent, level + 1);
            }
            newline(level);
            out += ']';
            break;
        case Value::Type::Object:
            if (v.o.empty()) {
                out += "{}";
                break;
            }
            out += '{';
            for (size_t k = 0; k < v.o.size(); ++k) {
                if (k) out += ',';
                newline(level + 1);
                escape(out, v.o[k].first);
                out += indent > 0 ? ": " : ":";
                write(out, v.o[k].second, indent, level + 1);
            }
            newline(level);
            out += '}';
            break;
    }
}

}  // namespace

Parsed parse(std::string_view text) {
    Parsed out;
    Parser parser;
    parser.t = text;
    // A UTF-8 byte order mark, as Notepad and PowerShell 5 write it.
    if (text.size() >= 3 && static_cast<unsigned char>(text[0]) == 0xEF &&
        static_cast<unsigned char>(text[1]) == 0xBB && static_cast<unsigned char>(text[2]) == 0xBF) {
        parser.p = 3;
    }
    if (!parser.value(out.value, 0)) {
        out.error = parser.error;
        out.value = Value::null();
        return out;
    }
    parser.skip();
    if (parser.p != text.size()) {
        parser.fail("text after the value");
        out.error = parser.error;
        out.value = Value::null();
    }
    return out;
}

std::string dump(const Value& value, int indent) {
    std::string out;
    write(out, value, indent, 0);
    if (indent > 0) out += '\n';
    return out;
}

}  // namespace vmod::json
