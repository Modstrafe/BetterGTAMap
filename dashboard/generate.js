#!/usr/bin/env node
/*
 * MapMaster GTA — development dashboard generator.
 *
 * Single source of truth for product progress. Defines the requirements
 * registry with honest implementation/verification statuses and real metrics,
 * writes the machine-readable JSON under docs/, and renders a standalone HTML
 * dashboard under dashboard/. Progress is computed from the registry by the
 * documented methodology below — never invented.
 *
 * Run: node dashboard/generate.js   (from the repo root)
 */
'use strict';
const fs = require('fs');
const path = require('path');
const ROOT = path.resolve(__dirname, '..');

// Status vocabulary (ordered weakest -> strongest). Implementation and
// verification are tracked separately, per the master directive.
const IMPL = ['not_started', 'not_implemented', 'partial', 'implemented'];
const VERIFY = [
  'none', 'unit_tested', 'integration_tested', 'verified_in_reader',
  'visually_verified', 'offscreen_verified', 'verified_in_editor',
  'verified_in_game', 'human_accepted',
];
// Weight of each verification level toward "verified completion" (0..1).
const VERIFY_WEIGHT = {
  none: 0.0, unit_tested: 0.4, integration_tested: 0.55,
  verified_in_reader: 0.6, visually_verified: 0.7, offscreen_verified: 0.75,
  verified_in_editor: 0.85, verified_in_game: 0.95, human_accepted: 1.0,
};
const IMPL_WEIGHT = { not_started: 0.0, not_implemented: 0.0, partial: 0.5, implemented: 1.0 };
const PRIORITY_WEIGHT = { critical: 3, high: 2, medium: 1, low: 0.5 };

// Requirements registry. Each entry: id, module, desc, priority,
// impl, verify, evidence[], blockers[], updated.
const TODAY = new Date().toISOString().slice(0, 10);
const R = (id, module, desc, priority, impl, verify, evidence = [], blockers = []) =>
  ({ id, module, desc, priority, impl, verify, evidence, blockers });

const requirements = [
  // --- Asset pipeline (reader) ---
  R('ARCH-01', 'archive', 'RPF9 header + TOC decrypt (game block cipher)', 'critical', 'implemented', 'verified_in_reader',
    ['appdata0/script/shaders decode byte-exact; all 12 archives inventory plausibly']),
  R('ARCH-02', 'archive', 'Nested archive recursion + resource extraction (DEFLATE, chunk fmt 2/3/4)', 'critical', 'implemented', 'verified_in_reader',
    ['400/400 levels.rpf resources decompress to exact size']),
  R('ARCH-03', 'archive', 'Per-file AES resource decryption', 'high', 'not_implemented', 'none', [],
    ['Per-file cipher descriptor is 64 bytes, alg=17; naive CBC+key_id fails (0/11). Needs the game resource-decrypt routine analysed. Note: packs.rpf is mostly UNciphered scenario data (type 93 PSIN), so this is lower priority than first thought.']),
  R('GEOM-01', 'geometry', 'Drawable (.zdr) -> compact triangle mesh (positions, normals, indices)', 'critical', 'implemented', 'verified_in_reader',
    ['200 levels.rpf drawables: 2.27M verts, 3.44M tris; positions inside stored bbox; meshlet self-check 7770/7770']),
  R('GEOM-02', 'geometry', 'Mesh UV (texture coordinate) decode (slot 28)', 'high', 'implemented', 'verified_in_reader',
    ['141/200 drawables within +/-16 UV tiling range']),
  R('GEOM-03', 'geometry', 'Other model carriers (.zdd/.zft/.zvert)', 'medium', 'not_started', 'none'),
  // --- Texture decode ---
  R('TEX-01', 'texture', 'Texture dictionary (.ztd) parse + mip-layout verify', 'critical', 'implemented', 'verified_in_reader',
    ['2364/2629 textures.rpf account for exact stored bytes']),
  R('TEX-02', 'texture', 'Gfx10 de-tiling + decode RGBA8/BGRA8/BC1/BC3/BC4/BC5', 'critical', 'implemented', 'visually_verified',
    ['Real BC1 character art, BC3 gauge, BC5 normal map decoded and viewed']),
  R('TEX-03', 'texture', 'BC7 decode (DXGI 97/98/99), all 8 modes', 'critical', 'implemented', 'visually_verified',
    ['Tables parsed byte-exact from DirectXTex (MIT); 5 unit tests; real 4096x1024 "Vice city" BC7 viewed']),
  R('TEX-04', 'texture', 'BC6H decode (DXGI 94/95/96, HDR, all 14 modes)', 'medium', 'implemented', 'visually_verified',
    ['Tables (DESC/INFO/MODE_TO_INFO) parsed byte-exact from DirectXTex (MIT); 6 unit tests; real 128x128 BC6H_UF16 (DXGI 95) HDR env map from textures.rpf decoded + viewed (smoothness 0.36); 739 BC6H in textures.rpf; tonemapped preview path']),
  R('TEX-05', 'texture', 'Smaller mip levels + volume/array textures', 'low', 'not_started', 'none'),
  // --- Material / linkage ---
  R('MAT-01', 'material', 'Cross-archive texture name-hash linkage (mechanism)', 'critical', 'implemented', 'visually_verified',
    ['Demonstrated end-to-end. World drawables reference shared textures in textures.rpf by global name-hash: core_restofworld 55/60 and story000 drawables resolve against textures.rpf (1972 distinct hashes). textured-export pre-indexes textures.rpf, resolves a drawable\'s referenced diffuse hash, decodes it, and writes OBJ+MTL+PNG. Verified: a 21244-vertex story000 main-world drawable paired with its 2048x1024 BC7 diffuse (clean decode).']),
  R('MAT-02', 'material', 'World material texture resolution (locate + decode)', 'critical', 'implemented', 'visually_verified',
    ['LOCATED + DECODED. World material textures live in the streaming pack archives pack/*.rpf. core_restofworld.rpf: 145 texture dicts, 217 textures, 99 albedo-sized colour BCn (146 BC1 up to 2048x2048, 31 BC3, 26 BC7), all tile-mode 5. Real 2048x2048 BC1 and 1024x1024 BC7 character/material atlases de-tiled + decoded + viewed (sharp coherent detail). See MAT-05 for the two fixes that unblocked decode.',
     'Persistent texture index (Cycle 27, VERIFIED IN READER): reader tex-index builds a resumable, idempotent on-disk .mmtexidx (numeric hashes + absolute resource offset + chunk framing + dict slot; no names/keys/pixels) and tex-decode decodes ANY texture by hash with random access and no keys (only the TOC is encrypted). Decoded an authentic 2560x1440 BC7 image from textures.rpf straight by hash. region-scene now consults the prebuilt indices and attaches each drawable\'s largest referenced colour texture, filtered to >=64px so a 4x4 engine-default placeholder is never shown as authentic.',
     'Texture storage mapped by archive (Cycle 27): type-5 dicts live in pack/ (core_restofworld = 145 dicts, decodable). BUT the MAIN-WORLD albedo store is NOT type-5 - levels.rpf has only 9 distinct type-5 hashes; pack/story000 (20GB) and packs.rpf have NO type-5, only large type-4/type-67/type-78 resources (story000 type-67 ~1.5GB) that parse_dictionary does not decode. The resolved billboard/prop placement regions reference this non-type-5 store, so index resolution of them yields only small generic textures. OPEN RE: decode the type-4/67 header + parse the drawable shader-group texture slot for the exact diffuse hash.']),
  R('MAT-05', 'material', 'Decode streaming-pack world textures', 'critical', 'implemented', 'visually_verified',
    ['Two fixes: (1) the exact mip-layout gate (layout_matches, 0/217 on pack textures) was too strict - streaming textures pad each mip to a tile boundary so stored elements exceed the exact mip sum; added TextureHeader::decodable() = stored block >= mip chain, level 0 stored last; (2) fixed a usize::MAX overflow in ResourceMap::slice_to_end that wrongly reported 0 available pixel bytes. Default texture-png path now decodes pack textures (BC1/BC3/BC7) without any override. 2 regression unit tests added; 28 passing.']),
  R('MAT-03', 'material', 'Shader->material association, multiple materials per model', 'high', 'partial', 'verified_in_reader', [],
    ['Binding is by GLOBAL texture name-hash resolved at load, cross-archive. Shader-group structure (shader-dump): shader-pointer array at sg+0x08 and/or sg+0x10, shader count packed at sg+0x18 (u16+u16). Shaders hold NO resolvable texture pointers (scanned 0x100 bytes of each shader, 0 texture-header hits) because textures are separate type-5 resources with independent memory maps - a direct pointer could not resolve. levels.rpf drawables carry the referenced textures\' name-hashes inline near the shader group and 36/60 match textures.rpf (MAT-01, 449 matches). core_restofworld drawables match 0 of this pack\'s own 113 dictionary hashes, i.e. they reference shared/global textures from other archives, not region-local ones. End-to-end whole-mesh pairing now works (textured-export resolves a drawable\'s largest referenced colour texture and applies it to the mesh). Remaining for full per-geometry materials: (1) locate the shader texture-parameter name-hash slot inside the shader object; (2) build a global hash->texture index across all archives; (3) map geometry->shader index for per-geometry pairing. Added shader-dump + tex-dump diagnostics.']),
  R('MAT-04', 'material', 'Normal maps, transparency, material properties', 'high', 'not_started', 'none'),
  R('REND-01', 'rendering', 'Textured mesh render (OBJ+MTL+PNG export of mesh with UVs)', 'high', 'implemented', 'visually_verified',
    ['textured-export emits a complete OBJ (positions+normals+UVs) + MTL (map_Kd) + decoded diffuse PNG, with the diffuse resolved from the drawable\'s own referenced name-hash (authored, not guessed). Verified on a real story000 main-world drawable: 21244 verts / 21244 UVs / 23035 faces, diffuse = 2048x1024 BC7 from textures.rpf, clean decode. Single-shader drawables give a true 1:1 material; multi-shader models take the largest referenced colour texture whole-mesh (per-geometry split is MAT-03). Correct per-texture pixel bounding (tex_pixels: span runs to the next texture pointer) fixed an overshoot that noised multi-texture-dictionary decodes.']),
  R('REND-02', 'rendering', 'GPU rendering in MapMaster Studio viewport', 'critical', 'partial', 'verified_in_editor',
    ['view3d eframe/egui+glow viewport exists; consumes OBJ via MeshData::from_obj',
     'MeshData carries per-vertex texture coordinates (from_obj parses vt and a/t/n, dedupes by (pos,uv,normal), flips OBJ v to top-left). Plus mesh::textured_floats/TEXTURED_FLOATS (CPU vertex packing), a dependency-free TextureData (RGBA8 + validate) with a first-party .mmtx container (to_mmtx/from_mmtx), an mtl map_Kd parser, and TexturedModel::load that assembles OBJ+MTL+.mmtx into mesh+texture. Unit tested (view3d 54).',
     'INTEGRATION TESTED on authentic data: textured-export now also writes a .mmtx sidecar; a real GTA VI drawable (model.obj+model.mtl+tex_00e60030.mmtx, 1024x512) loaded through TexturedModel::load -> 2037 verts / 3246 tris / 2037 UVs + a 1024x512 texture (exact 2097152 bytes), no window.',
     'GL textured-draw path IMPLEMENTED (not yet visually verified - needs a window): MeshInstance/MeshDraw carry an optional TextureData; the solid shader gained a_uv/v_uv + a u_tex sampler + a u_textured flag (TEX macro maps texture/texture2D per GLSL interface); GpuMesh::new_textured uploads the RGBA8 texture and the 11-float layout; sync_meshes builds a textured mesh only when the texture validates and every vertex has a UV; draw binds the texture on unit 0. Strictly additive and opt-in - untextured meshes render exactly as before. Builds clean; full suite green (view3d 53, editor 108). Visual confirmation of on-screen textures is the one remaining step and is window-gated.',
     'Authentic .mmscene INTO the live viewport (Cycle 27, UNIT TESTED): editor::worldscene loads a neutral .mmscene into the renderer\'s OWN scene types (MeshInstance/MeshData/TextureData - flat per-face normals generated, UVs kept, region recentred), 3 unit tests. VODKA_WORLD_SCENE makes the editor draw an authentic region through the SAME glow renderer as the map tiles (the interactive path the software rasteriser does not exercise). `VodkaEdit --scene-info <in.mmscene>` loads + validates a scene through those types headlessly: the authentic billboard/prop region = 5 instances, all valid and renderer-ready. On-screen VERIFIED IN EDITOR is window-gated (maintainer runs it).']),
  R('REND-03', 'rendering', 'Offscreen/headless render for automated verification', 'high', 'partial', 'visually_verified',
    ['IMPLEMENTED: editor::worldmap::region_topdown renders a world region to a top-down PNG on the CPU - no GL context, no window (image crate). `VodkaEdit --world-region <csv> [x y r] [out.png]` writes it; 4 unit tests',
     'VERIFIED IN EDITOR + VISUALLY VERIFIED: the 94,475-entity world rendered to a 1600x1600 PNG shows coherent clusters, linear street/building rows and empty voids (not noise) - offscreen visual verification corroborating the WORLD-02 4-angle position validation',
     'True 3D perspective offscreen raster (Cycle 26, VERIFIED IN EDITOR, 6 unit tests): editor::sceneraster is a software, perspective, z-buffered, textured/shaded triangle rasteriser (no GL, no window; image crate) consuming a neutral .mmscene (world-space geometry + UVs + indices + decoded RGBA, no asset names/keys). `VodkaEdit --render-scene <in.mmscene> <out.png> [size] [solo=N]`. Kept as a supplementary diagnostic tool. Cycle 30 adds a visual-regression guard over a clearly SYNTHETIC cube fixture (docs/TESTING.md): byte-for-byte render determinism + a coarse 8x8 occupancy silhouette (centred solid, clear frame corners) + a solo out-of-range guard - catches any projection/framing/cull/z-buffer regression in the diagnostic path',
     'HEADLESS GPU PATH (Cycle 29, OFFSCREEN VISUALLY VERIFIED): genuine windowless OpenGL render through the PRODUCTION glow renderer (same shaders/materials/scene pipeline as the live viewport), NOT the software rasteriser. view3d::render_offscreen (colour-tex + depth FBO, reuses Renderer/frame::build/MeshCache, reads pixels back) + editor::headless (glutin WGL 3.3, hardware-accelerated config, a hidden never-shown helper window for WGL init + a window surface; renders to the off-screen FBO). `VodkaEdit --render-scene-gl <in.mmscene> <out.png> [size]`. VERIFIED on the real machine: hardware context "3.3.0 NVIDIA / RTX 5060 Ti", 1024x1024 PNG of the authentic cached region through the real renderer (sky + grid + lit geometry), no window; GPU-gated integration test passes (marked #ignore so CI without a GPU stays green). Cycle 30c adds a GPU visual-regression test through the PRODUCTION renderer (not only the software rasteriser) over a clearly SYNTHETIC cube: asserts byte-for-byte render determinism across two passes and that the cube occludes the sky in the frame centre (differs from a geometry-free render through the same renderer/camera) - VERIFIED on the RTX 5060 Ti, windowless',
     'Open: the authentic region currently shown is the sparse +0x78 prop/rock subset (not representative buildings - see WORLD-02) and untextured (type-4/67 store - MAT-02); both are content blockers, not render-path blockers']),
  // --- World ---
  R('WORLD-01', 'world', 'Original world placement data (world-positioned BVH-drawable tiles: coords + AABB)', 'critical', 'implemented', 'verified_in_reader',
    ['PROVEN from the game code (Cycle 15): levels.rpf type 6 is registered by BvhDrawableStore/BvhFragmentStore = embedded BVH bounds over drawables = spatial/physics/visibility structure',
     'PROVEN from the bytes (Cycle 16): each type-6 resource header carries a world-space bounding sphere + AABB (radius @ +0x14; world x,y @ +0x20/+0x30/+0x40). The set of type-6 resources tiles the whole map, so type 6 is also the placement anchor',
     'Type 73 = MapDataStore/CMapData = the ENTITY PLACEMENT (Cycle 21 reliable parse, corrects Cycle 16): header read from bytes - 0DRP tag @ +0x10, streaming-extents AABB @ +0xf0, entities-extents AABB @ +0x110 (nested). mapdata-xform gates records on the entities-extents AABB and stride-locks the array: position @ record+0, 94,475 records / 3,882 resources, span X[-11900..4674] Y[-8448..10201]; stride 0x90 world-coords-validated. Correction: the Cycle-20 quaternion count (46,735) is ~99.7% false (only 142 inside the AABB). Type 74 = MapTypesStore archetype defs (same 0DRP shell). Type 6 = world bounds/BVH only (bvh-inner full-block scan decodes 0% geometry)',
     'Geometry layer (Cycle 17, VERIFIED IN READER): type 2 = plain drawables, 100% decodable with GEOM-01 (600 sampled -> 6.1M verts/8.7M tris), with ACTUAL vertex coords within +-32 m = LOCAL 64x64 m cells (placed archetype geometry, not pre-positioned). Type 6 decodes 0% as a plain drawable = a BvhDrawable header; its world AABB is the placement layer',
     'Store architecture (Cycle 19, Ghidra): the BvhDrawableStore vtable (40 fwAssetStore slots) is slot-pool management + GetSlotByHash (name-hash -> packed (module<<22)|slot). Stores are keyed by NAME HASH; the resource parser is NOT in the store vtable but in each resource datResource constructor (paging registry) = the next RE entry point for CMapData entity layout and the BvhDrawable header',
     'Open: resource-constructor layout for CMapData (positions/rotations/scales/archetype-hash) and BvhDrawable (geometry). See docs/world-format.md']),
  R('WORLD-02', 'world', 'Authentic world region reconstruction', 'critical', 'partial', 'verified_in_editor',
    ['Reader resolves a world AABB for 41678 of 41701 type-6 tiles (99.9%); placed world extent 19.4 x 20.6 km (X -10240..9126, Y -8704..11863, Z -7346..7761 m)',
     'Committed: view3d::world (parse_world_tiles/bounds/tiles_to_boxes, 6 unit tests) and editor::worldregion (WorldRegion load/focus/near/scene, 4 unit tests) build a view3d::Scene in scene space from a neutral cx,cy,cz,sx,sy,sz CSV (no asset names/keys)',
     'VERIFIED IN EDITOR: headless `VodkaEdit --world-region <tiles.csv> [x y r]` loads 41678 tiles, reports the extent, and a 3 km camera at the city centre streams 21410 tiles; peak memory 13 MB',
     'Entity placement parsed reliably (Cycle 21): type 73 (CMapData) header read from bytes - 0DRP tag @ +0x10, streaming-extents AABB @ +0xf0, entities-extents AABB @ +0x110. mapdata-xform gates each record on the entities-extents AABB and stride-locks the array: position @ record+0, 94,475 records in 3,882 resources, span X[-11900..4674] Y[-8448..10201]; stride 0x90 cross-validated by world-coords. The 94,475-record CSV streams through --world-region (grid 1,812 cells, 89,989 @ 4 km, LOD 88,000, 81 MB) and renders offscreen',
     'Correction: the Cycle-20 quaternion heuristic (46,735) is ~99.7% false positives - only 142 lie inside the engine entities-extents AABB. mapdata-xform supersedes it',
     'Archetype->drawable CONFIRMED (Cycle 23, VISUALLY VERIFIED): a type-74 archetype def is keyed by a name_hash64 at def+0x00 and carries a 64-bit drawable reference (both 32-bit halves are type-2 drawable-store keys) around def+0x40, duplicated across LOD slots; def stride ~0x114-0x2a0 B. Read directly from def bytes. The contiguous local-table model is refuted (2.0%)',
     'Entity->archetype PARTIAL + correction: Cycle 22 overstated this (95-100% was inflated by structural constants like 0x00010001/0xffff0000 that pass as hashes). After rejecting any value with a zero byte, clean small families still resolve ~100% (0x24->+0x20, 0x40->+0x04, 0x60->+0x1c) but the dominant 0x20 family (82k records) is diffuse and 0x90 exposes none. Per-entity archetype field located for several families, open for the two largest',
     'Real entity record layout (Cycle 24, VERIFIED IN READER): mapdata-hdr dumps a real stride-0x90 placement resource (AABB X[-696..-693] Y[6642..6645] Z[1.7..3.7]): position Vec3 @ record+0x00, a 64-bit archetype/drawable reference @ +0x3c (constant per resource; arch-link 52% into type-74), per-entity id @ +0x48, and a ROTATION QUATERNION @ ~+0x70 (rotation was previously UNKNOWN; scale likely 1.0,1.0 @ +0x1c). The stride-0x20 arch-link family is a red herring (degenerate unit AABB = normalized/interior data, not placements)',
     'Direct drawable reference confirmed + archetype route corrected (Cycle 26, VERIFIED IN READER): entity-ref2 tests full 64-bit name_hash64 membership per record offset. record+0x78 = a genuine full type-2 drawable name_hash64 (18.0%); type-74 archetype name_hash64 ~0% at every offset, which REFUTES the earlier "entity carries a type-74 def key at a fixed offset" model (+0x3c is not a def key). The entity->archetype link is a joaat/index into the CMapData header archetype table - the primary open RE problem and the route to building shells',
     'End-to-end authentic-geometry render (Cycle 26, VERIFIED IN READER + VERIFIED IN EDITOR): reader region-scene picks the densest real-placement CMapData region, resolves +0x78 -> type-2 drawable, decodes authentic geometry (positions/UVs/indices), bakes world position, and emits a neutral .mmscene; editor --render-scene rasterises it offscreen to a PNG showing solid authentic rock geometry at authentic world coordinates. First working archive->decode->scene->render chain',
     'NOT complete (WORLD-02 stays partial): (a) textures - world material textures live in a SEPARATE shared texture package, needs the authored shader->external-texture-hash link; (b) representative content - +0x78 is ~18% (terrain detail/props), building shells need the archetype route; (c) orientation/scale - packed rotation near record +0x60..+0x78 undecoded, baked identity. See docs/world-format.md',
     'Authentic scene into the live renderer + texture-store mapped (Cycle 27): editor::worldscene loads a region .mmscene into the renderer\'s own MeshInstance/MeshData/TextureData (3 unit tests); VODKA_WORLD_SCENE draws it in the same glow viewport as the map tiles; `VodkaEdit --scene-info` validates it headlessly (authentic region = 5 instances, all renderer-ready). Texture index (tex-index/tex-decode, VERIFIED IN READER by decode-by-hash) + index-based association are ready; the remaining textured-region blocker is decoding the main-world type-4/67 streaming-texture store (see MAT-02). On-screen VERIFIED IN EDITOR of the viewport is window-gated.']),
  R('WORLD-03', 'world', 'World streaming, spatial partitioning, LOD, instancing, culling', 'high', 'partial', 'verified_in_editor',
    ['editor::worldregion::TileGrid - a uniform spatial grid over the ~40k placed tiles; near-query cost scales with the view radius, not the tile count. grid.near matches brute-force at every tested radius (unit tested)',
     'WorldRegion::scene_lod builds a level-of-detail scene through the grid: full detail within a near radius, only large-footprint tiles out to a coarse radius, nothing beyond (unit tested)',
     'VERIFIED IN EDITOR: headless --world-region at the city centre (1500 m radius) streams 9967 tiles via the grid (7097 cells), LOD trims to 8543; editor::worldobj writes a wireframe OBJ for offscreen verification; 15 MB peak',
     'Cycle 31: meshes outside the view are skipped by their bounds (unit tested); textures have mipmaps. A loaded region is drawn at its true world position, not centred on the property',
     'Open: instancing (each instance still uploads its own copy of mesh and texture); wiring the grid-driven streaming set into the live viewport (window-gated)']),
  R('WORLD-04', 'world', 'Map scan (ground-height probe) overview', 'medium', 'implemented', 'verified_in_game',
    ['Whole map scanned 2026-12-14: 9762 tiles, 12.5x17.7 km (shape only, no textures)']),
  // --- Inspector ---
  R('INSP-01', 'inspector', 'Free camera, X-ray/wireframe/clipping/isolation/cross-section', 'high', 'implemented', 'verified_in_editor',
    ['view3d has cut plane, solo, label controls',
     'Cycle 31: "View" menu with X-ray (adjustable), wires over/only, hide walls / floors / ceilings, walkable tint, one storey only, all done in the production shaders. A GPU test compares the pictures of each mode on a SYNTHETIC house; --ui-check switches X-ray and "Hide walls" by clicking the real menu off screen and checks that the view changes. Cross-section lines and occupied cells of "Geometry inspection" are drawn in the view']),
  R('INSP-02', 'inspector', 'Hidden interior discovery + space classification', 'high', 'partial', 'integration_tested',
    ['Space-classification primitives IMPLEMENTED + UNIT TESTED in view3d::inspect (walkable-surface, 3D occupancy grid, vertical clearance/headroom, horizontal cross-section, box-vs-geometry placement test, point-in-mesh enclosure), 17 tests on synthetic fixtures',
     'INTEGRATED into MapMaster Studio (scene3d::GeomInspect + app.rs geom_inspect_ui): a "Geometry inspection" panel with a probe point, clearance/walk-slope/region controls, a "Known interior" flag and a colour-coded 5-state readout (confirmed interior / empty enclosed / obstructed / missing geometry / unknown) + measurements (triangles, walkable floor, occupancy %, enclosed volume, headroom). Analysis runs on demand over the live merged map/world meshes, region-bounded around the probe; a probe marker is drawn. Cross-module editor->view3d analyze path UNIT + INTEGRATION TESTED (3 editor tests). Missing data is classified MissingGeometry, never auto-interpreted as an empty interior',
     'Cycle 31: view3d::doorway says what is behind a door: depth grid over the opening, flood fill of the free space, then 384 rays from behind the door. Furnished / empty / hollow shell / obstructed / not enclosed / no data; missing geometry is never called empty. 10 tests on SYNTHETIC houses. Occupancy grids are now exact and bounded, the crop around a probe no longer drops big walls, and the analysis no longer runs on height-scan blocks',
     'Not yet run on an authentic building: the region decoded so far has no recognisable buildings in it. Interior DISCOVERY from the actual world still blocked on type-6 collision geometry decode (WORLD-03). Interactive VERIFIED IN EDITOR (seeing the overlay in the live GUI) pending window authorization']),
  R('INSP-03', 'inspector', 'Collision visualization', 'medium', 'partial', 'integration_tested',
    ['Analysis layer ready (view3d::inspect cross-section + occupancy over any mesh) and reachable from the editor Geometry-inspection panel (measurements readout); awaiting type-6 phBound collision-geometry decode to feed real collision geometry. Cross-section lines and occupied cells are drawn in the viewport since cycle 31. Collision is NOT the visual world geometry']),
  // --- Doors ---
  R('DOOR-01', 'doors', 'Door discovery + capability classification', 'high', 'partial', 'integration_tested',
    ['Cycle 31: a door or wall clicked in the 3D view is measured ("Inspect door"): form (leaf of its own / part of the building / open doorway / window / wide opening / plain surface / open area / no data), size, sill, heading, and the space behind. The result is stored with the door of the property, together with where it was measured, and is dropped when the door or place moves more than 5 cm',
     'What can be done with a door (leave / unlock / unlock and change / build an interior / replace) is derived from the measurement AND the capability table. No way to open a door of the game is proven, so every plan is "plan only" today',
     'The whole path - click the button, click the door, read the result, add it, save, read it back - passes through the real interface off screen (VodkaEdit --ui-check, tests/ui.rs) on a SYNTHETIC house. Open: an authentic building, and finding doors without a click']),
  R('DOOR-02', 'doors', 'Functional door unlocking (real player accessibility)', 'high', 'not_started', 'none'),
  // --- Interiors ---
  R('INT-01', 'interiors', 'Existing interior unlock without geometry change', 'high', 'not_started', 'none'),
  R('INT-02', 'interiors', 'Custom interior construction (rooms/floors/props/collision)', 'medium', 'partial', 'integration_tested',
    ['Validation primitives IMPLEMENTED + UNIT TESTED in view3d::inspect: point-in-mesh enclosure test, enclosed-volume (divergence theorem), box-vs-geometry placement test, vertical clearance',
     'The validation path is now reachable from the MapMaster Studio Geometry-inspection panel (placement/clearance/enclosure/volume readout for a probe), cross-module editor->view3d integration tested. Construction UI/pipeline (authoring rooms/floors/props) not yet built']),
  // --- Vehicles ---
  R('VEH-01', 'vehicles', 'Authentic vehicle rendering + browser', 'medium', 'not_started', 'none'),
  R('VEH-02', 'vehicles', 'Supported vehicle customization (verified in game)', 'medium', 'not_started', 'none'),
  // --- Photography ---
  R('PHOTO-01', 'photography', 'Integrated photography studio (offscreen + game renderer)', 'medium', 'partial', 'visually_verified',
    ['OFFSCREEN HALF done (Cycle 29): editor::photo renders a studio set of a scene through the PRODUCTION renderer (crate::headless), no window. Four framed angles (front / three-quarter / side / top), each auto-framed on the subject bounds. `VodkaEdit --photo <in.mmscene> <out_prefix> [size]` writes one PNG per angle. 3 unit tests on the pure camera/framing logic (GPU-free)',
     'VERIFIED on the real machine: four 768x768 studio photos of the authentic cached region rendered offscreen through the real glow renderer (top-down + three orbit views), no window',
     'Open: the in-game-renderer half (true engine materials/lighting) needs runtime integration; and richer studio controls (turntable, custom angle, background, lighting presets) are a later nicety']),
  // --- Commerce ---
  R('COMM-01', 'commerce', 'Native Real Estate integration (listings, purchase, ownership)', 'high', 'partial', 'verified_in_game',
    ['Properties appear in native Real Estate app; Buy uses pocket cash and places props']),
  R('COMM-02', 'commerce', 'Purchase persistence / ownership after restart', 'high', 'implemented', 'integration_tested',
    ['The ownership record is written before the money is asked for; a purchase cut short is settled at the next start; an unreadable record sells nothing and is kept. 11 groups of checks in tests/unit/purchase_tests.cpp, all passing (cycle 31)',
     'Ownership after a restart was seen in the game with the earlier purchase order (F-0038). The present order has not been seen there yet']),
  R('COMM-03', 'commerce', 'Native tuning marketplace via in-game smartphone', 'low', 'not_started', 'none'),
  // --- Packages / product ---
  R('PKG-01', 'packages', '.mmgta package format (manifest, 3-layer, export/import/validate)', 'high', 'implemented', 'integration_tested',
    ['.mmgta is the MapMaster package extension, a SUPERSET of schema-2 .vodka (editor/src/package/v2.rs). export()/install() accept and write .mmgta; .vodka stays readable/writable (dual-extension, case-insensitive). Manifest carries a "format" marker and an optional "base" {id,version}; from_json tolerates a legacy manifest with neither (schema stays 2)',
     'DELTA PIPELINE complete and wired into the CLI (VodkaEdit --package install-delta / rollback / list): apply_delta merges a delta onto the base it patches (same id, exact from-version) — delta properties override by id, new ones added, a "removes" list dropped, pictures and per-property door plans merged, result is a full package carrying no base. Base dependency resolution + version-compatibility + conflict detection (wrong version, absent remove target, switched-off base). install_delta is TRANSACTIONAL: snapshot-then-atomic-replace, a failed replace leaves the base untouched; rollback_delta restores the pre-patch bytes; remove cleans the snapshot. 7 package tests cover merge/install/rollback (151 editor tests pass)',
     'Cycle 31: the mod itself reads .mmgta as well as .vodka and refuses a delta with the reason (mods/shop/src/package.cpp, vmod_unit). Before this the editor installed .mmgta files that the mod never looked at. tools/test-property.ps1 takes a .mmgta from the editor through the mod\'s loader and back',
     'Open: seen in the game; installing a delta from the window (the command line does it); a third local-override layer'],
    ['In-game verification pending']),
  R('PKG-02', 'packages', 'Legacy .vodka package compatibility', 'high', 'implemented', 'integration_tested',
    ['schema 1 package import into the mod premises reader']),
  R('PROD-01', 'product', 'MapMaster GTA product identity (naming, independent product layer)', 'medium', 'partial', 'none',
    ['Product identity recorded in registry/README; VODKA remains underlying dependency']),
  R('PROD-02', 'product', 'Independence from game install path + build (auto-discovery, adapters)', 'high', 'partial', 'unit_tested',
    ['editor/src/gamedetect.rs: automatic install discovery (env override then common launcher layouts across drives), build detection by program byte-length (scarlett-<len>), per-build asset cache with a build.stamp for validation/invalidation; 6 unit tests',
     'VodkaEdit --detect verified on the real machine: found D:/Games/Grand Theft Auto VI/game, build scarlett-120181760, cache + region readiness reported — no env var set',
     'automatic world loading wired: load_world_overlay() prefers VODKA_WORLD_SCENE (engineering override) then gamedetect::auto_scene_path() (the extracted region in the fresh cache of the detected build), so normal viewport usage needs no path/env/manual file',
     'reader bridge: gamedetect::ensure_region locates the git-ignored reader (locate_reader) and runs region-scene into the build cache (editor runs it as an external process, does not depend on the reader crate, CI still builds without it); VodkaEdit --build-region drives it',
     'END-TO-END VERIFIED on the real machine: --build-region (no env var) detected scarlett-120181760, ran the reader over levels.rpf, extracted an authentic region (9 instances / 3 drawables / 67,918 triangles, real world AABB) to region.mmscene (2.08 MB); --detect then reports region will auto-load; --scene-info loads all 9 into the live renderer types, all valid',
     'open (last mile): trigger ensure_region automatically from the GUI open path with on-screen loading progress; region is authentic geometry but still 0 textured (main-world albedo store undecoded)']),
  R('PROD-03', 'product', 'Multi-build compatibility profiles + capability manifests', 'medium', 'partial', 'unit_tested',
    ['gamedetect::profile_for(&BuildId) -> BuildProfile{supported, note, caps{world_read, textures}}: a known-builds table keyed by program byte length gates capabilities per build; an unrecognised build runs in a safe degraded mode (all caps off, world reading gated) so a game update never makes the tool misread an archive. 2 unit tests (known->supported, unknown->safe).',
     'VodkaEdit --detect reports the profile line (supported / SAFE MODE + per-cap flags); VERIFIED on the real machine: scarlett-120181760 -> supported, world_read=true, textures=false (honest - main-world textures still in progress). Extend KNOWN_BUILDS as new builds are validated.']),
  // --- Infra ---
  R('INFRA-01', 'infra', 'Machine-readable requirements registry + auto dashboard', 'medium', 'implemented', 'unit_tested',
    ['this generator: docs/*.json + dashboard/index.html, reproducible',
     'dashboard-first README: the status block (impl/verified %, test count, top open work) and an SVG progress-by-module chart (dashboard/progress.svg) are generated from the registry into README.md between STATUS:AUTO markers, so headline numbers are never hand-set']),
  R('INFRA-02', 'infra', 'GitHub repo map_masterGTA + CI/CD + releases', 'medium', 'partial', 'integration_tested',
    ['Two private mirrors, issues, milestones and a project board; CI builds and tests the Rust crates and the dashboard on every push',
     'Cycle 31: CI also builds the C++ mods and runs vmod_unit. They were left out before, and a stale check had gone unnoticed since cycle 4',
     'Open: releases. None is published: the licence and publishing are the owner\'s decision']),
  R('INFRA-03', 'infra', 'Independent external backups (git bundle + checksums)', 'medium', 'implemented', 'unit_tested',
    ['tools/backup.ps1 produces a checksummed git bundle outside the working tree']),
  R('INFRA-04', 'infra', 'Local git baseline (no remote per directive until authorized)', 'medium', 'implemented', 'verified_in_reader',
    ['local commits since 2026-12-14']),
];

// --- Progress methodology (published, not invented) -------------------------
// implementation_progress = sum(impl_weight * priority_weight) / sum(priority_weight)
// verified_completion     = sum(impl_weight * verify_weight * priority_weight) / sum(priority_weight)
// Blocked/not-started requirements stay in the denominator (full scope).
function progress(reqs) {
  let pw = 0, impl = 0, ver = 0;
  for (const r of reqs) {
    const w = PRIORITY_WEIGHT[r.priority] || 1;
    pw += w;
    impl += (IMPL_WEIGHT[r.impl] || 0) * w;
    ver += (IMPL_WEIGHT[r.impl] || 0) * (VERIFY_WEIGHT[r.verify] || 0) * w;
  }
  return {
    implementation_pct: +(100 * impl / pw).toFixed(1),
    verified_pct: +(100 * ver / pw).toFixed(1),
    priority_weight_total: +pw.toFixed(1),
    requirements_total: reqs.length,
  };
}

// Real measured metrics (from verified cycles; sample coverage, NOT full world).
const metrics = {
  updated: TODAY,
  note: 'Sample measurements from verified reader cycles. Sample coverage is NOT coverage of the whole GTA VI world.',
  archives_analyzed: 12,
  decoded_models_sample: 200,
  decoded_vertices_sample: 2271818,
  decoded_triangles_sample: 3435194,
  textures_indexed_textures_rpf: 2629,
  supported_texture_formats: ['R8G8B8A8', 'B8G8R8A8', 'BC1', 'BC3', 'BC4', 'BC5', 'BC6H', 'BC7'],
  unsupported_texture_formats: [],
  texture_hash_linkage_sample: { drawables: 60, with_inline_texture_hash: 36, matches: 449 },
  levels_rpf_texture_census: { dicts: 1009, textures: 1013, dxgi56_terrain: 740, dxgi87_control: 268, albedo_sized_colour: 5 },
  material_resolution_coverage_pct: 0,
  world_placement: {
    note: 'Two layers. Bounds: type-6 BvhDrawable tiles carry world-space AABBs. Entities: type-73 CMapData holds the real entity-transform array - position at record+0, AABB-gated + stride-locked parse (mapdata-xform). See docs/world-format.md. Positions reliable; per-entity archetype->mesh/texture not yet resolved.',
    type6_tiles_total: 41701,
    type6_tiles_with_world_aabb: 41678,
    tile_aabb_resolution_pct: 99.9,
    entity_records_reliable: 94475,
    entity_resources_with_array: 3882,
    entity_validation: 'representative validated set (not a proven complete census): per-resource AABB-gated, stride-locked, 0x90 reproduced by independent world-coords scan, and 94,474/94,475 (100.0%) inside the independently-derived type-6 world extent',
    entity_parse_method: 'AABB-gated (entities-extents at CMapData +0x110), stride-locked; position at record+0; strides 0x90 (world-coords validated) /0x2c/0x20/...',
    entity_prior_heuristic_count: 46735,
    entity_prior_heuristic_aabb_confirmed: 142,
    entity_prior_heuristic_note: 'the earlier quaternion-signature figure (46,735) is ~99.7% false positives under entities-AABB validation; superseded by mapdata-xform',
    world_span_x_m: 19366,
    world_span_y_m: 20567,
    world_span_z_m: 15107,
  },
  world_placement_coverage_pct: 99.9,
  world_placement_coverage_basis: 'share of type-6 tiles whose world AABB (position+footprint) is resolved. Entity positions (type-73) are reliably parsed (94,475 records, AABB-gated/stride-locked). NOT full placement: per-entity archetype->mesh/texture/material association (type-73 -> type-74 -> type-2 by name hash) is not yet implemented, so world placement is not marked complete.',
  verified_world_regions: 1,
  discovered_doors: 0,
  supported_vehicles_verified: 0,
  tests: { gamefiles_lib: 28, view3d: 95, editor: 163 },
};

const milestones = {
  updated: TODAY,
  items: [
    { id: 'M-BC7', title: 'BC7 decode verified on authentic asset', status: 'done', date: '2026-12-14' },
    { id: 'M-BC6H', title: 'BC6H HDR decode verified on authentic asset', status: 'done', date: '2026-12-14' },
    { id: 'M-WORLDTEX', title: 'Authentic world/character textures decoded from streaming packs', status: 'done', date: '2026-12-14' },
    { id: 'M-TEXMESH', title: 'Authentic world drawable exported with its referenced texture (OBJ+MTL+PNG)', status: 'done', date: '2026-12-14' },
    { id: 'M-WORLD', title: 'Authentic world region reconstructed at real coordinates', status: 'not_started' },
    { id: 'M-DOORS', title: 'A discovered door unlocked with real player accessibility', status: 'not_started' },
  ],
};

const compatibility = {
  updated: TODAY,
  methodology: 'Activate only functionality verified against the detected build. No universal-compatibility claims.',
  matrix: [
    {
      game_build: 'GTA VI Xbox Series master (game_scarlett_master.exe, 2026-11-20 files)',
      mapmaster_version: '0.1.0-dev', adapter_version: '0.1.0',
      supported: ['ARCH-01', 'ARCH-02', 'GEOM-01', 'GEOM-02', 'TEX-01', 'TEX-02', 'TEX-03', 'TEX-04'],
      verification: 'verified_in_reader / visually_verified',
      limitations: 'per-file ciphered resources and world material textures not yet resolved',
      last_verified: '2026-12-14',
    },
  ],
};

// --- Emit JSON --------------------------------------------------------------
const prog = progress(requirements);
// A requirement keeps its date until something about it changes.
{
  const p = path.join(ROOT, 'docs/requirements.json');
  const before = fs.existsSync(p) ? JSON.parse(fs.readFileSync(p, 'utf8')).requirements : [];
  const same = ({ updated, ...r }) => JSON.stringify(r);
  for (const r of requirements) {
    const old = before.find(o => o.id === r.id);
    r.updated = old && same(old) === same(r) ? old.updated : TODAY;
  }
}

const registry = { product: 'MapMaster GTA', updated: TODAY, methodology: {
  implementation: 'sum(impl_weight*priority_weight)/sum(priority_weight)',
  verified: 'sum(impl_weight*verify_weight*priority_weight)/sum(priority_weight)',
  note: 'Blocked and not-started requirements remain in the denominator (full scope). Percentages are computed, never hand-set.',
  impl_weight: IMPL_WEIGHT, verify_weight: VERIFY_WEIGHT, priority_weight: PRIORITY_WEIGHT,
}, progress: prog, requirements };

function writeJson(rel, obj) {
  fs.writeFileSync(path.join(ROOT, rel), JSON.stringify(obj, null, 2) + '\n');
}
writeJson('docs/requirements.json', registry);
writeJson('docs/metrics.json', metrics);
writeJson('docs/milestones.json', milestones);
writeJson('docs/compatibility.json', compatibility);

// --- History ----------------------------------------------------------------
// One entry per change of the numbers, oldest first. The entries up to cycle 30
// were read out of the git history of docs/requirements.json.
const history = (() => {
  const p = path.join(ROOT, 'docs/history.json');
  const list = fs.existsSync(p) ? JSON.parse(fs.readFileSync(p, 'utf8')) : [];
  const now = { time: new Date().toISOString().slice(0, 16) + 'Z', implementation_pct: prog.implementation_pct, verified_pct: prog.verified_pct, requirements: requirements.length };
  const last = list[list.length - 1];
  if (!last || ['implementation_pct', 'verified_pct', 'requirements'].some(k => last[k] !== now[k])) {
    list.push(now);
    writeJson('docs/history.json', list);
  }
  return list;
})();

// --- Module rollup ----------------------------------------------------------
const modules = {};
for (const r of requirements) {
  (modules[r.module] = modules[r.module] || []).push(r);
}
const moduleRows = Object.entries(modules).map(([m, rs]) => ({ module: m, ...progress(rs), count: rs.length }));

// --- Machine-readable capability rollup (docs/capabilities.json) ------------
// Per-module capability summary derived from the registry, for tooling and
// contributor discovery. Generated — do not hand-edit.
const capabilities = {
  generated: TODAY,
  product: 'MapMaster GTA',
  implementation_pct: prog.implementation_pct,
  verified_pct: prog.verified_pct,
  modules: Object.fromEntries(moduleRows.map(m => [m.module, {
    requirements: m.count,
    implementation_pct: m.implementation_pct,
    verified_pct: m.verified_pct,
    done: modules[m.module].filter(r => r.impl === 'implemented').map(r => r.id),
    open: modules[m.module].filter(r => r.impl !== 'implemented').map(r => ({ id: r.id, impl: r.impl, blocked: (r.blockers || []).length > 0 })),
  }])),
};
writeJson('docs/capabilities.json', capabilities);

// --- Render HTML ------------------------------------------------------------
const esc = s => String(s).replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' }[c]));
const bar = (pct, cls) => `<div class="bar"><span class="${cls}" style="width:${pct}%"></span><em>${pct}%</em></div>`;
const statusCounts = {};
for (const r of requirements) statusCounts[r.impl] = (statusCounts[r.impl] || 0) + 1;
const blockers = requirements.filter(r => r.blockers.length);

const rows = requirements.map(r => `<tr>
  <td class="mono">${r.id}</td><td>${r.module}</td><td>${esc(r.desc)}</td>
  <td>${r.priority}</td><td><span class="s s-${r.impl}">${r.impl}</span></td>
  <td><span class="v">${r.verify}</span></td>
  <td>${r.blockers.length ? '⛔' : ''}</td></tr>`).join('\n');

const modRows = moduleRows.map(m => `<tr><td>${m.module}</td><td>${m.count}</td>
  <td>${bar(m.implementation_pct, 'impl')}</td><td>${bar(m.verified_pct, 'ver')}</td></tr>`).join('\n');

const html = `<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>MapMaster GTA — Development Dashboard</title>
<style>
:root{--bg:#0e1116;--card:#161b22;--line:#30363d;--fg:#e6edf3;--mut:#8b949e;--impl:#2f81f7;--ver:#3fb950;--red:#f85149}
*{box-sizing:border-box}body{margin:0;font:14px/1.5 -apple-system,Segoe UI,Roboto,sans-serif;background:var(--bg);color:var(--fg)}
.wrap{max-width:1100px;margin:0 auto;padding:24px}
h1{font-size:22px;margin:0 0 2px}.sub{color:var(--mut);margin:0 0 20px}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(220px,1fr));gap:14px;margin-bottom:22px}
.card{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:16px}
.big{font-size:30px;font-weight:700}.lbl{color:var(--mut);font-size:12px;text-transform:uppercase;letter-spacing:.04em}
.bar{position:relative;background:#21262d;border-radius:6px;height:18px;overflow:hidden}
.bar span{position:absolute;left:0;top:0;bottom:0}.bar .impl{background:var(--impl)}.bar .ver{background:var(--ver)}
.bar em{position:absolute;right:6px;font-style:normal;font-size:11px;line-height:18px;color:#fff}
table{width:100%;border-collapse:collapse;background:var(--card);border:1px solid var(--line);border-radius:10px;overflow:hidden}
th,td{padding:8px 10px;text-align:left;border-bottom:1px solid var(--line);font-size:13px;vertical-align:top}
th{color:var(--mut);font-weight:600;background:#11161d}.mono{font-family:ui-monospace,monospace}
.s{padding:2px 7px;border-radius:999px;font-size:11px}.s-implemented{background:#12331c;color:#3fb950}
.s-partial{background:#3a2d12;color:#e3b341}.s-not_implemented,.s-not_started{background:#30211f;color:#f85149}
.v{color:var(--mut);font-size:12px}h2{font-size:16px;margin:26px 0 10px}
.blk{background:#2a1416;border:1px solid #5c2a2a;border-radius:8px;padding:10px 12px;margin:6px 0}
.blk b{color:var(--red)}
</style></head><body><div class="wrap">
<h1>MapMaster GTA — Development Dashboard</h1>
<p class="sub">Generated ${TODAY} from docs/requirements.json · implementation vs verified completion tracked separately</p>
<div class="grid">
 <div class="card"><div class="lbl">Implementation</div><div class="big">${prog.implementation_pct}%</div>${bar(prog.implementation_pct, 'impl')}</div>
 <div class="card"><div class="lbl">Verified completion</div><div class="big">${prog.verified_pct}%</div>${bar(prog.verified_pct, 'ver')}</div>
 <div class="card"><div class="lbl">Requirements</div><div class="big">${prog.requirements_total}</div><div class="v">${Object.entries(statusCounts).map(([k, v]) => `${v} ${k}`).join(' · ')}</div></div>
 <div class="card"><div class="lbl">Open blockers</div><div class="big">${blockers.length}</div><div class="v">${metrics.tests.gamefiles_lib + metrics.tests.view3d + metrics.tests.editor} tests passing</div></div>
</div>
<h2>Modules</h2>
<table><tr><th>Module</th><th>#</th><th>Implementation</th><th>Verified</th></tr>${modRows}</table>
<h2>Blockers</h2>
${blockers.map(b => `<div class="blk"><b>${b.id}</b> — ${esc(b.desc)}<br><span class="v">${esc(b.blockers.join(' '))}</span></div>`).join('\n')}
<h2>Requirements</h2>
<table><tr><th>ID</th><th>Module</th><th>Description</th><th>Priority</th><th>Impl</th><th>Verify</th><th></th></tr>${rows}</table>
<h2>Methodology</h2>
<p class="v">Implementation = Σ(impl_weight·priority)/Σ(priority). Verified = Σ(impl_weight·verify_weight·priority)/Σ(priority). Blocked and not-started requirements stay in the denominator. Percentages are computed from the registry, never hand-set. Sample metrics are not whole-world coverage.</p>
</div></body></html>`;

fs.writeFileSync(path.join(ROOT, 'dashboard/index.html'), html);

// --- Auto-generated charts (SVG) ---------------------------------------------
// Pictures in the README run no script and follow the reader's light or dark
// setting by themselves. They carry their own background, so they stay readable
// where the page and the system disagree. Blue is implementation and orange
// verified completion everywhere; every value is also written out.
const CHART_STYLE = `<style>
  svg{--bg:#fff;--ink:#191919;--mut:#666;--grid:#e3e3e3;--impl:#257de0;--ver:#f47230}
  @media (prefers-color-scheme:dark){svg{--bg:#191919;--ink:#efefef;--mut:#9c9c9c;--grid:#333;--impl:#338ced;--ver:#e76624}}
  text{font:12px -apple-system,Segoe UI,Roboto,sans-serif;fill:var(--mut)}
  .bg{fill:var(--bg)}.ttl{font-size:14px;font-weight:600;fill:var(--ink)}.num{fill:var(--ink)}.all{fill:var(--ink);font-weight:600}
  .grid{stroke:var(--grid);stroke-width:1}.impl{fill:var(--impl)}.ver{fill:var(--ver)}
  .limpl,.lver{fill:none;stroke-width:2;stroke-linejoin:round}.limpl{stroke:var(--impl)}.lver{stroke:var(--ver)}
  .dot{stroke:var(--bg);stroke-width:2}
</style>`;
const legend = (x, y) => `<rect x="${x}" y="${y - 9}" width="10" height="10" rx="2" class="impl"/><text x="${x + 15}" y="${y}">Implementation</text>` +
  `<rect x="${x + 115}" y="${y - 9}" width="10" height="10" rx="2" class="ver"/><text x="${x + 130}" y="${y}">Verified completion</text>`;
const svgOf = (w, h, label, body) => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" role="img" aria-label="${esc(label)}">
${CHART_STYLE}
<rect width="${w}" height="${h}" rx="8" class="bg"/>
${body}
</svg>\n`;

// One row per module, the whole product first.
function progressSvg() {
  const rowsIn = [{ module: 'all modules', ...prog, count: requirements.length },
    ...[...moduleRows].sort((a, b) => b.implementation_pct - a.implementation_pct || b.verified_pct - a.verified_pct || a.module.localeCompare(b.module))];
  const w = 760, padL = 130, padR = 100, padT = 62, rowH = 28, barH = 8, chartW = w - padL - padR;
  const h = padT + rowsIn.length * rowH + 10;
  // A bar starts square at the axis and ends round.
  const barOf = (y, pct, cls) => {
    const len = (chartW * pct) / 100;
    if (len <= 0) return '';
    const r = Math.min(4, len);
    return `<path d="M${padL} ${y}h${(len - r).toFixed(1)}a${r} 4 0 0 1 ${r} 4a${r} 4 0 0 1 -${r} 4h-${(len - r).toFixed(1)}z" class="${cls}"/>`;
  };
  let body = `<text x="16" y="26" class="ttl">Progress by module</text>${legend(16, 46)}`;
  for (const p of [0, 25, 50, 75, 100]) {
    const x = padL + (chartW * p) / 100;
    body += `<line x1="${x}" x2="${x}" y1="${padT - 4}" y2="${h - 12}" class="grid"/>`;
  }
  rowsIn.forEach((m, i) => {
    const y = padT + i * rowH;
    body += `<text x="${padL - 10}" y="${y + 13}" text-anchor="end" class="${i ? '' : 'all'}">${esc(m.module)} (${m.count})</text>`;
    body += barOf(y, m.implementation_pct, 'impl') + barOf(y + barH + 2, m.verified_pct, 'ver');
    body += `<text x="${w - padR + 10}" y="${y + 13}" class="${i ? 'num' : 'all'}">${Math.round(m.implementation_pct)}% / ${Math.round(m.verified_pct)}%</text>`;
  });
  fs.writeFileSync(path.join(ROOT, 'dashboard/progress.svg'), svgOf(w, h, 'Implementation and verified completion by module', body));
}
progressSvg();

// The two numbers over time. They stay as they were until the next change, so
// the lines are steps.
function historySvg() {
  const w = 760, h = 260, padL = 48, padR = 130, padT = 62, padB = 30;
  const t = history.map(e => Date.parse(e.time));
  const t0 = t[0], t1 = Math.max(t[t.length - 1], t0 + 1);
  const x = v => padL + ((w - padL - padR) * (v - t0)) / (t1 - t0);
  const y = p => h - padB - ((h - padT - padB) * p) / 100;
  let body = `<text x="16" y="26" class="ttl">Progress over time</text>${legend(16, 46)}`;
  for (const p of [0, 25, 50, 75, 100]) {
    body += `<line x1="${padL}" x2="${w - padR}" y1="${y(p)}" y2="${y(p)}" class="grid"/><text x="${padL - 8}" y="${y(p) + 4}" text-anchor="end">${p}%</text>`;
  }
  // At most six days are named, whatever the span.
  const day = 86400000, first = Math.ceil(t0 / day), days = Math.floor(t1 / day) - first + 1;
  const name = v => new Date(v).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', timeZone: 'UTC' });
  body += `<text x="${padL}" y="${h - 10}">${name(t0)}</text>`;
  for (let i = 0; i < days; i += Math.max(1, Math.ceil(days / 6))) {
    const at = x((first + i) * day);
    if (at > padL + 50) body += `<line x1="${at.toFixed(1)}" x2="${at.toFixed(1)}" y1="${h - padB}" y2="${h - padB + 4}" class="grid"/><text x="${at.toFixed(1)}" y="${h - 10}">${name((first + i) * day)}</text>`;
  }
  for (const [key, cls, label] of [['implementation_pct', 'impl', 'implemented'], ['verified_pct', 'ver', 'verified']]) {
    let d = '';
    history.forEach((e, i) => { d += i ? `H${x(t[i]).toFixed(1)}V${y(e[key]).toFixed(1)}` : `M${x(t[i]).toFixed(1)} ${y(e[key]).toFixed(1)}`; });
    const last = history[history.length - 1][key];
    body += `<path d="${d}" class="l${cls}"/><circle cx="${x(t1).toFixed(1)}" cy="${y(last).toFixed(1)}" r="5" class="${cls} dot"/>`;
    body += `<text x="${(x(t1) + 12).toFixed(1)}" y="${(y(last) + 4).toFixed(1)}" class="num">${last}% ${label}</text>`;
  }
  fs.writeFileSync(path.join(ROOT, 'dashboard/history.svg'), svgOf(w, h, 'Implementation and verified completion over time', body));
}
historySvg();

// --- Auto-generated README status block -------------------------------------
// Rewrites the region between the STATUS:AUTO markers in README.md (and the
// Slovak README) from the registry, so the headline numbers are never hand-set.
function topOpen(n) {
  const rank = { critical: 0, high: 1, medium: 2, low: 3 };
  return requirements
    .filter(r => r.impl !== 'implemented')
    .sort((a, b) => (rank[a.priority] - rank[b.priority]))
    .slice(0, n)
    .map(r => `${r.id} (${r.impl.replace('_', ' ')})`)
    .join(' · ');
}
const testsTotal = metrics.tests.gamefiles_lib + metrics.tests.view3d + metrics.tests.editor;
// Newest first. Only what was shown to work, with how it was shown.
const BREAKTHROUGHS = [
  ['2026-12-15', 'A door clicked in the 3D view is measured, and so is what is behind it (synthetic buildings so far)'],
  ['2026-12-15', 'The whole editor interface can be used and checked without a window'],
  ['2026-12-15', 'Authentic world objects drawn at their real positions by the production renderer, off screen'],
  ['2026-12-15', 'Link from a placed entity to its archetype identified'],
  ['2026-12-14', 'BC7 and BC6H textures of the game decoded'],
  ['2026-12-14', 'The whole map measured in the running game: 9,762 tiles of ground and building height'],
];
function statusBlock() {
  const next = milestones.items.filter(m => m.status !== 'done');
  const cell = s => String(s).replace(/\|/g, '\\|');
  return `<!-- STATUS:AUTO (generated from docs/requirements.json — do not edit by hand) -->
| Implemented | Verified | Requirements | Open blockers | Automated tests |
|:---:|:---:|:---:|:---:|:---:|
| **${prog.implementation_pct}%** | **${prog.verified_pct}%** | ${prog.requirements_total} | ${blockers.length} | ${testsTotal} (Rust) |

State of ${TODAY}. "Verified" counts only what was shown to work, and weighs a unit test less than the editor or the game. Both numbers are [computed from the registry](docs/requirements.json), never typed in.

![Progress over time: implementation ${prog.implementation_pct}%, verified completion ${prog.verified_pct}%](dashboard/history.svg)

![Progress by module](dashboard/progress.svg)

### Milestone

**Next:** ${next.map(m => m.title).join(' · ') || 'none is set'}. Most important open work: ${topOpen(6)}.

### Breakthroughs

${BREAKTHROUGHS.map(([date, what]) => `- **${date}** ${what}`).join('\n')}

### Blockers

${blockers.map(b => `- **${b.id}** ${b.desc}: ${cell(b.blockers[0].split('. ')[0].slice(0, 220))}`).join('\n') || 'None.'}
<!-- /STATUS:AUTO -->`;
}
function compatBlock() {
  return `<!-- COMPAT:AUTO (generated — do not edit by hand) -->
| Game build | MapMaster | Works | How it was checked | Limits |
|---|---|---|---|---|
${compatibility.matrix.map(m => `| ${m.game_build} | ${m.mapmaster_version} | ${m.supported.join(', ')} | ${m.verification.replace(/_/g, ' ')}, ${m.last_verified} | ${m.limitations} |`).join('\n')}

On any other build the mod leaves the game alone, and the editor reads nothing from its archives.
<!-- /COMPAT:AUTO -->`;
}
// --- Auto-generated contributor block (Help Build + task table) -------------
// A dashboard-first "Help Build MapMaster GTA" section and a task table derived
// from the registry and the GitHub issue map (docs/issue-map.json, written by
// tools/github-sync.mjs). Links to real issues when the map is present.
const REPO = 'SamoM225/map_masterGTA';
const GH = `https://github.com/${REPO}`;
const PROJECT = 'https://github.com/users/SamoM225/projects/1';
const CONTRIB_DIFFICULTY = {
  archive: 'expert', geometry: 'advanced', texture: 'advanced', material: 'advanced',
  rendering: 'advanced', world: 'expert', inspector: 'intermediate', doors: 'advanced',
  interiors: 'advanced', vehicles: 'intermediate', photography: 'intermediate',
  commerce: 'intermediate', runtime: 'advanced', packages: 'intermediate',
  compatibility: 'advanced', product: 'beginner', infra: 'intermediate',
};
const CONTRIB_NO_GAME = new Set(['rendering', 'inspector', 'doors', 'interiors', 'vehicles', 'photography', 'commerce', 'packages', 'product', 'infra']);
function issueMap() {
  const p = path.join(ROOT, 'docs/issue-map.json');
  if (!fs.existsSync(p)) return {};
  try { return JSON.parse(fs.readFileSync(p, 'utf8')).issues || {}; } catch { return {}; }
}
function labelUrl(label) { return `${GH}/issues?q=` + encodeURIComponent(`is:issue is:open label:"${label}"`); }
function contribBlock() {
  const map = issueMap();
  const rank = { critical: 0, high: 1, medium: 2, low: 3 };
  const open = requirements
    .filter(r => ['not_implemented', 'not_started', 'partial'].includes(r.impl))
    .sort((a, b) => rank[a.priority] - rank[b.priority] || a.id.localeCompare(b.id));
  const rows = open.map(r => {
    const diff = CONTRIB_DIFFICULTY[r.module] || 'intermediate';
    const game = CONTRIB_NO_GAME.has(r.module) ? 'no' : 'yes';
    const blocked = (r.blockers || []).length > 0;
    const status = blocked ? 'blocked' : (r.impl === 'partial' ? 'in progress' : 'available');
    const iss = map[r.id];
    const issue = iss ? `[#${iss.number || iss.url.split('/').pop()}](${iss.url})` : '—';
    return `| ${r.id} — ${r.desc} | ${r.module} | ${diff} | ${r.priority} | ${game} | ${status} | ${issue} |`;
  });
  const ready = open.filter(r => !(r.blockers || []).length && CONTRIB_NO_GAME.has(r.module)).length;
  return `<!-- CONTRIB:AUTO (generated from docs/requirements.json + docs/issue-map.json — do not edit by hand) -->
## Help Build MapMaster GTA

**${open.length}** open tasks · **${ready}** contributor-ready without GTA VI. Jump in:

- 🟢 [Good first issues](${labelUrl('good first issue')}) · [Contributor-ready](${labelUrl('contributor-ready')})
- 🙌 [Help wanted](${labelUrl('help wanted')}) · [Available tasks](${labelUrl('status:available')})
- 🧪 [Research tasks](${labelUrl('research')}) · [No game required](${labelUrl('environment:no-game-required')})
- ⛔ [Active blockers](${labelUrl('status:blocked')})
- 📋 [Project board](${PROJECT}) — backlog, milestones, blockers, active development
- 📖 [Contributor guide](docs/CONTRIBUTOR_GUIDE.md) · [Development setup](docs/GETTING_STARTED.md) · [Roadmap](ROADMAP.md) · [All issues](${GH}/issues)

### Contributor tasks

| Task | Module | Difficulty | Priority | Game required | Status | Issue |
|------|--------|-----------|----------|---------------|--------|-------|
${rows.join('\n')}

_Derived from the requirements registry; issues created by \`tools/github-sync.mjs\`._
<!-- /CONTRIB:AUTO -->`;
}

// Rewrites the generated parts of README.md between their markers; what stands
// around them is written by hand.
function updateReadme() {
  const p = path.join(ROOT, 'README.md');
  if (!fs.existsSync(p)) return 'missing';
  const text = fs.readFileSync(p, 'utf8');
  let next = text.replace(/\r\n/g, '\n');
  for (const [name, block] of [['STATUS', statusBlock()], ['CONTRIB', contribBlock()], ['COMPAT', compatBlock()]]) {
    const re = new RegExp(`<!-- ${name}:AUTO[\\s\\S]*?<!-- /${name}:AUTO -->`);
    if (!re.test(next)) throw new Error(`README.md has no ${name}:AUTO block`);
    next = next.replace(re, () => block);
  }
  if (next === text.replace(/\r\n/g, '\n')) return 'current';
  fs.writeFileSync(p, next);
  return 'updated';
}
const readme = updateReadme();

console.log(`dashboard: impl ${prog.implementation_pct}% / verified ${prog.verified_pct}% · ${requirements.length} reqs · ${blockers.length} blockers`);
console.log('wrote docs/requirements.json, metrics.json, milestones.json, compatibility.json, capabilities.json, history.json, dashboard/index.html, dashboard/progress.svg, dashboard/history.svg');
console.log('README.md: ' + readme);
