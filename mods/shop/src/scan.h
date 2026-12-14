// The map scan (docs/MAP-SCAN.md): the editor writes scan.json in the mod's
// folder, the mod moves the frozen player over the map tile by tile, asks the
// game for the height of the ground on a grid (vmod::world::ground_below) and
// writes one file per 128 m tile into the folder scan.json names. It answers
// in scan-state.json. The player is put back where they stood, and unfrozen,
// when the scan ends, is stopped, or the mod stops.
//
// What the files say and in which order the tiles are visited are worked out
// by plain functions and the `Plan` (no game), so they can be tested.
//
// The order is a flood: from the start tile (and any seeds) over the eight
// neighbours of every tile that had at least one ground answer. A tile with
// no ground is visited but its neighbours are not, so the walk never goes
// more than one tile past the last ground: the player is never held over open
// sea for long (F-0040: the game kills a frozen player over empty sea).
//
// Threads: `start`, `tick` and `stop` on the estate thread, which reads and
// writes the files and the log; the player is frozen, moved and the ground
// sampled inside script jobs (vmod::native::run_in_script), which only hand
// results over. `remove_at_exit` only from DllMain.
#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <map>
#include <optional>
#include <set>
#include <string>
#include <string_view>
#include <vector>

namespace scan {

constexpr double kTile = 128.0;             // metres per tile side
constexpr double kMaxRadius = 1024.0;       // of an area scan
constexpr size_t kMaxSeeds = 4000;          // the rest of "seeds" is left out
constexpr float kProbeZ = 1500.0f;          // samples are asked from this high (roofs, not floors)
constexpr float kAbove = 60.0f;             // the player is held this far above the ground next door
constexpr float kLadderStep = 150.0f;       // other heights tried when the ground does not answer
constexpr float kLowest = 40.0f;            // the player is never put lower than this (z), over water
constexpr unsigned kWaitMs = 6000;          // per height, for the ground below the player to answer
constexpr unsigned kSettleMs = 1000;        // then at most this long for three of the tile's corners
constexpr unsigned kRetryMs = 800;          // many samples still without an answer: asked again after this
constexpr int kMaxEvents = 3;               // the player killed or thrown elsewhere: the scan stops at this many
constexpr int kDefaultPerFrame = 1024;      // samples asked per frame (F-0040: about 9 ms)
constexpr uint64_t kCheckEveryMs = 500;     // scan.json is looked at this often
constexpr uint64_t kMinGapMs = 500;         // scan-state.json at most twice a second
constexpr const char* kEmptyIndex = "scan-empty.txt";  // in the tile folder

/// The box that holds the map, with a margin (F-0040: x -10 500 .. 2 600,
/// y -7 800 .. 10 300). No tile outside it is visited.
struct Box {
    double x0 = -10500.0, x1 = 2600.0, y0 = -7800.0, y1 = 10300.0;
};

struct Key {
    int ix = 0;
    int iy = 0;
    bool operator==(const Key& o) const { return ix == o.ix && iy == o.iy; }
    bool operator!=(const Key& o) const { return !(*this == o); }
    bool operator<(const Key& o) const { return ix != o.ix ? ix < o.ix : iy < o.iy; }
};

/// The tile a world point is in: floor(x / 128), floor(y / 128).
Key tile_of(double x, double y);
/// "t_<ix>_<iy>.vmt"
std::string file_name(Key key);
/// The tile index in a file name made by `file_name`.
std::optional<Key> parse_file_name(std::string_view name);
/// World x, y of the tile's sample (0, 0).
std::array<double, 2> origin(Key key);
/// From a point to the nearest point of the tile's square, metres.
double tile_distance(Key key, double x, double y);
/// Whether the tile's square overlaps the box.
bool in_box(Key key, const Box& box);

/// Samples along one side for a step: 65 for 2 m, 129 for 1 m, 33 for 4 m.
int samples_for(float step);

/// The bytes of a tile file (docs/MAP-SCAN.md, "Tile file").
std::string tile_bytes(Key key, float step, const std::vector<float>& heights);

/// What a tile file holds, when it is one.
struct TileInfo {
    Key key;            // from x0, y0
    int n = 0;
    float step = 0;
    int answered = 0;   // samples with ground
    float level = 0;    // the median height of those (0 when none)
};
std::optional<TileInfo> read_tile(std::string_view bytes);
/// The step of a tile file of this size, when the size is one a tile can
/// have (the folder is listed, not opened, when a scan begins).
std::optional<float> step_for_size(uint64_t file_size);

/// The median of the finite values (nullopt when there are none). Reorders.
std::optional<float> median(std::vector<float> values);

/// scan.json as read.
struct Request {
    /// False: the file is not a scan request of format 1 and is ignored (`error`).
    bool ok = false;
    std::string error;
    int64_t seq = 0;
    bool active = false;  // also false for "no file"
    std::string cache;    // the tile folder (UTF-8)
    double cx = 0, cy = 0;
    double radius = 0;
    float step = 2.0f;
    bool all = false;
    std::vector<std::array<double, 2>> seeds;  // extra starting points (x, y)
    size_t seeds_left_out = 0;                 // past kMaxSeeds, or not two numbers
    int per_frame = kDefaultPerFrame;
};
Request parse(std::string_view text);

/// The tile folder's index of tiles that were visited and had no ground.
std::set<Key> parse_empty(std::string_view text);
std::string text_of_empty(const std::set<Key>& empty);

enum class Known { Ground, Empty };

/// The order of the work. Tiles enter when they are the start, a seed, or a
/// neighbour of a tile with ground; a tile already known (a file with the
/// same or a finer step: ground; in the empty index: empty) is decided
/// without a visit, and a known ground tile lets its neighbours in at once.
class Plan {
public:
    struct Options {
        bool all = false;
        double cx = 0, cy = 0, radius = 0;  // area: only tiles touching this circle
        Box box;
    };
    Plan() = default;
    Plan(const Options& options, std::map<Key, Known> known, const std::vector<Key>& starts);

    bool allowed(Key key) const;
    /// The next tile to visit, taken out of the queue: in an area the one
    /// nearest the centre, on the whole map the one nearest `from` (short
    /// moves). Nullopt when nothing is left.
    std::optional<Key> next(Key from);
    /// How the visit went: with ground, the tile's neighbours come in.
    void report(Key key, bool ground);
    /// A tile taken by `next` is given back (to be visited again).
    void put_back(Key key);

    size_t queued() const { return queue_.size(); }
    bool finished() const { return queue_.empty(); }
    /// Tiles decided: visited, or known before.
    size_t decided() const { return visited_ground + visited_empty + skipped_ground + skipped_empty; }
    /// Area: tiles that touch the circle (in the box). Whole map: tiles in the box.
    size_t allowed_total() const { return allowed_total_; }
    /// Allowed tiles neither decided nor queued (nor out on a visit).
    size_t untouched() const;

    size_t visited_ground = 0;
    size_t visited_empty = 0;
    size_t skipped_ground = 0;
    size_t skipped_empty = 0;

private:
    void admit(Key key);
    void expand(Key key);

    Options options_;
    std::map<Key, Known> known_;
    std::set<Key> seen_;   // ever admitted
    std::set<Key> queue_;  // to visit
    size_t out_ = 0;       // taken by `next`, not reported yet
    size_t allowed_total_ = 0;
};

/// The ground next door a stop is planned from: the mean of the neighbours'
/// levels, or `fallback` when none is known; never below the sea (0).
float base_for(const std::vector<float>& neighbour_levels, float fallback);
/// The heights the player is put at over a tile, in order: `base` + 60, then
/// 150 m higher, then 150 m lower (not below kLowest); none within 30 m of
/// one before it.
std::vector<float> ladder(float base);

/// scan-state.json.
struct Report {
    int64_t seq = 0;
    bool active = false;
    bool in_world = false;
    bool all = false;
    float step = 0;
    uint64_t tiles_total = 0;
    uint64_t tiles_done = 0;
    std::optional<Key> last_tile;
    uint64_t stops_total = 0;  // whole map only
    uint64_t stops_done = 0;
    bool player_moved = false;
    uint64_t tiles_written = 0;
    uint64_t tiles_empty = 0;
    uint64_t tiles_skipped = 0;
    uint64_t queued = 0;
    int events = 0;
    double seconds_per_stop = 0;
    int64_t eta_s = -1;  // rough; -1: not known
    std::string note;
};
/// The text of scan-state.json; `time` as "2026-12-14T02:05:11Z".
std::string text_of(const std::string& time, const Report& report);

/// Rough seconds left: the queue, plus (whole map) three quarters of the
/// box's untouched tiles, at the pace so far.
int64_t eta_seconds(double seconds_per_stop, size_t queued, size_t untouched, bool all);

/// Starts looking for scan.json in `folder` (and writing the state there).
void start(const std::filesystem::path& folder);
void tick();
/// Ends a scan that runs: the player is put back and unfrozen (waiting at
/// most `timeout_ms`, while the native runner still runs). Removes
/// scan-state.json.
void stop(unsigned timeout_ms);
/// Removes scan-state.json, from DllMain when the game ends without
/// `vmod_shutdown`.
void remove_at_exit();

}  // namespace scan
