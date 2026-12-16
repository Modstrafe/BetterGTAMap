# How the game's world is stored

What MapMaster Studio relies on when it shows a real place of GTA VI: where the
placements are, how they lead to models, and how models lead to their pictures.
Offsets are bytes. No keys, asset names or asset contents are in here; the reader
itself is not in this repository (see [AGENTS.md](../AGENTS.md)).

Evidence for everything below, unless it says otherwise: VERIFIED IN READER on the
whole archive of the build `scarlett-120181760`, and the result rendered by the
production renderer and compared with the running game ("Checks").

This page was rewritten on 15 December 2026. Earlier versions described placements
found by searching for patterns of numbers. Those counts (46,735, 94,475 and 13,819
placements), the "direct drawable at +0x78", and the idea that an entity leads to its
model through a type-74 archetype were wrong. They remain in the git history.

## The chain

```
map (type 73) ── entity or batch ── 64-bit name ──> model (type 2 or 3)
                                                      └ material ── 64-bit name ──> texture (data/ttdb/*.ttpf)
```

Every link is a 64-bit hash of a name (`name_hash64`: MurmurHash3 x64, first half).
Nothing is an index or an address in another file.

## Maps: type 73

A map is a tree of structures described by the game's own schemas. Many files leave
the schemas out; they are then the same as in the files that have them.

- **Reference** inside the file, 64 bits: the block, from 1, in the low 12 bits; the
  offset in it from bit 20 up.
- **Array**: reference (8), count (2), capacity (2).

| In the whole game | |
|---|---|
| Maps that place something | 113,506 |
| Entities | 1,672,716 |
| Batches (one model, many places) | 699,037 with 23,333,484 places |
| Extent | x −16,237 … 5,550; y −8,672 … 10,300 |

An entity has the model's name at +0x20, a position, a rotation, and a scale for x/y
and one for z. **The rotation is stored inverted**: use the conjugate. A batch is an
entity with a list of places, each 3 rows of 4 numbers; **its rotation is stored the
other way round too**, so the 3 x 3 part is transposed before use. How that was settled:
long thin models that repeat (fences, kerbs) should meet end to end. Of 116,338 turned
places in batches 0.4 % of the ends meet as read and 15.1 % transposed; for entities
(109,590) 0.6 % and 18.7 %.

**Stand-ins for the distance** are in the same maps as what they stand for, and must be
left out, or white boxes cover the buildings:

- a batch with flag `0x1000` (692,250 places),
- a batch with flag `0x800`, where an entity stands at the same place: it is that
  entity's copy for the distance. 1,046,508 of its 1,225,942 places lie within 2 cm of an
  entity of a map, and most of the rest on something inside an interior (below),
- an entity whose "child LOD distance" is above 0 (120,454),
- models made only of the plant-card shader: a white 1 m square at the place of every
  plant. The game gives it its size and picture while running.

## Interiors: placed by type 73, described by type 74

A map places an interior as an entity of the structure `0x09cc28be`; its "archetype" is
the name of the interior. Type 74 describes it in the structure `0x10506455`: its
entities, rooms and portals, all in the interior's own frame.

| In the whole game | |
|---|---|
| Interiors described, and with something in them | 1,706, 1,358 |
| Places where a map puts one | 2,590; every name is found |
| Entities, rooms, portals | 401,155, 6,101, 13,771 |
| Interiors with a portal to the outside | 1,702 |

- **An interior's own rotation is stored as it is, not inverted.** The entities in it are
  inverted like all others.
- Room 0 is the outside. A portal names the two rooms it joins and has four corners; a
  portal to room 0 is a way in or a window.
- Rooms and portals list the entities that belong to them, by number.

The maps' distance copies check this independently. With the contents put where the maps
place the interiors, 141,487 things fall within 2 cm of a copy that has no entity of its
own (25,228 with the interior's rotation inverted); 140,911 of those have the copy's
heading to within 1 degree, 473 do not.

Not read yet: the sets of entities an interior can switch on (about 139,000 entities of
type 74 are in no interior's own list), and the floors of a few open halls.

## Models: types 2 and 3

Type 2 is a drawable. Type 3 is a fragment (something that can break); its drawable is
behind the pointer at +0x18. Nearly all models of the map have one level of detail:
the levels are separate entities.

A drawable has its materials at +0x10: the list at +0x10 of that, its length at +0x18.
A material:

| Offset | |
|---|---|
| +0x00 | hash of the shader's name |
| +0x10 | textures |
| +0x20 | table: hash of each parameter's name, and its slot |
| +0x38, bits 8–14 | when it is drawn: 0 solid, 1 see-through, 2 decal, 3 cut out, 6 water |

A model's +0x20 points to the material number of each geometry. The colour is the slot
`DiffuseTex`, else the first texture in an sRGB format; ground has four (below).
The record of a texture has its 64-bit name at +8 and its 32-bit (`joaat`) name 8 bytes
**before** the record.

The numbers of a material are behind +0x08. In the table at +0x20 the second word of an
entry says what it is: a multiple of 4 below 0x400 is a texture's slot; with the low three
bits 3 a sampler; with the low three bits 7 a number: its offset is bits 8–21, how many
floats, bits 22 and up.

**Ground.** 46,458 models have materials with four textures, `DiffuseTexture_layer0` to
`_layer3` (and `BumpTexture_layer0` to `_layer3`):

- Vertex slot 25 (4 bytes) has the shares: the first three bytes are those of layers 0, 1
  and 2 in 255ths; layer 3 gets the rest.
- The coordinate is slot 28, which runs from 0 to 1 over a whole piece of land, times the
  first two floats of `0xa411dd0c`: 128 × 128 in 39,341 of the models.

The shares were checked against a second source. For each of 697 pieces of land a table
(type 11) names its 8 to 146 layers, a map of 1024² with four layer numbers per pixel and
`LookupTexture`, 2048², with their weights. Map channels 0 to 3 take weights r, g, b and
the rest: with that order the mix is continuous where the numbers change. The weights of the
corners differ from it by 17 of 255 on average, those of a neighbouring corner by 31.

Not known: how the game uses `TintTexture` (a greenish picture of the piece from above)
and the colour in vertex slot 24 (close to the finished colour of the ground), and how
heights change the mix. None of these is drawn.

**Parts of a vehicle.** In models of vehicles the last byte of vertex slot 24 is the number
of the part, the same in all 328: 0 shell, 1 bonnet, 2 and 3 bumpers, 4 roof, 5 boot or
spoiler, 35 tyres, 42–57 cabin, 59 and 60 front doors, 61 and 62 front wings, 63 and 64
rear doors, 69 and 71 mirrors, 94 grille. Which row of the shared palette a part takes its
colour from is not in the model.

## Textures: `data/ttdb/*.ttpf`

The textures of the world are not in the RPF archives. They are in databases next to
them: 352,417 in the main ones, 4,650 more in `pack/*/data/ttdb`. Each file
has pages of 4 KiB, most of them compressed with zlib, a sorted list of names, and a
record per texture:

| Word | Bits | |
|---|---|---|
| 0 | 0–13, 14–27 | width − 1, height − 1 |
| 0 | 28–31 | **small**: levels stored together at the start |
| 1 | 0–2 | **large**: further levels, each with pages of its own |
| 1 | 3–9 | DXGI format |
| 1 | 20–25 | 2 or 10: tiles of 64 KiB, else 4 KiB |
| 2 | 0–20 | first page |

Levels lie from the smallest to the largest. Those that fit in half a tile share the
first one (the mip tail of RDNA2): with *m* = log2(tile size) − 5 − *n*, level *n* of
the tail starts at `16 << m` bytes when *m* > 6, else at `m << 8`. **A texture with a
single level has no tail**: it starts at the start of its tile. The expected number of
pages is right for 349,838 of 352,417 textures; most others have a format that is not
decoded yet (54, 61, 65, and a few).

A handful of plain textures (`blank_white` and the like) are in `textures.rpf` instead.

## Collision: type 6

88,719 files, all of them readable, with 504 million primitives. The layout is that of
the bounds in this engine's older games. All of it stands at its place in the world; no
entity is needed to place it.

| A file | |
|---|---|
| +0x10 | 6, a composite |
| +0x20, +0x30 | upper and lower corner of all of it |
| +0x70, +0x98 | its bodies, and their number |
| +0x88 | 16 bytes for each body; the first 4 say **what it is** |

| A body | |
|---|---|
| +0x10 | 5, a mesh with a search tree |
| +0x90, +0xa0 | step and middle: a corner is step × i16 + middle |
| +0xb0, +0xd0 | corners, 3 × i16, and their number |
| +0x88, +0xd4 | primitives, 16 bytes each, and their number |
| +0xf0, +0x118 | materials, 8 bytes each, and one byte per primitive to choose one |

The fourth byte of a primitive is its kind: 0 triangle (three corner numbers at +4), 1
ball, 2 capsule and 4 cylinder (corner at +0, radius at +4, second corner at +8), 3 box
(four corners that share no edge, at +4). Triangles are 96 % of them.

**What it is**, as far as it is known: bit 1 stops bullets, bit 2 people, bit 5 vehicles.
The names come from the older games. What speaks for them here: the heights of what has
bit 2 are those the mod measured in the running game (next section), and with the pieces
that have none of these bits they are not. A wall is often there twice, once in detail
for bullets only and once simplified for everything else.

### Of objects

A model brings its own, around its own origin: a drawable (type 2) at root + 0xc8, a
fragment (type 3) through +0x10 of the fragment and +0x20 of what that points to. 8 % of
the drawables and 81 % of the fragments have one. It is a composite as above, with one
thing more: +0x78 leads to a 4 × 4 turn for each body. Besides meshes (5, and 4, a convex
one laid out the same) its bodies may be plain shapes, with the material at +0x4c:

| +0x10 | Shape | |
|---|---|---|
| 0 | ball | |
| 1, 9 | capsule, cylinder | along y |
| 2 | capsule with two radii | +0x70 and +0x74 the radii, +0x78 the length; which end has which is **assumed** |
| 3 | box | |
| 8 | disc | about x; wheels |
| 13 | eight corners | from +0x70, two rings of four, to be moved in by the margin at +0x2c |
| 14 | cone | the first radius is at the upper end |

Their sizes are those of the box at +0x20 and +0x30 where nothing else is said.

## Tables: type 11

Two forms. One is laid out like a map (type 73). The other, used for vehicles, is a file of
sections, each `{tag, u32 length}`, the length big-endian and counting its own 8 bytes:

| Section | What it holds |
|---|---|
| `PSIN` | block headers `{u32 type, u32 size, 8 filler}`, then the blocks, each aligned to 16 bytes from the start of the file |
| `LSCH` | the types: 32 bytes each, their members, 16 bytes each, after them |
| `LRSC` | the head: root reference at +0x10, count of types u16 at +0x38, of blocks u16 at +0x3c |
| `LENM`, `LSNS`, `LGID`, `CHKS` | not needed and not read |

Two kinds of member the maps do not have: `0x5c`, a list `{u32 count, u32 room, u64 reference}`,
and `0x4f`, the 64-bit name of a model.

**Vehicles.** 45 packages of `levels.rpf` have such a table; together they name 328 vehicles.
Each vehicle and each of its parts (bumpers, bonnets, spoilers: some 3,500
for the muscle cars alone) has an entry with its model, its box and the models of all its
levels of detail. The most detailed one has 8,000 to 440,000 triangles, half of them more
than 139,000, with the cabin but **without wheels**; the coarse one, some 2,600 triangles,
has wheels as plain discs. The bones of the coarse model (`wheel_lf` and so on: skeleton at
+0x18 of the model, bones of 0x50 bytes at +0x28, the matrices that undo their rest position
at +0x30, count at +0x68) say where a wheel belongs. A whole vehicle here is the detailed
model with the coarse one's wheels.

Every one of the 328 was built and looked at in pictures (15 December 2026); none is empty.

Not found: the detailed wheels, in no archive looked into, nor which vehicle has which.
Paint is applied by a layered shader from values that are not in the model; the editor
paints the body in a colour one chooses, white if none is. No file says what a vehicle is
called: only a name somebody knows can be hashed and compared.

## What is not known

- **Tint palettes.** 94,899 different ones, nearly one per model. Walls, furniture and lamps are often stored in white; the game
  colours them from a palette texture (`TintPaletteTex`). The content of no palette was
  found: not in any database under its name, not in a texture dictionary, not as a
  resource. 1,557 different palettes were looked for in every type of resource of all
  archives; there are only references to them, and no pixels beside those. What remains is data with a per-file
  cipher, which this project does not open (ARCH-03, reasons in SECURITY.md). Such surfaces are shown white.
- **Names of collision materials.** There are 398; only their numbers are known.
- **The other bits** of what a piece of collision is (below).
- Grass, water surfaces, and the maps and models in `pack/`.

## Checks

| Check | Result |
|---|---|
| Heights of the loaded geometry against the heights the mod measured in the running game, four places, 1,920 to 2,371 points each | median difference 0.00 m at all four; 73–94 % within 0.25 m. Moved 10 m aside: 24–55 %. Before the turn of batches was corrected it was 71–92 % |
| The same with the collision that stops people, 2,441 to 2,453 points | 97.6, 99.3 and 99.3 % within 0.25 m at three places, median 0.000 m. At the fourth 77.6 %: the other 550 points are all on a lake, whose surface the scan measured and whose bed collision has; on land not one differs. With every kind of collision together 61–80 % |
| All collision files | no corner outside the file's box, no corner number out of range; of 12.2 million boxes 245 are not square |
| Collision of objects, every tenth model that has any: 5,424 | all read; the box each composite states is that of its turned bodies to 0.00001 m |
| The same against what one sees, three places, 387 to 3,840 spots | its top lies on a visible surface at 91, 51 and 75 % of the spots; with it moved 2 m aside at 6, 4 and 18 %. Where it does not, it is simpler than the model (trees, parasols, railings) |
| City, 100 m around −100, −1000 | 18,273 of 18,279 objects drawn; 58.7 M triangles, 97 % with their texture |
| Market, 60 m around −2850, 750 | 7,283 of 7,285 objects drawn; 12.1 M triangles, 95 % with their texture; the signs are readable |

The scan knows only the highest surface that stops a probe, so bridges, awnings and
trees account for part of the rest.

To repeat them: `VodkaEdit --ui-world <x> <y> <z> [heading] [folder]` opens a property at
that place in the whole editor, off screen. It needs the game and the reader. Its
pictures show the game's assets and stay on the computer.

## The scene file

The same file holds models and worlds of one's own, made from glTF
(`editor/src/gltf_in.rs`). Since 16 December 2026 a part can also have

- a material, flag 2 in the highest byte of `surface`: how rough and how much of a
  metal it is, its lacquer, and the numbers of three more textures: normal map,
  occlusion with roughness and metal, glow;
- a colour at each vertex, flag 4;
- textures in BC5, for normal maps;
- `MMTXREF1` and a number in the place of a texture: it lies once in
  `textures\<number>.mmtx`, for all files of a world.

A world of one's own is a folder in `worlds\` of a project: `world.json` says where
it stands, how large it is and which parts it has; each part of 64 m has three files:
`<x>_<y>.mmscene` with everything, `<x>_<y>.far.mmscene` simplified with small
textures, and `<x>_<y>.low.mmscene`, one mesh with colours only.
`editor/src/ownworlds.rs` writes them and `editor/src/worldstream.rs` chooses which
of them are in memory.

The reader writes what it found around a place as one neutral file, `.mmscene`, and the
editor reads it (`editor/src/worldscene.rs` has the layout). A model is in it once,
however often it is placed, and textures keep their compressed blocks. The interiors
follow the placements: where each is, its rooms, its portals, and what stands in it. Last
comes the collision, by what it is, its material and whether it is the map's or an object's (`editor/src/collision.rs`). The files and an
index of the world (8 MB, about 30 s to make, once) are in the cache folder of the
game's build: `%LOCALAPPDATA%\MapMaster\cache\<build>`. The editor keeps at most 12
regions or 8 GB there.
