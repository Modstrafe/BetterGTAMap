#include "handlers.h"

#include <cstring>
#include <map>

namespace handlers {

namespace native = vmod::native;

namespace {

/// The id in the block that the `js` after a handler's first compare leads to
/// (vmod/native.h describes it). `after`: the first byte behind the compare.
bool id_after(uintptr_t after, uint64_t& id) {
    uint8_t b[24] = {};
    if (!vmod::safe_read(after, b, sizeof b)) return false;
    for (size_t k = 0; k < 16; ++k) {
        uintptr_t target = 0;
        if (b[k] == 0x78) {
            target = after + k + 2 + static_cast<intptr_t>(static_cast<int8_t>(b[k + 1]));
        } else if (b[k] == 0x0F && b[k + 1] == 0x88) {
            int32_t rel = 0;
            std::memcpy(&rel, b + k + 2, 4);
            target = after + k + 6 + static_cast<intptr_t>(rel);
        } else {
            continue;
        }
        uint8_t block[24] = {};
        if (!vmod::safe_read(target, block, sizeof block)) continue;
        for (size_t n = 0; n < 14; ++n) {
            if ((block[n] == 0x48 || block[n] == 0x49) && block[n + 1] >= 0xB8 && block[n + 1] <= 0xBF) {
                std::memcpy(&id, block + n + 2, 8);
                return true;
            }
        }
    }
    return false;
}

}  // namespace

std::vector<native::Bound> find(const vmod::Title& title, const std::vector<native::Spec>& specs) {
    std::vector<native::Bound> found(specs.size());
    std::map<uint64_t, size_t> wanted;
    for (size_t i = 0; i < specs.size(); ++i) {
        found[i].spec = &specs[i];
        found[i].error = "not in this build of the game";
        wanted[specs[i].id] = i;
    }
    // cmp dword ptr [rcx+10h], 0: every handler has it behind its first pushes.
    const auto compare = vmod::parse_pattern("83 79 10 00");
    for (const uintptr_t at : vmod::scan_title(title, *compare, false, 1'000'000)) {
        uint64_t id = 0;
        if (!id_after(at + 4, id)) continue;
        const auto it = wanted.find(id);
        if (it == wanted.end()) continue;
        native::Bound& bound = found[it->second];
        // Functions start at multiples of 16.
        for (uintptr_t start = at & ~uintptr_t{15}; at - start <= 0x30; start -= 16) {
            const native::Shape shape = native::read_shape(start);
            uint8_t first = 0;
            const bool hooked = !shape.ok && vmod::safe_read(start, first) && first == 0xE9;
            if (!hooked && !(shape.ok && shape.id == id && start + shape.cmp_at == at)) continue;
            if (bound.address != 0) {
                bound.address = 0;
                bound.error = "there twice";
                wanted.erase(it);
            } else {
                bound.address = start;
                bound.steal = hooked ? 0 : shape.steal;
                bound.error.clear();
            }
            break;
        }
    }
    return found;
}

}  // namespace handlers
