#include "live.h"

#include <atomic>
#include <cmath>
#include <cstdio>
#include <algorithm>
#include <mutex>
#include <optional>
#include <vector>

#include <windows.h>

#include "brakes.h"
#include "vmod/log.h"
#include "vmod/native.h"
#include "vmod/util.h"
#include "vmod/world.h"

namespace live {

namespace {

namespace native = vmod::native;
namespace world = vmod::world;

constexpr uint64_t kReadEveryMs = 250;  // a script job asks where the player is
constexpr uint64_t kMeasureEveryMs = 100;  // the same, while braking is measured
constexpr uint64_t kNoAnswerMs = 2000;  // a job not run by then: no script runs, nobody to read

std::filesystem::path g_file;  // the estate thread only
wchar_t g_exit_file[1024] = {};  // the same, for DllMain
std::atomic<bool> g_written_once{false};

std::mutex g_mutex;  // guards the three below
Pose g_latest;
bool g_have = false;
struct Seen {
    double seconds;
    Pose pose;
};
std::vector<Seen> g_seen;  // while braking is measured: since the last tick

std::atomic<bool> g_measure{false};
brakes::Meter g_meter;  // the estate thread only

std::atomic<bool> g_reading{false};
// The estate thread only.
ULONGLONG g_next_read = 0;
ULONGLONG g_asked_at = 0;
ULONGLONG g_written_at = 0;
Pose g_written;
bool g_any_written = false;
bool g_write_failed = false;

/// Finer than GetTickCount64, whose steps of 16 ms would show as speed.
double seconds_now() {
    LARGE_INTEGER count, rate;
    QueryPerformanceCounter(&count);
    QueryPerformanceFrequency(&rate);
    return static_cast<double>(count.QuadPart) / static_cast<double>(rate.QuadPart);
}

void set_latest(Pose pose, double seconds = 0) {
    std::lock_guard<std::mutex> lock(g_mutex);
    if (g_measure && g_seen.size() < 64) g_seen.push_back({seconds, pose});
    if (!pose.in_world) {
        // The last place stays in the file; "in_world" says it is not current.
        pose.x = g_latest.x;
        pose.y = g_latest.y;
        pose.z = g_latest.z;
        pose.heading = g_latest.heading;
    }
    g_latest = pose;
    g_have = true;
}

/// In a script job, on a game thread: no files, no log.
void read_player() {
    Pose pose;
    const auto ped = world::player_ped();
    const auto at = ped ? world::entity_position(*ped) : std::nullopt;
    const auto heading = ped ? world::entity_heading(*ped) : std::nullopt;
    if (at && (at->x != 0 || at->y != 0 || at->z != 0)) {
        pose.in_world = true;
        pose.x = at->x;
        pose.y = at->y;
        pose.z = at->z;
        pose.heading = heading ? degrees_of(*heading) : 0.0f;
    }
    set_latest(pose, seconds_now());
    g_reading = false;
}

void ask() {
    const ULONGLONG now = GetTickCount64();
    if (g_reading.load()) {
        // Asked, and no script ran the job: the game is loading or in a menu.
        if (now - g_asked_at >= kNoAnswerMs) set_latest(Pose{});
        return;
    }
    if (now < g_next_read) return;
    g_next_read = now + (g_measure ? kMeasureEveryMs : kReadEveryMs);
    g_reading = true;
    g_asked_at = now;
    if (!native::runner_started() || !native::run_in_script(read_player)) {
        g_reading = false;
        set_latest(Pose{});
    }
}

void measure() {
    std::vector<Seen> seen;
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        seen.swap(g_seen);
    }
    for (const Seen& s : seen) {
        if (!s.pose.in_world) {
            g_meter.reset();
        } else if (const auto r = g_meter.add(s.seconds, s.pose.x, s.pose.y, s.pose.z)) {
            VLOG("braking: %s", brakes::Meter::text_of(*r).c_str());
        }
    }
}

float clean(float v) { return std::isfinite(v) ? v : 0.0f; }

}  // namespace

std::string text_of(const std::string& time, const Pose& pose) {
    char text[256];
    std::snprintf(text, sizeof text,
                  "{ \"time\": \"%s\", \"in_world\": %s, \"position\": [%.3f, %.3f, %.3f], \"heading\": %.2f }\n",
                  time.c_str(), pose.in_world ? "true" : "false", static_cast<double>(clean(pose.x)),
                  static_cast<double>(clean(pose.y)), static_cast<double>(clean(pose.z)),
                  static_cast<double>(clean(pose.heading)));
    return text;
}

float degrees_of(float radians) {
    float d = std::fmod(native::degrees(clean(radians)), 360.0f);
    if (d < 0) d += 360.0f;
    return d >= 360.0f ? 0.0f : d;
}

bool changed(const Pose& written, const Pose& now) {
    if (written.in_world != now.in_world) return true;
    if (!now.in_world) return false;
    const float dx = now.x - written.x, dy = now.y - written.y, dz = now.z - written.z;
    if (std::sqrt(dx * dx + dy * dy + dz * dz) > kMoveMetres) return true;
    float turn = std::fabs(now.heading - written.heading);
    if (turn > 180.0f) turn = 360.0f - turn;
    return turn > kTurnDegrees;
}

bool due(bool first, uint64_t since_ms, const Pose& written, const Pose& now) {
    if (first) return true;
    if (since_ms >= kAliveMs) return true;
    return since_ms >= kMinGapMs && changed(written, now);
}

void start(const std::filesystem::path& file, bool measure_braking) {
    g_file = file;
    g_meter.reset();
    g_measure = measure_braking;
    if (measure_braking) VLOG("braking: hard stops are measured (shop.json \"brake_meter\")");
    const std::wstring wide = file.wstring();
    if (wide.size() < std::size(g_exit_file)) std::copy(wide.c_str(), wide.c_str() + wide.size() + 1, g_exit_file);
    VLOG("live: the player's position goes to %s for the editor", vmod::narrow(wide).c_str());
}

void tick() {
    if (g_file.empty()) return;
    ask();
    if (g_measure) measure();
    Pose latest;
    {
        std::lock_guard<std::mutex> lock(g_mutex);
        if (!g_have) return;
        latest = g_latest;
    }
    const ULONGLONG now = GetTickCount64();
    if (!due(!g_any_written, now - g_written_at, g_written, latest)) return;
    if (!g_any_written || g_written.in_world != latest.in_world) {
        VLOG("live: %s", latest.in_world ? "the player is in the world" : "the player cannot be read (in_world false)");
    }
    // Written or not, the next try waits as long as a write would.
    g_written = latest;
    g_written_at = now;
    g_any_written = true;
    if (vmod::write_file_atomic(g_file, text_of(vmod::timestamp_iso(), latest))) {
        g_written_once = true;
        g_write_failed = false;
    } else if (!g_write_failed) {
        VWARN("live: %s could not be written", vmod::narrow(g_file.wstring()).c_str());
        g_write_failed = true;
    }
}

void stop() {
    if (g_file.empty()) return;
    std::error_code ec;
    std::filesystem::remove(g_file, ec);
    std::filesystem::path tmp = g_file;
    tmp += L".tmp";
    std::filesystem::remove(tmp, ec);
    if (g_written_once.exchange(false)) VLOG("live: %s removed", vmod::narrow(g_file.filename().wstring()).c_str());
    g_exit_file[0] = L'\0';
    g_file.clear();
}

void remove_at_exit() {
    if (g_exit_file[0] && g_written_once.load()) DeleteFileW(g_exit_file);
}

}  // namespace live
