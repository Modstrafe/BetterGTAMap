// The editor's place, shown in the running game (docs/LIVE-PREVIEW.md): the
// premises editor writes preview.json in the mod's folder, the mod puts the
// props of that place up, moves them and removes them as the file changes,
// and answers in preview-state.json. Everything in the world goes through
// the game's script commands (vmod/world.h). A preview never changes a
// premises file, the catalog, the ownership record or a save.
//
// What is in the file and what the mod does with it are worked out by plain
// functions (`parse`, `diff`, `text_of`), so they can be tested with no game.
//
// Threads: `start`, `tick` and `stop` on the estate thread, which reads and
// writes the files; the player is read and props are moved inside script
// jobs (vmod::native::run_in_script). `remove_at_exit` only from DllMain.
#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <string>
#include <string_view>
#include <vector>

namespace preview {

constexpr size_t kMaxProps = 200;        // the rest of a file is left out
constexpr size_t kMaxModel = 64;         // characters of a model name
constexpr float kMaxOffset = 500.0f;     // metres from the place's position
constexpr float kMoveMetres = 0.001f;    // a move smaller than this is no move
constexpr uint64_t kCheckEveryMs = 250;  // preview.json is looked at this often
constexpr uint64_t kMinGapMs = 500;      // preview-state.json at most twice a second

using Vec = std::array<float, 3>;

struct Prop {
    std::string key;
    std::string model;
    Vec offset{0, 0, 0};
    float heading = 0;  // degrees; read and kept, not applied
    /// Not empty: the prop is not put up ("failed"), and this says why.
    std::string error;
};

/// preview.json as read.
struct File {
    /// False: the file is not a preview of format 1 and is ignored (`error`).
    bool ok = false;
    std::string error;
    int64_t seq = 0;
    bool active = false;  // also false for "no file"
    std::string id;
    Vec position{0, 0, 0};
    int64_t go = 0;
    std::vector<Prop> props;  // at most kMaxProps
    size_t left_out = 0;      // props past kMaxProps

    /// Where a prop stands in the world: the position plus its offset.
    Vec at(const Prop& prop) const;
};

File parse(std::string_view text);

enum class State { Loading, Shown, Failed };
const char* name_of(State state);

/// A preview prop the mod has (asked for, in the world or failed).
struct Current {
    std::string key;
    std::string model;
    Vec at{0, 0, 0};
    State state = State::Loading;
};

enum class Kind { Spawn, Move, Remove };

struct Op {
    Kind kind = Kind::Spawn;
    std::string key;
    std::string model;
    Vec at{0, 0, 0};  // where it is to stand (Spawn, Move)
};

/// Whether two places are more than kMoveMetres apart.
bool moved(const Vec& a, const Vec& b);

/// What turns the props of the place `id` (`current`) into those of `wanted`:
/// the removals first, then the new props, then the moves. A file that is not
/// active (or none, `File{}`) removes everything, and so does a change of id.
/// A new key, or a key whose model changed: (remove and) spawn; the same key
/// and model more than 1 mm away: move; a key gone, or now in error: remove.
/// A prop that failed is asked for again only when its place or model changed.
std::vector<Op> diff(const std::string& id, const std::vector<Current>& current, const File& wanted);

struct PropReport {
    std::string key;
    State state = State::Loading;
    std::string error;  // for Failed
};

/// preview-state.json.
struct Report {
    int64_t seq = 0;
    bool active = false;
    std::string id;
    bool in_world = false;
    std::vector<PropReport> props;
    std::string note;
};

/// The text of preview-state.json; `time` as "2026-12-13T21:05:11Z".
std::string text_of(const std::string& time, const Report& report);

/// Starts looking for preview.json in `folder` (and writing the state there).
void start(const std::filesystem::path& folder);
void tick();
/// Removes every preview prop (waiting at most `timeout_ms`, while the
/// native runner still runs) and preview-state.json.
void stop(unsigned timeout_ms);
/// Removes preview-state.json, from DllMain when the game ends without
/// `vmod_shutdown`.
void remove_at_exit();

}  // namespace preview
