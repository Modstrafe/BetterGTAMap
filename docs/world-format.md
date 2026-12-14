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
- **Entity placement IS type 73 — VERIFIED IN READER.** Type 73
  (`MapDataStore` / `CMapData`) is a RAGE paged resource with a fixed header,
  read directly from resource bytes:

  ```
  +0x00  u64    (vtable / 0 after fixup)
  +0x08  ptr    pointer into resource  ─┐ pointer+count array shell
  +0x10  u32    0x50524430  "0DRP" tag  │ (identical in type 73 and type 74)
  +0x14  u32    0x7a (122)              │
  +0x20  u32    a small count           │
  +0x28..+0x50  more ptr/count fields  ─┘
  +0xf0  Vec4   streaming-extents min   (x,y,z, .w duplicates .x)
  +0x100 Vec4   streaming-extents max
  +0x110 Vec4   entities-extents min    (nested inside streaming)
  +0x120 Vec4   entities-extents max
  ```

  The **entities-extents AABB at +0x110** is the authoritative bound: every
  entity position in the resource lies inside it. A `mapdata-probe 73` pass finds
  this nested double-AABB at the fixed +0xf0 slot for **60.9%** of resources and
  by header scan for most of the rest; validating it (both boxes well-formed,
  entities nested in streaming) is the fwMapData signature.

  **Reliable entity-transform parse (`mapdata-xform 73`) — VERIFIED IN READER.**
  For each resource: read the entities-extents AABB, then find the inline
  transform array by requiring each record's leading **Vec3 position (at
  record+0x00)** to lie inside that AABB, lock onto the dominant record stride
  from the spacing of in-AABB hits, and keep the longest on-lattice run. Position
  is at record+0; a `world-coords` cross-check independently finds the same
  clean position rows (e.g. a stride-**0x90** resource: (−5980.6, 4491.1, 16.3),
  (−5968.0, 4555.5, 13.0), (−5992.4, 4484.3, 18.5)… one record every 144 bytes).
  Across the archive this extracts **94,475 entity records in 3,882 resources**,
  spanning X[−11900..4674] Y[−8448..10201] Z[−2540..1700]. Record strides cluster
  by entity format: **0x90** (1213 resources, independently world-coords
  validated), 0x2c, 0x20, 0x30, 0x24, 0x28. These load through the committed
  editor pipeline (`--world-region`) and render offscreen (4 km slice = 89,989
  streamed, 88,000 after LOD, 81 MB peak).

  **Independent validation (four angles).** (1) Per-resource: every position lies
  inside that resource's own CMapData entities-extents AABB. (2) Stride: records
  sit on a fixed lattice recovered from the data, not a fixed guess. (3) The
  stride-0x90 family is reproduced by a separate `world-coords` world-scale-triple
  scan. (4) Cross-layer: **94,474 of 94,475** positions (100.0%) fall inside the
  *independently derived* type-6 bounds world extent (X[−10240..9126]
  Y[−8704..11863] Z[−7346..7761]); only 1 falls outside. Two separately-built
  datasets agreeing is strong evidence the positions are world-coherent, not
  noise. **Caveat:** this validates the *positions*, and 94,475 is a validated
  **representative set**, not a proven complete census — resources whose array
  does not stride-lock cleanly are skipped, and some strides may be partial.

  **Correction to the earlier `mapdata-entities` figure.** The previous probe
  scanned for a unit quaternion with a world-scale position before it and
  reported **46,735** placements. Re-validated against each resource's own
  entities-extents AABB, only **142 of those 46,735** candidates (0.3%) actually
  fall inside the engine's declared entity extents — the rest were orthonormal
  rotation-matrix rows and sliding float matches. The quaternion heuristic is
  therefore **not** a reliable entity count; the AABB-gated, stride-locked
  `mapdata-xform` parse above replaces it. (The `mapdata-entities` command now
  also reports the AABB-confirmed subset so the two agree.)

  **Still open: the archetype reference per record.** A record holds, after the
  position, a probable archetype name-hash (e.g. field +0x0c) plus scale and
  flags, but it resolves to a **type-74 archetype**, not directly to a type-2
  drawable, so matching record fields against the drawable name-hash set yields
  ~0. Reading the exact archetype-hash offset needs the `CMapTypes` archetype
  array parsed first (below).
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

## Evidence: entity → archetype → drawable reference chain (VERIFIED IN READER)

The link from a placed entity to its original mesh was traced statistically with
the reader's `arch-link` command. The method intersects small, clean candidate
sets against the words that occur in type-74 (`CMapTypes`) payloads, using a
false-positive baseline, so a few-thousand-member set is robust to noise.

Two filters make the signal legible. **Floats are excluded** — a name hash
(joaat) is a uniformly random 32-bit value, while coordinate/scale/lodDist
floats cluster in a constrained exponent band; counting them swamps the real
overlap. And candidate offsets are **segmented by stride family**, because each
family lays its records out differently.

Findings (reader run over the owner's `levels.rpf`; 5,407 type-73 and 5,672
type-74 resources scanned; type-74 word set 40.0 M; type-2 drawable key set
162,733; chance that a random hash is in type-74 ≈ 0.93 %):

1. **The entity record carries a direct archetype reference (a name hash), at a
   fixed offset per stride family** — *not* an index into a contiguous local
   table. The "local table" model was tested and **refuted**: the 245,629
   non-float hash runs (length ≥ 4) found across type-73 resources resolve into
   type-74 at only **2.0 %** (≈ chance). Instead, one record offset per family
   holds values that resolve into type-74 far above chance:

   | stride | records | field   | distinct refs | in type-74 |
   |--------|---------|---------|---------------|------------|
   | 0x20   | 82,417  | +0x1c   | 659           | 74.8 %     |
   | 0x90   | 11,397  | (none in 0x04..0x40) | 2  | — (flag field) |
   | 0x2c   | 11,262  | +0x20   | 947           | 58.9 %     |
   | 0x24   | 6,693   | +0x20   | 79            | 98.7 %     |
   | 0x28   | 4,259   | +0x3c   | 95            | 95.8 %     |
   | 0x30   | 4,048   | +0x34   | 368           | 57.9 %     |
   | 0x40   | 554     | +0x30   | 38            | 94.7 %     |
   | 0x60   | 354     | +0x1c   | 24            | 100 %      |

   Reference cardinality is low because placements reuse archetypes heavily
   (hundreds of instances per distinct prop). The cleanest families (0x24, 0x28,
   0x40, 0x60) resolve at 95–100 %. The union of family-winner references that
   resolve into type-74 is **1,809 hashes**. The 0x90 family (the
   world-coordinate-validated one) exposes no hash in 0x04..0x40 — its archetype
   reference sits elsewhere and is still open.

2. **Type-74 archetype defs are variable-length, ~0x38–0x50 bytes.** Taking the
   1,809 references as a probe set, every one of the 5,672 type-74 resources
   contains ≥ 2 of them, and the gaps between consecutive references peak at
   **0x38** (2.57 M), then 0x50, 0x48, 0x30 — the base-def stride plus the
   internal field gaps of the different archetype subclasses.

3. **Each def's name hash is followed by a drawable reference ≈ +0x40.** Probing
   a small window after each archetype name hash for a value that is a known
   type-2 drawable key, the delta histogram peaks at **+0x40** (312,854) and
   **+0x44** (312,761), then +0x34/+0x28/+0x2c. Against the 162,733-key drawable
   set the per-delta chance is ≈ 0.004 %, so these are genuine references: the
   archetype def points at a **type-2 drawable by name hash**.

Together these trace the chain end to end as a name-hash reference sequence:
**entity.record[+familyOffset] → type-74 archetype def → def[≈+0x40] → type-2
drawable (geometry) → material/texture**. Positions were already reliable; this
locates the per-object *mesh* reference. What remains (next slice) is a
byte-level confirmation of the def layout per archetype subclass and a resolver
that walks the chain for a concrete region — the point at which a *textured*
world region, not a placement box, can be rendered.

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
- **Archetype association — TRACED (VERIFIED IN READER), resolver NEXT.** The
  entity → archetype → drawable chain is now located statistically (see "Evidence:
  entity → archetype → drawable reference chain" above): the entity record holds
  an archetype **name hash** at a per-stride-family offset, each type-74
  archetype def (~0x38–0x50 bytes) is keyed by that hash and carries a **type-2
  drawable name hash at ≈ def+0x40**. The remaining work is (a) a byte-level
  confirmation of the def layout per archetype subclass (`CBaseArchetypeDef` vs
  time/MLO variants) to pin the exact name/drawable offsets, (b) the 0x90
  family's archetype reference (absent from 0x04..0x40), and (c) an actual
  resolver that walks `entity → archetype def → drawable → geometry` for a
  concrete region. That resolver is the gate for rendering a *textured* world
  region (not placement boxes): positions are reliable and the mesh reference is
  now located, but the per-object mesh is not fetched until the resolver exists.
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
