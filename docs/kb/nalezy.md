# Nálezy

Stavy a pravidlá sú v [README.md](README.md). Adresy sú posuny od začiatku modulu hry (RVA), ak nie je napísané inak. „Zdroj larp“ znamená zdrojový kód vrstvy larp (GPL-3.0-or-later), z ktorej VODKA vychádza; cesta je uvedená pri náleze.

Všetky nálezy sa týkajú buildu `b99f876b74d4a77f`. F-0001 až F-0018 sú z 12. 12. 2026, F-0019 až F-0039 z 13. 12. 2026, F-0040 až F-0043 zo 14. 12. 2026. Nálezy F-0001 až F-0014 vznikli bez spustenej hry, zo zdrojového kódu a zo súborov na disku. Prvé spustenie hry s módmi (12. 12. 2026 o 20:50) je zapísané v F-0015. V noci na 13. 12. 2026 sa hra spustila šesťkrát po sebe bez človeka pri klávesnici (F-0022); tieto behy sa v nálezoch volajú „beh 1“ až „beh 6“. Ďalšie behy z 13. 12. majú čísla 7 až 13. Každý beh je nové spustenie hry, teda potvrdenie „po reštarte“; všetky sú v tabuľke:

| Beh | Čas | Čo sa v ňom robilo |
|---|---|---|
| 1 | 12. 12., 23:32 | záznam pamäte podľa P-12 (11 snímok) |
| 2 | 12. 12., 23:55 | polia objektu mobilu naživo, pohyby na okrajoch, skúška zadržania klávesov, herné appky |
| 3 | 13. 12., 00:24 | prvá skúška prepojenia s herným mobilom (zlyhala, S-009) |
| 4 | 13. 12., 00:34 | riadok „OBCHODY“ na hernom mobile, obchody cez F4, klávesy zadržané |
| 5 | 13. 12., 00:39 | väzby medzi objektmi mobilu naživo |
| 6 | 13. 12., 00:48 | celý prechod: herný mobil, G, obchody, späť, herný mobil |
| 7 | 13. 12., 01:05 | štart bez zapnutého zápisu sondy (chyba inštalátora), hneď čisto zavretý |
| 8 | 13. 12., 01:06 | prvé zápisy do pamäte hry sondou (`-Lab`): poradie dlaždíc, pätnásta položka, stavba dlaždice (F-0024); skončil pádom hry o 01:20 po prepise textu (S-011) |
| 9 | 13. 12., 08:51 | po reštarte počítača: tri kontroly k príkazom hry (F-0025), mriežka pred prvým otvorením mobilu; čisto zavretý |
| 10 | 13. 12., 08:58 | dátový model mobilu v pamäti skriptov (F-0026), záznam príkazov pri otvorení mobilu (F-0027), skryté herné appky a prvá vlastná dlaždica s vlastným názvom (F-0028), výmena kódu bez reštartu a sledovanie zápisov naživo (F-0029) |
| 11 | 13. 12., 18:32 | vlastný obrázok v rozhraní (F-0030), realitná appka hry a vlastný inzerát v nej (F-0031, F-0032), príkazy sveta: poloha, presun, objekty (F-0033), peniaze hráča (F-0034), súbeh s človekom pri počítači (F-0035) |
| 12 | 13. 12., 19:31 | čistý štart s nainštalovaným módom: predmety vlastneného priestoru postavené znova, kúpa druhého priestoru, výšky predmetov, vrátenie skúšobných peňazí (F-0036) |
| 13 | 13. 12., 19:50 | čistý štart s inštaláciou pre hráča (bez sondy, bez záznamu o vlastníctve): mód pripravený, peniaze po vrátení sedia so savom; appka sa už neotvárala, hru zavrel používateľ (F-0036, F-0037) |
| 14 | 13. 12., 20:40 | čistý štart s inštaláciou pre hráča a dvoma súbormi priestorov z editora: kópia savov módom, inzeráty zo súborov, kúpa, presun, odmietnutie bez peňazí, snímka cez `PrintWindow` (F-0038) |
| 15 | 13. 12., 20:47 | reštart so sondou: kúpený priestor zo súboru postavený znova, živý náhľad z `preview.json` (postaviť, posunúť, zmazať, neznámy model, vlastnený priestor, presun hráča, koniec náhľadu), vrátenie peňazí; hľadanie príkazu na otočenie (F-0038, F-0039) |
| 16 | 13. 12., 23:50 | otočenie predmetu: pokusný modul a živý náhľad; peniaze po reštarte sedia (13 612 / 37 011) (F-0039) |
| 17 | 14. 12., 00:46 | výška zeme pod bodom: príkaz, dosah od hráča, rýchlosť; zamrznutý hráč presúvaný po mape (508 presunov), načítanie po presune, rám mapy; mimo mapy hra hráča 12-krát zabila a oživila, peniaze sedia (13 612 / 37 011) (F-0040) |
| 18 | 14. 12., 02:04 | sken mapy z módu: prvá skúška na ploche (polomer 300 m, 26 dlaždíc, 1,86 s na dlaždicu), hráč vrátený a odmrazený; diera na hranici x −512 (F-0041) |
| 19 | 14. 12., 02:13 | sken mapy: oprava diery a rýchlejšie čakanie, plocha znova (25 dlaždíc, 0,68 s na dlaždicu), pohľad v editore; potom sken celej mapy: 125 minút, 9 762 dlaždíc, žiadna udalosť (F-0042); po ňom editor ovládaný v okne myšou a klávesmi proti hre: živý náhľad, presun miesta na bod mapy, „Go there“ (F-0042); hráč po dlhom skene ostal stáť a nereagoval (F-0043) |
| 20 | 14. 12., 04:35 | čerstvá hra: chôdza funguje, „Go there“ položí hráča na zem; sken celej mapy na 20 s do pokusného priečinka a stop: hráč chodí; opakovaná žiadosť o celú mapu: nič na návštevu, ale čítanie priečinka 12,6 s; pokus so štartom nad morom: hráč raz zabitý a oživený (F-0043) |
| 21 | 14. 12., 04:43 | kontrola pristátia po skene: „came down in 359 ms and is free“, hráč chodí; „Scan this area“ z editora zastavil mód na 67 s čítaním priečinka dlaždíc (F-0042) |
| 22 | 14. 12., 04:50 | priečinok dlaždíc sa už len vypíše (16 ms); „Scan this area“ a „Scan the whole map“ z okna editora: mód odpovie hneď, že niet čo merať (F-0042) |

## F-0001 Ako sa načítavajú módy

Vrstva pri štarte načíta každý súbor `.dll` a `.asi`, ktorý leží priamo v priečinku `mods`. Hľadá v tomto poradí: `mods` o úroveň nad priečinkom s exe, `mods` vedľa exe, `%LOCALAPPDATA%\larp\mods`. V každom priečinku ide podľa abecedy; súbor s menom, ktoré už videla, preskočí. Načítava cez `LoadLibraryW`, takže sa spustí `DllMain` módu. Žiadne API módu neponúka. `LARP_NO_MODS=1` načítanie vypne. Módy sa načítajú skôr, než sa spustí hra.

- Zdroj: larp `apps/larp/src/mods.rs` (`load_mods`, `load_all`), volané z `apps/larp/src/main.rs`.
- VODKA (verzia 0.6.3): jej `README.md`, časť „Mods“, hovorí to isté o priečinku `mods` vedľa `vodka.exe` a dodáva dve veci, ktoré v zdroji larp nie sú: `LARP_MODS_DIR` pridá ďalší priečinok, a súbory `.asi` vedľa `vicehook.dll` (ViceHook) vrstva nenačíta sama, nechá ich jemu. Naše módy sú `.dll`, takže sa ich to netýka. Vo `vodka.exe` sú texty `LARP_NO_MODS`, `LARP_MODS_DIR`, `mods: off (LARP_NO_MODS=1)` a `mod loaded`.
- Stav: dá sa zopakovať zo zdroja larp a z README VODKA. Že VODKA našu DLL naozaj načíta, je **OVERENÉ** v bežiacej hre (F-0015).

## F-0002 Modul hry v pamäti

Vrstva si hru pripraví ako obyčajnú DLL a načíta ju do vlastného procesu. Súbor sa volá `larp-image-<prvých 16 znakov BLAKE3 pôvodného exe>.dll` a leží v `%APPDATA%\app.skuza.vodka\cache\images\`. Pre tento build je to `larp-image-b99f876b74d4a77f.dll`, 120 181 760 bajtov. V tom istom priečinku sú ďalšie štyri obrazy (13 KB až 976 KB); nie sú to hra.

Mód hru nájde ako načítaný modul, ktorého meno začína `larp-image-` a ktorý má aspoň 32 MB. Build pozná z mena.

- Zdroj: larp `crates/larp-loader/src/prepare.rs` (meno súboru); obsah priečinka na disku.
- Stav: meno a veľkosť súboru sú overené na disku. Že je v bežiacej VODKA načítaný pod týmto menom ako bežný modul, je **OVERENÉ** (F-0015, riadok `title found` v `HelloVodka.log`).

## F-0003 Ktorý build to je

BLAKE3 pôvodného exe je `b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93`. larp ho vedie ako jediný známy build, „Xbox Series master“, a v komentároch o ňom píše ako o verzii 1.0.2.1.

- Zdroj: larp `crates/larp-game/src/lib.rs` (`KNOWN_BUILDS`), komentáre v `apps/larp/src/run.rs`.
- Stav: dá sa zopakovať zo zdroja.

## F-0004 Rozloženie modulu hry

Preferovaná základná adresa je `0x140000000`. Sekcie: `.text` (RVA `0x1000`, veľkosť `0x5f3f966`, kód), `.rdata` (`0x5f41000`), `.data` (`0x67e2000`, v pamäti `0x43ec398`, v súbore len `0x622e00`), `.pdata` (`0xabcf000`), ďalej `.retplne`, `.tls`, `.voltbl`, `.xbld`, `.reloc`.

Väčšina `.data` v súbore nie je: vznikne až v pamäti, vynulovaná. Hodnoty ako ukazovateľ na hráča sa preto zo súboru prečítať nedajú.

- Zdroj: hlavička súboru z F-0002; zopakuješ cez `tools\peek.ps1 -Sections`.
- Stav: overené na súbore.

## F-0005 Adresy, ktoré pozná larp

| Meno | RVA | Čo to je | Kde v zdroji larp |
|---|---|---|---|
| `local_player` | `0xab56e38` | ukazovateľ na postavu hráča; jej handle je `u32` na `+0x9c` | `crates/larp-hle/src/vehicle.rs` `LOCAL_PLAYER` |
| `user_pause` | `0xabbe2e0` | bajt, nenulový, keď hru pozastavil hráč | `vehicle.rs` `USER_PAUSE` |
| `menu_pause` | `0xabbe2e1` | bajt, nenulový, keď hru pozastavilo menu | `vehicle.rs` `MENU_PAUSE` |
| `sys_pause` | `0x7446278` | bajt, nenulový, keď hru pozastavil systém | `vehicle.rs` `SYS_PAUSE` |
| `ui_frontend_active` | `0x9848c01` | bajt, nenulový, keď je otvorené hlavné menu | `vehicle.rs` `UI_FRONTEND_ACTIVE` |
| `ped_pool` | `0xabb6918` | zásobník postáv | `vehicle.rs` `PED_POOL` |
| `player_vehicle_fn` | `0x4dd7540` | funkcia: id postavy → držiak; bit `0x20` na `+16` znamená „vo vozidle“, ukazovateľ na vozidlo je na `+2200` | `crates/larp-loader/src/vehicle_notch.rs` `PLAYER_VEHICLE` |
| `auto_center_call` | `0x7c5ee1` | `call 0xb69900` v kamere, ktorá sleduje hráča; raz za snímku, kým kamera beží | `vehicle.rs` `AUTO_CENTER_CALL_SITE` |
| `watchdog_heartbeat` | `0x71b6338` | čas posledného „žijem“ pre strážcu hry | `crates/larp-loader/src/hooks.rs` |

Tie isté údaje sú v časti `known` súboru `mods/shop/data/builds/b99f876b74d4a77f.json`.

- Stav: adresy sú zo zdroja. Ich význam v bežiacej hre je **PREDPOKLAD**: larp ich používa, my sme ich v hre nečítali.

## F-0006 Bajty na troch z tých adries

| RVA | Bajty | Čo to potvrdzuje |
|---|---|---|
| `0x7c5ee1` | `E8 1A 3A 3A 00 48 89 F9` | `call` na `0xb69900`, zhodne s F-0005 |
| `0xb69900` | `56 57 53 48 83 EC 20 48 8B 81 D8 00 00 00` | začiatok funkcie; prvých 7 bajtov sa dá presunúť bez opravy adries |
| `0x4dd7540` | `89 C8 25 00 00 3E 00 3D 00 00 06 00 75 3A` | začiatok funkcie, ktorá pracuje s id postavy |

`0xab56e38` a `0xabbe2e0` ležia v časti `.data`, ktorá v súbore nie je (F-0004).

- Zdroj: súbor z F-0002; zopakuješ cez `tools\peek.ps1 0x7c5ee1, 0xb69900, 0x4dd7540`.
- Stav: overené na súbore. Vrstva kód hry pri štarte na niektorých miestach prepisuje, takže v pamäti môžu byť bajty iné; mód si ich pred použitím kontroluje (`verify`).

## F-0007 Mená funkcií v hre nie sú

V module hry sa nenašli mená skriptových príkazov ani texty, podľa ktorých by sa dali nájsť funkcie pre peniaze, vytvorenie vozidla alebo nehnuteľnosti. Hľadanie podľa textu v súbore k nim nevedie.

- Zdroj: hľadanie textov v súbore z F-0002.
- Stav: overené na súbore. Pozri [slepe-ulicky.md](slepe-ulicky.md).

## F-0008 Kde sú savy

Savy sú v `%APPDATA%\app.skuza.vodka\data\7952987A\saves\`, v podpriečinku `0009000000000001`. Launcher si vedľa nich robí vlastné kópie `saves-backup-<dátum>-<čas>` (text `saves-backup-` je vo `vodka-launcher.exe`; jedna taká kópia z 12. 12. 2026 18:22 na disku je).

Mód do týchto priečinkov nikdy nepíše. Pred prvým zásahom do hry si ich celé skopíruje do `mods\VodkaShop\backups\<čas>\`.

- Zdroj: obsah priečinka na disku.
- Stav: umiestnenie overené na disku. Formát savov nepoznáme a mód ho nepotrebuje.

## F-0009 Vrstva vie prepisovať to isté miesto, kam chceme tick

larp má voľbu `vehicle_auto_center`; keď je zapnutá, sám prepíše `call` na `0x7c5ee1` (F-0005) na vlastnú funkciu. Ak by si mód na to isté miesto dal tick, kontrola bajtov (`verify`) nesadne a mód tick neinštaluje – nič sa nepokazí, ale mód nebeží. Druhý kandidát, začiatok funkcie `0xb69900`, tento problém nemá.

- Zdroj: larp `crates/larp-hle/src/vehicle.rs`.
- Stav: **PREDPOKLAD** pre VODKA.

## F-0010 Spoločná stránka pre menu módu vo VODKA nie je

larp má voľbu `LARP_TRAINER=1`: namapuje stránku pamäte, cez ktorú vrstva posiela módu stlačené tlačidlá ovládača a počas otvoreného menu ich hre zadrží. Vo `vodka.exe` sa text `LARP_TRAINER` nenachádza, takže s touto cestou sa počítať nedá. Mód si vstup číta sám (klávesnica cez `GetAsyncKeyState`, ovládač cez XInput) a hre ho nezadržiava: šípky a čísla na numerickej klávesnici preto hra dostane tiež.

- Zdroj: larp `crates/larp-hle/src/modules/mod.rs`, `gameinput.rs`; texty vo `vodka.exe`.
- Stav: neprítomnosť textu overená na súbore. Či hra pri otvorenom mobile na tie klávesy reaguje rušivo, ukáže až hra.

## F-0011 Klávesy, ktoré už používa VODKA

VODKA má vlastné klávesy: `F5` až `F10` (pohľad, kamera, HUD, nastavenia), `[` a `]`, `Alt+Enter`. Menu MFG-Unlocker, ktoré launcher zapína, sa otvára klávesom `Backspace`. `F4` je voľný.

Mód preto otvára mobil cez `F4`. „Späť“ bolo pôvodne len na `Num0` a `Delete`; odkedy mód klávesy pri otvorenom mobile zadržiava (F-0020), nedostane sa `Backspace` k vrstve ani k hre, a „späť“ je v `shop.json` na `Ctrl`, `Backspace` a `Num0`.

- Zdroj: `README.md` VODKA 0.6.3 (časť o ovládaní), zdroj larp `apps/larp/src/mods.rs` (hlásenie o MFG-Unlocker).
- Stav: dá sa zopakovať zo zdroja. Čo robí hra so šípkami a numerickou klávesnicou, kým je mobil otvorený, je **neoverené**.

## F-0012 Hra beží v okne bez okrajov

Launcher spúšťa hru v režime „borderless fullscreen“ (riadok `display mode: borderless fullscreen queued` v jeho logu pri každom spustení 12. 12. 2026). Nad takým oknom vie Windows zobraziť iné okno, takže mobil módu by mal byť vidno.

- Zdroj: `%APPDATA%\app.skuza.vodka\logs\launcher.log`.
- Stav: režim overený z logu. Že je mobil nad hrou naozaj vidno, je **neoverené**.

## F-0013 Automatické centrovanie kamery je vo VODKA zapnuté

`F8` prepína centrovanie kamery vo vozidle medzi `auto`, `off` a `on`; predvolené je `auto`. To je tá istá funkcia, kvôli ktorej vrstva prepisuje volanie na `0x7c5ee1` (F-0009). Na tom mieste teda treba čakať zmenené bajty a ako tick skúšať najprv začiatok funkcie `0xb69900`.

- Zdroj: `README.md` VODKA 0.6.3.
- Stav: **PREDPOKLAD**, kým sa bajty neprečítajú z bežiacej hry (`tools\probe.ps1 "rb t+0x7c5ee1 8"`).

## F-0014 Herný mobil nie je v exe, je v archívoch hry

Hra má 208,6 GB a väčšinu tvorí 22 archívov `.rpf` (`levels.rpf`, `audio.rpf`, `data.rpf`, `common.rpf`, `script.rpf` a ďalšie). Archívy začínajú bajtmi `39 46 50 52` (značka `RPF9` odzadu) a ich obsah sa nedá čítať ako text: ani v `script.rpf` (4,2 MB), ani v `common.rpf`, ani v `data.rpf` sa nenájde jediné meno súboru.

Mená herných appiek (`RydeMe`, `ScooterBros`) ani slová `cellphone`, `phone`, `homescreen` nie sú v module hry (F-0002) ani čitateľne v týchto troch archívoch. Mobil teda nie je napísaný v kóde exe: riadia ho skripty a dáta z archívov, ktoré hra číta zašifrované alebo zbalené.

Dôsledok pre mód: ikonu do herného mobilu sa nedá pridať úpravou exe ani jednoduchým hookom na známu funkciu. Buď treba vedieť čítať a meniť archívy (formát RPF9, skripty, dáta rozhrania), alebo nájsť zoznam appiek až v pamäti bežiacej hry, kde je rozbalený.

- Zdroj: výpis priečinka hry; hľadanie textov v súbore modulu a v troch archívoch (12. 12. 2026). Súbory sa len čítali.
- Stav: overené na súboroch. Ako mobil vyzerá v pamäti, je **neznáme** – zistí sonda (`findstr RydeMe`), keď hra beží.

## F-0015 Prvé spustenie v hre: módy sa načítali, sonda číta pamäť

12. 12. 2026 o 20:50 VODKA 0.6.3 načítala z `mods\` vedľa `vodka.exe` všetky tri DLL (HelloVodka, VodkaShop, VodkaProbe). Čo ukázali:

- Modul hry sa našiel ako `larp-image-b99f876b74d4a77f.dll`, v pamäti má 176,4 MB a desať sekcií s tými istými RVA ako v súbore (F-0004). Základná adresa bola `0x7FFC00ED0000`, teda iná než preferovaná; pevné adresy treba vždy počítať od začiatku modulu.
- Hľadanie vzoru v kóde hry trvá 15 ms (22 630 začiatkov funkcií tvaru `56 57 53 48 83 EC 20`).
- Okno hry má triedu `sgaWindowClass` a rozmer 1920×1080. Okno mobilu módu vzniklo a je skryté, kým ho hráč neotvorí.
- Na `t+0x7c5ee1` je v pamäti `E8 1A A1 76 FF`, v súbore `E8 1A 3A 3A 00`: vrstva si toto volanie presmerovala na vlastný kód tesne pod modulom hry. Potvrdzuje to F-0009 a F-0013. Kontrola bajtov pre tick typu `callsite` tu teda nesadne.
- Na `t+0xb69900` sú bajty rovnaké ako v súbore (`56 57 53 48 83 EC 20 48`). Kandidát na tick typu `entry` je nedotknutý.
- `local_player` (`t+0xab56e38`) je v menu pred načítaním savu nulový; príznaky pauzy sú nulové.
- Sonda prejde 12,2 GB čitateľnej pamäte za 11 sekúnd.
- Texty hry sú v pamäti čitateľné, oddelené nulou: správy, mená kontaktov, články, názvy štatistík. Meno `RydeMe` sa v nich nachádza na približne päťdesiatich miestach (napríklad štatistika `RydeMe Trips Paid For`). Sú to texty, nie zoznam appiek mobilu; ten sa zatiaľ nenašiel.

- Zdroj: logy módov v `mods\<mód>\`, príkazy sonde `info`, `wnd`, `rb`, `r`, `findstr RydeMe`.
- Stav: F-0001, F-0002 a F-0004 sú v bežiacej hre **OVERENÉ** (13. 12. 2026): v behoch 1 až 6 VODKA načítala všetky tri DLL a `HelloVodka.log` zakaždým píše ten istý build, rovnakú veľkosť modulu a desať sekcií. Základná adresa bola v behoch 1 až 8 `0x7FFC00ED0000`; po reštarte počítača, v behu 9, `0x7FF87F180000`. Medzi reštartmi počítača sa teda mení a nič sa o ňu nesmie opierať.

## F-0016 Herný mobil je postavený na dátovom UI hry a jeho mená sú v pamäti čitateľné

12. 12. 2026, hra vo svete (save načítaný), čítané sondou z bežiacej hry.

- Rozhranie hry je vlastný systém RAGE s menami `rage__fwui…` (`rage__fwuiObjectBase`, `rage__fwuiStretchParams`, `UIImage`, `SpecializedLayoutParams`, `CONTENT_MODE_AUTO`, `HALIGN_CENTER`). Obrazovky sú opísané dátami; hodnoty sa do nich viažu cestami (`PATH_LOCAL`, `PATH_ABSOLUTE`) na polia „modelu“ obrazovky.
- Domovská obrazovka mobilu je `UiHomeScreenApp`. V pamäti sú mená jej polí: `_enableInputs`, `_tabCount`, `_currentTab`, `_focusedIndex`, `_widgetVisible`, `_enableSelectPrompt`, `_enableBackPrompt`, `_backPromptLabel`, `_appNarrationLabel`. Ovládanie je cez `BehaviorSet.Behaviors.select`, `.back`, `.ChangePage`.
- Appky mobilu majú spoločný základ `UiCellphoneApplicationBase` s poľom `_renderTargetId` (obrazovka mobilu sa kreslí do vlastného cieľa). Ďalšia nájdená appka: `UiSocialMediaPhoneApp`.
- V dátach hry (v časti `.data`, ktorá sa napĺňa až za behu, okolo `t+0x78b3200`) je zoznam mien uložených blokov skriptov: `ScriptCellphoneGallery`, `ScriptNewsApp`, `ScriptSocialMedia`, `ScriptTextMessage`, `ScriptCellphoneComms`, `ScriptCellphoneSim`, `ScriptShops`, `ScriptBankLedger`, `ScriptFence`, `ScriptOutfits`, `ScriptVehicleTracking`, `ScriptPersistentProps`. `ScriptBankLedger` je kandidát na peniaze, `ScriptVehicleTracking` a `ScriptShops` na vlastnené autá a obchody.
- V súbore hry tieto mená nie sú (v exe je z nich len `fwuiObjectBase%p`, `rockstar.fwui.display.TiledImage` a cesta `platform:/data/ui/…`): prichádzajú z dát načítaných za behu. Rozloženie polí v pamäti sa preto dá zistiť len z bežiacej hry alebo zo záznamu (P-12).
- `ScooterBros` ako samostatný text v pamäti nie je (len `@ScooterBros` medzi textami); mená appiek na domovskej obrazovke teda nie sú obyčajné texty, alebo sa píšu inak.
- V menu pred načítaním savu z tohto v pamäti nebolo nič (F-0015): UI mobilu sa načíta až so svetom.
- `local_player` (`t+0xab56e38`) vo svete ukazuje na `0x100030000`.
- Základná adresa modulu hry bola v troch spusteniach po sebe rovnaká (`0x7FFC00ED0000`). Spoliehať sa na to nedá, mení sa po reštarte Windows.

- Zdroj: `tools\probe.ps1 "findstr HomeScreen" "findstr PhoneApp" "findstr Cellphone"` a `rb` okolia nálezov.
- Stav: PREDPOKLAD (jedno pozorovanie; čo jednotlivé polia znamenajú, je odhad podľa mien). Overí sa zo záznamu podľa P-12.
- Dôsledok: krok 9 má o čo sa oprieť. Stav mobilu (otvorený, strana, vybraná appka) sa bude dať čítať; či sa dá do zoznamu appiek pridať vlastná, ukáže až záznam.

## F-0017 Záznam pamäte: kláves v hre, rozbor bez hry

Sonda vie od 12. 12. 2026 uložiť stav pamäte hry na disk a tie isté príkazy potom púšťať nad uloženým stavom (P-12).

- Jedna snímka je zapisovateľná pamäť procesu a celý modul hry. Rovnaký obsah stránky sa ukladá raz, nuly vôbec, a čo sa medzi snímkami nezmenilo, sa nezapisuje znova.
- Merané na náhradnom procese so 7,8 GB pamäte na disku D: prvá snímka 25 s a 6,2 GB na disku, druhá (zmenených 5 % stránok) 2,7 s a 0,3 GB.
- Pásik s pokynmi je nad oknom hry viditeľný a obrázok okna hry sa uloží správne (overené 12. 12. 2026 nad bežiacou hrou, zatiaľ z procesu mimo hry).
- Prvý pokus v hre (12. 12. 2026 o 21:41) hru pokazil: pásik bol viditeľný už pri štarte a vrstva doň nasmerovala obraz hry (F-0018). Záznam sa nedokončil a zmazal sa. Od opravy sa pásik ukáže až po tom, čo hra dostane svoje okno, a pri fotení ostáva na obrazovke, takže na obrázku je vidno aj číslo kroku.
- V hre záznam prebehol 12. 12. 2026 o 23:34 až 23:39 (beh 1): 11 snímok podľa krokov `session-mobil.txt`, pamäť hry pri snímke 13,7 až 15,8 GB, na disku spolu 21,4 GB v 34 súboroch. Kroky za hráča stláčal `tools\game.ps1` (F-0022). So zapnutým záznamom trvá načítanie sveta niekoľko minút, bez neho pol minúty.
- Rozbor záznamu dal F-0019. Poslúžil aj druhýkrát: nové pravidlo na rozpoznanie objektu mobilu sa na ňom dalo overiť bez spustenia hry (snímky 1, 2, 3, 9 a 11).

- Zdroj: `tools\test.ps1` (časť „The probe“), skúška na náhradnom procese; záznam `mods\VodkaProbe\rec\20261212-2334…`.
- Stav: nástroj OVERENÝ testami a jedným záznamom v hre.

## F-0018 Vrstva kreslí hru do prvého viditeľného okna procesu

Keď hra prvýkrát ukáže obraz, vrstva si vyberie okno, do ktorého ho bude kresliť: prvé viditeľné okno najvyššej úrovne vo vlastnom procese, v poradí od najvrchnejšieho. Do toho okna spraví swap chain a tomu oknu pošle správu, aby sa roztiahlo na celú obrazovku bez rámu. Nepozerá sa, čie okno to je.

Okno módu, ktoré je v tej chvíli viditeľné a je „vždy navrchu“, je teda prvé na rade. Dostane obraz hry a správu o celej obrazovke (ktorú nepozná a zahodí). Skutočné okno hry ostane biele, s rámom a menšie než obrazovka.

Presne to sa stalo 12. 12. 2026 o 21:41: sonda ukázala pásik s pokynmi hneď, ako vzniklo okno hry, teda ešte pred prvým obrazom (ten prišiel deväť sekúnd po spustení procesu). Hra sa nespustila tak, ako má; jej okno ostalo biele.

- Vrstva vyberá okno len raz. Znova až vtedy, keď jej vybrané okno zanikne. Okno módu otvorené neskôr preto neprekáža: mobil módu (`F4`) hráč 12. 12. 2026 v hre otváral viackrát a hra bežala ďalej.
- Pravidlo v SDK: žiadne okno módu sa neukáže, kým `vmod::game_window_settled` nepovie áno. To nastane, keď okno hry nemá rám a kryje svoj monitor (vrstva ho tak prepne hneď po vytvorení swap chainu), alebo keď proces beží 90 sekúnd (pre hru nastavenú do okna s rámom). Platí pre `PhoneOverlay` aj pre pásik sondy; `F4` počas štartu hry mobil neotvorí.
- Test `tools\test.ps1` (časť „The probe“) napodobňuje výber vrstvy: ukáže náhradné okno hry a kontroluje, že prvé viditeľné okno procesu je ono a žiadne okno módu vidno nie je. S vypnutým čakaním (`VMOD_SETTLE_MS=0`) test zlyhá, teda chybu zachytí.

- Zdroj: zdroj larp `crates/larp-gpu/src/host.rs` (`title_window`, vytvorenie swap chainu, `switch_borderless`); obrázok okna hry z toho behu (biely, vnútro 1818×993 namiesto 1920×1080 z F-0015); log launchera (`display mode: borderless fullscreen queued`, hoci okno ostalo s rámom).
- Stav: **OVERENÉ** (13. 12. 2026). Mechanizmus je zo zdroja larp a z pozorovania 12. 12. o 21:41. Oprava sa potvrdila v behoch 1 až 6: okno hry malo zakaždým vnútro 1920×1080 bez rámu a pri štarte nebolo vidno žiadne okno módu; v behu 1 bol pritom zapnutý pásik sondy. Testy prechádzajú na oboch kompilátoroch.

## F-0019 Herný mobil v pamäti: domovská obrazovka, jej stav a zoznam appiek

Z rozboru záznamu (beh 1) a z čítania bežiacej hry (behy 2, 3, 5). Všetko sa iba čítalo.

**Ako mobil vyzerá.** Herný mobil je trojrozmerný predmet v ruke postavy: je naklonený, stále sa mierne kýve (dve snímky obrazovky po dvoch sekundách sa v mieste mobilu líšia priemerne o 25 až 55 úrovní jasu na bod) a svieti naň scéna. Riadky s klávesmi vpravo dole (`REMINDERS`, `SELECT`, `EXIT`) sú naopak ploché a stoja na mieste (F-0021).

**Domovská obrazovka (objekt P).** Mriežka appiek je objekt na halde hry (adresy `0x1_0000_0000` až `0x2_0000_0000`). Prvých 8 bajtov ukazuje na tabuľku triedy `t+0x631b7f0`; alokácia má 0x1D0 bajtov. Na halde hry je práve jeden objekt tejto triedy (behy 1, 3, 5, 6).

| Posun v P | Typ | Čo tam je |
|---|---|---|
| `+0x70` | ukazovateľ | nadradený prvok |
| `+0x78` | ukazovateľ | záznam R (nižšie) |
| `+0x134` | u32 | meno prvku (hash) `0x7D42FA3B` |
| `+0x13C` | u32 | typ prvku (hash) `0x067FA8F3` |
| `+0x168` | u32 | kapacita zoznamu detí (19) |
| `+0x16C` | u32 | počet detí (14) |
| `+0x170` | ukazovateľ | pole ukazovateľov na deti |

Pred každým objektom na halde hry je 16 bajtov hlavičky: u32 dolná polovica vlastnej adresy, u32 veľkosť alokácie, u32 veľkosť predošlého bloku, štyri bajty príznakov (`00 00 01 04`). Podľa nej sa dá overiť, že adresa je začiatok objektu.

**Zoznam appiek.** Deti mriežky sú dlaždice appiek: objekty triedy `t+0x6310470`, na `+0x70` majú ukazovateľ späť na P a na `+0x134` meno, ktoré je id appky. Poradie v poli je poradie na obrazovke (štyri stĺpce):

| # | Appka | Id | # | Appka | Id |
|---|---|---|---|---|---|
| 0 | WhatUp | `0x3A54493C` | 7 | Gallery | `0x4A78E999` |
| 1 | Scooter Bros | `0x4AF7EA83` | 8 | Snapmatic | `0xA841A529` |
| 2 | RydeMe | `0x14C3FE18` | 9 | News | `0x960000A6` |
| 3 | Contacts | `0xDF9C93CA` | 10 | Weather | `0x2FCC9374` |
| 4 | Camera | `0x3B184AD8` | 11 | Vice City Real Estate | `0x415F3699` |
| 5 | BuckMe | `0xE0F99698` | 12 | WAiNK | `0x1321DA1F` |
| 6 | Fitness | `0x1C8D0DC2` | 13 | Settings | `0xE6F081BD` |

**Stav výberu (objekt Q).** Čo je na domovskej obrazovke zvolené, drží druhý objekt: trieda `t+0x61b9f10`, alokácia 0x1C0 bajtov. Je to všeobecná trieda „stav výberu“; v hre je jej 22 až 26 objektov naraz a nič v nich samých nepovie, ktorý patrí mobilu.

| Posun v Q | Typ | Čo tam je |
|---|---|---|
| `+0x30` | ukazovateľ | záznam R, kým je mobil hore; inak 0 |
| `+0x70` | ukazovateľ | stav výberu nadradeného prvku |
| `+0x78`, `+0x80` | ukazovateľ, u64 | cesta k zvolenému prvku a jej dĺžka: 10 mien (hashov), deviate je meno mriežky, desiate id appky; 0, keď je mobil preč |
| `+0x148` | u32 | 10, keď je mobil hore (aj vnútri appky); 0, keď je preč |
| `+0x150` | i32 | poradie zvolenej appky od 0; −1, keď je mobil preč |
| `+0x168` | u32 | id zvolenej appky; 0, kým sa výber po otvorení prvý raz nepohne |
| `+0x1A8` | u32 | počet appiek (14); 0, keď je mobil preč |
| `+0x1B1` | u8 | 1, keď klávesy patria domovskej obrazovke; 0 vnútri appky a keď je mobil preč |

**Ako sa od P dostať ku Q.** Ukazovateľmi samotnej hry:

1. `P+0x78` ukazuje na záznam R.
2. `R+0x00` ukazuje na miesto, v ktorom je adresa Q.
3. Kým je mobil hore, `R+0x10` ukazuje späť na P a `Q+0x30` späť na R. Keď hráč mobil odloží, obe sa vynulujú; prvé dva ukazovatele ostávajú.

Záznam R má za sebou (`R+0x20`) čitateľné meno `UiHomeScreenApp._showAppName`; o 0x40 bajtov ďalej je rovnaký záznam s menom `UiHomeScreenApp._tabCount`. Sú to teda záznamy, ktorými hra viaže polia obrazovky `UiHomeScreenApp` (F-0016) na prvky rozhrania.

„Mobil je hore na domovskej obrazovke“ teda znamená: oba spätné ukazovatele sedia, `Q+0x148` je 10 a `Q+0x1B1` je 1. Takto to číta mód (`sdk/src/gamephone.cpp`, časť `game_phone` v build súbore).

**Čo neplatí** (podrobnosti v S-008 a S-009): k objektom nevedie rovnaká cesta z vlastných dát hry v dvoch behoch; Q neleží vždy hneď za P; hodnota `0xF45B030D` na `Q+0x198` je vo všetkých objektoch triedy rovnaká.

**Kedy objekty vznikajú.** P aj Q existujú už počas načítavania sveta, pred prvým otvorením mobilu (snímka 1 záznamu; v behoch 4 a 6 mód našiel P ešte pri načítavacej obrazovke). Adresy sa medzi behmi líšia (P: `0x130DCF410`, `0x130D5CE60`, `0x1121D67A0`, `0x117218090`, `0x130F8FD10`, `0x131531D40`), počas behu ostávajú.

**Pohyb výberu na okrajoch** (beh 2): na ľavom a hornom okraji a na poslednej appke výber stojí; z appky 10 ide „dole“ na 13, z 13 „hore“ na 9. Posledný rad má appky 12 a 13 a dve voľné miesta.

**Cena hľadania.** Nájsť P znamená prejsť haldu hry (1 až 2 GB zapisovateľnej pamäte): 300 až 420 ms na vlastnom vlákne módu, raz za beh. Čítanie stavu je potom tucet malých čítaní na snímku.

- Zdroj: záznam z behu 1 (`tools\snap.ps1 "flag 1,3,11 2,4,10 u32"`, `"seq 4,5,6,7 u32"`, `findb` s adresou tabuľky triedy, `rb`, `chain`); naživo `tools\probe.ps1` v behoch 2, 3 a 5 (`findb`, `rb`, `r`, `scan u64 <adresa Q>`).
- Stav: tabuľky tried, polia Q, id appiek a cesta P → R → miesto → Q so spätnými ukazovateľmi sú **OVERENÉ** (13. 12. 2026): záznam z behu 1 (snímky pred prvým otvorením, s otvoreným mobilom, so zavretým a vnútri appky), naživo v behu 5 a mód sa podľa nich správne riadil v behu 6. Zoznam detí mriežky (`+0x168` až `+0x170`) a pohyby na okrajoch sú z jedného behu, teda PREDPOKLAD.
- Dôsledok pre krok 9: zoznam appiek je nájdený a má päť voľných miest. Pridať doň vlastnú dlaždicu by však znamenalo vyrobiť v pamäti hry prvok jej rozhrania (trieda `t+0x6310470`) a zapísať ho do zoznamu, teda zápis do živých štruktúr hry, ktorých stavbu nepoznáme. Je to rozhodnutie pre vedúceho ([dalsie-kroky.md](dalsie-kroky.md), krok 9).

## F-0020 Klávesy: vrstva ich číta zo stavu klávesnice, hák ich vie hre zadržať

Vrstva nečíta klávesy zo správ okna. Pýta sa na stav klávesov (`GetAsyncKeyState`) vždy, keď okno v popredí patrí procesu hry; porovnáva čísla procesov, takže okno módu v popredí ju nezastaví.

Kláves, ktorý zhltne nízkoúrovňový hák klávesnice (`WH_KEYBOARD_LL`), sa do toho stavu nedostane a hra ho neuvidí.

- Skúška v behu 2 (herný mobil hore, výber na appke 0): šípka doprava dvakrát so zadržaním, výber ostal na 0 (hák videl 4 udalosti, zhltol 4); šípka doprava prepustená, výber 1; hák zrušený, výber 2.
- V behoch 4 a 6 s módom: kým je mobil módu hore, šípka hore neotvorí herný mobil a Esc neotvorí menu pauzy. V behu 4 hra počas prezerania obchodov prešla na pokojovú kameru, akoby hráč nič nestláčal.
- Stlačenie, ktoré mód posiela hre sám (`SendInput`), cez hák prejde a hra ho vidí: Ctrl odloží herný mobil, šípka hore ho vytiahne. Mód si tieto vlastné stlačenia nesmie čítať ako hráčove: v behu 4 si vlastné Ctrl prečítal ako „späť“ a obchody sa zavreli v tej istej chvíli, ako sa otvorili.
- V behu 5 jedno stlačenie šípky hore na 70 ms herný mobil neotvorilo, ďalšie áno. Príčina nie je istá (krátke stlačenie, alebo hra chvíľu po odložení mobilu kláves neberie). Mód aj `tools\game.ps1` odvtedy držia kláves 120 ms; v behu 6 sa žiadne stlačenie nestratilo.
- Spoločná stránka vrstvy pre menu módov (`LARP_TRAINER`, F-0010) nesie len tlačidlá ovládača a vo VODKA nie je; klávesnicu inak než hákom zadržať nevieme.

- Zdroj: zdroj larp `crates/larp-hle/src/modules/gameinput.rs` (`focused`); skúšobný skript s hákom v behu 2; mód v behoch 4 a 6 (stav objektu Q čítaný sondou pred stlačením a po ňom, snímky obrazovky).
- Stav: **OVERENÉ** (13. 12. 2026), tri behy.
- Pre kontrolu QA: mód si hák klávesnice nastavuje len na čas, keď je herný mobil na domovskej obrazovke (zadrží jediný kláves, ktorý otvára obchody) alebo keď je hore mobil módu (zadrží klávesy hry okrem Alt, klávesu Windows, F1 až F24, prepínačov a multimediálnych klávesov). Udalosti nikam neposiela ani nezapisuje. Kód je v `sdk/src/ui.cpp` (`KeyHold`).

## F-0021 Riadky s klávesmi vpravo dole: rozmery pri 1920×1080

Hra píše nápovedu ku klávesom do pravého dolného rohu ako ploché riadky: text veľkými písmenami zarovnaný doprava a za ním biela zaoblená ploška s menom klávesu.

| Čo | Hodnota |
|---|---|
| výška riadku s textom | 28 bodov; riadky sú na y 919–946, 971–998, 1023–1050 |
| rozstup riadkov | 52 bodov |
| ploška klávesu | 27×28 bodov, x 1853–1879 (40 bodov od pravého okraja, spodný riadok 30 bodov od dolného) |
| pravý okraj textu | x 1839; medzera medzi textom a ploškou 13 až 14 bodov |
| výška veľkých písmen | 18 bodov, v strede výšky plošky |
| šírky textov | `REMINDERS` 108, `SELECT` 67, `EXIT` 39 bodov |

Na domovskej obrazovke mobilu sú tri riadky (`REMINDERS` B, `SELECT` Space, `EXIT` Ctrl), vnútri appky dva (`SELECT`, `BACK`), niekde aj tretí (`IMAGE 1/3`).

Z písiem, ktoré sú súčasťou Windows, sa hernému najviac podobá `Bahnschrift SemiCondensed`, tučné, 27 bodov, zúžené na 90 %. Riadok módu „OBCHODY“ nakreslený týmto písmom nad herné riadky s nimi drží stĺpec aj rozstup (snímky z behov 4 a 6). Písmo hry sa nepoužíva.

- Zdroj: výrez snímky okna hry z behu 2 (`tools\game.ps1 shot`), meranie po bodoch; porovnanie s obrázkom, ktorý kreslí `PromptOverlay::render_to_file`.
- Stav: pri 1920×1080 **OVERENÉ** na snímkach z troch behov. Pri inom rozlíšení mód rozmery násobí pomerom výšky okna k 1080; že to tak robí aj hra, je PREDPOKLAD.

## F-0022 Hra sa dá spustiť, ovládať a zavrieť bez človeka

`tools\game.ps1` spustí hru tlačidlom Play v launcheri, stláča klávesy, fotí okno hry a hru zavrie (postup P-13). Čo sa pri tom zistilo:

- Tlačidlo Play má v launcheri pre nástroje prístupnosti meno `topbar-launch`. Launcher popri ňom ponúka aktualizáciu (`Update v0.7.0`, `Update & Restart`, `Later`); skript tieto tlačidlá nehľadá ani nestláča.
- Zatvorenie: okno hry treba zavrieť tak ako krížikom (`WM_SYSCOMMAND` s `SC_CLOSE`). Vrstva potom napíše `title: suspending (window closed)`, o sekundu `title: ending (did not finish suspending in time)` a launcher `Play finished`; hra skončí čisto (behy 2 až 6). Holé `WM_CLOSE` okno len zruší: v behu 1 hra pri tom spadla v knižnici generovania snímok (`crashes.log`, 12. 12. o 23:47). Druhý záznam v `crashes.log` je z behu 8 (13. 12. o 01:20) a nesúvisí so zatváraním: spôsobil ho pokus so zápisom do pamäte (S-011).
- Že je svet nakreslený, sa dá vyčítať z logu launchera: vrstva doň každých päť sekúnd píše počet kreslení na snímku. Načítavacie obrázky majú 8, svet tisíce (4 300 až 4 800 na mieste, kde save začína). Hodnota `local_player` (F-0005) na to nestačí: nenulová je už desať sekúnd po výbere postavy, keď ešte vidno načítavací obrázok.
- Od výberu postavy (Space) po svet prejde asi 30 až 50 sekúnd; so zapnutým záznamom sondy niekoľko minút.
- Hra si v každom behu sama zapíše autosave (do minúty po načítaní sveta a potom priebežne). Skript preto pred každým štartom skopíruje priečinok `saves` vedľa ako `saves-backup-auto-<čas>`.
- Po kroku vpred klávesom W otvorí šípka hore herný mobil; Ctrl ho odloží.

- Zdroj: šesť behov 12. a 13. 12. 2026; `%APPDATA%\app.skuza.vodka\logs\launcher.log`.
- Stav: **OVERENÉ** (šesť štartov, päť čistých zatvorení).

## F-0023 Hra má vlastnú realitnú appku a bankovú appku

Videné v behu 2 na snímkach herného mobilu:

- Appka **Vice City Real Estate** je kupovanie nehnuteľností priamo v hre: „7 Properties Available“, prvá položka „Mitchel Auto Center“, $5,000, „1 Parking Spot“, Port Gellhorn.
- Appka **BuckMe** je banka: „Checking Account $28,710“, „Family Savings $1,200“. Kým je niektorá z týchto appiek otvorená, hra ukazuje hore na obrazovke $28,710. (Opravené v F-0034: to číslo je stav banky, nie hotovosť; hotovosť je vrecko a ukazuje sa pod ním.)
- Hľadanie hodnoty 28 710 ako i32 našlo 1 447 miest v zapisovateľnej pamäti. Zúžiť ich treba zmenou sumy (postup P-04); to sa ešte nerobilo.

- Zdroj: `tools\game.ps1 shot` s otvorenými appkami; `tools\probe.ps1 "scan i32 28710"`.
- Stav: PREDPOKLAD (jedno pozorovanie).
- Dôsledok: hra nehnuteľnosti predáva sama. Appka „Reality“ v móde by mala buď predávať to, čo hra nepredáva, alebo sa oprieť o herný mechanizmus kúpy (krok 8). Bežný účet v BuckMe je prvý kandidát na `player.cash` (krok 6).

## F-0024 Mriežka appiek naživo: čo sa stane po zápise do jej zoznamu

Beh 8, sonda so zapnutým zápisom (`tools\install.ps1 -Probe -Lab`, rozhodnutie D-014). Značenie P, Q, R je z F-0019. Zápisy do mriežky a dlaždíc sa vrátili späť a hra po nich bežala ďalej. Beh 8 napokon skončil pádom hry po inom pokuse, prepise textu menovky (S-011).

**Zoznam dlaždíc rastie za behu.** Hneď po načítaní sveta nemá P žiadne deti (beh 9: počet 0, miesto 0, pole nie je). V behu 8, po prvých krokoch postavy a pred prvým otvorením mobilu, malo P 11 detí a miesto pre 13. Pri prvom otvorení hra zoznam sama zväčší na 14 detí s miestom pre 19 a pole ukazovateľov presunie na novú adresu. Hra teda dlaždice pridáva sama a za behu; v poli je päť voľných miest.

**Poradie v poli riadi rozloženie hneď.** Po prehodení dvoch ukazovateľov v poli detí (WAiNK a Settings) si ikony na otvorenom mobile vymenili miesta bez ďalšieho zásahu.

**Navigácia počíta s dvoma počtami.** Po zvýšení počtu detí v P (`+0x16C`) na 15 a zapísaní ukazovateľa do pätnásteho miesta sa nezmenilo nič. Až po zvýšení počtu v Q (`+0x1A8`) na 15 sa výber šípkou doprava dostal z indexu 13 na index 14 a `Q+0x168` ukázalo meno dlaždice, ktorá tam bola zapísaná. Q si teda drží vlastný počet a hra ho sama neprepočíta.

**Tá istá dlaždica dvakrát v poli sa nenakreslí dvakrát.** V pätnástom mieste bol ukazovateľ na dlaždicu WhatUp, ktorá je aj na mieste 0. Na obrazovke ostala jedna, na mieste 0. Pätnásta ikona potrebuje vlastný objekt dlaždice.

**Stavba dlaždice** (rovnaká pri WhatUp aj Settings):

| Objekt | Trieda | Veľkosť | Meno (`+0x134`) | Čo to je |
|---|---|---|---|---|
| dlaždica | `t+0x6310470` | 0x1C0 alebo 0x1D0 | identifikátor appky | obal 144×144 |
| dieťa 0 | `t+0x61a7660` | 0x180 | `0xBE892083` | 144×144, asi krúžok výberu |
| dieťa 1 | `t+0x6310470` | 0x1C0 alebo 0x1D0 | `0x36D4C0D8` | obal obrázkov, dve deti |
| dieťa 1.0 | `t+0x619dba0` | 0x1C0 alebo 0x1D0 | `0x6B24CC14` | obrázok 144×144, asi podklad |
| dieťa 1.1 | `t+0x619dba0` | 0x1C0 alebo 0x1D0 | `0xA25CF159` | obrázok 128×128, ikona |
| dieťa 2 | `t+0x61a7660` | 0x180 | `0x785687E0` | 32×32 pri WhatUp, 0×0 pri Settings: červená bodka upozornenia |

Veľkosť toho istého druhu objektu sa medzi dlaždicami líši o 0x10 (S-009: na veľkosť z hlavičky sa pri hľadaní dá spoľahnúť len pri P a Q).

**Obrázok ikony sa nedá vymeniť prepisom objektu obrázka.** Objekty ikon dvoch dlaždíc sa líšia v poliach `+0x84` (u32), `+0x90`, `+0xD0`, `+0xE8`, `+0xF0` (ukazovatele), `+0x120` (poloha), `+0x130` (u32) a v 64-bitovej hodnote na `+0x178`, ktorá sa opakuje na `+0x198`. Prepis oboch 64-bitových hodnôt hodnotami z inej ikony obrázok nezmenil. Výmena ukazovateľov `+0xD0` medzi dvoma ikonami ho nezmenila tiež. Polia `+0xE8` a `+0xF0` ukazujú na krátke záznamy tvaru „funkcia, tabuľka, objekt“, teda na odbery zmien. Odkiaľ kreslenie berie obrázok, ostáva otvorené.

- Zdroj: `tools\probe.ps1` s príkazmi `w`, `wb`, `r`, `rb` v behu 8; snímky okna po každom zápise.
- Stav: PREDPOKLAD (jeden beh). Opakovať po reštarte hry.
- Dôsledok: miesto v mriežke aj výber pätnástej položky sa dajú dosiahnuť zápisom troch hodnôt. Chýba vlastný objekt dlaždice s vlastným obrázkom a textom; ten treba buď dať vyrobiť hre z jej zoznamu appiek, alebo poskladať z kópií (krok 9).

## F-0025 Skriptové príkazy hry (natives): ako vyzerajú, kde sú a ako sa volajú

Z rešerše 13. 12. 2026: zdroj larp, súbor modulu hry na disku a verejné projekty pre tento build. V hre sa z toho nespustilo nič. Celá správa s odkazmi je v [docs/research/natives-and-spawning.md](../research/natives-and-spawning.md) (po anglicky).

**Hra je verzia pre Xbox Series (x86-64) pripravená ako DLL.** Funkcie hry sa volajú priamo, konvenciou Microsoft x64, na bežných vláknach Windows. Tomu zodpovedá aj to, čo vidno pri rozbore kódu (`tools\disasm.ps1`).

**Tabuľka mien príkazov v hre nie je.** Skript volá príkaz podľa posunu kódu. Každý príkaz je funkcia `void handler(NativeContext*)`, kde `NativeContext` je `{ uint64_t* args; uint64_t* ret; int32_t argc; int32_t retc; }` (24 bajtov). Obsluha sa dá spoznať podľa tvaru: na začiatku má `83 79 10 00` (`cmp dword [rcx+10h], 0`), za tým skok `js` do bloku, ktorý nahrá jej vlastný 64-bitový identifikátor (`mov r64, imm64`). Prechod tabuľkou `.pdata` nájde 6 820 takých funkcií, každú s iným identifikátorom. Identifikátory a mená sú vo verejných databázach (nižšie).

| Príkaz (verejné meno) | Identifikátor | RVA obsluhy |
|---|---|---|
| `PLAYER_PED_ID` | `0x6471F11FF69D8A77` | `0x4504480` |
| `GET_FRAME_COUNT` | `0x030EFF3E882056A7` | `0x3e85700` |
| `GET_ID_OF_THIS_THREAD` | `0x9410969FAAADA3CB` | `0x4468ff0` |
| `GET_ENTITY_COORDS` | `0x6C660BB25792A0F9` | `0x3c09d00` |
| `GET_ENTITY_HEADING` | `0x91D0AAF83DCF226A` | `0x3c09ed0` |
| `VI_CREATE_OBJECT_ASYNC` | `0xB5D931480F975EE7` | `0x4c129c0` |
| `VI_CREATE_VEHICLE_ASYNC` | `0xE964952958DEF7B3` | `0x4a80260` |
| `VI_CREATE_PED_ASYNC` | `0x84FAC91ED5FE7B56` | `0x4bc8cf0` |
| `VI_GIVE_ITEM_TO_PED_ASYNC` | `0xF6B90B9A3B4F8493` | `0x4a87f20` |
| `DELETE_ENTITY` | `0x42E65B68B32C7387` | `0x3c06ff0` |
| `SET_ENTITY_AS_MISSION_ENTITY` | `0xF7D1A79123E63D77` | `0x3c12f00` |
| počet položky v inventári | `0x0368842118780FA2` | `0x3e8a820` |
| inventár postavy | `0x5C09919CEC2DCB5D` | `0x3e8a2d0` |

**Hodnoty.** Bunka má 8 bajtov. Entita je 16-bajtový odkaz (dve bunky), vektor dve bunky (x a y v prvej, z v druhej), uhly v radiánoch. Kľúč modelu je 64-bitový: prvá polovica MurmurHash3 x64_128 (seed 0) z mena malými písmenami. Mená vecí a zbraní sa hashujú po starom (joaat).

**Vytvorenie predmetu alebo auta je asynchrónne.** Príkaz vráti úlohu skriptového behu; tú treba podržať (`t+0x381a110`), raz za snímku čítať jej stav (bajt na `+0x12`, 5 znamená hotovo), prečítať odkaz na entitu (`+0x28`) a až potom pustiť (`t+0x205d410`). Model sa vopred nenačítava. Predmet berie 11 buniek, auto 14; posledná bunka je značka typu, ktorá patrí práve bežiacemu skriptu. Chybná značka môže poškodiť haldu skriptov.

**Príkazy treba volať zvnútra bežiaceho herného skriptu.** Verejné projekty si na to berú začiatok obsluhy `PLAYER_PED_ID` (`t+0x4504480`, prvých 7 bajtov `56 57 53 48 83 EC 30`), púšťajú svoj kód raz za číslo snímky a len na jednom skriptovom vlákne. Ukazovateľ na bežiaci skript je v bloku TLS hry na `+0x1478`; vrstva si TLS hry prepisuje, takže index bloku treba zistiť za behu.

**Druhé miesto raz za snímku** pozná larp: `ingame_tick` na `t+0x812620`, na hlavnom vlákne hry. Vrstva si ho sama presmerúva, takže mód sa môže zavesiť až na volanie vnútri (`t+0x812628`, `E8 F3 E2 C3 FF`). Nie je v skripte: hodí sa na stav a rozhranie, nie na vytváranie entít.

**Kandidáti na tick z F-0005 sú zlí.** `0x7c5ee1` a `0xb69900` sú podľa poznámok v larp kód kamery na jej vlastnom vlákne.

**Peniaze** sú položka inventára `currency_cash` (`0x7C407083`) v zásobníkoch „vrecko“ a „banka“. Prečítať sa dajú dvoma príkazmi z tabuľky. Príkaz na odobratie peňazí verejne známy nie je.

**Verejné projekty pre tento build** (čítané, nespustené): ViceHook (MIT; `github.com/0x000NULL/vicehook`), ScriptHook VI (GPL-3.0-or-later, databáza príkazov CC BY 4.0; `github.com/modpapi/scripthook-vi`), OpenRAGE (dáta CC0; `github.com/openRAGE-org/gta6-natives`). Ich tvrdenia sedeli so súborom hry vo všetkom, čo sa kontrolovalo.

- Zdroj: larp `crates/larp-game/src/hooks.rs`, `crates/larp-loader/src/tls.rs`, `crates/larp-hle/src/vehicle.rs`; prechod súborom modulu hry (adresy a bajty v tabuľke sedia); verejné projekty vyššie.
- Stav: adresy a tvar obslúh sú overené na súbore. Tri kontroly sondou z časti 8 správy prešli v behu 9 (13. 12. 2026): bajty všetkých obslúh v pamäti sedia so súborom; `t+0x812620` má presmerovaný vrstva (`E9`), volanie na `t+0x812628` je nedotknuté; miesto čítania TLS je prepísané na volanie pomocnej funkcie a tá dáva index bloku 17; ukazovateľ na hráča, bajt typu 3 a handle sedia so zásobníkom postáv. Opakovať po reštarte hry. Všetko o volaní príkazov je **PREDPOKLAD**, kým neprebehnú prvé volania.
- Dôsledok: kroky 5 až 8 majú konkrétnu cestu. `sdk/src/call.cpp` má iný tvar kontextu a postup `vehicle.deliver` (načítať model, počkať, vytvoriť) pre túto hru neplatí; oboje treba prerobiť. Použiť cudzí kód alebo cudziu DLL je otázka pre vedúceho (D-011); adresy a tvary štruktúr sú fakty, ktoré si vie mód nájsť sám.
- Doplnené v behu 10: príkaz sa dá zavolať priamo, vlastným `NativeContext`, zvnútra obsluhy iného príkazu (F-0028). Skripty bežia na viacerých pracovných vláknach, nie na jednom (F-0027).

## F-0026 Dáta mobilu v pamäti skriptov: halda, zoznamy, register appiek

Beh 10, sonda so zápisom. Adresy objektov sú z tohto behu a v ďalšom budú iné; posuny polí a typy tried platia pre build. Verejný projekt VISE (MIT) opisuje domovský objekt, zoznam mriežky a položku rovnako; jeho posuny sa počítajú od `objekt + 8`, naše od začiatku objektu.

**Halda skriptov presúva objekty.** Halda má 16 MB a začína na adrese uloženej v `[t+0xABCE1E8]` (beh 10: `0x264840000`). Jej prvé 2 MB (`[t+0xABCE178]`, to isté číslo) sú oblasť nových objektov. Položky mriežky vznikli na `0x2649430xx` a zoznam mriežky na `0x264942160`; o pár minút bol ten istý zoznam na `0x264C89950`. Hra teda nové objekty neskôr presúva vyššie a opraví si odkazy, o ktorých vie. Zápis ukazovateľa na nový objekt do staršieho objektu musí označiť „kartu“: bajt v tabuľke `[t+0xABCE1F8]`, jeden na 512 bajtov haldy. Robí to každá funkcia hry, ktorá taký zápis robí (`t+0x7CD470`, `t+0x3DFDBB0`).

**Objekt** je ukazovateľ na triedu (8 bajtov) a za ním polia. **Trieda**: `+0x18` u32 typ (hash mena), `+0x6C` u32 príznaky, `+0x70` u16 veľkosť polí, `+0x90` konštruktor (volá sa, len ak je v `+0x6D` bit `0x40`).

| Štruktúra | Polia |
|---|---|
| zoznam | `+0x08` pole, `+0x10` u32 počet, `+0x14` u32 verzia |
| pole | `+0x08` u32 dĺžka, `+0x0C` u32 miesto, `+0x10` u32 veľkosť prvku, `+0x20` trieda prvku, prvky od `+0x28` |
| slovník | `+0x08` vedierka (pole i32, −1 je prázdne), `+0x10` záznamy, `+0x18` u32 počet, `+0x1C` u32 verzia, `+0x20` i32 voľný záznam |
| záznam slovníka (24 bajtov) | i32 hash (`kľúč & 0x7FFFFFFF`), i32 ďalší v reťazi (−1 koniec), u32 kľúč, 4 bajty nič, ukazovateľ na hodnotu; vedierko je `hash mod dĺžka` |

**Funkcie haldy.** `t+0x7CD470` je „nový objekt“: `void new(object** kam, class*)`; objekt vyrobí alokátor `t+0x5369240(class*, 0)`, ktorý berie haldu z bloku TLS vlákna (`+0x1470`), takže funguje len na vlákne, kde práve beží skript. `t+0x3DFDBB0(pole, index, hodnota)` uloží prvok do poľa.

**Register appiek** má 21 záznamov a hra ho drží dvakrát: v zozname (pole s dĺžkou 32) a v slovníku podľa mena (37 vedierok). Záznam: `+0x08` u32 meno appky, `+0x0C` u32 hash názvu, `+0x10` u32 príznak, `+0x14` u32 skupina, `+0x18` u64 kľúč ikony.

| Meno | Čo to je | Príznak |
|---|---|---|
| `0x0B4A69C4` | domovská obrazovka (stav, nie appka) | 0 |
| `0xDAAF4950` kontakty, `0x25584DB6` fotoaparát, `0xDE4C1007` WhatUp, `0x6EAF6B7D` správy, `0x590C3B27` Snapmatic, `0x1A7E17BC` galéria, `0xC703DB5F` RydeMe, `0x5E18DE2B` počasie, `0x00945AD8` fitness, `0xA4FEB6F7` nastavenia | bežné appky | 1 |
| `0xC55F9698` WAiNK, `0xBB08193C` Scooter Bros, `0x0C727881` BuckMe, `0x67158214` Real Estate | appky odomknuté v tomto save | 0 |
| `0x29DBE068` DacityCoin, `0xD6DF6B4A` Pester, `0x1466D5D1` LogoLoco | herné appky, ktoré tento save ešte neukazuje | 0 |
| `0x8451F94F` | stav „mobil je zavretý“ | 0 |
| `0x87DF7403`, `0x12097872` | neznáme stavy, názov majú spoločný s domovskou obrazovkou | 0 |

**Správca mobilu M** (F-0019): `+0x08` mobil je otvorený, `+0x40` zoznam povolených appiek L1 (čísla mien; 10 appiek s príznakom 1), `+0x48` meno toho, čo je práve otvorené: `0x0B4A69C4` na domovskej obrazovke, meno appky v appke, `0x8451F94F` po zavretí.

**Domovský objekt** (`UiHomeScreenApp`, meno väzby `0x5AF9E133`, typ triedy `0x910D6A0F`) vzniká nanovo pri každom otvorení mobilu, aj so svojimi zoznamami:

| Posun | Pole |
|---|---|
| `+0x0C` | u32 `0x0B4A69C4` |
| `+0x30` | zoznam mriežky |
| `+0x38` | zoznam kariet pripomienok |
| `+0x48` | u32, 1 = ukázať názov vybranej appky |
| `+0x4C`, `+0x50` | u32 hash názvu vybranej appky |
| `+0x58` | u64 kľúč tapety (`0xC58E8A5D46542B25` = `phone_home_background_01`) |
| `+0x70`, `+0x78` | hodnoty, ktoré skripty hlásia každú snímku; význam neznámy |
| `+0xA0`, `+0xA1` | bajty stavu, `+0xA4` u32 = 4 (asi počet stĺpcov) |

**Prvok zoznamu mriežky** je ukazovateľ na bunku (typ `0x3300F2B0`, 0x18 bajtov: `+0x08` ukazovateľ na položku, `+0x10` nula). **Položka** (typ `0x5E564F80`, 0x20 bajtov): `+0x08` u32 meno appky, `+0x0C` u32 hash názvu, `+0x10` u64 kľúč ikony, `+0x18` bodka upozornenia, `+0x19` povolená, `+0x1A` pulzuje.

**Poradie appiek na domovskej obrazovke je napísané v skripte.** Pri každom otvorení si skript zostaví dočasný zoznam mien v tomto poradí: WhatUp, Scooter Bros, RydeMe, kontakty, fotoaparát, BuckMe, fitness, galéria, Snapmatic, správy, počasie, Real Estate, WAiNK, nastavenia, Pester, LogoLoco, DacityCoin; vynechá tie, ktoré nie sú dostupné. Stála tabuľka s týmto poradím v pamäti nie je (hľadanie našlo len dočasný zoznam otvoreného mobilu).

- Zdroj: `tools\probe.ps1` (`findb`, `rb`, `r`) v behu 10; rozbor kódu `tools\disasm.ps1` na `t+0x7CD470`, `t+0x5369240`, `t+0x3DFDBB0`; záznam TileLab (F-0027). Verejný opis: VISE, `docs/ui/phone.md`.
- Stav: PREDPOKLAD (jeden beh). Posuny položky, bunky, zoznamu a domovského objektu sedia s verejným opisom VISE. Opakovať po reštarte hry.
- Dôsledok: s dátami mobilu sa pracuje cez tieto objekty, nie cez strom prvkov rozhrania (F-0019, F-0024). Kód módu si ukazovatele na ne nesmie pamätať; vždy ich číta znova od domovského objektu.

## F-0027 Čo skript mobilu hlási rozhraniu pri otvorení, a ktorými príkazmi

Beh 10, pokusná DLL `mods/lab/tilelab.cpp` nahratá do bežiacej hry. Na začiatok šiestich obslúh príkazov dala háčik, ktorý zapíše argumenty a nechá príkaz prebehnúť.

| Príkaz (meno podľa verejných projektov) | Identifikátor | RVA obsluhy | Argumenty | Vnútorná funkcia |
|---|---|---|---|---|
| zaregistruj koreň väzieb | `0xA6F162820AC173A1` | `0x44CCEE0` | meno, objekt | |
| odregistruj objekt | `0x74EC2C525D399F5C` | `0x44CE460` | objekt | |
| pole sa vyprázdnilo | `0xE8F92156D811AA3F` | `0x44CC860` | adresa poľa so zoznamom | `t+0x5A74BB0` |
| do poľa pribudol prvok | `0xBDA2D65CB47B15BE` | `0x44CC7C0` | adresa poľa so zoznamom | `t+0x44D1310` |
| pole sa zmenilo | `0x635B9DBEC306DF1D` | `0x44CC9A0` | adresa poľa | `t+0x1517F10` |
| vyrob lokalizovaný text | `0x2383CE86E9D52467` | `0x37589B0` | 3 bunky, druhá je hash textu | `t+0x3758AE0` |

Všetky obsluhy začínajú inštrukciami `push` a `sub rsp, N` (5 až 7 bajtov), až potom ide `cmp dword [rcx+10h], 0`. Vnútri si berú zámok rozhrania `t+0xAAD44E0` (`t+0x4B40` zamkne, `t+0x4D9DAB0` odomkne). Záporný počet argumentov je zvláštny režim: obsluha si do prvého argumentu zapíše vlastný identifikátor.

**Poradie pri otvorení mobilu** (jedno vlákno, v jednom ťahu):

1. `zaregistruj(0x5AF9E133, domovský objekt)`;
2. `zmenilo sa` pre polia `+0x48`, `+0xA0`, `+0xA1`;
3. `vyprázdnilo sa(domov+0x30)`: zoznam mriežky;
4. karty pripomienok: pre každú niekoľko `zmenilo sa`, jeden `vyrob text` a `pribudol prvok(domov+0x38)`;
5. `vyrob text(0x8AA9DD09)`, `zmenilo sa` pre `+0x80`, `+0x78`, `+0x70` a tapetu `+0x58`;
6. pre každú appku: `zmenilo sa(položka+0x08)`, `(položka+0x10)`, pri bodke `(položka+0x18)`, `(položka+0x0C)`, potom `zmenilo sa(domov+0x78)`, `(domov+0x70)` a `pribudol prvok(domov+0x30)`. Medzi položkami mriežky nie je žiadne `vyrob text`;
7. hneď za poslednou položkou `vyrob text(0xA7853678)` (VISE uvádza na tomto mieste aj `0xCC808DDD` a `0xB779D600`), potom `zmenilo sa(domov+0xA4)` a ďalšie.

**Skripty bežia na viacerých vláknach.** Tie isté dve polia domovského objektu (`+0x70`, `+0x78`) hlásilo v po sebe idúcich snímkach päť rôznych vlákien. „Skriptové vlákno“ teda nie je jedno; kód, ktorý má bežať ako skript, musí bežať vnútri volania príkazu, na vlákne, na ktorom to volanie prišlo.

**Výber vlastnej dlaždice.** Keď je vybraná dlaždica, ktorej meno skript nepozná, tlačidlo SELECT neurobí nič: obrazovka ostane, `M+0x48` ostane `0x0B4A69C4`, hra beží ďalej.

- Zdroj: záznam TileLab v behu 10 (mimo repozitára, obsahuje adresy z pamäte hry); rozbor obslúh `tools\disasm.ps1`.
- Stav: PREDPOKLAD (jeden beh, dve otvorenia mobilu s rovnakým poradím).
- Dôsledok: okamih „mriežka je hotová“ sa dá spoznať bez čítania stromu rozhrania: prvé `vyrob text` po `vyprázdnilo sa(domov+0x30)` a aspoň jednom `pribudol prvok(domov+0x30)` na tom istom vlákne.

## F-0028 Vlastná dlaždica v mriežke herného mobilu

Beh 10. Prvý raz je v mriežke herného mobilu dlaždica, ktorú tam nedala hra: dá sa na ňu prejsť šípkami, má krúžok výberu a pod mriežkou vlastný názov „Marketplace“. Ikona je zatiaľ požičaná od Scooter Bros. Snímky sú mimo repozitára (obsahujú obraz hry).

**Skryté herné appky sa dajú zobraziť samými dátami.** Meno appky pridané do zoznamu L1 (prvok, počet, verzia) a príznak 1 v jej zázname registra: pri ďalšom otvorení má mriežka o dlaždicu viac. Takto sa ukázali DacityCoin, Pester a LogoLoco (spolu 17 dlaždíc, piaty riadok); DacityCoin sa po výbere normálne otvorila. Samotné pridanie do L1 bez príznaku neurobí nič. Sú to appky príbehu, ktoré hra odomkne sama; mód ich nemá odomykať ani si ich požičiavať.

**Vlastná appka samými dátami nejde.** Vlastný záznam v registri (v zozname aj v slovníku), meno v L1 a príznak 1 dlaždicu nepridali: poradie a výber appiek sú v skripte (F-0026).

**Čo funguje: pridať položku do zoznamu mriežky v okamihu, keď ho skript doplnil** (F-0027, bod 7), z háčika na obsluhe `vyrob text`, teda na vlákne skriptu:

1. prečítať od domovského objektu zoznam, pole, počet a miesto; triedu bunky a položky vziať z prvej položky (typy `0x3300F2B0` a `0x5E564F80` musia sedieť);
2. `new(&pole[počet], trieda bunky)`: bunka vznikne rovno v poli, za počtom, takže ju halda nikdy nestratí;
3. všetko prečítať znova a `new(&bunka+0x08, trieda položky)`;
4. všetko prečítať znova; ak položka v bunke nie je, pole vynulovať a nič nepridať;
5. vyplniť položku (meno, hash názvu, kľúč ikony, bodka 0, povolená 1), zvýšiť počet a verziu zoznamu;
6. zavolať obsluhu `pribudol prvok` (`t+0x44CC7C0`) s vlastným `NativeContext` a adresou `domov+0x30`.

Mriežka mala potom 18 dlaždíc (P `+0x16C` = 18) a nová bola na mieste 17. Urobilo sa to trikrát po sebe (tri otvorenia mobilu), zakaždým rovnako.

**Názov pod mriežkou neberie skript z položky, ale z registra.** Pri prechode na dlaždicu skript nájde záznam appky v registri podľa mena a jeho hash názvu zapíše do `domov+0x4C`. Bez vlastného záznamu v registri ostal pod našou dlaždicou názov predchádzajúcej. Pokusný záznam pre meno `0x5653484F` je v pamäti mimo haldy skriptov (`alloc` sondy), zapísaný ručne do zoznamu aj slovníka registra; hra s ním bežala desiatky minút. Do módu patrí záznam vyrobený funkciou `new` hry.

**Text k hashu názvu.** Rozhranie sa na text pýta funkciou `t+0x37580D0(handle*, u32 hash, u8 príznak, výstup*)`; volajú ju `t+0xC3F5D0` (so zámkom `t+0xAB444B8`) a `t+0x375D280`, cez ktorú ide aj „existuje text“ `t+0x1CD5270`. Odpoveďou je ukazovateľ na textový záznam: 16 bajtov, tabuľka funkcií (`t+0x6501A20`) a ukazovateľ na text v UTF-8. TileLab túto funkciu nahradil vlastnou: najprv zavolá pôvodnú, a len keď nenájde nič a hash je náš, vráti vlastný záznam s tabuľkou funkcií odpozeranou z prvej skutočnej odpovede.

- Zdroj: `tools\probe.ps1` (zápisy `w`, `wb`, `alloc`), `mods/lab/tilelab.cpp` a jeho záznam, snímky okna v behu 10. Verejný opis rovnakého postupu: VISE, `docs/ui/phone.md` (tam označený ako nespustený v hre).
- Stav: PREDPOKLAD (jeden beh). Opakovať po reštarte hry, a to už z módu, nie zo sondy.
- Dôsledok: krok 9 má cestu, ktorá nepotrebuje strom prvkov rozhrania ani kopírovanie dlaždíc. Ostáva: záznam registra vyrobený hrou, zväčšenie poľa, keď je plné (16 miest pri 14 appkách), vlastný obrázok ikony, a čo sa má stať po výbere dlaždice.
- Otvorené: prvé otvorenie mobilu po zápise do L1 skončilo rovno v appke Fitness. Príčina nie je známa (zápis, alebo upozornenie hry) a neopakovalo sa to.

## F-0029 Práca v bežiacej hre: výmena kódu bez reštartu, sledovanie zápisov, pomalé háčiky

Beh 10.

**Nahratie a výmena DLL v bežiacej hre funguje.** Sonda (`load`, `reload`, `unload`; [hot-reload.md](hot-reload.md)) nahrala pokusnú DLL TileLab a štyrikrát ju vymenila za nový build. Každá výmena najprv vybrala šesť až sedem háčikov z kódu hry (`vmod::unhook_all`) a hra bežala ďalej. Výmena samotného VodkaShop sa v hre ešte neskúšala: beh 10 štartoval so starším buildom bez `vmod_shutdown`.

**Sledovanie zápisov (`bp` v sonde) funguje.** Hardvérový bod sledovania na štyroch bajtoch nasadený na 176 vlákien zachytil 13 zápisov aj s adresou kódu a cestou volaní; hra bežala ďalej. Pozor na to, čo sa sleduje: objekt, ktorý som sledoval, hra medzitým uvoľnila a zápisy patrili novému majiteľovi tej pamäte.

**Háčik na začiatok funkcie sa v hre nasadzuje 2 až 8 sekúnd.** V testoch je to okamžite. Sedem háčikov TileLab trvalo spolu asi 40 sekúnd a hra pri tom zrejme po kúskoch stojí. Príčina nie je známa (podozrivé: hľadanie voľnej pamäte blízko hry, zoznam vlákien, pozastavovanie 180 vlákien).

**Nové v SDK** (`sdk/include/vmod/hook.h`): `hook_entry_args` (háčik vidí prvé štyri argumenty funkcie) a `hook_replace` (naša funkcia namiesto funkcie hry, s ukazovateľom na pôvodnú). Oboje má testy v `tests/unit/unit.cpp` a oboje sa použilo v hre.

- Zdroj: odpovede sondy a záznam TileLab v behu 10; `tools\build.ps1`, `build\vmod_unit.exe` (638 kontrol, 0 chýb, MSVC).
- Stav: PREDPOKLAD (jeden beh). MinGW build s týmito zmenami ešte nebežal.
- Dôsledok: pokus v hre je otázka desiatok sekúnd, nie reštartu. Pomalé nasadzovanie háčikov treba vyriešiť pred vydaním: mód ich pri štarte potrebuje viac.

## F-0030 Vlastný obrázok v rozhraní hry

Beh 11. Na dlaždici Settings bol namiesto jej ikony náš obrázok `app-marketplace.png` (256×256), farby správne, na prvý pokus. Rovnakou cestou sa neskôr zobrazila fotka inzerátu 512×512 (F-0032).

**Ako sa rozhranie pýta na obrázok.** `resolve` `t+0x4037A10(this, how, u64 kľúč, const float veľkosť[4])` (jediný volajúci `t+0x23111B3`) zavolá `find` `t+0x4F66960(u64 kľúč)`; tá vráti záznam, ktorého `u16` na `+6` je miesto v tabuľke `[t+0x9C3E108]` (16-bajtové položky: ukazovateľ na textúru, stavové bajty na `+0xC` a `+0xE`). Potom `wrap` `t+0x4036F20(ctx=[this+0x18], textúra, 0, príznaky=[how+0x10], 0x3FFFFF, kľúč, veľkosť*)`. Textúra má na `+0x38` šírku a na `+0x3A` výšku (`u16`). Ikony appiek sú 128×128 (BC3), tapeta 512×1024 (BC1), logo realitky 256×256 (BC7), fotky inzerátov 512×512.

**Textúra z vlastných pixelov.** Opis: `t+0x501F4A0(opis, u8 formát, u16 šírka, u16 výška, 1, 0, a7, u16 úrovne=1, u8 typ=1)`, formát `0x1C` (R8G8B8A8). Textúra: `t+0x34BEB0(meno=0, opis*, 0, 2, zdroj*, príznaky=8, 0, nuly*, 0, existujúca textúra)`, zdroj je `{pixely, počet bajtov, 0x18 nulových bajtov}`. TileLab ju vyrába až vo vnútri nahradenej `resolve`, teda na vlákne rozhrania, a potom zavolá `wrap` hry. Desiaty argument je existujúca textúra: tak si hra sama vymieňa obsah; neskúšané.

**Kľúč, ktorý hra nepozná.** Rozhranie `resolve` vôbec nezavolá, lebo `find` vráti nulu. Preto je nahradená aj `find`: na náš kľúč odpovie záznamom obrázka, ktorý hra práve má načítaný (kľúč fotky prvého inzerátu). Kontrola bajtov na začiatku `find` smie pokryť len prvých 5 bajtov (`56 48 83 EC 20`): za nimi vrstva prepisuje čítanie TLS (F-0009).

- Zdroj: `mods/lab/tilelab.cpp` („a picture of our own“), jeho záznam, snímky okna v behu 11. Obrázok číta `vmod::load_picture` (`sdk/src/picture.cpp`, WIC).
- Stav: PREDPOKLAD (jeden beh). Väčší rozmer než 512 px sa neskúšal.
- Dôsledok: krok 9 nepotrebuje sklad textúr hry ani jej archívy: mód si prinesie PNG.

## F-0031 Realitná appka hry v pamäti skriptov

Beh 11. Appka Real Estate (meno `0x67158214`, dlaždica 11) má koreň registrovaný pod menom `0xE06EF16F`, trieda typu `0xAD42875B`.

| Pole koreňa | Čo |
|---|---|
| `+0x0C` | meno appky |
| `+0x38` | zoznam inzerátov (pole má 8 miest, hra ich používa 7) |
| `+0x60`, `+0x61` | hárok s voľbami je hore; voľba Buy je viditeľná |
| `+0x68` | text „Buy ($N)“ |
| `+0x70`, `+0x71` | Set Destination a View on Map viditeľné |
| `+0x84` | 0, kým je hárok hore, inak 1 |
| `+0x88` | ktorá voľba má výber pri otvorení (0 Buy, 1 Set Destination; `FFFFFFFF` v pokoji) |

Inzerát je bunka (typ `0x3300F2B0`, ako v mriežke appiek) s položkou triedy typu `0xDCCDEE30` (0x70 bajtov): `+0x08` poradie, `+0x18` hash názvu, `+0x20` text ceny, `+0x28` druhý text (hash `0x95D0F118`, spoločný), `+0x40` hash miesta, `+0x48` kľúč fotky, `+0x60` `0xA6AADABC`, `+0x64` počet fotiek, `+0x70` text „IMAGE 1/N“.

**Texty s číslom** vyrába príkaz `text` (`t+0x37589B0`: tabuľka 0, hash, parametre) a vráti zabalený text. Parametre sú pole skriptu s odkazmi na zabalené čísla `{trieda, u64 hodnota}`; triedy poľa, prvku a čísla sa dajú odpozerať zo živého volania hry. Hashe: cena `0xB3B8E6FD` (1 číslo), „IMAGE a/b“ `0xFAFEC59B` (2 čísla), „N Properties Available“ `0x616AD1FF`, „Buy ($N)“ `0x4DC9F8C8`. Text „N Properties Available“ si skript vypýta hneď po naplnení zoznamu: je to znak, že plnenie skončilo.

**Udalosti.** Skript sa na ne pýta príkazmi „je udalosť“ `t+0x44CC5C0`, „pozri“ `t+0x44CCBA0` a „vyber“ `t+0x44CCC00` na kanáli mobilu `0xC44A10D7`. Udalosť: `+0` typ (výber `0xB841988C`, fokus `0x984750E7`, strata fokusu `0xDA4D50F6`), `+4` poradie, `+8` hash prvku. Prvky: zoznam inzerátov `0x45021B6F`, BACK `0x728E4B44`, Buy `0x7AD19407`, Set Destination `0xFE04ADFB`, View on Map `0x2CF2E143`. Posúvanie zoznamu a listovanie fotiek robí rozhranie samo.

- Zdroj: sledovanie príkazov a čítanie haldy sondou a modulom TileLab v behu 11.
- Stav: PREDPOKLAD (jeden beh).

## F-0032 Vlastný inzerát v realitnej appke hry

Beh 11. V appke Real Estate bol ôsmy inzerát, ktorý tam nedala hra: vlastná fotka, názov „Vodka Garage“, cena „$12,000“, miesto „Vice Beach“, „IMAGE 1/1“. Výber na ňom vysunul hárok hry „Buy ($12,000) / Set Destination / View on Map“, Buy zavolal náš kód.

**Vloženie** je rovnaké ako pri dlaždici (F-0028): po naplnení zoznamu hrou vyrobiť bunku priamo vo voľnom mieste poľa (`new`), po každom `new` všetko prečítať znova (halda objekty sťahuje), vyplniť položku, zvýšiť počet a verziu, ohlásiť „pribudol prvok“. Odkazy na objekty haldy sa zapisujú s bariérou zápisu (F-0026). Názov a miesto sú naše hashe, na ktoré odpovie nahradené hľadanie textu (F-0028); cena a „IMAGE“ sú texty vyrobené príkazom `text` s hashmi hry.

**Hárok** nie je skriptu vôbec známy: mód sám nastaví polia koreňa (F-0031), ohlási zmenu každého z nich a udalosti, ktoré k hárku patria, skriptu zatají (po pôvodnom „pozri“ prepíše typ na 0). Koreň sa hľadá v starej časti haldy podľa triedy, mena appky a nášho inzerátu.

Známe chyby pokusu: (1) jedno stlačenie prinieslo po Buy ešte jeden výber na inzeráte a hárok sa vysunul znova, treba krátku pauzu po zavretí; (2) text vyrobený príkazom `text` s naším vlastným hashom je prázdny, lebo ten príkaz nepoužíva nahradené hľadanie, takže „Owned“ sa nezobrazí; (3) hlavička ostáva „7 Properties Available“; (4) v poli je miesto len pre jeden inzerát navyše.

Čo z toho rieši mód (`mods/shop/src/gamebridge.cpp`): (1) výbery do 500 ms po zavretí hárka zahodí; (4) pole zoznamu vymení za väčšie (F-0036). Body (2) a (3) ostávajú: vlastnený inzerát má prázdny riadok ceny a hlavička mód nepočíta. Druhý riadok inzerátu je spoločný text hry („1 Parking Spot“).

- Zdroj: `mods/lab/tilelab.cpp` a jeho záznam, snímky okna v behu 11; mód sám v behoch 11 a 12.
- Stav: OVERENÉ pre inzerát, hárok a Buy (beh 11 pokusným modulom aj módom, beh 12 módom po reštarte hry). Stavba hárka podľa F-0031 ostáva PREDPOKLAD tam, kde ju mód nepoužíva.
- Dôsledok: nové priestory sa predávajú v appke hry, nie vo vlastnom okne (D-016).

## F-0033 Svet: poloha hráča, presun, vloženie a zmazanie objektu

Beh 11, modul WorldLab cez `vmod/world.h`. Príkazy sa volajú z háčika na `PLAYER_PED_ID`, teda vo chvíli, keď beží skript hry (5 vlákien, tisíce volaní za sekundu).

| Čo | Výsledok |
|---|---|
| `PLAYER_PED_ID`, `GET_ENTITY_COORDS`, `GET_ENTITY_HEADING` | poloha v byte `-473.02 1231.14 8.04` |
| `SET_ENTITY_COORDS` | hráč presunutý; z výšky 1 m nad zemou si sadne na zem |
| `VI_CREATE_OBJECT_ASYNC` | objekt vznikol a je vidieť; úloha je hotová pri stave 5 na `+0x12`, entita je na `+0x28` |
| `DELETE_ENTITY` | objekt zmizol, **ale len keď príde ten istý skript, ktorý ho vyrobil**; inak „the script that made it did not come by“ a objekt ostane do konca behu |

Tabuľka úloh podľa verejných poznámok v tomto builde nesedí: úlohu treba čítať na adrese, kde bola pripnutá, a overiť jej triedou.

**Objekty nepadajú.** Vyrobený objekt ostane presne tam, kam bol položený, kým sa ho niečo nedotkne. (Pôvodná poznámka z behu 11, že objekty „samy dosadnú na zem“, bola chyba: kužeľ stál na zemi preto, že bol položený nízko.) Poloha postavy je jej stred, asi 1,0 m nad zemou, na ktorej stojí. Objekt, ktorý má stáť na zemi, preto potrebuje výšku o 1,0 m nižšiu než poloha postavy na tom istom mieste. Na šikmom dvore to bolo −1,0 až −1,2 m na piatich metroch (poloha postavy 3,12 pri x = −463, 2,90 pri x = −458, 2,76 pri x = −456). V behu 12 stáli sady s týmito výškami na zemi; pohovka, stolík, lampa a slnečník položené na výšku postavy viseli meter vo vzduchu.

**Názvy modelov.** Kľúč je prvá polovica MurmurHash3 x64_128 z názvu malými písmenami. V hre vzniklo týchto 18 modelov (všetky s predponou `prop_am_`): `gurney_01a`, `tool_topchest_01a`, `tool_drawer_01a`, `workbench_metal_01a`, `car_jack_01a`, `engine_hoist_01a`, `shelf_tyres_01a`, `compressor_01a`, `worklight_01a` (svieti), `roadcone_01a`, `barrel_metal_01a`, `speaker_01a`, `sofa_01a_3s`, `table_coffee_01a`, `parasol_01a`, `ice_cooler_01a`, `light_floor_lamp_01a`, `lounger_01a`. Názvy sú z verejného zoznamu projektu ViceHook (`menu/spawnlist.h`), ktorý vznikol z indexu archívov hry; do repozitára ide len týchto 18 názvov, ktoré mód a editor používajú (otázka pre vedúceho: D-018).

Miesta pri byte (štvrť Bayside), kde sa dá stáť: dvor `-461.0 1223.5 3.1`, terasa pri bazéne `-460.2 1239.0 3.7`. Dvere bytu sú na západnej stene okolo `-467.5 1230`; predmety musia nechať priechod voľný. Príkaz na značku v mape ani cieľ cesty mód nepoužíva; verejné mená takých príkazov sú v [docs/research/editor-map-vehicles-doors.md](../research/editor-map-vehicles-doors.md), v hre neskúšané.

Presun hráča: položený 1,0 m nad svoju polohu dopadol na koleno; mód ho teraz kladie 0,3 m nad polohu priestoru (`kAbove` v `mods/shop/src/premises.cpp`). Táto hodnota v hre ešte videná nebola.

- Zdroj: záznam WorldLab v behu 11, mód v behoch 11 a 12, snímky okna.
- Stav: OVERENÉ pre polohu, presun, vloženie objektov a pre to, že nepadajú (behy 11 a 12, druhý po reštarte hry). PREDPOKLAD: zmazanie (jeden beh), výška presunu 0,3 m (nevidená).

## F-0034 Peniaze hráča: čítanie a platba

Beh 11. Hotovosť je počet predmetu `currency_cash` (`0x7C407083`) v inventári hráča; banka je iný zásobník.

| Čo | Kde | Výsledok v hre |
|---|---|---|
| stav vrecka, banky, skrýše, spolu | `t+0xB7C9E0`, `t+0xB7C910`, `t+0xB7C990`, `t+0xB7CA30` (bez argumentov, vrátia `int64`) | vrecko 13 612, banka 37 011, skrýša 0, spolu 50 623 |
| počet predmetu v inventári | `t+0xD15860(inventár, predmet)` | 13 612, teda vrecko |
| vziať predmet | `t+0x11FC840(inventár = entita+0x190, &transakcia, predmet, počet, dôvod, 0)`, dôvod „used“ `0x518E5C1C` | −100 z vrecka po 63 ms, transakcia `000F0000` |
| dať predmet | `t+0x11FC930(entita+0x198, &transakcia, predmet, počet, dôvod „pickup“ `0xBC9403C8`, &príznak)` | +100 do vrecka po 79 ms |

Entita hráča: údaje o hráčovi `[t+0xAB56E38]`, rukoväť na `+0x9C`, entita cez `t+0x50AB0D0(rukoväť)`. Sú to obyčajné funkcie hry, nie príkazy skriptov; zmenu si hra zaúčtuje sama, do pamäte sa nič nezapisuje. Číslo vpravo hore na obrazovke je stav banky.

Obmedzenia, ktoré drží `vmod::world::pay`: platí sa len z vrecka a musí v ňom ostať aspoň 1 $ (hra prázdny predmet zmaže); vrátenie nesmie vrecko dostať nad 20 000 $ (podľa projektu Kerosene hranica hry). Platba z banky známa nie je.

- Zdroj: záznam WorldLab (`money`, `pay 100`, `pay -100`) v behu 11; adresy getterov a „dať predmet“ z verejných projektov Kerosene a KillianG/gta6-mod-sdk (MIT), „vziať predmet“ a „počet“ nájdené v obraze hry.
- Stav: OVERENÉ pre čítanie a platbu z vrecka (beh 11 modulom WorldLab; beh 12 po reštarte hry: mód vzal 8 500 $ a WorldLab vrátil 13 000 $). Zmena prežije uloženie: hra ukladá sama asi každých 60 s a po novom štarte (beh 13) ukazovala 37 011 $ v banke a 13 612 $ vo vrecku, teda stav po vrátení. To je videné raz.
- Skúšobné nákupy stáli 4 500 $ a 8 500 $ z používateľovho savu; oboje sa vrátilo v behu 12 (vrecko 13 612 $, spolu 50 623 $ ako pred skúškami).

## F-0035 Beh bez človeka, keď je človek pri počítači

Beh 11.

- Po `tools\game.ps1 start` môže hra stáť na prázdnej obrazovke s riadkami „ACCOUNT PICKER (Y) / PLAYER (A)“ a `world` sa nedočká. `key space` ju posunie ďalej.
- `key` a `shot` vytiahnu okno hry dopredu. Ak v tej chvíli niekto na počítači píše, jeho klávesy skončia v hre (šípka hore otvorila mobil) a snímka zachytí to, čo je práve na obrazovke, nie hru. Čakanie sa preto robí čítaním záznamu modulu, nie cez `key waitN`, a kroky s klávesmi v krátkych dávkach.
- Po chvíli bez vstupu hra prepne na filmovú kameru; smer „dopredu“ sa potom počíta od nej. Po presune hráča príkazom je kamera za postavou.
- Pred každým krokom s hrou: `tools\game.ps1 state`. Dňa 13. 12. o 18:05 som modul TileLab nahral do hry, ktorú spustil používateľ, lebo som predpokladal, že ešte beží beh 10; po dvoch minútach som ho vybral. Pravidlo: do hry, ktorú nespustil `start`, sa nič nenahráva.

- Zdroj: beh 11.
- Stav: OVERENÉ pre prvé dva body (stalo sa viackrát), ostatné PREDPOKLAD.

## F-0036 Mód v hre po čistom štarte: nákup, predmety, čas prípravy

Behy 12 a 13, mód `VodkaShop.dll` nainštalovaný v `mods\` pred štartom hry (nie nahraný za behu).

| Čo | Výsledok |
|---|---|
| vlastné okno, riadok alebo kláves módu | žiadne; log „own phone: none“ (behy 11 až 13) |
| príprava | sedem háčikov je hotových 2,5 až 3 minúty po štarte hry (beh 13: 2 min 35 s); dva z nich čakali 52 až 70 s, kým hra načítavala. Do módu nahraného za behu to trvalo 45 s. Dovtedy appka ukazuje len inzeráty hry |
| zoznam inzerátov | pole hry má 8 miest a 7 ich používa; mód ho vymení za pole so 16 miestami: log „the list's storage grown from 8 to 16 places (7 used)“ |
| vlastnený priestor po reštarte hry | jeho predmety mód postavil znova (dvor, 11 predmetov) |
| predmety z minulého behu | po reštarte hry nie sú: hra ich do savu neukladá |
| kúpa | „Bayside Pool Lounge“ za 8 500 $: vrecko 9 112 → 612 $, 7 predmetov, záznam v `saves\default.json` |
| Set Destination | hráč presunutý k priestoru |
| automatické uloženie hry | asi každých 60 s (`saves\…\SARC0015…\vNNN`); stav peňazí po zmene je v save do minúty |

**Nové pole zoznamu.** Vyrába ho funkcia hry `t+0xAEB590`: `pole* new_array(u32 dĺžka /*ecx*/, u32 miest /*edx, 0 = dĺžka*/, trieda* prvku /*r8*/)`, začína bajtmi `56 48 83 EC 20 85 D2 89 CE 0F 44 D1 4C 89 C1 E8` (sedia na disku aj v bežiacej hre) a volá `t+0x51A42F0(trieda prvku, počet)`. Mód prekopíruje staré prvky s bariérou zápisu a odkaz na pole v koreni appky prepíše.

Neoverené v hre: odmietnutie pri nedostatku peňazí, View on Map (tá istá obsluha ako Set Destination), výška presunu 0,3 m, a v inštalácii z behu 13 otvorenie appky (klávesy skončili v cudzom menu, F-0037). Build so súbormi priestorov a s `live.json` (D-019) v hre ešte nebežal vôbec.

- Zdroj: `VodkaShop.log` z behov 12 a 13, snímky okna (na tomto počítači, mimo repozitára).
- Stav: OVERENÉ pre nákup (beh 11 s módom nahraným za behu, beh 12 po čistom štarte), pre predmety postavené znova po reštarte (beh 12; beh 13 začal bez predmetov, lebo záznam o vlastníctve bol odstránený), pre čas prípravy (behy 12 a 13) a pre rast poľa z 8 na 16 miest (behy 11 a 12).

## F-0037 Snímka okna bez fokusu; cudzie menu v hre

Behy 12 a 13, človek pri počítači.

- **Snímka bez fokusu.** `PrintWindow` s príznakom 3 na hlavné okno procesu `vodka` vráti obraz hry, aj keď je okno vzadu. Netreba ho vytiahnuť dopredu a snímka nezachytí cudzie okná. `tools\game.ps1 shot` to ešte nerobí; sníma obrazovku.
- **Zavretie bez fokusu.** `tools\game.ps1 stop` posiela oknu správu o zavretí a fokus nepotrebuje.
- **Klávesy fokus potrebujú.** `key` preto pred každým klávesom overí, že okno hry je vpredu; ak nie je, skončí s chybou a povie, ktoré klávesy nestlačil.
- **Cudzie menu.** V hre beží menu „MFG Unlocker 1.7.3“, ktoré zapína launcher VODKA a ktoré sa otvára klávesom Backspace (F-0011); s módom nemá nič spoločné. V behoch 12 a 13 ho otvoril Backspace, ktorý používateľ písal do iného okna vo chvíli, keď bola hra vytiahnutá dopredu. Šípky a Space zo skriptu potom nešli do mobilu, ale do toho menu, a prepli jeho položku „MFG mode“ z „Follow game“ na „2x“. Späť ju treba prepnúť ručne.
- Pravidlo: kým je pri počítači človek, hra sa bez jeho súhlasu nespúšťa a klávesy sa do nej neposielajú; snímky len cez `PrintWindow`, čakanie čítaním logu.

- Zdroj: behy 12 a 13.
- Stav: OVERENÉ (stalo sa v dvoch behoch).

## F-0038 Súbory priestorov a živý náhľad v hre

Behy 14 a 15, 13. 12. 2026 večer. Build s `premises\*.json`, `live.json`, kópiou savov pri štarte a (beh 15) živým náhľadom.

**Súbory priestorov z editora.** Dva súbory zapísané editorom (`VodkaEdit --template`) do `mods\VodkaShop\premises\`: log `premises: 2 file(s) … 2 loaded, 0 skipped`, v appke Real Estate štyri inzeráty módu za siedmimi hernými, s menom a cenou zo súboru. Kúpa „Workshop Yard“ za $4 500 z vrecka, záznam o vlastníctve, 11 predmetov postavených do sekundy; po reštarte hry (beh 15) postavené znova. Set Destination presunie hráča na miesto.

- Priestor bez obrázka ukáže v appke obrázok herného inzerátu, nie prázdnu dlaždicu.
- Hlavička appky „7 Properties Available“ počíta len herné inzeráty.

**Kópia savov módom** (D-021): `save backup: 2 save folder(s) copied to …\backups\<čas>` je v logu pred prvým riadkom `world:`, v oboch behoch.

**Odmietnutie bez peňazí.** Inzerát za $15 000 pri $9 112 vo vrecku: log `was not bought: not enough money: $9,112 for $15,000`, peniaze sa nepohli. Hráč nevidí nič: hárok s voľbami sa zavrie a inzerát ostane, bez hlásenia. To treba doriešiť (krok v dalsie-kroky.md).

**Mód je pripravený skôr, než sa čakalo.** `estate: ready` 50 s po štarte hry v behu 14 a 45 s v behu 15 (F-0036 hovorí 2,5 až 3 minúty; tam sa meralo so sondou a ďalšími modulmi).

**`live.json` po zavretí hry ostáva.** Pri zavretí okna hry vrstva hru ukončí („title: ending (did not finish suspending in time)“) a mód sa o konci nedozvie, takže súbor nezmaže. Pri riadnom vyložení módu (sonda, `unload`) zmiznú `live.json` aj `preview-state.json`. Editor sa riadi vekom súboru (5 s), takže to nevadí; tvrdenie „mód ho pri konci zmaže“ platí len pre vyloženie.

**Živý náhľad** ([../LIVE-PREVIEW.md](../LIVE-PREVIEW.md)), súbor písaný skriptom tak, ako ho píše editor:

| Krok | Čo sa stalo |
|---|---|
| 4 predmety pri hráčovi, jeden s vymysleným modelom | tri `shown` do sekundy (pohovka viditeľná na snímke), vymyslený `loading` a po 15 s `failed` s textom chyby |
| ten istý kľúč, iný posun | `SET_ENTITY_COORDS`, predmet sa posunul, nevyrábal sa znova |
| kľúč zo súboru preč | `DELETE_ENTITY`, predmet zmizol |
| iné `id`, vlastnený priestor | predmety starého náhľadu preč, 11 uložených predmetov priestoru zložených, 3 nové postavené |
| `go` 0 → 1 | hráč presunutý na miesto |
| `"active": false` | predmety náhľadu preč, uložených 11 postavených znova |

Odpoveď v `preview-state.json` mala vždy `seq` zo súboru a prišla do sekundy.

- Editor sám (prepínač Live preview v okne) s hrou skúšaný nebol; skúšaný bol formát súboru, ktorý editor píše a ktorý majú spoločný testy oboch strán.
- Neznámy model drží úlohu skriptu pripnutú („it stays pinned“). Pri mnohých preklepoch v menách modelov sa to bude kopiť do konca hry.

- Zdroj: behy 14 a 15; snímky a logy len na tomto PC.
- Stav: OVERENÉ pre súbory priestorov (dva behy, z toho jeden po reštarte). Živý náhľad videný v jednom behu: PREDPOKLAD do druhého potvrdenia.

## F-0039 Príkaz na otočenie predmetu

Beh 15. Identifikátor `SET_ENTITY_HEADING` z verejnej databázy (`0xBA3B9AE430D463F9`) je v kóde hry raz, v obsluhe na `t+0x3C13B80` (prvé bajty `56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 37`). Z bajtov obsluhy: entita sú bunky 0 a 1, uhol je float v bunke 2, nič nevracia. Teda 3 bunky dnu, 0 von.

`SET_ENTITY_ROTATION` (`0x0121BBE16337CEB2`) je na `t+0x3C14D00`: entita (2), vektor rotácie (2), celé číslo (poradie osí), príznak; 6 buniek dnu, 0 von. Nepoužíva sa.

SDK príkaz viaže (`vmod::world::set_entity_heading`, radiány), mód ním otáča predmety kúpených priestorov aj živého náhľadu, pokusný modul WorldLab má príkaz `turn`.

- Zdroj: sonda (`pat`, `rb`) v behu 15; verejná databáza príkazov (F-0025).
**Volanie v hre (beh 16, 13. 12., 23:52).** Pokusný modul: pohovka vyrobená pred hráčom, `turn` na 90°: `heading before 0.0000, after 1.5708`, hra bežala ďalej. Živý náhľad: ten istý predmet s `heading` 0 a potom 90: mód zavolal `SET_ENTITY_HEADING` s 1,5708 rad a stav ostal `shown`. Na snímke okna predmet nebolo vidno (kamera mierila inam), takže potvrdenie je číslom prečítaným späť z hry, nie okom. Nový predmet stojí s uhlom 0.

- Neskúšané: otočenie predmetu kúpeného priestoru (tá istá funkcia, iné miesto v kóde módu), či presun (`SET_ENTITY_COORDS`) uhol zachová (mód ho po presune nastaví znova).
- Stav: OVERENÉ raz (beh 16); druhé potvrdenie po reštarte hry chýba.

## F-0040 Výška zeme pod bodom a čo potrebuje sken celej mapy

Beh 17, 14. 12. 2026 od 00:46. Všetko zistené zvnútra bežiacej hry: sondou (`pat`, `rb`) a pokusným modulom WorldLab (príkazy `ground`, `grid`, `move`, `status`, `freeze`, `fps`). Súbory hry na disku sa nečítali.

**Príkaz.** `GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD`, identifikátor `0x9CE61954D5D63565` (sonda: `pat 65 35 D6 D5 54 19 E6 9C`, jediný výskyt na `t+0x3E85950`). Obsluha je na `t+0x3E85910`, prvé bajty `56 48 83 EC 30 83 79 10 00 48 89 CE 78 2D`. Z bajtov obsluhy: bunky 0 a 1 sú bod (vektor, ako vždy dve bunky), bunka 2 je ukazovateľ na float (výška), bunka 3 ukazovateľ na vektor (normála), von ide jedna bunka, bool v najnižšom bajte. Spolu 4 dnu, 1 von; sedí s verejnou databázou ScriptHook VI (CC BY 4.0). Obsluha volá `t+0x19AFE80(bod*, výška*, normála*)`; tá odmietne len NaN a nekonečno (vráti nepravdu a nič nezapíše), inak výšku zapíše vždy.

- Jednotky: metre sveta, `z` absolútne, normála je jednotkový vektor (rovina `0 0 1`).
- Hľadá **prvý povrch pod bodom**: z bodu vysoko nad budovou dá strechu (budova pri `-394,2 1393,9`: zo `z` 1500 strecha 67,74, normála `0 0 1`). Bod vnútri budovy (štart 60, 30, 10 aj 5 m na tom istom mieste) nedá **nič**, ani podlahu. Pri hráčovi stojacom pod niečím dá zo `z` 1500 to, čo je nad ním (6,08 m, šikmá normála), z 2 m nad hráčom zem (2,38).
- Pri nohách: hráč stojí na `z` 3,324 (stred postavy), zem zo `z`+2 aj `z`+0,5 je 2,383, teda `z − 0,94`.
- Nad vodou dá dno (napr. −3,58 pri `-234,2 1273,9`); vodu nevidí. Hladinu dá `GET_WATER_HEIGHT` (nižšie).
- **Bez odpovede**: návratová hodnota 0, výška zapísaná ako 0,000, normála 0 0 0 (nie štartová výška). Nula je teda platná odpoveď len spolu s príznakom.
- Postavu hráča lúč nevidí: presne pod hráčom zamrznutým 60 m nad zemou dá zem (1,195, o meter vedľa 1,201).

**Ďalšie príkazy z toho istého behu** (bajty obslúh prečítané sondou pred prvým volaním, identifikátor v obsluhe sedí; mená a identifikátory z databázy ScriptHook VI):

| Príkaz | Identifikátor | Obsluha | Prvé bajty | Dnu, von | V hre |
|---|---|---|---|---|---|
| `FREEZE_ENTITY_POSITION` | `0x294E68AB82610485` | `t+0x3C08A00` | `56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 39` | entita (2), príznak; 3, 0 | hráč visí vo vzduchu, nepadá |
| `GET_ENTITY_HEALTH` | `0x158C3F087DC97878` | `t+0x3C09F50` | `56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 3B` | entita; 2, 1 (int) | hráč: 65 |
| `GET_WATER_HEIGHT` | `0xD77EC09603574DC0` | `t+0x4A879A0` | `56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 40` | bod (2), float*; 3, 1 | hladina 0,25–0,33 (vlny); nad pevninou nie |
| `HAS_COLLISION_LOADED_AROUND_ENTITY` | `0xAD4630A3414E9FF6` | `t+0x3C0CE60` | `56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 3C` | entita; 2, 1 | áno už 0,1 s po presune, aj keď zem neodpovedá: nepoužiteľné |
| `REQUEST_COLLISION_AT_COORD` | `0x9D5FCC36F5C8DF0E` | `t+0x4469E80` | `56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 32` | bod; 2, 0 | v SDK, nevolané |

`GET_WATER_HEIGHT` odpovedá, len keď je `z` bodu pod hladinou alebo nad ňou najviac asi 200 m (z −10 až 200 áno, zo 400 a 1500 nie).

**SDK** (`sdk/src/native.cpp`, `vmod/world.h`): `std::optional<GroundHit> ground_below(const Vec3& from)` (`hit`, `z`, `normal`), `std::optional<float> ground_height(float x, float y, float from_z)`, `bool freeze_entity(const Entity&, bool)`, `entity_health`, `water_height`, `collision_loaded_around`, `request_collision_at`, `frame_count`; čisté pomôcky `grid_point` a `HeightStats` s testami. WorldLab: `ground`, `grid` (n × n vzoriek, časť za snímku, CSV vedľa logu), `fps`, `status`, `freeze`, `move`.

**Dosah od hráča.** Odpovedá len tam, kde má hra načítané kolízie. Od stojaceho hráča na +x aj +y: 50 a 150 m áno; 300, 600, 1 000, 1 500, 3 000 a 5 000 m nie. Mriežka 800 × 800 m po 10 m: najbližšia diera 160 m od hráča, najďalšia odpoveď 418 m, tvar hranatý a nepravidelný (bloky). To isté zamrznutý 60 m nad zemou: diera najbližšie 156 m, odpoveď najďalej 396 m. **Spoľahlivo celý je kruh s polomerom asi 150 m okolo hráča.**

**Rýchlosť** (vnútri háčika na `PLAYER_PED_ID`, hra 40–41 snímok/s): vzorka so zásahom 6–7 µs v mriežke (jednotlivo, studená 10–45 µs), bez zásahu 1–2,5 µs. Mriežka 129 × 129 (16 641 vzoriek so zásahom):

| Vzoriek za snímku | Najdlhší diel | Snímok/s počas | Celkom |
|---|---|---|---|
| 256 | 2,7 ms | 40,3 | 1,6 s |
| 1 024 | 9,2 ms | 38,9 | 0,41 s |
| 4 096 | 30 ms | 22,6 | 0,18 s |
| všetko naraz | 100 ms (snímka stojí) | – | 0,10 s |

Teda 134 000–167 000 vzoriek za sekundu v samotných volaniach. Do 256 za snímku hra nespomalí, do asi 1 000 len málo; viac treba deliť.

**Presun a načítanie.** Presun hráča (`SET_ENTITY_COORDS`) o 600 m až 1 km, zamrznutý: zem pod novým miestom odpovedá po 0,1–6 s. Pri 159 zastávkach vo výške 60 m medián 242 ms, 90 % do 480 ms, najviac 1,43 s; jednotlivé presuny vo výške 150–300 m trvali aj 4–6 s. `SET_ENTITY_COORDS` dá hráčovi `z` o 0,94 vyššie, než sa žiadalo.

- **Výška hráča rozhoduje.** Do 250 m nad zemou sa zem načítala vždy (14 pokusov). 300–305 m raz áno (4,2 s), raz nie (60 s); od 310 m nikdy (310, 350, 400, 600 m; 15–20 s bez odpovede).
- **Vysoko nad zemou sa načítané zmenší.** 180 m nad zemou: hneď po presune odpovedalo 1 479 zo 1 681 bodov štvorca 400 × 400 m, o 2 s 256, od 4 s len 64 (asi 80 × 80 m). Na zemi a 60, 100, 130 m nad ňou ostalo stabilne 1 237, 1 203, 1 125 a 1 071 (merané 10 s). Sken má hráča držať nízko, do asi 60 m nad zemou.
- **Zamrznutie.** `FREEZE_ENTITY_POSITION(hráč, 1)` pred presunom: hráč visí tam, kam ho presun dal (snímka: stojí vo vzduchu 300 m nad mestom), nepadá, zem pod ním sa načíta ako pri stojacom (vyššie). `SET_ENTITY_COORDS` zamrznutého hráča presúva. Nad mapou ostalo zdravie 65 cez stovky presunov. Na konci: presun na pôvodné miesto (`z` 2,39 → hráč 3,326, na začiatku 3,324), počkať na zem, `FREEZE_ENTITY_POSITION(hráč, 0)`; hráč stojí, o 5 s stále 3,326.
- **More.** Pri pobreží dá zem dno (záporné `z`, najnižšie videné −290), `GET_WATER_HEIGHT` hladinu. Ďaleko na mori nie je kolízia vôbec: zem neodpovedá ani po 6–60 s. To je znamenie „mimo mapy“.
- **Mimo mapy hra hráča zabije.** Zamrznutý hráč nad prázdnom mimo rámu nižšie mal 12-krát zdravie 0 a hra ho oživila na pevnine inde (napr. `-963 7515`, `-6447 -6275`, `-7400 5016`) so zdravím 130 (pred prvou smrťou 65, teda polovica). Raz po 98 s visenia v rohu `4536 9234`, inak po 6–20 s nad prázdnom ďaleko od pevniny (x ≤ −8 464 pri y 12 234, y ≥ 16 234, x ≤ −14 464). Presun počas oživovania hra ignoruje. Peniaze sa nepohli (vrecko 13 612, banka 37 011, ako po behu 16); čo ešte smrť mení (veci, autosave), sa nezisťovalo. V rámci nižšie, s pevninou na každej druhej či tretej zastávke, neumrel hráč ani raz (272 zastávok).

**Rám mapy.** Hráč zamrznutý vo výške `z` 60, zastávky po 1 km okolo štartu (x −10 464 … 4 536, y −7 766 … 9 234, 288 zastávok) a po 2 km ďalej von (x až −20 464 a 4 536, y −16 766 … 18 234, 162 zastávok); na každej 21 × 21 vzoriek po 20 m. Pevnina (vzorka nad 1 m) bola na zastávkach x **−9 464 … 1 536**, y **−6 766 … 9 234**. Najbližšie zastávky za nimi na všetkých štyroch stranách mali len dno alebo nič (2 536 na východe dno, 3 536 nič; −10 464 na západe nič; 10 234 na severe nič; −7 766 na juhu dno, −8 766 nič) a ďalej von do 20 km neodpovedalo nič. **Rám s rezervou: x −10 500 … 2 600, y −7 800 … 10 300** (13,1 × 18,1 km). Z 252 zastávok po 1 km v ňom malo pevninu 123, len dno 51, nič 78. Najvyšší povrch na zastávkach 214 m. Na 1 km sa nedá vylúčiť malý ostrov medzi zastávkami.

**Čo z toho pre sken celej mapy (MAP-SCAN.md).**

1. Hráča zamraziť, presúvať po zastávkach vo výške asi 60 m (nie nad 130 m nad zemou; nad 250 m sa zem nemusí načítať vôbec) a len v ráme vyššie.
2. Na zastávke čakať, kým odpovie bod pod hráčom (zvyčajne 0,1–1,5 s, najviac 6 s). Keď neodpovie do 6 s, je to more bez dna: ísť ďalej a nad prázdnom nevisieť (smrť).
3. Spoľahlivo sa dá merať kruh 150 m okolo hráča: zastávky po 200 m (roh štvorca je 141 m od stredu). Body bez odpovede, ktoré sú od hráča ďalej než 150 m, sa zopakujú z bližšej zastávky; NaN zapísať až potom.
4. Merať zhora (`z` 1 500): dá strechy, nie podlahy. Merať do 256 vzoriek za snímku (1 024, keď smie hra trochu spomaliť); štvorec 200 × 200 m po 2 m (10 201 vzoriek) je asi 40 snímok, po 1 m asi 160.
5. Vodu odlíšiť od dna cez `GET_WATER_HEIGHT` z bodu nízko (`z` do 200 m).
6. Na konci presun späť na pôvodné miesto, počkať na zem, odmraziť.

Rám 13,1 × 18,1 km po 200 m je asi 66 × 91 = 6 000 zastávok; na mori bez dna treba vždy počkať, kým sa zistí, že nič neodpovedá, preto stojí za to zastávky mora vynechať podľa hrubého prieskumu.

- Zdroj: beh 17, sonda a WorldLab (log a CSV len na tomto PC); mená, identifikátory a počty buniek overené proti databáze ScriptHook VI (CC BY 4.0, F-0025).
- Stav: PREDPOKLAD (jeden beh). Adresy, bajty a bunky príkazov sú prečítané z pamäte a v hre zavolané bez pádu; zvyšok sú merania z jedného behu. Na OVERENÉ treba druhý beh po reštarte: aspoň dosah od hráča, čas načítania po presune, zmenšovanie vo výške a správanie mimo mapy.
- Nezistené: či `REQUEST_COLLISION_AT_COORD` načítanie zrýchli; prečo niektoré presuny trvajú 5–6 s; čo presne spúšťa smrť mimo mapy (čas, vzdialenosť); hranica pevniny presnejšie než na 1 km; či zamrznutý hráč vnútri kopca po odmrazení nespadne (odmrazovalo sa len na voľnom mieste).

## F-0041 Sken mapy z módu: plocha a začiatok celej mapy

Behy 18 a 19, 14. 12. 2026 od 02:04. Mód VodkaShop má od tohto dňa stranu skenu mapy (`mods/shop/src/scan.h`, `scan.cpp`, prepínač `map_scan` v `shop.json`, predvolene zapnutý). Dohoda s editorom je v `docs/MAP-SCAN.md`. Všetko z bežiacej hry cez volania módu; súbory hry na disku sa nečítali.

**Ako sken ide.** Mód číta `scan.json` vo svojom priečinku. Hráča zamrazí a presúva nad stred dlaždice 128 × 128 m vo výške zem susednej dlaždice + 60 m. Čaká najviac 6 s, kým odpovie zem pod ním, potom ešte kým odpovedia aspoň tri zo štyroch rohov dlaždice (najviac 1 s). Potom zhora (`z` 1 500) zmeria mriežku po 2 m (65 × 65 vzoriek, 1 024 za snímku) a zapíše dlaždicu `t_<ix>_<iy>.vmt` do priečinka z `scan.json` (dočasný súbor a premenovanie). Dlaždica bez odpovede do 6 s ide do `scan-empty.txt` a ďalej sa od nej nepokračuje: susedov pridáva len dlaždica so zemou (aj dno mora je zem). Celá mapa ide od zastávok z hrubého prieskumu (F-0040, 123 zastávok s pevninou) vždy k najbližšej neodbavenej dlaždici, v ráme z F-0040. Dlaždice, ktoré už sú (rovnaký alebo jemnejší krok), a dlaždice v `scan-empty.txt` sa preskočia, takže sken po reštarte hry pokračuje. Na konci (aj pri zastavení a pri vypínaní hry) mód vráti hráča na pôvodné miesto, počká na zem a odmrazí ho. Smrť hráča (zdravie 0) alebo odhodenie o viac než 15 m sa počítajú ako udalosti; mód počká, kým hráč žije a stojí, a dlaždicu skúsi raz znova; po troch udalostiach sken zastaví. Stav ide do `scan-state.json` najviac dvakrát za sekundu a do logu raz za minútu.

**Beh 18, plocha** (polomer 300 m, krok 2 m, okolo hráča pod strechou pri `-468,8 1236,2`): 26 dlaždíc za 49 s, 1,86 s na dlaždicu, žiadna udalosť. Hráč vrátený na `-468,80 1236,24 8,04` (presne pôvodné) 344 ms po poslednej dlaždici a odmrazený. Obrázok zhora z dlaždíc: ulice, budovy a voda na východe na správnych miestach, nič zrkadlovo. Chyba: na čiare `x` = −512 (hranica dlaždíc) chýbala zem v celom stĺpci vzoriek. Zem presne na hranici buniek kolízie neodpovedá; oprava: vzorka bez odpovede sa hneď zopakuje o 5 cm vedľa (+0,05 m) a ak chýba viac než 2 %, ešte raz po 800 ms o 5 cm na druhú stranu.

**Beh 19, plocha znova** (po oprave a s kratším čakaním, hráč na `-464,18 1233,88 3,324`): 25 dlaždíc za asi 17 s, 0,68 s na dlaždicu, chýbalo 5 bodov z celej plochy (predtým 255). Výšky pri hráčovi 2,25–2,37 (`z` − 0,95, ako v F-0040), bod presne nad hráčom 6,02 (strieška, F-0040: 6,08). Tie isté dlaždice ako v behu 18 sa líšia o menej než 1 m v priemere (napr. dlaždica −4 8: 54,1 a 54,9). Hráč späť na `z` 3,33 za 219 ms, odmrazený. Editor ukázal „Map: 25 tiles“ a 3D pohľad na miesto (ulica, vysoká budova na západe, ulica na sever, strieška ako špička), zodpovedá hre.

**Celá mapa** (od 02:15:40, krok 2 m): po 10 minútach 330 zastávok (33 za minútu, 1,8 s na zastávku), 260 dlaždíc so zemou, 70 prázdnych, 25 preskočených (z behu 19), žiadna udalosť, žiadna smrť. Dlaždica so zemou: medián 250 ms, 90 % do 2 s. Prázdna dlaždica stojí vždy 6 s (čakanie na zem), to je asi 40 % času; väčšina prázdnych je na západnom pobreží. Rebrík výšok (vyššie, keď zem neodpovedá) sa nepoužil ani raz. Odhad z počtu ešte neodbavených dlaždíc v ráme: 5,5–6 h, koniec okolo 08:00–08:30. Sken bol ponechaný bežať.

- Zdroj: behy 18 a 19, log módu, `scan-state.json`, dlaždice a obrázky z nich (len na tomto PC), editor.
- Stav: PREDPOKLAD. Plocha dvakrát (dva behy hry), celá mapa len začiatok.
- Nezistené: koľko dlaždíc má celá mapa a ako dlho naozaj trvá; či prázdne dlaždice nevynechajú malé ostrovy (sused sa pridáva len od zeme, ostrov ďalej než jednu dlaždicu od dna mora sa nájde len zo zastávky prieskumu); či 6 s stačí na každú dlaždicu s pevninou; čo urobí s hráčom smrť počas skenu (zatiaľ žiadna).

## F-0042 Celá mapa zmeraná a editor proti hre ovládaný v okne

Behy 19 až 22, 14. 12. 2026. Všetko z bežiacej hry cez volania módu a z okna editora; súbory hry na disku sa nečítali.

**Celá mapa.** Sken od 02:15:40 do 04:20:55: 10 258 zastávok za 125,3 minúty (81,9 za minútu, 0,73 s na zastávku), 9 762 dlaždíc so zemou zapísaných, 496 prázdnych, 25 preskočených (z behu 19), žiadna udalosť, žiadna smrť. Hráč vrátený na `-464,18 1233,88 3,33` 328 ms po poslednej dlaždici. V priečinku je 9 787 dlaždíc, rám `x` −9 856 až 2 688, `y` −7 808 až 9 856 (12,5 × 17,7 km, 98 × 138 dlaždíc), 0 nečitateľných. Hrubý prehľad v editore (po úprave vzhľadu z tej istej noci): 784 × 1 104 buniek po 16 m, z toho zem 304 493, zástavba 38 463, zeleň 1 636, voda 280 718; 63 sietí, 837 769 vrcholov, asi 47 MB v pamäti; zo súboru `overview.vmo` (6,8 MB) za 0,14 s. Podrobná dlaždica: priemerne 6 118 vrcholov, 0,85 ms na zostavenie.

**Vzhľad v editore.** Každá vzorka je bunka s rovným vrchom; kde sa susedia líšia o viac než 1,2 m, je zvislá stena. Z výšok sa odhaduje, čo je zem, budova, zeleň a voda (všetko pod 0 m), a podľa toho sa farbí; more je plocha vo výške 0. Budovy tak vyzerajú ako kvádre, stromy ako stĺpiky. Triedenie je len z výšok, takže sa občas mýli (členitá strecha vyjde zelená, veľká hladká skala ako budova). Opakovaná žiadosť o celú mapu (behy 20 a 22): 10 283 dlaždíc preskočených, 0 na návštevu, hráč sa nepohne.

**Editor v okne proti hre** (beh 19 po skene, okno editora ovládané skutočnou myšou a klávesmi cez pomocný skript, hra bežala):
- prepínač „Live preview“: mód do sekundy postavil 7 predmetov miesta Pool Lounge (`preview-state.json`: 7 `shown`), editor ukázal „Showing 7 of 7“;
- výber predmetu kliknutím, posun šípkami a otočenie klávesom R: `preview.json` seq 5, posun 3,2 → 3,5, otočenie 0 → 15, mód stav `shown`;
- „Go there“: hráč presunutý k miestu;
- „Top view“ a „Move place here“ s kliknutím na zem mapy: miesto sa presunulo na `-699,46 1035,9 2,83` (zem z mapy 1,83 + 1 m); živý náhľad tam predmety postavil a na snímke z hry stoja lampa, reproduktor, pohovka a slnečník na zemi prázdnej parcely. Výška z mapy teda v tomto bode sedí s hrou na pohľad; v behu 20 hráč po „Go there“ pristál pri Pool Lounge na `z` 3,660 (zem 2,72), miesto má `z` 3,7;
- vypnutie prepínača: predmety zmazané (`no preview`).

**Čo sa pritom našlo a opravilo.**
- Mód pri každej žiadosti o sken otvoril každú dlaždicu v priečinku. Pri 9 787 dlaždiciach to trvalo 12,6 s (beh 20) až 67 s (beh 21, popri inej práci disku); počas toho mód nepísal `live.json` a editor hlásil „Game: not running“. Oprava: priečinok sa len vypíše a krok dlaždice sa určí z veľkosti súboru (16 ms, beh 22); výška susedných dlaždíc sa číta až pri návšteve (najviac 9 malých súborov).
- V editore: „Look from the player“ a „Go to place“ teraz ukončia pohľad zhora; tlačidlo „Stop“ nezostáva po dokončenom skene; klávesy W/S v pohľade zhora fungujú bez kliknutia do pohľadu (kliknutie v ňom znamená presun).
- Mód načíta súbory miest len pri štarte hry. Miesto uložené v editore sa v Real Estate objaví až po ďalšom spustení hry; živý náhľad ukazuje zmeny hneď.

- Zdroj: behy 19 až 22, log módu, `scan-state.json`, `preview.json` a `preview-state.json`, snímky okna editora a hry (len na tomto PC).
- Stav: PREDPOKLAD pre celú mapu (jeden úplný sken; opakovaná žiadosť dvakrát potvrdila, že mód nemá čo doplniť). Živý náhľad z okna editora: raz. Oprava čítania priečinka: OVERENÉ (behy 21 a 22: 67 s proti 16 ms, pred a po).
- Nezistené: či sken nevynechal malé ostrovy ďalej než jednu dlaždicu od zeme (dopĺňa sa len od zeme a zo 123 bodov prieskumu); presnosť výšok mimo dvoch skúšaných bodov; interiéry (meria sa zhora, vidno strechy).

## F-0043 Po dlhom skene hráč nereagoval; krátke skeny sú v poriadku

Beh 19, 14. 12. 2026. Po skene celej mapy (125 minút, hráč celý čas zamrznutý a presúvaný) mód zavolal `FREEZE_ENTITY_POSITION(hráč, 0)` a zapísal „unfrozen“. Hráč potom stál na zemi (`z` 3,325, ako pred skenom). O osem minút neskôr ho „Go there“ presunul nad miesto a hráč **nespadol**: ostal presne 0,3 m + 0,94 m nad zadanou výškou (dvakrát, na dvoch miestach: `z` 4,942 a 4,072), a nereagoval na chôdzu ani skok (päť klávesov, poloha v `live.json` na tisícinu rovnaká). Hra pritom bežala (autá sa hýbali, predmety sa stavali).

**Čo sa skúšalo potom (behy 20 a 21, čerstvá hra):**
- bez skenu: chôdza funguje, po „Go there“ hráč do 8 s pristane na zemi a chodí;
- sken celej mapy na 20 s (35 zastávok) a stop: hráč vrátený, odmrazený, chodí a skáče;
- sken so štartom nad morom: hra zamrznutého hráča nad vodou bez dna po asi 9 s zabila (udalosť 1), oživila pri `1946 2027`, mód ho znova zamrazil, po stope vrátil; hráč chodí;
- beh 21 s kontrolou pristátia: „came down in 359 ms and is free“, hráč chodí.

Chybu sa teda nepodarilo zopakovať krátkym skenom. Poradie volaní na konci dlhého a krátkeho skenu je v logu rovnaké.

**Opatrenie v móde:** na konci skenu sa hráč položí 0,4 m nad zem a mód sleduje, či klesne. Keď do 1,5 s neklesne, uvoľní ho znova (najviac trikrát); keď ani potom, zapíše do `scan-state.json` poznámku, že hru treba spustiť znova. Reštart hry stav v behu 20 odstránil.

- Zdroj: beh 19 (log módu, `live.json`, snímky hry), behy 20 a 21.
- Stav: PREDPOKLAD. Stav „hráč nereaguje“ je videný raz; príčina neznáma. Kontrola pristátia je v hre videná len v prípade, keď hráč klesne (beh 21); vetva „neklesol, uvoľni znova“ v hre neprebehla.
- Nezistené: čo hráča drží (dĺžka zamrznutia, počet presunov, posledné zastávky nad morom, iný stav hry); či ho opakované uvoľnenie pustí; či sa to stane aj pri prerušenom dlhom skene.
- Pozor: po skene celej mapy hru pred hraním spustiť znova. Tejto noci hra hráča zabila ešte raz (pokus nad morom, beh 20), spolu 13-krát od behu 17.
