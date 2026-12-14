# World placement format (WORLD-02)

How MapMaster Studio reconstructs an authentic world region from the game's own
level archives. This is the committed, reproducible record of the structural
findings; it carries no asset names, hashes, or keys — only the engine's own
class names (which already appear in the committed resource loader) and
structural byte offsets.

Status labels follow the project convention (NOT IMPLEMENTED … VERIFIED IN
GAME). Each claim below is labelled with how it was established.

## Summary

- **Placement layer — VERIFIED IN READER.** In the level archive's table of
  contents each resource carries a one-byte *type*. **Type 6** is the engine's
  BVH drawable store: each type-6 resource is world-positioned — its header
  carries a world-space bounding sphere and axis-aligned bounding box (radius at
  +0x14; world x,y at +0x20/+0x30/+0x40). The set of type-6 resources tiles the
  whole map, so type 6 is the world *positioning* layer.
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
- **Not placement — VERIFIED IN READER.** The "map data" family (type 73) is
  **not** a list of entity transforms. Dumping those resources shows a tagged
  hash/pointer metadata table (a four-byte tag at +0x10, hash pairs, pointers,
  and high-entropy name hashes), not positions/rotations/scales. The earlier
  working guess that placement was a classic entity-definition list in a
  separate map-data resource is therefore **refuted** by the bytes.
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
| `MapDataStore`       | 73                      | metadata table, **not** transforms |
| `MapTypesStore`      | 74                      | archetype/type definitions |

`MapDataStore`'s vtable shares slots 0–24 with `BvhDrawableStore` (the common
`fwAssetStore` base) and differs only at the slot-pool management slots
(allocate / free / is-valid). The resource *parser* for a map-data resource is
installed by a separate factory, not reachable cheaply from the store vtable —
which is consistent with type 73 being a metadata table loaded by the store,
not an entity-placement list.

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

## Open items

- **Positioning-layer ↔ geometry-layer link — NOT IMPLEMENTED.** The next slice
  is the association between a type-6 world-positioned bound and the type-2
  local geometry it places. A `bvh-inner 6` probe ruled out the simplest route:
  trying the plain-drawable decoder at every 8-byte offset 0..0x200 from the
  root, and through every stored pointer in the first 0x100 bytes, decodes **0%**
  of type-6 resources (the same probe decodes **100%** of type-2 at root+0x000,
  so the probe is sound). So **type 6 carries no embedded plain-drawable
  geometry at a shallow offset** — it is bounds-only (a BVH *over* drawables),
  and the link to type-2 geometry is an index/association, not embedded
  geometry. Resolving it (e.g. a BVH→drawable index, or matching a type-2 local
  extent to a type-6 world AABB) is the open work; the engine's BvhDrawable
  layout would settle it. Once linked, the existing GEOM-01/MAT pipeline renders
  each positioned tile directly (type-2 decode is already 100%).
- **Rotation & scale — UNKNOWN.** A type-6 tile gives position and AABB. Per-
  tile orientation/scale (if any beyond the AABB) is not yet parsed.
- **Archetype association — NOT IMPLEMENTED.** Linking a placed object to its
  `MapTypesStore` (type 74) archetype, and thence to original meshes, textures,
  and materials, for instanced (non-tile) objects.
- **Streaming / LOD — NOT IMPLEMENTED.** The type-6 BVH is preserved for a
  future spatial index, streaming set, LOD selection, and collision.
- **Interiors & doors — NOT IMPLEMENTED.** Hidden-interior discovery and door
  classification build on the above.

## Method note

All findings come from analysing the owner's own local game executable and
archives with the owner's keys, using authorized static analysis (the engine's
decompiled store-registration code) and direct reading of resource bytes. No
protected access control is circumvented. Engine class names and structural
offsets are recorded; asset names, content hashes, and keys are not.
