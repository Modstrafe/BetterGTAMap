#include "snapshot.h"

#include <algorithm>
#include <cstdio>
#include <cstring>
#include <new>

#include <windows.h>

#include <psapi.h>

#if defined(_MSC_VER)
#include <intrin.h>
#endif

#include "vmod/util.h"

namespace probe {

namespace fs = std::filesystem;

static_assert(sizeof(SnapHeader) == 264, "the snapshot header's layout is part of the file format");
static_assert(sizeof(SnapSection) == 40 && sizeof(SnapModule) == 128 && sizeof(SnapRegion) == 40,
              "the snapshot records' layout is part of the file format");

namespace {

constexpr char kMagic[8] = {'V', 'M', 'S', 'N', 'A', 'P', '1', 0};
constexpr uint32_t kVersion = 1;
constexpr size_t kChunkPages = 1024;    // 4 MB read at a time
constexpr size_t kPendingPages = 4096;  // 16 MB written at a time

const uint8_t kZeros[kPage] = {};

void put(char* field, size_t room, const std::string& text) {
    std::memset(field, 0, room);
    std::memcpy(field, text.data(), std::min(text.size(), room - 1));
}

std::string get(const char* field, size_t room) {
    size_t length = 0;
    while (length < room && field[length] != 0) ++length;
    return std::string(field, length);
}

std::string hexf(const char* pattern, unsigned long long a, unsigned long long b = 0) {
    char buffer[160];
    std::snprintf(buffer, sizeof buffer, pattern, a, b);
    return buffer;
}

inline uint64_t fold(uint64_t a, uint64_t b) {
#if defined(_MSC_VER)
    uint64_t high = 0;
    uint64_t low = _umul128(a, b, &high);
    return low ^ high;
#else
    __extension__ typedef unsigned __int128 wide;
    wide product = static_cast<wide>(a) * b;
    return static_cast<uint64_t>(product) ^ static_cast<uint64_t>(product >> 64);
#endif
}

bool all_zero(const uint8_t* page) {
    uint64_t word;
    std::memcpy(&word, page, 8);
    if (word != 0) return false;
    uint64_t any = 0;
    for (size_t k = 0; k < kPage; k += 8) {
        std::memcpy(&word, page + k, 8);
        any |= word;
    }
    return any == 0;
}

/// 96 bits that name a page's content. Not for anything that must resist
/// an attacker: only for telling pages apart.
void name_of(const uint8_t* page, uint64_t& h1, uint32_t& h2) {
    uint64_t a = 0x9E3779B97F4A7C15ull, b = 0xC2B2AE3D27D4EB4Full;
    for (size_t k = 0; k < kPage; k += 32) {
        uint64_t w[4];
        std::memcpy(w, page + k, 32);
        a = fold(w[0] ^ 0xA0761D6478BD642Full, w[1] ^ a);
        b = fold(w[2] ^ 0xE7037ED1A0B428DBull, w[3] ^ b);
    }
    h1 = fold(a ^ 0x8EBC6AF09C88C6E3ull, b ^ 0x589965CC75374CC3ull);
    h2 = static_cast<uint32_t>(fold(a + 0x1D8E4E27C47D124Full, b ^ 0xEB44ACCAB455D165ull) >> 20);
}

bool write_all(HANDLE file, const void* data, uint64_t size) {
    const uint8_t* at = static_cast<const uint8_t*>(data);
    while (size > 0) {
        DWORD piece = static_cast<DWORD>(std::min<uint64_t>(size, uint64_t{64} << 20));
        DWORD written = 0;
        if (!WriteFile(file, at, piece, &written, nullptr) || written == 0) return false;
        at += written;
        size -= written;
    }
    return true;
}

}  // namespace

// ---- Recorder ------------------------------------------------------------------

Recorder::Recorder() = default;

Recorder::~Recorder() {
    if (store_) {
        flush();
        CloseHandle(static_cast<HANDLE>(store_));
    }
    page_free(slots_);
    page_free(pending_);
    page_free(chunk_);
}

bool Recorder::open(const fs::path& dir, const Options& options, std::string& error) {
    if (store_) {
        error = "a recording is open already";
        return false;
    }
    std::error_code ec;
    fs::create_directories(dir, ec);
    HANDLE file = CreateFileW((dir / "pages.bin").c_str(), GENERIC_WRITE, FILE_SHARE_READ, nullptr, CREATE_NEW,
                              FILE_ATTRIBUTE_NORMAL | FILE_FLAG_SEQUENTIAL_SCAN, nullptr);
    if (file == INVALID_HANDLE_VALUE) {
        error = "pages.bin cannot be created in " + dir.string() + " (is there a recording already?)";
        return false;
    }
    size_t slots = 64;
    while (slots < options.first_slots && slots < (size_t{1} << 30)) slots *= 2;
    try {
        slots_ = static_cast<Slot*>(page_alloc(slots * sizeof(Slot)));
        pending_ = static_cast<uint8_t*>(page_alloc(kPendingPages * kPage));
        chunk_ = static_cast<uint8_t*>(page_alloc(kChunkPages * kPage));
    } catch (const std::bad_alloc&) {
        CloseHandle(file);
        page_free(slots_);
        page_free(pending_);
        page_free(chunk_);
        slots_ = nullptr;
        pending_ = chunk_ = nullptr;
        error = "no memory for the recorder";
        return false;
    }
    capacity_ = slots;
    used_ = 0;
    stored_ = 0;
    pending_pages_ = 0;
    broken_ = false;
    taken_ = 0;
    store_ = file;
    dir_ = dir;
    options_ = options;
    return true;
}

bool Recorder::flush() {
    if (pending_pages_ == 0) return !broken_;
    if (!broken_ && !write_all(static_cast<HANDLE>(store_), pending_, uint64_t{pending_pages_} * kPage)) broken_ = true;
    pending_pages_ = 0;
    return !broken_;
}

void Recorder::grow() {
    Slot* bigger = nullptr;
    try {
        bigger = static_cast<Slot*>(page_alloc(capacity_ * 2 * sizeof(Slot)));
    } catch (const std::bad_alloc&) {
        return;  // the table stays as it is; pages beyond it are stored without being looked up
    }
    const size_t mask = capacity_ * 2 - 1;
    for (size_t k = 0; k < capacity_; ++k) {
        if (slots_[k].page_plus1 == 0) continue;
        size_t at = static_cast<size_t>(slots_[k].h1) & mask;
        while (bigger[at].page_plus1 != 0) at = (at + 1) & mask;
        bigger[at] = slots_[k];
    }
    page_free(slots_);
    slots_ = bigger;
    capacity_ *= 2;
}

/// The page's entry for the page table; its content goes to the store if the
/// store does not have it yet.
uint64_t Recorder::intern(const uint8_t* page, Result& out) {
    if (all_zero(page)) {
        ++out.zero;
        return kPageZero;
    }
    uint64_t h1 = 0;
    uint32_t h2 = 0;
    name_of(page, h1, h2);
    const size_t mask = capacity_ - 1;
    size_t at = static_cast<size_t>(h1) & mask;
    while (slots_[at].page_plus1 != 0) {
        if (slots_[at].h1 == h1 && slots_[at].h2 == h2) {
            ++out.known;
            return uint64_t{slots_[at].page_plus1} - 1 + 2;
        }
        at = (at + 1) & mask;
    }
    if (broken_ || (stored_ + 1) * kPage > options_.max_store_bytes || stored_ >= 0xFFFF'FFF0ull) {
        ++out.missing;
        return kPageMissing;
    }
    std::memcpy(pending_ + pending_pages_ * kPage, page, kPage);
    ++pending_pages_;
    const uint64_t index = stored_++;
    if (used_ * 10 < capacity_ * 9) {
        slots_[at] = Slot{h1, h2, static_cast<uint32_t>(index + 1)};
        ++used_;
        if (used_ * 10 > capacity_ * 7) grow();
    }
    if (pending_pages_ == kPendingPages) flush();
    ++out.fresh;
    out.bytes_written += kPage;
    return index + 2;
}

bool Recorder::take(const std::string& name, const std::string& label, const std::optional<vmod::Title>& title,
                    Result& out, std::string& error) {
    out = Result{};
    if (!store_) {
        error = "no recording is open";
        return false;
    }
    if (name.empty() || name.find_first_of("\\/:*?\"<>|. ") != std::string::npos) {
        error = "a snapshot's name is letters, digits, - and _";
        return false;
    }
    const fs::path file = dir_ / (name + ".snap");
    std::error_code ec;
    if (fs::exists(file, ec)) {
        error = "there is a snapshot of that name already";
        return false;
    }
    ULARGE_INTEGER free_bytes{};
    if (GetDiskFreeSpaceExW(dir_.c_str(), &free_bytes, nullptr, nullptr) &&
        free_bytes.QuadPart < options_.min_free_bytes) {
        error = "too little room on the disk: " + std::to_string(free_bytes.QuadPart >> 30) + " GB free";
        return false;
    }
    const ULONGLONG started = GetTickCount64();
    FILETIME now{};
    GetSystemTimeAsFileTime(&now);

    // What there is: the writable memory, and the title's module whole.
    const NT_TIB* tib = reinterpret_cast<const NT_TIB*>(NtCurrentTeb());
    const uintptr_t stack_low = reinterpret_cast<uintptr_t>(tib->StackLimit);
    const uintptr_t stack_high = reinterpret_cast<uintptr_t>(tib->StackBase);
    PageVector<Region> all;
    PageVector<SnapRegion> regions;
    live_memory().regions(false, all);
    uint64_t pages = 0;
    for (const Region& r : all) {
        const bool of_title = title && title->contains(r.base);
        if (!of_title && !can_write(r.protect)) continue;
        if (own_pages(r.base, r.size)) continue;
        if (r.base < stack_high && stack_low < r.base + r.size) continue;  // this thread's own stack
        regions.push_back(SnapRegion{r.base, r.size, r.block, r.protect, r.type, pages});
        pages += r.size / kPage;
    }
    PageVector<uint64_t> table(static_cast<size_t>(pages));

    size_t entry = 0;
    for (const SnapRegion& r : regions) {
        const size_t region_pages = static_cast<size_t>(r.size / kPage);
        size_t page = 0;
        while (page < region_pages) {
            const size_t want = std::min(kChunkPages, region_pages - page);
            const size_t got =
                live_memory().read(static_cast<uintptr_t>(r.base + page * kPage), chunk_, want * kPage) / kPage;
            for (size_t k = 0; k < got; ++k) table[entry++] = intern(chunk_ + k * kPage, out);
            page += got;
            if (got < want) {
                // The page after the last one read cannot be read: over it.
                table[entry++] = kPageMissing;
                ++out.missing;
                ++page;
            }
        }
    }
    flush();
    out.pages = pages;
    out.regions = regions.size();

    // The snapshot's own file: header, sections, modules, regions, page table.
    std::vector<SnapSection> sections;
    if (title) {
        for (const vmod::Section& s : title->sections) {
            SnapSection record{s.begin, s.size, s.executable ? 1u : 0u, {}};
            put(record.name, sizeof record.name, s.name);
            sections.push_back(record);
        }
    }
    std::vector<SnapModule> modules;
    {
        HMODULE list[1024];
        DWORD bytes = 0;
        if (EnumProcessModules(GetCurrentProcess(), list, sizeof list, &bytes)) {
            const size_t count = std::min<size_t>(bytes / sizeof(HMODULE), 1024);
            for (size_t k = 0; k < count; ++k) {
                wchar_t path[MAX_PATH];
                MODULEINFO info{};
                if (!GetModuleFileNameW(list[k], path, MAX_PATH)) continue;
                GetModuleInformation(GetCurrentProcess(), list[k], &info, sizeof info);
                SnapModule record{reinterpret_cast<uintptr_t>(list[k]), info.SizeOfImage, {}};
                put(record.name, sizeof record.name, fs::path(path).filename().string());
                modules.push_back(record);
            }
        }
    }
    SnapHeader header{};
    std::memcpy(header.magic, kMagic, sizeof kMagic);
    header.version = kVersion;
    header.header_bytes = sizeof(SnapHeader);
    header.time = (uint64_t{now.dwHighDateTime} << 32) | now.dwLowDateTime;
    header.title_base = title ? title->base : 0;
    header.title_size = title ? title->size : 0;
    header.section_count = static_cast<uint32_t>(sections.size());
    header.module_count = static_cast<uint32_t>(modules.size());
    header.region_count = static_cast<uint32_t>(regions.size());
    header.page_count = pages;
    header.stored_pages = stored_;
    put(header.build, sizeof header.build, title ? title->build : std::string());
    put(header.label, sizeof header.label, label);

    const fs::path pending = dir_ / (name + ".snap.tmp");
    HANDLE snap =
        CreateFileW(pending.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    bool ok = snap != INVALID_HANDLE_VALUE;
    if (ok) {
        ok = write_all(snap, &header, sizeof header) &&
             write_all(snap, sections.data(), sections.size() * sizeof(SnapSection)) &&
             write_all(snap, modules.data(), modules.size() * sizeof(SnapModule)) &&
             write_all(snap, regions.data(), regions.size() * sizeof(SnapRegion)) &&
             write_all(snap, table.data(), table.size() * sizeof(uint64_t));
        CloseHandle(snap);
    }
    if (ok) ok = MoveFileExW(pending.c_str(), file.c_str(), MOVEFILE_REPLACE_EXISTING) != 0;
    if (!ok) {
        DeleteFileW(pending.c_str());
        error = "the snapshot could not be written to " + file.string();
        return false;
    }
    out.file = file;
    out.ms = static_cast<unsigned>(GetTickCount64() - started);
    ++taken_;
    if (broken_) {
        error = "pages.bin could not be written (is the disk full?): this snapshot is incomplete";
        return false;
    }
    return true;
}

// ---- MappedFile ----------------------------------------------------------------

MappedFile::~MappedFile() {
    if (data_) UnmapViewOfFile(data_);
    if (mapping_) CloseHandle(static_cast<HANDLE>(mapping_));
    if (file_) CloseHandle(static_cast<HANDLE>(file_));
}

bool MappedFile::open(const fs::path& file) {
    HANDLE handle = CreateFileW(file.c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr, OPEN_EXISTING,
                                FILE_ATTRIBUTE_NORMAL, nullptr);
    if (handle == INVALID_HANDLE_VALUE) return false;
    file_ = handle;
    LARGE_INTEGER size{};
    if (!GetFileSizeEx(handle, &size)) return false;
    size_ = static_cast<uint64_t>(size.QuadPart);
    if (size_ == 0) return true;  // nothing in it, which a store of zero pages is
    mapping_ = CreateFileMappingW(handle, nullptr, PAGE_READONLY, 0, 0, nullptr);
    if (!mapping_) return false;
    data_ = static_cast<const uint8_t*>(MapViewOfFile(static_cast<HANDLE>(mapping_), FILE_MAP_READ, 0, 0, 0));
    return data_ != nullptr;
}

// ---- Snapshot ------------------------------------------------------------------

std::unique_ptr<Snapshot> Snapshot::open(const fs::path& file, std::shared_ptr<MappedFile> store, std::string& error) {
    auto snap = std::unique_ptr<Snapshot>(new Snapshot());
    if (!snap->file_.open(file) || snap->file_.size() < sizeof(SnapHeader)) {
        error = file.filename().string() + ": cannot be opened";
        return nullptr;
    }
    const uint8_t* data = snap->file_.data();
    const SnapHeader* header = reinterpret_cast<const SnapHeader*>(data);
    if (std::memcmp(header->magic, kMagic, sizeof kMagic) != 0 || header->version != kVersion ||
        header->header_bytes != sizeof(SnapHeader)) {
        error = file.filename().string() + ": not a snapshot of this version";
        return nullptr;
    }
    const uint64_t need = sizeof(SnapHeader) + uint64_t{header->section_count} * sizeof(SnapSection) +
                          uint64_t{header->module_count} * sizeof(SnapModule) +
                          uint64_t{header->region_count} * sizeof(SnapRegion) + header->page_count * sizeof(uint64_t);
    if (snap->file_.size() < need) {
        error = file.filename().string() + ": cut short";
        return nullptr;
    }
    snap->header_ = header;
    snap->sections_ = reinterpret_cast<const SnapSection*>(data + sizeof(SnapHeader));
    snap->modules_ = reinterpret_cast<const SnapModule*>(snap->sections_ + header->section_count);
    snap->regions_ = reinterpret_cast<const SnapRegion*>(snap->modules_ + header->module_count);
    snap->table_ = reinterpret_cast<const uint64_t*>(snap->regions_ + header->region_count);
    snap->store_ = std::move(store);
    snap->name_ = file.stem().string();
    return snap;
}

std::string Snapshot::label() const { return get(header_->label, sizeof header_->label); }

std::optional<vmod::Title> Snapshot::title() const {
    if (header_->title_base == 0) return std::nullopt;
    vmod::Title title;
    title.base = static_cast<uintptr_t>(header_->title_base);
    title.size = static_cast<size_t>(header_->title_size);
    title.build = get(header_->build, sizeof header_->build);
    for (uint32_t k = 0; k < header_->section_count; ++k) {
        vmod::Section s;
        s.name = get(sections_[k].name, sizeof sections_[k].name);
        s.begin = static_cast<uintptr_t>(sections_[k].begin);
        s.size = static_cast<size_t>(sections_[k].size);
        s.executable = sections_[k].executable != 0;
        title.sections.push_back(std::move(s));
    }
    return title;
}

const SnapRegion* Snapshot::region_of(uintptr_t address) const {
    if (last_ && address >= last_->base && address - last_->base < last_->size) return last_;
    const SnapRegion* begin = regions_;
    const SnapRegion* end = regions_ + header_->region_count;
    const SnapRegion* after =
        std::upper_bound(begin, end, address, [](uintptr_t a, const SnapRegion& r) { return a < r.base; });
    if (after == begin) return nullptr;
    const SnapRegion* r = after - 1;
    if (address - r->base >= r->size) return nullptr;
    last_ = r;
    return r;
}

uint64_t Snapshot::page_id(uintptr_t address) const {
    const SnapRegion* r = region_of(address);
    if (!r) return kPageNone;
    return table_[r->first_page + (address - r->base) / kPage];
}

const uint8_t* Snapshot::page(uint64_t id) const {
    if (id == kPageZero) return kZeros;
    if (id == kPageMissing || id == kPageNone || !store_ || !store_->data()) return nullptr;
    const uint64_t index = id - 2;
    if ((index + 1) * kPage > store_->size()) return nullptr;
    return store_->data() + index * kPage;
}

size_t Snapshot::read(uintptr_t address, void* out, size_t size) const {
    size_t done = 0;
    while (done < size) {
        const uintptr_t at = address + done;
        const uint8_t* content = page(page_id(at));
        if (!content) break;
        const size_t in_page = at & (kPage - 1);
        const size_t n = std::min(size - done, kPage - in_page);
        std::memcpy(static_cast<uint8_t*>(out) + done, content + in_page, n);
        done += n;
    }
    return done;
}

void Snapshot::regions(bool writable_only, PageVector<Region>& out) const {
    for (uint32_t k = 0; k < header_->region_count; ++k) {
        const SnapRegion& r = regions_[k];
        if (writable_only && !can_write(r.protect)) continue;
        out.push_back(Region{static_cast<uintptr_t>(r.base), static_cast<size_t>(r.size), r.protect, r.type,
                             static_cast<uintptr_t>(r.block)});
    }
}

bool Snapshot::region_at(uintptr_t address, Region& out) const {
    const SnapRegion* r = region_of(address);
    if (!r) return false;
    out = Region{static_cast<uintptr_t>(r->base), static_cast<size_t>(r->size), r->protect, r->type,
                 static_cast<uintptr_t>(r->block)};
    return true;
}

std::string Snapshot::where(uintptr_t address) const {
    const SnapRegion* r = region_of(address);
    std::string module;
    for (uint32_t k = 0; k < header_->module_count; ++k) {
        if (address >= modules_[k].base && address - modules_[k].base < modules_[k].size) {
            module = get(modules_[k].name, sizeof modules_[k].name) + hexf("+0x%llx", address - modules_[k].base);
        }
    }
    if (!r) return module.empty() ? "not in the snapshot" : module + " (not in the snapshot)";
    if (!module.empty()) return module;
    return std::string(r->type == MEM_MAPPED  ? "mapped"
                       : r->type == MEM_IMAGE ? "image"
                                              : "heap") +
           hexf(", block 0x%llX+0x%llx", r->block, address - r->block);
}

std::string Snapshot::modules() const {
    std::string out;
    for (uint32_t k = 0; k < header_->module_count; ++k) {
        out += hexf("0x%012llX  %9llu  ", modules_[k].base, modules_[k].size) +
               get(modules_[k].name, sizeof modules_[k].name) + "\n";
    }
    return out;
}

// ---- Session -------------------------------------------------------------------

std::shared_ptr<Session> Session::open(const fs::path& dir, std::string& error) {
    auto store = std::make_shared<MappedFile>();
    if (!store->open(dir / "pages.bin")) {
        error = "no pages.bin in " + dir.string() + ": not a recording";
        return nullptr;
    }
    std::vector<fs::path> files;
    std::error_code ec;
    for (const auto& entry : fs::directory_iterator(dir, ec)) {
        if (entry.path().extension() == ".snap") files.push_back(entry.path());
    }
    std::sort(files.begin(), files.end());
    auto session = std::make_shared<Session>();
    session->dir_ = dir;
    std::string problems;
    for (const fs::path& file : files) {
        std::string why;
        if (auto snap = Snapshot::open(file, store, why)) {
            session->snapshots_.push_back(std::move(snap));
        } else {
            problems += why + "; ";
        }
    }
    if (session->snapshots_.empty()) {
        error = problems.empty() ? "no snapshots in " + dir.string() : problems;
        return nullptr;
    }
    return session;
}

std::optional<size_t> Session::find(const std::string& text) const {
    for (size_t k = 0; k < snapshots_.size(); ++k) {
        if (snapshots_[k]->name() == text) return k;
    }
    auto number = vmod::parse_int(text);
    if (number && *number >= 1 && static_cast<size_t>(*number) <= snapshots_.size()) {
        return static_cast<size_t>(*number - 1);
    }
    return std::nullopt;
}

}  // namespace probe
