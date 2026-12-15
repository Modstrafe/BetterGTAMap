// Things in the game's world, read, made and removed through the game's own
// script commands (vmod/native.h).
//
// What is here is what docs/research/natives-and-spawning.md gives a native
// for: the player's ped, an entity's position and heading, moving an entity
// (SET_ENTITY_COORDS), making a prop (VI_CREATE_OBJECT_ASYNC) and deleting an
// entity. The note knows no native for a map blip or a waypoint, so there is
// none here.
//
// Making a prop is asynchronous in this title: the native hands back a task
// object of the script runtime, which the caller pins (the runtime's garbage
// collector moves objects), looks at once per poll until it is done, takes
// the entity out of and unpins. The pin's handle lives in the script context
// of the script that pinned it, so every step after the request runs in that
// same script; a delete, too, works only from the script that made the
// entity (the handler checks the owner). The runner calls jobs on whatever
// script comes by, so a step that finds another script running is queued
// again.
//
// Money has no native that changes it. A balance is the count of the
// inventory item "currency_cash" in one of the player's currency containers,
// and the title's own functions read it and change it: four getters (pocket,
// bank, stash, all), the inventory's "take" (what the game calls when an item
// is used, dropped or given away) and its "give". A take or a give is a
// transaction the game books on its own time; the balances move a little
// later. The addresses are build 1.0.2.1's, each checked by its bytes.
//
// Calls marked "in a script" must run inside a job of the runner
// (`vmod::native::run_in_script`); the others may be called from any thread.
// Every step writes what it did into the trace (`vmod::native::trace`).
#pragma once

#include <atomic>
#include <cstdint>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "vmod/native.h"
#include "vmod/title.h"

namespace vmod::world {

using native::Entity;
using native::Vec3;

/// The type hash of the task object the prop native hands back [public].
inline constexpr uint64_t kObjectTaskType = 0x5A67CA801EB43EC7ull;

/// The title's own functions the prop's task needs, and the place the layer
/// rewrote one of the title's TLS loads at (it tells the title's TLS slot).
inline constexpr native::FunctionSpec kPin{"pin", 0x381A110, "41 57 41 56 41 54 56 57 53 48 83 EC 38 48 89 D7"};
inline constexpr native::FunctionSpec kUnpin{"unpin", 0x205D410, "41 57 41 56 41 54 56 57 53 48 83 EC 28 83 39 00"};
inline constexpr uintptr_t kTlsLoadSite = 0x3DE1F25;

// ---- money: the title's functions [public: Kerosene, KillianG's SDK, both MIT;
// the take function and the reasons: read from the image] ----------------------

/// joaat("currency_cash"): the item every balance counts.
inline constexpr uint32_t kCashItem = 0x7C407083;
/// Reasons a change is filed under (joaat). The take function accepts only
/// "used", "dropped", "given" and one more; "pickup" is a reason of credits.
inline constexpr uint32_t kReasonUsed = 0x518E5C1C;
inline constexpr uint32_t kReasonPickup = 0xBC9403C8;

/// int64 (): the local player's cash in one container. Each loads the local
/// player's info from a global, its handle at +0x9C, and the entity of that
/// handle; the bytes include both addresses. Pocket: container 0x96F2DE61;
/// bank: 0x545AA73A plus 0x3CC9BCDC; stash: 0xA1768710; total: all of them.
inline constexpr native::FunctionSpec kPocketBalance{
    "pocket balance", 0xB7C9E0, "48 83 EC 28 48 8B 05 4D A4 FD 09 48 85 C0 74 17 8B 88 9C 00 00 00 E8 D5 E6 52 04"};
inline constexpr native::FunctionSpec kBankBalance{
    "bank balance", 0xB7C910, "48 83 EC 28 48 8B 05 1D A5 FD 09 48 85 C0 74 17 8B 88 9C 00 00 00 E8 A5 E7 52 04"};
inline constexpr native::FunctionSpec kStashBalance{
    "stash balance", 0xB7C990, "48 83 EC 28 48 8B 05 9D A4 FD 09 48 85 C0 74 17 8B 88 9C 00 00 00 E8 25 E7 52 04"};
inline constexpr native::FunctionSpec kTotalBalance{
    "total balance", 0xB7CA30, "48 83 EC 28 48 8B 05 FD A3 FD 09 48 85 C0 74 17 8B 88 9C 00 00 00 E8 85 E6 52 04"};
/// entity* (uint32 handle).
inline constexpr native::FunctionSpec kEntityOfHandle{"entity of handle", 0x50AB0D0,
                                                      "48 83 EC 28 E8 17 00 00 00 48 85 C0 74 09 48 8B 40 18 48 83 C4 28 C3"};
/// int32 (inventory*, uint32 item): how many the inventory holds.
inline constexpr native::FunctionSpec kItemCount{"item count", 0xD15860,
                                                 "56 57 48 81 EC F8 00 00 00 89 D6 8B 51 30 48 89 CF 85 D2"};
/// void (inventory*, uint32* transaction, uint32 item, int64 amount, uint32
/// reason, uint32 0). A reason it does not accept, or an amount of 0, gives
/// "no transaction". An amount below the count takes that much; any other
/// takes everything, which this layer never asks for.
inline constexpr native::FunctionSpec kTakeItem{
    "take item", 0x11FC840,
    "41 56 56 57 55 53 48 83 EC 50 4D 85 C9 0F 84 AC 00 00 00 8B AC 24 A0 00 00 00 44 89 C6 48 89 CF "
    "81 FD 89 07 8F 3B 7F 15 81 FD 09 60 64 8C 74 1D 81 FD C0 19 11 93 74 15"};
/// void (query*, uint32* transaction, uint32 item, int64 amount, uint32 reason,
/// const uint8* flags): an amount of 0 or less gives "no transaction"; its
/// bytes hold the address of that id.
inline constexpr native::FunctionSpec kGiveItem{"give item", 0x11FC930,
                                                "4D 85 C9 0F 8F A7 7E CC 01 8B 05 41 04 94 09 89 02 C3"};

/// Offsets and pace. The offsets are those of the public description of
/// build 1.0.2.1 (ViceHook, MIT). Seen working in the game (run 11): the
/// script context, the task type token, the task's status and entity.
struct Settings {
    /// The title's slot in a thread's TLS array; -1: from the layer's helper
    /// at kTlsLoadSite, or else the first slot that holds a usable script.
    int tls_index = -1;
    uint32_t tls_context = 0x1478;    // the running script's context, in the title's TLS block
    uint32_t context_program = 0x20;  // its virtual function that answers the script's program
    uint32_t program_range_count = 0x144;
    uint32_t program_ranges = 0x148;  // 24-byte ranges: module +0, first token u32 +0x10, end u32 +0x14
    uint32_t module_types = 0x30;     // pointer to 136-byte type records, the hash at +0x10
    uint32_t task_status = 0x12;  // u8
    uint8_t status_done = 5;
    uint32_t task_error = 0x20;   // u64, 0 when all went well
    uint32_t task_entity = 0x28;  // 16 bytes

    /// SET_ENTITY_COORDS takes four flags and a float after the position;
    /// what they mean is not known. Zero by default.
    uint64_t teleport_flags[4] = {0, 0, 0, 0};
    float teleport_float = 0.0f;

    unsigned poll_ms = 50;          // between two looks at a task
    unsigned timeout_ms = 15000;    // a task not done by then is given up (and stays pinned)
    unsigned same_script_ms = 10000;  // how long a step waits for its script to come by again

    /// Money. The game's own callers of the take function pass the entity of
    /// the player's handle plus 0x190 (t+0x30C3393, t+0x5A1C061); its +8 is
    /// what the give function takes (Kerosene: entity +0x198).
    uint32_t player_handle = 0x9C;     // in the local player's info (also in the getters' bytes)
    uint32_t inventory_part = 0x190;
    uint32_t inventory_query = 0x8;
    /// The game's own limit of pocket cash per character [public]: above it
    /// the shops stop selling. A give that would pass it is refused.
    int64_t pocket_cap = 20000;
    unsigned payment_timeout_ms = 3000;  // a payment whose balances have not moved by then is reported so
};

struct Init {
    /// One line per thing looked for, for the log.
    std::vector<std::string> notes;
    bool can_read = false;      // PLAYER_PED_ID, GET_ENTITY_COORDS, GET_ENTITY_HEADING
    bool can_teleport = false;  // and SET_ENTITY_COORDS
    bool can_spawn = false;     // VI_CREATE_OBJECT_ASYNC, pin, unpin
    bool can_delete = false;    // DELETE_ENTITY
    bool can_turn = false;      // SET_ENTITY_HEADING
    bool can_ground = false;    // GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD
    bool can_freeze = false;    // FREEZE_ENTITY_POSITION
    bool can_read_money = false;  // the four balance getters
    bool can_pay = false;         // and the entity, count, take and give functions
};

/// Binds, in the mapped title, what the calls below need: each native by its
/// first bytes, its shape and its id, each function by its bytes. Reads
/// only; hooks nothing.
Init init(const Title& title, const Settings& settings = {});
Settings settings();

/// A native as `init` bound it (not ok when it could not be).
const native::Bound& bound(std::string_view name);

// ---- the running script (memory reads, and one call of the title) ----------

struct Script {
    bool ok = false;
    uint64_t block = 0;    // the title's TLS block of this thread
    uint64_t context = 0;  // the running script's context
    uint64_t program = 0;  // its program
    std::string error;
};

/// In a script: the script that is running on this thread.
Script running_script();

struct Token {
    bool ok = false;
    uint32_t value = 0;
    std::string detail;
};

/// The type token of `type_hash` in `program`: the first token of the range
/// that holds the type, plus the type's place in it. Reads only.
Token find_token(uint64_t program, uint64_t type_hash);

// ---- in a script ------------------------------------------------------------

std::optional<Entity> player_ped();
std::optional<Vec3> entity_position(const Entity& entity);
/// Radians.
std::optional<float> entity_heading(const Entity& entity);
std::optional<Vec3> player_position();
std::optional<float> player_heading();
/// SET_ENTITY_COORDS with the settings' flags.
bool set_entity_position(const Entity& entity, const Vec3& position);
/// SET_ENTITY_HEADING: turns an entity about the vertical axis. Radians, the
/// same angle GET_ENTITY_HEADING reads. False when the native is not bound.
bool set_entity_heading(const Entity& entity, float radians);
/// DELETE_ENTITY from the script that is running.
bool delete_entity(const Entity& entity);

/// What GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD says about the ground below a
/// point (docs/kb/nalezy.md F-0040).
struct GroundHit {
    bool hit = false;  // ground was found below the point
    float z = 0.0f;    // world z of the ground; written by the game even when nothing was hit
    Vec3 normal;       // the ground's normal where it was hit
};
/// In a script: the first surface below `from` (terrain, a roof, a prop with
/// collision), as far as the world's collision is loaded there. Nullopt only
/// when the native is not bound or could not be called.
std::optional<GroundHit> ground_below(const Vec3& from);
/// In a script: the world z of the ground below (x, y, from_z); nullopt when
/// nothing is hit there (or the native is not bound).
std::optional<float> ground_height(float x, float y, float from_z);
/// In a script: FREEZE_ENTITY_POSITION. A frozen entity does not fall and
/// is not moved by the world; SET_ENTITY_COORDS still moves it.
bool freeze_entity(const Entity& entity, bool frozen);
/// In a script: GET_ENTITY_HEALTH.
std::optional<int> entity_health(const Entity& entity);
/// In a script: GET_WATER_HEIGHT at a point; nullopt where there is no water.
std::optional<float> water_height(const Vec3& at);
/// In a script: HAS_COLLISION_LOADED_AROUND_ENTITY.
std::optional<bool> collision_loaded_around(const Entity& entity);
/// In a script: REQUEST_COLLISION_AT_COORD.
bool request_collision_at(const Vec3& at);
/// In a script: GET_FRAME_COUNT.
std::optional<uint32_t> frame_count();

/// Sample `index` (row by row) of an `n` x `n` grid with `step` metres
/// between samples, centred on (centre_x, centre_y), at height `z`.
Vec3 grid_point(float centre_x, float centre_y, int n, float step, int index, float z);

/// Counts and bounds of a set of heights; nullopt and NaN count as no answer.
struct HeightStats {
    int asked = 0;
    int answered = 0;
    float min = 0.0f;
    float max = 0.0f;
    double sum = 0.0;
    void add(std::optional<float> height);
    float mean() const { return answered ? static_cast<float>(sum / answered) : 0.0f; }
};

/// The unit vector a rotation looks along, in radians: `pitch` about x
/// (positive is up), `yaw` about z with 0 along +y, as a heading
/// (`ahead_of` uses the same convention).
Vec3 direction_of(float pitch, float yaw);
/// `n` headings spread evenly from `heading - half` to `heading + half`;
/// for one, the heading itself; none for n < 1.
std::vector<float> fan_headings(float heading, float half, int n);
/// A rotation read from the game, in radians: as read, or converted from
/// degrees when `degrees` says so or (with `degrees` empty) when a part is
/// beyond 2π, which radians cannot be.
Vec3 rotation_radians(const Vec3& raw, std::optional<bool> degrees = std::nullopt);

/// The point `distance` metres in front of a position with a heading.
Vec3 ahead_of(const Vec3& position, float heading, float distance);

/// The cells of the prop request.
void object_request(uint64_t cells[11], uint64_t key, const Vec3& position, uint32_t token);

// ---- making and removing (any thread) ---------------------------------------

enum class State { Waiting, Running, Done, Failed };
const char* name_of(State state);

struct Spawn {
    std::atomic<State> state{State::Waiting};
    int tag = 0;
    std::string model;
    uint64_t key = 0;
    Vec3 position;
    // Once Done.
    Entity entity;
    uint64_t script_context = 0;
    // Once Failed.
    std::string error;
    /// The task was still pinned when the attempt was given up: it stays so.
    bool left_pinned = false;

    bool finished() const {
        const State now = state.load(std::memory_order_acquire);
        return now == State::Done || now == State::Failed;
    }
};
using SpawnHandle = std::shared_ptr<Spawn>;

/// The number the game knows a model by: the hash of its name, or the number
/// itself where only that is known, written as 0x and 16 hexadecimal digits.
uint64_t key_of(std::string_view model);

/// Asks the game for a prop. The request, the polls and the result happen in
/// later jobs of the runner. `key` 0: the key of `model`.
SpawnHandle spawn_object(std::string_view model, uint64_t key, const Vec3& position, int tag = 0);

/// What this mod made and has not removed.
struct Spawned {
    Entity entity;
    std::string model;
    Vec3 position;
    uint64_t script_context = 0;
};
std::vector<Spawned> spawned();

struct Removal {
    std::atomic<State> state{State::Waiting};
    Entity entity;
    std::string error;
    bool finished() const {
        const State now = state.load(std::memory_order_acquire);
        return now == State::Done || now == State::Failed;
    }
};
using RemovalHandle = std::shared_ptr<Removal>;

/// Deletes an entity of the record from inside the script that made it, and
/// takes it out of the record.
RemovalHandle remove(const Entity& entity, int tag = 0);

// ---- money -------------------------------------------------------------------

struct Balances {
    int64_t pocket = 0;
    int64_t bank = 0;
    int64_t stash = 0;
    int64_t total = 0;
};

/// In a script: what the game's own getters say.
std::optional<Balances> balances();

/// The local player's inventory, as the take and give functions want it.
struct Purse {
    bool ok = false;
    uint64_t entity = 0;
    uint64_t inventory = 0;  // entity + inventory_part
    uint64_t query = 0;      // read at inventory + inventory_query
    int64_t cash_items = 0;  // the inventory's count of the cash item
    std::string error;
};

/// In a script: the local player's purse. Reads, and calls the entity and
/// count functions; changes nothing.
Purse player_purse();

/// Why `amount` may not be paid (an empty text when it may): 0, a take that
/// would leave less than 1 in the pocket or reach the inventory's count (the
/// game would then take everything), a give past the pocket cap.
std::string payment_refusal(int64_t amount, const Balances& now, int64_t cash_items, int64_t pocket_cap);

struct Payment {
    std::atomic<State> state{State::Waiting};
    int tag = 0;
    int64_t amount = 0;  // taken; below 0: given back
    Balances before;
    Balances after;
    uint32_t transaction = 0;
    /// The game's take (or give) was called and gave a transaction. A payment
    /// that failed without it left the money alone; one that failed with it
    /// was asked for and the balances were not seen to move in time.
    bool accepted = false;
    unsigned waited_ms = 0;  // from the call until the balances moved
    std::string error;
    bool finished() const {
        const State now = state.load(std::memory_order_acquire);
        return now == State::Done || now == State::Failed;
    }
};
using PaymentHandle = std::shared_ptr<Payment>;

/// Takes `amount` from the player through the game's take function (reason
/// "used"), or, below 0, gives it back through the give function (reason
/// "pickup"). The call and the look at the balances happen in later jobs of
/// the runner. Done when a balance moved; Failed with the reason otherwise.
PaymentHandle pay(int64_t amount, int tag = 0);

/// Spawns, removals and payments that have begun and not ended.
size_t in_flight();
/// Ends them all as failed (the mod is leaving): their queued steps do
/// nothing more. Tasks that are pinned stay pinned.
void abandon_all(const char* reason);

// ---- for tests ---------------------------------------------------------------

namespace testing {
/// Uses `address` for a native without any check.
void set_native(std::string_view name, uintptr_t address);
void set_functions(uintptr_t pin, uintptr_t unpin);
/// The title's range, against which the script's code pointers are checked.
void set_title(uintptr_t base, size_t size);
/// Where the TLS block comes from, instead of the thread's TLS array.
void set_block_source(uint64_t (*source)());
void set_settings(const Settings& settings);
/// The money functions and globals, without any check.
struct MoneyPlaces {
    uintptr_t pocket = 0, bank = 0, stash = 0, total = 0;
    uintptr_t player_info = 0;     // the global that points at the local player's info
    uintptr_t entity_of_handle = 0;
    uintptr_t item_count = 0;
    uintptr_t take = 0;
    uintptr_t give = 0;
    uintptr_t no_transaction = 0;  // the global that holds the "no transaction" id
};
void set_money(const MoneyPlaces& places);
void reset();
}  // namespace testing

}  // namespace vmod::world
