# VodkaShop artwork

Vector sources of every picture the shop mod ships, and the script that turns
them into the PNG files the phone loads from `mods/shop/data/images/`.
All of it is original work by VodkaShop contributors.

```
art/
  icons/*.svg        app and shop icons      -> data/images/<name>.png  256 x 256, transparent
  items/*.svg        item pictures           -> data/images/<name>.png  800 x 500, opaque
  export.mjs         regenerates every PNG and checks it
  contact-sheet.png  all pictures on one sheet, for review only (not shipped)
```

`catalog.json` names a picture relative to `data/`, for example
`"icon": "images/dealer.png"` for a shop and `"image": "images/compact.png"`
for an item.

## Re-exporting

From the repository root:

```
node mods/shop/art/export.mjs
```

It needs Node (tested with Node 24) and Microsoft Edge, nothing else: headless
Edge rasterises each SVG and the script re-packs the result as a compact PNG.
After exporting it checks every file (pixel size, transparent corner and opaque
centre for icons, full opacity for item pictures, byte size) and exits with an
error if one fails.

| Option | Effect |
| --- | --- |
| `--check` | check the existing PNGs, export nothing |
| `--only=dealer,compact` | export just these (the contact sheet is skipped) |
| `--no-sheet` | do not rebuild `contact-sheet.png` |
| `--tmp=DIR` | put the scratch folder in `DIR` instead of the system temp folder |
| `--edge=PATH` | path of `msedge.exe`, if it is not under Program Files (or set `EDGE_PATH`) |

A new `icons/foo.svg` or `items/foo.svg` is picked up by name. Two sources may
not share a name, because both would become `foo.png`.

## Icons (256 x 256, alpha)

A disc of radius 126 centred on a 256 square, filled with a soft top-to-bottom
gradient, carrying one bold glyph. The glyph is white, details are cut out in
the disc's own colour, and nothing is thinner than about 8 units, so the icon
still reads at 64 px.

Glyph colours: `#FFFFFF`; the hub tile uses ink `#241A45` instead; the two
neutral icons use `#FFFFFF`, `#E3E8EF`, `#B9C3D1` and `#E6E9EF`.

| File | What it is | Disc (top to bottom) |
| --- | --- | --- |
| `app-marketplace.png` | the Marketplace hub tile: a price tag, ink `#241A45` on gold | `#FFD84D` to `#FFB01F` |
| `dealer.png` | car dealer, shop colour `#E11D48`: a car | `#F0375F` to `#CC1641` |
| `estate.png` | real estate, shop colour `#0D9488`: a house in front of a block | `#13AA9C` to `#0A7E75` |
| `jeweller.png` | jeweller, shop colour `#D97706`: a cut gem | `#EC8E1C` to `#C46505` |
| `shop-generic.png` | spare, any shop: a shop front with an awning | `#655CF2` to `#4338CA` |
| `shop-garage.png` | spare, a garage or workshop: a building with a sectional door | `#1B9BDD` to `#0270AB` |
| `clothes.png` | spare, a clothes shop: a T-shirt | `#D440E4` to `#A51CB8` |
| `my-items.png` | what the player owns: a parcel, neutral slate | `#66768E` to `#465468` |
| `mod-status.png` | the diagnostics app: a pulse line, neutral graphite | `#474E5D` to `#2B303B` |

The spare garage icon is `shop-garage.png` because `garage.png` is the item
picture of the garage building.

## Item pictures (800 x 500, 16:10, no alpha)

Flat shapes, few colours, a dusk sky over the sea, the ground line at y = 352,
a low sun, palms or a far skyline, and one long shadow under the subject.
Indoor pictures swap the sky for a wall and the road for a counter (line at
y = 396). Fallback pictures use the same scene with the warmth taken out and
the subject reduced to a dashed outline.

| File | What it is |
| --- | --- |
| `compact.png` | a small hatchback, side view |
| `sedan.png` | a sedan, side view |
| `sport.png` | a low sports coupe, side view |
| `garage.png` | a garage building with four doors |
| `apartment.png` | an apartment block by the sea |
| `watch.png` | a steel wristwatch on a counter |
| `placeholder-vehicle.png` | fallback for a vehicle without a picture |
| `placeholder-property.png` | fallback for a property without a picture |
| `placeholder-item.png` | fallback for any other item without a picture |

### Palette

| Use | Colours |
| --- | --- |
| Dusk sky, top to horizon | `#2E2A6E`, `#8E3F8D`, `#F26F7E`, `#FFC27A` |
| Muted sky and wall (fallbacks) | `#2E2A6E`, `#5A3C86`, `#96598F` |
| Indoor wall | `#2E2A6E`, `#7A3A8A`, `#C4567F` |
| Sun, its halo and its glint | `#FFE6B0`, `#FFD9A0`, `#FFC79A` |
| Sea, far skyline | `#54398A`, `#7B4092` |
| Ground or counter, its edge | `#3D2E5C` to `#231A3B`, `#5A487E`, `#59477C` |
| Silhouettes (palms), shadows | `#241A4A`, `#3B2868`, `#4A2F78`, `#140D26` |
| Walls, shaded walls, roofs | `#F3D2B4`, `#D9AC98`, `#D5A693`, `#35285A` |
| Lit windows and lamps, dark glass | `#FFD98A`, `#FFE9A8`, `#3A2F6E`, `#2B2456` |
| Teal car and accents | `#6FE6D4`, `#19B3A4`, `#0F8F86`, `#14A89A`, `#8FE3D8` |
| White car | `#FFFFFF`, `#E6E7F2`, `#C3C4DC` |
| Red car, tail lights | `#FF7A8C`, `#E5244C`, `#B4143C`, `#FF3B5C` |
| Tyres, rims, dark trim | `#17111F`, `#D3D7E2`, `#2A2440`, `#2C2548` |
| Steel (watch) | `#EEF1F6`, `#D6DBE5`, `#AEB6C6`, `#7E879B`, dial `#1D2247`, gold `#FFB01F` |
| Fallback subjects | `#A39AD3`, `#8076B8`, `#5F549C`, `#4B4186`, outline `#DCD6F5` |

These are the main colours. The sources also use a few lighter and darker
tints of them for highlights, lines and shading; the SVG files are the full
reference.

## Rules for contributors

- Own work only. Draw every shape yourself.
- Nothing from the game: no extracted files, no screenshots, nothing traced or
  cut out of them.
- Nothing from other brands either: no logos, no icon sets, no fonts, no real
  product or car maker's name, badge or signature styling.
- No text baked into a picture. Names and prices are drawn by the mod.
- Keep the sizes above and the palette close to the one above, so a new
  picture sits well beside the others.
- Add the SVG source together with the exported PNG, and export with the
  script so the files stay small (icons under 60 KB, item pictures under
  250 KB).
- No author names in the files; the credit is "VodkaShop contributors".
