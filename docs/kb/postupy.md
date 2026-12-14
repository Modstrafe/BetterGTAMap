# Postupy

## P-01 Build a testy

```powershell
tools\build.ps1          # preloží do build\
tools\test.ps1           # všetky testy bez hry
```

Treba CMake, Ninja a Visual Studio alebo Build Tools s C++. Druhý kompilátor na kontrolu: `tools\build.ps1 -Compiler mingw` a `tools\test.ps1 -BuildDir build-mingw`.

Test končí riadkom `All tests passed.` Obrázky obrazoviek mobilu sú potom v `build\stage\`.

`tools\test.ps1` na pár sekúnd ukáže malé okná (náhrada okna hry, skúšaný mobil). Keď na počítači niekto pracuje a okná mu prekážajú, spusti len `build\vmod_unit.exe`: ten beží celý v konzole.

Editor priestorov sa prekladá zvlášť: `cargo build --release` a `cargo test` v priečinku `editor\` ([docs/EDITOR.md](../EDITOR.md)).

## P-02 Inštalácia do pracovnej kópie a odinštalovanie

Pracovná kópia je kópia priečinka s VODKA, nie originál. Hra aj launcher sú zatvorené.

1. Vytvor `mods\` vedľa `vodka.exe`.
2. Skopíruj tam `build\VodkaShop.dll` a obsah `mods\shop\data\` do `mods\VodkaShop\`. Alebo rozbaľ `dist\VodkaShop-<verzia>.zip` vedľa `vodka.exe`.
3. Spusti hru a načítaj save. Mód je pripravený asi 3 minúty po štarte hry (F-0036). Potom otvor herný mobil (šípka hore), appku Real Estate, a na konci zoznamu sú inzeráty módu.

Keď hra po pridaní módu nenabehne: nastav premennú prostredia `LARP_NO_MODS=1` alebo zmaž DLL z `mods\`. Mód nemení nič mimo svojho priečinka, takže zmazaním `VodkaShop.dll` a `mods\VodkaShop\` je preč. V `mods\VodkaShop\saves\` je evidencia kúpených vecí a v `backups\` kópie savov; tie si pred zmazaním odlož, ak ich chceš.

## P-03 Overiť bajty na adrese bez hry

```powershell
tools\peek.ps1 -Sections                 # sekcie modulu hry
tools\peek.ps1 0x7c5ee1, 0xb69900        # 16 bajtov na každej adrese
```

Číta súbor hry z cache vrstvy, nič nemení. Hodí sa na kontrolu `verify` pred zápisom do build súboru. Pozor: čo je v pamäti, sa môže líšiť (F-0006).

## P-04 Nájsť peniaze a zapísať ich

Robí sa vlastnou sondou (P-11), nie cudzím programom. Hra beží, save je načítaný.

1. Pozri sa v hre, koľko máš hotovosti, napríklad 5 000, a hľadaj to číslo:

   ```powershell
   tools\probe.ps1 "scan i32 5000"
   ```
2. Zmeň hotovosť v hre (kúp niečo, zarob) a nechaj len miesta, kde je teraz nové číslo. Opakuj, kým neostane pár miest:

   ```powershell
   tools\probe.ps1 "next 4200" "hits 20"
   ```

   Keď sa nenájde nič, skús `i64` alebo `f32`.
3. Pre miesto, ktoré ostalo, nájdi cestu ukazovateľov z vlastných dát hry. Sonda ju vypíše rovno v tvare pre build súbor:

   ```powershell
   tools\probe.ps1 "chain h0"
   ```
4. Reštartuj hru a over, že cesta stále ukazuje na hotovosť (`tools\probe.ps1 "r i32 [[t+0x…]+0x…]+0x…"`). Bez toho ju nezapisuj.
5. Zapíš ju do `builds\b99f876b74d4a77f.json` ako `player.cash`:

   ```jsonc
   "player.cash": { "address": { "rva": "0xab56e38" }, "chain": ["0x10", "0x248"], "type": "i32" }
   ```

   Hodnoty v ukážke sú vymyslené. Prázdna `chain` znamená, že hodnota je priamo na adrese.
6. Zapíš nález do [nalezy.md](nalezy.md) a uprav [mapa-funkcii.md](mapa-funkcii.md).

Ak hra drží peniaze inak (napríklad ako štatistiku, ktorú treba meniť funkciou), cesta po reštarte nevydrží alebo sa zmena neuloží. Vtedy treba funkciu (P-05) a postupy `money.get` a `money.add` prepísať na volanie.

## P-05 Nájsť funkciu a zapísať ju

1. Nájdi funkciu v bežiacej hre: debuggerom na mieste, kde ju hra sama volá (napríklad bod prerušenia pri vzniku vozidla), alebo cez tabuľku skriptových príkazov, ak ju nájdeš.
2. Z jej začiatku zober toľko bajtov, aby sa v kóde hry našli práve raz. Bajty, ktoré sú adresou alebo posunom (menia sa medzi buildmi), nahraď `??`.
3. Zapíš ju do build súboru:

   ```jsonc
   "cmd.create_vehicle": { "pattern": "48 8B C4 48 89 58 ?? 55 56 57", "offset": 0 }
   ```

   Keď vzor nájsť nevieš, použi `{"rva": "0x…", "verify": "…"}`; platí len pre tento build.
4. Over poradie a počet argumentov a uprav postup v `procs`, ak sa líši od predpokladu.
5. Spusti hru. Mód napíše do logu, či sa vzor našiel raz, viackrát, alebo vôbec.

## P-06 Vyskúšať nález v hre

1. Pred pokusom over, že existuje čerstvá kópia savov (launcher si robí vlastné, mód tiež pred prvým zásahom).
2. Spusti hru a načítaj save. Mód v hre nič vlastné neukazuje; čo robí, je v `mods\VodkaShop\VodkaShop.log`.
3. Počkaj, kým log povie `estate: ready: our listings are in the Real Estate app from its next opening` (asi 3 minúty po štarte hry). Riadky `world: … NOT bound` alebo `estate: … nothing is hooked` znamenajú, že kontrola bajtov nesedí a tá časť módu sa nezapla.
4. Otvor herný mobil, appku Real Estate, inzerát módu. Set Destination je skúška presunu, Buy skúška peňazí, predmetov a záznamu o vlastníctve. Peniaze sa berú naozaj: po skúške ich vráť (pokusný modul WorldLab, `pay -N`) a zmaž skúšobný záznam v `mods\VodkaShop\saves\`.
5. Nález je OVERENÝ až po druhom potvrdení, z toho raz po reštarte hry.

Keď hra spadne: vypni mód (P-02), ulož si log aj `crashes.log` vrstvy a zapíš, čo si skúšal. Novú adresu alebo háčik skúšaj ako prvé a samostatne, bez ďalších zmien, najprv pokusným modulom (`mods/lab/`), až potom v móde.

## P-07 Pridať priestor na predaj

V hre mód ukazuje len nehnuteľnosti (D-016). Nový priestor je jeden súbor `mods\VodkaShop\premises\<id>.json`; tvar je v [formaty.md](formaty.md).

1. Najľahšie editorom `VodkaEdit` ([docs/EDITOR.md](../EDITOR.md)): nový priestor, meno, druh, cena, poloha, predmety z knižnice, uložiť do priečinka `premises`.
2. Polohu zisti v hre: postav sa na miesto a prečítaj `mods\VodkaShop\live.json`, alebo ju v editore prevezmi tlačidlom. `z` v polohe je stred postavy, asi 1,0 m nad zemou.
3. Predmety: `offset` je posun v metroch od polohy priestoru. Predmety nepadajú; na zemi stojí predmet s výškou −1,0 (F-0033). Na svahu treba výšku doladiť po kuse. Dvere a priechody nechaj voľné.
4. Obrázok inzerátu: vlastný PNG, ukazuje sa 512 × 512. Žiadne snímky z hry ani výrezy z nich.
5. Reštartuj hru. V `VodkaShop.log` hľadaj riadok `premises: N file(s) …: K loaded, M skipped`; preskočený súbor má vlastný riadok s dôvodom.
6. Skús to celé: appka Real Estate, inzerát, Set Destination (presun na miesto), Buy, pozrieť predmety. Peniaze sa berú z vrecka naozaj; na skúšanie si sprav kópiu savov (P-13 ju robí sama).

Obchody s autami a klenotmi v `catalog.json` (`apps`, `style`, `glyph`) v hre vidno nie je; ukazuje ich len testovací program (`tools\test.ps1`, obrázky v `build\stage\`).

## P-08 Vzhľad mobilu módu – už len pre testovací program

Vlastný mobil módu v hre nie je (D-016). `theme.json` mení len to, ako ho kreslí testovací program. Inzeráty v hre kreslí hra sama; mód k nim dodáva obrázok, názov, cenu a miesto.

## P-09 Balík na zdieľanie

```powershell
tools\package.ps1
```

Najprv prebehnú testy. Výsledok je v `dist\`: zip pre každý mód a `SHA256SUMS.txt`. Pred odoslaním:

- otvor zip a pozri, že je v ňom len DLL, textové súbory a vlastné obrázky;
- pošli spolu s ním riadok zo `SHA256SUMS.txt`, aby si príjemca mohol súbor overiť;
- zverejnenie mimo tímu je rozhodnutie vedúceho (D-011).

## P-10 Nový mód zo šablóny

1. Skopíruj `mods/hello` do `mods/<meno>` a v `CMakeLists.txt` pridaj cieľ podľa `HelloVodka`.
2. V `DllMain` len spusti vlákno. Na hru čakaj cez `vmod::find_title`.
3. Každú adresu hry pred použitím over bajtmi; príkazy skriptov viaž cez `vmod/native.h` a volaj len vnútri `vmod::native::run_in_script` (D-020, [mapa-funkcii.md](mapa-funkcii.md)).
4. V hre neukazuj nič vlastné: žiadne okno, riadok ani kláves (D-016). Čo má hráč vidieť, patrí do rozhrania hry.
5. Keby mód predsa potreboval vlastné okno (nástroj pre vývojárov), nikdy ho neukazuj skôr, než `vmod::game_window_settled(okno hry)` vráti áno. Okno módu viditeľné pri štarte hry dostane jej obraz a hra ostane biela (F-0018).
6. Pridaj ho do `tools\test.ps1` a `tools\package.ps1`.

## P-11 Sonda (VodkaProbe)

Vlastný nástroj na mapovanie: DLL, ktorá v bežiacej hre číta pamäť a odpovedá na príkazy. Nič z hry nevolá. Zapisovať vie len v laboratórnom režime (`tools\install.ps1 -Probe -Lab`, rozhodnutie D-014): príkazy `w`, `wb`, `cp` a `alloc`; bez `-Lab` ich odmietne. Je len pre tím, do balíkov nejde.

1. `build\VodkaProbe.dll` skopíruj do `mods\` vedľa `vodka.exe` a spusti hru.
2. Príkazy posielaj z PowerShellu; každý argument je jeden príkaz:

   ```powershell
   tools\probe.ps1 help
   tools\probe.ps1 info wnd
   tools\probe.ps1 "r ptr t+0xab56e38" "rb t+0xb69900 16"
   ```

| Príkaz | Čo robí |
|---|---|
| `info`, `mods`, `wnd` | modul hry a jeho sekcie; načítané moduly; okná procesu |
| `r TYP ADRESA`, `rb ADRESA [N]`, `str ADRESA` | hodnota, bajty, text |
| `watch TYP ADRESA [MS]` | ako sa hodnota mení v čase |
| `scan TYP HODNOTA` | všetky miesta v zapisovateľnej pamäti s tou hodnotou (aj `OD..DO`) |
| `next HODNOTA`, `next same`, `changed`, `up`, `down` | zúženie nájdených miest |
| `hits [N]` | nájdené miesta a čo v nich je teraz |
| `chain ADRESA` | cesty ukazovateľov z vlastných dát hry k adrese |
| `pat BAJTY…` | vzor bajtov v kóde hry |
| `xref ADRESA` | miesta v kóde hry, ktoré na adresu odkazujú |
| `findstr TEXT`, `findstrw TEXT`, `findb BAJTY…` | text alebo bajty kdekoľvek v pamäti |
| `snap [POPIS]` | uloží snímku pamäte (P-12) |

Adresa je výraz: `0x1234`, `t` (začiatok modulu hry), `t+0xab56e38`, `[x]` (8 bajtov na adrese x), `h3` (tretie nájdené miesto), a `+`, `-` medzi nimi.

Prehľadanie celej pamäte hry trvá; počas neho môže hra na chvíľu spomaliť.

## P-12 Záznam: stav hry uložiť klávesom, rozobrať bez hry

Na veci, ktoré sa dajú nájsť len porovnaním stavov (mobil otvorený a zavretý, ktorá appka je vybraná, peniaze pred nákupom a po ňom). Hráč v hre stláča jeden kláves, rozbor sa robí neskôr a dá sa opakovať.

**Príprava (hra je vypnutá)**

```powershell
tools\install.ps1 -Probe -Session mobil
```

Skopíruje sondu, jej `probe.json` a kroky z `mods\probe\data\session-mobil.txt` ako `mods\VodkaProbe\session.txt`. Vlastné kroky: nový súbor `session-<meno>.txt`, riadok = krok, `#` je poznámka.

**V hre**

1. Hra sa spustí ako vždy, na celú obrazovku. Pásik s textom, čo spraviť, sa ukáže hore v okne hry až potom (pri hre nastavenej do okna s rámom po 90 sekundách od spustenia). Kým pásik nevidno, F11 nerobí nič.
2. Sprav, čo pásik píše, a stlač **F11**.
3. Pípne, pásik napíše „ukladám“. Nič nemeň, kým nepípne znova a pásik neukáže ďalší krok. Prvé uloženie trvá okolo pol minúty až minúty, ďalšie pár sekúnd.
4. Po poslednom kroku pásik napíše, že je hotovo. Hru možno vypnúť.

Ak hra po spustení nevyzerá ako vždy (biele okno, okno s rámom), vypni ju a sondu z `mods\` odstráň (`VodkaProbe.dll`); je to prípad z F-0018.

Každý krok uloží do `mods\VodkaProbe\rec\<čas>\` obrázok okna hry aj s pásikom (`01.png`), snímku pamäte (`01.snap`) a popis (`01.txt`); obsah stránok je v `pages.bin`. Záznam mobilu má okolo 10–30 GB.

**Rozbor (hra je vypnutá)**

```powershell
tools\snap.ps1 -List                         # aké záznamy sú
tools\snap.ps1 snaps                         # snímky najnovšieho záznamu
tools\snap.ps1 "flag 1,3,11 2,4,10 u32"      # miesta s jednou hodnotou pri zavretom a inou pri otvorenom mobile
tools\snap.ps1 "seq 4,5,6,7 u32"             # miesta, ktoré idú po rovnakom kroku (vybraná appka)
tools\snap.ps1 "use 2" "findstr UiHomeScreenApp" "chain h0"
```

Fungujú všetky príkazy z P-11 okrem `watch` a `wnd`; čítajú snímku, ktorú vybral `use N`. Nájdené miesta ostávajú pri prepnutí snímky, takže `scan` v jednej a `next` v druhej porovnáva stavy. `flag` a `seq` uvádzajú najprv miesta vo vlastných dátach hry (tie sú v každom spustení na rovnakom mieste modulu).

**Pravidlá**

- Záznam obsahuje pamäť hry, teda jej dáta. Ostáva na tomto počítači vedľa hry: nepatrí do repozitára, do balíka ani nikomu inému.
- Po zapísaní nálezov do [nalezy.md](nalezy.md) záznam zmaž (`mods\VodkaProbe\rec\<čas>\`). Výnimka: kým sa z neho overujú pravidlá, ktoré mód používa (F-0019), oplatí sa ho nechať; nové pravidlo sa na ňom dá skúsiť bez spustenia hry.
- Miesto nájdené v jednom zázname je PREDPOKLAD. OVERENÉ je až po druhom zázname z nového spustenia hry.
- Keď netreba nahrávať, nainštaluj sondu bez krokov (`tools\install.ps1 -Probe -Session none`); pásik sa potom neukazuje.

## P-13 Hra bez človeka pri klávesnici

Na skúšky, ktoré netreba hrať: či sa mód načíta, či je mobil vidno, čo spraví kláves, čítanie pamäte v danom stave hry. Skript robí to, čo by robil hráč, a nič vo VODKA ani v hre nemení.

```powershell
tools\install.ps1 -Probe -Session none      # nové DLL do mods\ (hra je vypnutá)
tools\game.ps1 start                        # skopíruje savy vedľa, stlačí Play v launcheri, počká na okno
tools\game.ps1 key wait14000 space          # 14 s počká na výber postavy a potvrdí ho
tools\game.ps1 world -TimeoutSec 400        # počká, kým je nakreslený svet
tools\game.ps1 key wait3000 w -HoldMs 500   # krok vpred, postava sa prestane opierať
tools\game.ps1 key up wait3000              # herný mobil
tools\game.ps1 shot C:\cesta\obrazok.png    # okno hry ako obrázok; s X Y W H výrez v plnej veľkosti
tools\game.ps1 state                        # čo beží, kde je okno hry, ktoré okná módov vidno
tools\probe.ps1 "r u32 0x…"                 # sonda, ako v P-11
tools\game.ps1 key ctrl wait2500            # odložiť mobil
tools\game.ps1 stop                         # zavrie okno hry tak ako krížik
```

- Mená klávesov: písmená a číslice, `space`, `enter`, `esc`, `ctrl`, `shift`, `tab`, šípky `up` `down` `left` `right`, `f1` až `f12`. `waitN` medzi nimi počká N milisekúnd. Kláves sa drží 120 ms (`-HoldMs`), medzi klávesmi je 450 ms (`-DelayMs`).
- Klávesy idú oknu, ktoré je v popredí. Skript si okno hry dá do popredia sám; počas skúšky na počítači nikto nepracuje. Keď predsa pracuje, jeho klávesy končia v hre a `shot` zachytí jeho okná (F-0035): čakaj čítaním záznamu modulu, nie cez `key waitN`, a kroky s klávesmi rob v krátkych dávkach.
- Keď `world` nedočká a na obrazovke sú riadky „ACCOUNT PICKER (Y) / PLAYER (A)“, pomôže `tools\game.ps1 key space` a `world` znova.
- Pokusné moduly (`worldlab.json`, `tilelab.json`) sa ovládajú súborom: číslo `run` zmeniť, na odpoveď čakať v ich zázname. Na to okno hry v popredí netreba.
- `start` odmietne bežať, keď hra už beží. `stop` zavrie len hru, ktorú spustil `start`.
- V launcheri sa stláča jediné tlačidlo, Play. Ponuku aktualizácie skript nevidí a nestláča; keby tlačidlo Play nemalo meno „Play“ alebo nebolo povolené, skript skončí chybou a nestlačí nič.
- Hra si počas behu sama ukladá (autosave). Kópie savov spred každého štartu sú v `%APPDATA%\app.skuza.vodka\data\<id>\saves-backup-auto-<čas>`; staré treba občas zmazať ručne.
- Po `stop` pozri koniec `%APPDATA%\app.skuza.vodka\logs\launcher.log`: čisté zatvorenie končí riadkami `title: suspending (window closed)` a `[launcher] Play finished`. Veľkosť `crashes.log` v priečinku s dátami sa nemá zmeniť.
- Snímky okna hry sú obrázky z hry: sú na porovnanie na tomto počítači, do repozitára ani do balíka nejdú.
- **Keď je pri počítači človek, hra sa bez jeho súhlasu nespúšťa.** `key`, `shot` aj `front` berú fokus a obrazovku; cudzie klávesy potom končia v hre a naše v cudzom menu (F-0037). Bez fokusu sa dá: čítať logy, ovládať pokusné moduly súborom, zavrieť hru (`stop`) a odfotiť okno cez `PrintWindow`.
- `key` pred každým klávesom overí, že okno hry je vpredu. Keď nie je, skončí chybou a vypíše, ktoré klávesy nestlačil; nič neposiela naslepo.
- Mód je po čistom štarte pripravený až o 2,5 až 3 minúty (F-0036). Na appku Real Estate čakaj podľa `VodkaShop.log`, nie podľa času.
- Cesta k inzerátom módu: `key up` (mobil), šípkami na dlaždicu Real Estate, `space`, šípkou dole na koniec zoznamu, `space` otvorí hárok s voľbami, `ctrl` je späť.
- Prečo to tak je a čo sa pri tom zistilo: F-0022, F-0035, F-0037.

## P-14 Editor ovládaný v okne a sken mapy

Na skúšky editora bez človeka: skript spustí VodkaEdit, kliká a píše skutočnou myšou a klávesnicou a po krokoch okno fotí. S bežiacou hrou (P-13) sa tak dá skúšať aj živý náhľad.

```powershell
cd editor; cargo build --release; cd ..
tools\edit-drive.ps1 -OutDir C:\cesta\obrazky -Steps "wait 3", "click 482 57", "wait 2", "shot zhora"
tools\edit-drive.ps1 -OutDir C:\cesta\obrazky -Steps "click 732 18", "wait 6", "snap nahlad", "click 978 18", "wait 8", "gshot hra", "click 732 18"
```

- Kroky: `wait s`, `shot meno`, `click x y`, `move x y`, `drag x1 y1 x2 y2 [left|right|middle]`, `scroll x y n`, `hold kód s` (kláves držaný, kód virtuálneho klávesu desiatkovo: W 87, S 83, E 69), `key text`, `snap meno` (kópia `preview.json` a `preview-state.json`), `gshot meno` (snímka hry a `live.json`).
- Súradnice sú vnútri okna (1300 × 740 po otvorení). Dôležité miesta 14. 12. 2026: „Live preview“ 732,18; „Go there“ 978,18 (len keď je náhľad zapnutý); „Save“ 485,18; „Template...“ 103,121; „Go to place“ 396,57; „Top view“ 482,57; „Look from the player“ 598,57; „Move place here“ 739,57; „Map“ 842,57. Po zmene rozloženia ich treba prečítať z čerstvej snímky.
- Skript neklikne, keď editor nie je vpredu alebo bod nepatrí jeho oknu. Počas skúšky sa hýbe myš: na počítači nikto nepracuje (pravidlo z P-13).
- Editor so stavom „neuložené“ sa pri zatvorení pýta; skript ho po 4 s ukončí natvrdo a súbor `preview.json` vtedy ostane zapnutý. Náhľad preto pred koncom vypni (druhé kliknutie na prepínač).
- Snímky ukazujú zmeranú mapu a hru: len na tomto počítači, mimo repozitára.

**Sken celej mapy** (F-0041, F-0042): hra v behu a hráč vo svete, v editore „Map“ > „Scan the whole map...“ a potvrdiť. Trvá asi dve hodiny, hra sa nedá hrať, hráč lieta po mape. Stav je v `mods\VodkaShop\scan-state.json` a v logu módu (riadky `scan:`). Dá sa zastaviť („Stop“) a pustiť znova: hotové dlaždice sa preskočia. Po skončení hru pred hraním spusti znova (F-0043). Stred ani štart skenu nedávaj nad otvorené more: hra tam zamrznutého hráča do asi 9 s zabije.
