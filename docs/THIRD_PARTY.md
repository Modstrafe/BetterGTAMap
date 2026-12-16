# What of others is used, and what stands in the way

<!-- Written by tools/third-party.mjs from docs/third-party.json: change that file. -->

Looked at on 2026-12-16. This page is about sources, tools and data of others. What the mod can do in the game is in [CAPABILITY_MATRIX.md](CAPABILITY_MATRIX.md); the crates with their exact versions and licence texts are in the `THIRD-PARTY.txt` of a release.

A licence of a tool says what may be done with the tool. It says nothing about the files one opens with it. A missing document is never taken for a permission, and never for a ban: then it says "unknown".

## Open 3D assets

| Resource | Licence | Permitted here | What it can do | What there is of it here | What is missing | State |
|---|---|---|---|---|---|---|
| [gltf](https://github.com/gltf-rs/gltf) | MIT OR Apache-2.0 | yes | Reading the structure of glTF 2.0 files (.gltf, .glb) | editor/src/gltf_in.rs: geometry, materials, textures, placements, instancing, licence text of the file | Draco and Basis Universal compression (refused with a message), skeletons and animations | in the product |
| [meshopt-rs](https://github.com/yzsolt/meshopt-rs) | MIT | yes | Simplifying meshes; also ordering, packing and unpacking them | The two coarse levels of a world of one's own (editor/src/ownworlds.rs); the corners of packed glTF files (editor/src/meshopt_in.rs) | Vertices of version 1, and its filter for rotations takes negative numbers for large ones: both are written here after the specification of KHR_meshopt_compression | in the product |
| [Khronos glTF Sample Assets](https://github.com/KhronosGroup/glTF-Sample-Assets) | Each model has its own: CC0, CC-BY 4.0, and others such as CC-BY-NC and a licence for testing only | with conditions | Models that show what a correct importer looks like | 20 models imported and looked at on the development computer | Nothing that is needed | development only |
| [glTF 2.0 and KHR_meshopt_compression, the specifications](https://github.com/KhronosGroup/glTF) | CC-BY 4.0 | yes | What every number of a file means | editor/src/gltf_in.rs and editor/src/meshopt_in.rs were written after them | Nothing that is needed | in the product |
| Models and towns people share as glTF (CC0, CC-BY) | Each has its own; the Studio reads and shows it and keeps it beside the model | with conditions | Furniture, vehicles, parts, whole worlds | "Import a model", "Import a vehicle", "Import a world" | The game does not have them: they are seen in the editor only | in the product |

| Resource | Passing it on | Compatibility | Evidence | In the way | Next | Requirements |
|---|---|---|---|---|---|---|
| gltf | With its licence text; THIRD-PARTY.txt of a release has it | Its checks panic on some broken files; the importer catches that | 9 unit tests with files made by the tests, one of them damaging a file at 2,000 places; 20 of the Khronos samples imported and looked at | – | Draco, when a decoder in Rust is found that can be trusted with foreign files | EDIT-02, MAT-04, VEH-02 |
| meshopt-rs | With its licence text | The simplifier is behind the feature "experimental"; a port of zeux/meshoptimizer (MIT) | Unit tests: a ball gets simpler and stays where it is; 33 million triangles become 41 MB for the horizon. MeshoptCubeTest of Khronos: vertices byte for byte as in the plain file | – | None | WORLD-03 |
| Khronos glTF Sample Assets | Not with the product: only CC0 and CC-BY models could be, with their makers named | Draco and Basis variants are not read | docs/PROGRESS.md, cycles 52 to 54 | – | Choose CC0 models for a small library that comes with the Studio | EDIT-02 |
| glTF 2.0 and KHR_meshopt_compression, the specifications | Not copied; the source files name them | One thing is open in it (which way differences are turned); the source of zeux/meshoptimizer (MIT) was read for that | Unit tests that pack in every way the specification has, and damage every byte | – | None | EDIT-02 |
| Models and towns people share as glTF (CC0, CC-BY) | The user's decision; packages do not carry them | glTF 2.0 | --ui-check brings in a sofa, wheels, parts, a pickup and a town | No way to bring one's own geometry into the running game is known | None without the game | EDIT-02, VEH-02, WORLD-03 |

## Textures and materials

| Resource | Licence | Permitted here | What it can do | What there is of it here | What is missing | State |
|---|---|---|---|---|---|---|
| [texpresso](https://github.com/image-rs/texpresso) | MIT | yes | Packing and unpacking BC1 to BC5 | Imported colours, masks and normal maps are packed to BC1, BC3 and BC5 with all smaller sizes | BC7 for colours with fine gradients | in the product |
| [image](https://github.com/image-rs/image) | MIT OR Apache-2.0 | yes | PNG, JPEG and WebP | Pictures of listings, textures of imported models | Nothing that is needed | in the product |
| [DirectXTex](https://github.com/microsoft/DirectXTex) | MIT | yes | BC6H and BC7, the reference decoder | BC6H and BC7 in the archive reader, byte for byte against the reference | The decoders lie in the reader, which is not in the repository | development only |
| [bcdec_rs](https://crates.io/crates/bcdec_rs) | MIT | yes | Unpacking BC1 to BC7 in software | Not used | Not needed while the GPU reads the blocks | candidate |
| [ktx2, with a Basis Universal decoder](https://crates.io/crates/ktx2) | Apache-2.0; Basis Universal is Apache-2.0 | yes | KTX2 textures of glTF files | Such files are refused with the reason | The decoder | candidate |

| Resource | Passing it on | Compatibility | Evidence | In the way | Next | Requirements |
|---|---|---|---|---|---|---|
| texpresso | With its licence text | No BC6H and no BC7 | Unit tests of cut-outs and normal maps; pictures of the GPU | – | None | EDIT-02, MAT-04 |
| image | With its licence text | Size limits are set for foreign files | Unit tests; SheenWoodLeatherSofa of Khronos with WebP textures imported | – | None | EDIT-02, PHOTO-01 |
| DirectXTex | With Microsoft's copyright notice | C++; its tables were carried over | TEX-03, TEX-04 in the registry | – | Not needed for the renderer: the GPU unpacks BC7 itself | TEX-03, TEX-04 |
| bcdec_rs | With its licence text | No tables to carry over | Its documentation; not tried | – | Use it if a computer without BC7 in its GPU turns up | TEX-03 |
| ktx2, with a Basis Universal decoder | With the licence texts | The decoder is C++: the GNU build of the Studio would need a C++ compiler | Not tried | – | Look for a decoder in Rust | EDIT-02 |

## Window and GPU

| Resource | Licence | Permitted here | What it can do | What there is of it here | What is missing | State |
|---|---|---|---|---|---|---|
| [eframe](https://github.com/emilk/egui) | MIT OR Apache-2.0 | yes | The window, the widgets, text for screen readers | The whole Studio and the setup | Nothing that is needed | in the product |
| [glow](https://github.com/grovesNL/glow) | MIT OR Apache-2.0 OR Zlib | yes | OpenGL from Rust | editor/view3d: the renderer is this project's own | Nothing that is needed | in the product |
| [glutin](https://github.com/rust-windowing/glutin) | Apache-2.0 | yes | OpenGL without a window | editor/src/headless.rs: pictures and checks with nothing on the screen | Nothing that is needed | in the product |
| [raw-window-handle](https://github.com/rust-windowing/raw-window-handle) | MIT OR Apache-2.0 OR Zlib | yes | Naming a display to glutin | editor/src/headless.rs | Nothing that is needed | in the product |
| [rfd](https://github.com/PolyMeilex/rfd) | MIT | yes | The file dialogs of Windows | Opening folders, pictures, models, worlds and packages | Nothing that is needed | in the product |

| Resource | Passing it on | Compatibility | Evidence | In the way | Next | Requirements |
|---|---|---|---|---|---|---|
| eframe | With its licence text; its fonts are under OFL-1.1 and the Ubuntu font licence | OpenGL through glow | --ui-check, tools/window-check.ps1 | – | None | REND-02 |
| glow | With its licence text | OpenGL 3.0 for materials and shadows; less without them | GPU tests that measure colours of pictures | – | None | REND-02 |
| glutin | With its licence text | Windows | Every offscreen check | – | None | REND-03 |
| raw-window-handle | With its licence text | Windows | Every offscreen check | – | None | REND-03 |
| rfd | With its licence text | Windows | tools/window-check.ps1 | – | None | PKG-04 |

## Files and system

| Resource | Licence | Permitted here | What it can do | What there is of it here | What is missing | State |
|---|---|---|---|---|---|---|
| [serde, serde_json, dirs, sha2, base64, tempfile, flate2, windows-sys](https://crates.io) | MIT OR Apache-2.0 | yes | JSON, folders, checksums, unpacking, the Windows API | Files of a project, packages, the setup | Nothing that is needed | in the product |

| Resource | Passing it on | Compatibility | Evidence | In the way | Next | Requirements |
|---|---|---|---|---|---|---|
| serde, serde_json, dirs, sha2, base64, tempfile, flate2, windows-sys | With their licence texts | Windows | Unit tests of packages, setup and files | – | None | PKG-01, PROD-02 |

## Runtime

| Resource | Licence | Permitted here | What it can do | What there is of it here | What is missing | State |
|---|---|---|---|---|---|---|
| VODKA, the compatibility layer | GPL-3.0-or-later (LICENSE in its folder and in its source) | with conditions | Running the game on Windows and loading DLLs from mods\ | VodkaShop.dll is loaded by it; no code of it is in this repository | Drawing, files and assets for mods | development only |
| D3D12 Agility SDK, DLSS, Streamline, FidelityFX, XeSS, SDL3, MFG-Unlocker in the layer's folder | Each vendor's own terms; SDL3 is Zlib, FidelityFX is MIT | with conditions | Upscaling and frame generation in the running game | Nothing of this project uses them | Nothing that is needed | not used |
| Public lists of the game's commands | MIT, CC-BY 4.0 and CC0 | with conditions | Names and numbers of commands: spawning, vehicles, objects, doors | sdk/src/native.cpp: the commands the mod uses, each checked against the program before it is called | Commands for vehicle parts, for locks of doors and for cameras | paused |
| [ViceHook](https://github.com/0x000NULL/vicehook) | MIT | with conditions | Calling the game's commands, loading plug-ins | Its public description was compared with this project's own hook | Its code is not used | not used |

| Resource | Passing it on | Compatibility | Evidence | In the way | Next | Requirements |
|---|---|---|---|---|---|---|
| VODKA, the compatibility layer | Not shipped. Whether a module made only for a GPL program falls under the GPL has to be decided before the mod is published | One build of the game; offers no API for mods beyond loading | F-0001 to F-0043 in docs/kb. The public repository larpcity/larp is blocked on GitHub since 16 December 2026 by a notice of the publisher (github/dmca, 2026/12/2026-12-15-take-two.md) | The notice says that the program's only use is with unlawfully obtained builds of the game | The owner decides whether to go on with a runtime for this layer | COMM-01, RUN-01 |
| D3D12 Agility SDK, DLSS, Streamline, FidelityFX, XeSS, SDL3, MFG-Unlocker in the layer's folder | Not shipped and not in the repository | Only the layer uses them | The folders beside vodka.exe; the layer's README | – | None | – |
| Public lists of the game's commands | Names and numbers with their source; the code is this project's own | Made for the build published without consent; numbers may differ in a later one | F-0033, F-0038; unit tests with stand-ins | Both the lists and any check of them go back to that build | With a lawful copy: check the commands for vehicles and doors there | DOOR-02, VEH-02, INT-01, COMM-03 |
| ViceHook | With its licence text | Made for the build published without consent | docs/research/natives-and-spawning.md | Nothing it offers can be checked without running that build | Look again with a lawful copy | DOOR-02, VEH-02 |

## The game's archives

| Resource | Licence | Permitted here | What it can do | What there is of it here | What is missing | State |
|---|---|---|---|---|---|---|
| This project's archive reader (editor/gamefiles) | The project's own | **no** | RPF9 archives, models, textures, materials, placements, rooms, collision, vehicles | What it read before lies in the cache of the development computer and is shown by the editor | Files with their own cipher (ARCH-03), palettes, detailed wheels | paused |
| [vicerpf](https://github.com/0x000NULL/vicerpf) | MIT | **no** | Browsing and changing RPF9 archives | Its description of the header was read and compared | Not integrated | not used |
| [SixNG](https://github.com/holdmysocks/SixNG) | GPL-3.0 | **no** | Extracting the game's assets, models to glTF | Nothing; not downloaded and not run | Not integrated | not used |
| PercyStar, chomp | PercyStar: none that GitHub recognises; chomp: Apache-2.0 | **no** | Browsing RPF9 archives, textures, sound | Nothing; not downloaded and not run | Not integrated | not used |
| [openRAGE](https://github.com/Two-Play/openRAGE) | None that GitHub recognises | unknown | Archives of older games of the same engine | Nothing | Not integrated | not used |
| The game itself, the copy on the development computer | All rights reserved | **no** | The authentic world, vehicles, interiors and the running game | Nothing of it is in the repository, a release or a backup | A lawful source | paused |

| Resource | Passing it on | Compatibility | Evidence | In the way | Next | Requirements |
|---|---|---|---|---|---|---|
| This project's archive reader (editor/gamefiles) | In no repository and no release | One build: scarlett-120181760 | ARCH-01 to VEH-01 in the registry | The copy it was developed on was published without the publisher's consent (SECURITY.md) | The same checks with a lawfully obtained copy, or with the publisher's permission | ARCH-01, ARCH-03, WORLD-02, MAT-04, VEH-01 |
| vicerpf | Its code could be shared; what it reads could not | Reads the keys out of the game's program | docs/research/archive-reader.md | Its licence covers its code. Opening the protected archives of this copy stays unauthorized whoever wrote the tool | Compare with the own reader once there is a lawful copy | ARCH-03 |
| SixNG | Taking its code in would put the Studio under the GPL | Writes the open format the Studio reads | Its page on GitHub, 16 December 2026 | As above | None. Files in glTF from any lawful source come in without it | ARCH-03 |
| PercyStar, chomp | PercyStar: no permission found | Rust | Their pages on GitHub, 16 December 2026 | As above | None | ARCH-03 |
| openRAGE | No permission found | Other formats than RPF9 | Its page on GitHub, 16 December 2026 | No licence | None | – |
| The game itself, the copy on the development computer | Never | Xbox Series build scarlett-120181760 | Its own release note; the publisher's notices at github/dmca of 1 and 15 December 2026, which state under penalty of perjury that such builds were obtained and distributed unlawfully and cite 17 U.S.C. 106 and 1201 | No authorization, and evidence against one | The owner gets a lawful copy for a platform whose data may be read, or the publisher's permission in writing | ARCH-03, DOOR-02, INT-01, VEH-02, COMM-03 |

## Why the open requirements are open

- **authorization**: No authorized source of the data, or no authorized game to run.
- **protected**: The data has its own cipher; opening it is not permitted for this copy.
- **structure**: The structure is not known well enough.
- **missing data**: The data was not found in any readable file.
- **unfinished**: Work that needs nobody's permission and is not done.
- **owner**: A decision or an act of the owner.

| Requirement | | Kind | What it needs | What can be done without it |
|---|---|---|---|---|
| ARCH-03 | Per-file AES resource decryption | protected, authorization | A lawfully obtained copy. What is known of the descriptor (64 bytes, algorithm 17) says nothing about whether reading it would work; it was not tried | None here |
| GEOM-03 | Other model carriers (.zdd/.zft/.zvert) | structure, authorization | The same. The three formats have no cipher of their own, so this is a parser that nobody wrote, not encryption | Write it when there is a copy it may be written on |
| TEX-05 | Smaller mip levels + volume/array textures | structure, authorization | The same, for volume and array textures | The renderer takes stored smaller sizes already |
| MAT-04 | Normal maps, transparency, material properties | missing data, authorization | The palettes that colour white surfaces: only references to them were found. Where they lie is not known; a ciphered file is a guess | Relief of the ground and grass can be drawn for worlds of one's own |
| REND-03 | Offscreen/headless render for automated verification | unfinished, owner | The checks run off screen on a computer with a graphics card; those of CI have none. A software OpenGL (Mesa, MIT) in CI means running a program of others there, which the owner decides | More of the checks on the processor alone, as `sceneraster` has them |
| WORLD-03 | World streaming, spatial partitioning, LOD, instancing, culling | authorization | The streaming is there and works with worlds of one's own. The game's world would have to be read in cells first, which is new work on its archives | Roads, water and grass of imported worlds |
| DOOR-02 | Functional door unlocking (real player accessibility) | structure, authorization | A run of a lawful game to find out which command unlocks a door, and whether anything is behind it | Doors of one's own open already (INT-02) |
| INT-01 | Existing interior unlock without geometry change | structure, authorization | The same for interiors that the game switches on | None here |
| INT-02 | Custom interior construction (rooms/floors/props/collision) | authorization, unfinished | A run of a lawful game to see rooms stand there | Walls, floors and doors that come with the library, for the editor |
| VEH-01 | Authentic vehicle rendering + browser | missing data, authorization | The detailed wheels and the game's paints were not found in readable files | Imported vehicles have both |
| VEH-02 | Supported vehicle customization (verified in game) | authorization | The commands that change a vehicle are known by public lists only; using them needs a run of a lawful game | Looks inside packages, read by the mod with a switch that is off |
| PHOTO-01 | Integrated photography studio (offscreen + game renderer) | authorization | Pictures by the game's own renderer need the running game | None for the half that is the editor's |
| COMM-01 | Native Real Estate integration (listings, purchase, ownership) | structure, authorization | The "Owned" mark, the message after a purchase and the header's number are drawn by the game | None here |
| COMM-03 | Native tuning marketplace via in-game smartphone | structure, authorization | The phone has no app for vehicles, and a tile of one's own was shown once without doing anything (F-0028) | The catalogue of looks and its rules exist in the editor |
| INFRA-02 | GitHub repo map_masterGTA + CI/CD + releases | owner | A licence for the project, a signing certificate, and the decision to publish | None here |
