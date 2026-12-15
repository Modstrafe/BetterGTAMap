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
  - **Empirical decode (Cycle 30h, `res-hex` + `tile-drawable` + `bvh-inner` on
    `levels.rpf`, 7,512 type-6 tiles / 861 MB).** The type-6 header is a
    world-positioned container: a **world AABB / transform block at +0x20..+0x58**
    (sample: min ≈ (-6386, -952, -2.86), centre ≈ (-6352, -914, -1.33) m), a
    scale lane `1,1,1,1` at +0x60, a **pointer table at +0x70/+0x78/+0x80/+0x88**,
    then **quantized BVH node records from ≈ +0xb0** (16-bit min/max + child/axis
    words, e.g. `02c60293 ffff0294 …`). Crucially, the geometry is **NOT an
    embedded `rmcDrawable`**: `extract_drawable` yields **0 geometry in 400 tiles**
    both at the root and at **every** 8-byte offset and **every** stored pointer
    (exhaustive `bvh-inner`). So type-6 stores its triangles in the **BVH's own
    quantized leaf format** (dequantise by the +0x14 scale and +0x20 AABB origin),
    which needs a **dedicated decoder** — the standard vertex-buffer path cannot
    read it. This is the base roads/terrain/footprint layer and the next geometry
    RE target alongside the texture store.
  - **Format identified = RAGE `phBound` family (quantized collision/base geometry).**
    Decoded header fields on a sample tile: **+0x14** f32 radius-around-centroid
    (≈ 48.7 m, matching the ~68 m tile span); **+0x20** Vec4 `BoundingBoxMax`,
    **+0x30** Vec4 `BoundingBoxMin`, **+0x40** Vec4 centroid (= exact midpoint of
    min/max), **+0x50** Vec4 CG offset; **+0xb0** a **16-byte quantized BVH-node
    array** (u16 min/max per axis + child/axis words); a **geometry sub-object**
    reached via the header pointers (here near +0xfa00) holding a transform matrix
    then a **quantum ≈ 0.0006 and a world offset**. Triangles are therefore
    **u16-quantized vertices** dequantised as `pos = v_u16 · quantum + offset`,
    indexed by a `phPolygon` array. **To write the decoder, the one remaining
    unknown is the exact vertex-count / polygon-count / vertex-array / polygon-array
    offsets** — read them from the exe's `BvhDrawableStore` / `phBound` parser
    (REA) or locate them empirically, then emit a triangle mesh (untextured but
    authentic shape: ground, roads, building footprints).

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

## Evidence: type-74 archetype def → drawable link (VISUALLY VERIFIED); entity → archetype (PARTIAL)

The link toward a placed entity's mesh was investigated with the reader's
`arch-link` command, which intersects small, clean candidate sets against the
words in type-74 (`CMapTypes`) payloads with a chance baseline, then dumps the
bytes of real defs. Getting a legible signal required two corrections to the
method, recorded here because the first pass over-claimed.

**Filtering (two corrections).** (1) *Floats* — a name hash is a uniformly random
value, while coordinate/scale/lodDist floats cluster in a narrow exponent band;
counting them swamps the overlap, so the float band is excluded. (2) *Structural
constants* — a first pass still admitted values like `0x00010001`, `0xffff0000`,
`0x01000000` (NaN padding, packed counts/flags). These are **not** name hashes,
yet they occur in every resource, so they resolved into type-74 at ~100 % and
**inflated an apparent "entity archetype field" that was mostly constants**. A
joaat/murmur name hash has all four bytes populated; the fix rejects any value
with a zero byte. (Run scope: 5,407 type-73 and 5,672 type-74 resources; type-2
drawable key set 162,733; chance a random hash is in type-74 ≈ 0.93 %.)

### Type-74 archetype def layout — VISUALLY VERIFIED

Dumping the bytes of real defs (anchored on strict, all-bytes-populated hashes)
shows a consistent structure, e.g. a def keyed by name hash `0x6256e150`:

```
+0x00  name hash            (per-def, high entropy; repeated at +0x08)
+0x04  small count (1/2)
+0x20  64-bit reference pair (lo,hi), duplicated          — not a drawable key
+0x40  64-bit DRAWABLE reference (lo,hi), duplicated       — both halves are
       type-2 drawable-store keys
... mostly-zero padding; def-to-def stride is subclass-dependent
```

Confirmed points:

- **References are 64-bit name hashes** (the engine's `name_hash64`, MurmurHash3
  x64 h1), stored as two 32-bit halves and frequently **duplicated** (LOD slots,
  with a small count field). The reader's type-2 key set holds both halves, which
  is why a drawable reference lights up as two adjacent "drawable keys".
- **The drawable reference is identifiable and real:** across dumped defs the
  pair at the drawable slot (`0x8bd74105`/`0x0463a7e7`, `0x9734761e`/`0x2fd491ac`,
  …) has *both* halves in the 162,733-key type-2 set — chance ≈ 0.004 % per word —
  and it varies per def. So **the archetype def points at a type-2 drawable by
  64-bit name hash.** The aggregate delta histogram puts the drawable reference
  at roughly def+0x40..+0x68 (subclass-dependent); the def-to-def stride ranges
  ~0x114–0x2a0 B, with 0x20 the dominant *internal* (duplicated-pair) gap.

### CMapData container layout — VERIFIED IN READER

Dumping a type-73 resource header (`mapdata-hdr`) shows the `CMapData` container
directly. A 461-record resource:

```
+0x00  (vtable, nulled in the paged resource)
+0x08  -> block A  (small-int count/header block)
+0x10  0DRP tag + 0x7a                      (resource magic, as elsewhere)
+0x28  -> block B  array of {name_hash64, flags=0x300, ptr, size} @ stride 0x20
+0x38  -> block C  array of {hash/u32, size, ptr} @ stride 0x10  (data chunks)
+0x40  -> block D
+0x48  packed element counts (e.g. 0x0000_0007_0000_000b -> 11, 7)
```

Block B's leading entries (`0xf14a15be/0x5b41a8ba`, `0x87ac4538/0x34e1452b`, …)
are **identical across different CMapData resources** — a shared reference table
(engine/type references present in every map container), each entry a 64-bit name
hash plus a pointer and size. These block pointers — not a guessed record offset —
are the structural route to the per-resource archetype list.

**Caveat on the entity-array lock.** `stride_lock` (the AABB-gated position
finder) can mis-locate on a resource whose header/count region or a rotation /
normal-matrix array (values like `1.0`, `0.683`, `-0.259`, and near-zero floats
such as `0xb58637bd` ≈ −1e-6) falls inside the entities-extents AABB — it locked
this resource's "entity array" at +0x44, which is counts + matrix rows, not
positions. The aggregate `mapdata-xform` positions still pass the independent
type-6 extent cross-check (94,474/94,475 inside) and stride-0x90 is world-coord
validated, so most placements are real; but **per-resource lock quality varies**,
especially for small or rotation-heavy resources, and should not be trusted
record-by-record without the block-pointer parse.

### Entity → archetype — PARTIAL (earlier claim corrected)

The "contiguous local archetype table" model is **refuted** (per-resource
non-float hash runs resolve into type-74 at ~2 %, ≈ chance). After the
constant-filter fix, several **small, clean stride families still hold a real
reference into type-74** at a fixed record offset — strong candidates for the
per-entity archetype reference:

| stride | records | field  | distinct refs | in type-74 |
|--------|---------|--------|---------------|------------|
| 0x24   | 6,693   | +0x20  | 73            | 100 %      |
| 0x40   | 554     | +0x04  | 14            | 100 %      |
| 0x60   | 354     | +0x1c  | 23            | 100 %      |
| 0x28   | 4,259   | +0x3c  | 84            | 98.8 %     |
| 0x30   | 4,048   | +0x34  | 162           | 85.2 %     |

**The family analysis was partly a red herring.** Dumping actual resources
(`mapdata-hdr`) shows the stride-based "families" from `arch-link` mix two very
different resource kinds, and the aggregate offsets were unreliable:

- A **stride-0x20** resource has a **degenerate unit AABB** (`X[-0..0] Y[-0..1]
  Z[-1..0]`) and records full of rotation-matrix values (`1.0`, `0.683`,
  `-0.259`) — it is **not a world-placement tile** (normalized/local data,
  likely interior/instance). Its "archetype field" was diffuse because it holds
  no world placements at all.
- The "stride-0x90 archetype field +0x08" was just **position Z** (a float),
  with |E|=2 noise — meaningless.

### Entity record layout — real placement family (VERIFIED IN READER)

A **stride-0x90** resource with a real AABB (`X[-696.2..-693.3] Y[6642.4..6645.6]
Z[1.7..3.7]` — a genuine street cluster, 9 entities) decodes cleanly, giving the
first trustworthy per-entity layout (record = 0x90 B):

```
+0x00  position Vec3   (e.g. -695.35, 6644.28, 2.84 — real world metres)
+0x10  packed sizes    (0x0090, 0x0018)
+0x1c  1.0, 1.0        (scale?)
+0x38  small flag (0x0e)
+0x3c  64-bit reference (e.g. 0xd67c630d / 0xf6d53268 — huge-magnitude = a hash,
       not a float; constant across this resource's entities): the archetype /
       drawable reference candidate (arch-link scored +0x3c at 52 % into type-74)
+0x48  per-entity varying id/index (0x3624, 0x360f, …)
+0x60..+0x7c  rotation quaternion (e.g. -0.707, 0.707 = a 90° turn) + more
```

So for the **real** family the per-entity archetype reference is a 64-bit hash at
**record+0x3c**, and the record also carries a **quaternion rotation** (~+0x70) —
the rotation that was previously UNKNOWN. This supersedes the stride-family
offset table above for placement data.

**Net:** archetype→drawable is confirmed in bytes; for real placements the entity
record carries position (+0x00), a 64-bit archetype/drawable reference (+0x3c),
and a rotation quaternion (~+0x70).

### Direct entity → drawable reference + placement count correction (VERIFIED IN READER)

`entity-ref` tests, over real-placement resources only (non-degenerate
world-space AABB), whether a record holds a **64-bit pair whose both halves are
type-2 drawable-store keys** at each offset. Result: **record+0x78 resolves at
18.0 %** (2,489 of 13,819 records), every other offset ≈ 0 %. Both halves of a
random 64-bit landing in the 162,733-key drawable set is ≈ 0 % by chance, so this
is a **real, direct drawable reference** for ~18 % of placements; the remaining
~82 % reference their drawable **through the type-74 archetype** (the def+0x40
link). So the resolver has two paths: primary `entity → archetype → drawable`,
plus a direct `entity.record+0x78 → drawable` for the ~18 % subset — a good first
textured subset to render.

**Placement-count correction.** Filtering to real (non-degenerate) AABBs yields
**1,798 placement resources / 13,819 records** in the walked archive, far fewer
than the earlier 94,475 — that figure conflated normalized/matrix
(non-placement) resources (unit AABBs). The true world-placement count sits above
13,819 (the ≥5 m AABB-span filter also drops tight clusters) but well below
94,475. Treat 94,475 as an upper bound that includes non-placements.

Remaining: a resolver that, for a region, reads each placement (position +0x00,
quaternion ~+0x70) and resolves its drawable — directly (+0x78) or via the
type-74 archetype def — then fetches the type-2 drawable geometry (already 100 %
decoded, with UVs) and textures (BC7/BC6H already decoded) and emits a neutral
`MeshData`+`TextureData` scene for MapMaster Studio. That render is the gate.

### Full-value reference test — +0x78 is a drawable key; archetype route corrected (VERIFIED IN READER)

`entity-ref2` tightens the above by testing **full 64-bit `name_hash64`
membership** at every record offset, separately against the type-2 drawable key
set (81,367 keys) and the type-74 archetype key set (5,672 keys):

- **Drawable (type-2):** `record+0x78` matches a **full** drawable `name_hash64`
  at **18.0 %** (same 2,489 records as the half-test), every other offset ≈ 0 %.
  So +0x78 holds a *genuine, complete* drawable name hash — not two coincidental
  halves — and can be looked up directly in the type-2 TOC.
- **Archetype (type-74):** **≈ 0 % at every offset** (peak +0x50 = 0.1 %). This
  **corrects** the earlier assumption that the ~82 % non-+0x78 placements carry a
  type-74 archetype `name_hash64` at a fixed record offset (e.g. +0x3c). They do
  not. The +0x3c 64-bit value (constant `0x4030caf3_d67c630d` across sampled
  stride-0x90 records) is therefore **not** a type-74 def key; the entity→
  archetype reference must be a joaat/32-bit hash or a **local index into the
  `CMapData` header's own archetype table**, resolved via the header block
  pointers — not a record-offset `name_hash64`. This is now the primary open RE
  problem for the ~82 % (and for building shells).

### Archetype defs are EXTERNAL to levels.rpf — the "local archetype table" is refuted (VERIFIED IN READER)

`arch-table` tested the last standing in-resource hypothesis: that a `CMapData`
header block pointer leads to a per-resource archetype **dependency table** (an
array of archetype `name_hash64`, a subset of the type-74 key set) that the
entity record indexes. For each real-placement `CMapData` it builds the type-74
key set (5,672) and the type-2 key set (81,367), follows every in-range header
block pointer (offsets 0..0x100), reads each block as a `u64` array at stride 8
and 0x20, and also scans the **whole resource** for any key of either kind.

Result over 10 real-placement resources (stride-0x70/0x90 families, genuine
world AABBs): **not one type-74 archetype key appears anywhere in any resource**
(whole-resource count = 0 in all 10); the only keys present are a handful of
**type-2 drawable** keys (8, 4, 2, 0, …) — i.e. exactly the direct +0x78
references for the ~18 % subset, and nothing else. No header block is an array
of archetype keys (contiguous-run = 0, total-in-1024 = 0 for every block).

**Conclusion.** A `CMapData` resource carries **no archetype `name_hash64`
anywhere** in its bytes, and no header block is an archetype-key array — so the
per-entity archetype reference is **not** a `name_hash64` at a fixed offset, and
there is **no local archetype table** inside the resource. This refutes the
"local archetype table in `CMapData`" model. The only inline reference these
resources carry is the direct `record+0x78 → type-2 drawable` `name_hash64`,
which is why it alone renders today.

### Global `name_hash64` test — the link is joaat-32 or an index, not any `name_hash64` (VERIFIED IN READER)

`arch-global` extends the key set beyond `levels.rpf`: it builds the type-74
`name_hash64` set across `levels.rpf` **plus** `common.rpf`, `data.rpf` and
`packs.rpf`, then re-runs the per-record-offset `name_hash64` membership test
(as in `entity-ref2`) over `levels.rpf`'s 1,798 real-placement resources (13,819
records) against that union. Two facts fall out:

- **The archetype defs are essentially all in `levels.rpf`.** `common.rpf` and
  `data.rpf` contribute **0** type-74 keys and `packs.rpf` only **+2**; the union
  is 5,674 vs `levels.rpf`'s 5,672. So the earlier "global-types package in
  another archive" guess is **wrong for the archetype store** — levels.rpf holds
  the 5,672 archetype defs the world placements use.
- **No `name_hash64` is the link, even globally.** The per-offset match against
  the global set stays flat at **≈ 0 %** (peak `record+0x50` = 0.07 %, noise),
  and only **51 of 1,798** resources contain *any* global type-74 key anywhere.

**So the entity→archetype reference is NOT a `name_hash64` in any form.** The
archetypes live in `levels.rpf` and are referenced by either a **joaat-32** hash
or a **local slot index** — resolved to the type-74 def through the engine's
name→slot map at load. This is a materially sharper statement of the open problem
than before.

### Entity → archetype IS `record+0x0c` = a joaat-32 archetype name (VERIFIED IN READER)

`arch-joaat` validates the joaat-32 hypothesis against a near-zero-baseline
**def-name** set. It builds two key sets from the type-74 payloads: (a) ALL
distinct 4-byte-aligned hash-like `u32` (53.1 M values, random-hit baseline
**1.237 %**), and (b) the **def-name** set — a value `V` that repeats at `o` and
`o+8` with a small count (1..16) at `o+4`, matching the documented
`CBaseArchetypeDef` header (name@+0x00, count@+0x04, name@+0x08). Set (b) is
226,435 values, baseline **0.0053 %**. It then reports, for each entity-record
32-bit offset over the 1,798 real-placement resources (13,819 records), the
fraction of records whose hash-like `u32` there is in each set:

| record offset | vs ALL (base 1.24 %) | vs DEF-NAME (base 0.0053 %) | reading |
|---------------|----------------------|------------------------------|---------|
| **+0x0c**     | **66.81 %**          | **66.40 %**                  | **joaat-32 archetype name** |
| +0x78         | 60.60 %              | 0.00 %                       | low half of the direct drawable `name_hash64` |
| +0x7c         | 52.62 %              | 0.03 %                       | high half of the direct drawable `name_hash64` |
| (every other) | ≤ 4.7 %              | ≤ 0.11 %                     | noise |

**`record+0x0c` matches a type-74 def NAME in 66.4 % of records — a ~12,500×
enrichment over the 0.0053 % baseline**, while every other offset is at noise and
the drawable-reference halves (+0x78/+0x7c) correctly collapse to ~0 % against the
def-name set (they are drawable keys, not archetype names). So the per-entity
archetype reference, which `arch-table`/`arch-global` had narrowed to "joaat-32 or
index", is now pinned: **`record+0x0c` is a joaat-32 archetype-name hash** that
keys a `levels.rpf` type-74 `CBaseArchetypeDef`. The 66 % (not 100 %) is expected:
the real-placement records mix strides (0x70 / 0x90) where +0x0c means different
things, and the ~18 % pure +0x78 direct-drawable placements carry no archetype
ref. This is the long-standing WORLD-02 entity→archetype link, validated from
bytes with a controlled baseline (no asset name strings used).

### Full chain resolved — archetype route reaches 50.8 % of placements (VERIFIED IN READER)

`arch-resolve` completes and **measures** the chain. It builds (a) the type-2
drawable `name_hash64` set (81,367), then (b) a `joaat-32 → drawable name_hash64`
map by walking the type-74 defs: for each `CBaseArchetypeDef` (name@+0x00 /
repeat@+0x08 / count@+0x04 pattern) it scans the def body (next 0x100 B) for a
64-bit value that is a type-2 drawable key and records `def-name joaat → that
drawable`. That yields a **78,659-entry** map. It then walks `levels.rpf`'s 1,798
real-placement resources (13,819 records) and, per entity, resolves the drawable
two ways:

| route | records | share |
|-------|---------|-------|
| direct `record+0x78 → type-2` | 2,489 | **18.0 %** (unchanged — sanity check) |
| have a `record+0x0c` archetype joaat | 9,255 | 67.0 % (matches `arch-joaat`) |
| **resolved `+0x0c → def → drawable`** | **7,016** | **50.8 %**, **1,590 distinct drawables** |

So the archetype route lifts resolvable placements from **18 % → ~51 %** and, more
importantly, pulls in **1,590 distinct drawables** — real geometry variety
(building shells, not just the +0x78 rock/prop scatter). The chain
`entity.record+0x0c (joaat-32) → type-74 def → drawable name_hash64 → type-2
geometry` is therefore established end-to-end in the reader. (The def-name pattern
is permissive, so the raw "defs found" count is inflated; the 50.8 % resolution
and the 1,590 distinct drawables are the meaningful figures, far above any
coincidental baseline — the map covers 78,659 / 2³² joaats ≈ 0.002 %.)

### `region-scene` integrated: combined routes + spatial aggregation (VERIFIED IN READER / VISUALLY VERIFIED, intermediate)

`region-scene` now resolves placements by **both** routes and assembles a scene by
**world-space aggregation** instead of from one resource (each real-placement
`CMapData` is only ~5–9 entities, so a building-rich block spans many). It (1)
builds the `joaat → drawable` map, (2) walks all real-placement resources and
collects **every** resolvable placement with its world position (direct `+0x78`
preferred, else archetype `+0x0c`), (3) bins placements into 150 m XY cells and
takes the **densest 3×3 cell block** (`VODKA_REGION_SKIP` steps to the Nth-densest),
(4) extracts the type-2 geometry for the block's drawables and bakes world
positions into a neutral `.mmscene`.

Measured on `levels.rpf`: **7,496** resolvable placements collected; the densest
~450 m block holds **192 placements (64 direct + 128 archetype), 86 distinct
drawables, 168,563 vertices / 142,309 triangles**, world AABB ≈ 440 × 446 m, Z
1.3 … 26.4 m. Rendered offscreen through the **production GPU renderer**
(`--render-scene-gl`, RTX 5060 Ti, windowless) and from four studio angles.

**Honest visual assessment (do not over-claim).** The archetype route doubles the
instance count over direct-only (128 vs 64) and the drawable set *does* contain
genuine building shells — the vertex distribution over the 86 drawables is min 8 /
median 148 / **max 13,257**, with 8 drawables ≥ 4,700 verts (building-sized). **But
the rendered block reads as predominantly small-object scatter (props, kerbs,
fences), not a coherent building-rich cityscape:** the median drawable is 148
verts, and the densest-by-count cell is dominated by that prop/detail layer. So
geometry, placement and the production render path are confirmed on authentic data,
but **a representative building region is NOT yet demonstrated** — this is
intermediate. Evidence PNGs are kept locally only (git-ignored
`docs/research/renders/`); no proprietary asset is committed or distributed.

**Refinement attempted and REFUTED (Cycle 30f):** ranking cells by resolved
drawable **resource `virtual_size`** (and picking the largest-by-size drawable per
def) to favour buildings over props **regressed** — the top cell held 11
placements / 7 drawables / 717 verts (max 125). A drawable's `virtual_size`
counts its shader and texture pages, so it is **not** a proxy for vertex count;
reverted to density + first-type-2-drawable (the 192-instance block above). A real
building-mass ranking needs an up-front **extraction** pass to read true vertex
counts per drawable before cell selection (future `VODKA_REGION_BY_VERTS`), traded
off against runtime. Orientation is still baked identity (rotation undecoded).

**Textures (MAT-02) — located.** On this block the diffuse resolve decoded **0**
textures; the archive-wide type-5 walk reached only **270** dictionaries from the
top of `levels.rpf` and matched **none** of the drawables' texture-hash
candidates. World building diffuses are therefore **not** in the reachable type-5
dictionary path — they are in the undecoded **type-4/67 main-world texture store**.
Embedded grcTexture headers are rare in world drawables (1 of 86) and the single
hit parses to non-mult-of-4 dims (2055×2762, dxgi 54 — not a BC albedo), so the
embedded route is not the main path. Next MAT-02 step: RE the type-4/67 store.

### Region resolver → neutral `.mmscene`; offscreen textured render (VERIFIED IN EDITOR)

The resolver and its render target now exist end-to-end for the directly-
resolvable (+0x78) subset:

- **Reader `region-scene`** (git-ignored) picks the **densest** real-placement
  `CMapData` resource (most +0x78-resolvable records), reads each entity's world
  position (+0x00) and direct drawable hash (+0x78), resolves and decodes the
  authentic type-2 drawable geometry (positions, UVs, indices — already 100 %),
  bakes the world transform into the vertices, and writes a neutral **`.mmscene`**
  — world-space metres, UVs, indices and decoded RGBA texture blocks only, **no
  asset names, hashes or keys**. Orientation is baked **identity** for now (see
  rotation open item); position is verified in-AABB.
- **`.mmscene` format** (little-endian): magic `"MMSCENE1"`, `u32` texture_count
  then `{u32 len, mmtx bytes}` each (`"MMTX",1,u32 w,u32 h,RGBA8`), `u32`
  mesh_count then `{u32 vcount, vcount×(f32 x,y,z,u,v), u32 icount, icount×u32,
  i32 texture_index}` each. Written by the reader, consumed by the editor.
- **Editor `sceneraster` / `--render-scene`** (tracked, unit-tested) is a
  **software, perspective, z-buffered, textured/shaded rasteriser** that renders
  an `.mmscene` to a PNG with **no GL context and no window** — the offscreen
  acceptance-render path. A per-drawable solo render of a resolved street-detail
  drawable shows **solid, coherent, correctly-shaded low-poly rock geometry**,
  confirming the archive→decode→scene→render chain reproduces authentic 3D world
  geometry at authentic world coordinates. Peak memory ≈ 20–30 MB.
- **Editor `worldscene` / `--scene-info` + `VODKA_WORLD_SCENE`** (tracked,
  unit-tested) loads an `.mmscene` into the **renderer's own scene types**
  (`MeshInstance`/`MeshData`/`TextureData` — flat per-face normals generated, UVs
  kept, region recentred on its middle) so the **interactive glow viewport** draws
  an authentic region alongside the map tiles (the path the software rasteriser
  does not exercise). `--scene-info` validates every built mesh headlessly.

### Texture storage — located (the standing WORLD-02 blocker)

A **persistent, resumable texture index** (reader `tex-index` → `.mmtexidx`:
numeric hashes + absolute resource offset + chunk framing + dictionary slot, **no
names/keys/pixels**) with **random-access decode-by-hash** (`tex-decode`, needs no
keys — only the TOC is encrypted) is **VERIFIED IN READER**: it decoded an
authentic 2560×1440 BC7 image from `textures.rpf` straight by hash.

**Texture storage is split by archive family** (established by `dict-probe`,
`tex-scan`, `cipher-probe`, `drawable-probe`, and per-archive `tex-index`):

- Drawables carry a shader group but **0 embedded texture dictionaries**; levels.rpf
  is **not** encryption-gated (≈ 0 ciphered resources). So textures are external.
- **type-5 dictionaries (decodable today)** live in the game's `pack/` directory:
  `pack/core_restofworld/core_restofworld.rpf` holds **145 type-5 dicts / 217
  textures / 99 albedo-sized BCn** (indexed + VERIFIED). `textures.rpf` type-5 is
  **UI / loading art** (1,972 hashes; a decoded one is a loading screen).
- **The main-world albedo store is NOT type-5.** `levels.rpf` has only **9
  distinct** type-5 hashes (system textures); `pack/story000/story000.rpf` (20 GB)
  and top-level `packs.rpf` have **no type-5 at all** — instead large **type-4 /
  type-67 / type-78** resources (story000: type-67 ≈ 1.5 GB, type-78 ≈ 0.6 GB)
  that `parse_dictionary` does not decode (garbage dims) and that `tex-scan` reads
  as mostly noise. The resolved placement regions (one levels.rpf package of
  billboards/props) reference **this** store, so index resolution of them yields
  only small generic textures (a 4×4 engine default, filtered out at ≥64 px; a
  64×64) — **not** the authentic materials.

**`levels.rpf` type census (Cycle 30g, `type-census` @4 GiB descent, first 60,000
resources, depth-first).** Abundant resource types by count / stored size:
type-2 drawable **15,014 / 3,505 MB**; type-3 **15,843 / 1,249 MB**; type-6
BvhDrawable **7,512 / 861 MB**; type-73 CMapData **17,602 / 388 MB**; type-4
**1,315 / 307 MB**; type-74 **620 / 64 MB**; type-11 **607**; type-104 **1,476 /
0.5 MB**; type-67 **11**. **No type-5 appears in the first 60,000** — the classic
txd is peripheral in `levels.rpf`. New structural facts about the candidates:

- **type-3 (≈ 1:1 with drawables)** is **not** a texture dictionary (`dict-probe`:
  0 parsed of 20,000). Its root is a small **pointer table** (five 8-byte block
  pointers at +0x08/+0x10/+0x18/+0x20/+0x28, counts `0x00010001` at +0x30/+0x34)
  over a small physical block (e.g. virt 6,528 / phys 4,928). `tex-scan` over it is
  **mostly false positives** (598 "headers", only **8** power-of-two dims; samples
  like 16384×16023 dxgi 61 are noise). So type-3 is a per-drawable *shader/param*
  resource, not the albedo store.
- **type-104** is a **descriptor / tile table**, not pixels: virtual-only (phys 0),
  a **0x10-stride array of records** each `{0x00800080 (= 128×128), offset, …}`
  with monotonically rising offsets; `tex-scan` finds **0** texture headers in it.
  This is the shape of a **virtual-texture page table** (128×128 pages), which
  would make the main-world material system feedback-streamed rather than a
  directly indexable dictionary.
- **type-5 parser re-validated**: `data.rpf` yields **880 textures = 880 distinct
  hashes**, real BC1/BC3/BC7 (UI/frontend art) — so the reader's dictionary layout
  is correct; `levels.rpf` type-5 diverging to **9 distinct** hashes is a property
  of *those* resources (dxgi-56 data/height textures), not a parser bug.

**Next RE target (the standing texture blocker):** the main-world albedo store in
`levels.rpf` is **not** a classic dictionary. The strongest lead is **type-104 as a
virtual-texture page table** (128×128 pages) backed by a pixel store (candidate:
the physical pages of type-3/type-4), plus the `story000.rpf` **type-67/78**
streaming-texture resources noted above. Decode one of these headers, and parse the
**drawable shader-group texture-slot** for the exact per-material diffuse hash. The
index + decode-by-hash + association plumbing is ready and will resolve immediately
once that store decodes; cross-archive type-5 already resolves (core_restofworld).

**Still not done (so WORLD-02 is not satisfied):** (a) *textures* — the type-4/67
store above. (b) *Representative content* — the +0x78 subset is ~18 % (terrain
detail / props); **building shells arrive via the archetype route**, still open.
(c) *Orientation / scale* — a packed rotation sits near record +0x60..+0x78 (e.g.
+0x74 ≈ 0.996) but its exact representation is undecoded; baked identity for now.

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
- **Rotation — PARTIAL; scale — likely +0x1c.** A stride-0x90 entity record
  carries a packed rotation near **record +0x60..+0x78** (small floats, e.g.
  +0x74 ≈ 0.996) and a probable **scale pair at +0x1c** (`1.0, 1.0`), alongside
  position at +0x00. The exact representation (full quaternion vs 2-float heading
  vs 3×2 matrix) is **not yet decoded**, so `region-scene` bakes **identity**
  orientation for now; a naïve "unit 4-float" probe false-locks on the count
  fields at +0x10, so orientation must be pinned structurally, then verified by
  the offscreen render. Positions (+0x00) are reliable and in-AABB.
- **Archetype → drawable — CONFIRMED (VISUALLY VERIFIED); entity → archetype —
  PARTIAL.** See "Evidence: type-74 archetype def → drawable link" above. A
  type-74 archetype def is keyed by a `name_hash64` at def+0x00 and carries a
  **64-bit drawable reference** (both 32-bit halves are type-2 drawable-store
  keys) around def+0x40, with references duplicated across LOD slots. The
  entity→archetype half is now **refuted on two hypotheses**: (1) `entity-ref2`
  finds a full type-74 archetype `name_hash64` at ≈ 0 % of every record offset,
  so the per-entity reference is not a type-74 *TOC key* at a fixed offset; (2)
  `arch-link2` tests whether the entity's hash-like record values appear *inside*
  type-74 def content and finds **no clear offset** (top fractions ≤ ~15 % are
  noise against an 8.4 M-value set; +0x3c does not stand out), so the archetype
  reference is **not a direct value match into type-74** either; and (3)
  `arch-table` shows **no `levels.rpf` type-74 key appears anywhere** in a
  real-placement `CMapData` (whole-resource count = 0 over 10 resources) and no
  header block is an archetype-key array — **refuting the "local archetype table"
  model**; and (4) `arch-global` shows the archetype defs are **in `levels.rpf`**
  (packs/common/data add ~0 type-74 keys; union 5,674 vs 5,672) yet the per-offset
  `name_hash64` match against that **global** set is still ≈ 0 %; but (5)
  `arch-joaat` then **identifies the link**: `record+0x0c` is a **joaat-32
  archetype-name hash** — it matches a type-74 `CBaseArchetypeDef` name (isolated
  by the name@+0x00/repeat@+0x08/count@+0x04 pattern) in **66.4 %** of records, a
  ~12,500× enrichment over the 0.0053 % baseline, while all other offsets are
  noise and the +0x78/+0x7c drawable-hash halves correctly score 0 % against the
  def-name set. **So entity→archetype = `record+0x0c` joaat-32 → `levels.rpf`
  type-74 def.** Remaining: (a) read the def body's drawable `name_hash64`
  (def+0x40 area, already shown) to complete `entity → def → drawable`; (b) build
  the per-archive `joaat → def-offset` map once; (c) extend `region-scene` to the
  archetype route (brings in the ~82 % and building shells). The direct +0x78
  route already renders (see "Region resolver → neutral `.mmscene`" above).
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
