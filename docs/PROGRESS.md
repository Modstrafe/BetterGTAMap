# Engineering log · 14 December 2026

Local baseline 8d697c6. No publication. No original game file edits or game launches.

* IMPLEMENTED — editor/src/package.rs and package/tests.rs, GUI and CLI property packages, isolated configuration and launcher, per-session preview opt-in, map provenance, label and isolation controls, GL clipping, long-path layout repair. Updated Cargo dependencies and lock, CMake, tests/property_contract.cpp and tools/test-property.ps1. No runtime DLL installed or replaced.
* UNIT TESTED — 87 original editor tests passed before changes. Final editor suite 93 passed, view3d 41 passed. The initial QA capture build failed on a private egui field. Switching to pixels() fixed it. Installed the Rust formatting component for the active toolchain.
* INTEGRATION TESTED — debug and optimized import to real C++ Catalog. Workshop package 2,928 bytes without a cover. One expected warning for the absent picture. No duplicate listing accepted.
* VERIFIED IN EDITOR — inspected actual eframe captures and corrected the connection status overlap. Local evidence is in build-contract/run-6bb0bc1f-ee10-4f61-b355-e9a2ab87a0be, including full.png, slice.png and yard.vodka. The release launcher opened Studio/Projects with nine synthetic tiles.
* BLOCKED — desktop input helper unavailable, no verified isolated game profile and no authorized authentic geometry feed. No human acceptance, in-game verification or full C++ regression run. Transaction durability remains unresolved.
* Next work starts at item 1 of IMPLEMENTATION_PLAN.md. See ACCEPTANCE_TESTS.md for repeatable offline verification.
