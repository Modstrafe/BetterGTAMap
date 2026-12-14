# Changelog

All notable changes. Versions are MapMaster GTA product versions (independent of GTA VI builds).

## [Unreleased]
### Added
- BC7 texture decode (DXGI 97/98/99), all 8 modes; tables sourced byte-exact from DirectXTex (MIT). Visually verified on authentic assets.
- Texture→mesh linkage investigation + tooling (`drawable-probe`, `shader-hash-probe`, `textured-export`, `cipher-probe`).
- Machine-readable requirements registry and auto-generated development dashboard (`dashboard/generate.js`).
- MapMaster GTA product identity; SECURITY.md, ROADMAP.md, backup script.

### Known blockers
- `MAT-02` world material-texture resolution: building/prop albedo dictionaries not located in accessible archives.
- `ARCH-03` per-file AES resource decryption (alg 17, 64-byte descriptor) not implemented.
- `INFRA-02` GitHub `map_masterGTA` repo pending authentication (owner action).
