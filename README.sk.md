English version: [README.md](README.md)

# VODKA Mods

Módy pre hru jedného hráča spúšťanú cez VODKA (alebo larp). Každý mód je jedna DLL, ktorú loader načíta z priečinka `mods`. VODKA ani súbory hry sa neupravujú.

Prvý mód je **VodkaShop**. Predáva nehnuteľnosti priamo v hernom mobile: jeho inzeráty sú v hernej appke „Real Estate“ za inzerátmi hry a kupujú sa hernou voľbou „Buy“ za hotovosť hráča. Po kúpe mód na mieste postaví objekty (náradie, nábytok) a nehnuteľnosť ostane hráčovi aj po reštarte. Vlastný mobil, okno ani kláves mód v hre nemá.

## Rozsah produktu (rozhodnutie 16. 12. 2026)

Dodávaný produkt (Studio + Runtime + SDK) pracuje s **vlastným a importovaným (glTF 2.0)** obsahom a so syntetickými dátami; **nečíta ani nešíri žiadne assety GTA VI**. Rekonštrukcia pôvodného sveta GTA z archívov hry a overovanie zmien v spustenej hre **nemajú legálny zdroj** (jediná kópia na stroji bola zverejnená bez súhlasu vydavateľa — pozri [SECURITY.md](SECURITY.md)), preto sú **mimo rozsahu** a nepokračuje sa v nich. Celkové percento ich naďalej počíta (nič sa nenafukuje); riadok „Lawful shipped product“ v [README.md](README.md) je skutočný výstup. Podrobný stav: [dashboard](dashboard/index.html) a [docs/requirements.json](docs/requirements.json).

## Stav

Prečítaj si najprv: **fungujú len nehnuteľnosti.** Autá, zlatníctvo a ďalšie ukážkové obchody z `catalog.json` sa v hre nezobrazujú a kúpiť sa zatiaľ nedajú.

Stav k 13. 12. 2026, VODKA 0.6.3, build hry `b99f876b74d4a77f`:

| Čo | Stav |
|---|---|
| DLL sa načíta; mód nemá na obrazovke nič vlastné (žiadne okno, riadok ani kláves) | overené v hre |
| Inzeráty módu v appke Real Estate s vlastnými obrázkami, názvami, cenami a miestami | overené v hre |
| Kúpa: platba z hotovosti vo vrecku, záznam vlastníctva, postavené objekty | overené v hre |
| Objekty vlastnených nehnuteľností sa po reštarte hry postavia znova | overené v hre |
| „Set Destination“ presunie hráča k nehnuteľnosti („View on Map“ volá ten istý kód) | overené v hre |
| Kúpa sa odmietne, keď vo vrecku nie je viac než cena | len testy bez hry |
| Súbory priestorov (`premises\*.json`) a `live.json` | len testy bez hry |
| Kópia priečinkov so savmi pri štarte hry, skôr než mód môže čokoľvek zmeniť | len testy bez hry |
| Ktorý save je načítaný | **nezisťuje sa** – slot je meno v `shop.json` |
| Autá, šperky, ďalšie obchody | zatiaľ nie |
| Editor priestorov MapMaster Studio | pozri [docs/EDITOR.md](docs/EDITOR.md) |

Známe nedostatky:

- Hlavička appky („7 Properties Available“) inzeráty módu nezapočítava.
- Druhý riadok pod názvom inzerátu je text hry („1 Parking Spot“), nie text módu.
- Kúpený inzerát má prázdny riadok s cenou namiesto „Owned“.
- Len pre vývojárov: keď sa mód vymení za nový build počas behu hry, objekty postavené starším načítaním ostanú, kým sa hra nereštartuje.

Čo treba spraviť ďalej a v akom poradí, je v [docs/kb/dalsie-kroky.md](docs/kb/dalsie-kroky.md).

## Funkcie

- Nehnuteľnosti módu sú v hernej appke Real Estate za inzerátmi hry, každá s vlastným obrázkom, názvom, cenou a miestom. Najviac 16 inzerátov.
- Výber inzerátu otvorí hárok hry: „Buy ($4,500)“, „Set Destination“, „View on Map“.
- „Set Destination“ aj „View on Map“ ťa presunú priamo k nehnuteľnosti, kúpenej aj nekúpenej, takže si ju pred kúpou môžeš pozrieť.
- Platí sa hotovosťou z vrecka. Vlastníctvo si mód zapisuje do vlastného súboru, jedného pre každý save slot, nikdy do herného savu.
- Na kúpenej nehnuteľnosti mód postaví objekty (náradie, nábytok) a pri každom štarte hry ich postaví znova.
- Nová nehnuteľnosť je záznam v `catalog.json` alebo samostatný súbor v `premises\`: nová DLL netreba. Také súbory vie písať editor priestorov MapMaster Studio (`editor\`).
- Jedna DLL na mód, C++20, bez cudzích knižníc, runtime pribalený.
- SDK (`sdk/`) a šablóna módu (`mods/hello/`) pre ďalšie módy.

## Požiadavky

Na hranie:

- vlastná kópia hry spúšťaná cez VODKA (overené s 0.6.3) alebo larp;
- build hry 1.0.2.1 (`b99f876b74d4a77f`). Mód pozná len tento build; pri inom nechá appku Real Estate aj svet na pokoji a napíše to do logu.

Na zostavenie:

- Windows a PowerShell;
- CMake (3.20 alebo novší) a Ninja v `PATH`;
- jeden kompilátor: Visual Studio alebo Build Tools s C++ (odporúčané), alebo MinGW-w64;
- Rust, len pre editor priestorov (pozri [docs/EDITOR.md](docs/EDITOR.md)).

## Inštalácia

Hotové balíky zverejnené nie sú: o zverejnení a licencii sa ešte nerozhodlo (pozri pravidlá nižšie), takže si módy zostav sám.

Pracuj na pracovnej kópii priečinka VODKA, nie na originálnej inštalácii. Aktualizácie launchera neodsúhlasuj: mód je viazaný na jeden build hry.

Pri každom štarte hry, skôr než mód spraví čokoľvek iné, skopíruje priečinky so savmi (`%APPDATA%\app.skuza.vodka\data` pri VODKA, `%LOCALAPPDATA%\larp\data` pri larp) do `mods\VodkaShop\backups\<čas>\` a nechá si posledných 5 kópií. Že sa to stalo, hovorí riadok v logu `save backup: 1 save folder(s) copied to ...`. Táto kópia je zatiaľ skúšaná len testami bez hry, preto si pred prvou kúpou ten riadok pozri, alebo si priečinky skopíruj bokom sám.

1. Zatvor hru aj launcher.
2. Skopíruj `build\HelloVodka.dll` do `mods\` vedľa `vodka.exe` (ak priečinok nie je, vytvor ho). Spusti hru a pozri `mods\HelloVodka\HelloVodka.log`: má obsahovať riadky `loaded`, `title found` a `pattern scan`.
3. Až potom pridaj VodkaShop: `build\VodkaShop.dll` do `mods\` a obsah `mods\shop\data\` do `mods\VodkaShop\`.
4. V hre: načítaj save a od spustenia hry počkaj asi tri minúty. Vytiahni mobil (šípka hore), otvor Real Estate a prejdi nadol k inzerátom módu na konci. Log je `mods\VodkaShop\VodkaShop.log`.

`tools\install.ps1` skopíruje oba módy aj dáta VodkaShopu naraz, pri zatvorenej hre; priečinok `mods\` hľadá o úroveň vyššie než repozitár, ak `-Mods` neurčí iný. Súbory `shop.json`, `catalog.json`, `theme.json`, obrázky a build súbory nahradí verziami z repozitára; to, čo zapísal mód (savy, zálohy, logy), a priečinok `premises\` nechá tak. Všetky módy naraz vypne premenná prostredia `LARP_NO_MODS=1`. VodkaShop odstrániš tak, že zmažeš `mods\VodkaShop.dll` a priečinok `mods\VodkaShop`.

## Kúpa nehnuteľnosti

1. Spusti hru a načítaj save. Mód počká, kým sa hra načíta, a až potom sa pripojí; od spustenia hry to trvá asi 2,5 až 3 minúty. Dovtedy sú v Real Estate len inzeráty hry. Keď je mód pripravený, v `mods\VodkaShop\VodkaShop.log` pribudne riadok `estate: ready`. Ak bola appka Real Estate v tej chvíli otvorená, zavri ju a otvor znova.
2. Vytiahni mobil (šípka hore) a otvor Real Estate (obrazovka má nadpis Vice City Real Estate). Prejdi nadol popri inzerátoch hry: inzeráty módu sú na konci.
3. Vyber inzerát (Space). Otvorí sa hárok hry: „Buy ($4,500)“, „Set Destination“, „View on Map“.
4. „Set Destination“ alebo „View on Map“ ťa presunie priamo k nehnuteľnosti. Funguje to pred kúpou aj po nej; takto si miesto najprv pozrieš.
5. „Buy“ vezme cenu z hotovosti vo vrecku (na obrazovke suma pod stavom banky), nie z banky. Vo vrecku musí byť **viac**, než je cena: aspoň 1 $ v ňom ostane. Hra drží vo vrecku najviac 20 000 $, takže nehnuteľnosť nemôže stáť viac než 19 999 $. Keď vo vrecku nie je dosť, kúpa sa odmietne a log napíše prečo.
6. Po kúpe inzerát nemá cenu ani voľbu „Buy“, vlastníctvo sa zapíše do `mods\VodkaShop\saves\<slot>.json` a na mieste nehnuteľnosti sa postavia jej objekty.

Herný save objekty neuchováva: mód ich postaví znova pri každom štarte hry pre každú kúpenú nehnuteľnosť. S peniazmi je to inak: mód ich berie vlastnou funkciou hry, takže herný autosave potom uloží už nižšiu sumu. Súbory savov hry mód sám nikdy nezapisuje.

S módom prídu dva priestory v Bayside pri prvom úkryte:

| Inzerát | Cena | Objekty |
|---|---|---|
| Bayside Workshop Yard | 4 500 $ | regály s pneumatikami, pracovný stôl, skrinky na náradie, kompresor, pracovné svetlo, zdvihák, žeriav na motor, sud, kužele |
| Bayside Pool Lounge | 8 500 $ | pohovka, konferenčný stolík, stojacia lampa, reproduktor, chladiaci box, slnečník, ležadlo |

## Ovládanie

Mód nemá vlastné klávesy. Všetko sa robí klávesmi herného mobilu:

| Kláves | Čo robí |
|---|---|
| Šípka hore | vytiahne mobil |
| Šípky | pohyb |
| Space | výber |
| Ctrl | späť |

## Nastavenia: `shop.json`

Nastavenia sú v `mods\VodkaShop\shop.json`; mód ich číta pri každom štarte hry. Čo môže zaujímať hráča:

- `"slot"`: meno záznamu vlastníctva, `saves\<slot>.json`. Mód nevie zistiť, ktorý save je načítaný, takže iným menom oddelíš kúpy iného savu.
- `"buy_without_money"`: čo sa stane, keď sa peniaze vôbec nedajú prečítať. `true` (tak je to dodané) kúpu zapíše bez platby a napíše to do logu; `false` ju odmietne.
- `"live_position"`: zapisuje do priečinka módu `live.json` s polohou hráča pre editor priestorov. `false` to vypne.
- `"save_backup"`: priečinky so savmi sa pri každom štarte hry, pred prvou zmenou, skopírujú do `mods\VodkaShop\backups\` (necháva sa posledných 5 kópií). `"enabled": false` kópiu vypne.

Nastavenia `"keys"`, `"pad"` a `"game_phone"` zo starších verzií už v hre nerobia nič. `"language"` a `theme.json` používa len testovací program pre vývojárov.

## Pridanie nehnuteľnosti

Nehnuteľnosť je buď záznam s `"type": "property"` v `catalog.json` (čo ktoré pole robí, opisujú komentáre na jeho začiatku), alebo samostatný súbor `mods\VodkaShop\premises\<id>.json`, pri ktorom netreba meniť `catalog.json` ani DLL. Taký súbor napíšeš ručne alebo editorom priestorov **MapMaster Studio**, malým desktopovým programom v priečinku repozitára `editor\`, napísaným v Ruste. Ako ho zostaviť a používať: [docs/EDITOR.md](docs/EDITOR.md).

Súbor priestoru napísaný ručne:

```jsonc
{
  "format": 1,
  "id": "prop.moja_garaz",          // písmená, číslice, '.', '_' a '-'; nesmie byť použité inde
  "name": "My Garage",
  "price": 6000,                    // najviac 19999, pozri „Kúpa nehnuteľnosti“
  "place": "Bayside",               // druhý riadok inzerátu
  "picture": "moja-garaz.png",      // PNG vedľa tohto súboru, zobrazí sa 512 x 512
  "position": [-461.0, 1223.5, 3.1], // skopírované z live.json, keď si stál na mieste
  "props": [
    { "model": "prop_am_workbench_metal_01a", "offset": [0.7, 6.5, -1.1] }
  ]
}
```

`"position"` je miesto, kam hráča presunie „Set Destination“, a od neho sa rozmiestnia objekty. Najjednoduchšie ho zistíš tak, že sa v hre postavíš na miesto a skopíruješ `"position"` z `mods\VodkaShop\live.json`. Posuny (`offset`) sú v metroch pozdĺž osí sveta. Objekt ostane vo výške, ktorú dostane, preto má jeho posun `z` asi -1 (poloha je stred stojacej postavy). Mód súbory číta pri každom štarte hry; súbor, ktorý sa nedá použiť, preskočí a do logu napíše prečo. Spolu sa zobrazí najviac 16 inzerátov. Používaj len vlastné obrázky: žiadne súbory hry ani výrezy z nich.

## Čo je v repozitári

```
sdk/                 spoločná knižnica módov (C++20, bez cudzích knižníc)
  include/vmod/      log, JSON, nájdenie hry, vzory bajtov, volania, hooky, procy, natívy,
                     svet (poloha, objekty, peniaze), obrázky, vstup, mobil testovacieho programu
mods/hello/          HelloVodka – najmenší mód, šablóna pre nový
mods/probe/          VodkaProbe – sonda na mapovanie hry (len pre tím, nie do balíkov);
                     vie aj záznam: kláves v hre uloží stav pamäte, rozbor sa robí bez hry
mods/lab/            TileLab, WorldLab – pokusy vývojárov v hre (nikdy nie v balíku)
mods/shop/           VodkaShop
  src/               katalóg, súbory priestorov, evidencia, nákup, appka Real Estate,
                     objekty a presun, live.json, DLL
  data/              to, čo ide hráčovi: shop.json, catalog.json, theme.json, images/, builds/<build>.json
editor/              MapMaster Studio – editor priestorov (Rust); pozri docs/EDITOR.md
tests/               testy bez hry: jednotkové, falošná hra, falošný launcher
tools/               build.ps1, test.ps1, package.ps1, install.ps1 (zostavu do mods\ vedľa vodka.exe),
                     reload.ps1 (nový build módu počas behu hry, pre vývojárov),
                     peek.ps1 (bajty hry zo súboru), probe.ps1 (príkazy sonde v bežiacej hre),
                     snap.ps1 (tie isté príkazy nad záznamom, bez hry),
                     game.ps1 (spustí, ovláda a zavrie hru bez človeka pri klávesnici)
docs/                MODDING.md, DEVELOPMENT.md, EDITOR.md; v img/ sú obrázky nakreslené testami
docs/kb/             báza znalostí: nálezy, mapa funkcií, formáty súborov, rozhodnutia,
                     slepé uličky, postupy, ďalšie kroky
```

## Build

```powershell
tools\build.ps1                    # MSVC, výstup v build\
tools\build.ps1 -Compiler mingw    # MinGW, výstup v build-mingw\
```

Na zdieľanie je určený build z MSVC: `VodkaShop.dll` má runtime pribalený a potrebuje len knižnice, ktoré sú súčasťou Windows.

## Testy bez hry

```powershell
tools\test.ps1
tools\test.ps1 -BuildDir build-mingw
```

Skript spustí jednotkové testy a potom falošný launcher (`vmod_host`). Ten načíta módy z priečinka tak ako VODKA, namapuje falošnú hru (`tests/fake_title`) pod menom, aké má skutočná, a prejde celý scenár:

1. prvé spustenie: čítanie peňazí, nákup, priveľmi drahá vec, model, ktorý sa nenačíta;
2. druhé spustenie nad tým istým priečinkom: kúpené veci ostali;
3. dáta, ktoré idú hráčovi, pre build, v ktorom ešte nič nie je nájdené: nič sa nepredá, hra ostane nedotknutá;
4. sonda a mód, ktorý sa počas behu „hry“ zastaví, uvoľní a načíta znova.

Kontroluje aj to, že save sa pred zásahom skopíroval a originál sa nezmenil. Niektoré kontroly ukážu na pár sekúnd malé okná; kým beží hra, vynechajú sa. Úspešný beh končí riadkom `All tests passed.`

Testy overujú mód, nie hru. Či mód sedí so skutočnou hrou, ukáže až hra.

## Zdieľanie

```powershell
tools\package.ps1
```

Skript najprv spustí testy a potom vytvorí `dist\VodkaShop-<verzia>.zip`, `dist\HelloVodka-<verzia>.zip` a `dist\SHA256SUMS.txt`. V balíku je DLL, dátové súbory, vlastné obrázky z `mods\shop\data\images\` a návod pre hráča (`CITAJ-MA.txt`, anglicky a slovensky). Skript odmietne balík, v ktorom je čokoľvek iné, a DLL, ktorá potrebuje knižnicu mimo Windows.

Do balíka ani do repozitára nepatria súbory hry, ich časti, výpisy pamäte ani obrázky vystrihnuté z hry. Zverejnenie módu a licencia sú rozhodnutie vedúceho projektu; súbor `LICENSE` v repozitári zatiaľ nie je.

## Ako to funguje

Loader načíta pred štartom hry každú `.dll`, ktorá leží priamo v jeho priečinku `mods`; módom neponúka žiadne API. Samotná hra je v procese loadera obyčajný modul s menom `larp-image-<build>.dll`, kde `<build>` je 16 šestnástkových číslic, ktoré určujú build hry. Mód v `DllMain` len spustí vlastné vlákno a čaká na tento modul.

Pre build `b99f876b74d4a77f` VodkaShop potom skontroluje bajty kódu hry, ktorý ide použiť, a zavesí sa na appku Real Estate: keď hra naplní zoznam appky, mód doň pridá vlastné inzeráty s vlastnými obrázkami a textami a sám odpovedá na „Buy“, „Set Destination“ a „View on Map“ pri nich. Adresy na to sú v DLL, takže nový build hry potrebuje novú DLL. Druhý háčik púšťa pre mód príkazy skriptov hry, a to vo chvíli, keď beží skript hry: poloha hráča, presun a stavanie objektov. Peniaze sa berú vlastnou funkciou hry na odobratie predmetu z inventára; do pamäte hry sa priamo nič nezapisuje. Vlastníctvo je v súbore módu `saves\<slot>.json`, nikdy v hernom save.

Staršia cesta v kóde ostáva: `builds\<build>.json` opisuje adresy a „procy“ (krátke postupy ako „načítaj model, počkaj, vytvor auto“) pre autá a iný tovar; pre súčasný build v ňom nie sú. Vlastné okno módu v podobe mobilu existuje len v testovacom programe pre vývojárov; hráč ho nikdy neuvidí.

## Ako doplniť nález o hre

Adresy pre appku Real Estate, peniaze a objekty sú v DLL. To, čo mód vie o builde hry pre autá a ďalší tovar, je v `builds\<build>.json`. `<build>` je 16 znakov z mena modulu hry (`larp-image-<build>.dll`). Nový nález tam je úprava textu, nie nová DLL.

```jsonc
"functions": {
  // vzor bajtov, ktorý sa v kóde nájde práve raz (odporúčané)
  "cmd.create_vehicle": { "pattern": "48 8B C4 48 89 58 ?? 55", "offset": 0 },
  // alebo pevný posun od začiatku modulu, s kontrolou bajtov
  "cmd.player_ped": { "rva": "0x1234567", "verify": "48 83 EC 28" }
},
"values": {
  // ukazovateľ z Cheat Engine: adresa a posuny v tom istom poradí
  "player.cash": { "address": { "rva": "0xab56e38" }, "chain": ["0x10", "0x248"], "type": "i32" }
},
"tick": { "kind": "callsite", "address": { "rva": "0x7c5ee1", "verify": "E8 1A 3A 3A 00" } }
```

Hodnoty v ukážke sú vymyslené, okrem tých v časti `known` skutočného súboru. Čo ktorý krok postupu (`procs`) robí, je popísané v [sdk/include/vmod/proc.h](sdk/include/vmod/proc.h). Mód po štarte vypíše do logu, čo sa v build súbore nenašlo. Postup krok za krokom: [docs/kb/postupy.md](docs/kb/postupy.md).

## Nový mód

1. Skopíruj `mods/hello` do `mods/<meno>` a pridaj cieľ do `CMakeLists.txt` podľa HelloVodka.
2. V `DllMain` iba spusti vlastné vlákno. Hra sa načíta až po módoch, preto na ňu čakaj cez `vmod::find_title`.
3. Funkcie hry volaj len z herného vlákna, nikdy z vlastného.

## Pravidlá projektu

- Iba hra jedného hráča. Žiadne online funkcie, žiadne obchádzanie ochrán.
- VODKA sa neupravuje. Mód je DLL v priečinku `mods`.
- Do repozitára ani do balíka nejdú súbory hry: ani celé, ani ich časti, výpisy pamäte, záznamy či obrázky vystrihnuté z hry.
- Len vlastný kód, vlastné obrázky a vlastné poznámky.
- Cudzí nástroj, mód ani DLL sa nespúšťa ani nepridáva bez bezpečnostnej kontroly.
- Originálna kópia hry je len na čítanie. Savy sa pred zásahom zálohujú (mód to robí pri každom štarte: pozri [Inštalácia](#inštalácia)). Mód mení stav hry (berie peniaze z vrecka a stavia objekty vo svete), ale súbory savov hry nezapisuje; vlastníctvo si píše do vlastného súboru.
- **Licencia nie je rozhodnutá.** Súbor `LICENSE` v repozitári zámerne nie je: licencia a zverejnenie módu sú rozhodnutie vedúceho projektu (báza znalostí, D-011). Dovtedy sa žiadny balík mimo tímu nezverejňuje.

## Báza znalostí a ďalšie čítanie

- [docs/kb/](docs/kb/README.md) – nálezy s označením OVERENÉ alebo PREDPOKLAD, mapa funkcií, formáty súborov, rozhodnutia, slepé uličky, postupy a ďalšie kroky.
- [CONTRIBUTING.md](CONTRIBUTING.md) – príprava, build, testy, balíky, zvyklosti a pravidlá pre dôkazy (anglicky).
- [docs/EDITOR.md](docs/EDITOR.md) – editor priestorov MapMaster Studio.
- [docs/MODDING.md](docs/MODDING.md) – obchody a tovar v `catalog.json`, obrázky, build súbor, nový mód (anglicky). Jeho časti o vlastnom mobile módu, jeho klávesoch a `theme.json` platia len pre testovací program, nie pre hru.
- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) – mapovanie hry: sonda, záznamy pamäte, hra bez človeka pri klávesnici (anglicky).
