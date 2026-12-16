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

// --- Product scope (maintainer decision, 2026-12-16) ------------------------
// The shipped product is the lawful MapMaster Studio + runtime, working on own,
// imported (glTF) and synthetic data. Authentic-GTA asset extraction and in-game
// authentic verification have no lawful source on this machine (SECURITY.md) and
// are NOT pursued. A requirement that can ONLY advance by extracting assets from,
// or running, GTA VI is out of scope. These stay in the registry and in the
// full-scope denominator (the headline numbers are never inflated); they are
// reported as "out of scope", not as open work, and are excluded from the lawful-
// product figure. Two in-scope, shipped requirements still carry a blocker note
// (MAT-04 authentic tint palettes — the lawful fallback is a user-chosen tint;
// PKG-01 in-game verification pending): those are "known limitations", not out of
// scope — the feature itself works in the lawful product.
const OUT_OF_SCOPE_IDS = new Set(['ARCH-03', 'GEOM-03', 'DOOR-02', 'INT-01', 'VEH-02', 'COMM-03']);
const outOfScope = r => OUT_OF_SCOPE_IDS.has(r.id);
const isLimitation = r => (r.blockers || []).length > 0 && !outOfScope(r);

const requirements = [
  // --- Asset pipeline (reader) ---
  R('ARCH-01', 'archive', 'RPF9 header + TOC decrypt (game block cipher)', 'critical', 'implemented', 'verified_in_reader',
    ['appdata0/script/shaders decode byte-exact; all 12 archives inventory plausibly']),
  R('ARCH-02', 'archive', 'Nested archive recursion + resource extraction (DEFLATE, chunk fmt 2/3/4)', 'critical', 'implemented', 'verified_in_reader',
    ['400/400 levels.rpf resources decompress to exact size']),
  R('ARCH-03', 'archive', 'Per-file AES resource decryption', 'high', 'not_implemented', 'none', [],
    ['Not pursued since 16 Dec 2026, by decision: the copy of the game used here was published without the publisher\'s consent, so its ciphered files stay closed. Missing: a lawfully obtained copy (SECURITY.md). Whether it would work was not tried.',
     'Per-file cipher descriptor is 64 bytes, alg=17; naive CBC+key_id fails (0/11). Needs the game resource-decrypt routine analysed. Note: packs.rpf is mostly UNciphered scenario data (type 93 PSIN), so this is lower priority than first thought.']),
  R('GEOM-01', 'geometry', 'Drawable (.zdr) -> compact triangle mesh (positions, normals, indices)', 'critical', 'implemented', 'verified_in_reader',
    ['200 levels.rpf drawables: 2.27M verts, 3.44M tris; positions inside stored bbox; meshlet self-check 7770/7770']),
  R('GEOM-02', 'geometry', 'Mesh UV (texture coordinate) decode (slot 28)', 'high', 'implemented', 'verified_in_reader',
    ['141/200 drawables within +/-16 UV tiling range']),
  R('GEOM-03', 'geometry', 'Other model carriers (.zdd/.zft/.zvert)', 'medium', 'not_started', 'none', [],
    ['AUTHORIZATION: these files have no cipher of their own, so this is a parser nobody wrote. Writing it means new work on the archives of a copy that was published without consent (SECURITY.md). It needs a lawfully obtained one. Independent of it: everything else in geometry.']),
  // --- Texture decode ---
  R('TEX-01', 'texture', 'Texture dictionary (.ztd) parse + mip-layout verify', 'critical', 'implemented', 'verified_in_reader',
    ['2364/2629 textures.rpf account for exact stored bytes']),
  R('TEX-02', 'texture', 'Gfx10 de-tiling + decode RGBA8/BGRA8/BC1/BC3/BC4/BC5', 'critical', 'implemented', 'visually_verified',
    ['Real BC1 character art, BC3 gauge, BC5 normal map decoded and viewed']),
  R('TEX-03', 'texture', 'BC7 decode (DXGI 97/98/99), all 8 modes', 'critical', 'implemented', 'visually_verified',
    ['Tables parsed byte-exact from DirectXTex (MIT); 5 unit tests; real 4096x1024 "Vice city" BC7 viewed']),
  R('TEX-04', 'texture', 'BC6H decode (DXGI 94/95/96, HDR, all 14 modes)', 'medium', 'implemented', 'visually_verified',
    ['Tables (DESC/INFO/MODE_TO_INFO) parsed byte-exact from DirectXTex (MIT); 6 unit tests; real 128x128 BC6H_UF16 (DXGI 95) HDR env map from textures.rpf decoded + viewed (smoothness 0.36); 739 BC6H in textures.rpf; tonemapped preview path']),
  R('TEX-05', 'texture', 'Smaller mip levels + volume/array textures', 'low', 'partial', 'visually_verified',
    ['Every level of the world textures is read, with the shared tile of the small levels (RDNA2 mip tail): the expected number of pages is right for 349,838 of 352,417 textures. Volume and array textures are open']),
  // --- Material / linkage ---
  R('MAT-01', 'material', 'Cross-archive texture name-hash linkage (mechanism)', 'critical', 'implemented', 'visually_verified',
    ['Demonstrated end-to-end. World drawables reference shared textures in textures.rpf by global name-hash: core_restofworld 55/60 and story000 drawables resolve against textures.rpf (1972 distinct hashes). textured-export pre-indexes textures.rpf, resolves a drawable\'s referenced diffuse hash, decodes it, and writes OBJ+MTL+PNG. Verified: a 21244-vertex story000 main-world drawable paired with its 2048x1024 BC7 diffuse (clean decode).']),
  R('MAT-02', 'material', 'World material texture resolution (locate + decode)', 'critical', 'implemented', 'verified_in_editor',
    ['Cycle 32: the textures of the main world are in data/ttdb/*.ttpf, a paged database keyed by the 64-bit hash of the name (352,417 textures). This corrects cycle 27, which looked for them in type 4 and 67. Colour textures of a city region: 97 % of 58.7 M triangles, market: 95 % of 12.1 M, seen in the production renderer off screen; signs are readable',
     'Textures of drawables in the streaming packs (type 5, pack/*.rpf) are decoded too (MAT-05)',
     'Cycle 37: ground has all its textures: four per material, mixed by the shares in each vertex and repeated as the material says (46,458 models). The shares were checked against the land\'s own weight maps over 697 pieces. The databases of the packs are opened too. GPU test of the mix; seen off screen at three real places',
     'Open: formats 54, 61, 65 and a few more (about 1,100 textures). 858 of 42,528 colour textures that models name are in no database; what uses them is shown grey']),
  R('MAT-05', 'material', 'Decode streaming-pack world textures', 'critical', 'implemented', 'visually_verified',
    ['Two fixes: (1) the exact mip-layout gate (layout_matches, 0/217 on pack textures) was too strict - streaming textures pad each mip to a tile boundary so stored elements exceed the exact mip sum; added TextureHeader::decodable() = stored block >= mip chain, level 0 stored last; (2) fixed a usize::MAX overflow in ResourceMap::slice_to_end that wrongly reported 0 available pixel bytes. Default texture-png path now decodes pack textures (BC1/BC3/BC7) without any override. 2 regression unit tests added; 28 passing.']),
  R('MAT-03', 'material', 'Shader->material association, multiple materials per model', 'high', 'implemented', 'verified_in_editor',
    ['Cycle 32: every geometry has its material by number (model +0x20), and every material its textures by the hash of the slot (shader +0x10 and +0x20). No guessing by size any more. A model is split into parts by texture and kind of surface']),
  R('MAT-04', 'material', 'Normal maps, transparency, material properties', 'high', 'partial', 'verified_in_editor',
    ['Cycle 32: solid, cut out, decal, see-through and water surfaces are told apart by the material\'s draw bucket and drawn in the right order; leaves keep their area at a distance. GPU test on synthetic textures, and seen on authentic ones',
     'Cycle 37: the numbers in materials can be read (offset and length are in the parameter table), and the four-texture ground uses them',
     'Cycle 48: a white surface can be given a colour by hand, for a part or for all with its texture; it is kept and found again at the next load. A stand-in, not the game\'s colour',
     'Cycle 52: normal maps, roughness, metal, occlusion, glow and lacquer are drawn, each from its texture. GPU tests measure the colours; seen on models in the open glTF format (ToyCar, CarConcept, WaterBottle of Khronos)',
     'Open: which slots of the game\'s own materials hold roughness and metal, its palettes, and the heights of its ground'],
    ['Tint palettes: walls, furniture and lamps stored in white are coloured by a palette texture. The content of no palette was found. Tried: all texture databases (by name and by shape), all texture dictionaries and resource names of every archive, and a search of every resource type for 1,557 palette names: only references. Cycle 37: there are 94,899 names for 94,903 uses, but no pixels beside the reference in the model, and none in the packs\' databases. What is left is data with a per-file cipher (ARCH-03), which is not opened; see SECURITY.md for why. Shown white. Alternative: a tint the user chooses. Independent of it: everything else in the renderer.']),
  R('REND-01', 'rendering', 'Textured mesh render (OBJ+MTL+PNG export of mesh with UVs)', 'high', 'implemented', 'visually_verified',
    ['textured-export emits a complete OBJ (positions+normals+UVs) + MTL (map_Kd) + decoded diffuse PNG, with the diffuse resolved from the drawable\'s own referenced name-hash (authored, not guessed). Verified on a real story000 main-world drawable: 21244 verts / 21244 UVs / 23035 faces, diffuse = 2048x1024 BC7 from textures.rpf, clean decode. Single-shader drawables give a true 1:1 material; multi-shader models take the largest referenced colour texture whole-mesh (per-geometry split is MAT-03). Correct per-texture pixel bounding (tex_pixels: span runs to the next texture pointer) fixed an overshoot that noised multi-texture-dictionary decodes.']),
  R('REND-02', 'rendering', 'GPU rendering in MapMaster Studio viewport', 'critical', 'implemented', 'verified_in_editor',
    ['Cycle 32: the viewport draws authentic regions with compressed textures, mip levels and shared meshes. Frame time in the whole editor at 1500x900, off screen, RTX 5060 Ti: 1.8 to 3.7 ms in three regions, 13.8 ms in the densest one (13,695 objects)',
     'view3d eframe/egui+glow viewport exists; consumes OBJ via MeshData::from_obj',
     'MeshData carries per-vertex texture coordinates (from_obj parses vt and a/t/n, dedupes by (pos,uv,normal), flips OBJ v to top-left). Plus mesh::textured_floats/TEXTURED_FLOATS (CPU vertex packing), a dependency-free TextureData (RGBA8 + validate) with a first-party .mmtx container (to_mmtx/from_mmtx), an mtl map_Kd parser, and TexturedModel::load that assembles OBJ+MTL+.mmtx into mesh+texture. Unit tested (view3d 54).',
     'INTEGRATION TESTED on authentic data: textured-export now also writes a .mmtx sidecar; a real GTA VI drawable (model.obj+model.mtl+tex_00e60030.mmtx, 1024x512) loaded through TexturedModel::load -> 2037 verts / 3246 tris / 2037 UVs + a 1024x512 texture (exact 2097152 bytes), no window.',
     'GL textured-draw path IMPLEMENTED (not yet visually verified - needs a window): MeshInstance/MeshDraw carry an optional TextureData; the solid shader gained a_uv/v_uv + a u_tex sampler + a u_textured flag (TEX macro maps texture/texture2D per GLSL interface); GpuMesh::new_textured uploads the RGBA8 texture and the 11-float layout; sync_meshes builds a textured mesh only when the texture validates and every vertex has a UV; draw binds the texture on unit 0. Strictly additive and opt-in - untextured meshes render exactly as before. Builds clean; full suite green (view3d 53, editor 108). Visual confirmation of on-screen textures is the one remaining step and is window-gated.',
     'Authentic .mmscene INTO the live viewport (Cycle 27, UNIT TESTED): editor::worldscene loads a neutral .mmscene into the renderer\'s OWN scene types (MeshInstance/MeshData/TextureData - flat per-face normals generated, UVs kept, region recentred), 3 unit tests. VODKA_WORLD_SCENE makes the editor draw an authentic region through the SAME glow renderer as the map tiles (the interactive path the software rasteriser does not exercise). `VodkaEdit --scene-info <in.mmscene>` loads + validates a scene through those types headlessly: the authentic billboard/prop region = 5 instances, all valid and renderer-ready. On-screen VERIFIED IN EDITOR is window-gated (maintainer runs it).']),
  R('REND-03', 'rendering', 'Offscreen/headless render for automated verification', 'high', 'partial', 'visually_verified',
    ['IMPLEMENTED: editor::worldmap::region_topdown renders a world region to a top-down PNG on the CPU - no GL context, no window (image crate). `VodkaEdit --world-region <csv> [x y r] [out.png]` writes it; 4 unit tests',
     'VERIFIED IN EDITOR + VISUALLY VERIFIED: the 94,475-entity world rendered to a 1600x1600 PNG shows coherent clusters, linear street/building rows and empty voids (not noise) - offscreen visual verification corroborating the WORLD-02 4-angle position validation',
     'True 3D perspective offscreen raster (Cycle 26, VERIFIED IN EDITOR, 6 unit tests): editor::sceneraster is a software, perspective, z-buffered, textured/shaded triangle rasteriser (no GL, no window; image crate) consuming a neutral .mmscene (world-space geometry + UVs + indices + decoded RGBA, no asset names/keys). `VodkaEdit --render-scene <in.mmscene> <out.png> [size] [solo=N]`. Kept as a supplementary diagnostic tool. Cycle 30 adds a visual-regression guard over a clearly SYNTHETIC cube fixture (docs/TESTING.md): byte-for-byte render determinism + a coarse 8x8 occupancy silhouette (centred solid, clear frame corners) + a solo out-of-range guard - catches any projection/framing/cull/z-buffer regression in the diagnostic path',
     'HEADLESS GPU PATH (Cycle 29, OFFSCREEN VISUALLY VERIFIED): genuine windowless OpenGL render through the PRODUCTION glow renderer (same shaders/materials/scene pipeline as the live viewport), NOT the software rasteriser. view3d::render_offscreen (colour-tex + depth FBO, reuses Renderer/frame::build/MeshCache, reads pixels back) + editor::headless (glutin WGL 3.3, hardware-accelerated config, a hidden never-shown helper window for WGL init + a window surface; renders to the off-screen FBO). `VodkaEdit --render-scene-gl <in.mmscene> <out.png> [size]`. VERIFIED on the real machine: hardware context "3.3.0 NVIDIA / RTX 5060 Ti", 1024x1024 PNG of the authentic cached region through the real renderer (sky + grid + lit geometry), no window; GPU-gated integration test passes (marked #ignore so CI without a GPU stays green). Cycle 30c adds a GPU visual-regression test through the PRODUCTION renderer (not only the software rasteriser) over a clearly SYNTHETIC cube: asserts byte-for-byte render determinism across two passes and that the cube occludes the sky in the frame centre (differs from a geometry-free render through the same renderer/camera) - VERIFIED on the RTX 5060 Ti, windowless',
     'Cycle 32: city and market regions rendered through the production renderer, with their textures; `--render-scene-gl … eye=x,y,z,heading,pitch` puts the camera anywhere in the world. `--ui-world` draws the whole editor at a real place']),
  // --- World ---
  R('WORLD-01', 'world', 'Original world placement data (entities and batches of every map)', 'critical', 'implemented', 'verified_in_editor',
    ['Cycle 32: type 73 is read by the game\'s own schemas: 113,506 maps, 1,672,716 entities, 699,037 batches with 23,333,484 places; position, rotation, scale and the 64-bit name of the model. This replaces all earlier counts (46,735 / 94,475 / 13,819), which came from searching for patterns of numbers',
     'Checked against the running game: heights of the loaded geometry and heights the mod measured in the game differ by a median of 0.00 m at four places (7 to 9 thousand points in all)',
     'Cycle 33: the turn of batches was read the wrong way round and is corrected. Settled by fences that must meet end to end (0.4 % of the ends before, 15.1 % after, 116,338 places); agreement with the heights measured in the game rose at all four places',
     'Type 6 has the bounds of the collision in the world (41,678 of 41,701 read)']),
  R('WORLD-02', 'world', 'Authentic world region reconstruction', 'critical', 'implemented', 'verified_in_editor',
    ['Cycle 32: the editor loads the game\'s buildings, roads, terrain and objects around the open place by itself: reader (own process, low priority) -> cache -> viewport. City, 100 m around -100,-1000: 18,273 of 18,279 objects, 58.7 M triangles, 97 % with their texture. Market, 60 m around -2850,750: 7,283 of 7,285 objects, 95 %',
     'Time: about 35 s once to index the world, then 3 to 9 s for a new region and under 3 s for one in the cache. The window stays usable meanwhile (the longest frame, with the upload to the GPU, 0.1 to 0.7 s)',
     'Transforms checked against heights measured in the game: median difference 0.00 m, 73 to 94 % of the points within 0.25 m; moved 10 m aside only 24 to 55 %. `VodkaEdit --ui-world` repeats it',
     'Cycle 33: the game\'s interiors stand in the world with their furniture. 2,590 places, 1,706 interiors, 401,155 things in them; 140,911 things were checked against independent copies in the maps, place within 2 cm and heading within 1 degree (473 differ). 1 million distance copies are no longer drawn twice',
     'Stand-ins for the distance (flag 0x1000, child LOD distance, plant cards) are recognised and left out; the height scan makes room where the real geometry stands',
     'Not part of it: tint palettes (MAT-04), grass, the maps in pack/. Not looked at by a person in an open window']),
  R('WORLD-03', 'world', 'World streaming, spatial partitioning, LOD, instancing, culling', 'high', 'partial', 'verified_in_editor',
    ['editor::worldregion::TileGrid - a uniform spatial grid over the ~40k placed tiles; near-query cost scales with the view radius, not the tile count. grid.near matches brute-force at every tested radius (unit tested)',
     'WorldRegion::scene_lod builds a level-of-detail scene through the grid: full detail within a near radius, only large-footprint tiles out to a coarse radius, nothing beyond (unit tested)',
     'VERIFIED IN EDITOR: headless --world-region at the city centre (1500 m radius) streams 9967 tiles via the grid (7097 cells), LOD trims to 8543; editor::worldobj writes a wireframe OBJ for offscreen verification; 15 MB peak',
     'Cycle 31: meshes outside the view are skipped by their bounds (unit tested); textures have mipmaps. A loaded region is drawn at its true world position, not centred on the property',
     'Cycle 53: a world of one\'s own follows the camera: cells of 64 m in three levels of detail, loaded by one thread within a budget of memory, textures shared between cells. VERIFIED IN EDITOR, off screen, in the production renderer: a made-up town of 4 x 4 km with 33 million triangles, flown over for 5.6 km: median 10.4 ms a picture, longest 40 ms, 677 MB (RTX 5060 Ti). `--ui-check` imports a town and flies through it',
     'Cycle 32: an index of all maps and models with their bounds (6 MB) finds what is near a place in 0.1 s. Placements of one model share its mesh and textures on the GPU. Cached regions are kept to 12 or 8 GB, the one unused longest goes first; an older reader\'s regions are removed',
     'Cycle 34: meshes share vertex pages and come to the GPU 8 ms a frame, the nearest first; what would not fill a pixel is left out. Measured before and after at the market: a frame 10.3 -> 4.9 ms, the longest while loading 698 -> 17 ms',
     'Open: one region is loaded at a time, around the place or the camera on request; nothing follows the camera. Distance is filled by the height scan, not by the game\'s own far models']),
  R('WORLD-04', 'world', 'Map scan (ground-height probe) overview', 'medium', 'implemented', 'verified_in_game',
    ['Whole map scanned 2026-12-14: 9762 tiles, 12.5x17.7 km (shape only, no textures)']),
  // --- Inspector ---
  R('INSP-01', 'inspector', 'Free camera, X-ray/wireframe/clipping/isolation/cross-section', 'high', 'implemented', 'verified_in_editor',
    ['view3d has cut plane, solo, label controls',
     'Cycle 31: "View" menu with X-ray (adjustable), wires over/only, hide walls / floors / ceilings, walkable tint, one storey only, all done in the production shaders. A GPU test compares the pictures of each mode on a SYNTHETIC house; --ui-check switches X-ray and "Hide walls" by clicking the real menu off screen and checks that the view changes. Cross-section lines and occupied cells of "Geometry inspection" are drawn in the view']),
  R('INSP-02', 'inspector', 'Hidden interior discovery + space classification', 'high', 'implemented', 'verified_in_editor',
    ['Space-classification primitives IMPLEMENTED + UNIT TESTED in view3d::inspect (walkable-surface, 3D occupancy grid, vertical clearance/headroom, horizontal cross-section, box-vs-geometry placement test, point-in-mesh enclosure), 17 tests on synthetic fixtures',
     'INTEGRATED into MapMaster Studio (scene3d::GeomInspect + app.rs geom_inspect_ui): a "Geometry inspection" panel with a probe point, clearance/walk-slope/region controls, a "Known interior" flag and a colour-coded 5-state readout (confirmed interior / empty enclosed / obstructed / missing geometry / unknown) + measurements (triangles, walkable floor, occupancy %, enclosed volume, headroom). Analysis runs on demand over the live merged map/world meshes, region-bounded around the probe; a probe marker is drawn. Cross-module editor->view3d analyze path UNIT + INTEGRATION TESTED (3 editor tests). Missing data is classified MissingGeometry, never auto-interpreted as an empty interior',
     'Cycle 31: view3d::doorway says what is behind a door: depth grid over the opening, flood fill of the free space, then 384 rays from behind the door. Furnished / empty / hollow shell / obstructed / not enclosed / no data; missing geometry is never called empty. 10 tests on SYNTHETIC houses. Occupancy grids are now exact and bounded, the crop around a probe no longer drops big walls, and the analysis no longer runs on height-scan blocks',
     'Cycle 33: discovery from the game\'s own data. "Doors and rooms" lists the interiors around the place with their rooms and ways in, and looks inside; rooms and openings are drawn. Verified off screen on a real storeroom (9.7 x 7.0 x 3.6 m, 311 objects): the opening the game describes lies on the roller door, and the survey from its door measures the same height, 3.60 m',
     'Open: furniture that interiors switch on only at times; a person looking at it in an open window']),
  R('INSP-03', 'inspector', 'Collision visualization', 'medium', 'implemented', 'verified_in_editor',
    ['Cycle 34: the game\'s own collision (type 6) is decoded: 88,719 of 88,719 files, 504 million primitives, no corner outside its file\'s box',
     'The heights of what stops people are within 0.25 m of those measured in the running game at 97.6, 99.3 and 99.3 % of about 2,450 points at three places; at a fourth all 550 others lie on a lake, whose surface the scan has and whose bed collision has',
     '"View" shows it over the world or alone, for people, vehicles or bullets, with a legend; checked by clicking the real menu off screen (--ui-check) and with pictures of the market by the production renderer (local)',
     'Things added, dropped or clicked into place stand on it (unit tested, and through the real interface off screen on a synthetic shelf)',
     'Cycle 38: the collision of objects too, from their models: 5,424 of 5,424 sampled ones read, each fitting the box it states; on what one sees at 91, 51 and 75 % of the spots at three places, 6, 4 and 18 % when moved 2 m aside. The heights measured in the game leave objects out and cannot speak for it',
     'Open: names of the materials, the meaning of the other flags. The names of the people/vehicle/bullet bits come from older games of the engine and fit the measured heights; bullets and vehicles were not tried in the game']),
  // --- Doors ---
  R('EDIT-01', 'editor', 'Editing several objects: selection, handles, clipboard, contents list, repeat, recovery of unsaved work', 'high', 'implemented', 'verified_in_editor',
    ['Cycle 42: several props are chosen (Ctrl+click, Ctrl+A, a frame in the plan), moved and turned as one piece by handles in the 3D view, lined up, spread, repeated in rows and curves, and carried between properties through the clipboard. A list of the property\'s contents finds, hides and fixes them',
     'Cycle 42: unsaved work is kept aside every 20 s and offered after a crash; the property\'s own files stay as they were',
     'VodkaEdit --ui-check does all of it with mouse and keyboard events, off screen, on a synthetic house; unit tests for the arithmetic, the handles and the recovery. No person has used it yet',
     'Not there: scaling (the mod cannot scale objects), choosing several doors']),
  R('EDIT-02', 'editor', 'Models, vehicles and worlds in the open glTF 2.0 format, opened in the Studio', 'high', 'implemented', 'verified_in_editor',
    ['Cycle 52: "Import a model" and "Import a vehicle" read .glb and .gltf with their materials, textures (PNG, JPEG, WebP), instances and the licence the file names. Nothing in a file is trusted: every offset is checked, other files only from beside it, and tests damage files byte by byte',
     'Cycle 53: "Import a world" cuts a town into cells that the 3D view loads as the camera moves (WORLD-03)',
     'Cycle 54: files packed with meshopt are read (EXT_ and KHR_meshopt_compression, both versions, all filters). MeshoptCubeTest of Khronos gives the same vertices byte for byte as its plain twin; DragonAttenuation looks the same packed in both ways and plain',
     '20 models of Khronos imported and looked at off screen; `--ui-check` brings in a sofa, wheels, parts, a pickup and a town through the windows of the Studio',
     'Not there: Draco and Basis Universal (said when such a file is opened), animations. The running game does not get these models: no way to bring one\'s own geometry into it is known']),
  R('DOOR-01', 'doors', 'Door discovery + capability classification', 'high', 'implemented', 'verified_in_editor',
    ['Cycle 31: a door or wall clicked in the 3D view is measured ("Inspect door"): form (leaf of its own / part of the building / open doorway / window / wide opening / plain surface / open area / no data), size, sill, heading, and the space behind. The result is stored with the door of the property, together with where it was measured, and is dropped when the door or place moves more than 5 cm',
     'What can be done with a door (leave / unlock / unlock and change / build an interior / replace) is derived from the measurement AND the capability table. No way to open a door of the game is proven, so every plan is "plan only" today',
     'The whole path - click the button, click the door, read the result, add it, save, read it back - passes through the real interface off screen (VodkaEdit --ui-check, tests/ui.rs) on a SYNTHETIC house',
     'Cycle 33: on real buildings, and without a click: "Doors and rooms" lists every door that is an object of its own around the place, measured from the side one comes from. 17, 7, 16 and 2 doors at the four reference places. A glass door of a garage: 1.00 x 2.20 m measured, 1.02 x 2.20 m in the game\'s model. Leaves of several parts, gates of bars and doors to raised floors are handled, each with a test',
     'Open: doors that are part of a wall\'s mesh are found only by clicking; nothing was compared with the doors of the running game']),
  R('DOOR-02', 'doors', 'Functional door unlocking (real player accessibility)', 'high', 'not_started', 'none', [],
    ['AUTHORIZATION, then an unknown: which command unlocks a door is not known, and it can be found out only in a run of a lawfully obtained copy of the game. There is none. Alternative: doors of one\'s own that open (INT-02). Independent of it: finding and measuring doors (DOOR-01, done).']),
  // --- Interiors ---
  R('INT-01', 'interiors', 'Existing interior unlock without geometry change', 'high', 'not_started', 'none', [],
    ['AUTHORIZATION, then an unknown: how the game switches an interior on is not known, and it can be found out only in a run of a lawfully obtained copy. There is none. Alternative: rooms of one\'s own (INT-02) and entrances that move the player (INT-03).']),
  R('INT-02', 'interiors', 'Custom interior construction (rooms/floors/props/collision)', 'medium', 'partial', 'integration_tested',
    ['Cycle 44: "Build a room": a rectangle, a corridor or an L of the user\'s own size, with doorways and a ceiling, and straight stairs, put together from any models of the library and drawn before they are built. Unit tests walk along every wall and over the floor for holes; `--ui-check` builds one from made-up pieces. Pieces overlap to fit, because the mod cannot scale',
     'Validation primitives IMPLEMENTED + UNIT TESTED in view3d::inspect: point-in-mesh enclosure test, enclosed-volume (divergence theorem), box-vs-geometry placement test, vertical clearance',
     'The validation path is now reachable from the MapMaster Studio Geometry-inspection panel (placement/clearance/enclosure/volume readout for a probe), cross-module editor->view3d integration tested',
     'Cycle 35: the props of a place are drawn, sized, picked and dragged as the game\'s own models, read by name in the background (editor/src/propmodels.rs). All 18 models of the library found and shown at a real place, off screen; `--ui-check` covers it with a made-up model',
     'Cycle 38: props have their models\' collision: things are put on a table or shelf of the place itself, "Put down" lets them down, and the properties say what is solid. 18 of 18 library models are. `--ui-check` stacks two made-up benches through the real interface',
     'Cycle 39: 59 one-piece rooms of the game (44 with a way in) in the library, with pictures; put down, checked against what is solid and what is seen, moved to a clear spot, entered and furnished. At three real places off screen; `--ui-check` covers it with a made-up room. The mod takes their numbers (C++ unit tested)',
     'Cycle 40: rooms are joined doorway to doorway, or put behind a measured door of a building; the editor says whether the wall has an opening there and whether the room sticks out. Of 37 door-like objects at three places none has both an opening and free space behind it',
     'Cycle 49: doors of one\'s own: an object with a hinge, turned open by the mod near the player. "Build a room" hangs them in its doorways, and doorways are dragged on the plan. C++ unit tests with stand-ins for the natives, a contract test from the editor through a package into the mod, and `--ui-check`',
     'Cycle 50: rooms of one\'s own can share a wall, and are moved on the plan; the lamps of a property light the editor\'s view and pictures',
     'Cycle 56: "Build a room" takes any right-angled shape drawn on the plan, windows with wall under and over them, and up to ten storeys with stairs and the opening over them. Unit tests walk the walls, the floor and every step; `--ui-check` draws, builds and takes back a house of two storeys with the mouse, off screen, from made-up pieces',
     'Cycle 57: stairs with a landing, and walls that close round the outer corners; a unit test walks every step and the landing in four directions, the switches are used in --ui-check',
     'Cycle 57: slanted and round walls: corners of 45 to 270 degrees are dragged on the plan, cut or rounded. Unit tests walk along the walls and over the floor of six such shapes; `--ui-check` makes one with the mouse and builds it, off screen, from the plain pieces',
     'Open: the plain pieces the program makes are seen in the Studio only, and no wall, floor or door of the game comes with the library (the user adds names); whether lamps shine in such rooms in the game; any of it in the running game']),
  // --- Vehicles ---
  R('INT-03', 'interiors', 'Transition interiors: an entrance that moves the player to a place inside, and back', 'medium', 'implemented', 'integration_tested',
    ['Cycle 44: made in the editor by two clicks in the 3D view, with circles, arrows and labels there and a form beside the doors; what the mod would refuse is refused at the click. Unit tests, and `--ui-check` through the real interface',
     'Cycle 43: in the package format, both readers, the exporter and the mod. Only a player who stands still is moved, once the objects at the other end are there; after a fall, a removed package or a save made inside the player is put back outside. Unit tests, and a contract test from the editor through a package into the mod',
     'It is called a transition everywhere: it is a move, not a door to walk through',
     'Open: any of it in the running game; a player in a vehicle cannot be told']),
  R('VEH-01', 'vehicles', 'Authentic vehicle rendering + browser', 'medium', 'partial', 'verified_in_editor',
    ['Cycle 36: all 328 vehicles of the installed game are listed from its own tables (type 11) with size and levels of detail; each is built whole, the detailed model with the wheels of the coarse one placed by its bones. All 328 built and looked at in pictures, none empty',
     'The Vehicles tab shows the vehicle of the file in 3D and all of them in pictures to choose from (editor/src/vehicles.rs, editor/src/app/garage.rs); a typed name is hashed and recognised; "Take picture" makes the 512 x 512 picture for the shop. `--ui-check` covers it with made-up vehicles, `--ui-world` with one of each kind of the real ones. Off screen, production renderer',
     'Cycle 37: every vertex says which part of the vehicle it belongs to, with the same numbers in all vehicles; body, tyres, trim and cabin are told apart by it',
     'Open: the game\'s own paints and materials (shared layered shader, with MAT-04), wheels are plain discs (the detailed ones were not found in any archive), no names in the files. Not looked at by a person in an open window']),
  R('VEH-02', 'vehicles', 'Supported vehicle customization (verified in game)', 'medium', 'partial', 'verified_in_editor',
    ['Cycle 37: a paint is chosen in the vehicle\'s form, shown on the model and its picture, and saved with it ("paint": "#rrggbb"). Unit tests and `--ui-check` on made-up vehicles; 24 real ones looked at in a test colour, off screen',
     'Open: everything in the running game (the mod does not deliver vehicles), which parts of the game\'s vehicles can be changed',
     'Cycle 52: vehicles of one\'s own from glTF, and looks: paint and its finish, trim, wheels and parts that are real models, each put where it belongs; a look is saved as a tuning file and opened again. Unit tests and `--ui-check`, off screen. Nothing made up stands in for a part that is missing'],
    ['AUTHORIZATION: the commands that change a vehicle are known from public lists only. Trying them needs a run of a lawfully obtained copy of the game, and there is none. Alternative: looks in the editor, which work. Independent of it: everything in the editor.']),
  // --- Photography ---
  R('PHOTO-01', 'photography', 'Integrated photography studio (offscreen + game renderer)', 'medium', 'partial', 'offscreen_verified',
    ['OFFSCREEN HALF done (Cycle 29): editor::photo renders a studio set of a scene through the PRODUCTION renderer (crate::headless), no window. Four framed angles (front / three-quarter / side / top), each auto-framed on the subject bounds. `VodkaEdit --photo <in.mmscene> <out_prefix> [size]` writes one PNG per angle. 3 unit tests on the pure camera/framing logic (GPU-free)',
     'VERIFIED on the real machine: four 768x768 studio photos of the authentic cached region rendered offscreen through the real glow renderer (top-down + three orbit views), no window',
     'Cycle 36: pictures fill their frame exactly, are smoothed and use a long lens; a vehicle is photographed from the view with one button, and `--contact-sheet` puts many models into one picture',
     'Cycle 41: a property is photographed from its 3D view with one button, for its listing; such pictures show the game\'s models and are left out of packages (tested)',
     'Cycle 46: the "Photo studio" window: any size from 64 to 4096 a side, lens, sun (direction, height, colour), shade, sky or one colour behind, five ready lights, cut open or whole, and a series around the place or on the spot, taken beside the window with progress and a stop. The 3D view shows light, lens and frame live. Unit tests and `--ui-check` on a made-up house, pictures looked at',
     'Open: pictures by the game\'s own renderer (true materials and lighting), which needs the game; Cycle 50: lamps of the property shine, checked on the GPU; sun and lamps throw shadows (view3d/src/shadow.rs)']),
  // --- Commerce ---
  R('COMM-01', 'commerce', 'Native Real Estate integration (listings, purchase, ownership)', 'high', 'partial', 'verified_in_game',
    ['Properties appear in native Real Estate app; Buy uses pocket cash and places props']),
  R('COMM-02', 'commerce', 'Purchase persistence / ownership after restart', 'high', 'implemented', 'integration_tested',
    ['The ownership record is written before the money is asked for; a purchase cut short is settled at the next start; an unreadable record sells nothing and is kept. 11 groups of checks in tests/unit/purchase_tests.cpp, all passing (cycle 31)',
     'Ownership after a restart was seen in the game with the earlier purchase order (F-0038). The present order has not been seen there yet']),
  R('COMM-03', 'commerce', 'Native tuning marketplace via in-game smartphone', 'low', 'not_started', 'none', [],
    ['AUTHORIZATION, then an unknown: the game\'s phone has no app for vehicles, and a tile of one\'s own was shown once without doing anything (F-0028). Going on needs a run of a lawfully obtained copy and the commands of VEH-02. Independent of it: the catalogue of looks in the editor, which is there.']),
  // --- Packages / product ---
  R('PKG-01', 'packages', '.mmgta package format (manifest, 3-layer, export/import/validate)', 'high', 'implemented', 'verified_in_editor',
    ['.mmgta is the MapMaster package extension, a SUPERSET of schema-2 .vodka (editor/src/package/v2.rs). export()/install() accept and write .mmgta; .vodka stays readable/writable (dual-extension, case-insensitive). Manifest carries a "format" marker and an optional "base" {id,version}; from_json tolerates a legacy manifest with neither (schema stays 2)',
     'DELTA PIPELINE complete and wired into the CLI (VodkaEdit --package install-delta / rollback / list): apply_delta merges a delta onto the base it patches (same id, exact from-version) — delta properties override by id, new ones added, a "removes" list dropped, pictures and per-property door plans merged, result is a full package carrying no base. Base dependency resolution + version-compatibility + conflict detection (wrong version, absent remove target, switched-off base). install_delta is TRANSACTIONAL: snapshot-then-atomic-replace, a failed replace leaves the base untouched; rollback_delta restores the pre-patch bytes; remove cleans the snapshot. 7 package tests cover merge/install/rollback (151 editor tests pass)',
     'Cycle 31: the mod itself reads .mmgta as well as .vodka and refuses a delta with the reason (mods/shop/src/package.cpp, vmod_unit). Before this the editor installed .mmgta files that the mod never looked at. tools/test-property.ps1 takes a .mmgta from the editor through the mod\'s loader and back',
     'Cycle 47: the export window makes a package of several properties with a version, what it needs and refuses, or only the changes to the last version; what went out is remembered (editor/src/made.rs). `--ui-check` makes one, puts it into a mod\'s folder and updates it with a change, off screen',
     'Open: seen in the game; a third local-override layer'],
    ['In-game verification pending']),
  R('PKG-02', 'packages', 'Legacy .vodka package compatibility', 'high', 'implemented', 'integration_tested',
    ['schema 1 package import into the mod premises reader']),
  R('PKG-03', 'packages', 'Package life in the mod: picked up while the game runs, updates, roll-back, conflicts and dependencies', 'high', 'implemented', 'integration_tested',
    ['Cycle 43: the packages folder is looked at every two seconds and settled anew beside the old state, then swapped in one step; purchases and money are not touched. Of two versions the higher one is used, and the last copy that worked when its file goes bad. Every refused package has a code, a reason and the packages that are to blame (missing, too old, circle, same property). Unit tests on real folders']),
  R('PKG-04', 'packages', 'Package manager in the Studio: install, check, switch, update, roll back, remove', 'high', 'implemented', 'verified_in_editor',
    ['Cycle 45: "Packages" shows each file in the mod\'s folder, what the mod will do with it and why, and changes it in whole steps; replaced versions and removed packages are kept. The mod\'s own code judges the same 41 test files and has to agree, with its updates off and on. `--ui-check` goes through it off screen; `VodkaEdit --packages` does the same without a window',
     'Open: seen beside the running game']),
  R('RUN-01', 'packages', 'Objects of properties made near the player and taken away far from them', 'medium', 'implemented', 'unit_tested',
    ['Cycle 43: nearest first, a few at a time, a border between the two distances, at most 256 at once; tested against stand-ins for the natives. Shipped off, because making all of them at the start is what was seen to work in the game']),
  R('PROD-01', 'product', 'MapMaster GTA product identity (naming, independent product layer)', 'medium', 'implemented', 'integration_tested',
    ['Cycle 45: the release is named MapMaster GTA, with the Studio, the Runtime and MapMasterSetup.exe. The program files keep the name VodkaEdit.exe; the mod folder keeps the name VodkaShop, so that nothing a player has is lost',
     'Product identity recorded in registry/README; VODKA remains underlying dependency']),
  R('PROD-02', 'product', 'Independence from game install path + build (auto-discovery, adapters)', 'high', 'implemented', 'integration_tested',
    ['Cycle 45: the setup and the Packages screen find the game, the layer and the mod folder, or take a chosen one. Installing, updating, repairing and removing are whole steps: every disk step was made to fail in a test and taken back. Run on made-up computers with the real program; no real installation, no real registry entry and no visible window yet',
     'editor/src/gamedetect.rs: automatic install discovery (env override then common launcher layouts across drives), build detection by program byte-length (scarlett-<len>), per-build asset cache with a build.stamp for validation/invalidation; 6 unit tests',
     'VodkaEdit --detect verified on the real machine: found D:/Games/Grand Theft Auto VI/game, build scarlett-120181760, cache + region readiness reported — no env var set',
     'automatic world loading wired: load_world_overlay() prefers VODKA_WORLD_SCENE (engineering override) then gamedetect::auto_scene_path() (the extracted region in the fresh cache of the detected build), so normal viewport usage needs no path/env/manual file',
     'reader bridge: gamedetect::ensure_region locates the git-ignored reader (locate_reader) and runs region-scene into the build cache (editor runs it as an external process, does not depend on the reader crate, CI still builds without it); VodkaEdit --build-region drives it',
     'END-TO-END VERIFIED on the real machine: --build-region (no env var) detected scarlett-120181760, ran the reader over levels.rpf, extracted an authentic region (9 instances / 3 drawables / 67,918 triangles, real world AABB) to region.mmscene (2.08 MB); --detect then reports region will auto-load; --scene-info loads all 9 into the live renderer types, all valid',
     'Cycle 32: the world around the open place loads by itself, with its state shown above the view; a build that was not validated is refused with the reason',
     'The archive reader is part of no release: a released Studio shows places over the height field and props as boxes of their size']),
  R('PROD-03', 'product', 'Multi-build compatibility profiles + capability manifests', 'medium', 'implemented', 'integration_tested',
    ['Cycle 45: release.json names the game builds a release is for. Beside another build the setup installs the Studio alone and says why',
     'gamedetect::profile_for(&BuildId) -> BuildProfile{supported, note, caps{world_read, textures}}: a known-builds table keyed by program byte length gates capabilities per build; an unrecognised build runs in a safe degraded mode (all caps off, world reading gated) so a game update never makes the tool misread an archive. 2 unit tests (known->supported, unknown->safe).',
     'VodkaEdit --detect reports the profile line (supported / SAFE MODE + per-cap flags); VERIFIED on the real machine: scarlett-120181760 -> supported, world_read=true, textures=true. Extend KNOWN_BUILDS as new builds are validated.']),
  // --- Infra ---
  R('INFRA-01', 'infra', 'Machine-readable requirements registry + auto dashboard', 'medium', 'implemented', 'unit_tested',
    ['this generator: docs/*.json + dashboard/index.html, reproducible',
     'dashboard-first README: the status block (impl/verified %, test count, top open work) and an SVG progress-by-module chart (dashboard/progress.svg) are generated from the registry into README.md between STATUS:AUTO markers, so headline numbers are never hand-set']),
  R('INFRA-02', 'infra', 'GitHub repo map_masterGTA + CI/CD + releases', 'medium', 'partial', 'integration_tested',
    ['Two private mirrors, issues, milestones and a project board; CI builds and tests the Rust crates and the dashboard on every push',
     'Cycle 31: CI also builds the C++ mods and runs vmod_unit. They were left out before, and a stale check had gone unnoticed since cycle 4',
     'Cycle 45: tools/release.ps1 makes one zip from a commit, the same every time, checks what is in it, installs it on a made-up computer and removes it again. A CI job does the same and keeps the zip with the run',
     'Cycle 51: tools/window-check.ps1 uses the setup and the Studio of a release in their real windows, on a desktop nobody sees: install, a place from a template, a room, save, package, install the package as a player, update it, roll it back, remove it and put it back, a vehicle saved and opened again, uninstall. Buttons are pressed by a program through the screen-reader interface; no person has done it yet',
     'Open: publishing. None is published: the licence is the owner\'s decision, the programs are unsigned']),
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
  // Listed at the four reference places (docs/PROGRESS.md, cycle 33), not in the whole world.
  discovered_doors: 42,
  interiors_placed: 2590,
  supported_vehicles_verified: 0,
  tests: { gamefiles_lib: 50, view3d: 117, editor: 322 },
};

const milestones = {
  updated: TODAY,
  items: [
    { id: 'M-BC7', title: 'BC7 decode verified on authentic asset', status: 'done', date: '2026-12-14' },
    { id: 'M-BC6H', title: 'BC6H HDR decode verified on authentic asset', status: 'done', date: '2026-12-14' },
    { id: 'M-WORLDTEX', title: 'Authentic world/character textures decoded from streaming packs', status: 'done', date: '2026-12-14' },
    { id: 'M-TEXMESH', title: 'Authentic world drawable exported with its referenced texture (OBJ+MTL+PNG)', status: 'done', date: '2026-12-14' },
    { id: 'M-WORLD', title: 'Authentic world region reconstructed at real coordinates', status: 'done', date: '2026-12-15' },
    { id: 'M-INTERIORS', title: 'The game\'s own interiors and doors found and shown at their true places', status: 'done', date: '2026-12-15' },
    { id: 'M-DOORS', title: 'A discovered door unlocked with real player accessibility', status: 'out_of_scope', date: '2026-12-16' },
    { id: 'M-SHIP', title: 'Lawful product packaged and verified end-to-end offscreen and on a hidden desktop (no game run)', status: 'done', date: '2026-12-16' },
  ],
};

const compatibility = {
  updated: TODAY,
  methodology: 'Activate only functionality verified against the detected build. No universal-compatibility claims.',
  matrix: [
    {
      game_build: 'GTA VI Xbox Series master (game_scarlett_master.exe, 2026-11-20 files)',
      mapmaster_version: '0.2.0', adapter_version: '0.3.0',
      supported: ['ARCH-01', 'ARCH-02', 'GEOM-01', 'GEOM-02', 'TEX-01', 'TEX-02', 'TEX-03', 'TEX-04'],
      verification: 'verified_in_reader / visually_verified',
      limitations: 'per-file ciphered resources and world material textures not yet resolved',
      last_verified: '2026-12-14',
    },
  ],
};

// --- Emit JSON --------------------------------------------------------------
const prog = progress(requirements);
// Lawful shipped product: the same priority-weighted math over only the in-scope
// requirements (out-of-scope = authorization/no-lawful-source blockers).
const inScopeReqs = requirements.filter(r => !outOfScope(r));
const progIn = progress(inScopeReqs);
const outCount = requirements.filter(outOfScope).length;
for (const r of requirements) r.scope = outOfScope(r) ? 'out-of-scope-no-lawful-source' : 'in-scope';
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
  scope: 'Maintainer decision 2026-12-16: the shipped product is the lawful Studio + runtime on own/imported/synthetic data. The ' + outCount + ' requirements that can only advance by extracting from or running GTA VI have no lawful source (SECURITY.md) and are out of scope: kept in the full-scope denominator, excluded from progress_in_scope.',
  impl_weight: IMPL_WEIGHT, verify_weight: VERIFY_WEIGHT, priority_weight: PRIORITY_WEIGHT,
}, progress: prog, progress_in_scope: progIn, out_of_scope_count: outCount, requirements };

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
const outScopeReqs = requirements.filter(outOfScope);
const limitationReqs = requirements.filter(isLimitation);
const blockers = requirements.filter(r => r.blockers.length); // out-of-scope + known limitations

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
 <div class="card"><div class="lbl">Lawful product (shipped)</div><div class="big">${progIn.implementation_pct}%</div>${bar(progIn.implementation_pct, 'impl')}<div class="v">${progIn.verified_pct}% verified · ${progIn.requirements_total} in-scope reqs</div></div>
 <div class="card"><div class="lbl">Out of scope · no lawful source</div><div class="big">${outCount}</div><div class="v">${metrics.tests.gamefiles_lib + metrics.tests.view3d + metrics.tests.editor} tests passing</div></div>
</div>
<h2>Modules</h2>
<table><tr><th>Module</th><th>#</th><th>Implementation</th><th>Verified</th></tr>${modRows}</table>
<h2>Out of scope — no lawful GTA source (not pursued)</h2>
<p class="v">Maintainer decision 2026-12-16: these ${outScopeReqs.length} requirements can only advance by extracting assets from, or running, GTA VI. There is no lawful source on this machine (see SECURITY.md), so they are not pursued. They stay counted in the full-scope percentages above; they are excluded from the lawful-product figure.</p>
${outScopeReqs.map(b => `<div class="blk"><b>${b.id}</b> — ${esc(b.desc)}<br><span class="v">${esc(b.blockers.join(' '))}</span></div>`).join('\n')}
<h2>Known limitations (shipped features)</h2>
<p class="v">In-scope features that work in the lawful product but carry a documented caveat.</p>
${limitationReqs.map(b => `<div class="blk"><b>${b.id}</b> — ${esc(b.desc)}<br><span class="v">${esc(b.blockers.join(' '))}</span></div>`).join('\n') || '<p class="v">None.</p>'}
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
    .filter(r => r.impl !== 'implemented' && !(r.blockers || []).length)
    .sort((a, b) => (rank[a.priority] - rank[b.priority]))
    .slice(0, n)
    .map(r => `${r.id} (${r.impl.replace('_', ' ')})`)
    .join(' · ') || 'none — the lawful product is feature-complete';
}
const testsTotal = metrics.tests.gamefiles_lib + metrics.tests.view3d + metrics.tests.editor;
// Newest first. Only what was shown to work, with how it was shown.
const BREAKTHROUGHS = [
  ['2026-12-16', 'A whole town follows the camera: 4 x 4 km and 33 million triangles of one\'s own in three levels of detail, flown over at 10 ms a picture'],
  ['2026-12-16', 'Models, vehicles and worlds in the open glTF format open in the Studio with all their materials, and a vehicle gets real wheels and parts'],
  ['2026-12-16', 'Several objects at once: handles in the 3D view, clipboard, rows and curves, and unsaved work that survives a crash'],
  ['2026-12-16', 'Whole rooms of the game can be put into the world, checked for a clear spot, entered and furnished'],
  ['2026-12-15', 'The ground has all its textures: grass, soil, sand and paving, mixed as the game\'s own models say'],
  ['2026-12-15', 'All 328 vehicles of the game are in the editor as whole models, to look at, choose and photograph'],
  ['2026-12-15', 'The game\'s own collision is read and shown, and matches the heights measured in the running game at up to 99 % of the points'],
  ['2026-12-15', 'The game\'s own interiors stand in the world with their furniture, rooms and ways in; the doors around a place are found and measured'],
  ['2026-12-15', 'A real city block loads around the open place with its own textures, and its heights match those measured in the running game'],
  ['2026-12-15', 'A door clicked in the 3D view is measured, and so is what is behind it , on real buildings too'],
  ['2026-12-15', 'The whole editor interface can be used and checked without a window'],
  ['2026-12-15', 'World placements read by the game\'s own schemas: 113,506 maps, 23 million batched objects'],
  ['2026-12-14', 'BC7 and BC6H textures of the game decoded'],
  ['2026-12-14', 'The whole map measured in the running game: 9,762 tiles of ground and building height'],
];
function statusBlock() {
  const next = milestones.items.filter(m => m.status !== 'done' && m.status !== 'out_of_scope');
  const cell = s => String(s).replace(/\|/g, '\\|');
  const nextLine = next.map(m => m.title).join(' · ') || 'the lawful product is feature-complete and verified end-to-end; the remaining in-scope work is optional polish';
  return `<!-- STATUS:AUTO (generated from docs/requirements.json — do not edit by hand) -->
| Implemented | Verified | Requirements | Out of scope | Automated tests |
|:---:|:---:|:---:|:---:|:---:|
| **${prog.implementation_pct}%** | **${prog.verified_pct}%** | ${prog.requirements_total} | ${outCount} | ${testsTotal} (Rust) |

**Lawful shipped product** — MapMaster Studio + runtime on own, imported (glTF) and synthetic data, the ${outCount} out-of-scope authentic-GTA requirements excluded: **${progIn.implementation_pct}% implemented · ${progIn.verified_pct}% verified** over ${progIn.requirements_total} requirements.

State of ${TODAY}. The first row is the full original scope: the ${outCount} out-of-scope requirements (no lawful GTA source, [SECURITY.md](SECURITY.md)) stay counted, so the headline is never inflated. "Verified" counts only what was shown to work, and weighs a unit test less than the editor or the game. All numbers are [computed from the registry](docs/requirements.json), never typed in.

![Progress over time: implementation ${prog.implementation_pct}%, verified completion ${prog.verified_pct}%](dashboard/history.svg)

![Progress by module](dashboard/progress.svg)

### Milestone

**Next:** ${nextLine}. Most important open work: ${topOpen(6)}.

### Breakthroughs

${BREAKTHROUGHS.map(([date, what]) => `- **${date}** ${what}`).join('\n')}

### Out of scope — no lawful GTA source (not pursued)

Maintainer decision 2026-12-16: these ${outCount} requirements can only advance by extracting assets from, or running, GTA VI, for which there is no lawful source on this machine ([SECURITY.md](SECURITY.md)). They are not pursued. They remain counted in the full-scope percentages above and are excluded from the lawful-product figure.

${outScopeReqs.map(b => `- **${b.id}** ${b.desc}: ${cell(b.blockers[0].split('. ')[0].slice(0, 220))}`).join('\n') || 'None.'}

### Known limitations (shipped features)

${limitationReqs.map(b => `- **${b.id}** ${b.desc}: ${cell(b.blockers[0].split('. ')[0].slice(0, 220))}`).join('\n') || 'None.'}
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
    const status = outOfScope(r) ? 'out of scope' : (isLimitation(r) ? 'in progress (limited)' : (r.impl === 'partial' ? 'in progress' : 'available'));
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
- ⛔ [Out of scope — no lawful GTA source](${labelUrl('status:blocked')})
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

console.log(`dashboard: impl ${prog.implementation_pct}% / verified ${prog.verified_pct}% · lawful ${progIn.implementation_pct}%/${progIn.verified_pct}% · ${requirements.length} reqs · ${outScopeReqs.length} out-of-scope · ${limitationReqs.length} limitations`);
console.log('wrote docs/requirements.json, metrics.json, milestones.json, compatibility.json, capabilities.json, history.json, dashboard/index.html, dashboard/progress.svg, dashboard/history.svg');
console.log('README.md: ' + readme);
