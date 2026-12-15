#include "package.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <set>

#include "vmod/json.h"
#include "vmod/util.h"

namespace shop::package {

using vmod::json::Value;
namespace fs = std::filesystem;

namespace {

// ---- ZIP, stored entries only -----------------------------------------------------

constexpr uint32_t kLocalSig = 0x04034b50;
constexpr uint32_t kCentralSig = 0x02014b50;
constexpr uint32_t kEndSig = 0x06054b50;
constexpr size_t kLocalSize = 30;
constexpr size_t kCentralSize = 46;
constexpr size_t kEndSize = 22;

uint16_t u16(std::string_view b, size_t at) {
    return static_cast<uint16_t>(static_cast<unsigned char>(b[at]) | (static_cast<unsigned char>(b[at + 1]) << 8));
}
uint32_t u32(std::string_view b, size_t at) {
    return static_cast<uint32_t>(u16(b, at)) | (static_cast<uint32_t>(u16(b, at + 2)) << 16);
}
void put16(std::string& out, uint32_t v) {
    out += static_cast<char>(v & 0xFF);
    out += static_cast<char>((v >> 8) & 0xFF);
}
void put32(std::string& out, uint32_t v) {
    put16(out, v & 0xFFFF);
    put16(out, v >> 16);
}

bool id_ok(const std::string& id, size_t max) {
    if (id.empty() || id.size() > max) return false;
    bool other_than_dots = false;
    for (char ch : id) {
        const bool ok = (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') || ch == '.' ||
                        ch == '_' || ch == '-';
        if (!ok) return false;
        if (ch != '.') other_than_dots = true;
    }
    return other_than_dots;
}

bool hex64(const std::string& text) {
    if (text.size() != 64) return false;
    for (char ch : text) {
        if (!((ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f'))) return false;
    }
    return true;
}

std::vector<std::string> strings_of(const Value& list) {
    std::vector<std::string> out;
    for (const Value& v : list.a) {
        if (v.is_string() && !v.s.empty()) out.push_back(v.s);
    }
    return out;
}

Value strings_value(const std::vector<std::string>& list) {
    Value out = Value::array();
    for (const std::string& s : list) out.push(Value::string(s));
    return out;
}

bool finite_within(const Value& number, double limit) {
    if (!number.is_number()) return false;
    const double v = number.as_num();
    return std::isfinite(v) && std::fabs(v) <= limit;
}

bool vec3_ok(const Value& value, double limit) {
    if (!value.is_array() || value.a.size() != 3) return false;
    for (const Value& part : value.a) {
        if (!finite_within(part, limit)) return false;
    }
    return true;
}

/// What a property of a package must be before the catalog is asked to take
/// it: the catalog's own reader forgives more than a stranger's file should get.
std::string property_problem(const Value& p) {
    if (!p.is_object()) return "a property is not a JSON object";
    const std::string id = p["id"].as_str();
    if (!id_ok(id, 96)) return "a property's \"id\" is empty, too long or holds other than letters, digits, '.', '_', '-'";
    const std::string name = p["name"].as_str();
    if (name.empty() || name.size() > 95) return id + ": \"name\" is empty or longer than 95 bytes";
    if (p["place"].as_str().size() > 95) return id + ": \"place\" is longer than 95 bytes";
    if (!p["price"].is_null() && !finite_within(p["price"], 1e12)) return id + ": \"price\" is not a usable number";
    if (!p["position"].is_null() && !vec3_ok(p["position"], 100000.0)) return id + ": \"position\" is not [x, y, z] in the world";
    if (!p["heading"].is_null() && !finite_within(p["heading"], 100000.0)) return id + ": \"heading\" is not a usable number";
    if (!p["props"].is_null() && !p["props"].is_array()) return id + ": \"props\" is not a list";
    if (p["props"].a.size() > kMaxProps) return id + ": more than " + std::to_string(kMaxProps) + " props";
    for (const Value& prop : p["props"].a) {
        const std::string model = prop["model"].as_str();
        if (model.empty() || model.size() > 64) return id + ": a prop's \"model\" is empty or longer than 64 bytes";
        for (char ch : model) {
            const bool ok = (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') || ch == '_';
            if (!ok) return id + ": the model name \"" + model + "\" holds other than letters, digits and '_'";
        }
        if (!prop["offset"].is_null() && !vec3_ok(prop["offset"], 10000.0)) return id + ": the \"offset\" of " + model + " is not [x, y, z]";
        if (!prop["heading"].is_null() && !finite_within(prop["heading"], 100000.0)) return id + ": the \"heading\" of " + model + " is not a usable number";
    }
    return {};
}

bool is_png(std::string_view data) {
    static const unsigned char kSig[8] = {0x89, 'P', 'N', 'G', 0x0D, 0x0A, 0x1A, 0x0A};
    return data.size() > 8 && std::memcmp(data.data(), kSig, 8) == 0;
}

/// Writes the picture into the cache unless the same bytes are there.
bool unpack_picture(const fs::path& file, const std::string& data) {
    const auto there = vmod::read_file(file);
    if (there && *there == data) return true;
    return vmod::write_file_atomic(file, data);
}

struct Candidate {
    Result result;
    Package package;
    bool opened = false;
    bool settled = false;  // active or refused
};

void refuse(Candidate& c, std::string reason) {
    c.result.state = State::Refused;
    c.result.reason = std::move(reason);
    c.settled = true;
}

/// Adds the package's content to the catalog, or says why not. The catalog
/// is changed only when everything was taken.
bool activate(Catalog& catalog, Candidate& c, const Options& options) {
    const Package& pkg = c.package;
    const caps::Table& table = options.capabilities ? *options.capabilities : caps::built_in();
    std::vector<std::string> notes;

    // What is in it, by its place in the package.
    struct Section {
        const char* path;
        const char* capability;
        const char* what;
    };
    static const Section kSections[] = {
        {"doors/definitions.json", "door.access", "door plan(s)"},
        {"vehicles/presets.json", "vehicle.customize", "vehicle preset(s)"},
        {"commerce/tuning.json", "tuning.listing", "tuning package(s)"},
    };
    for (const Section& section : kSections) {
        const Entry* entry = pkg.find(section.path);
        if (!entry) continue;
        // None of these does anything in the game in this version: said, not hidden.
        std::string why = table.why_not(section.capability);
        if (why.empty()) why = std::string(section.capability) + " is not implemented in this version of the mod";
        notes.push_back(std::string(section.path) + ": the " + section.what + " in it are not applied: " + why);
    }
    for (const Entry& entry : pkg.entries) {
        const bool known = entry.path == "commerce/properties.json" || entry.path.rfind("photography/", 0) == 0 ||
                           std::any_of(std::begin(kSections), std::end(kSections),
                                       [&](const Section& s) { return entry.path == s.path; });
        if (!known) notes.push_back(entry.path + ": not known to this version of the mod; left alone");
    }

    Catalog trial = catalog;
    std::vector<std::string> added;
    if (const Entry* entry = pkg.find("commerce/properties.json")) {
        const vmod::json::Parsed parsed = vmod::json::parse(entry->data);
        if (!parsed.ok()) return refuse(c, "commerce/properties.json is not JSON: " + parsed.error), false;
        const Value& list = parsed.value["properties"];
        if (!list.is_array()) return refuse(c, "commerce/properties.json has no \"properties\" list"), false;
        if (list.a.size() > kMaxProperties) {
            return refuse(c, "more than " + std::to_string(kMaxProperties) + " properties in one package"), false;
        }
        const bool props_usable = table.usable("world.props");
        const fs::path cache = options.cache / fs::path(vmod::widen(pkg.manifest.id));
        for (const Value& original : list.a) {
            const std::string problem = property_problem(original);
            if (!problem.empty()) return refuse(c, problem), false;
            Value property = original;
            const std::string id = property["id"].as_str();
            const std::string picture = property["picture"].as_str();
            if (!picture.empty()) {
                const Entry* image = pkg.find(picture);
                if (picture.rfind("photography/", 0) != 0 || !image) {
                    return refuse(c, id + ": its picture \"" + picture + "\" is not a photography/ entry of the package"), false;
                }
                if (!is_png(image->data)) return refuse(c, id + ": " + picture + " is not a PNG picture"), false;
                std::string flat = picture.substr(std::strlen("photography/"));
                std::replace(flat.begin(), flat.end(), '/', '_');
                if (options.cache.empty() || !unpack_picture(cache / fs::path(vmod::widen(flat)), image->data)) {
                    notes.push_back(id + ": its picture could not be unpacked; the listing shows the app's default");
                    property.set("picture", Value::string(""));
                } else {
                    property.set("picture", Value::string(flat));
                }
            }
            if (!props_usable && !property["props"].a.empty()) {
                notes.push_back(id + ": its " + std::to_string(property["props"].a.size()) +
                                " object(s) are not placed: " + table.why_not("world.props"));
                property.set("props", Value::array());
            }
            std::string error;
            // "Beside" this file is where the catalog looks for the picture.
            if (!trial.add_premises_file(vmod::json::dump(property), cache / L"property.json", &error)) {
                return refuse(c, id + ": " + error), false;
            }
            added.push_back(id);
        }
    }
    catalog = std::move(trial);
    c.result.state = State::Active;
    c.result.properties = std::move(added);
    c.result.notes.insert(c.result.notes.end(), notes.begin(), notes.end());
    c.settled = true;
    return true;
}

}  // namespace

bool safe_path(std::string_view path) {
    if (path.empty() || path.size() > 200 || path.front() == '/' || path.back() == '/') return false;
    size_t start = 0;
    while (start <= path.size()) {
        size_t end = path.find('/', start);
        if (end == std::string_view::npos) end = path.size();
        const std::string_view part = path.substr(start, end - start);
        if (part.empty()) return false;
        bool other_than_dots = false;
        for (char ch : part) {
            const bool ok = (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') ||
                            ch == '.' || ch == '_' || ch == '-';
            if (!ok) return false;
            if (ch != '.') other_than_dots = true;
        }
        if (!other_than_dots || part.back() == '.') return false;  // ".", "..", and names Windows would trim
        start = end + 1;
    }
    return true;
}

bool read_zip(std::string_view bytes, std::vector<Entry>* out, std::string* error) {
    auto fail = [&](std::string why) {
        if (error) *error = std::move(why);
        return false;
    };
    if (bytes.size() > kMaxFile) return fail("larger than " + std::to_string(kMaxFile >> 20) + " MiB");
    if (bytes.size() < kEndSize) return fail("not a ZIP archive (too short)");
    // The end record is the last thing in the file; a comment after it is not written by us.
    size_t end = std::string_view::npos;
    const size_t lowest = bytes.size() > kEndSize + 0xFFFF ? bytes.size() - kEndSize - 0xFFFF : 0;
    for (size_t at = bytes.size() - kEndSize;; --at) {
        if (u32(bytes, at) == kEndSig && at + kEndSize + u16(bytes, at + 20) == bytes.size()) {
            end = at;
            break;
        }
        if (at == lowest) break;
    }
    if (end == std::string_view::npos) return fail("not a ZIP archive (no end record)");
    if (u16(bytes, end + 4) != 0 || u16(bytes, end + 6) != 0) return fail("a ZIP archive in several parts");
    const size_t count = u16(bytes, end + 10);
    const size_t dir_size = u32(bytes, end + 12);
    const size_t dir_at = u32(bytes, end + 16);
    if (count != u16(bytes, end + 8)) return fail("a ZIP archive in several parts");
    if (count == 0xFFFF || dir_at == 0xFFFFFFFFu) return fail("a ZIP64 archive");
    if (count > kMaxEntries) return fail("more than " + std::to_string(kMaxEntries) + " entries");
    if (dir_at > end || dir_size > end - dir_at) return fail("the ZIP directory lies outside the file");

    std::vector<Entry> entries;
    std::set<std::string> seen;
    size_t at = dir_at;
    for (size_t n = 0; n < count; ++n) {
        if (at + kCentralSize > dir_at + dir_size || u32(bytes, at) != kCentralSig) return fail("the ZIP directory is damaged");
        const uint16_t flags = u16(bytes, at + 8);
        const uint16_t method = u16(bytes, at + 10);
        const uint32_t crc = u32(bytes, at + 16);
        const uint32_t packed = u32(bytes, at + 20);
        const uint32_t size = u32(bytes, at + 24);
        const size_t name_len = u16(bytes, at + 28);
        const size_t extra_len = u16(bytes, at + 30);
        const size_t comment_len = u16(bytes, at + 32);
        const size_t local_at = u32(bytes, at + 42);
        if (at + kCentralSize + name_len + extra_len + comment_len > dir_at + dir_size) return fail("the ZIP directory is damaged");
        Entry entry;
        entry.path = std::string(bytes.substr(at + kCentralSize, name_len));
        at += kCentralSize + name_len + extra_len + comment_len;
        if (!safe_path(entry.path)) return fail("an entry with an unsafe path");
        // Windows does not tell "A.json" from "a.json".
        if (!seen.insert(vmod::lower(entry.path)).second) return fail("\"" + entry.path + "\" is there twice");
        if (flags & 0x0001) return fail("\"" + entry.path + "\" is encrypted");
        if (flags & 0x0008) return fail("\"" + entry.path + "\" has no sizes in its header");
        if (method != 0) return fail("\"" + entry.path + "\" is compressed; a package stores its entries as they are");
        if (packed != size) return fail("\"" + entry.path + "\" has two different sizes");
        if (size > kMaxEntry) return fail("\"" + entry.path + "\" is larger than " + std::to_string(kMaxEntry >> 20) + " MiB");
        if (local_at > dir_at || dir_at - local_at < kLocalSize || u32(bytes, local_at) != kLocalSig) {
            return fail("\"" + entry.path + "\" has no header where the directory says");
        }
        const size_t data_at = local_at + kLocalSize + u16(bytes, local_at + 26) + u16(bytes, local_at + 28);
        if (data_at > dir_at || size > dir_at - data_at) return fail("\"" + entry.path + "\" reaches outside the file");
        entry.data = std::string(bytes.substr(data_at, size));
        if (vmod::crc32(entry.data) != crc) return fail("\"" + entry.path + "\" is damaged (checksum)");
        entries.push_back(std::move(entry));
    }
    if (out) *out = std::move(entries);
    return true;
}

std::string write_zip(const std::vector<Entry>& entries) {
    std::string out;
    std::string directory;
    for (const Entry& entry : entries) {
        const uint32_t crc = vmod::crc32(entry.data);
        const uint32_t size = static_cast<uint32_t>(entry.data.size());
        const uint32_t local_at = static_cast<uint32_t>(out.size());
        // A fixed date (1 January 2026): the same content gives the same bytes.
        const uint32_t dos_time = 0, dos_date = ((2026 - 1980) << 9) | (1 << 5) | 1;
        put32(out, kLocalSig);
        put16(out, 20);  // version needed
        put16(out, 0);   // flags
        put16(out, 0);   // stored
        put16(out, dos_time);
        put16(out, dos_date);
        put32(out, crc);
        put32(out, size);
        put32(out, size);
        put16(out, static_cast<uint32_t>(entry.path.size()));
        put16(out, 0);
        out += entry.path;
        out += entry.data;

        put32(directory, kCentralSig);
        put16(directory, 20);  // made by
        put16(directory, 20);  // version needed
        put16(directory, 0);
        put16(directory, 0);
        put16(directory, dos_time);
        put16(directory, dos_date);
        put32(directory, crc);
        put32(directory, size);
        put32(directory, size);
        put16(directory, static_cast<uint32_t>(entry.path.size()));
        put16(directory, 0);  // extra
        put16(directory, 0);  // comment
        put16(directory, 0);  // disk
        put16(directory, 0);  // internal attributes
        put32(directory, 0);  // external attributes
        put32(directory, local_at);
        directory += entry.path;
    }
    const uint32_t dir_at = static_cast<uint32_t>(out.size());
    out += directory;
    put32(out, kEndSig);
    put16(out, 0);
    put16(out, 0);
    put16(out, static_cast<uint32_t>(entries.size()));
    put16(out, static_cast<uint32_t>(entries.size()));
    put32(out, static_cast<uint32_t>(directory.size()));
    put32(out, dir_at);
    put16(out, 0);
    return out;
}

bool is_package_name(const fs::path& path) {
    const std::string extension = vmod::lower(vmod::narrow(path.extension().wstring()));
    return extension == ".mmgta" || extension == ".vodka";
}

bool parse_manifest(std::string_view text, Manifest* out, std::string* error) {
    auto fail = [&](std::string why) {
        if (error) *error = "manifest.json: " + std::move(why);
        return false;
    };
    const vmod::json::Parsed parsed = vmod::json::parse(text);
    if (!parsed.ok()) return fail("not JSON: " + parsed.error);
    const Value& doc = parsed.value;
    if (!doc.is_object()) return fail("not a JSON object");
    Manifest m;
    m.schema = static_cast<int>(doc["schema"].as_int(0));
    if (m.schema != kSchema) {
        return fail("\"schema\" is " + std::to_string(m.schema) + "; this version of the mod reads " + std::to_string(kSchema));
    }
    m.id = doc["id"].as_str();
    if (!id_ok(m.id, 96)) return fail("\"id\" is empty, too long or holds other than letters, digits, '.', '_', '-'");
    m.name = doc["name"].as_str(m.id);
    m.version = doc["version"].as_str();
    if (m.version.empty() || m.version.size() > 32) return fail("no \"version\"");
    // Only a part of a package. Taken as a whole one it would silently lose
    // everything its base holds.
    if (const Value& base = doc["base"]; !base.is_null()) {
        return fail("only a change to " + (base["id"].as_str().empty() ? std::string("another package") : base["id"].as_str()) +
                    (base["version"].as_str().empty() ? std::string() : " " + base["version"].as_str()) +
                    ", not a whole package: install it with MapMaster Studio, which puts it into the package it changes");
    }
    m.creator = doc["creator"].as_str();
    if (m.creator.empty() || m.creator.size() > 100) return fail("\"creator\" is empty or longer than 100 bytes");
    if (m.name.size() > 100) return fail("\"name\" is longer than 100 bytes");
    m.description = doc["description"].as_str();
    m.runtime = doc["runtime"].as_str();
    m.game_builds = strings_of(doc["game_builds"]);
    m.requires_caps = strings_of(doc["requires"]);
    m.optional_caps = strings_of(doc["optional"]);
    m.conflicts = strings_of(doc["conflicts"]);
    for (const Value& entry : doc["dependencies"].a) {
        Dependency d;
        d.id = entry["id"].as_str();
        d.version = entry["version"].as_str();
        if (!id_ok(d.id, 96)) return fail("a dependency without a usable \"id\"");
        m.dependencies.push_back(std::move(d));
    }
    if (!doc["files"].is_array()) return fail("no \"files\" list");
    for (const Value& entry : doc["files"].a) {
        FileRef f;
        f.path = entry["path"].as_str();
        f.sha256 = entry["sha256"].as_str();
        const int64_t size = entry["size"].as_int(-1);
        if (!safe_path(f.path) || f.path == "manifest.json") return fail("\"files\" names an unsafe path");
        if (size < 0 || !hex64(f.sha256)) return fail("\"" + f.path + "\" has no size or no SHA-256");
        f.size = static_cast<uint64_t>(size);
        m.files.push_back(std::move(f));
    }
    if (out) *out = std::move(m);
    return true;
}

std::string manifest_text(const Manifest& m) {
    Value doc = Value::object();
    doc.set("schema", Value::integer(m.schema));
    doc.set("id", Value::string(m.id));
    doc.set("name", Value::string(m.name));
    doc.set("version", Value::string(m.version));
    doc.set("creator", Value::string(m.creator));
    doc.set("description", Value::string(m.description));
    doc.set("runtime", Value::string(m.runtime));
    doc.set("game_builds", strings_value(m.game_builds));
    doc.set("requires", strings_value(m.requires_caps));
    doc.set("optional", strings_value(m.optional_caps));
    Value deps = Value::array();
    for (const Dependency& d : m.dependencies) {
        Value entry = Value::object();
        entry.set("id", Value::string(d.id));
        entry.set("version", Value::string(d.version));
        deps.push(std::move(entry));
    }
    doc.set("dependencies", std::move(deps));
    doc.set("conflicts", strings_value(m.conflicts));
    Value files = Value::array();
    for (const FileRef& f : m.files) {
        Value entry = Value::object();
        entry.set("path", Value::string(f.path));
        entry.set("size", Value::integer(static_cast<int64_t>(f.size)));
        entry.set("sha256", Value::string(f.sha256));
        files.push(std::move(entry));
    }
    doc.set("files", std::move(files));
    return vmod::json::dump(doc);
}

int compare_versions(std::string_view a, std::string_view b) {
    auto part = [](std::string_view& text) {
        int64_t value = 0;
        size_t n = 0;
        while (n < text.size() && text[n] >= '0' && text[n] <= '9' && n < 9) value = value * 10 + (text[n++] - '0');
        const size_t dot = text.find('.');
        text = dot == std::string_view::npos ? std::string_view() : text.substr(dot + 1);
        return value;
    };
    for (int k = 0; k < 4; ++k) {
        const int64_t x = part(a), y = part(b);
        if (x != y) return x < y ? -1 : 1;
    }
    return 0;
}

const Entry* Package::find(std::string_view path) const {
    for (const Entry& entry : entries) {
        if (entry.path == path) return &entry;
    }
    return nullptr;
}

bool open(std::string_view bytes, Package* out, std::string* error) {
    auto fail = [&](std::string why) {
        if (error) *error = std::move(why);
        return false;
    };
    std::vector<Entry> entries;
    if (!read_zip(bytes, &entries, error)) return false;
    Package pkg;
    bool have_manifest = false;
    for (Entry& entry : entries) {
        if (entry.path == "manifest.json") {
            if (!parse_manifest(entry.data, &pkg.manifest, error)) return false;
            have_manifest = true;
        } else {
            pkg.entries.push_back(std::move(entry));
        }
    }
    if (!have_manifest) return fail("no manifest.json: not a package of schema 2");
    // Every entry is listed, and every listed entry is there and is the one that was packed.
    if (pkg.manifest.files.size() != pkg.entries.size()) return fail("the manifest lists other entries than the package holds");
    for (const FileRef& ref : pkg.manifest.files) {
        const Entry* entry = pkg.find(ref.path);
        if (!entry) return fail("\"" + ref.path + "\" is listed in the manifest and missing");
        if (entry->data.size() != ref.size) return fail("\"" + ref.path + "\" has another size than the manifest says");
        const std::string hash = vmod::sha256_hex(entry->data);
        if (hash.empty()) return fail("this PC could not compute a SHA-256");
        if (hash != ref.sha256) return fail("\"" + ref.path + "\" was changed after the package was made (SHA-256)");
    }
    if (out) *out = std::move(pkg);
    return true;
}

std::string build(Manifest manifest, const std::vector<Entry>& entries) {
    manifest.schema = kSchema;
    manifest.files.clear();
    for (const Entry& entry : entries) {
        manifest.files.push_back(FileRef{entry.path, entry.data.size(), vmod::sha256_hex(entry.data)});
    }
    std::vector<Entry> all;
    all.push_back(Entry{"manifest.json", manifest_text(manifest)});
    all.insert(all.end(), entries.begin(), entries.end());
    return write_zip(all);
}

const char* name(State state) {
    switch (state) {
        case State::Active: return "active";
        case State::Refused: return "refused";
        case State::Disabled: return "disabled";
    }
    return "refused";
}

size_t Report::count(State state) const {
    size_t n = 0;
    for (const Result& r : packages) n += r.state == state ? 1 : 0;
    return n;
}

Report add_folder(Catalog& catalog, const fs::path& folder, const Options& options) {
    const caps::Table& table = options.capabilities ? *options.capabilities : caps::built_in();
    auto package_files = [](const fs::path& dir) {
        std::vector<fs::path> files;
        std::error_code ec;
        for (fs::directory_iterator it(dir, ec), end; !ec && it != end; it.increment(ec)) {
            std::error_code type_ec;
            if (!it->is_regular_file(type_ec)) continue;
            if (is_package_name(it->path())) files.push_back(it->path());
        }
        std::sort(files.begin(), files.end());
        return files;
    };
    auto read_limited = [](const fs::path& path, std::string* bytes, std::string* error) {
        std::error_code ec;
        const uintmax_t size = fs::file_size(path, ec);
        if (ec) return *error = "cannot be read", false;
        if (size > kMaxFile) return *error = "larger than " + std::to_string(kMaxFile >> 20) + " MiB", false;
        const auto text = vmod::read_file(path);
        if (!text) return *error = "cannot be read", false;
        *bytes = *text;
        return true;
    };

    std::vector<Candidate> candidates;
    for (const fs::path& path : package_files(folder)) {
        Candidate c;
        c.result.file = vmod::narrow(path.filename().wstring());
        std::string bytes, error;
        if (!read_limited(path, &bytes, &error) || !open(bytes, &c.package, &error)) {
            refuse(c, error);
        } else {
            c.opened = true;
            const Manifest& m = c.package.manifest;
            c.result.id = m.id;
            c.result.name = m.name;
            c.result.version = m.version;
            c.result.creator = m.creator;
        }
        candidates.push_back(std::move(c));
    }

    // What can be told from one package alone.
    for (Candidate& c : candidates) {
        if (c.settled) continue;
        const Manifest& m = c.package.manifest;
        if (!m.runtime.empty() && compare_versions(options.runtime_version, m.runtime) < 0) {
            refuse(c, "needs version " + m.runtime + " of the mod or newer; this is " + options.runtime_version);
            continue;
        }
        if (!m.game_builds.empty() && !options.game_build.empty() &&
            std::find(m.game_builds.begin(), m.game_builds.end(), options.game_build) == m.game_builds.end()) {
            std::string made_for;
            for (const std::string& b : m.game_builds) made_for += (made_for.empty() ? "" : ", ") + b;
            refuse(c, "made for build " + made_for + " of the game; this version of the mod works with " + options.game_build);
            continue;
        }
        if (m.game_builds.empty()) c.result.notes.push_back("its creator did not check it against any build of the game");
        for (const std::string& need : m.requires_caps) {
            const std::string why = table.why_not(need);
            if (!why.empty()) {
                refuse(c, "it requires something this version of the mod cannot do: " + why);
                break;
            }
        }
    }
    // Two files with one id: the first in name order that was not refused is
    // the package. (Settled here still means refused: nothing is active yet.)
    for (size_t i = 0; i < candidates.size(); ++i) {
        if (candidates[i].settled) continue;
        for (size_t k = 0; k < i; ++k) {
            if (!candidates[k].settled && candidates[k].result.id == candidates[i].result.id) {
                refuse(candidates[i], "the same package as " + candidates[k].result.file + " (id " + candidates[i].result.id +
                                          "): one file of a package is enough");
                break;
            }
        }
    }

    // In an order in which what a package depends on comes first.
    auto active = [&](const std::string& id) -> const Candidate* {
        for (const Candidate& c : candidates) {
            if (c.settled && c.result.state == State::Active && c.result.id == id) return &c;
        }
        return nullptr;
    };
    for (bool progress = true; progress;) {
        progress = false;
        for (Candidate& c : candidates) {
            if (c.settled) continue;
            const Manifest& m = c.package.manifest;
            bool ready = true;
            for (const Dependency& d : m.dependencies) {
                const Candidate* on = active(d.id);
                if (!on || (!d.version.empty() && compare_versions(on->result.version, d.version) < 0)) ready = false;
            }
            if (!ready) continue;
            progress = true;
            std::string clash;
            for (const Candidate& other : candidates) {
                if (!(other.settled && other.result.state == State::Active)) continue;
                const Manifest& theirs = other.package.manifest;
                const bool named = std::find(m.conflicts.begin(), m.conflicts.end(), other.result.id) != m.conflicts.end() ||
                                   std::find(theirs.conflicts.begin(), theirs.conflicts.end(), m.id) != theirs.conflicts.end();
                if (named) clash = other.result.file + " (" + other.result.id + ")";
            }
            if (!clash.empty()) {
                refuse(c, "it and " + clash + " say they cannot be used together; the one that comes first by file name stays");
                continue;
            }
            activate(catalog, c, options);
        }
    }
    for (Candidate& c : candidates) {
        if (c.settled) continue;
        std::string missing;
        for (const Dependency& d : c.package.manifest.dependencies) {
            const Candidate* on = active(d.id);
            if (on && (d.version.empty() || compare_versions(on->result.version, d.version) >= 0)) continue;
            missing += (missing.empty() ? "" : ", ") + d.id + (d.version.empty() ? "" : " " + d.version + " or newer");
        }
        refuse(c, "it needs another package that is not installed or was refused: " + missing);
    }

    Report report;
    for (Candidate& c : candidates) report.packages.push_back(std::move(c.result));
    for (const fs::path& path : package_files(folder / L"disabled")) {
        Result r;
        r.file = "disabled/" + vmod::narrow(path.filename().wstring());
        r.state = State::Disabled;
        std::string bytes, error;
        Package pkg;
        if (read_limited(path, &bytes, &error) && open(bytes, &pkg, &error)) {
            r.id = pkg.manifest.id;
            r.name = pkg.manifest.name;
            r.version = pkg.manifest.version;
            r.creator = pkg.manifest.creator;
        } else {
            r.notes.push_back("it could not be read: " + error);
        }
        report.packages.push_back(std::move(r));
    }
    return report;
}

std::string state_text(const Report& report, const std::string& time) {
    Value doc = Value::object();
    doc.set("format", Value::integer(1));
    doc.set("time", Value::string(time));
    Value list = Value::array();
    for (const Result& r : report.packages) {
        Value entry = Value::object();
        entry.set("file", Value::string(r.file));
        entry.set("state", Value::string(name(r.state)));
        entry.set("id", Value::string(r.id));
        entry.set("name", Value::string(r.name));
        entry.set("version", Value::string(r.version));
        entry.set("creator", Value::string(r.creator));
        entry.set("reason", Value::string(r.reason));
        entry.set("notes", strings_value(r.notes));
        entry.set("properties", strings_value(r.properties));
        list.push(std::move(entry));
    }
    doc.set("packages", std::move(list));
    return vmod::json::dump(doc);
}

}  // namespace shop::package
