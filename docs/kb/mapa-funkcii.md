# Mapa funkcií

Čo mód z hry potrebuje, na čo, a či to máme. Build `b99f876b74d4a77f`. Stav k 13. 12. 2026 večer.

Adresy pozná kód v `sdk/src/world.cpp` a `mods/shop/src/gamebridge.cpp`. Každú pred použitím overí bajtmi na adrese a pri príkazoch skriptov aj identifikátorom, ktorý obsluha nesie v sebe; keď niečo nesedí, mód tú časť nezapne a napíše to do logu. Súbor `mods/shop/data/builds/b99f876b74d4a77f.json` s postupmi (`procs`) je starší spôsob a používa ho už len testovací program.

## Čo mód používa

„V hre“ znamená: mód to v bežiacej hre volal a výsledok bol vidno.

| Čo | Na čo | Kde | Stav |
|---|---|---|---|
| miesto, kde mód beží vnútri herného skriptu | bez neho sa príkazy hry volať nedajú | háčik na začiatku obsluhy `PLAYER_PED_ID`, `t+0x4504480` | v hre, OVERENÉ (F-0033) |
| postava hráča, jej poloha a smer | kde hráč stojí; `live.json` | `PLAYER_PED_ID` `t+0x4504480`, `GET_ENTITY_COORDS` `t+0x3C09D00`, `GET_ENTITY_HEADING` `t+0x3C09ED0` | v hre, OVERENÉ (F-0033) |
| presun hráča | Set Destination, View on Map | `SET_ENTITY_COORDS` `t+0x3C13760` | v hre, OVERENÉ (F-0033) |
| vytvoriť predmet | zariadenie kúpeného priestoru | `VI_CREATE_OBJECT_ASYNC` `t+0x4C129C0`, 11 buniek, hotové pri stave 5 | v hre, OVERENÉ (F-0033, F-0036) |
| zmazať predmet | upratanie po sebe | `DELETE_ENTITY` `t+0x3C06FF0` | v hre, ale len z toho skriptu, ktorý predmet vyrobil (F-0033) |
| stav peňazí | či má hráč na kúpu | vrecko `t+0xB7C9E0`, banka `t+0xB7C910`, skrýša `t+0xB7C990`, spolu `t+0xB7CA30` | v hre, OVERENÉ (F-0034) |
| vziať a dať hotovosť | platba, vrátenie | `t+0x11FC840`, `t+0x11FC930`, predmet `currency_cash` | v hre, OVERENÉ (F-0034) |
| nový objekt a nové pole v pamäti skriptov | inzerát v zozname appky | `new` `t+0x7CD470`, `new_array` `t+0xAEB590` | v hre, OVERENÉ (F-0026, F-0036) |
| hľadanie textu, príkaz `text` | vlastný názov a miesto inzerátu, cena | nahradené hľadanie textu (F-0028), `text` `t+0x37589B0` | v hre, OVERENÉ (F-0032) |
| obrázok z vlastných bodov | fotka inzerátu | `t+0x4037A10`, `t+0x4F66960`, `t+0x4036F20`, `t+0x34BEB0`, `t+0x501F4A0` | v hre (F-0030) |
| udalosti mobilu | výber inzerátu, Buy, Set Destination | „pozri“ `t+0x44CCBA0` na kanáli `0xC44A10D7` | v hre, OVERENÉ (F-0031, F-0032) |
| stav herného mobilu (`game_phone`) | či je mobil hore a ktorá appka je zvolená | F-0019 | OVERENÉ; číta ho už len testovací program |

## Čo mód ešte nepoužíva

| Čo | Na čo | Čo o tom vieme |
|---|---|---|
| vytvoriť auto | obchod s autami | `VI_CREATE_VEHICLE_ASYNC` `t+0x4A80260`, 14 buniek; adresa sedí na súbore, v hre neskúšané |
| posadiť hráča do auta | odovzdanie auta | verejné meno `SET_PED_INTO_VEHICLE`; adresu v našom builde nemáme |
| dať hráčovi vec | klenoty, oblečenie | `VI_GIVE_ITEM_TO_PED_ASYNC` `t+0x4A87F20`; argumenty nezistené |
| platba z banky | ceny nad 20 000 $ | nenájdené; vrecko má strop 20 000 $ (F-0034) |
| otočiť a ukotviť predmet | `heading` predmetu z editora | `SET_ENTITY_HEADING` `t+0x3C13B80` (F-0039); `FREEZE_ENTITY_POSITION` `t+0x3C08A00`, 3 bunky, v hre na hráčovi (F-0040), na predmete neskúšané; `SET_ENTITY_ROTATION` nepoužité |
| výška zeme | editor bez ručného dolaďovania; sken mapy | `GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD` `t+0x3E85910`, 4 bunky dnu, 1 von; `vmod::world::ground_below`, `ground_height`; v hre, PREDPOKLAD (F-0040) |
| voda, zdravie, snímka | sken mapy: more od dna; bezpečnosť hráča | `GET_WATER_HEIGHT` `t+0x4A879A0`, `GET_ENTITY_HEALTH` `t+0x3C09F50`, `GET_FRAME_COUNT` `t+0x3E85700`; v hre, PREDPOKLAD (F-0040) |
| rozmery modelu | editor: pôdorys predmetu | verejné meno `GET_MODEL_DIMENSIONS`; neskúšané |
| cieľ cesty a značka na mape | bod z mapy hry do editora; skutočné „View on Map“ | verejné mená `_GET_WAYPOINT_COORDS`, `BLIP_ADD_FOR_COORDS`; neskúšané, štýl značky neznámy |
| interiér na mieste | či je priestor vnútri budovy | verejné meno `GET_INTERIOR_AT_COORDS`; neskúšané |
| dvere sveta | otvoriť alebo zamknúť dvere priestoru | nastavovací príkaz verejné meno nemá |
| odomknúť nehnuteľnosť hry | herné garáže a byty | nehľadá sa: mód predáva vlastné priestory (D-016) |
| vlastná dlaždica v mriežke mobilu | obchody mimo realít | v pokuse bola (F-0028), v móde nie je |

Verejné mená a identifikátory sú v [docs/research/editor-map-vehicles-doors.md](../research/editor-map-vehicles-doors.md). Verejné meno hovorí, ako sa príkaz asi volá, nie čo robí: pred prvým volaním treba počet argumentov, adresu v našom builde a jeden pokus v hre.

Už netreba: `cmd.request_model`, `cmd.has_model_loaded`, `cmd.release_model`. Táto hra model pred vytvorením nenačítava (F-0025).

## Ako sa príkazy volajú

Príkaz skriptu je funkcia `void obsluha(Context*)` so štruktúrou `{args, ret, argc, retc}` a bunkami po 8 bajtov (F-0025, `sdk/include/vmod/native.h`). Volať sa smie len vtedy, keď na tom istom vlákne beží skript hry. Hra skripty púšťa na viacerých vláknach, takže mód svoju prácu zaradí do frontu a vykoná ju vnútri volania `PLAYER_PED_ID`, ktoré skripty volajú tisíckrát za sekundu (`vmod::native::run_in_script`).

Funkcie na peniaze nie sú príkazy skriptov, ale obyčajné funkcie hry (F-0034).

Starší `sdk/src/call.cpp` má tvar zo starších hier na tom istom engine a pre túto hru je zlý; ostal len pre testovací program.

Pozor na strážcu hry: keď sa `watchdog_heartbeat` 30 sekúnd nezmení, hra sa sama ukončí. Práca vo fronte nesmie čakať; čo trvá viac snímok (vytvorenie predmetu), je stavový automat.

Dva moduly, ktoré háčkujú tú istú funkciu, sa nesmú načítať naraz: pokusný WorldLab a VodkaShop oba háčkujú `PLAYER_PED_ID`. Druhý to spozná podľa bajtov a nezapne sa (S-018).

## Vyradené miesta

`0x7c5ee1` a `0xb69900` je kód kamery na jej vlastnom vlákne (F-0025); príkazy hry sa z neho volať nesmú. Volania `t+0x812628` a `t+0x53ec03b` okolo `ingame_tick` sú hlavné vlákno mimo skriptu; mód ich nepoužíva.

## Adresy z vrstvy, ktoré mód nepoužíva

Z nálezu F-0005: `local_player`, `user_pause`, `menu_pause`, `sys_pause`, `ui_frontend_active`, `ped_pool`, `player_vehicle_fn`, `watchdog_heartbeat`. `player_vehicle_fn` sa zíde pri autách: zistiť, či hráč sedí vo vozidle.
