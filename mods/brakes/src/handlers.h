// The game's script commands that this mod needs, found by their id.
//
// vmod/native.h keeps the addresses of one build. Here a handler is looked up
// by the id its own code carries, so no address is written down and another
// build of the game works as long as it keeps the ids.
#pragma once

#include <cstdint>
#include <string>
#include <vector>

#include "vmod/native.h"
#include "vmod/title.h"

namespace handlers {

/// Every handler of `specs` in the title's code, in the same order. One that
/// is missing, or is there twice, comes back with the reason. `rva` and
/// `first_bytes` of the specs are not used.
///
/// A handler another mod has hooked can still be called, through that hook,
/// but must not be hooked again: its `steal` is 0.
std::vector<vmod::native::Bound> find(const vmod::Title& title, const std::vector<vmod::native::Spec>& specs);

}  // namespace handlers
