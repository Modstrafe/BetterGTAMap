# World placement format (WORLD-02)

How MapMaster Studio reconstructs an authentic world region from the game's own
level archives. This is the committed, reproducible record of the structural
findings; it carries no asset names, hashes, or keys — only the engine's own
class names (which already appear in the committed resource loader) and
structural byte offsets.

Status labels follow the project convention (NOT IMPLEMENTED … VERIFIED IN
GAME). Each claim below is labelled with how it was established.

## Summary

- **Placement source — VERIFIED IN READER.** World geometry is placed through
  the engine's BVH drawable store. In the level archive's table of contents
  each resource carries a one-byte *type*; the type used for placed world
  geometry is **type 6**. Each type-6 resource is a world-positioned drawable
  *tile*: it begins with a world-space bounding sphere and axis-aligned
  bounding box, followed by the drawable's geometry and an embedded BVH. The
  set of type-6 resources tiles the whole map.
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

- **Rotation & scale — UNKNOWN.** A type-6 tile gives position and AABB. Per-
  tile orientation/scale (if any beyond the AABB) is not yet parsed.
- **Archetype association — NOT IMPLEMENTED.** Linking each tile to its
  `MapTypesStore` (type 74) archetype, and thence to original meshes,
  textures, and materials, is the next slice.
- **Streaming / LOD — NOT IMPLEMENTED.** The BVH in each tile is preserved for
  a future spatial index, streaming set, LOD selection, and collision.
- **Interiors & doors — NOT IMPLEMENTED.** Hidden-interior discovery and door
  classification build on archetype association.

## Method note

All findings come from analysing the owner's own local game executable and
archives with the owner's keys, using authorized static analysis (the engine's
decompiled store-registration code) and direct reading of resource bytes. No
protected access control is circumvented. Engine class names and structural
offsets are recorded; asset names, content hashes, and keys are not.
