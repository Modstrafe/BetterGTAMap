// VodkaProbe: a look into the running title, for mapping work.
//
// It reads: it calls nothing of the title's, and it writes to the title's
// memory only when that was switched on for an experiment (`set_writing`;
// the DLL does it when a file lab.on lies beside probe.json, which
// tools\install.ps1 -Lab puts there). Commands are lines of text (see
// `help`); the DLL takes them from a file, tools\probe.ps1 sends them.
//
// The same commands work on a recording (snapshot.h) of the title's memory,
// with the game closed: tools\snap.ps1.
//
// With the same switch it also swaps a mod's DLL for a new build while the
// game runs (`load`, `unload`, `reload`, `loaded`; docs/kb/hot-reload.md):
// what would otherwise cost a restart of the game for every try.
//
// A developer's tool: it is not part of any package that is shared.
#pragma once

#include <cstdint>
#include <filesystem>
#include <memory>
#include <optional>
#include <string>
#include <vector>

#include "memory.h"
#include "snapshot.h"
#include "vmod/title.h"

namespace probe {

class Probe {
public:
    Probe();
    ~Probe();
    Probe(const Probe&) = delete;
    Probe& operator=(const Probe&) = delete;

    void set_title(const vmod::Title& title) { title_ = title; }
    /// Lets `w`, `wb`, `cp` and `alloc` work: experiments on a running
    /// game whose saves were copied aside first. Off unless asked for.
    /// `load`, `unload`, `reload` and `loaded` hang on the same switch: they
    /// change the running process just as much.
    void set_writing(bool on) { writing_ = on; }
    bool writing() const { return writing_; }
    bool has_title() const { return title_.has_value(); }
    const std::optional<vmod::Title>& title() const { return title_; }

    /// Where `snap` puts its recordings (a folder per run of the game).
    void set_record_root(const std::filesystem::path& root, const Recorder::Options& options);
    /// Makes the folder of this run's recording, if it is not there yet.
    bool start_recording(std::string& error);
    /// Takes a snapshot of the process now; the first one starts a recording.
    bool snapshot(const std::string& label, Recorder::Result& out, std::string& error);
    /// The folder of the recording in progress (empty before the first snapshot).
    std::filesystem::path record_dir() const;
    size_t snapshots_taken() const;

    /// Reads from a recording from now on, starting at its first snapshot.
    bool open_session(const std::filesystem::path& dir, std::string& error);

    /// A mod's DLL that `load` brought into the process.
    struct LoadedMod {
        std::string name;                // the file name it is known by: "VodkaShop.dll"
        std::filesystem::path original;  // the file `load` was given; a build may overwrite it
        std::filesystem::path shadow;    // the copy of it that is mapped
        std::filesystem::path data;      // the folder the mod was told is its own
        uintptr_t base = 0;              // where it is mapped (its module handle)
    };
    /// Where `load` puts its copies (the probe's own folder; never the
    /// layer's mods folder, where a copy left behind would be loaded as a mod
    /// by the next game). Copies an earlier run left there are removed.
    /// Without this they go to the user's temporary folder.
    void set_shadow_dir(const std::filesystem::path& dir);
    /// What `load` brought in and `unload` has not taken out. They stay
    /// loaded when the probe goes away: unloading is always asked for.
    const std::vector<LoadedMod>& loaded_mods() const { return loaded_; }

    /// Runs one command line and returns what it printed.
    std::string run(const std::string& line);

    /// The addresses the last `scan` / `next` left (tests).
    const PageVector<uintptr_t>& hits() const { return hits_; }

private:
    struct Type {
        const char* name;
        size_t size;
        bool is_float;
        bool is_signed;
    };
    /// What a `scan` or `next` looks for.
    struct Want {
        enum class Kind { Exact, Range, Same, Changed, Up, Down } kind = Kind::Exact;
        uint64_t bits = 0;
        double lo = 0, hi = 0;
    };

    static const Type* type_named(const std::string& name);
    static double as_number(const Type& type, uint64_t bits);
    static std::string show(const Type& type, uint64_t bits);
    static bool parse_want(const Type& type, const std::string& text, bool first, Want& out, std::string& error);
    static bool matches(const Type& type, const Want& want, uint64_t now, uint64_t before);

    bool address_of(const std::string& text, uint64_t& out, std::string& error) const;
    std::string where(uintptr_t address) const;
    bool ours(uintptr_t begin, size_t size) const;
    bool snapshots_of(const std::string& list, std::vector<const Snapshot*>& out, std::string& error) const;

    template <class F>
    size_t read_region(const Region& region, size_t overlap, F&& f);

    std::string cmd_info() const;
    std::string cmd_windows() const;
    std::string cmd_bytes(const std::vector<std::string>& a) const;
    std::string cmd_read(const std::vector<std::string>& a) const;
    std::string cmd_text(const std::vector<std::string>& a) const;
    std::string cmd_region(const std::vector<std::string>& a) const;
    std::string cmd_watch(const std::vector<std::string>& a) const;
    std::string cmd_scan(const std::vector<std::string>& a);
    std::string cmd_next(const std::vector<std::string>& a);
    std::string cmd_hits(const std::vector<std::string>& a) const;
    std::string cmd_chain(const std::vector<std::string>& a);
    std::string cmd_pattern(const std::vector<std::string>& a);
    std::string cmd_xref(const std::vector<std::string>& a);
    std::string cmd_find(const std::vector<std::string>& a, const std::string& rest);
    std::string cmd_snap(const std::string& label);
    std::string cmd_snaps() const;
    std::string cmd_use(const std::vector<std::string>& a);
    std::string cmd_flag(const std::vector<std::string>& a);
    std::string cmd_seq(const std::vector<std::string>& a);
    std::string cmd_write(const std::vector<std::string>& a);
    std::string cmd_write_bytes(const std::vector<std::string>& a);
    std::string cmd_copy(const std::vector<std::string>& a);
    std::string cmd_alloc(const std::vector<std::string>& a);
    /// `bp`: hardware watchpoints (watchpoint.cpp).
    std::string cmd_watchpoint(const std::vector<std::string>& a);
    std::string cmd_load(const std::vector<std::string>& a);
    std::string cmd_unload(const std::vector<std::string>& a);
    std::string cmd_reload(const std::vector<std::string>& a);
    std::string cmd_loaded();
    /// Stops and unloads the mod known by `name`; what happened goes to
    /// `out`. False when it is still loaded afterwards.
    bool unload_mod(const std::string& name, std::string& out);
    LoadedMod* find_loaded(const std::string& name);

    std::filesystem::path shadow_dir_;
    std::vector<LoadedMod> loaded_;
    unsigned loads_ = 0;  // numbers the copies

    std::optional<vmod::Title> title_;
    bool writing_ = false;
    /// What is read: the process, or the snapshot in use.
    const Memory* memory_;
    std::shared_ptr<Session> session_;
    size_t current_ = 0;
    std::filesystem::path record_root_;
    Recorder::Options record_options_;
    std::unique_ptr<Recorder> recorder_;
    const Type* scan_type_ = nullptr;
    PageVector<uintptr_t> hits_;
    PageVector<uint64_t> last_;
    /// One buffer of our own that memory is copied into, never the title's.
    uint8_t* buffer_ = nullptr;
};

}  // namespace probe
