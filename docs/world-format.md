# World placement format (WORLD-02)

How MapMaster Studio reconstructs an authentic world region from the game's own
level archives. This is the committed, reproducible record of the structural
findings; it carries no asset names, hashes, or keys — only the engine's own
class names (which already appear in the committed resource loader) and
structural byte offsets.

Status labels follow the project convention (NOT IMPLEMENTED … VERIFIED IN
GAME). Each claim below is labelled with how it was established.

## Summary

- **Bounds layer — VERIFIED IN READER.** In the level archive's table of
  contents each resource carries a one-byte *type*. **Type 6** is the engine's
  BVH drawable store: each type-6 resource is world-positioned — its header
  carries a world-space bounding sphere and axis-aligned bounding box (radius at
  +0x14; world x,y at +0x20/+0x30/+0x40). The set of type-6 resources tiles the
  whole map; it is the world *bounds / spatial* layer (collision, visibility),
  parallel to the type-73 entity placement below — a useful positioning signal,
  but not the entity list itself.
- **Geometry layer — VERIFIED IN READER.** The renderable geometry lives in
  **type 2** (plain drawables). A `tile-drawable 2` pass decodes **100%** of
  them with the existing GEOM-01 drawable decoder (600 sampled → 6.1M vertices,
  8.7M triangles). Their bound vectors are **local**, a uniform 64×64 m
  footprint centred on the origin (bound_a ≈ (−32,−32,z), bound_b ≈ (32,32,z)):
  so type-2 geometry is stored in local tile space and *placed* by the world
  layer, not pre-positioned. By contrast a `tile-drawable 6` pass decodes **0%**
  with the plain-drawable decoder: type 6 is a *BvhDrawable* with a different
  header, so reaching its inner geometry needs a BvhDrawable adapter (the plain
  decoder targets the type-2 header). This corrects the earlier wording that a
  type-6 resource is itself a directly-decodable drawable — its *bounds* are in
  world space, but its *geometry* is not reachable by the type-2 path.
- **Entity placement IS type 73 — VERIFIED IN READER (corrects an earlier
  refutation).** Type 73 (`MapDataStore` / `CMapData`) begins with a metadata
  header (a four-byte tag at +0x10, hash pairs, pointers, name hashes) — which is
  why an earlier look called it "metadata, not transforms". But the resource
  continues, deeper, with the **entity transform array**: a `mapdata-entities 73`
  probe (scan for a unit rotation quaternion with a world-range position just
  before it) finds, across the archive, records whose positions are realistic
  world coordinates at ground level and whose rotations cluster. In the richest
  resource, 231 records; a representative cluster is pos ≈ (1053.6, 3955.4,
  31.5), (1068.6, 3955.3, 31.5), (1053.4, 3949.1, 31.5) — nearby positions all
  sharing the **identical** quaternion (0.891, 0.454, 0, 0). Clustered identical
  rotations at world positions are the fwMapData/`CEntityDef` signature and
  cannot be float coincidence. So **type 73 is the placement layer** (position +
  rotation, archetype hash and scale alongside). The type-6 world AABB is a
  parallel *bounds* layer, not the only placement source.

  Record structure (VERIFIED IN READER, exact offsets still to pin): type-73
  resources are fixed-stride record arrays. The record size **varies by resource**
  (dominant strides of **0x50 (80 B)** and **0x60 (96 B)** seen in different
  resources). Each record holds a world position with a ground-level Z, a
  rotation, and integer/hash fields; consecutive records step smoothly in space
  (e.g. X 2043.877 → 2043.872 → 2043.870, Y 742.612 → 742.583 → 742.571) — a
  **row of props**, which only real placement data produces. A sample record also
  shows integer fields including a probable archetype name hash (e.g.
  `0x7324e3d9`) and flags. The resource also contains orthonormal rotation
  **matrices** elsewhere, so a naive quaternion scan has false positives — a
  world-scale position filter (|x|>50 or |y|>50) separates real entity records.

  Across the whole archive the `mapdata-entities 73` probe detects **46,735
  entity placements** in 4,725 resources, spanning the full world
  (X[−13874..13627], Y[−15994..15964], Z[−3996..3769]) — denser and wider than
  the 41,678 type-6 bounds tiles. These positions load through the committed
  editor pipeline (`--world-region`) and render to an offscreen OBJ (a 3 km-radius
  slice = 29,909 placements, 17,457 after LOD). **These are heuristically
  detected placements (position+rotation signature, world-scale filtered): a
  dense real subset, not yet the full verified entity set.** Pinning the exact
  per-field offsets (via the `CMapData` accessor) to read every record with its
  archetype hash and scale is the next slice.
- **Spatial/physics structure — PROVEN from decompiled engine code.** Type 6 is
  registered by the engine as `BvhDrawableStore` (and the parallel
  `BvhFragmentStore`): embedded BVH bounds over drawables = the spatial,
  physics, and visibility structure. This is to be preserved for spatial
  queries, collision, and visibility — it is *also* the placement anchor,
  because each tile is world-positioned.

## Evidence: store registration (PROVEN)

A single base store constructor registers the streaming stores. Decompiling it
gives, for each store, its name string, its module index, the resource version
it loads, a one-byte flag, and its store vtable. The relevant rows:

| Store                | Resource type / version | Notes |
|----------------------|-------------------------|-------|
| `BvhDrawableStore`   | 6                       | world-positioned drawable tiles |
| `BvhFragmentStore`   | 6                       | parallel fragment tiles |
| `BvhDwdStore`        | 7                       | drawable dictionaries |
| `MapDataStore`       | 73                      | `CMapData`: metadata header + **entity transform array** (placement) |
| `MapTypesStore`      | 74                      | archetype/type definitions |

`MapDataStore`'s vtable shares slots 0–24 with `BvhDrawableStore` (the common
`fwAssetStore` base) and differs only at the slot-pool management slots
(allocate / free / is-valid). The resource *parser* for a map-data resource is
installed by a separate factory, not reachable cheaply from the store vtable. A
type-73 resource is a `CMapData`: a metadata header followed by the entity
placement array (see the entity-placement finding above).

## Evidence: store architecture — PROVEN from decompiled code

Decompiling the `BvhDrawableStore` vtable (40 `fwAssetStore` slots) settled two
things that bound the remaining work:

- **Stores are keyed by name hash.** One slot is `GetSlotByHash`: it hashes a
  64-bit name into a chained hash table (`buckets[hash % size]`, chain entries
  `{name_hash@0, slot@8, next@0xc}`) and returns a packed stream index
  `(module & 0x3f) << 22 | (slot & 0x3fffff)`. So cross-references between
  resources (e.g. a placement entry → an archetype, an archetype → a drawable)
  resolve **by name hash**, exactly as in the classic RAGE model. This also
  explains why the type-6 BVH bytes hold no raw drawable pointers: references
  are name hashes resolved at load, not stored addresses.
- **The resource parser is NOT in the store vtable.** Every store-vtable slot
  decompiles to either slot-pool management (allocate / free / is-valid, a
  free-list bitmap at +0x60, count at +0x48) or the hash lookup — none parse a
  resource. A paged resource is constructed by its own `datResource`
  constructor, registered with the paging resource-type system separately. That
  constructor (for `CMapData` and for the `BvhDrawable` header) is the entry
  point for the remaining layout work; it is not reachable from the store.

## Evidence: geometry layer — type 2 vs type 6 (VERIFIED IN READER)

- **Type 2 = local drawable geometry.** A `tile-drawable 2` pass decodes 100%
  of type-2 resources with the existing drawable decoder; the actual decoded
  **vertex coordinates** sit within ±32 m (a 64×64 m cell centred on the
  origin). So type-2 geometry is stored in local tile space and *placed*
  elsewhere — the classic archetype-drawable arrangement — not pre-positioned.
- **Type 6 has no plain-drawable geometry at a shallow offset.** A `bvh-inner 6`
  pass (the plain decoder at every 8-byte offset 0..0x200 and through every
  pointer in the first 0x100 bytes) decodes 0% of type-6 resources, while the
  same probe decodes 100% of type-2 at offset 0. Type 6 is a `BvhDrawable` whose
  header differs from a plain drawable; its geometry, if present, needs that
  header's layout (from the resource constructor above).

## Evidence: type-6 header layout (VERIFIED IN READER)

Reading the header of a type-6 resource shows world-space coordinates in the
first 0x50 bytes. Observed on one tile (example values, metres, world frame):

```
+0x14  f32    bounding radius        (e.g. 48.66)
+0x20  f32x2  a world (x, y) point   (e.g. -6318.81, -876.99)
+0x30  f32x2  a world (x, y) point   (e.g. -6386.18, -951.63)
+0x40  f32x2  a world (x, y) point   (e.g. -6351.78, -914.04)  <- AABB centre
```

The reader's tile extractor scans header offsets 0..0x80 for the largest valid
world AABB (a min/max Vec3 pair, each component within world range ±16000, box
size 0.5..4000 m) and emits the tile's centre and size. On the level archive
this resolves a world AABB for **41678 of 41701** type-6 resources (99.9%).

### Reconstructed world extent (VERIFIED IN READER)

From those 41678 tiles:

- X: −10240 … 9126 m (span 19366 m)
- Y: −8704 … 11863 m (span 20567 m)
- Z: −7346 … 7761 m

≈ 19.4 × 20.6 km of placed world geometry.

## The neutral interchange (IMPLEMENTED)

The archive reader (kept out of the committed tree, as the archive bytes must
never enter the repo) writes a **neutral CSV** — `cx,cy,cz,sx,sy,sz`, centre and
full size in metres, one tile per line, **no asset names or hashes**. The
committed editor parses this CSV with
`vodka_view3d::world::parse_world_tiles` into `WorldTile { center, size }`,
and `tiles_to_boxes` turns them into renderable boxes for MapMaster Studio.
This keeps the placement implementation and knowledge in committed code while
no game bytes, names, or keys cross into the repo.

`editor::worldregion::WorldRegion` loads the CSV, centres on a focus point,
builds a `TileGrid` spatial index (WORLD-03) and streams a view-sized slice, and
emits a level-of-detail scene (full detail near, large-footprint tiles only
farther out). `editor::worldobj::region_wireframe_obj` writes the streamed slice
as a **wireframe OBJ** for offscreen verification — openable in any model viewer,
no GL window. The headless `VodkaEdit --world-region <tiles.csv> [x y r] [out.obj]`
drives all of this.

## Open items

- **Resource constructors — the next RE entry point.** The remaining layout
  work (the `BvhDrawable` header that reaches type-6 geometry, and the `CMapData`
  entity layout that would carry positions/rotations/scales/archetype hashes) is
  behind each resource's own `datResource` constructor, registered with the
  paging resource-type system — **not** the store vtable (proven: every store
  slot is pool management or `GetSlotByHash`). Finding those constructors is the
  next slice. Because references resolve by name hash (`GetSlotByHash`), the
  placement→archetype→drawable chain is a name-hash lookup, as in classic RAGE.
- **Positioning-layer ↔ geometry-layer link — NOT IMPLEMENTED.** A `bvh-inner 6`
  probe ruled out the simplest route: the plain-drawable decoder at every 8-byte
  offset 0..0x200 and through every pointer in the first 0x100 bytes decodes
  **0%** of type-6 (vs **100%** of type-2 at offset 0). Type 6 carries no
  embedded plain-drawable geometry at a shallow offset; its `BvhDrawable` header
  layout (from the resource constructor above) is needed to reach any geometry.
- **Rotation & scale — UNKNOWN.** A type-6 tile gives position and AABB. Per-
  object orientation/scale would come from the `CMapData` entity layout.
- **Archetype association — NOT IMPLEMENTED.** Linking a placed object to its
  `MapTypesStore` (type 74) archetype by name hash, and thence to original
  meshes, textures, and materials.
- **Streaming / LOD — PARTIAL (WORLD-03).** A committed `TileGrid` spatial index
  streams a view-sized tile slice and `scene_lod` selects detail by distance and
  footprint (both unit tested). Open: GPU culling, instancing, and the type-6
  BVH for collision.
- **Interiors & doors — NOT IMPLEMENTED.** Hidden-interior discovery and door
  classification build on the above.

## Method note

All findings come from analysing the owner's own local game executable and
archives with the owner's keys, using authorized static analysis (the engine's
decompiled store-registration code) and direct reading of resource bytes. No
protected access control is circumvented. Engine class names and structural
offsets are recorded; asset names, content hashes, and keys are not.
