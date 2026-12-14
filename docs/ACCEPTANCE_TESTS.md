# Acceptance tests

From vodka-mods on Windows with Rust, MinGW g++, Ninja and CMake available, run

```powershell
cargo test --locked --manifest-path editor/Cargo.toml
cargo test --locked --manifest-path editor/view3d/Cargo.toml
powershell.exe -NoProfile -File tools/test-property.ps1 -Visual
cargo build --release --locked --manifest-path editor/Cargo.toml
```

The test script creates a unique build-contract/run-* directory. It creates a Workshop yard, exports and imports it with the shipped catalog present, checks the target, and calls the runtime catalog loader. Expect one $4,500 property with 11 props, one missing-cover warning and rejection of duplicate registration. Compare full.png and slice.png. The latter must hide terrain on one side while retaining added props. Confirm the synthetic label, legible connection status and unchanged project. Test artifacts are disposable after inspection.

## Manual acceptance still required

* Open Offline Studio, create a template, drag an object, undo and redo, choose a local cover, save and reopen. Check Solo prop, Labels, all slice axes and Reverse. Export and import into a second empty folder. Verify picture, price and placement. Retry the import and confirm the first copy remains unchanged.
* A–D require authorized geometry, real door and room discovery, collision and reversible access. E–G require native commerce, photographs, vehicle capability discovery, purchase and restart. H–J require a second installation, disable and restore, and interrupted connection and transaction recovery. Offline contract success covers only a portion of H and J.
* Before live tests record the build, installed mods, disposable profile location and backup hashes. Confirm primary saves cannot be targeted. Define cleanup and verify restoration. Stop on any unexpected persistent change.
