# Formáty súborov

## Súbory módu

Všetky sú JSON v UTF-8. Mód v nich znesie komentáre (`//`, `/* */`) a čiarku za posledným prvkom. Ležia v `mods\VodkaShop\` vedľa DLL a čítajú sa pri štarte hry. Podrobný návod je v komentároch priamo v súboroch v `mods/shop/data/`.

| Súbor | Kto ho píše | Čo v ňom je |
|---|---|---|
| `shop.json` | hráč | jazyk (`sk`, `en`), meno save slotu, `buy_without_money` (čo spraviť, keď sa peniaze nedajú prečítať), `live_position` (súbor `live.json` pre editor), ako spoznať modul hry, záloha savov |
| `catalog.json` | hráč, autor balíka | obchody (`apps`) a ich tovar; v hre sa z neho ukazujú len nehnuteľnosti (D-016) |
| `premises\<id>.json` | editor `VodkaEdit` alebo ručne | jeden priestor na súbor (D-019) |
| `live.json` | mód | kde hráč práve stojí; pre editor. Pri konci hry ho mód zmaže |
| `preview.json` | editor | rozpracovaný priestor, ktorý má mód hneď postaviť v bežiacej hre (živý náhľad) |
| `preview-state.json` | mód | čo mód s náhľadom spravil: ktoré predmety stoja, ktoré sa načítavajú, ktoré zlyhali. Pri konci hry ho mód zmaže |
| `theme.json` | autor balíka | vzhľad mobilu módu; ten sa ukazuje už len v testovacom programe, v hre nie |
| `images\*.png`, `*.jpg` | autor balíka | obrázky obchodov a tovaru; len vlastné |
| `builds\<build>.json` | tím | všetko, čo mód vie o jednom builde hry |
| `saves\<slot>.json` | mód | čo hráč vlastní v danom save slote |
| `backups\<čas>\` | mód | kópie priečinkov so savmi; drží posledných 5 |
| `VodkaShop.log`, `VodkaShop.previous.log` | mód | log tohto a predošlého spustenia |

### `catalog.json`

```jsonc
{
  "currency": "$",
  "apps": [
    {
      "id": "dealer",                 // jedinečné
      "name": "AutoSalón",
      "style": "web",                 // "app" alebo "web"
      "address": "www.autosalon.example",   // len pre "web"
      "tagline": "…",
      "glyph": "car",                 // symbol ikony; alebo "icon": "images/dealer.png"
      "color": "#E11D48",
      "categories": [                 // karty; alebo rovno "items"
        { "id": "city", "name": "Do mesta", "items": [
          { "id": "car.compact", "name": "…", "type": "vehicle", "price": 18000,
            "model": "meno_modelu",   // alebo "model_hash": "0x…"
            "subtitle": "…", "description": "…", "image": "images/compact.png" }
        ] }
      ]
    }
  ]
}
```

- `type` `vehicle` spustí postup `vehicle.deliver` so vstupom `model`; `property` spustí `property.unlock` so vstupom `key` (hodnota z `unlock` alebo `unlock_hash`).
- Iný `type` musí uviesť `"proc"` a `"inputs"`: `{"type": "jewel", "proc": "item.give", "inputs": {"item": "joaat:meno", "count": 1}}`. Vstup je číslo, text `"0x…"` alebo `"joaat:meno"` (hash mena, aký používa engine).
- `"redeliver": false` pri tovare znamená, že sa po kúpe nedá privolať znova.
- `id` tovaru sa zapisuje do evidencie vlastníctva. Keď ho zmeníš, hráč o tú vec v mobile príde (v súbore ostane, v appke „Moje veci“ sa ukáže ako neznáma).
- Starší tvar s `categories` na najvyššej úrovni sa ešte číta: z každej kategórie sa stane obchod.

Nehnuteľnosť (`"type": "property"`) má navyše polia, podľa ktorých ju mód ukáže v appke Real Estate a po kúpe zariadi:

| Pole | Význam |
|---|---|
| `price` | cena; platí sa z vrecka, v ktorom musí byť viac než cena (hra vo vrecku drží najviac 20 000 $) |
| `place` | druhý údaj inzerátu, napríklad `"Bayside"` |
| `picture` | obrázok inzerátu, PNG, ukazuje sa 512 × 512; keď chýba, použije sa `image` |
| `position` | `[x, y, z]` vo svete hry; `z` je stred stojacej postavy, asi 1,0 m nad zemou. `[0, 0, 0]` znamená „miesto ešte nie je“ |
| `heading` | stupne; zatiaľ sa len ukladá |
| `props` | predmety, ktoré mód po kúpe postaví: `[{"model": "prop_am_sofa_01a_3s", "offset": [dx, dy, dz], "heading": 0}]`. Posun je v metroch pozdĺž osí sveta od `position`. Predmety nepadajú (F-0033): na zemi stojí predmet s `dz` −1,0 |

### `premises\<id>.json`

Jeden priestor na súbor. Mód číta všetky `*.json` v priečinku `premises` v poradí podľa mena, po `catalog.json`.

```jsonc
{
  "format": 1,                       // povinné, práve 1
  "id": "home.bayside_loft",         // povinné; písmená, číslice, '.', '_', '-'; nesmie byť v katalógu ani v skoršom súbore
  "name": "Bayside Loft",            // povinné
  "kind": "house",                   // house, apartment, garage, workshop, lounge, shop, other; číta len editor
  "for_sale": true,                  // false: neukáže sa, kým ho hráč nevlastní; keď chýba, platí true
  "price": 12000,                    // povinné, keď je na predaj; číslo 0 alebo viac
  "place": "Bayside",
  "picture": "home.bayside_loft.png",   // cesta od tohto súboru
  "description": "…",
  "position": [-461.0, 1223.5, 3.1],
  "heading": 90,
  "props": [
    { "model": "prop_am_sofa_01a_3s", "offset": [1.5, 2.0, -1.0], "heading": 0, "label": "Sofa" }
  ],
  "doors": [],                       // editor ich ukladá, mód ich zatiaľ nepoužíva
  "notes": "…"                       // to isté
}
```

Chybný súbor mód preskočí celý a napíše do logu `premises: <súbor> skipped: <dôvod>`; na konci `premises: N file(s) in …: K loaded, M skipped`. Preskočí sa pri chybnom JSON, inom `format`, chýbajúcom alebo obsadenom `id`, chýbajúcom `name`, `for_sale`, ktoré nie je `true` ani `false`, chybnej cene, chybnej `position` a pri predmete bez `model`.

### `live.json`

```json
{ "time": "2026-12-13T19:53:21", "in_world": true, "position": [-461.000, 1223.500, 3.100], "heading": 123.40 }
```

Mód ho prepisuje najviac dvakrát za sekundu, keď sa hráč pohol alebo otočil, a aspoň raz za 2 s, aby bolo vidno, že hra žije. `in_world` je `false`, keď sa hráč nedá prečítať (načítavanie, menu); poloha vtedy ostáva posledná známa. Smer je v stupňoch. Vypína sa v `shop.json`: `"live_position": false`.

### `builds\<build>.json`

Časti `functions`, `values`, `procs`, `tick`, `game_phone` a nepovinná `known`, ktorú mód nečíta. `game_phone` opisuje, kde je v pamäti stav herného mobilu (F-0019); číta ju už len testovací program. Adresa sa zapisuje jedným z týchto spôsobov:

| Zápis | Význam |
|---|---|
| `{"pattern": "48 8B ?? …", "offset": 0}` | vzor bajtov, ktorý sa v kóde hry musí nájsť práve raz; `offset` posunie výsledok |
| `{"pattern": "…", "rip": {"at": 3, "len": 7}, "add": 0}` | vzor ukazuje na inštrukciu s relatívnou adresou; výsledkom je adresa, na ktorú odkazuje |
| `{"rva": "0x1234567", "verify": "48 83 EC 28"}` | pevný posun od začiatku modulu; `verify` sú bajty, ktoré tam musia byť |
| `{"abs": "0x…"}` | absolútna adresa, len na pokusy |
| `{"todo": "čo treba nájsť"}` | ešte nenájdené; mód to napíše do logu |

Vzor sa hľadá len v kóde; `"section": "any"` hľadá všade. Hodnota (`values`) má `address`, `chain` (posuny v poradí, v akom ich ukazuje Cheat Engine) a `type` (`i32`, `i64`, `f32`, …). Kroky postupov (`procs`) sú popísané v `sdk/include/vmod/proc.h`.

### `saves\<slot>.json`

```json
{
  "version": 1,
  "slot": "default",
  "owned": [ { "id": "car.compact", "price": 18000, "time": "2026-12-12T19:09:58" } ]
}
```

Zapisuje sa po každom nákupe cez dočasný súbor, aby pri páde hry neostal napoly zapísaný.

## Súbory hry

| Čo | Čo vieme |
|---|---|
| Modul hry v cache vrstvy | bežný 64-bitový PE súbor, rozloženie v náleze F-0004 |
| Savy | kde ležia (F-0008). Formát nepoznáme; mód ich nečíta ani nemení, iba kopíruje |
| Archívy s modelmi, textúrami a mapou | neotvárali sme ich. Čo o nich hovoria verejné zdroje a prečo ich nečítame, je v [docs/research/editor-map-vehicles-doors.md](../research/editor-map-vehicles-doors.md) a v D-019 |
| Herný mobil (jeho obrazovky a appky) | žije v pamäti skriptov, nie v súboroch: F-0026 až F-0032 v [nalezy.md](nalezy.md) |

### `preview.json` a `preview-state.json`

Živý náhľad z editora v bežiacej hre (D-022). Polia, limity a pravidlá, čo mód s novou verziou spraví, sú v [../LIVE-PREVIEW.md](../LIVE-PREVIEW.md); tam je formát záväzný pre obe strany. Vypína sa v `shop.json` cez `"live_preview": false`.

Stav: PREDPOKLAD – formát je napísaný, v hre neskúšané.
