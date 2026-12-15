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
`DiffuseTex`, else `DiffuseTexture_layer0`, else the first texture in an sRGB format.
The record of a texture has its 64-bit name at +8 and its 32-bit (`joaat`) name 8 bytes
**before** the record.

## Textures: `data/ttdb/*.ttpf`

The textures of the world are not in the RPF archives. They are in databases next to
them: 352,461 in the main ones, a few thousand more in `pack/*/data/ttdb`. Each file
has pages of 4 KiB, most of them compressed with zlib, a sorted list of names, and a
record per texture:

| Word | Bits | |
|---|---|---|
| 0 | 0–13, 14–27 | width − 1, height − 1 |
| 0 | 28–31 | **small**: levels stored together at the start |
| 1 | 0–2 | **large**: further levels, each with pages of its own |
| 1 | 3–9 | DXGI format |
| 1 | 20–25 | 2: tiles of 64 KiB, else 4 KiB |
| 2 | 0–20 | first page |

Levels lie from the smallest to the largest. Those that fit in half a tile share the
first one (the mip tail of RDNA2): with *m* = log2(tile size) − 5 − *n*, level *n* of
the tail starts at `16 << m` bytes when *m* > 6, else at `m << 8`. **A texture with a
single level has no tail**: it starts at the start of its tile. The expected number of
pages is right for 349,838 of 352,417 textures; most others have a format that is not
decoded yet (54, 61, 65, and a few).

A handful of plain textures (`blank_white` and the like) are in `textures.rpf` instead.

## What is not known

- **Tint palettes.** Walls, furniture and lamps are often stored in white; the game
  colours them from a palette texture (`TintPaletteTex`). The content of no palette was
  found: not in any database under its name, not in a texture dictionary, not as a
  resource. 1,557 different palettes were looked for in every type of resource of all
  archives; there are only references to them. What remains is data with a per-file
  cipher, which this project does not open (ARCH-03). Such surfaces are shown white.
- **Collision** (type 6). Every one has its bounds in the world at +0x20/+0x30. The
  triangles are not decoded.
- Grass, water surfaces, and the maps and models in `pack/`.

## Checks

| Check | Result |
|---|---|
| Heights of the loaded geometry against the heights the mod measured in the running game, four places, 1,920 to 2,371 points each | median difference 0.00 m at all four; 73–94 % within 0.25 m. Moved 10 m aside: 24–55 %. Before the turn of batches was corrected it was 71–92 % |
| City, 100 m around −100, −1000 | 18,273 of 18,279 objects drawn; 58.7 M triangles, 97 % with their texture |
| Market, 60 m around −2850, 750 | 7,283 of 7,285 objects drawn; 12.1 M triangles, 95 % with their texture; the signs are readable |

The scan knows only the highest surface that stops a probe, so bridges, awnings and
trees account for part of the rest.

To repeat them: `VodkaEdit --ui-world <x> <y> <z> [heading] [folder]` opens a property at
that place in the whole editor, off screen. It needs the game and the reader. Its
pictures show the game's assets and stay on the computer.

## The scene file

The reader writes what it found around a place as one neutral file, `.mmscene`, and the
editor reads it (`editor/src/worldscene.rs` has the layout). A model is in it once,
however often it is placed, and textures keep their compressed blocks. The interiors
follow the placements: where each is, its rooms, its portals, and what stands in it. The files and an
index of the world (6 MB, about 35 s to make, once) are in the cache folder of the
game's build: `%LOCALAPPDATA%\MapMaster\cache\<build>`. The editor keeps at most 12
regions or 8 GB there.
