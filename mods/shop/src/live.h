// The player's live position for the premises editor: live.json in the mod's
// folder, rewritten while the world side runs (at most twice a second, when
// the player moved or turned, and every 2 s anyway so the editor can tell the
// game is alive), removed when the mod stops.
//
// Threads: `start`, `tick` and `stop` on the estate thread, which writes the
// file; the position is read inside a script job (vmod::native::run_in_script).
// `remove_at_exit` only from DllMain.
#pragma once

#include <cstdint>
#include <filesystem>
#include <string>

namespace live {

struct Pose {
    bool in_world = false;
    float x = 0, y = 0, z = 0;
    float heading = 0;  // degrees, 0 to 360
};

constexpr uint64_t kMinGapMs = 500;    // at most twice a second
constexpr uint64_t kAliveMs = 2000;    // at least this often
constexpr float kMoveMetres = 0.05f;   // a move that is worth a write
constexpr float kTurnDegrees = 1.0f;   // a turn that is worth a write

/// The text of live.json (one line).
std::string text_of(const std::string& time, const Pose& pose);

/// The game's radians as degrees from 0 to 360.
float degrees_of(float radians);

/// Whether `now` differs from what was written enough to write it again.
bool changed(const Pose& written, const Pose& now);

/// Whether a write is due, `since_ms` after the last (`first`: none yet).
bool due(bool first, uint64_t since_ms, const Pose& written, const Pose& now);

/// `measure_braking`: the position is read more often, and every hard stop of
/// the player goes into the log with how hard it was (brakes.h, `Meter`).
void start(const std::filesystem::path& file, bool measure_braking = false);
void tick();
/// Removes live.json, so a stale file never looks alive.
void stop();
/// The same, from DllMain when the game ends without `vmod_shutdown`.
void remove_at_exit();

}  // namespace live
